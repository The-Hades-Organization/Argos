//! A fonte de verdade: o supervisor (`argos serve`) pelo [`argos_sessao::Cliente`].
//!
//! Três threads fora da interface:
//! - **cliente** (do `argos-sessao`): dono do socket; sobe o supervisor quando não há um vivo, reconecta a cada 5 s e
//!   distingue "não responde" de "morreu".
//! - **alimentador**: recebe tudo do cliente, alimenta a grade vt100 de cada sessão com a saída (o PTY nunca passa
//!   pela thread de UI), pinta o trecho visível das sessões que já existiam quando o app abriu e repassa o resto.
//! - **disco**: canvas ([`ArquivoCanvas`]: conflito, ilegível e última cópia boa), histórico, squads (global e do
//!   projeto), registro de adaptadores, work root e o fim do log quando o supervisor cai.
//!
//! [`FonteSupervisor::passo`] roda na thread de UI e só drena os canais.
//!
//! O coordenador não sobe sozinho: nasce no primeiro pedido ao time, pelo adaptador `claude-code` (ou o de
//! `ARGOS_COORDENADOR` ou da Configuração); sem ele pronto, a coluna diz o motivo.

use argos_core::tr;
use argos_core::trf;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use argos_core::Env;
use argos_core::adaptador::{Disponibilidade, Recarga, Registro, disponibilidade};
use argos_core::caminhos::{Caminhos, WorkRoot, criar_work_root, work_root};
use argos_core::canvas::{
    ArquivoCanvas, Canvas, EntradaHistorico, ErroGravacao, LeituraCanvas, NoAgente, TipoNo,
    ler_historico, registrar_historico,
};
use argos_core::estado::{Escolha, Estado, EstadoAgente, QuemFala};
use argos_core::preferences::Preferences;
use argos_core::proposta::{PedidoRecrutar, Proposta};
use argos_core::protocolo::{
    Cor, CorpoPedido, CorpoServidor, Estilo, FalaConversa, Pedaco, PropostaAberta,
    ResumoConvocacao, ResumoSessao, TrechoTela,
};
use argos_core::squad::EntradaBiblioteca;
use argos_sessao::{Cliente, EventoCliente, OpcoesCliente};

use super::modelo::*;
use super::tela::{HISTORICO, TelaDoTerminal};
use super::{Comando, Evento, Fonte, Passo};

/// Variável que escolhe o adaptador do coordenador (padrão `claude-code`).
pub const ENV_COORDENADOR: &str = "ARGOS_COORDENADOR";
/// Adaptador do coordenador quando a variável não diz outro.
pub const COORDENADOR_PADRAO: &str = "claude-code";
/// De quanto em quanto tempo o disco relê squads, histórico e work root.
const RELER: Duration = Duration::from_secs(3);

/// Como abrir a fonte.
#[derive(Clone)]
pub struct OpcoesFonte {
    pub env: Env,
    pub caminhos: Caminhos,
    /// Binário que sobe o supervisor; `None` não sobe (testes que querem ver a queda).
    pub subir: Option<PathBuf>,
    /// Intervalo de reconexão (5 s).
    pub intervalo: Duration,
    /// Folder the app was opened from (squads of the project; its root goes to the coordinator as the project in focus).
    pub dir_inicial: PathBuf,
    /// Adaptador do coordenador.
    pub coordenador: String,
}

impl OpcoesFonte {
    /// Do ambiente do processo: `ARGOS_CONFIG_DIR`, `ARGOS_STATE_DIR`, `ARGOS_BIN`, `ARGOS_COORDENADOR`.
    pub fn do_ambiente() -> OpcoesFonte {
        let env = Env::from_process();
        let caminhos = Caminhos::do_ambiente(&env);
        let coordenador = env
            .get(ENV_COORDENADOR)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| Preferences::load(&caminhos.preferencias()).coordinator)
            .unwrap_or_else(|| COORDENADOR_PADRAO.to_owned());
        OpcoesFonte {
            caminhos,
            subir: Some(argos_sessao::programa_argos()),
            intervalo: Duration::from_secs(5),
            dir_inicial: std::env::current_dir().unwrap_or_else(|_| env.home()),
            coordenador,
            env,
        }
    }
}

type Telas = Arc<Mutex<HashMap<String, TelaDoTerminal>>>;
type Acordar = Arc<Mutex<Option<Arc<dyn Fn() + Send + Sync>>>>;

fn travar<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn acordar(a: &Acordar) {
    let f = travar(a).clone();
    if let Some(f) = f {
        f();
    }
}

// ───────────────────────────────────────────────────────────────────────────── alimentador

/// SGR de um estilo do trecho.
fn sgr(e: &Estilo) -> String {
    let mut v: Vec<String> = vec!["0".into()];
    let cor = |c: Cor, base: u8, clara: u8, ext: u8| -> Option<String> {
        match c {
            Cor::Padrao => None,
            Cor::Indice(n) if n < 8 => Some((base + n).to_string()),
            Cor::Indice(n) if n < 16 => Some((clara + n - 8).to_string()),
            Cor::Indice(n) => Some(format!("{ext};5;{n}")),
            Cor::Rgb(r, g, b) => Some(format!("{ext};2;{r};{g};{b}")),
        }
    };
    v.extend(cor(e.frente, 30, 90, 38));
    v.extend(cor(e.fundo, 40, 100, 48));
    if e.negrito {
        v.push("1".into());
    }
    if e.italico {
        v.push("3".into());
    }
    if e.sublinhado {
        v.push("4".into());
    }
    if e.inverso {
        v.push("7".into());
    }
    format!("\x1b[{}m", v.join(";"))
}

fn paint_line(s: &mut String, line: &[Pedaco]) {
    for p in line {
        s.push_str(&sgr(&p.estilo));
        s.push_str(&p.texto);
    }
    s.push_str("\x1b[0m");
}

/// The section as terminal bytes: writes the history and scrolls all of it out of the screen, clears, writes each line
/// in its place and puts the cursor. With history, the grid has to be a new one ([`TelaDoTerminal::repaint`]), as tall
/// as the section.
pub(crate) fn pintar_trecho(t: &TrechoTela) -> Vec<u8> {
    let mut s = String::from("\x1b[0m\x1b[H");
    if !t.historico.is_empty() {
        for line in &t.historico {
            paint_line(&mut s, line);
            s.push_str("\r\n");
        }
        // The last lines are still on the screen: from the bottom row, each line feed scrolls one out.
        let rows = t.linhas.len().max(1);
        s.push_str(&format!("\x1b[{rows};1H"));
        s.push_str(&"\n".repeat(t.historico.len().min(rows - 1)));
        s.push_str("\x1b[H");
    }
    s.push_str("\x1b[2J");
    for (i, linha) in t.linhas.iter().enumerate() {
        s.push_str(&format!("\x1b[{};1H", i + 1));
        paint_line(&mut s, linha);
    }
    if let Some((l, c)) = t.cursor {
        s.push_str(&format!("\x1b[{};{}H\x1b[?25h", l + 1, c + 1));
    }
    s.into_bytes()
}

fn tela_de(telas: &Telas, sessao: &str, linhas: u16, colunas: u16) -> TelaDoTerminal {
    travar(telas)
        .entry(sessao.to_owned())
        .or_insert_with(|| TelaDoTerminal::nova(linhas, colunas))
        .clone()
}

struct Alimentador {
    cliente: Cliente,
    entrada: Receiver<EventoCliente>,
    saida: Sender<EventoCliente>,
    telas: Telas,
    acordar: Acordar,
    /// Pedido de trecho → sessão.
    trechos: HashMap<u64, String>,
    /// Sessões cuja grade já foi pintada (ou nasceu com o app ligado).
    pintadas: HashSet<String>,
}

impl Alimentador {
    fn pintar(&mut self, sessao: &str) {
        if self.pintadas.contains(sessao) || self.trechos.values().any(|s| s == sessao) {
            return;
        }
        let id = self.cliente.pedir(CorpoPedido::Trecho {
            sessao: sessao.to_owned(),
            rolagem: 0,
            historico: HISTORICO as u32,
        });
        self.trechos.insert(id, sessao.to_owned());
    }

    fn relistar(&self) {
        for c in [
            CorpoPedido::ListarSessoes,
            CorpoPedido::ListarPropostas,
            CorpoPedido::ListarConvocacoes,
        ] {
            self.cliente.pedir(c);
        }
    }

