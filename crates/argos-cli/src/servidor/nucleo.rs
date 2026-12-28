//! The state of the supervisor: sessions, clients, dismissals and proposals, behind a single `Mutex`.
//!
//! Nothing that can block runs with the lock: what is written to the PTY goes through a channel to the thread of the
//! session, what is written to the socket goes through the limited queue of the client (when full, the message is
//! dropped and the client gets `ressincronizar`), and Hades-Core (git, journal, registry) has its own thread.
//! The exception is small files of our own: the squad waits and a saved squad.

use argos_core::tr;
use argos_core::trf;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use argos_core::adaptador::molde::Valores;
use argos_core::adaptador::{
    Adaptador, Diferenca, Disponibilidade, Leitor, Molde, Recarga, Registro, disponibilidade,
    montar_processo, valores_base,
};
use argos_core::caminhos::{Caminhos, WorkRoot, expandir_casa, work_root};
use argos_core::estado::{
    CodexAgent, Estado, EstadoAgente, FalaSessao, LeitorDiario, LeitorSessao, MaquinaEstado, Sinal,
    arquivo_diario, session_files,
};
use argos_core::proposta::{AlvoEnquadrar, Escopo, PedidoRecrutar, Proposta};
use argos_core::protocolo::{
    Bytes, CodigoErro, CorpoPedido, CorpoServidor, DecisaoProposta, Dispensas, FalaConversa,
    MensagemServidor, Pedido, Propostas, ResumoSessao, TipoCliente, VERSAO_PROTOCOLO, codificar,
};
use argos_core::responder::{self, Envio, PedidoTroca, QuemResponde};
use argos_core::squad::{
    PedidoConvocacao, SquadTexto, biblioteca, evento_convocacao, gravar_squad, novo_id_convocacao,
    pasta_squads_projeto, planejar_convocacao,
};
use argos_core::{Env, diario};
use serde_json::{Map, json};

use super::hades::{self, Tarefa};
use super::origin::Origin;
use super::processo;
use super::tela;

mod convocar;
mod teste;
pub(super) mod waits;

/// Queue of messages by client; when full, messages are dropped and the client is told to sync again.
pub const FILA_CLIENTE: usize = 1024;
/// Queue of writes by session (chunks of bytes).
const FILA_PTY: usize = 256;
/// How long an ended session stays listed (the node stays greyed out on the canvas for 10 min).
const MANTER_ENCERRADA: Duration = Duration::from_secs(10 * 60);
/// Time between `SIGHUP` and `SIGKILL` when ending an agent.
const PRAZO_ENCERRAR: Duration = Duration::from_secs(3);
/// Lines of conversation kept per session (the oldest go).
const MAX_FALAS: usize = 500;
/// Screen quiet for this long after ready: the agent has finished drawing and the prompt can go.
const SOSSEGO: Duration = Duration::from_millis(500);
/// Past this time after ready, the prompt goes even with the screen moving (agent with a constant animation).
const SOSSEGO_MAXIMO: Duration = Duration::from_secs(3);

/// Error of a request: the code, and the message in the language of the supervisor.
pub type Falha = (CodigoErro, String);

fn falha(codigo: CodigoErro, m: impl Into<String>) -> Falha {
    (codigo, m.into())
}

/// Now, by the clock of Hades-Core (`HADES_NOW` in the tests), or by the system's.
pub fn agora(env: &Env) -> i64 {
    argos_core::agora_ms(env).unwrap_or_else(|_| {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64)
    })
}

/// What to do with the answer to a request.
pub enum Reply {
    Send(Box<MensagemServidor>),
    /// Already in the client's queue.
    Sent,
    /// Close the connection.
    Close,
}

/// How long to wait before a new snapshot for a client whose queue is full.
const FULL_QUEUE_RETRY: Duration = Duration::from_millis(100);
/// Each wait is twice the one before, up to this: a snapshot is made under the lock of the whole supervisor.
const FULL_QUEUE_RETRY_MAX: Duration = Duration::from_secs(2);

/// A connected client.
pub struct ClienteReg {
    pub tipo: TipoCliente,
    /// `None`: the owner. Otherwise it runs inside an agent: the session, when it is known.
    inside: Option<Option<String>>,
    tx: SyncSender<Arc<str>>,
    atrasado: bool,
    assinaturas: BTreeMap<String, (bool, bool)>,
    todas: Option<(bool, bool)>,
}

impl ClienteReg {
    fn mandar(&mut self, linha: &Arc<str>) {
        match self.tx.try_send(linha.clone()) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => self.atrasado = true,
            Err(TrySendError::Disconnected(_)) => {}
        }
    }

    fn quer(&self, sessao: &str, saida: bool) -> bool {
        let pega = |(s, e): (bool, bool)| if saida { s } else { e };
        self.todas.is_some_and(pega) || self.assinaturas.get(sessao).copied().is_some_and(pega)
    }

    fn quer_gerais(&self) -> bool {
        self.tipo == TipoCliente::App || self.todas.is_some()
    }
}

/// A session of an agent.
pub struct Sessao {
    pub id: String,
    pub nome: String,
    /// The adapter in force for this session: Identity, Start and Send prompt from when it was recruited; the rest
    /// from the last valid version of the file.
    pub adaptador: Arc<Adaptador>,
    pub pedido: PedidoRecrutar,
    pub dir: PathBuf,
    pub sessao_agente: Option<String>,
    /// The conversation read from the session file, when the adapter cannot choose its id at the start (Codex). Only to
    /// resume it: everything else goes by `sessao_agente`.
    conversation: Option<String>,
    /// Another agent whose conversations are in the same place lived in this folder at the same time.
    shared_dir: bool,
    pub pid: Option<u32>,
    pub inicio_ms: i64,
    pub inicio: SystemTime,
    pub coordenador: bool,
    /// Trial agent of an adapter test (outside the canvas and Hades-Core).
    pub teste: bool,
    geracao: u64,
    mestre: Option<Box<dyn portable_pty::MasterPty + Send>>,
    escrita: Option<SyncSender<Vec<u8>>>,
    tela: vt100::Parser,
    tela_mudou: bool,
    ultima_tela: Instant,
    tamanho: (u16, u16),
    tamanhos: Vec<(u64, u16, u16)>,
    maquina: MaquinaEstado,
    publicado: EstadoAgente,
    diarios: Option<Vec<LeitorDiario>>,
    leitor_sessao: Option<LeitorSessao>,
    procurou_sessao: Option<Instant>,
    /// Prompts waiting for the agent to be able to take them (the first one, when it goes by paste, and the ones sent
    /// too early).
    fila: VecDeque<String>,
    /// The conversation read from the session file.
    conversa: Vec<FalaConversa>,
    pronto_desde: Option<Instant>,
    ultima_saida: Instant,
    encerrada: Option<(String, Instant)>,
}

impl Sessao {
    fn viva(&self) -> bool {
        self.encerrada.is_none()
    }

    /// Why the agent cannot take a prompt yet, or `None` when it can. Reads the screen of now before deciding (without
    /// waiting for the reading interval), so a dialog that was just drawn never gets the text and the Enter.
    fn espera_para_prompt(&mut self, agora_ms: i64) -> Option<String> {
        if !self.viva() {
            return Some(trf!("{} has ended", "{} já encerrou", self.nome));
        }
        if self.tela_mudou {
            self.tela_mudou = false;
            self.ultima_tela = Instant::now();
            let t = tela::texto(&self.tela);
            self.maquina.aplicar(Sinal::Tela(t), agora_ms);
        }
        match &self.maquina.estado().estado {
            Estado::Iniciando => return Some(tr("Still starting", "Ainda iniciando").into()),
            Estado::EsperandoVoce { pendencia } => {
                return Some(trf!(
                    "Waiting for you: {}",
                    "Esperando você: {}",
                    pendencia.resumo
                ));
            }
            Estado::Encerrado { motivo } => return Some(motivo.clone()),
            // With the process alive, a new prompt is how an agent leaves an error (a limit, an API failure): the
            // error does not always clear by itself, so holding the prompt could hold it for good.
            Estado::Erro { .. } | Estado::Trabalhando | Estado::Ocioso => {}
        }
        let pronto = *self.pronto_desde.get_or_insert_with(Instant::now);
        if self.ultima_saida.elapsed() < SOSSEGO && pronto.elapsed() < SOSSEGO_MAXIMO {
            return Some(
                tr(
                    "It just got ready; the screen is still changing",
                    "Acabou de ficar pronto; a tela ainda está mudando",
                )
                .into(),
            );
        }
        None
    }

    /// Writes the prompt now, by the contract.
    fn escrever_prompt(&self, texto: &str, env: &Env) -> Result<(), Falha> {
        let envios = responder::mandar_prompt(&self.adaptador, texto, &self.valores(env))
            .map_err(|e| falha(CodigoErro::NaoDeclarado, primeira_maiuscula(&e.to_string())))?;
        self.aplicar_envios(envios)
    }

    fn valores(&self, env: &Env) -> Valores<'static> {
        valores_base(
            env,
            &self.dir,
            self.sessao_agente.as_deref(),
            self.maquina
                .estado()
                .modelo
                .as_deref()
                .or(self.pedido.modelo.as_deref()),
            self.pedido.esforco.as_deref(),
        )
    }

    fn resumo(&self, dispensando: Option<i64>) -> ResumoSessao {
        ResumoSessao {
            sessao: self.id.clone(),
            nome: self.nome.clone(),
            adaptador: self.adaptador.id().to_owned(),
            dir: self.dir.to_string_lossy().into_owned(),
            projeto: self.pedido.projeto.clone(),
            convocacao: self.pedido.convocacao.clone(),
            sessao_agente: self
                .sessao_agente
                .clone()
                .or_else(|| self.conversation.clone()),
            pid: self.pid,
            inicio_ms: self.inicio_ms,
            estado: self.maquina.estado().clone(),
            dispensando_ate_ms: dispensando,
            coordenador: self.coordenador,
            teste: self.teste,
        }
    }

    fn escrever(&self, bytes: Vec<u8>) -> Result<(), Falha> {
        let Some(tx) = &self.escrita else {
            return Err(falha(
                CodigoErro::SessaoDesconhecida,
                trf!("{} has already ended", "{} já encerrou", self.nome),
            ));
        };
        tx.try_send(bytes).map_err(|e| match e {
            TrySendError::Full(_) => falha(
                CodigoErro::Interno,
                trf!(
                    "{} is not reading its input; try again",
                    "{} não está lendo a entrada; tente de novo",
                    self.nome
                ),
            ),
            TrySendError::Disconnected(_) => falha(
                CodigoErro::SessaoDesconhecida,
                trf!("{} has already ended", "{} já encerrou", self.nome),
            ),
        })
    }

    fn aplicar_envios(&self, envios: Vec<Envio>) -> Result<(), Falha> {
        for e in envios {
            match e {
                Envio::Bytes(b) => self.escrever(b)?,
                Envio::Arquivo { caminho, conteudo } => {
                    if let Some(p) = caminho.parent() {
                        let _ = std::fs::create_dir_all(p);
                    }
                    std::fs::write(&caminho, conteudo).map_err(|e| {
                        falha(
                            CodigoErro::Interno,
                            trf!(
                                "could not write {}: {e}",
                                "não deu para gravar {}: {e}",
                                caminho.display()
                            ),
                        )
                    })?;
                }
                Envio::Recriar { .. } => {
                    return Err(falha(
                        CodigoErro::NaoDeclarado,
                        tr(
                            "Sending a prompt by argument (recreating the process) is not supported by the supervisor yet",
                            "Mandar prompt por argumento (recriando o processo) ainda não é suportado pelo supervisor",
                        ),
                    ));
                }
            }
        }
        Ok(())
    }

    /// Did the picture change in what the app shows? (`ultimo_sinal_ms` alone does not count: it would change at
    /// every byte.)
    fn mudou(&self) -> bool {
        let a = self.maquina.estado();
        let b = &self.publicado;
        a.estado != b.estado
            || a.fonte != b.fonte
            || a.inferido != b.inferido
            || a.modelo != b.modelo
            || a.custo_usd != b.custo_usd
            || a.contexto != b.contexto
            || a.trocando != b.trocando
            || a.avisos != b.avisos
            || a.ultima_resposta != b.ultima_resposta
    }
}

/// Signature of a file in the adapters folder, to notice a change without `inotify`.
type AssinaturaPasta = BTreeMap<PathBuf, (Option<SystemTime>, u64)>;