    fn rodar(mut self) {
        while let Ok(ev) = self.entrada.recv() {
            let repassar = match &ev {
                EventoCliente::Evento(CorpoServidor::Saida { sessao, bytes }) => {
                    // Antes do trecho, a saída já está nele; depois, vale por cima.
                    if self.pintadas.contains(sessao) {
                        tela_de(&self.telas, sessao, 24, 80).alimentar(&bytes.0);
                    }
                    false
                }
                EventoCliente::Conectado { novo, .. } => {
                    if *novo {
                        self.pintadas.clear();
                    }
                    self.trechos.clear();
                    self.cliente.pedir(CorpoPedido::Assinar {
                        sessao: "*".into(),
                        saida: true,
                        estado: true,
                    });
                    self.relistar();
                    true
                }
                EventoCliente::Evento(CorpoServidor::Ressincronizar { .. }) => {
                    self.pintadas.clear();
                    self.trechos.clear();
                    self.relistar();
                    true
                }
                EventoCliente::Evento(CorpoServidor::SessaoNova { sessao }) => {
                    self.pintar(&sessao.sessao.clone());
                    true
                }
                EventoCliente::Resposta {
                    corpo: CorpoServidor::Sessoes { sessoes },
                    ..
                } => {
                    let ids: Vec<String> = sessoes
                        .iter()
                        .filter(|s| {
                            !s.estado.estado.terminal() || !self.pintadas.contains(&s.sessao)
                        })
                        .map(|s| s.sessao.clone())
                        .collect();
                    for s in ids {
                        self.pintar(&s);
                    }
                    true
                }
                EventoCliente::Resposta { id, corpo } if self.trechos.contains_key(id) => {
                    let sessao = self.trechos.remove(id).unwrap_or_default();
                    if let CorpoServidor::Trecho { trecho } = corpo {
                        let linhas = trecho.linhas.len().max(1) as u16;
                        let t = tela_de(&self.telas, &sessao, linhas, trecho.colunas);
                        let bytes = pintar_trecho(trecho);
                        if trecho.historico.is_empty() {
                            // Nothing above the screen, or a supervisor before 0.3.0: keep what the grid has.
                            t.redimensionar(linhas, trecho.colunas.max(1));
                            t.alimentar(&bytes);
                        } else {
                            t.repaint(linhas, trecho.colunas.max(1), &bytes);
                        }
                    }
                    self.pintadas.insert(sessao);
                    false
                }
                _ => true,
            };
            if repassar && self.saida.send(ev).is_err() {
                return;
            }
            acordar(&self.acordar);
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────── disco

enum PedidoIo {
    Gravar(Canvas),
    Substituir(Canvas),
    Restaurar,
    Historico(EntradaHistorico),
    Recarregar { adaptador: String, mensagem: String },
    CriarWorkRoot,
    Branch { sessao: String, dir: String },
    MotivoDaQueda,
}

enum RespostaIo {
    Canvas(LeituraCanvas),
    Gravado {
        r: Result<Canvas, ErroGravacao>,
        substituiu: bool,
    },
    Registro {
        registro: Registro,
        disponibilidade: BTreeMap<String, Disponibilidade>,
    },
    Recarregado {
        registro: Registro,
        disponibilidade: BTreeMap<String, Disponibilidade>,
        recarga: Recarga,
        mensagem: String,
    },
    Squads(Vec<EntradaBiblioteca>),
    Historico(Vec<EntradaHistorico>),
    WorkRoot(WorkRoot),
    WorkRootCriado(Result<PathBuf, String>),
    Branch {
        sessao: String,
        branch: Option<String>,
    },
    MotivoDaQueda(String),
    Raiz(PathBuf),
}

/// O que o supervisor que caiu deixou no log: a última linha depois da partida dele (a do novo pode já estar lá).
/// The start line ("argos serve: up …"; "no ar" before 0.3.0) is no reason; without one, empty.
fn motivo_no_log(log: &str) -> String {
    let partida = |l: &str| l.starts_with("argos serve: up") || l.starts_with("argos serve: no ar");
    let linhas: Vec<&str> = log
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let partidas: Vec<usize> = linhas
        .iter()
        .enumerate()
        .filter(|(_, l)| partida(l))
        .map(|(i, _)| i)
        .collect();
    // Só o trecho dos dois últimos supervisores: o que caiu e, talvez, o novo.
    let desde = partidas.len().checked_sub(2).map_or(0, |i| partidas[i]);
    linhas[desde..]
        .iter()
        .rev()
        .find(|l| !partida(l))
        .map_or_else(String::new, |l| (*l).to_owned())
}

/// Raiz do projeto: a pasta com `.git` acima de `dir`, ou o próprio `dir`.
fn raiz_projeto(dir: &Path) -> PathBuf {
    dir.ancestors()
        .find(|d| d.join(".git").exists())
        .unwrap_or(dir)
        .to_path_buf()
}

/// Branch atual lendo `.git/HEAD` (sem rodar `git`).
fn branch(dir: &Path) -> Option<String> {
    let raiz = dir.ancestors().find(|d| d.join(".git").exists())?;
    let git = raiz.join(".git");
    let head = if git.is_file() {
        // worktree: "gitdir: <caminho>"
        let t = std::fs::read_to_string(&git).ok()?;
        let p = PathBuf::from(t.trim().strip_prefix("gitdir:")?.trim());
        std::fs::read_to_string(p.join("HEAD")).ok()?
    } else {
        std::fs::read_to_string(git.join("HEAD")).ok()?
    };
    head.trim()
        .strip_prefix("ref: refs/heads/")
        .map(str::to_owned)
}

fn disponibilidades(r: &Registro, env: &Env) -> BTreeMap<String, Disponibilidade> {
    let path = env.get("PATH").map(str::to_owned);
    r.entradas()
        .filter_map(|e| {
            let a = e.adaptador.as_ref()?;
            Some((e.id.clone(), disponibilidade(a, path.as_deref())))
        })
        .collect()
}

struct Disco {
    o: OpcoesFonte,
    entrada: Receiver<PedidoIo>,
    saida: Sender<RespostaIo>,
    acordar: Acordar,
    registro: Registro,
    squads_vistos: String,
    historico_visto: Option<(Option<std::time::SystemTime>, u64)>,
    work_root: Option<WorkRoot>,
}

impl Disco {
    fn mandar(&self, r: RespostaIo) -> bool {
        let ok = self.saida.send(r).is_ok();
        acordar(&self.acordar);
        ok
    }

    fn arquivo(&self) -> ArquivoCanvas {
        ArquivoCanvas::novo(self.o.caminhos.canvas())
    }

    fn reler(&mut self) -> bool {
        let raiz = raiz_projeto(&self.o.dir_inicial);
        let bib = argos_core::squad::biblioteca(&self.o.caminhos.squads_globais(), Some(&raiz));
        let visto = format!("{bib:?}");
        if visto != self.squads_vistos {
            self.squads_vistos = visto;
            if !self.mandar(RespostaIo::Squads(bib)) {
                return false;
            }
        }
        let h = self.o.caminhos.historico();
        let sig = std::fs::metadata(&h)
            .ok()
            .map(|m| (m.modified().ok(), m.len()));
        if self.historico_visto != Some(sig.unwrap_or((None, 0))) {
            self.historico_visto = Some(sig.unwrap_or((None, 0)));
            if !self.mandar(RespostaIo::Historico(ler_historico(&h))) {
                return false;
            }
        }
        let wr = work_root(&self.o.env);
        if self.work_root.as_ref() != Some(&wr) {
            self.work_root = Some(wr.clone());
            if !self.mandar(RespostaIo::WorkRoot(wr)) {
                return false;
            }
        }
        true
    }

    fn rodar(mut self) {
        let _ = self.o.caminhos.garantir();
        // the coordinator's folder goes explicit in the request; a supervisor of 1.0 does not create it
        let _ = std::fs::create_dir_all(self.o.caminhos.coordenador());
        if !self.mandar(RespostaIo::Raiz(raiz_projeto(&self.o.dir_inicial))) {
            return;
        }
        if !self.mandar(RespostaIo::Canvas(self.arquivo().ler())) {
            return;
        }
        self.registro = Registro::carregar(&self.o.caminhos.adaptadores());
        let d = disponibilidades(&self.registro, &self.o.env);
        if !self.mandar(RespostaIo::Registro {
            registro: self.registro.clone(),
            disponibilidade: d,
        }) {
            return;
        }
        if !self.reler() {
            return;
        }
        loop {
            let p = match self.entrada.recv_timeout(RELER) {
                Ok(p) => p,
                Err(RecvTimeoutError::Timeout) => {
                    if !self.reler() {
                        return;
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => return,
            };
            let r = match p {
                PedidoIo::Gravar(c) => RespostaIo::Gravado {
                    r: self.arquivo().gravar(&c),
                    substituiu: false,
                },
                PedidoIo::Substituir(c) => RespostaIo::Gravado {
                    r: self.arquivo().substituir(&c),
                    substituiu: true,
                },
                PedidoIo::Restaurar => RespostaIo::Gravado {
                    r: self.arquivo().restaurar_ultima_boa(),
                    substituiu: true,
                },
                PedidoIo::Historico(e) => {
                    let _ = registrar_historico(&self.o.caminhos.historico(), &e);
                    continue;
                }
                PedidoIo::Recarregar {
                    adaptador,
                    mensagem,
                } => {
                    let arq = self
                        .o
                        .caminhos
                        .adaptadores()
                        .join(format!("{adaptador}.toml"));
                    let recarga = self.registro.recarregar(&arq);
                    RespostaIo::Recarregado {
                        registro: self.registro.clone(),
                        disponibilidade: disponibilidades(&self.registro, &self.o.env),
                        recarga,
                        mensagem,
                    }
                }
                PedidoIo::CriarWorkRoot => RespostaIo::WorkRootCriado(
                    criar_work_root(&self.o.env).map_err(|e| e.to_string()),
                ),
                PedidoIo::Branch { sessao, dir } => RespostaIo::Branch {
                    sessao,
                    branch: branch(Path::new(&dir)),
                },
                PedidoIo::MotivoDaQueda => {
                    let log = self.o.caminhos.estado.join("argos-serve.log");
                    let t = std::fs::read_to_string(log).unwrap_or_default();
                    RespostaIo::MotivoDaQueda(motivo_no_log(&t))
                }
            };
            if !self.mandar(r) {
                return;
            }
        }
    }
}

// ───────────────────────────────────────────────────────────────────────────── a fonte

/// O que um pedido em voo era, para entender a resposta.
#[derive(Clone, Debug)]
enum Pendente {
    Recrutar,
    Coordenador,
    Responder {
        sessao: String,
        resumo: String,
    },
    Decidir,
    /// Request to the team sent to the living coordinator: an error comes back in the conversation.
    PedidoAoTime,
    Testar {
        adaptador: String,
    },
    Convocar {
        squad: String,
    },
    /// Erro vira aviso.
    Avisar,
    /// Resposta ignorada (teclas, tamanho).
    Calar,
}

/// A fonte ligada ao supervisor.
pub struct FonteSupervisor {
    m: ModeloDoApp,
    o: OpcoesFonte,
    cliente: Cliente,
    rx: Receiver<EventoCliente>,
    io: Sender<PedidoIo>,
    io_rx: Receiver<RespostaIo>,
    telas: Telas,
    acordar: Acordar,
    pedidos: HashMap<u64, Pendente>,
    eventos: Vec<Evento>,
    mudou: bool,
    canvas_lido: bool,
    canvas_sujo: bool,
    gravando: bool,
    /// Revisão do canvas em disco (a última que gravamos ou lemos).
    revisao_disco: u64,
    /// O supervisor já mandou a lista de sessões desta conexão.
    lista_chegou: bool,
    conectou: bool,
    /// O supervisor anterior morreu neste instante; a faixa espera o novo ligar.
    morreu_em: Option<i64>,
    motivo_queda: String,
    /// Último tamanho pedido de cada sessão.
    tamanhos: HashMap<String, (u16, u16)>,
    /// Lines of the coordinator already in the conversation (session, instant, text), so the whole list that comes on
    /// reconnecting does not repeat the ones that came by event.
    falas_vistas: HashSet<(String, i64, String)>,
    /// What the owner sent to the coordinator and has not come back from the session file yet (already in the
    /// conversation).
    falas_locais: Vec<String>,
}

impl FonteSupervisor {
    /// Liga as três threads e devolve a fonte (a lista chega nos passos seguintes).
    pub fn abrir(o: OpcoesFonte, agora_ms: i64) -> FonteSupervisor {
        let acordar: Acordar = Arc::new(Mutex::new(None));
        let telas: Telas = Arc::new(Mutex::new(HashMap::new()));
        let mut oc = OpcoesCliente::novas(o.caminhos.clone(), "argos-app");
        oc.subir = o.subir.clone();
        oc.intervalo = o.intervalo;
        let (cliente, crx) = Cliente::iniciar(oc);
        let (tx, rx) = mpsc::channel();
        let al = Alimentador {
            cliente: cliente.clone(),
            entrada: crx,
            saida: tx,
            telas: telas.clone(),
            acordar: acordar.clone(),
            trechos: HashMap::new(),
            pintadas: HashSet::new(),
        };
        std::thread::Builder::new()
            .name("argos-app-alimentador".into())
            .spawn(move || al.rodar())
            .expect("feeder thread");
        let (io, io_entrada) = mpsc::channel();
        let (io_saida, io_rx) = mpsc::channel();
        let disco = Disco {
            o: o.clone(),
            entrada: io_entrada,
            saida: io_saida,
            acordar: acordar.clone(),
            registro: Registro::de_fabrica(),
            squads_vistos: String::new(),
            historico_visto: None,
            work_root: None,
        };
        std::thread::Builder::new()
            .name("argos-app-disco".into())
            .spawn(move || disco.rodar())
            .expect("disk thread");
        let mut m = ModeloDoApp::vazio(agora_ms);
        m.fuso_min = chrono::Local::now().offset().local_minus_utc() / 60;
        m.pasta_estado = o.caminhos.estado.clone();
        m.work_root = work_root(&o.env);
        m.versao = 1;
        FonteSupervisor {
            m,
            o,
            cliente,
            rx,
            io,
            io_rx,
            telas,
            acordar,
            pedidos: HashMap::new(),
            eventos: Vec::new(),
            mudou: true,
            canvas_lido: false,
            canvas_sujo: false,
            gravando: false,
            revisao_disco: 0,
            lista_chegou: false,
            conectou: false,
            morreu_em: None,
            motivo_queda: String::new(),
            tamanhos: HashMap::new(),
            falas_vistas: HashSet::new(),
            falas_locais: Vec::new(),
        }
    }

    /// O cliente do supervisor (os testes param e conferem por ele).
    pub fn cliente(&self) -> &Cliente {
        &self.cliente
    }

    fn pedir(&mut self, corpo: CorpoPedido, p: Pendente) {
        let id = self.cliente.pedir(corpo);
        self.pedidos.insert(id, p);
    }

    fn aviso(&mut self, codigo: argos_core::protocolo::CodigoErro, mensagem: impl Into<String>) {
        self.eventos.push(Evento::Erro {
            codigo,
            mensagem: mensagem.into(),
        });
    }

    // ── agentes ──────────────────────────────────────────────────────────────────────────────────────────

    fn novo_agente(&self, r: ResumoSessao) -> Agente {
        let a = self.m.registro.adaptador(&r.adaptador);
        Agente {
            retomavel: a
                .as_ref()
                .and_then(|a| a.iniciar.sessao.as_ref())
                .is_some_and(|s| !s.retomar.is_empty()),
            troca_modelo: a.as_ref().is_some_and(|a| a.trocar_modelo.is_some()),
            modelos: a.map(|a| a.modelos_troca().to_vec()).unwrap_or_default(),
            resumo: r,
            esforco: None,
            branch: None,
        }
    }

    /// Acrescenta ou atualiza o agente da sessão. Agente de prova fica fora.
    fn por_agente(&mut self, mut r: ResumoSessao) {
        if r.teste {
            return;
        }
        end_if_process_gone(&mut r);
        if r.coordenador {
            if !r.estado.estado.terminal() {
                if self.m.coordenador.sessao.as_deref() != Some(r.sessao.as_str()) {
                    self.pedir(
                        CorpoPedido::Conversa {
                            sessao: r.sessao.clone(),
                        },
                        Pendente::Calar,
                    );
                }
                self.m.coordenador.sessao = Some(r.sessao.clone());
            } else if self.m.coordenador.sessao.as_deref() == Some(r.sessao.as_str()) {
                self.m.coordenador.sessao = None;
            }
            self.estado_do_coordenador(&r.estado);
        }
        match self.m.agente_mut(&r.sessao) {
            Some(a) => a.resumo = r,
            None => {
                let (sessao, dir) = (r.sessao.clone(), r.dir.clone());
                let a = self.novo_agente(r);
                self.m.agentes.push(a);
                let _ = self.io.send(PedidoIo::Branch { sessao, dir });
            }
        }
        self.mudou = true;
    }

    fn estado_do_coordenador(&mut self, e: &EstadoAgente) {
        let c = &mut self.m.coordenador;
        c.estado = e.clone();
        c.lendo = match &e.estado {
            Estado::Iniciando => {
                Some(tr("Starting and reading the brief", "Subindo e lendo o brief").into())
            }
            Estado::Trabalhando => Some(tr("Thinking…", "Pensando…").into()),
            Estado::EsperandoVoce { pendencia } => Some(trf!(
                "Waiting for you in the decisions: {}",
                "Esperando você nas decisões: {}",
                pendencia.resumo.trim_end_matches(['.', ':'])
            )),
            _ => None,
        };
        if let Estado::Erro { motivo } | Estado::Encerrado { motivo } = &e.estado
            && c.conversa.last().is_some_and(|f| f.quem == Quem::Voce)
        {
            let em_ms = self.m.agora_ms;
            c.conversa.push(Fala {
                quem: Quem::Coordenador,
                em_ms,
                texto: trf!(
                    "I stopped: {motivo}. The next request starts me again.",
                    "Parei: {motivo}. O próximo pedido me sobe de novo."
                ),
            });
        }
    }

    fn encerrar_agente(&mut self, sessao: &str, motivo: &str, fica: bool) {
        let agora = self.m.agora_ms;
        if let Some(a) = self.m.agente_mut(sessao)
            && !a.resumo.estado.estado.terminal()
        {
            a.resumo.estado = EstadoAgente {
                estado: Estado::Encerrado {
                    motivo: motivo.to_owned(),
                },
                desde_ms: agora,
                ..a.resumo.estado.clone()
            };
            a.resumo.dispensando_ate_ms = None;
        }
        if self.m.canvas.marcar_encerrado(sessao, agora, fica) {
            self.canvas_sujo = true;
        }
        if self.m.coordenador.sessao.as_deref() == Some(sessao) {
            self.m.coordenador.sessao = None;
        }
        self.mudou = true;
    }

    /// Nó para cada agente vivo sem nó; agente encerrado para cada nó sem sessão.
    fn reconciliar_canvas(&mut self) {
        if !self.canvas_lido || !self.lista_chegou {
            return;
        }
        let agora = self.m.agora_ms;
        let sem_no: Vec<Agente> = self
            .m
            .agentes
            .iter()
            .filter(|a| !a.resumo.coordenador && !a.estado().estado.terminal())
            .filter(|a| self.m.canvas.no_da_sessao(a.id()).is_none())
            .cloned()
            .collect();
        // Ended while the app was closed: the node leaves for the History like the others.
        let ended: Vec<(String, i64)> = self
            .m
            .canvas
            .nos
            .iter()
            .filter_map(|n| n.agente())
            .filter(|n| n.encerrado_em_ms.is_none())
            .filter_map(|n| self.m.agente(&n.sessao))
            .filter(|a| a.estado().estado.terminal())
            .map(|a| (a.id().to_owned(), a.estado().desde_ms))
            .collect();
        for (session, at) in ended {
            self.m.canvas.marcar_encerrado(&session, at, false);
            self.canvas_sujo = true;
            self.mudou = true;
        }
        // Dismissed by the owner (this supervisor or an older one): it does not wait the 10 minutes.
        let dismissed: Vec<String> = self
            .m
            .canvas
            .nos
            .iter()
            .filter_map(|n| n.agente())
            .filter(|n| n.encerrado_em_ms.is_some() && !n.fica_ate_decidir)
            .filter_map(|n| self.m.agente(&n.sessao))
            .filter(|a| match &a.estado().estado {
                Estado::Encerrado { motivo } => motivo_de_dispensa(motivo),
                _ => false,
            })
            .map(|a| a.id().to_owned())
            .collect();
        for session in dismissed {
            self.tirar_do_canvas(&session);
        }
        for a in sem_no {
            let r = &a.resumo;
            self.m.canvas.adicionar_recrutado(
                format!("no-{}", r.sessao),
                NoAgente {
                    sessao: r.sessao.clone(),
                    nome: r.nome.clone(),
                    adaptador: r.adaptador.clone(),
                    projeto: r.projeto.clone(),
                    convocacao: r.convocacao.clone(),
                    ..Default::default()
                },
            );
            self.canvas_sujo = true;
            self.mudou = true;
        }
        let orfaos: Vec<NoAgente> = self
            .m
            .canvas
            .nos
            .iter()
            .filter_map(|n| n.agente())
            .filter(|n| self.m.agente(&n.sessao).is_none())
            .cloned()
            .collect();
        for n in orfaos {
            let motivo = if n.fica_ate_decidir {
                tr("The supervisor stopped", "O supervisor parou").to_owned()
            } else {
                tr("Ended outside this window", "Encerrado fora desta janela").to_owned()
            };
            let r = ResumoSessao {
                sessao: n.sessao.clone(),
                nome: n.nome.clone(),
                adaptador: n.adaptador.clone(),
                dir: self.o.dir_inicial.to_string_lossy().into_owned(),
                projeto: n.projeto.clone(),
                convocacao: n.convocacao.clone(),
                sessao_agente: None,
                pid: None,
                inicio_ms: n.encerrado_em_ms.unwrap_or(agora),
                estado: estado_agente(
                    Estado::Encerrado { motivo },
                    n.encerrado_em_ms.unwrap_or(agora),
                ),
                dispensando_ate_ms: None,
                coordenador: false,
                teste: false,
            };
            let a = self.novo_agente(r);
            self.m.agentes.push(a);
            if n.encerrado_em_ms.is_none() {
                self.m.canvas.marcar_encerrado(&n.sessao, agora, false);
                self.canvas_sujo = true;
            }
            self.mudou = true;
        }
    }

    /// Encerrados há 10 min saem do canvas para o Histórico.
    fn expirar(&mut self) {
        if !self.canvas_lido {
            return;
        }
        let saem = self.m.canvas.expirar_encerrados(self.m.agora_ms);
        if saem.is_empty() {
            return;
        }
        for n in saem {
            self.para_o_historico(n);
        }
    }

    /// A node that left the canvas goes to the History, and its agent with it.
    fn para_o_historico(&mut self, n: argos_core::canvas::No) {
        let TipoNo::Agente(no) = n.tipo else {
            return;
        };
        let a = self.m.agente(&no.sessao);
        let e = history_entry(&no, a.map(|a| &a.resumo), self.m.agora_ms);
        let _ = self.io.send(PedidoIo::Historico(e.clone()));
        self.m.historico.push(e);
        self.m.agentes.retain(|x| x.id() != no.sessao);
        travar(&self.telas).remove(&no.sessao);
        self.canvas_sujo = true;
        self.mudou = true;
    }

    /// Takes the node of an ended session off the canvas now, to the History.
    fn tirar_do_canvas(&mut self, sessao: &str) {
        let agora = self.m.agora_ms;
        // Ended here and now if the supervisor has not said so yet: the History needs the time.
        self.m.canvas.marcar_encerrado(sessao, agora, false);
        match self.m.canvas.no_da_sessao(sessao).map(|n| n.id.clone()) {
            Some(id) => {
                if let Some(n) = self.m.canvas.remover(&id) {
                    self.para_o_historico(n);
                }
            }
            None => {
                self.m.agentes.retain(|a| a.id() != sessao);
                self.mudou = true;
            }
        }
    }

    fn custos(&mut self) {
        let dia_ms = 86_400_000;
        let hoje = (self.m.agora_ms + i64::from(self.m.fuso_min) * 60_000).div_euclid(dia_ms);
        let do_dia = |t: i64| (t + i64::from(self.m.fuso_min) * 60_000).div_euclid(dia_ms) == hoje;
        let vivos = day_cost(self.m.agentes.iter().map(|a| &a.resumo), do_dia);
        let vistos: HashSet<&str> = self.m.agentes.iter().map(|a| a.id()).collect();
        let saidos: f64 = self
            .m
            .historico
            .iter()
            .filter(|e| do_dia(e.encerrado_em_ms) && !vistos.contains(e.sessao.as_str()))
            .filter_map(|e| e.custo_usd)
            .sum();
        let coordinators = || {
            let all = self.m.agentes.iter().map(|a| &a.resumo);
            all.filter(|r| r.coordenador && r.estado.custo_usd.is_some())
        };
        let coord = (coordinators().count() > 0).then(|| day_cost(coordinators(), do_dia));
        let novo = Custos {
            dia_usd: vivos + saidos,
            coordenador_usd: coord.or(self.m.coordenador.sessao.as_ref().map(|_| 0.0)),
            limite_usd: self.m.custos.limite_usd,
        };
        if novo != self.m.custos {
            self.m.custos = novo;
            self.mudou = true;
        }
        let usado = !self.m.canvas.nos.is_empty() || !self.m.historico.is_empty();
        if usado && !self.m.ja_usado {
            self.m.ja_usado = true;
            self.mudou = true;
        }
    }

    fn convocacao_viva(&self, c: ResumoConvocacao) -> ConvocacaoViva {
        let custo: f64 = c
            .membros
            .iter()
            .filter_map(|mb| mb.sessao.as_deref())
            .filter_map(|s| self.m.agente(s))
            .filter_map(|a| a.resumo.estado.custo_usd)
            .sum();
        ConvocacaoViva {
            id: c.convocacao,
            squad: c.squad,
            titulo: c.nome,
            inicio_ms: c.inicio_ms,
            custo_usd: custo,
            estimado_usd: c.orcamento_usd,
            nota: None,
            membros: c
                .membros
                .into_iter()
                .map(|mb| MembroConvocado {
                    aguarda: mb.bloqueio.clone().or_else(|| {
                        (!mb.aguarda.is_empty() && mb.sessao.is_none())
                            .then(|| trf!("Waiting for {}", "Aguarda {}", mb.aguarda.join(", ")))
                    }),
                    papel: mb.papel,
                    sessao: mb.sessao,
                    entregue: mb.entregue,
                })
                .collect(),
        }
    }

    // ── o que chega do supervisor ─────────────────────────────────────────────────────────────────────

    /// O supervisor anterior morreu: os agentes dele encerraram (ficam no canvas até o dono decidir).
    fn supervisor_morreu(&mut self, agora: i64) {
        self.morreu_em = Some(agora);
        self.motivo_queda = String::new();
        let _ = self.io.send(PedidoIo::MotivoDaQueda);
        let vivos: Vec<String> = self
            .m
            .agentes
            .iter()
            .filter(|a| !a.estado().estado.terminal())
            .map(|a| a.id().to_owned())
            .collect();
        for s in vivos {
            self.encerrar_agente(&s, tr("The supervisor stopped", "O supervisor parou"), true);
        }
        self.m.dispensas.clear();
        self.m.convocacoes.clear();
        self.m.propostas.clear();
        self.m.coordenador.proposta_na_conversa = None;
    }

    fn do_cliente(&mut self, ev: EventoCliente) {
        let agora = self.m.agora_ms;
        match ev {
            EventoCliente::Conectado { novo, .. } => {
                // Outro supervisor sem a queda vista (o anterior caiu e outro subiu antes da nossa conferência):
                // os agentes do anterior morreram com ele.
                if novo && self.conectou && self.morreu_em.is_none() {
                    self.supervisor_morreu(agora);
                }
                let estava = self.m.supervisor.clone();
                self.lista_chegou = false;
                self.m.supervisor = match self.morreu_em {
                    Some(em_ms) => EstadoSupervisor::Morreu {
                        em_ms,
                        motivo: self.motivo_queda.clone(),
                    },
                    None => EstadoSupervisor::Conectado,
                };
                if matches!(estava, EstadoSupervisor::NaoResponde { .. }) && !novo {
                    self.eventos.push(Evento::SupervisorVoltou);
                }
                self.conectou = true;
                // os tamanhos pedidos antes o cliente reenvia sozinho
            }
            EventoCliente::NaoResponde { .. } => {
                if !matches!(self.m.supervisor, EstadoSupervisor::NaoResponde { .. }) {
                    self.m.supervisor = EstadoSupervisor::NaoResponde {
                        desde_ms: agora,
                        proxima_tentativa_ms: agora + self.o.intervalo.as_millis() as i64,
                    };
                }
            }
            EventoCliente::SupervisorMorreu { pid_anterior } => {
                if pid_anterior.is_some() || self.conectou {
                    self.supervisor_morreu(agora);
                }
                self.m.supervisor = EstadoSupervisor::Conectando;
            }
            EventoCliente::Subindo => {
                if !matches!(self.m.supervisor, EstadoSupervisor::NaoSubiu { .. }) {
                    self.m.supervisor = EstadoSupervisor::Conectando;
                }
            }
            EventoCliente::FalhaAoSubir { mensagem } => {
                self.m.supervisor = EstadoSupervisor::NaoSubiu {
                    motivo: mensagem.lines().next().unwrap_or_default().to_owned(),
                    log: mensagem,
                };
            }
            EventoCliente::Resposta { id, corpo } => self.resposta(id, corpo),
            EventoCliente::Evento(c) => self.evento(c),
        }
        self.mudou = true;
    }

    fn resposta(&mut self, id: u64, corpo: CorpoServidor) {
        let p = self.pedidos.remove(&id);
        match corpo {
            CorpoServidor::Sessoes { sessoes } => {
                let ids: HashSet<String> = sessoes.iter().map(|s| s.sessao.clone()).collect();
                for s in sessoes {
                    self.por_agente(s);
                }
                // Quem o app conhecia vivo e o supervisor não lista mais encerrou.
                let sumiram: Vec<String> = self
                    .m
                    .agentes
                    .iter()
                    .filter(|a| !ids.contains(a.id()) && !a.estado().estado.terminal())
                    .map(|a| a.id().to_owned())
                    .collect();
                for s in sumiram {
                    self.encerrar_agente(
                        &s,
                        tr("Left the supervisor", "Saiu do supervisor"),
                        false,
                    );
                }
                self.lista_chegou = true;
                self.reconciliar_canvas();
            }
            CorpoServidor::Propostas { propostas } => {
                self.m.propostas = propostas;
                if let Some(id) = &self.m.coordenador.proposta_na_conversa
                    && !self.m.propostas.iter().any(|p| &p.id == id)
                {
                    self.m.coordenador.proposta_na_conversa = None;
                }
            }
            CorpoServidor::Convocacoes { convocacoes } => {
                self.m.convocacoes = convocacoes
                    .into_iter()
                    .map(|c| self.convocacao_viva(c))
                    .collect();
            }
            CorpoServidor::Erro { codigo, mensagem } => match p {
                Some(Pendente::Calar) => {}
                Some(Pendente::Testar { adaptador }) => self.eventos.push(Evento::TesteRecusado {
                    adaptador,
                    mensagem,
                }),
                Some(Pendente::Convocar { squad }) => self
                    .eventos
                    .push(Evento::ConvocacaoFalhou { squad, mensagem }),
                Some(Pendente::Coordenador | Pendente::PedidoAoTime) => {
                    let em_ms = self.m.agora_ms;
                    self.m.coordenador.lendo = None;
                    self.m.coordenador.conversa.push(Fala {
                        quem: Quem::Coordenador,
                        em_ms,
                        texto: trf!("I did not start: {mensagem}", "Não subi: {mensagem}"),
                    });
                }
                _ => self.aviso(codigo, mensagem),
            },
            CorpoServidor::Conversa { sessao, falas } => self.falas_do_coordenador(&sessao, falas),
            CorpoServidor::NaFila { motivo, .. } => {
                if matches!(p, Some(Pendente::Coordenador | Pendente::PedidoAoTime)) {
                    let motivo = primeira_minuscula(motivo.trim_end_matches('.'));
                    self.m.coordenador.lendo = Some(trf!(
                        "Your request waits: {motivo}",
                        "Seu pedido espera: {motivo}"
                    ));
                }
            }
            CorpoServidor::Recrutado { sessao } => match p {
                Some(Pendente::Coordenador) => {
                    self.m.coordenador.sessao = Some(sessao);
                }
                _ => self.eventos.push(Evento::Recrutado { sessao }),
            },
            CorpoServidor::Ok => {
                if let Some(Pendente::Responder { sessao, resumo }) = p {
                    self.m.ultima_resposta_ms = Some(self.m.agora_ms);
                    self.eventos.push(Evento::Respondido {
                        sessao: Some(sessao),
                        resumo,
                    });
                }
            }
            CorpoServidor::Executado { sessoes, mensagem } => match p {
                Some(Pendente::Convocar { squad }) => {
                    let convocacao = sessoes
                        .iter()
                        .find_map(|s| self.m.agente(s).and_then(|a| a.resumo.convocacao.clone()));
                    self.eventos.push(Evento::Convocado {
                        squad,
                        convocacao,
                        mensagem,
                    });
                }
                Some(Pendente::Decidir) => {
                    self.m.ultima_resposta_ms = Some(self.m.agora_ms);
                    self.eventos.push(Evento::Respondido {
                        sessao: None,
                        resumo: mensagem,
                    });
                }
                _ => {}
            },
            CorpoServidor::TesteIniciado { teste, sessao } => {
                let adaptador = match p {
                    Some(Pendente::Testar { adaptador }) => adaptador,
                    _ => String::new(),
                };
                self.eventos.push(Evento::TesteIniciado {
                    adaptador,
                    teste,
                    sessao,
                });
            }
            // Dispensando e Desfeito chegam também como eventos gerais: ficam por lá.
            _ => {}
        }
    }

    fn evento(&mut self, c: CorpoServidor) {
        match c {
            CorpoServidor::Conversa { sessao, falas } => self.falas_do_coordenador(&sessao, falas),
            CorpoServidor::Estado { sessao, estado } => {
                if let Some(a) = self.m.agente_mut(&sessao) {
                    a.resumo.estado = estado.clone();
                    if a.resumo.coordenador {
                        self.estado_do_coordenador(&estado);
                    }
                }
            }
            CorpoServidor::SessaoNova { sessao } => {
                self.por_agente(sessao);
                self.reconciliar_canvas();
            }
            CorpoServidor::SessaoEncerrada { sessao, motivo } => {
                let dispensado = self.m.dispensas.iter().any(|d| d.sessao == sessao);
                self.m.dispensas.retain(|d| d.sessao != sessao);
                self.encerrar_agente(&sessao, &motivo, false);
                if dispensado || motivo_de_dispensa(&motivo) {
                    self.m.dispensados_hoje += u32::from(dispensado);
                    // The owner dismissed it and the 5 s to undo are over: it leaves for the History now.
                    if self.canvas_lido {
                        self.tirar_do_canvas(&sessao);
                    }
                    if dispensado {
                        self.eventos.push(Evento::Encerrado { sessao });
                    }
                }
            }
            CorpoServidor::PropostaNova { proposta } => self.proposta_nova(proposta),
            CorpoServidor::PropostaDecidida { proposta, .. } => {
                self.m.propostas.retain(|p| p.id != proposta);
                if self.m.coordenador.proposta_na_conversa.as_deref() == Some(proposta.as_str()) {
                    self.m.coordenador.proposta_na_conversa = None;
                }
            }
            CorpoServidor::Enquadrar { alvo } => self.eventos.push(Evento::Enquadrar(alvo)),
            CorpoServidor::AdaptadorRecarregado {
                adaptador,
                mensagem,
                erro,
            } => {
                let mensagem = match erro {
                    Some(e) => format!("{mensagem}: {e}"),
                    None => mensagem,
                };
                let _ = self.io.send(PedidoIo::Recarregar {
                    adaptador,
                    mensagem,
                });
            }
            CorpoServidor::Dispensando {
                sessao,
                token,
                ate_ms,
            } => {
                if !self.m.dispensas.iter().any(|d| d.token == token) {
                    self.m.dispensas.retain(|d| d.sessao != sessao);
                    self.m.dispensas.push(Dispensa {
                        sessao: sessao.clone(),
                        token: token.clone(),
                        ate_ms,
                    });
                    if let Some(a) = self.m.agente_mut(&sessao) {
                        a.resumo.dispensando_ate_ms = Some(ate_ms);
                    }
                    self.eventos.push(Evento::Dispensando {
                        sessao,
                        token,
                        ate_ms,
                    });
                }
            }
            CorpoServidor::Desfeito { sessao } => {
                self.m.dispensas.retain(|d| d.sessao != sessao);
                if let Some(a) = self.m.agente_mut(&sessao) {
                    a.resumo.dispensando_ate_ms = None;
                }
                self.eventos.push(Evento::Desfeito { sessao });
            }
            CorpoServidor::PassoDoTeste { teste, passo } => {
                self.eventos.push(Evento::PassoDoTeste { teste, passo })
            }
            CorpoServidor::FimDoTeste {
                teste,
                ok,
                duracao_ms,
                custo_usd,
                mensagem,
                ..
            } => self.eventos.push(Evento::FimDoTeste {
                teste,
                ok,
                duracao_ms,
                custo_usd,
                mensagem,
            }),
            CorpoServidor::ConvocacaoMudou { convocacao } => {
                let v = self.convocacao_viva(convocacao);
                match self.m.convocacoes.iter_mut().find(|c| c.id == v.id) {
                    Some(c) => *c = v,
                    None => self.m.convocacoes.push(v),
                }
            }
            CorpoServidor::ConvocacaoTerminou { convocacao } => {
                self.m.convocacoes.retain(|c| c.id != convocacao);
            }
            _ => {}
        }
    }

    fn proposta_nova(&mut self, p: PropostaAberta) {
        if self.m.propostas.iter().any(|x| x.id == p.id) {
            return;
        }
        let do_coordenador = p.autor.is_some() && p.autor == self.m.coordenador.sessao;
        let pedido_aberto = self
            .m
            .coordenador
            .conversa
            .last()
            .is_some_and(|f| f.quem == Quem::Voce);
        if do_coordenador {
            let em_ms = self.m.agora_ms;
            self.m.coordenador.conversa.push(Fala {
                quem: Quem::Coordenador,
                em_ms,
                texto: trf!(
                    "I propose: {}. Nothing happens before your ok.",
                    "Proponho: {}. Nada acontece antes do seu ok.",
                    p.proposta.resumo()
                ),
            });
            if pedido_aberto && self.m.coordenador.proposta_na_conversa.is_none() {
                self.m.coordenador.proposta_na_conversa = Some(p.id.clone());
            }
        }
        self.m.propostas.push(p);
    }

    fn do_disco(&mut self, r: RespostaIo) {
        match r {
            RespostaIo::Canvas(l) => {
                self.canvas_lido = true;
                match l {
                    LeituraCanvas::Vazio => {}
                    LeituraCanvas::Ok(c) => {
                        self.revisao_disco = c.revisao;
                        self.m.canvas = c;
                    }
                    LeituraCanvas::Ilegivel { erro, ultima_boa } => {
                        self.m.situacao_canvas = SituacaoCanvas::Ilegivel {
                            erro,
                            ultima_boa: ultima_boa.map(Box::new),
                        };
                    }
                    LeituraCanvas::VersaoMaior { versao } => {
                        self.m.situacao_canvas = SituacaoCanvas::VersaoMaior { versao };
                    }
                }
                self.reconciliar_canvas();
            }
            RespostaIo::Gravado { r, substituiu } => {
                self.gravando = false;
                match r {
                    Ok(novo) => {
                        self.revisao_disco = novo.revisao;
                        if substituiu {
                            // a versão escolhida pelo dono, mais os vivos que ela não tem
                            let mut c = novo;
                            for n in &self.m.canvas.nos {
                                if n.agente().is_some() && c.no(&n.id).is_none() {
                                    c.nos.push(n.clone());
                                }
                            }
                            self.m.canvas = c;
                            self.m.situacao_canvas = SituacaoCanvas::Ok;
                            self.reconciliar_canvas();
                        } else {
                            self.m.canvas.revisao = novo.revisao;
                        }
                        if matches!(self.m.situacao_canvas, SituacaoCanvas::ErroGravacao { .. }) {
                            self.m.situacao_canvas = SituacaoCanvas::Ok;
                        }
                        self.eventos.push(Evento::CanvasGravado {
                            revisao: self.revisao_disco,
                        });
                    }
                    Err(ErroGravacao::Conflito { minha, em_disco }) => {
                        self.m.situacao_canvas = SituacaoCanvas::Conflito { minha, em_disco };
                    }
                    Err(ErroGravacao::DiscoIlegivel { erro }) => {
                        self.m.situacao_canvas = SituacaoCanvas::Ilegivel {
                            erro,
                            ultima_boa: None,
                        };
                    }
                    Err(ErroGravacao::VersaoMaior { versao }) => {
                        self.m.situacao_canvas = SituacaoCanvas::VersaoMaior { versao };
                    }
                    Err(ErroGravacao::Io(mensagem)) => {
                        self.m.situacao_canvas = SituacaoCanvas::ErroGravacao { mensagem };
                    }
                }
            }
            RespostaIo::Registro {
                registro,
                disponibilidade,
            } => {
                self.m.registro = registro;
                self.m.disponibilidade = disponibilidade;
                self.coordenador_disponivel();
                for a in &mut self.m.agentes {
                    let ad = self.m.registro.adaptador(&a.resumo.adaptador);
                    a.troca_modelo = ad.as_ref().is_some_and(|x| x.trocar_modelo.is_some());
                    a.modelos = ad
                        .as_ref()
                        .map(|x| x.modelos_troca().to_vec())
                        .unwrap_or_default();
                    a.retomavel = ad
                        .as_ref()
                        .and_then(|x| x.iniciar.sessao.as_ref())
                        .is_some_and(|s| !s.retomar.is_empty());
                }
            }
            RespostaIo::Recarregado {
                registro,
                disponibilidade,
                recarga,
                mensagem,
            } => {
                self.do_disco(RespostaIo::Registro {
                    registro,
                    disponibilidade,
                });
                self.eventos
                    .push(Evento::AdaptadorRecarregado { recarga, mensagem });
            }
            RespostaIo::Squads(s) => self.m.squads = s,
            RespostaIo::Historico(h) => self.m.historico = h,
            RespostaIo::WorkRoot(w) => self.m.work_root = w,
            RespostaIo::WorkRootCriado(r) => match r {
                Ok(p) => {
                    self.m.work_root = WorkRoot::Presente(p.clone());
                    self.eventos.push(Evento::WorkRootCriado {
                        caminho: p.display().to_string(),
                    });
                }
                Err(e) => self.aviso(
                    argos_core::protocolo::CodigoErro::Interno,
                    trf!(
                        "Could not create the Hades-Core folder: {e}",
                        "Não deu para criar a pasta do Hades-Core: {e}"
                    ),
                ),
            },
            RespostaIo::Branch { sessao, branch } => {
                if let Some(a) = self.m.agente_mut(&sessao) {
                    a.branch = branch;
                }
            }
            RespostaIo::Raiz(r) => self.m.raiz_projeto = Some(r),
            RespostaIo::MotivoDaQueda(m) => {
                self.motivo_queda = m.clone();
                if let EstadoSupervisor::Morreu { motivo, .. } = &mut self.m.supervisor {
                    *motivo = m;
                }
            }
        }
        self.mudou = true;
    }

    /// Lines of the coordinator's conversation read from its session file: what the owner sent (without the brief) and
    /// what it answered. What the app already put in the conversation when sending is not repeated.
    fn falas_do_coordenador(&mut self, sessao: &str, falas: Vec<FalaConversa>) {
        let do_coordenador = self.m.coordenador.sessao.as_deref() == Some(sessao)
            || self.m.agente(sessao).is_some_and(|a| a.resumo.coordenador);
        if !do_coordenador {
            return;
        }
        for f in falas {
            if !self
                .falas_vistas
                .insert((sessao.to_owned(), f.em_ms, f.texto.clone()))
            {
                continue;
            }
            let (quem, texto) = match f.quem {
                QuemFala::Dono => {
                    let Some(t) = argos_sessao::fala_do_dono(&f.texto) else {
                        continue;
                    };
                    let t = t.trim().to_owned();
                    if let Some(i) = self.falas_locais.iter().position(|l| *l == t) {
                        self.falas_locais.remove(i);
                        continue;
                    }
                    (Quem::Voce, t)
                }
                QuemFala::Agente => (Quem::Coordenador, f.texto),
            };
            self.m.coordenador.conversa.push(Fala {
                quem,
                em_ms: f.em_ms,
                texto,
            });
        }
        self.mudou = true;
    }

    /// O coordenador tem adaptador pronto? Sem ele, a coluna diz por quê.
    fn coordenador_disponivel(&mut self) {
        let id = &self.o.coordenador;
        let motivo = match (self.m.registro.entrada(id), self.m.disponibilidade.get(id)) {
            (None, _) => Some(trf!(
                "The coordinator uses the {id} adapter, which does not exist here. See Adapters.",
                "O coordenador usa o adaptador {id}, que não existe aqui. Veja Adaptadores."
            )),
            (Some(e), _) if e.adaptador.is_none() => Some(trf!(
                "The coordinator uses the {id} adapter, which does not load. See Adapters.",
                "O coordenador usa o adaptador {id}, que não carrega. Veja Adaptadores."
            )),
            (_, Some(Disponibilidade::Indisponivel { motivo })) => Some(trf!(
                "The coordinator uses {id}, which is not ready: {}.",
                "O coordenador usa o {id}, que não está pronto: {}.",
                motivo.trim_end_matches('.')
            )),
            _ => None,
        };
        self.m.coordenador.indisponivel = motivo;
    }

    fn pedir_ao_time(&mut self, texto: String) {
        let agora = self.m.agora_ms;
        self.m.coordenador.conversa.push(Fala {
            quem: Quem::Voce,
            em_ms: agora,
            texto: texto.clone(),
        });
        if let Some(m) = self.m.coordenador.indisponivel.clone() {
            self.m.coordenador.conversa.push(Fala {
                quem: Quem::Coordenador,
                em_ms: agora,
                texto: m,
            });
            return;
        }
        if !self.m.supervisor.ligado() {
            self.m.coordenador.conversa.push(Fala {
                quem: Quem::Coordenador,
                em_ms: agora,
                texto: tr(
                    "The supervisor is not on; send it again when it is back.",
                    "O supervisor não está ligado; mande de novo quando ele voltar.",
                )
                .into(),
            });
            return;
        }
        self.falas_locais.push(texto.trim().to_owned());
        match self.m.coordenador.sessao.clone() {
            Some(s) => self.pedir(
                CorpoPedido::MandarPrompt { sessao: s, texto },
                Pendente::PedidoAoTime,
            ),
            None => {
                self.m.coordenador.lendo = Some(trf!(
                    "Starting the coordinator ({})",
                    "Subindo o coordenador ({})",
                    self.o.coordenador
                ));
                let projeto = raiz_projeto(&self.o.dir_inicial);
                let pedido = PedidoRecrutar {
                    adaptador: self.o.coordenador.clone(),
                    // its own folder, never the one the app was opened from (explicit, so an older supervisor works too)
                    dir: self.o.caminhos.coordenador().to_string_lossy().into_owned(),
                    prompt_inicial: Some(argos_sessao::prompt_coordenador(
                        Some(&texto),
                        Some(&projeto.to_string_lossy()),
                    )),
                    nome: Some(tr("Coordinator", "Coordenador").into()),
                    ..Default::default()
                };
                self.pedir(CorpoPedido::Coordenador { pedido }, Pendente::Coordenador);
            }
        }
    }

    fn executar(&mut self, c: Comando) {
        let ligado = self.m.supervisor.ligado();
        match c {
            Comando::Recrutar(p) => {
                self.pedir(CorpoPedido::Recrutar { pedido: p }, Pendente::Recrutar)
            }
            Comando::MandarPrompt { sessao, texto } => self.pedir(
                CorpoPedido::MandarPrompt { sessao, texto },
                Pendente::Avisar,
            ),
            Comando::PedirAoTime { texto } => self.pedir_ao_time(texto),
            Comando::Escrever { sessao, bytes } => {
                if ligado {
                    self.pedir(
                        CorpoPedido::Escrever {
                            sessao,
                            bytes: argos_core::protocolo::Bytes(bytes),
                        },
                        Pendente::Calar,
                    );
                }
            }
            Comando::Redimensionar {
                sessao,
                colunas,
                linhas,
            } => {
                let (colunas, linhas) = (colunas.clamp(2, 1000), linhas.clamp(2, 500));
                if let Some(t) = travar(&self.telas).get(&sessao) {
                    t.redimensionar(linhas, colunas);
                }
                if self.tamanhos.get(&sessao) != Some(&(colunas, linhas)) {
                    self.tamanhos.insert(sessao.clone(), (colunas, linhas));
                    self.pedir(
                        CorpoPedido::Redimensionar {
                            sessao,
                            colunas,
                            linhas,
                        },
                        Pendente::Calar,
                    );
                }
            }
            Comando::Responder {
                sessao,
                pendencia,
                escolha,
            } => {
                let resumo = resumo_da_escolha(&self.m, &sessao, &escolha);
                self.pedir(
                    CorpoPedido::Responder {
                        sessao: sessao.clone(),
                        pendencia,
                        escolha,
                        quem: None,
                    },
                    Pendente::Responder { sessao, resumo },
                );
            }
            Comando::Dispensar { sessao } => {
                self.pedir(CorpoPedido::Dispensar { sessao }, Pendente::Avisar)
            }
            Comando::Desfazer { token } => {
                self.pedir(CorpoPedido::Desfazer { token }, Pendente::Avisar)
            }
            Comando::TrocarModelo { sessao, modelo } => self.pedir(
                CorpoPedido::TrocarModelo { sessao, modelo },
                Pendente::Avisar,
            ),
            Comando::DecidirProposta { proposta, escolha } => {
                self.m.propostas.retain(|p| p.id != proposta);
                if self.m.coordenador.proposta_na_conversa.as_deref() == Some(proposta.as_str()) {
                    self.m.coordenador.proposta_na_conversa = None;
                }
                if let Escolha::Mudar(t) = &escolha {
                    let em_ms = self.m.agora_ms;
                    self.m.coordenador.conversa.push(Fala {
                        quem: Quem::Voce,
                        em_ms,
                        texto: t.clone(),
                    });
                }
                self.pedir(
                    CorpoPedido::DecidirProposta { proposta, escolha },
                    Pendente::Decidir,
                );
            }
            Comando::GravarCanvas(c) => {
                let mut c = *c;
                c.revisao = self.revisao_disco;
                self.m.canvas = c;
                self.canvas_sujo = true;
            }
            Comando::SubstituirCanvas(c) => {
                self.gravando = true;
                let _ = self.io.send(PedidoIo::Substituir(*c));
            }
            Comando::RestaurarUltimaBoa => {
                self.gravando = true;
                let _ = self.io.send(PedidoIo::Restaurar);
            }
            Comando::TentarSupervisor => {
                if matches!(self.m.supervisor, EstadoSupervisor::NaoSubiu { .. }) {
                    self.m.supervisor = EstadoSupervisor::Conectando;
                }
                self.cliente.tentar_agora();
            }
            Comando::CriarWorkRoot => {
                let _ = self.io.send(PedidoIo::CriarWorkRoot);
            }
            Comando::TirarDoCanvas { sessao } => self.tirar_do_canvas(&sessao),
            Comando::TestarAdaptador { adaptador } => self.pedir(
                CorpoPedido::TestarAdaptador {
                    adaptador: adaptador.clone(),
                    dir: None,
                },
                Pendente::Testar { adaptador },
            ),
            Comando::UseCoordinator { adapter } => {
                self.o.coordenador = adapter;
                self.coordenador_disponivel();
            }
            Comando::PararTeste { teste } => {
                self.pedir(CorpoPedido::PararTeste { teste }, Pendente::Calar)
            }
            Comando::Convocar { squad, tarefa, dir } => self.pedir(
                CorpoPedido::Executar {
                    proposta: Proposta::Convocar {
                        squad: squad.clone(),
                        tarefa,
                        dir,
                        branch: None,
                        referencias: Vec::new(),
                    },
                },
                Pendente::Convocar { squad },
            ),
        }
        self.mudou = true;
    }

    /// A faixa de "morreu" fica enquanto houver encerrado esperando o dono decidir.
    fn conferir_morreu(&mut self) {
        if let EstadoSupervisor::Morreu { .. } = self.m.supervisor {
            let resta = self
                .m
                .canvas
                .nos
                .iter()
                .filter_map(|n| n.agente())
                .any(|a| a.fica_ate_decidir);
            if !resta {
                self.m.supervisor = EstadoSupervisor::Conectado;
                self.morreu_em = None;
                self.mudou = true;
            }
        }
    }
}

fn resumo_da_escolha(m: &ModeloDoApp, sessao: &str, escolha: &Escolha) -> String {
    m.agente(sessao)
        .and_then(|a| match &a.estado().estado {
            Estado::EsperandoVoce { pendencia } => pendencia
                .opcoes
                .iter()
                .find(|o| &o.escolha == escolha)
                .map(|o| o.rotulo.lines().next().unwrap_or_default().to_owned()),
            _ => None,
        })
        .unwrap_or_else(|| escolha.descricao())
}

impl Fonte for FonteSupervisor {
    fn modelo(&self) -> &ModeloDoApp {
        &self.m
    }

    fn tela(&self, sessao: &str) -> Option<TelaDoTerminal> {
        if let Some(t) = travar(&self.telas).get(sessao) {
            return Some(t.clone());
        }
        // Nó de quem já saiu do supervisor: uma tela vazia, só leitura.
        self.m.agente(sessao).map(|_| {
            travar(&self.telas)
                .entry(sessao.to_owned())
                .or_insert_with(|| TelaDoTerminal::nova(24, 80))
                .clone()
        })
    }

    fn enviar(&mut self, c: Comando) {
        self.executar(c);
    }

    fn passo(&mut self, agora_ms: i64) -> Passo {
        if agora_ms / 1000 != self.m.agora_ms / 1000 {
            self.mudou = true;
        }
        self.m.agora_ms = agora_ms.max(self.m.agora_ms);
        while let Ok(ev) = self.rx.try_recv() {
            self.do_cliente(ev);
        }
        while let Ok(r) = self.io_rx.try_recv() {
            self.do_disco(r);
        }
        if let EstadoSupervisor::NaoResponde {
            proxima_tentativa_ms,
            ..
        } = &mut self.m.supervisor
            && self.m.agora_ms >= *proxima_tentativa_ms
        {
            *proxima_tentativa_ms += self.o.intervalo.as_millis() as i64;
            self.mudou = true;
        }
        self.expirar();
        self.custos();
        self.conferir_morreu();
        if self.canvas_sujo
            && !self.gravando
            && self.canvas_lido
            && matches!(
                self.m.situacao_canvas,
                SituacaoCanvas::Ok | SituacaoCanvas::ErroGravacao { .. }
            )
        {
            self.canvas_sujo = false;
            self.gravando = true;
            let mut c = self.m.canvas.clone();
            c.revisao = self.revisao_disco;
            let _ = self.io.send(PedidoIo::Gravar(c));
        }
        let mudou = std::mem::take(&mut self.mudou);
        if mudou {
            self.m.versao += 1;
        }
        Passo {
            mudou,
            eventos: std::mem::take(&mut self.eventos),
        }
    }

    fn ao_acordar(&mut self, f: Arc<dyn Fn() + Send + Sync>) {
        *travar(&self.acordar) = Some(f);
    }

    fn encerrar(&mut self) {
        // The canvas not yet on disk is written now, directly (the disk thread may already be stopping).
        if self.canvas_sujo && self.canvas_lido {
            self.canvas_sujo = false;
            let mut c = self.m.canvas.clone();
            c.revisao = self.revisao_disco;
            let _ = ArquivoCanvas::novo(self.o.caminhos.canvas()).gravar(&c);
        }
        self.cliente.encerrar();
    }
}

impl Drop for FonteSupervisor {
    fn drop(&mut self) {
        // Also when a host (the Hades panel) drops the view: the pending canvas is saved and the connection closed. The
        // supervisor and the agents stay alive.
        self.encerrar();
    }
}

/// What the agents known to the app cost today, with the coordinator. One that ended on another day does not count.
fn day_cost<'a>(
    agents: impl Iterator<Item = &'a ResumoSessao>,
    is_today: impl Fn(i64) -> bool,
) -> f64 {
    agents
        .filter(|r| !r.estado.estado.terminal() || is_today(r.estado.desde_ms))
        .filter_map(|r| r.estado.custo_usd)
        .sum()
}

/// The reason a supervisor gives for a session the owner dismissed, in either language (and older versions).
fn motivo_de_dispensa(motivo: &str) -> bool {
    let m = motivo.trim().to_lowercase();
    m == "dismissed" || m == "dispensado"
}

/// The line of the History for a node that leaves the canvas.
fn history_entry(node: &NoAgente, r: Option<&ResumoSessao>, now_ms: i64) -> EntradaHistorico {
    EntradaHistorico {
        sessao: node.sessao.clone(),
        nome: node.nome.clone(),
        adaptador: node.adaptador.clone(),
        projeto: node.projeto.clone(),
        convocacao: node.convocacao.clone(),
        sessao_agente: r.and_then(|r| r.sessao_agente.clone()),
        inicio_ms: r.map(|r| r.inicio_ms),
        encerrado_em_ms: node.encerrado_em_ms.unwrap_or(now_ms),
        motivo: match r.map(|r| &r.estado.estado) {
            Some(Estado::Encerrado { motivo } | Estado::Erro { motivo }) => motivo.clone(),
            _ => tr("ended", "encerrado").into(),
        },
        custo_usd: r.and_then(|r| r.estado.custo_usd),
        resumo: r.and_then(|r| r.estado.ultima_resposta.clone()),
    }
}

/// The supervisor lists a session for a while after its process ended, and one that failed still says "error". There is
/// nobody left to dismiss: it is an ended agent, as when the app sees the end happen. An error with the process alive
/// stays an error. Supervisors before 0.3.1 keep the pid of an ended process, so theirs still show as errors.
fn end_if_process_gone(r: &mut ResumoSessao) {
    if r.pid.is_none()
        && let Estado::Erro { motivo } = &r.estado.estado
    {
        r.estado.estado = Estado::Encerrado {
            motivo: motivo.clone(),
        };
    }
}

/// The reason with a lowercase first letter, to follow a colon.
fn primeira_minuscula(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trecho_vira_bytes_que_repintam_a_grade() {
        let t = TrechoTela {
            sessao: "s".into(),
            colunas: 20,
            linhas: vec![
                vec![Pedaco {
                    texto: "olá".into(),
                    estilo: Estilo {
                        frente: Cor::Indice(1),
                        negrito: true,
                        ..Default::default()
                    },
                }],
                vec![Pedaco {
                    texto: "$ ".into(),
                    estilo: Estilo::default(),
                }],
            ],
            cursor: Some((1, 2)),
            rolagem_max: 0,
            historico: vec![],
        };
        let tela = TelaDoTerminal::nova(2, 20);
        tela.alimentar(b"lixo antigo");
        tela.alimentar(&pintar_trecho(&t));
        assert_eq!(tela.ultimas_linhas(5), vec!["olá", "$"]);
        tela.com(|s| {
            assert_eq!(s.cursor_position(), (1, 2));
            let c = s.cell(0, 0).unwrap();
            assert!(c.bold());
            assert_eq!(c.fgcolor(), vt100::Color::Idx(1));
        });
    }

    #[test]
    fn the_history_goes_to_the_scrollback_in_order_and_only_once() {
        let line = |t: &str| {
            vec![Pedaco {
                texto: t.into(),
                estilo: Estilo::default(),
            }]
        };
        // Fewer, as many and more history lines than the screen has.
        for n in [1usize, 2, 3, 7] {
            let history: Vec<String> = (0..n).map(|i| format!("h{i}")).collect();
            let t = TrechoTela {
                sessao: "s".into(),
                colunas: 4,
                linhas: vec![line("full"), line("b"), line("$ ")],
                cursor: Some((2, 2)),
                rolagem_max: n as u32,
                historico: history.iter().map(|h| line(h)).collect(),
            };
            let grid = TelaDoTerminal::nova(24, 80);
            grid.alimentar(b"stale\r\n\x1b[?2004h");
            // Twice: a resync repaints, it does not repeat the history.
            for _ in 0..2 {
                grid.repaint(3, 4, &pintar_trecho(&t));
            }
            assert_eq!(grid.ultimas_linhas(5), ["full", "b", "$"], "{n}");
            assert!(grid.modos().1, "the input modes stay");
            assert_eq!(grid.com(|s| s.scrollback_len()), n);
            let mut seen = Vec::new();
            for up in (1..=n).rev() {
                grid.ir_ao_fim();
                grid.rolar(up as isize);
                seen.push(grid.com(|s| s.rows(0, 4).next().unwrap().trim_end().to_owned()));
            }
            assert_eq!(seen, history);
        }
    }

    #[test]
    fn motivo_da_queda_ignora_a_linha_de_partida() {
        let so_partidas = "argos serve: no ar (pid 1)\nargos serve: no ar (pid 2)\n";
        assert_eq!(motivo_no_log(so_partidas), "");
        let com_erro = "argos serve: no ar (pid 1)\nvelho\nargos serve: no ar (pid 2)\npânico: disco cheio\nargos serve: no ar (pid 3)\n";
        assert_eq!(motivo_no_log(com_erro), "pânico: disco cheio");
        assert_eq!(motivo_no_log(""), "");
    }

    fn session(state: Estado, since_ms: i64) -> ResumoSessao {
        ResumoSessao {
            sessao: "s".into(),
            nome: "s".into(),
            adaptador: "shell".into(),
            dir: "/tmp".into(),
            projeto: None,
            convocacao: None,
            sessao_agente: None,
            pid: None,
            inicio_ms: 0,
            estado: estado_agente(state, since_ms),
            dispensando_ate_ms: None,
            coordenador: false,
            teste: false,
        }
    }

    #[test]
    fn the_history_keeps_the_last_answer_and_the_conversation() {
        let mut r = session(Estado::Encerrado { motivo: "x".into() }, 5);
        r.sessao_agente = Some("abc".into());
        r.estado.ultima_resposta = Some("Tests pass.".into());
        let node = NoAgente {
            sessao: "s".into(),
            encerrado_em_ms: Some(5),
            ..Default::default()
        };
        let e = history_entry(&node, Some(&r), 9);
        assert_eq!(e.resumo.as_deref(), Some("Tests pass."));
        assert_eq!(e.sessao_agente.as_deref(), Some("abc"));
        assert_eq!((e.encerrado_em_ms, e.motivo.as_str()), (5, "x"));
        assert_eq!(history_entry(&node, None, 9).resumo, None);
    }

    #[test]
    fn the_cost_of_the_day_has_the_coordinator_and_nobody_from_another_day() {
        let costs = |state: Estado, since_ms: i64, coordinator: bool, usd: f64| {
            let mut r = session(state, since_ms);
            r.coordenador = coordinator;
            r.estado.custo_usd = Some(usd);
            r
        };
        let ended = || Estado::Encerrado { motivo: "x".into() };
        let agents = [
            costs(Estado::Trabalhando, 50, false, 1.0),
            costs(Estado::Ocioso, 50, true, 2.0),
            costs(ended(), 150, true, 4.0),
            costs(ended(), 50, true, 8.0),
        ];
        assert_eq!(day_cost(agents.iter(), |t| t >= 100), 7.0);
    }

    #[test]
    fn only_an_error_without_a_process_is_an_ended_agent() {
        let error = |pid: Option<u32>| {
            let mut r = session(Estado::Erro { motivo: "x".into() }, 0);
            r.pid = pid;
            end_if_process_gone(&mut r);
            r.estado.estado
        };
        assert_eq!(error(None), Estado::Encerrado { motivo: "x".into() });
        assert_eq!(error(Some(1)), Estado::Erro { motivo: "x".into() });
    }

    #[test]
    fn branch_le_o_head_do_git() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".git")).unwrap();
        std::fs::write(d.path().join(".git/HEAD"), "ref: refs/heads/feat/x\n").unwrap();
        std::fs::create_dir_all(d.path().join("a/b")).unwrap();
        assert_eq!(branch(&d.path().join("a/b")).as_deref(), Some("feat/x"));
        assert_eq!(raiz_projeto(&d.path().join("a/b")), d.path());
    }
}