fn assinar_pasta(pasta: &Path) -> AssinaturaPasta {
    std::fs::read_dir(pasta)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "toml"))
                .map(|p| {
                    let m = std::fs::metadata(&p).ok();
                    let sig = (
                        m.as_ref().and_then(|m| m.modified().ok()),
                        m.map_or(0, |m| m.len()),
                    );
                    (p, sig)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// State of the supervisor.
pub struct Nucleo {
    pub env: Env,
    pub caminhos: Caminhos,
    work_root: WorkRoot,
    registro: Registro,
    pasta: AssinaturaPasta,
    ultima_varredura: Instant,
    pub sessoes: BTreeMap<String, Sessao>,
    clientes: BTreeMap<u64, ClienteReg>,
    proximo_cliente: u64,
    dispensas: Dispensas,
    /// Token of the dismissal in course of each session, and the expired ones (undoing later answers "too late").
    tokens: BTreeMap<String, String>,
    vencidos: std::collections::BTreeSet<String>,
    propostas: Propostas,
    hades: SyncOrSender,
    /// Directory of the binary (goes into the PATH of the agents, so that their `argos` is this one).
    dir_binario: Option<PathBuf>,
    /// Adapter tests in course.
    testes: BTreeMap<String, teste::Teste>,
    seq_teste: u64,
    /// Summons with members waiting for a deliverable (`depende_de`).
    convocacoes: BTreeMap<String, convocar::EmCurso>,
    /// The summons as they are on disk, and whether the last save failed.
    waits_saved: Option<String>,
    waits_failed: bool,
}

/// The channel of the Hades-Core thread.
type SyncOrSender = std::sync::mpsc::Sender<Tarefa>;

/// The shared core.
pub type Compartilhado = Arc<Mutex<Nucleo>>;

/// Locks the core; a panic in another thread does not bring the supervisor down.
pub fn travar(n: &Compartilhado) -> MutexGuard<'_, Nucleo> {
    n.lock().unwrap_or_else(|e| e.into_inner())
}

impl Nucleo {
    pub fn novo(env: Env, caminhos: Caminhos) -> Nucleo {
        let wr = work_root(&env);
        let hades = hades::iniciar(env.clone(), wr.clone());
        let pasta = caminhos.adaptadores();
        let on_disk = std::fs::read_to_string(caminhos.waits()).ok();
        let summons = if waits::drop_cancelled(&caminhos) {
            BTreeMap::new()
        } else {
            waits::load(&caminhos.waits(), agora(&env))
        };
        // What the disk says: a member it does not have as born is only born after a save. A file that was not read is
        // not touched.
        let waits_saved = on_disk.filter(|_| !summons.is_empty());
        let mut core = Nucleo {
            registro: Registro::carregar(&pasta),
            pasta: assinar_pasta(&pasta),
            ultima_varredura: Instant::now(),
            work_root: wr,
            env,
            caminhos,
            sessoes: BTreeMap::new(),
            clientes: BTreeMap::new(),
            proximo_cliente: 1,
            dispensas: Dispensas::default(),
            tokens: BTreeMap::new(),
            vencidos: std::collections::BTreeSet::new(),
            propostas: Propostas::default(),
            hades,
            dir_binario: std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf)),
            testes: BTreeMap::new(),
            seq_teste: 0,
            convocacoes: summons,
            waits_saved,
            waits_failed: false,
        };
        // The time of the interruption goes to the disk now: it does not start over at the next fall.
        core.save_waits();
        core
    }

    fn agora(&self) -> i64 {
        agora(&self.env)
    }

    // ------------------------------------------------------------------ clientes

    pub fn novo_cliente(&mut self, tx: SyncSender<Arc<str>>, origin: Origin) -> u64 {
        let inside = self.inside(&origin);
        let id = self.proximo_cliente;
        self.proximo_cliente += 1;
        self.clientes.insert(
            id,
            ClienteReg {
                tipo: TipoCliente::Cli,
                inside,
                tx,
                atrasado: false,
                assinaturas: BTreeMap::new(),
                todas: None,
            },
        );
        id
    }

    pub fn tirar_cliente(&mut self, id: u64) {
        self.clientes.remove(&id);
        let ids: Vec<String> = self
            .sessoes
            .values()
            .filter(|s| s.tamanhos.iter().any(|(c, ..)| *c == id))
            .map(|s| s.id.clone())
            .collect();
        for s in ids {
            if let Some(s) = self.sessoes.get_mut(&s) {
                s.tamanhos.retain(|(c, ..)| *c != id);
                if let Some((_, col, lin)) = s.tamanhos.last().copied() {
                    aplicar_tamanho(s, (col, lin));
                }
            }
        }
    }

    fn linha(m: &MensagemServidor) -> Arc<str> {
        Arc::from(codificar(m))
    }

    fn gerais(&mut self, corpo: CorpoServidor) {
        let l = Self::linha(&MensagemServidor::evento(corpo));
        for c in self.clientes.values_mut().filter(|c| c.quer_gerais()) {
            c.mandar(&l);
        }
    }

    fn da_sessao(&mut self, sessao: &str, saida: bool, corpo: CorpoServidor) {
        let mut linha = None;
        for c in self.clientes.values_mut().filter(|c| c.quer(sessao, saida)) {
            let l =
                linha.get_or_insert_with(|| Self::linha(&MensagemServidor::evento(corpo.clone())));
            c.mandar(l);
        }
    }

    /// The agent a client runs in. A process whose agent ended, or that cannot be placed, is of no agent, and still not
    /// the owner.
    fn inside(&self, origin: &Origin) -> Option<Option<String>> {
        let Origin::Inside(pids) = origin else {
            return None;
        };
        let session = pids.iter().find_map(|pid| {
            self.sessoes
                .values()
                .find(|s| s.viva() && s.pid == Some(*pid))
                .map(|s| s.id.clone())
        });
        Some(session)
    }

    /// Neither starting nor waiting for the owner, by what is on its screen now and not at the last reading.
    fn takes_prompts(&mut self, session: &str) -> bool {
        let now = self.agora();
        let Some(s) = self.sessoes.get_mut(session) else {
            // Unknown: the request itself says so.
            return true;
        };
        if s.tela_mudou {
            s.maquina.aplicar(Sinal::Tela(tela::texto(&s.tela)), now);
        }
        !matches!(
            s.maquina.estado().estado,
            Estado::Iniciando | Estado::EsperandoVoce { .. }
        )
    }

    // ------------------------------------------------------------------ pedidos

    /// Handles a request.
    pub fn tratar(n: &Compartilhado, cliente: u64, p: Pedido) -> Reply {
        let id = p.id;
        let mut g = travar(n);
        // A client that is no longer registered is nobody's.
        let inside = g
            .clientes
            .get(&cliente)
            .map_or(Some(None), |c| c.inside.clone());
        let r = match p.corpo {
            CorpoPedido::Tchau => return Reply::Close,
            CorpoPedido::Ola { cliente: tipo, .. } => {
                if let Some(c) = g.clientes.get_mut(&cliente) {
                    c.tipo = tipo;
                }
                Ok(CorpoServidor::Ola {
                    versao: VERSAO_PROTOCOLO,
                    pid: std::process::id(),
                    inside: Some(inside.is_some()),
                })
            }
            CorpoPedido::Ping => Ok(CorpoServidor::Ok),
            CorpoPedido::ListarSessoes => Ok(CorpoServidor::Sessoes {
                sessoes: g.resumos(),
            }),
            CorpoPedido::ListarPropostas => Ok(CorpoServidor::Propostas {
                propostas: g.propostas.abertas().into_iter().cloned().collect(),
            }),
            CorpoPedido::Assinar {
                sessao,
                saida,
                estado,
            } => g.assinar(cliente, sessao, saida, estado),
            CorpoPedido::Desassinar { sessao } => {
                if let Some(c) = g.clientes.get_mut(&cliente) {
                    if sessao == "*" {
                        c.todas = None;
                    } else {
                        c.assinaturas.remove(&sessao);
                    }
                }
                Ok(CorpoServidor::Ok)
            }
            CorpoPedido::Trecho {
                sessao,
                rolagem,
                historico,
            } => {
                drop(g);
                return Self::answer_section(n, cliente, id, &sessao, rolagem, historico);
            }
            CorpoPedido::Redimensionar {
                sessao,
                colunas,
                linhas,
            } => g.redimensionar(cliente, &sessao, colunas, linhas),
            CorpoPedido::Recrutar { pedido } => match inside {
                Some(author) => Ok(g.propor(
                    Proposta::Recrutar {
                        agentes: vec![pedido],
                        custo_estimado_usd: None,
                    },
                    author,
                )),
                None => g
                    .recrutar(n, pedido, false)
                    .map(|sessao| CorpoServidor::Recrutado { sessao }),
            },
            CorpoPedido::Coordenador { pedido } => match inside {
                Some(_) => Err(so_o_dono(tr(
                    "start the coordinator",
                    "abrir o coordenador",
                ))),
                None => g.coordenador(n, pedido),
            },
            // The keys that send a prompt would also answer what is on the screen.
            CorpoPedido::MandarPrompt { sessao, .. }
                if inside.is_some() && !g.takes_prompts(&sessao) =>
            {
                Err(falha(
                    CodigoErro::PedidoInvalido,
                    tr(
                        "That agent is starting or has a request for the owner; try again when it is working or idle",
                        "Esse agente está iniciando ou tem um pedido para o dono; tente de novo quando ele estiver trabalhando ou ocioso",
                    ),
                ))
            }
            CorpoPedido::MandarPrompt { sessao, texto } => g.mandar_prompt(&sessao, &texto),
            CorpoPedido::Escrever { sessao, bytes } => match inside {
                Some(_) => Err(so_o_dono(tr(
                    "write in the terminal of an agent",
                    "escrever no terminal de um agente",
                ))),
                None => g.escrever(&sessao, bytes),
            },
            CorpoPedido::Responder {
                sessao,
                pendencia,
                escolha,
                quem,
            } => match inside {
                Some(_) => Err(so_o_dono(tr("answer requests", "responder pendências"))),
                None => g.responder(&sessao, &pendencia, &escolha, quem),
            },
            CorpoPedido::Dispensar { sessao } => match inside {
                Some(c) => {
                    let s = g.achar(&sessao).map(|s| s.id.clone());
                    s.map(|s| g.propor(Proposta::Dispensar { sessoes: vec![s] }, c))
                }
                None => g.dispensar(&sessao),
            },
            CorpoPedido::Desfazer { token } => match inside {
                Some(_) => Err(so_o_dono(tr("undo a dismissal", "desfazer uma dispensa"))),
                None => g.desfazer(&token),
            },
            CorpoPedido::TrocarModelo { sessao, modelo } => match inside {
                Some(_) => Err(so_o_dono(tr(
                    "switch the model of an agent",
                    "trocar o modelo de um agente",
                ))),
                None => g.trocar_modelo(n, &sessao, &modelo),
            },
            CorpoPedido::Propor { proposta, autor } => {
                Ok(g.propor(proposta, inside.unwrap_or(autor)))
            }
            CorpoPedido::DecidirProposta { proposta, escolha } => match inside {
                Some(_) => Err(so_o_dono(tr("decide proposals", "decidir propostas"))),
                None => g.decidir(n, &proposta, &escolha),
            },
            CorpoPedido::Executar { proposta } => match inside {
                Some(author) => Ok(g.propor(proposta, author)),
                None => g
                    .executar(n, proposta, None)
                    .map(|(sessoes, mensagem)| CorpoServidor::Executado { sessoes, mensagem }),
            },
            CorpoPedido::TestarAdaptador { adaptador, dir } => match inside {
                Some(_) => Err(so_o_dono(tr("test adapters", "testar adaptadores"))),
                None => g.testar_adaptador(n, &adaptador, dir),
            },
            CorpoPedido::PararTeste { teste } => match inside {
                Some(_) => Err(so_o_dono(tr("stop a test", "parar um teste"))),
                None => g.parar_teste(&teste),
            },
            CorpoPedido::Conversa { sessao } => g.achar(&sessao).map(|s| CorpoServidor::Conversa {
                sessao: s.id.clone(),
                falas: s.conversa.clone(),
            }),
            CorpoPedido::ListarConvocacoes => Ok(CorpoServidor::Convocacoes {
                convocacoes: g
                    .convocacoes
                    .values()
                    .map(|s| s.summary_at(g.agora()))
                    .collect(),
            }),
            CorpoPedido::Desconhecido => Err(falha(
                CodigoErro::PedidoInvalido,
                trf!(
                    "Unknown request: this supervisor speaks version {VERSAO_PROTOCOLO} of the protocol",
                    "Pedido desconhecido: este supervisor fala a versão {VERSAO_PROTOCOLO} do protocolo"
                ),
            )),
        };
        let corpo = r.unwrap_or_else(|(codigo, mensagem)| CorpoServidor::Erro { codigo, mensagem });
        Reply::Send(Box::new(MensagemServidor::resposta(id, corpo)))
    }

    /// Queues the snapshot under the same lock that made it. Queued later, output newer than the snapshot could reach
    /// the client first, and the client drops what comes before the snapshot.
    fn answer_section(
        n: &Compartilhado,
        client: u64,
        id: u64,
        session: &str,
        scroll: u32,
        history: u32,
    ) -> Reply {
        let mut wait = FULL_QUEUE_RETRY;
        loop {
            {
                let mut g = travar(n);
                let body = g
                    .trecho(client, session, scroll, history)
                    .unwrap_or_else(|(codigo, mensagem)| CorpoServidor::Erro { codigo, mensagem });
                let line = Self::linha(&MensagemServidor::resposta(id, body));
                let Some(c) = g.clientes.get(&client) else {
                    return Reply::Close;
                };
                match c.tx.try_send(line) {
                    Ok(()) => return Reply::Sent,
                    Err(TrySendError::Disconnected(_)) => return Reply::Close,
                    Err(TrySendError::Full(_)) => {}
                }
            }
            // This client is behind on reading: only its own thread waits.
            std::thread::sleep(wait);
            wait = (wait * 2).min(FULL_QUEUE_RETRY_MAX);
        }
    }

    fn resumos(&self) -> Vec<ResumoSessao> {
        let mut v: Vec<ResumoSessao> = self
            .sessoes
            .values()
            .map(|s| s.resumo(self.dispensas.prazo(&s.id)))
            .collect();
        v.sort_by(|a, b| a.inicio_ms.cmp(&b.inicio_ms).then(a.sessao.cmp(&b.sessao)));
        v
    }

    /// Session by the exact id.
    fn achar(&self, id: &str) -> Result<&Sessao, Falha> {
        self.sessoes.get(id).ok_or_else(|| {
            falha(
                CodigoErro::SessaoDesconhecida,
                trf!(
                    "There is no agent with the session `{id}`",
                    "Não há agente com a sessão `{id}`"
                ),
            )
        })
    }

    fn achar_mut(&mut self, id: &str) -> Result<&mut Sessao, Falha> {
        self.sessoes.get_mut(id).ok_or_else(|| {
            falha(
                CodigoErro::SessaoDesconhecida,
                trf!(
                    "There is no agent with the session `{id}`",
                    "Não há agente com a sessão `{id}`"
                ),
            )
        })
    }

    fn assinar(
        &mut self,
        cliente: u64,
        sessao: String,
        saida: bool,
        estado: bool,
    ) -> Result<CorpoServidor, Falha> {
        if sessao != "*" {
            self.achar(&sessao)?;
        }
        if let Some(c) = self.clientes.get_mut(&cliente) {
            if sessao == "*" {
                c.todas = Some((saida, estado));
            } else {
                c.assinaturas.insert(sessao, (saida, estado));
            }
        }
        Ok(CorpoServidor::Ok)
    }

    fn trecho(
        &mut self,
        cliente: u64,
        sessao: &str,
        rolagem: u32,
        historico: u32,
    ) -> Result<CorpoServidor, Falha> {
        let s = self.achar_mut(sessao)?;
        let (col, lin) = s
            .tamanhos
            .iter()
            .find(|(c, ..)| *c == cliente)
            .map_or(s.tamanho, |(_, c, l)| (*c, *l));
        Ok(CorpoServidor::Trecho {
            trecho: tela::trecho(&mut s.tela, &s.id, col, lin, rolagem, historico),
        })
    }

    fn redimensionar(
        &mut self,
        cliente: u64,
        sessao: &str,
        colunas: u16,
        linhas: u16,
    ) -> Result<CorpoServidor, Falha> {
        if !(2..=1000).contains(&colunas) || !(2..=500).contains(&linhas) {
            return Err(falha(
                CodigoErro::PedidoInvalido,
                trf!(
                    "Size not accepted: {colunas} × {linhas}",
                    "Tamanho fora do aceito: {colunas} × {linhas}"
                ),
            ));
        }
        let s = self.achar_mut(sessao)?;
        s.tamanhos.retain(|(c, ..)| *c != cliente);
        s.tamanhos.push((cliente, colunas, linhas));
        aplicar_tamanho(s, (colunas, linhas));
        Ok(CorpoServidor::Ok)
    }

    // ------------------------------------------------------------------ recrutar

    fn adaptador(&self, id: &str) -> Result<Arc<Adaptador>, Falha> {
        let e = self.registro.entrada(id).ok_or_else(|| {
            falha(
                CodigoErro::AdaptadorIndisponivel,
                trf!(
                    "There is no adapter `{id}`; see `argos adapters list`",
                    "Não há adaptador `{id}`; veja `argos adapters list`"
                ),
            )
        })?;
        e.adaptador.clone().ok_or_else(|| {
            falha(
                CodigoErro::AdaptadorIndisponivel,
                trf!(
                    "The adapter `{id}` does not load: {}",
                    "O adaptador `{id}` não carrega: {}",
                    e.erro.as_ref().map_or_else(String::new, |e| e.to_string())
                ),
            )
        })
    }

    fn novo_id(&self) -> String {
        loop {
            let id: String = argos_core::adaptador::novo_id_sessao()
                .chars()
                .filter(char::is_ascii_hexdigit)
                .take(8)
                .collect();
            if !self.sessoes.contains_key(&id) {
                return id;
            }
        }
    }

    fn coordenador(
        &mut self,
        n: &Compartilhado,
        mut pedido: PedidoRecrutar,
    ) -> Result<CorpoServidor, Falha> {
        if let Some(s) = self.sessoes.values().find(|s| s.coordenador && s.viva()) {
            return Ok(CorpoServidor::Recrutado {
                sessao: s.id.clone(),
            });
        }
        if pedido.nome.is_none() {
            pedido.nome = Some(tr("Coordinator", "Coordenador").into());
        }
        // Its own stable folder, never the one the app was opened from: the owner's home asks for trust every time and
        // gives the coordinator the whole disk. The projects come in the request.
        let pasta = self.caminhos.coordenador();
        if pedido.dir.trim().is_empty() {
            pedido.dir = pasta.to_string_lossy().into_owned();
        }
        if Path::new(&pedido.dir) == pasta {
            std::fs::create_dir_all(&pasta).map_err(|e| {
                falha(
                    CodigoErro::Interno,
                    trf!(
                        "could not create {}: {e}",
                        "não deu para criar {}: {e}",
                        pasta.display()
                    ),
                )
            })?;
        }
        self.recrutar(n, pedido, true)
            .map(|sessao| CorpoServidor::Recrutado { sessao })
    }

    /// Recruits an agent; returns the id of the session.
    pub fn recrutar(
        &mut self,
        n: &Compartilhado,
        pedido: PedidoRecrutar,
        coordenador: bool,
    ) -> Result<String, Falha> {
        self.recrutar_com(n, pedido, coordenador, false)
    }

    /// Recruits; `teste`: trial agent (outside the canvas, not registered in Hades-Core).
    fn recrutar_com(
        &mut self,
        n: &Compartilhado,
        pedido: PedidoRecrutar,
        coordenador: bool,
        teste: bool,
    ) -> Result<String, Falha> {
        let a = self.adaptador(&pedido.adaptador)?;
        let path = self.env.get("PATH").map(str::to_owned);
        if let Disponibilidade::Indisponivel { motivo } = disponibilidade(&a, path.as_deref()) {
            return Err(falha(CodigoErro::AdaptadorIndisponivel, motivo));
        }
        let mut pedido = pedido;
        if !coordenador && !teste {
            self.fill_interrupted(&mut pedido);
        }
        if pedido.dir.trim().is_empty() {
            return Err(falha(
                CodigoErro::PedidoInvalido,
                tr(
                    "The agent's directory is missing",
                    "Falta o diretório do agente",
                ),
            ));
        }
        let dir = expandir_casa(&pedido.dir, &self.env);
        pedido.dir = dir.to_string_lossy().into_owned();
        let proc = montar_processo(&a, &pedido, &self.env)
            .map_err(|m| falha(CodigoErro::NaoDeclarado, m))?;
        let id = self.novo_id();
        let nome = pedido.nome.clone().unwrap_or_else(|| {
            let n = self
                .sessoes
                .values()
                .filter(|s| s.adaptador.id() == a.id())
                .count();
            format!("{} {}", a.identidade.nome, n + 1)
        });
        let extra = self.ambiente_do_agente(&id, coordenador);
        let pty = processo::abrir(&proc, &extra, tela::TAMANHO_INICIAL)
            .map_err(|m| falha(CodigoErro::AdaptadorIndisponivel, m))?;
        let agora_ms = self.agora();
        let maquina = MaquinaEstado::nova(&a, agora_ms).com_modelo(pedido.modelo.clone());
        let publicado = maquina.estado().clone();
        let (col, lin) = tela::TAMANHO_INICIAL;
        let mut s = Sessao {
            id: id.clone(),
            nome,
            adaptador: a.clone(),
            dir: proc.diretorio.clone(),
            sessao_agente: proc.sessao.clone(),
            conversation: None,
            shared_dir: false,
            pid: pty.pid,
            inicio_ms: agora_ms,
            inicio: SystemTime::now(),
            coordenador,
            teste,
            geracao: 0,
            mestre: None,
            escrita: None,
            tela: vt100::Parser::new(
                std::num::NonZeroU16::new(lin).expect("linhas"),
                std::num::NonZeroU16::new(col).expect("colunas"),
                tela::HISTORICO,
            ),
            tela_mudou: false,
            ultima_tela: Instant::now(),
            tamanho: tela::TAMANHO_INICIAL,
            tamanhos: Vec::new(),
            maquina,
            publicado,
            diarios: None,
            leitor_sessao: None,
            procurou_sessao: None,
            fila: proc.prompt_depois.clone().into_iter().collect(),
            conversa: Vec::new(),
            pronto_desde: None,
            ultima_saida: Instant::now(),
            encerrada: None,
            pedido,
        };
        ligar(n, &mut s, pty);
        self.preparar_diarios(&mut s);
        self.mark_shared_dir(&mut s);
        let resumo = s.resumo(None);
        let summons = s.pedido.convocacao.clone();
        let nome = s.nome.clone();
        if !teste {
            self.registrar_hades(&s);
            self.diario(
                &s,
                diario::KIND_RECRUTADO,
                &trf!(
                    "recruited {} ({}) in {}",
                    "recrutou {} ({}) em {}",
                    s.nome,
                    a.id(),
                    s.dir.display()
                ),
            );
        }
        self.sessoes.insert(id.clone(), s);
        self.gerais(CorpoServidor::SessaoNova { sessao: resumo });
        if let Some(c) = summons {
            self.resume_role(&c, &nome, &id);
        }
        Ok(id)
    }

    /// From here on, the conversations of these Codex agents cannot be told apart.
    fn mark_shared_dir(&mut self, new: &mut Sessao) {
        if !reads_codex(&new.adaptador) {
            return;
        }
        let mut forgotten = Vec::new();
        for s in self
            .sessoes
            .values_mut()
            .filter(|s| s.viva() && s.dir == new.dir && reads_codex(&s.adaptador))
        {
            new.shared_dir = true;
            s.shared_dir = true;
            if s.conversation.take().is_some() {
                forgotten.push(s.id.clone());
            }
        }
        for id in forgotten {
            self.announce(&id);
        }
    }

    /// Tells the clients about a session again: the id of its conversation changed.
    fn announce(&mut self, id: &str) {
        let Some(s) = self.sessoes.get(id).filter(|s| !s.teste) else {
            return;
        };
        let sessao = s.resumo(self.dispensas.prazo(id));
        self.gerais(CorpoServidor::SessaoNova { sessao });
    }

    /// The last reading of an agent that is ending: what it wrote just before, and which conversation it was.
    fn last_reading(&mut self, id: &str) {
        let env = self.env.clone();
        let agora_ms = self.agora();
        let Some(s) = self.sessoes.get_mut(id).filter(|s| s.viva()) else {
            return;
        };
        s.procurou_sessao = None;
        read_session_file(s, &env, agora_ms);
        let found = find_conversation(s, &env);
        if s.conversation != found {
            s.conversation = found;
            self.announce(id);
        }
    }

    fn ambiente_do_agente(&self, id: &str, coordenador: bool) -> Vec<(String, String)> {
        let mut v = vec![
            (argos_sessao::ENV_SESSAO.to_owned(), id.to_owned()),
            (
                argos_core::caminhos::ENV_CONFIG.to_owned(),
                self.caminhos.config.to_string_lossy().into_owned(),
            ),
            (
                argos_core::caminhos::ENV_ESTADO.to_owned(),
                self.caminhos.estado.to_string_lossy().into_owned(),
            ),
        ];
        if coordenador {
            v.push((
                argos_sessao::ENV_PAPEL.to_owned(),
                argos_sessao::PAPEL_COORDENADOR.to_owned(),
            ));
        }
        if let Some(d) = &self.dir_binario {
            let path = self.env.get("PATH").unwrap_or("/usr/bin:/bin");
            v.push(("PATH".into(), format!("{}:{path}", d.display())));
        }
        v
    }

    fn preparar_diarios(&self, s: &mut Sessao) {
        let (Some(raiz), Some(ev), Some(sa)) = (
            self.work_root.caminho(),
            s.adaptador.ler_estado.eventos.clone(),
            s.sessao_agente.clone(),
        ) else {
            return;
        };
        let mut arquivos = vec![arquivo_diario(raiz, None, &sa)];
        if let Some(h) = hades_core::journal::agent_of_cwd(&s.dir.to_string_lossy(), raiz) {
            arquivos.push(h.dir.join(format!("{}.jsonl", h.agent)));
        }
        arquivos.push(arquivo_diario(
            raiz,
            Some(&hades::nome_no_registro(&s.id)),
            &sa,
        ));
        arquivos.sort();
        arquivos.dedup();
        s.diarios = Some(
            arquivos
                .into_iter()
                .map(|a| LeitorDiario::novo(a, Some(sa.clone()), ev.clone()))
                .collect(),
        );
    }

    fn registrar_hades(&self, s: &Sessao) {
        if self.work_root.caminho().is_none() {
            return;
        }
        let mut campos = Map::new();
        campos.insert("origem".into(), json!("argos"));
        campos.insert("state".into(), json!("running"));
        campos.insert("nome".into(), json!(s.nome));
        campos.insert("adapter".into(), json!(s.adaptador.id()));
        campos.insert("dir".into(), json!(s.dir.to_string_lossy()));
        campos.insert("sessao_argos".into(), json!(s.id));
        if let Some(sa) = &s.sessao_agente {
            campos.insert("session".into(), json!(sa));
        }
        if let Some(p) = s.pid {
            campos.insert("pid".into(), json!(p));
        }
        if let Ok(iso) = hades_core::registry::iso_now_env(&self.env) {
            campos.insert("started".into(), json!(iso));
        }
        let _ = self.hades.send(Tarefa::Registrar {
            sessao: s.id.clone(),
            dir: s.dir.clone(),
            campos,
        });
    }

    fn diario(&self, s: &Sessao, kind: &str, resumo: &str) {
        let agora_ms = self.agora();
        let ev = diario::evento(
            kind,
            resumo,
            "",
            s.sessao_agente.as_deref().unwrap_or(&s.id),
            &s.dir.to_string_lossy(),
            agora_ms,
        );
        let _ = self.hades.send(Tarefa::Evento {
            sessao: s.id.clone(),
            cwd: s.dir.clone(),
            evento: Box::new(ev),
            agora_ms,
        });
    }

    // ------------------------------------------------------------------ agir num agente

    /// Sends the prompt if the agent can take it; otherwise it waits in the session's queue (it goes on a tick, when the
    /// agent can). The contract is checked now, so the error goes back to who asked.
    fn mandar_prompt(&mut self, sessao: &str, texto: &str) -> Result<CorpoServidor, Falha> {
        let env = self.env.clone();
        let agora_ms = self.agora();
        let s = self.achar_mut(sessao)?;
        responder::mandar_prompt(&s.adaptador, texto, &s.valores(&env))
            .map_err(|e| falha(CodigoErro::NaoDeclarado, primeira_maiuscula(&e.to_string())))?;
        let espera = s.espera_para_prompt(agora_ms).or_else(|| {
            (!s.fila.is_empty()).then(|| {
                tr(
                    "There are prompts before this one in the queue",
                    "Há prompts antes deste na fila",
                )
                .into()
            })
        });
        let id = s.id.clone();
        let r = match espera {
            None => {
                s.escrever_prompt(texto, &env)?;
                CorpoServidor::Ok
            }
            Some(motivo) => {
                if !s.viva() {
                    return Err(falha(CodigoErro::SessaoDesconhecida, motivo));
                }
                s.fila.push_back(texto.to_owned());
                CorpoServidor::NaFila {
                    sessao: id.clone(),
                    posicao: s.fila.len(),
                    motivo,
                }
            }
        };
        self.publicar(&id);
        Ok(r)
    }

    fn escrever(&mut self, sessao: &str, bytes: Bytes) -> Result<CorpoServidor, Falha> {
        self.achar(sessao)?.escrever(bytes.0)?;
        Ok(CorpoServidor::Ok)
    }

    fn responder(
        &mut self,
        sessao: &str,
        pendencia: &str,
        escolha: &argos_core::estado::Escolha,
        quem: Option<String>,
    ) -> Result<CorpoServidor, Falha> {
        let env = self.env.clone();
        let agora_ms = self.agora();
        let s = self.achar_mut(sessao)?;
        let Estado::EsperandoVoce { pendencia: p } = &s.maquina.estado().estado else {
            return Err(falha(
                CodigoErro::PendenciaDesconhecida,
                trf!(
                    "{} is not waiting for an answer",
                    "{} não está esperando resposta",
                    s.nome
                ),
            ));
        };
        if p.id != pendencia {
            return Err(falha(
                CodigoErro::PendenciaDesconhecida,
                tr(
                    "That request was already answered or changed; look at the state again",
                    "Essa pendência já foi respondida ou mudou; veja o estado de novo",
                ),
            ));
        }
        let q = QuemResponde {
            quem: quem.unwrap_or_else(|| tr("owner", "dono").into()),
            agente: s.nome.clone(),
            sessao: s.sessao_agente.clone().unwrap_or_else(|| s.id.clone()),
            cwd: s.dir.to_string_lossy().into_owned(),
        };
        let r = responder::responder(&s.adaptador, p, escolha, &q, &s.valores(&env))
            .map_err(|e| falha(CodigoErro::NaoDeclarado, primeira_maiuscula(&e.to_string())))?;
        s.aplicar_envios(r.envios)?;
        s.maquina.aplicar(Sinal::Respondido, agora_ms);
        // the queue waits for the screen after the answer (the dialog is still drawn now)
        s.pronto_desde = Some(Instant::now());
        s.ultima_saida = Instant::now();
        s.tela_mudou = true;
        let ev = r.evento.para_diario(agora_ms);
        let (id, cwd) = (s.id.clone(), s.dir.clone());
        let _ = self.hades.send(Tarefa::Evento {
            sessao: id.clone(),
            cwd,
            evento: Box::new(ev),
            agora_ms,
        });
        self.publicar(&id);
        Ok(CorpoServidor::Ok)
    }

    fn dispensar(&mut self, sessao: &str) -> Result<CorpoServidor, Falha> {
        let s = self.achar(sessao)?;
        if !s.viva() {
            return Err(falha(
                CodigoErro::PedidoInvalido,
                trf!("{} has already ended", "{} já encerrou", s.nome),
            ));
        }
        let id = s.id.clone();
        let (token, ate_ms) = self.dispensas.dispensar(&id, self.agora());
        self.tokens.insert(id.clone(), token.clone());
        let corpo = CorpoServidor::Dispensando {
            sessao: id,
            token,
            ate_ms,
        };
        self.gerais(corpo.clone());
        Ok(corpo)
    }

    fn desfazer(&mut self, token: &str) -> Result<CorpoServidor, Falha> {
        match self.dispensas.desfazer(token, self.agora()) {
            Ok(sessao) => {
                self.tokens.remove(&sessao);
                let corpo = CorpoServidor::Desfeito { sessao };
                self.gerais(corpo.clone());
                Ok(corpo)
            }
            Err(CodigoErro::JanelaVencida) => Err(falha(
                CodigoErro::JanelaVencida,
                tr(
                    "The 5 s window has passed; the agent was already dismissed",
                    "Passou a janela de 5 s; o agente já foi dispensado",
                ),
            )),
            Err(_) if self.vencidos.contains(token) => Err(falha(
                CodigoErro::JanelaVencida,
                tr(
                    "The 5 s window has passed; the agent was already dismissed",
                    "Passou a janela de 5 s; o agente já foi dispensado",
                ),
            )),
            Err(c) => Err(falha(
                c,
                tr(
                    "There is no dismissal in course with that token",
                    "Não há dispensa em curso com esse token",
                ),
            )),
        }
    }

    fn trocar_modelo(
        &mut self,
        n: &Compartilhado,
        sessao: &str,
        modelo: &str,
    ) -> Result<CorpoServidor, Falha> {
        let env = self.env.clone();
        let agora_ms = self.agora();
        let s = self.achar_mut(sessao)?;
        if !s.viva() {
            return Err(falha(
                CodigoErro::PedidoInvalido,
                trf!("{} has already ended", "{} já encerrou", s.nome),
            ));
        }
        let pedido = responder::pedir_troca(&s.adaptador, modelo, &s.valores(&env))
            .map_err(|m| falha(CodigoErro::NaoDeclarado, m))?;
        match pedido {
            PedidoTroca::Envios(e) => s.aplicar_envios(e)?,
            PedidoTroca::Retomar => {
                let Some(sa) = s.sessao_agente.clone() else {
                    return Err(falha(
                        CodigoErro::NaoDeclarado,
                        tr(
                            "Without the agent's session it is not possible to resume with another model",
                            "Sem a sessão do agente não dá para retomar com outro modelo",
                        ),
                    ));
                };
                let mut p = s.pedido.clone();
                p.retomar_sessao = Some(sa);
                p.modelo = Some(modelo.to_owned());
                p.prompt_inicial = None;
                let proc = montar_processo(&s.adaptador, &p, &env)
                    .map_err(|m| falha(CodigoErro::NaoDeclarado, m))?;
                let coord = s.coordenador;
                let id = s.id.clone();
                let extra = self.ambiente_do_agente(&id, coord);
                let s = self.achar_mut(&id)?;
                let pty = processo::abrir(&proc, &extra, s.tamanho)
                    .map_err(|m| falha(CodigoErro::AdaptadorIndisponivel, m))?;
                if let Some(pid) = s.pid {
                    processo::encerrar(pid, PRAZO_ENCERRAR);
                }
                s.pid = pty.pid;
                ligar(n, s, pty);
            }
        }
        let s = self.achar_mut(sessao)?;
        s.maquina.aplicar(
            Sinal::PediuTroca {
                modelo: modelo.to_owned(),
            },
            agora_ms,
        );
        let id = s.id.clone();
        let resumo = trf!(
            "{}: switch the model to {modelo}",
            "{}: trocar o modelo para {modelo}",
            s.nome
        );
        let s = self.achar(&id)?;
        self.diario(s, diario::KIND_TROCAR_MODELO, &resumo);
        self.publicar(&id);
        Ok(CorpoServidor::Ok)
    }

    // ------------------------------------------------------------------ proposals

    fn propor(&mut self, proposta: Proposta, autor: Option<String>) -> CorpoServidor {
        let a = self.propostas.propor(proposta, autor, self.agora());
        let id = a.id.clone();
        self.gerais(CorpoServidor::PropostaNova { proposta: a });
        CorpoServidor::PropostaRegistrada { proposta: id }
    }

    fn decidir(
        &mut self,
        n: &Compartilhado,
        id: &str,
        escolha: &argos_core::estado::Escolha,
    ) -> Result<CorpoServidor, Falha> {
        let autor = self
            .propostas
            .abertas()
            .into_iter()
            .find(|p| p.id == id)
            .and_then(|p| p.autor.clone());
        let d = self.propostas.decidir(id, escolha).map_err(|c| match c {
            CodigoErro::PropostaDesconhecida => falha(
                c,
                trf!(
                    "There is no open proposal `{id}`; it may have been decided already",
                    "Não há proposta aberta `{id}`; ela pode já ter sido decidida"
                ),
            ),
            _ => falha(
                c,
                tr(
                    "Invalid choice for a proposal: accept, change (with text) or cancel",
                    "Escolha inválida para uma proposta: aceitar, mudar (com texto) ou cancelar",
                ),
            ),
        })?;
        self.gerais(CorpoServidor::PropostaDecidida {
            proposta: id.to_owned(),
            escolha: escolha.clone(),
        });
        let resumo = trf!(
            "owner decided the proposal {id}: {}",
            "dono decidiu a proposta {id}: {}",
            escolha.descricao()
        );
        if let Some(s) = autor.as_deref().and_then(|a| self.sessoes.get(a)) {
            self.diario(s, diario::KIND_PROPOSTA, &resumo);
        }
        match d {
            DecisaoProposta::Executar(p) => self
                .executar(n, p, autor)
                .map(|(sessoes, mensagem)| CorpoServidor::Executado { sessoes, mensagem }),
            DecisaoProposta::Mudar { autor, texto } => {
                let alvo = autor.filter(|a| self.sessoes.get(a).is_some_and(Sessao::viva));
                match alvo {
                    Some(a) => {
                        let t = trf!(
                            "The owner asked for a change in the proposal {id}: {texto}",
                            "O dono pediu mudança na proposta {id}: {texto}"
                        );
                        self.mandar_prompt(&a, &t)?;
                        Ok(CorpoServidor::Executado {
                            sessoes: vec![],
                            mensagem: tr(
                                "Change request sent to the coordinator",
                                "Pedido de mudança enviado ao coordenador",
                            )
                            .into(),
                        })
                    }
                    None => Ok(CorpoServidor::Executado {
                        sessoes: vec![],
                        mensagem: tr(
                            "Proposal closed; its author is no longer alive to receive the change",
                            "Proposta fechada; o autor não está mais vivo para receber a mudança",
                        )
                        .into(),
                    }),
                }
            }
            DecisaoProposta::Cancelada => Ok(CorpoServidor::Executado {
                sessoes: vec![],
                mensagem: tr("Proposal cancelled", "Proposta cancelada").into(),
            }),
        }
    }

    /// Runs a proposal (accepted, or asked for directly by the owner).
    pub fn executar(
        &mut self,
        n: &Compartilhado,
        p: Proposta,
        autor: Option<String>,
    ) -> Result<(Vec<String>, String), Falha> {
        match p {
            Proposta::Recrutar { agentes, .. } => {
                let mut ids = Vec::new();
                for a in agentes {
                    match self.recrutar(n, a, false) {
                        Ok(id) => ids.push(id),
                        Err((c, m)) if ids.is_empty() => return Err((c, m)),
                        Err((c, m)) => {
                            return Err((
                                c,
                                trf!(
                                    "Recruited {} and stopped: {m}",
                                    "Recrutou {} e parou: {m}",
                                    ids.len()
                                ),
                            ));
                        }
                    }
                }
                let m = match ids.len() {
                    1 => tr("Recruited 1 agent", "Recrutou 1 agente").to_owned(),
                    k => trf!("Recruited {k} agents", "Recrutou {k} agentes"),
                };
                Ok((ids, m))
            }
            Proposta::Dispensar { sessoes } => {
                for s in &sessoes {
                    self.dispensar(s)?;
                }
                Ok((
                    sessoes.clone(),
                    trf!(
                        "Dismissing {} {}; 5 s to undo",
                        "Dispensando {} {}; 5 s para desfazer",
                        sessoes.len(),
                        if sessoes.len() == 1 {
                            tr("agent", "agente")
                        } else {
                            tr("agents", "agentes")
                        }
                    ),
                ))
            }
            Proposta::Enquadrar { alvo } => {
                self.gerais(CorpoServidor::Enquadrar { alvo: alvo.clone() });
                Ok((
                    vec![],
                    trf!("Framed: {}", "Enquadrado: {}", descrever_alvo(&alvo)),
                ))
            }
            Proposta::SalvarSquad {
                escopo,
                id,
                manifesto,
                briefs,
                revisao_base,
            } => {
                let base = match escopo {
                    Escopo::Global => self.caminhos.squads_globais(),
                    Escopo::Projeto => {
                        let dir = autor
                            .as_deref()
                            .and_then(|a| self.sessoes.get(a))
                            .map(|s| s.dir.clone())
                            .ok_or_else(|| {
                                falha(
                                    CodigoErro::PedidoInvalido,
                                    tr("A project squad needs a project: the author of the proposal is not alive", "Squad do projeto precisa de um projeto: o autor da proposta não está vivo"),
                                )
                            })?;
                        pasta_squads_projeto(&processo::raiz_projeto(&dir))
                    }
                };
                let s = gravar_squad(
                    &base,
                    escopo,
                    &SquadTexto { manifesto, briefs },
                    revisao_base,
                )
                .map_err(|e| falha(CodigoErro::PedidoInvalido, e.to_string()))?;
                Ok((
                    vec![],
                    trf!(
                        "Squad {} saved (revision {})",
                        "Squad {} salvo (revisão {})",
                        id,
                        s.manifesto.revisao
                    ),
                ))
            }
            Proposta::Convocar {
                squad,
                tarefa,
                dir,
                branch,
                referencias,
            } => self.convocar(n, &squad, tarefa, &dir, branch, referencias),
        }
    }

    fn convocar(
        &mut self,
        n: &Compartilhado,
        squad: &str,
        tarefa: String,
        dir: &str,
        branch: Option<String>,
        referencias: Vec<String>,
    ) -> Result<(Vec<String>, String), Falha> {
        let dir = expandir_casa(dir, &self.env);
        if !dir.is_dir() {
            return Err(falha(
                CodigoErro::PedidoInvalido,
                trf!(
                    "The directory {} does not exist",
                    "O diretório {} não existe",
                    dir.display()
                ),
            ));
        }
        let raiz = processo::raiz_projeto(&dir);
        let entrada = biblioteca(&self.caminhos.squads_globais(), Some(&raiz))
            .into_iter()
            .find(|e| e.id == squad)
            .ok_or_else(|| {
                falha(
                    CodigoErro::PedidoInvalido,
                    trf!(
                        "There is no squad `{squad}`; see `argos squad list`",
                        "Não há squad `{squad}`; veja `argos squad list`"
                    ),
                )
            })?;
        let sq = entrada.squad.map_err(|e| {
            falha(
                CodigoErro::PedidoInvalido,
                trf!(
                    "The squad `{squad}` does not load: {e}",
                    "O squad `{squad}` não carrega: {e}"
                ),
            )
        })?;
        let agora_ms = self.agora();
        let id = novo_id_convocacao(squad, agora_ms);
        let conhecidos: Vec<String> = self
            .registro
            .entradas()
            .filter(|e| e.adaptador.is_some())
            .map(|e| e.id.clone())
            .collect();
        let conhecidos: Vec<&str> = conhecidos.iter().map(String::as_str).collect();
        let pedido = PedidoConvocacao {
            tarefa,
            dir: dir.clone(),
            branch,
            referencias,
        };
        let c = planejar_convocacao(&sq, &pedido, &raiz, &id, &conhecidos)
            .map_err(|e| falha(CodigoErro::PedidoInvalido, e.to_string()))?;
        c.preparar_pasta().map_err(|e| {
            falha(
                CodigoErro::Interno,
                trf!(
                    "Could not create {}: {e}",
                    "Não deu para criar {}: {e}",
                    c.pasta.display()
                ),
            )
        })?;
        let total = c.membros.len();
        let ev = evento_convocacao(&c, None, agora_ms);
        self.convocacoes.insert(
            id.clone(),
            convocar::EmCurso {
                c,
                nome: sq.manifesto.nome.clone(),
                inicio_ms: agora_ms,
                sessoes: BTreeMap::new(),
                entregues: Default::default(),
                bloqueios: BTreeMap::new(),
                interrupted: BTreeMap::new(),
                tried_again: Default::default(),
            },
        );
        let ids = self.nascer_liberados(n, &id);
        let ec = self.convocacoes.get(&id).expect("summons");
        if ids.is_empty() {
            let motivo =
                ec.bloqueios.values().next().cloned().unwrap_or_else(|| {
                    tr("no member could start", "nenhum membro pôde nascer").into()
                });
            self.convocacoes.remove(&id);
            return Err(falha(
                CodigoErro::AdaptadorIndisponivel,
                trf!(
                    "The summons {id} recruited nobody: {motivo}",
                    "A convocação {id} não recrutou ninguém: {motivo}"
                ),
            ));
        }
        let esperam = total - ec.sessoes.len() - ec.bloqueios.len();
        let bloqueados = ec.bloqueios.len();
        let resumo = ec.summary_at(agora_ms);
        self.gerais(CorpoServidor::ConvocacaoMudou { convocacao: resumo });
        self.save_waits();
        if let Some(s) = ids.first().and_then(|i| self.sessoes.get(i)) {
            let _ = self.hades.send(Tarefa::Evento {
                sessao: s.id.clone(),
                cwd: dir.clone(),
                evento: Box::new(ev),
                agora_ms,
            });
        }
        self.gerais(CorpoServidor::Enquadrar {
            alvo: AlvoEnquadrar::Convocacao(id.clone()),
        });
        let revisao = sq.manifesto.revisao;
        let mut m = trf!(
            "Summoned the squad {squad} (revision {revisao}): {} of {total} members now, summons {id}",
            "Convocou o squad {squad} (revisão {revisao}): {} de {total} membros agora, convocação {id}",
            ids.len()
        );
        if esperam > 0 {
            m.push_str(&trf!(
                "; {esperam} wait for deliverables (depende_de)",
                "; {esperam} esperam entregas (depende_de)"
            ));
        }
        if bloqueados > 0 {
            m.push_str(&trf!(
                "; {bloqueados} did not start",
                "; {bloqueados} não nasceram"
            ));
        }
        Ok((ids, m))
    }

    // ------------------------------------------------------------------ sinais

    /// Output of the PTY.
    pub fn saida(&mut self, sessao: &str, geracao: u64, bytes: &[u8]) {
        let agora_ms = self.agora();
        let Some(s) = self.sessoes.get_mut(sessao) else {
            return;
        };
        if s.geracao != geracao {
            return;
        }
        s.tela.process(bytes);
        s.tela_mudou = true;
        s.ultima_saida = Instant::now();
        s.maquina.aplicar(Sinal::Saida, agora_ms);
        self.da_sessao(
            sessao,
            true,
            CorpoServidor::Saida {
                sessao: sessao.to_owned(),
                bytes: Bytes(bytes.to_vec()),
            },
        );
        self.publicar(sessao);
    }

    /// O processo saiu.
    pub fn processo_saiu(&mut self, sessao: &str, geracao: u64, codigo: Option<i32>) {
        let agora_ms = self.agora();
        let Some(s) = self.sessoes.get_mut(sessao) else {
            return;
        };
        if s.geracao != geracao {
            return;
        }
        self.last_reading(sessao);
        let Some(s) = self.sessoes.get_mut(sessao) else {
            return;
        };
        s.maquina.aplicar(Sinal::ProcessoSaiu { codigo }, agora_ms);
        s.escrita = None;
        s.mestre = None;
        // The number is free for another process from here on.
        s.pid = None;
        self.publicar(sessao);
        let motivo = motivo_fim(self.sessoes.get(sessao).map(|s| &s.maquina.estado().estado));
        self.encerrar_sessao(sessao, motivo);
    }

    fn encerrar_sessao(&mut self, sessao: &str, motivo: String) {
        let Some(s) = self.sessoes.get_mut(sessao) else {
            return;
        };
        if s.encerrada.is_some() {
            return;
        }
        s.encerrada = Some((motivo.clone(), Instant::now()));
        s.fila.clear();
        let _ = self.hades.send(Tarefa::Fim {
            sessao: sessao.to_owned(),
            motivo: motivo.clone(),
        });
        self.gerais(CorpoServidor::SessaoEncerrada {
            sessao: sessao.to_owned(),
            motivo,
        });
    }

    /// Publishes the state if it changed.
    fn publicar(&mut self, sessao: &str) {
        let Some(s) = self.sessoes.get_mut(sessao) else {
            return;
        };
        if !s.mudou() {
            return;
        }
        s.publicado = s.maquina.estado().clone();
        let estado = s.publicado.clone();
        self.da_sessao(
            sessao,
            false,
            CorpoServidor::Estado {
                sessao: sessao.to_owned(),
                estado,
            },
        );
    }

    /// Passage of time: state sources, deadlines, expired dismissals, adapter reload, clients left behind.
    pub fn tique(&mut self, n: &Compartilhado) {
        let agora_ms = self.agora();
        if self.ultima_varredura.elapsed() >= Duration::from_secs(1) {
            self.ultima_varredura = Instant::now();
            self.recarregar_adaptadores();
            self.andar_convocacoes(n);
            // The owner may have changed the language in Settings.
            argos_core::lang::load_shared(&self.env, &self.caminhos.preferencias());
            let wr = work_root(&self.env);
            if wr != self.work_root {
                self.work_root = wr.clone();
                let _ = self.hades.send(Tarefa::WorkRoot(wr));
            }
        }
        let env = self.env.clone();
        let ids: Vec<String> = self.sessoes.keys().cloned().collect();
        for id in &ids {
            if self
                .sessoes
                .get(id)
                .is_some_and(|s| s.diarios.is_none() && s.viva())
            {
                let mut s = self.sessoes.remove(id).expect("session");
                self.preparar_diarios(&mut s);
                self.sessoes.insert(id.clone(), s);
            }
            let Some(s) = self.sessoes.get_mut(id) else {
                continue;
            };
            if s.viva() {
                let unread = s.leitor_sessao.is_none();
                let falas = ler_fontes(s, &env, agora_ms);
                s.maquina.tique(agora_ms);
                let found = (unread && s.leitor_sessao.is_some())
                    .then(|| find_conversation(s, &env))
                    .flatten();
                let learned = found.is_some();
                if learned {
                    s.conversation = found;
                }
                self.guardar_falas(id, falas, agora_ms);
                self.entregar_fila(id);
                if learned {
                    self.announce(id);
                }
            }
            self.publicar(id);
        }
        for id in self.dispensas.vencidas(agora_ms) {
            self.fim_da_dispensa(&id);
        }
        self.andar_testes();
        self.sessoes.retain(|_, s| {
            s.encerrada
                .as_ref()
                .is_none_or(|(_, t)| t.elapsed() < MANTER_ENCERRADA)
        });
        let l = Self::linha(&MensagemServidor::evento(CorpoServidor::Ressincronizar {
            motivo: tr(
                "Messages dropped: the queue of this client is full",
                "Mensagens descartadas: a fila deste cliente encheu",
            )
            .into(),
        }));
        for c in self.clientes.values_mut().filter(|c| c.atrasado) {
            if c.tx.try_send(l.clone()).is_ok() {
                c.atrasado = false;
            }
        }
    }

    /// Sends the next prompt of the queue when the agent can take it.
    fn entregar_fila(&mut self, id: &str) {
        let env = self.env.clone();
        let agora_ms = self.agora();
        let Some(s) = self.sessoes.get_mut(id) else {
            return;
        };
        if s.fila.is_empty() || s.espera_para_prompt(agora_ms).is_some() {
            return;
        }
        let Some(texto) = s.fila.pop_front() else {
            return;
        };
        if let Err((_, m)) = s.escrever_prompt(&texto, &env) {
            eprintln!("argos: a queued prompt of {} did not go: {m}", s.nome);
        }
    }

    /// Keeps the new lines read from the session file and tells who subscribes to the state of the session.
    fn guardar_falas(&mut self, id: &str, falas: Vec<FalaSessao>, agora_ms: i64) {
        if falas.is_empty() {
            return;
        }
        let Some(s) = self.sessoes.get_mut(id) else {
            return;
        };
        let novas: Vec<FalaConversa> = falas
            .into_iter()
            .map(|f| FalaConversa {
                quem: f.quem,
                texto: f.texto,
                em_ms: agora_ms,
            })
            .collect();
        s.conversa.extend(novas.iter().cloned());
        let sobra = s.conversa.len().saturating_sub(MAX_FALAS);
        s.conversa.drain(..sobra);
        self.da_sessao(
            id,
            false,
            CorpoServidor::Conversa {
                sessao: id.to_owned(),
                falas: novas,
            },
        );
    }

    fn fim_da_dispensa(&mut self, id: &str) {
        let agora_ms = self.agora();
        if let Some(t) = self.tokens.remove(id) {
            self.vencidos.insert(t);
        }
        self.last_reading(id);
        let Some(s) = self.sessoes.get_mut(id) else {
            return;
        };
        s.maquina.aplicar(Sinal::Dispensado, agora_ms);
        s.escrita = None;
        if let Some(pid) = s.pid {
            processo::encerrar(pid, PRAZO_ENCERRAR);
        }
        let resumo = trf!("dismissed {}", "dispensou {}", s.nome);
        let s = self.sessoes.get(id).expect("session");
        self.diario(s, diario::KIND_DISPENSADO, &resumo);
        self.publicar(id);
        self.encerrar_sessao(id, tr("Dismissed", "Dispensado").into());
    }

    fn recarregar_adaptadores(&mut self) {
        let pasta = self.caminhos.adaptadores();
        let nova = assinar_pasta(&pasta);
        if nova == self.pasta {
            return;
        }
        let mut mudados: Vec<PathBuf> = nova
            .iter()
            .filter(|(p, sig)| self.pasta.get(*p) != Some(sig))
            .map(|(p, _)| p.clone())
            .collect();
        mudados.extend(
            self.pasta
                .keys()
                .filter(|p| !nova.contains_key(*p))
                .cloned(),
        );
        self.pasta = nova;
        for arq in mudados {
            let id = arq
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let antes = self.registro.adaptador(&id);
            let r = self.registro.recarregar(&arq);
            let depois = self.registro.adaptador(&id);
            let (mensagem, erro) = match &r {
                Recarga::Ignorado | Recarga::SemMudanca { .. } => continue,
                Recarga::Novo { .. } => (trf!("New adapter: {id}", "Adaptador novo: {id}"), None),
                Recarga::Invalida { erro, mantida, .. } => (
                    if *mantida {
                        trf!(
                            "{id} does not load; the live agents stay on the last valid version",
                            "{id} não carrega; os agentes vivos seguem na última versão válida"
                        )
                    } else {
                        trf!("{id} does not load", "{id} não carrega")
                    },
                    Some(erro.to_string()),
                ),
                Recarga::Aplicada { diferenca, .. } => {
                    (self.aplicar_aos_vivos(&id, diferenca), None)
                }
                Recarga::Removido { volta_fabrica, .. } => {
                    let d = match (&antes, &depois) {
                        (Some(a), Some(b)) => argos_core::adaptador::diferenca(a, b),
                        _ => Diferenca::default(),
                    };
                    let m = self.aplicar_aos_vivos(&id, &d);
                    if *volta_fabrica {
                        (
                            trf!(
                                "Your {id} was deleted; the built-in one is used. {m}",
                                "Seu {id} foi apagado; vale o de fábrica. {m}"
                            ),
                            None,
                        )
                    } else {
                        (
                            trf!(
                                "The adapter {id} was deleted",
                                "O adaptador {id} foi apagado"
                            ),
                            None,
                        )
                    }
                }
            };
            self.gerais(CorpoServidor::AdaptadorRecarregado {
                adaptador: id,
                mensagem,
                erro,
            });
        }
    }

    /// Applies to the live agents of the type the parts that hold at once; returns the sentence for the strip.
    fn aplicar_aos_vivos(&mut self, id: &str, d: &Diferenca) -> String {
        let Some(novo) = self.registro.adaptador(id) else {
            return String::new();
        };
        let na_hora = d.na_hora();
        let proximos = d.para_proximos();
        let mut vivos = 0;
        if !na_hora.is_empty() {
            for s in self
                .sessoes
                .values_mut()
                .filter(|s| s.viva() && s.adaptador.id() == id)
            {
                let mesclado = Adaptador {
                    contrato: s.adaptador.contrato,
                    identidade: s.adaptador.identidade.clone(),
                    iniciar: s.adaptador.iniciar.clone(),
                    mandar_prompt: s.adaptador.mandar_prompt.clone(),
                    ..(*novo).clone()
                };
                s.maquina.usar_adaptador(&mesclado);
                if let Some(ds) = &mut s.diarios
                    && let Some(ev) = &mesclado.ler_estado.eventos
                {
                    for l in ds.iter_mut() {
                        l.usar_eventos(ev.clone());
                    }
                }
                if let Some(l) = &mut s.leitor_sessao {
                    l.usar_custo(mesclado.custo_contexto.clone());
                }
                s.adaptador = Arc::new(mesclado);
                vivos += 1;
            }
        }
        let nomes = |v: &[argos_core::adaptador::Parte]| {
            v.iter().map(|p| p.nome()).collect::<Vec<_>>().join(", ")
        };
        let mut partes = Vec::new();
        if !na_hora.is_empty() {
            partes.push(match vivos {
                0 => trf!(
                    "{} apply now (no live agent uses {id})",
                    "{} vale agora (nenhum agente vivo usa {id})",
                    nomes(&na_hora)
                ),
                1 => trf!(
                    "{} apply now to 1 live agent",
                    "{} vale agora para 1 agente vivo",
                    nomes(&na_hora)
                ),
                k => trf!(
                    "{} apply now to {k} live agents",
                    "{} vale agora para {k} agentes vivos",
                    nomes(&na_hora)
                ),
            });
        }
        if !proximos.is_empty() {
            partes.push(trf!(
                "{} apply to the next recruits",
                "{} vale para os próximos recrutas",
                nomes(&proximos)
            ));
        }
        format!("{id}: {}", partes.join("; "))
    }

    /// Clean stop: each agent goes to "Ended" with the reason, the clients are told, and the processes get `SIGHUP`
    /// (and `SIGKILL` if they do not leave in time).
    pub fn encerrar_tudo(&mut self) {
        let agora_ms = self.agora();
        let ids: Vec<String> = self.sessoes.keys().cloned().collect();
        for id in ids {
            self.last_reading(&id);
            let Some(s) = self.sessoes.get_mut(&id) else {
                continue;
            };
            if !s.viva() {
                continue;
            }
            s.maquina.aplicar(Sinal::SupervisorMorreu, agora_ms);
            s.escrita = None;
            if let Some(p) = s.pid {
                processo::sinalizar(p, rustix::process::Signal::HUP);
            }
            self.publicar(&id);
            self.encerrar_sessao(
                &id,
                tr("The supervisor stopped", "O supervisor parou").into(),
            );
        }
    }
}

fn so_o_dono(o_que: &str) -> Falha {
    falha(
        CodigoErro::PedidoInvalido,
        trf!(
            "Only the owner can {o_que}, in the app or in a terminal outside Argos; from inside an agent, use `argos proposal`",
            "Só o dono pode {o_que}, no app ou num terminal fora do Argos; de dentro de um agente, use `argos proposal`"
        ),
    )
}

fn primeira_maiuscula(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn descrever_alvo(a: &AlvoEnquadrar) -> String {
    match a {
        AlvoEnquadrar::Agente(s) => trf!("agent {s}", "agente {s}"),
        AlvoEnquadrar::Projeto(p) => trf!("project {p}", "projeto {p}"),
        AlvoEnquadrar::Convocacao(c) => trf!("summons {c}", "convocação {c}"),
    }
}

fn motivo_fim(e: Option<&Estado>) -> String {
    match e {
        Some(Estado::Encerrado { motivo } | Estado::Erro { motivo }) => motivo.clone(),
        _ => tr("Finished", "Terminou").into(),
    }
}

fn aplicar_tamanho(s: &mut Sessao, t: (u16, u16)) {
    if s.tamanho == t {
        return;
    }
    s.tamanho = t;
    if let Some(m) = &s.mestre {
        processo::redimensionar(m.as_ref(), t);
    }
    if let (Some(l), Some(c)) = (
        std::num::NonZeroU16::new(t.1),
        std::num::NonZeroU16::new(t.0),
    ) {
        s.tela.set_size(l, c);
    }
    s.tela_mudou = true;
}

/// Reads the three state sources of the session; returns the new lines of the conversation.
fn ler_fontes(s: &mut Sessao, env: &Env, agora_ms: i64) -> Vec<FalaSessao> {
    if let Some(ds) = &mut s.diarios {
        let mut sinais = Vec::new();
        for l in ds.iter_mut() {
            sinais.extend(l.ler());
        }
        for e in sinais {
            s.maquina.aplicar(Sinal::Evento(e), agora_ms);
        }
    }
    let falas = read_session_file(s, env, agora_ms);
    if s.tela_mudou && s.ultima_tela.elapsed() >= Duration::from_millis(150) {
        s.tela_mudou = false;
        s.ultima_tela = Instant::now();
        let t = tela::texto(&s.tela);
        s.maquina.aplicar(Sinal::Tela(t), agora_ms);
    }
    falas
}

fn read_session_file(s: &mut Sessao, env: &Env, agora_ms: i64) -> Vec<FalaSessao> {
    if s.leitor_sessao.is_none()
        && s.procurou_sessao
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(1))
    {
        s.procurou_sessao = Some(Instant::now());
        s.leitor_sessao = leitor_de_sessao(s, env);
    }
    if let Some(l) = &mut s.leitor_sessao
        && let Some(mut leitura) = l.ler()
    {
        let mut falas = std::mem::take(&mut leitura.falas);
        if s.shared_dir && s.sessao_agente.is_none() {
            // The file may be the one of the other agent.
            leitura.last_answer = None;
            falas.clear();
        }
        s.maquina.aplicar(Sinal::Sessao(leitura), agora_ms);
        return falas;
    }
    Vec::new()
}

/// Where the adapter reads the session from.
fn session_source(a: &Adaptador) -> Option<(&Molde, Leitor)> {
    match (&a.ler_estado.sessao, &a.custo_contexto) {
        (Some(f), _) => Some((&f.arquivo, f.leitor)),
        (None, Some(c)) => Some((c.arquivo.as_ref()?, c.leitor)),
        (None, None) => None,
    }
}

fn reads_codex(a: &Adaptador) -> bool {
    session_source(a).is_some_and(|(_, l)| l == Leitor::CodexJsonl)
}

fn codex_agent(s: &Sessao) -> CodexAgent<'_> {
    let since = s.inicio.duration_since(SystemTime::UNIX_EPOCH);
    CodexAgent {
        id: s.sessao_agente.as_deref(),
        dir: &s.dir,
        since_ms: since.map_or(0, |d| d.as_millis() as i64),
    }
}

/// The conversation that "Recruit again" can resume, for an adapter that cannot choose the id at the start. `None` when
/// it is not certain which one it is.
fn find_conversation(s: &Sessao, env: &Env) -> Option<String> {
    let resumes = s.adaptador.iniciar.sessao.as_ref()?;
    if s.shared_dir || s.sessao_agente.is_some() || resumes.retomar.is_empty() {
        return None;
    }
    let (molde, leitor) = session_source(&s.adaptador)?;
    if leitor != Leitor::CodexJsonl {
        return None;
    }
    codex_agent(s).conversation(&session_files(molde, &s.valores(env), s.inicio))
}

fn leitor_de_sessao(s: &Sessao, env: &Env) -> Option<LeitorSessao> {
    let (molde, leitor) = session_source(&s.adaptador)?;
    let files = session_files(molde, &s.valores(env), s.inicio);
    let file = match leitor {
        Leitor::CodexJsonl => codex_agent(s).rollout(&files)?,
        Leitor::ClaudeJsonl => files.into_iter().next()?,
    };
    Some(LeitorSessao::novo(
        file,
        leitor,
        s.adaptador.custo_contexto.clone(),
    ))
}

/// Connects the PTY to the session: threads that read, wait for the child and write, with a new generation.
fn ligar(n: &Compartilhado, s: &mut Sessao, pty: processo::Pty) {
    s.geracao += 1;
    let g = s.geracao;
    let (tx, rx) = std::sync::mpsc::sync_channel(FILA_PTY);
    let processo::Pty {
        mestre,
        mut leitor,
        escritor,
        mut filho,
        ..
    } = pty;
    s.mestre = Some(mestre);
    s.escrita = Some(tx);
    let nome = format!("argos-pty-{}", s.id);
    let _ = std::thread::Builder::new()
        .name(nome.clone())
        .spawn(move || processo::escrever(rx, escritor));
    let (n1, id1) = (n.clone(), s.id.clone());
    let _ = std::thread::Builder::new()
        .name(nome.clone())
        .spawn(move || {
            let mut buf = vec![0u8; 16 * 1024];
            loop {
                match std::io::Read::read(&mut leitor, &mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => travar(&n1).saida(&id1, g, &buf[..k]),
                }
            }
        });
    let (n2, id2) = (n.clone(), s.id.clone());
    let _ = std::thread::Builder::new().name(nome).spawn(move || {
        let st = filho.wait();
        let codigo = match &st {
            Ok(st) if st.signal().is_some() => None,
            Ok(st) => Some(st.exit_code() as i32),
            Err(_) => None,
        };
        travar(&n2).processo_saiu(&id2, g, codigo);
    });
}
