//! Fonte falsa e determinística: os cenários das telas aprovadas, sem supervisor. `argos-app --demo [cenario]`.
//!
//! Os pedidos têm efeito de verdade no retrato (responder tira a pendência, dispensar dá 5 s, recrutar faz o nó
//! nascer em "Iniciando" e ficar pronto, gravar o canvas confere a revisão), e os terminais recebem bytes ANSI. Com
//! `ARGOS_DEMO_PARADO=1`, nada se move sozinho (capturas).

use argos_core::tr;
use argos_core::trf;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use argos_core::adaptador::{Disponibilidade, FABRICA, Registro};
use argos_core::caminhos::WorkRoot;
use argos_core::canvas::{Camera, Canvas, FormaCabo, NoAgente, Ponto, Tamanho, enquadrar_caixa};
use argos_core::estado::{
    Contexto, Escolha, Estado, EstadoAgente, Opcao, Pendencia, TipoPendencia, TrocaEmCurso,
};
use argos_core::proposta::{AlvoEnquadrar, Escopo, PedidoRecrutar, Proposta};
use argos_core::protocolo::{CodigoErro, JANELA_DESFAZER_MS, PropostaAberta, ResumoSessao};

use super::modelo::*;
use super::{Comando, Evento, Fonte, Passo, TelaDoTerminal};

/// Os cenários da demo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cenario {
    /// 1.1: onze agentes e quatro decisões.
    Padrao,
    /// 1.2: nove agentes trabalhando, caixa vazia.
    NinguemEsperando,
    /// 1.3: vinte e três agentes, zoom distante.
    Muitos,
    /// 1.4: o coordenador propõe recrutar três revisores.
    PedidoAoTime,
    PrimeiraVez,
    SupervisorNaoResponde,
    SupervisorMorreu,
    CanvasIlegivel,
    SemWorkRoot,
    AdaptadorQuebrado,
    TesteDeAdaptador,
}

impl Cenario {
    pub const TODOS: [Cenario; 11] = [
        Cenario::Padrao,
        Cenario::NinguemEsperando,
        Cenario::Muitos,
        Cenario::PedidoAoTime,
        Cenario::PrimeiraVez,
        Cenario::SupervisorNaoResponde,
        Cenario::SupervisorMorreu,
        Cenario::CanvasIlegivel,
        Cenario::SemWorkRoot,
        Cenario::AdaptadorQuebrado,
        Cenario::TesteDeAdaptador,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Cenario::Padrao => "padrao",
            Cenario::NinguemEsperando => "ninguem-esperando",
            Cenario::Muitos => "muitos",
            Cenario::PedidoAoTime => "pedido-ao-time",
            Cenario::PrimeiraVez => "primeira-vez",
            Cenario::SupervisorNaoResponde => "supervisor-nao-responde",
            Cenario::SupervisorMorreu => "supervisor-morreu",
            Cenario::CanvasIlegivel => "canvas-ilegivel",
            Cenario::SemWorkRoot => "sem-work-root",
            Cenario::AdaptadorQuebrado => "adaptador-quebrado",
            Cenario::TesteDeAdaptador => "teste-de-adaptador",
        }
    }

    pub fn de_nome(s: &str) -> Option<Cenario> {
        Cenario::TODOS.into_iter().find(|c| c.nome() == s)
    }
}

const MIN: i64 = 60_000;
const SEG: i64 = 1_000;
const COLS: u16 = 64;
const LINHAS: u16 = 20;

// Pedaços de ANSI.
/// Projeto e os agentes dele (nome, adaptador, estado) no cenário "muitos".
type GrupoDaDemo = (&'static str, &'static [(&'static str, &'static str, u8)]);

const APAGADO: &str = "\x1b[2m";
const VERDE: &str = "\x1b[32m";
const VERMELHO: &str = "\x1b[31m";
const NEGRITO: &str = "\x1b[1m";
const FIM: &str = "\x1b[0m";

fn lendo(s: &str) -> String {
    format!("{APAGADO}●{FIM} {APAGADO}{s}{FIM}\r\n")
}

/// O que a demo faz depois, no relógio dela.
#[derive(Clone, Debug, PartialEq)]
enum Agenda {
    /// Iniciando → Trabalhando.
    Pronto(String),
    /// Trabalhando → Ocioso, depois de um prompt.
    Terminou(String),
    /// O coordenador responde ao pedido com uma proposta.
    CoordenadorPropoe(String),
    /// A troca de modelo confirmou.
    TrocaConfirmou(String, String),
    /// A dispensa venceu.
    DispensaVenceu(String),
    /// Supervisor que não responde: tenta de novo.
    TentarSupervisor,
}

/// Saída que um agente escreve aos poucos.
#[derive(Clone, Debug)]
struct Roteiro {
    linhas: Vec<String>,
    i: usize,
    proximo_ms: i64,
    intervalo_ms: i64,
}

pub struct FonteDemo {
    cenario: Cenario,
    m: ModeloDoApp,
    telas: BTreeMap<String, TelaDoTerminal>,
    eventos: Vec<Evento>,
    agenda: Vec<(i64, Agenda)>,
    roteiros: BTreeMap<String, Roteiro>,
    /// O canvas "em disco": `None` é ilegível.
    disco: Option<Canvas>,
    ultima_boa: Option<Canvas>,
    seq: u64,
    parado: bool,
    mudou: bool,
}

/// Agente de demonstração.
struct A<'a> {
    nome: &'a str,
    adaptador: &'a str,
    projeto: Option<&'a str>,
    estado: Estado,
    desde: i64,
    modelo: Option<&'a str>,
    esforco: Option<&'a str>,
    custo: Option<f64>,
    contexto: Option<u8>,
    inferido: bool,
}

fn a<'a>(nome: &'a str, adaptador: &'a str, projeto: Option<&'a str>, estado: Estado) -> A<'a> {
    A {
        nome,
        adaptador,
        projeto,
        estado,
        desde: 0,
        modelo: None,
        esforco: None,
        custo: None,
        contexto: None,
        inferido: false,
    }
}

impl<'a> A<'a> {
    fn ha(mut self, ms: i64) -> Self {
        self.desde = ms;
        self
    }
    fn modelo(mut self, m: &'a str, e: Option<&'a str>) -> Self {
        self.modelo = Some(m);
        self.esforco = e;
        self
    }
    fn custo(mut self, c: f64, ctx: Option<u8>) -> Self {
        self.custo = Some(c);
        self.contexto = ctx;
        self
    }
    fn inferido(mut self) -> Self {
        self.inferido = true;
        self
    }
}

fn pergunta(
    id: &str,
    texto: &str,
    opcoes: &[&str],
    recomendada: Option<usize>,
    desde: i64,
) -> Pendencia {
    let mut p = Pendencia::padrao(id, TipoPendencia::Pergunta, texto, desde, false);
    p.opcoes = opcoes
        .iter()
        .enumerate()
        .map(|(i, r)| Opcao {
            rotulo: (*r).to_owned(),
            escolha: Escolha::Opcao(i as u32 + 1),
        })
        .collect();
    p.recomendada = recomendada;
    p
}

fn proposta_aberta(id: &str, proposta: Proposta, desde: i64) -> PropostaAberta {
    let mut p = Pendencia::padrao(
        format!("pend-{id}"),
        TipoPendencia::Proposta,
        proposta.resumo(),
        desde,
        false,
    );
    p.proposta = Some(proposta.clone());
    PropostaAberta {
        id: id.to_owned(),
        proposta,
        autor: Some(tr("coordinator", "coordenador").into()),
        pendencia: p,
    }
}

/// The name of a sample role in the current language.
pub(crate) fn papel(nome: &'static str) -> &'static str {
    match nome {
        "investigador" => tr("investigator", nome),
        "autor" => tr("author", nome),
        "revisor" => tr("reviewer", nome),
        "testador" => tr("tester", nome),
        "revisor-claude" => tr("reviewer-claude", nome),
        "revisor-codex" => tr("reviewer-codex", nome),
        "revisor-gemini" => tr("reviewer-gemini", nome),
        _ => nome,
    }
}

fn revisor(nome: &str, adaptador: &str, modelo: &str, esforco: Option<&str>) -> PedidoRecrutar {
    PedidoRecrutar {
        adaptador: adaptador.into(),
        dir: "~/worktrees/argos/proposta".into(),
        prompt_inicial: Some(
            tr(
                "Review PR #1 and point out what breaks.",
                "Revise a PR #1 e aponte o que quebra.",
            )
            .into(),
        ),
        modelo: Some(modelo.into()),
        esforco: esforco.map(str::to_owned),
        nome: Some(nome.into()),
        projeto: Some("Argos".into()),
        ..Default::default()
    }
}

impl FonteDemo {
    pub fn nova(cenario: Cenario, agora_ms: i64) -> FonteDemo {
        let mut f = FonteDemo {
            cenario,
            m: ModeloDoApp::vazio(agora_ms),
            telas: BTreeMap::new(),
            eventos: Vec::new(),
            agenda: Vec::new(),
            roteiros: BTreeMap::new(),
            disco: None,
            ultima_boa: None,
            seq: 0,
            parado: std::env::var("ARGOS_DEMO_PARADO").is_ok_and(|v| v == "1"),
            mudou: true,
        };
        f.m.supervisor = EstadoSupervisor::Conectado;
        f.m.ja_usado = true;
        f.m.pasta_estado = PathBuf::from("~/.local/state/argos");
        f.m.work_root = WorkRoot::Presente(PathBuf::from("~/.claude/hades/work"));
        for (id, _) in FABRICA {
            f.m.disponibilidade.insert(
                (*id).to_owned(),
                Disponibilidade::Pronto {
                    programa: PathBuf::from(format!("/usr/bin/{id}")),
                },
            );
        }
        f.montar();
        f.disco = Some(f.m.canvas.clone());
        f.ultima_boa = f.disco.clone();
        f.m.versao = 1;
        f
    }

    pub fn cenario(&self) -> Cenario {
        self.cenario
    }

    fn agora(&self) -> i64 {
        self.m.agora_ms
    }

    fn novo_id(&mut self, prefixo: &str) -> String {
        self.seq += 1;
        format!("{prefixo}-{}", self.seq)
    }

    /// Acrescenta um agente, a tela e o nó (na posição dada; sem ela, ao lado do projeto).
    fn agente(&mut self, d: A<'_>, pos: Option<(f32, f32, f32, f32)>, saida: &str) -> String {
        let agora = self.agora();
        let sessao = format!("s-{}", d.nome);
        let desde = agora - d.desde;
        let estado = EstadoAgente {
            estado: d.estado,
            reason: None,
            fonte: if d.inferido {
                argos_core::estado::Fonte::Tela
            } else {
                argos_core::estado::Fonte::Evento
            },
            inferido: d.inferido,
            desde_ms: desde,
            ultimo_sinal_ms: desde,
            modelo: d.modelo.map(str::to_owned),
            custo_usd: d.custo,
            contexto: d.contexto.map(|p| Contexto {
                usados: u64::from(p) * 2_000,
                janela: Some(200_000),
            }),
            trocando: None,
            avisos: Vec::new(),
            ultima_resposta: None,
        };
        let resumo = ResumoSessao {
            sessao: sessao.clone(),
            nome: d.nome.to_owned(),
            adaptador: d.adaptador.to_owned(),
            dir: format!(
                "~/worktrees/{}/{}",
                d.projeto.unwrap_or("avulso").to_lowercase(),
                d.nome
            ),
            projeto: d.projeto.map(str::to_owned),
            convocacao: None,
            sessao_agente: Some(format!("{}-sessao", d.nome)),
            pid: Some(4000 + self.m.agentes.len() as u32),
            inicio_ms: desde - 20 * MIN,
            estado,
            dispensando_ate_ms: None,
            coordenador: false,
            teste: false,
        };
        let adaptador = self.m.registro.adaptador(d.adaptador);
        let retomavel = adaptador
            .as_ref()
            .and_then(|a| a.iniciar.sessao.as_ref())
            .is_some_and(|s| !s.retomar.is_empty());
        let modelos = adaptador
            .as_ref()
            .map(|a| a.modelos_troca().to_vec())
            .unwrap_or_default();
        let troca = adaptador
            .as_ref()
            .and_then(|a| a.trocar_modelo.as_ref())
            .is_some();
        self.m.agentes.push(Agente {
            resumo,
            esforco: d.esforco.map(str::to_owned),
            branch: d.projeto.map(|_| format!("feat/{}", d.nome)),
            retomavel,
            troca_modelo: troca,
            modelos,
        });
        let tela = TelaDoTerminal::nova(LINHAS, COLS);
        tela.alimentar(saida.as_bytes());
        self.telas.insert(sessao.clone(), tela);
        let no = NoAgente {
            sessao: sessao.clone(),
            nome: d.nome.to_owned(),
            adaptador: d.adaptador.to_owned(),
            projeto: d.projeto.map(str::to_owned),
            ..Default::default()
        };
        match pos {
            Some((x, y, w, h)) => {
                self.m.canvas.nos.push(argos_core::canvas::No {
                    id: format!("no-{}", d.nome),
                    pos: Ponto { x, y },
                    tam: Tamanho { w, h },
                    tipo: argos_core::canvas::TipoNo::Agente(no),
                });
            }
            None => {
                self.m
                    .canvas
                    .adicionar_recrutado(format!("no-{}", d.nome), no);
            }
        }
        sessao
    }

    fn na_convocacao(&mut self, sessao: &str, conv: &str) {
        if let Some(a) = self.m.agente_mut(sessao) {
            a.resumo.convocacao = Some(conv.to_owned());
        }
        for n in &mut self.m.canvas.nos {
            if let argos_core::canvas::TipoNo::Agente(a) = &mut n.tipo
                && a.sessao == sessao
            {
                a.convocacao = Some(conv.to_owned());
            }
        }
    }

    fn roteiro(&mut self, sessao: &str, linhas: &[&str], intervalo_ms: i64) {
        self.roteiros.insert(
            sessao.to_owned(),
            Roteiro {
                linhas: linhas.iter().map(|s| (*s).to_owned()).collect(),
                i: 0,
                proximo_ms: self.agora() + intervalo_ms,
                intervalo_ms,
            },
        );
    }

    fn enquadrar(&mut self, alvo: AlvoEnquadrar) {
        if let Some(c) = self.m.canvas.caixa(&alvo) {
            self.m.canvas.camera = enquadrar_caixa(
                c,
                Tamanho {
                    w: 1440.0 - 56.0 - 392.0,
                    h: 900.0 - 26.0,
                },
                96.0,
            );
        }
    }

    fn montar(&mut self) {
        match self.cenario {
            Cenario::Padrao | Cenario::TesteDeAdaptador => self.padrao(),
            Cenario::NinguemEsperando => self.ninguem(),
            Cenario::Muitos => self.muitos(),
            Cenario::PedidoAoTime => self.pedido(),
            Cenario::PrimeiraVez => {
                self.m.ja_usado = false;
                self.m.coordenador.sessao = Some("s-coordenador".into());
                self.m.disponibilidade.insert(
                    "agy".into(),
                    Disponibilidade::Indisponivel {
                        motivo: tr("`agy` is not on the PATH", "`agy` não está no PATH").into(),
                    },
                );
            }
            Cenario::SupervisorNaoResponde => {
                self.quatro();
                let agora = self.agora();
                self.m.supervisor = EstadoSupervisor::NaoResponde {
                    desde_ms: agora - 2 * MIN,
                    proxima_tentativa_ms: agora + 3 * SEG,
                };
            }
            Cenario::SupervisorMorreu => {
                self.quatro();
                let agora = self.agora();
                let ids: Vec<String> = self.m.agentes.iter().map(|a| a.id().to_owned()).collect();
                for s in &ids {
                    if let Some(a) = self.m.agente_mut(s) {
                        a.resumo.estado.estado = Estado::Encerrado {
                            motivo: tr("the supervisor stopped", "o supervisor parou").into(),
                        };
                        a.resumo.estado.desde_ms = agora - 2 * MIN;
                    }
                    self.m.canvas.marcar_encerrado(s, agora - 2 * MIN, true);
                }
                self.m.supervisor = EstadoSupervisor::Morreu {
                    em_ms: agora - 2 * MIN,
                    motivo: tr("out of memory (OOM)", "sem memória (OOM)").into(),
                };
            }
            Cenario::CanvasIlegivel => {
                self.quatro();
                let boa = self.m.canvas.clone();
                self.m.situacao_canvas = SituacaoCanvas::Ilegivel {
                    erro: tr("not valid JSON at line 3", "não é JSON válido na linha 3").into(),
                    ultima_boa: Some(Box::new(boa)),
                };
                // Lado a lado: as posições salvas não abriram.
                for (i, n) in self.m.canvas.nos.iter_mut().enumerate() {
                    n.pos = Ponto {
                        x: i as f32 * (n.tam.w + 24.0),
                        y: 0.0,
                    };
                }
                self.enquadrar_tudo();
            }
            Cenario::SemWorkRoot => {
                self.quatro();
                self.m.work_root = WorkRoot::Ausente {
                    sugerido: PathBuf::from("~/.hades"),
                };
            }
            Cenario::AdaptadorQuebrado => {
                self.padrao();
                self.adaptador_quebrado();
            }
        }
    }

    fn enquadrar_tudo(&mut self) {
        let caixa = self
            .m
            .canvas
            .nos
            .iter()
            .map(|n| n.retangulo())
            .reduce(|a, b| a.uniao(&b));
        if let Some(c) = caixa {
            self.m.canvas.camera = enquadrar_caixa(
                c,
                Tamanho {
                    w: 1440.0 - 56.0 - 392.0,
                    h: 900.0 - 26.0,
                },
                48.0,
            );
        }
    }

    fn adaptador_quebrado(&mut self) {
        let pasta = std::env::temp_dir().join(format!("argos-demo-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&pasta);
        let _ = std::fs::write(
            pasta.join("aider.toml"),
            "contrato = 1\n\n[identidade]\nid = \"aider\"\nnome = \"Aider\"\n\n[iniciar]\ncomando = [\"aider\"\nprazo_pronto_s = 60\n",
        );
        self.m.registro = Registro::carregar(&pasta);
    }

    fn coordenador(&mut self, estado: Estado, ha: i64, custo: f64) {
        let agora = self.agora();
        self.m.coordenador.sessao = Some("s-coordenador".into());
        self.m.coordenador.estado = estado_agente(estado, agora - ha);
        self.m.custos.coordenador_usd = Some(custo);
    }

    fn padrao(&mut self) {
        let agora = self.agora();
        self.coordenador(Estado::Ocioso, 6 * MIN, 0.36);
        self.m.custos.dia_usd = 4.18;
        self.m.ultima_resposta_ms = Some(agora - 12 * MIN);

        let p_diario = pergunta(
            "pend-diario",
            tr(
                "Keep the journal's `ts` field in seconds or move to milliseconds?",
                "Manter o campo `ts` do diário em segundos ou passar para milissegundos?",
            ),
            &[
                tr(
                    "Milliseconds, with a migration\nThe v1 journal is still read; new writes use ms.",
                    "Milissegundos, com migração\nO diário v1 continua lido; a escrita nova usa ms.",
                ),
                tr(
                    "Keep seconds\nNo migration; events in the same second lose their order.",
                    "Manter segundos\nSem migração; eventos no mesmo segundo perdem a ordem.",
                ),
            ],
            Some(0),
            agora - 9 * MIN,
        );
        self.agente(
            a(
                "diario-v2",
                "opencode",
                Some("Hades-Core"),
                Estado::EsperandoVoce {
                    pendencia: p_diario,
                },
            )
            .ha(9 * MIN)
            .modelo("qwen3-coder", Some(tr("high", "alto")))
            .custo(0.09, Some(17)),
            Some((0.0, 0.0, 400.0, 330.0)),
            &[
                lendo(tr(
                    "Reading crates/core/src/diario.rs",
                    "Lendo crates/core/src/diario.rs",
                )),
                lendo(tr(
                    "Reading testes/diario_v1.jsonl (2,140 lines)",
                    "Lendo testes/diario_v1.jsonl (2 140 linhas)",
                )),
                tr(
                    "The \"ts\" field is written in seconds.\r\n",
                    "O campo \"ts\" é gravado em segundos.\r\n",
                )
                .into(),
                tr(
                    "Events in the same second lose their order.\r\n\r\n",
                    "Eventos no mesmo segundo perdem a ordem.\r\n\r\n",
                )
                .into(),
                tr(
                    "Question: keep the \"ts\" field in seconds\r\n",
                    "Pergunta: manter o campo \"ts\" em segundos\r\n",
                )
                .into(),
                tr(
                    "or move to milliseconds?\r\n",
                    "ou passar para milissegundos?\r\n",
                )
                .into(),
                tr(
                    "  1. Milliseconds, with a migration\r\n",
                    "  1. Milissegundos, com migração\r\n",
                )
                .into(),
                tr("  2. Keep seconds\r\n", "  2. Manter segundos\r\n").into(),
            ]
            .concat(),
        );
        let lock = self.agente(
            a("lock-ttl", "agy", Some("Hades-Core"), Estado::Trabalhando)
                .ha(3 * MIN)
                .modelo("agy", Some(tr("default", "padrão")))
                .custo(0.31, Some(44)),
            Some((424.0, 0.0, 400.0, 180.0)),
            &[
                "$ cargo test -p hades-core lock\r\n".to_owned(),
                "running 18 tests\r\n".into(),
                format!("test lock::expira_sem_dono ... {VERDE}ok{FIM}\r\n"),
                format!("test lock::renova_antes_do_ttl ... {VERDE}ok{FIM}\r\n"),
                format!("test lock::dono_morto_libera ... {VERDE}ok{FIM}\r\n"),
                format!("  {APAGADO}‣ 3/18{FIM}"),
            ]
            .concat(),
        );
        self.roteiro(
            &lock,
            &[
                "\r\x1b[Ktest lock::dois_donos_brigam ... \x1b[32mok\x1b[0m\r\n  \x1b[2m‣ 4/18\x1b[0m",
                "\r\x1b[Ktest lock::arquivo_some ... \x1b[32mok\x1b[0m\r\n  \x1b[2m‣ 5/18\x1b[0m",
                "\r\x1b[Ktest lock::ttl_zero ... \x1b[32mok\x1b[0m\r\n  \x1b[2m‣ 6/18\x1b[0m",
            ],
            1_500,
        );
        self.agente(
            a(
                "bench-lock",
                "codex",
                Some("Hades-Core"),
                Estado::Erro {
                    motivo: tr("the benchmark failed", "o benchmark falhou").into(),
                },
            )
            .ha(4 * MIN)
            .modelo("gpt-5", Some(tr("medium", "médio")))
            .custo(0.22, Some(9)),
            Some((424.0, 204.0, 400.0, 126.0)),
            &[
                format!("{APAGADO}${FIM} cargo bench -p hades-core lock\r\n"),
                "thread 'main' panicked at benches/lock.rs:88:5\r\n".into(),
                format!("called `Result::unwrap()` on an `Err` value: {VERMELHO}Timeout{FIM}\r\n"),
            ]
            .concat(),
        );

        // Squad convocado.
        let inv = self.agente(
            a(
                papel("investigador"),
                "claude-code",
                Some("Hades-Core"),
                Estado::Encerrado {
                    motivo: tr("delivered", "entregou").into(),
                },
            )
            .ha(3 * MIN)
            .modelo("sonnet", Some(tr("high", "alto")))
            .custo(0.41, Some(30)),
            Some((0.0, 420.0, 400.0, 240.0)),
            tr(
                "> causa.md delivered to the squad\r\n",
                "> causa.md entregue ao squad\r\n",
            ),
        );
        let mut p_autor = Pendencia::padrao(
            "pend-autor",
            TipoPendencia::Permissao,
            "Bash: cargo test -p hades-core concorrencia",
            agora - 6 * MIN,
            true,
        );
        p_autor.inferida = false;
        let autor = self.agente(
            a(
                papel("autor"),
                "claude-code",
                Some("Hades-Core"),
                Estado::EsperandoVoce { pendencia: p_autor },
            )
            .ha(6 * MIN)
            .modelo("sonnet", Some(tr("high", "alto")))
            .custo(0.30, Some(41)),
            Some((424.0, 420.0, 400.0, 240.0)),
            &[
                lendo(tr(
                    "Reading the investigator's causa.md",
                    "Lendo causa.md do investigador",
                )),
                tr(
                    "Question: may I run the concurrency tests?\r\n",
                    "Pergunta: posso rodar os testes de concorrência?\r\n",
                )
                .into(),
            ]
            .concat(),
        );
        self.na_convocacao(&inv, "conv-concorrencia");
        self.na_convocacao(&autor, "conv-concorrencia");
        if let Some(n) = self
            .m
            .canvas
            .nos
            .iter_mut()
            .find(|n| n.id == format!("no-{}", papel("investigador")))
            && let argos_core::canvas::TipoNo::Agente(a) = &mut n.tipo
        {
            a.encerrado_em_ms = Some(agora - 3 * MIN);
        }
        let _ = self.m.canvas.ligar(
            &format!("no-{}", papel("investigador")),
            &format!("no-{}", papel("autor")),
            FormaCabo::Reto,
            Some("causa.md".into()),
        );
        self.m.convocacoes.push(ConvocacaoViva {
            id: "conv-concorrencia".into(),
            squad: "concorrencia".into(),
            titulo: tr("Concurrency in hades-core", "Concorrência no hades-core").into(),
            inicio_ms: agora - 5 * MIN,
            custo_usd: 1.02,
            estimado_usd: Some(2.40),
            nota: Some(tr("repro 0 of 1000", "repro 0 de 1000").into()),
            membros: vec![
                MembroConvocado {
                    papel: papel("investigador").into(),
                    sessao: Some(inv),
                    aguarda: None,
                    entregue: true,
                },
                MembroConvocado {
                    papel: papel("autor").into(),
                    sessao: Some(autor),
                    aguarda: None,
                    entregue: false,
                },
                MembroConvocado {
                    papel: papel("revisor").into(),
                    sessao: None,
                    aguarda: Some(tr("Waiting for the patch", "Aguarda o patch").into()),
                    entregue: false,
                },
                MembroConvocado {
                    papel: papel("testador").into(),
                    sessao: None,
                    aguarda: Some(tr("Waiting for the patch", "Aguarda o patch").into()),
                    entregue: false,
                },
            ],
        });

        // Argos.
        let proposta = self.agente(
            a(
                "proposta",
                "claude-code",
                Some("Argos"),
                Estado::Trabalhando,
            )
            .ha(12 * SEG)
            .modelo("sonnet", Some(tr("high", "alto")))
            .custo(0.48, Some(61)),
            Some((0.0, 750.0, 400.0, 300.0)),
            &[
                lendo(tr(
                    "Editing docs/proposta/uso.md",
                    "Editando docs/proposta/uso.md",
                )),
                trf!(
                    "  {VERDE}+ ## Answer without opening the terminal{FIM}\r\n",
                    "  {VERDE}+ ## Responder sem abrir o terminal{FIM}\r\n"
                ),
                trf!(
                    "  {VERDE}+ The decision box shows the whole question.{FIM}\r\n",
                    "  {VERDE}+ A caixa de decisões mostra a pergunta inteira.{FIM}\r\n"
                ),
            ]
            .concat(),
        );
        self.roteiro(
            &proposta,
            &[
                tr(
                    "  \x1b[32m+ When the agent gives no options, the decision\x1b[0m\r\n",
                    "  \x1b[32m+ Quando o agente não entrega opções, a decisão\x1b[0m\r\n",
                ),
                tr(
                    "  \x1b[32m+ shows the last lines of the terminal.\x1b[0m\r\n",
                    "  \x1b[32m+ mostra as últimas linhas do terminal.\x1b[0m\r\n",
                ),
                tr(
                    "\x1b[2m●\x1b[0m \x1b[2mEditing docs/proposta/conceitos.md\x1b[0m\r\n",
                    "\x1b[2m●\x1b[0m \x1b[2mEditando docs/proposta/conceitos.md\x1b[0m\r\n",
                ),
            ],
            2_000,
        );
        self.agente(
            a("docs-canvas", "gemini-cli", Some("Argos"), Estado::Ocioso)
                .ha(4 * MIN)
                .modelo("2.5 pro", None)
                .custo(0.09, Some(12))
                .inferido(),
            Some((424.0, 750.0, 400.0, 300.0)),
            tr(
                "> Summary ready in docs/canvas.md\r\n",
                "> Resumo pronto em docs/canvas.md\r\n",
            ),
        );
        self.agente(
            a(
                "supervisor",
                "claude-code",
                Some("Argos"),
                Estado::Trabalhando,
            )
            .ha(MIN)
            .modelo("opus", Some(tr("high", "alto")))
            .custo(0.52, Some(63)),
            Some((848.0, 750.0, 400.0, 300.0)),
            &[
                lendo(tr(
                    "Reading crates/argos-core/src/protocolo.rs",
                    "Lendo crates/argos-core/src/protocolo.rs",
                )),
                tr(
                    "Writing the socket loop in argos-sessao.\r\n",
                    "Escrevendo o laço do socket em argos-sessao.\r\n",
                )
                .into(),
            ]
            .concat(),
        );

        // Hades-UI.
        let plano = Pendencia::padrao(
            "pend-icones",
            TipoPendencia::Plano,
            tr(
                "Copy the new icons to Hades-UI\nRead `icons/manifest.json` and list the 25 icons\nCopy the SVGs with stroke 2 at 24 | if it fails: stop and show which ones\nCheck the license of each one\nGenerate `IconName` and run the gallery",
                "Copiar os ícones novos para o Hades-UI\nLer `icons/manifest.json` e listar os 25 ícones\nCopiar os SVG com traço 2 em 24 | se falhar: para e mostra quais\nConferir a licença de cada um\nGerar `IconName` e rodar a galeria",
            ),
            agora - 2 * MIN,
            false,
        );
        self.agente(
            a(
                "icones",
                "codex",
                Some("Hades-UI"),
                Estado::EsperandoVoce { pendencia: plano },
            )
            .ha(2 * MIN)
            .modelo("gpt-5", Some(tr("medium", "médio")))
            .custo(0.30, Some(38)),
            Some((900.0, 0.0, 400.0, 300.0)),
            &[
                lendo(tr(
                    "Step 3 of 4: copy with stroke 2 at 24",
                    "Passo 3 de 4: copiar com traço 2 em 24",
                )),
                tr(
                    "  25 of 25 icons with a license\r\n",
                    "  25 de 25 ícones com licença\r\n",
                )
                .into(),
                trf!(
                    "\r\n{NEGRITO}Plan ready: 4 steps. Approve?{FIM}\r\n",
                    "\r\n{NEGRITO}Plano pronto: 4 passos. Aprovar?{FIM}\r\n"
                ),
            ]
            .concat(),
        );
        self.agente(
            a(
                "tokens-v2",
                "claude-code",
                Some("Hades-UI"),
                Estado::Trabalhando,
            )
            .ha(20 * SEG)
            .modelo("haiku", Some(tr("default", "padrão")))
            .custo(0.14, Some(20)),
            Some((900.0, 324.0, 400.0, 300.0)),
            &[
                lendo(tr("Reading tokens.json", "Lendo tokens.json")),
                tr(
                    "  color.tokens: 41 of 41 with a light pair\r\n",
                    "  color.tokens: 41 de 41 com par claro\r\n",
                )
                .into(),
            ]
            .concat(),
        );
        self.agente(
            a("tema-claro", "codex", Some("Hades-UI"), Estado::Trabalhando)
                .ha(2 * MIN)
                .modelo("gpt-5", Some(tr("medium", "médio")))
                .custo(0.21, Some(27)),
            Some((1324.0, 0.0, 400.0, 300.0)),
            "$ cargo run -p hades-ui --example galeria\r\n",
        );
        self.agente(
            a("a11y", "claude-code", Some("Hades-UI"), Estado::Trabalhando)
                .ha(6 * MIN)
                .modelo("sonnet", None)
                .custo(0.18, Some(22)),
            Some((1324.0, 324.0, 400.0, 300.0)),
            &lendo(tr(
                "Checking the contrast of 41 pairs",
                "Conferindo contraste de 41 pares",
            )),
        );

        // Coordenador propõe um squad novo.
        let mut briefs = BTreeMap::new();
        briefs.insert("migrador".into(), "# Objetivo\n...".into());
        self.m.propostas.push(proposta_aberta(
            "prop-squad",
            Proposta::SalvarSquad {
                escopo: Escopo::Projeto,
                id: "migracao".into(),
                manifesto: tr("nome = \"Migration\"", "nome = \"Migração\"").into(),
                briefs,
                revisao_base: None,
            },
            agora - 40 * SEG,
        ));
        self.enquadrar(AlvoEnquadrar::Agente("s-diario-v2".into()));
    }

    fn ninguem(&mut self) {
        let agora = self.agora();
        self.coordenador(Estado::Ocioso, 12 * MIN, 0.36);
        self.m.custos.dia_usd = 3.95;
        self.m.ultima_resposta_ms = Some(agora - 2 * MIN);
        let t = |s: &str| format!("{s}\r\n");
        let w = 400.0;
        let h = 300.0;
        self.agente(
            a("lock-ttl", "agy", Some("Hades-Core"), Estado::Trabalhando)
                .ha(5 * MIN)
                .modelo("agy", Some(tr("default", "padrão")))
                .custo(0.38, Some(52)),
            Some((0.0, 0.0, w, h)),
            &t("$ cargo test -p hades-core lock\r\nrunning 18 tests"),
        );
        self.agente(
            a(
                "diario-v2",
                "opencode",
                Some("Hades-Core"),
                Estado::Trabalhando,
            )
            .ha(40 * SEG)
            .modelo("qwen3-coder", Some(tr("high", "alto")))
            .custo(0.33, Some(24)),
            Some((w + 24.0, 0.0, w, h)),
            &lendo(tr(
                "Writing ts in milliseconds",
                "Gravando ts em milissegundos",
            )),
        );
        for (i, (nome, ad, est, ha, md, c, ctx)) in [
            (
                "proposta",
                "claude-code",
                Estado::Trabalhando,
                8 * SEG,
                "sonnet",
                0.52,
                63u8,
            ),
            (
                "docs-canvas",
                "gemini-cli",
                Estado::Ocioso,
                9 * MIN,
                "2.5 pro",
                0.09,
                12,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let mut d = a(nome, ad, Some("Argos"), est)
                .ha(ha)
                .modelo(md, None)
                .custo(c, Some(ctx));
            if nome == "docs-canvas" {
                d = d.inferido();
            }
            self.agente(
                d,
                Some((i as f32 * (w + 24.0), 670.0, w, h)),
                &lendo(tr(
                    "Editing docs/proposta/uso.md",
                    "Editando docs/proposta/uso.md",
                )),
            );
        }
        for (i, (nome, ha, md)) in [
            ("icones", 2 * MIN, "gpt-5"),
            ("tokens-v2", 20 * SEG, "haiku"),
        ]
        .into_iter()
        .enumerate()
        {
            self.agente(
                a(nome, "codex", Some("Hades-UI"), Estado::Trabalhando)
                    .ha(ha)
                    .modelo(md, Some(tr("medium", "médio")))
                    .custo(0.30, Some(38)),
                Some((2.0 * (w + 24.0) + 96.0, i as f32 * (h + 24.0), w, h)),
                &lendo(tr("Step 2 of 4", "Passo 2 de 4")),
            );
        }
        // Squad com três trabalhando.
        let mut membros = Vec::new();
        for (i, papel) in ["investigador", "autor", "revisor", "testador"]
            .map(papel)
            .iter()
            .enumerate()
        {
            let est = if i == 0 {
                Estado::Encerrado {
                    motivo: tr("delivered", "entregou").into(),
                }
            } else {
                Estado::Trabalhando
            };
            let s = self.agente(
                a(papel, "claude-code", Some("Hades-Core"), est)
                    .ha(MIN)
                    .modelo("sonnet", None)
                    .custo(0.2, Some(20)),
                Some((i as f32 * (w + 24.0), 380.0, w, 200.0)),
                "",
            );
            self.na_convocacao(&s, "conv-concorrencia");
            membros.push(MembroConvocado {
                papel: (*papel).into(),
                sessao: Some(s),
                aguarda: None,
                entregue: i == 0,
            });
        }
        self.m.convocacoes.push(ConvocacaoViva {
            id: "conv-concorrencia".into(),
            squad: "concorrencia".into(),
            titulo: tr("Concurrency in hades-core", "Concorrência no hades-core").into(),
            inicio_ms: agora - 19 * MIN,
            custo_usd: 1.30,
            estimado_usd: Some(2.40),
            nota: Some(tr("repro 12 of 1000", "repro 12 de 1000").into()),
            membros,
        });
        self.enquadrar_tudo();
    }

    fn muitos(&mut self) {
        let agora = self.agora();
        self.coordenador(Estado::Ocioso, 6 * MIN, 0.52);
        self.m.custos.dia_usd = 11.40;
        let w = 400.0;
        let h = 300.0;
        let grupos: [GrupoDaDemo; 3] = [
            (
                "Hades-Core",
                &[
                    ("diario-v2", "opencode", 3),
                    ("lock-ttl", "agy", 1),
                    ("bench-lock", "codex", 4),
                    ("migra-db", "claude-code", 3),
                    ("indice-wal", "codex", 1),
                    ("api-eventos", "claude-code", 1),
                    ("doc-core", "gemini-cli", 2),
                    ("fuzz-lock", "codex", 1),
                ],
            ),
            (
                "Hades-UI",
                &[
                    ("icones", "codex", 3),
                    ("tokens", "claude-code", 3),
                    ("botao-v3", "codex", 1),
                    ("tema-claro", "codex", 1),
                    ("storybook", "claude-code", 0),
                    ("a11y", "claude-code", 1),
                ],
            ),
            (
                "Argos",
                &[
                    ("proposta", "claude-code", 3),
                    ("docs-canvas", "gemini-cli", 2),
                    ("supervisor", "claude-code", 1),
                    ("adaptadores", "codex", 1),
                    ("terminal", "claude-code", 1),
                ],
            ),
        ];
        let mut y = 0.0;
        let mut k = 0i64;
        for (projeto, membros) in grupos {
            for (i, (nome, ad, e)) in membros.iter().enumerate() {
                k += 1;
                let estado = match e {
                    0 => Estado::Iniciando,
                    2 => Estado::Ocioso,
                    3 => Estado::EsperandoVoce {
                        pendencia: Pendencia::padrao(
                            format!("pend-{nome}"),
                            TipoPendencia::Permissao,
                            "Bash: cargo test",
                            agora - (10 - k.min(9)) * MIN,
                            true,
                        ),
                    },
                    4 => Estado::Erro {
                        motivo: tr("the benchmark failed", "o benchmark falhou").into(),
                    },
                    _ => Estado::Trabalhando,
                };
                let col = (i % 5) as f32;
                let lin = (i / 5) as f32;
                self.agente(
                    a(nome, ad, Some(projeto), estado)
                        .ha(k * 37 * SEG)
                        .modelo("sonnet", None)
                        .custo(0.2 + k as f64 * 0.01, Some(20)),
                    Some((col * (w + 24.0), y + lin * (h + 24.0), w, h)),
                    "",
                );
            }
            y += ((membros.len() as f32 / 5.0).ceil()) * (h + 24.0) + 96.0;
        }
        let mut membros = Vec::new();
        for (i, papel) in ["investigador", "autor", "revisor", "testador"]
            .map(papel)
            .iter()
            .enumerate()
        {
            let (sessao, aguarda, entregue) = match i {
                0 => {
                    let s = self.agente(
                        a(
                            papel,
                            "claude-code",
                            Some("Hades-Core"),
                            Estado::Encerrado {
                                motivo: tr("delivered", "entregou").into(),
                            },
                        )
                        .ha(4 * MIN),
                        Some((0.0, y, w, 200.0)),
                        "",
                    );
                    (Some(s), None, true)
                }
                1 => {
                    let s = self.agente(
                        a(
                            papel,
                            "claude-code",
                            Some("Hades-Core"),
                            Estado::EsperandoVoce {
                                pendencia: Pendencia::padrao(
                                    "pend-autor",
                                    TipoPendencia::Permissao,
                                    "Bash: cargo test -p hades-core concorrencia",
                                    agora - 40 * SEG,
                                    true,
                                ),
                            },
                        )
                        .ha(40 * SEG),
                        Some((w + 24.0, y, w, 200.0)),
                        "",
                    );
                    (Some(s), None, false)
                }
                _ => (
                    None,
                    Some(tr("Waiting for the patch", "Aguarda o patch").to_owned()),
                    false,
                ),
            };
            if let Some(s) = &sessao {
                self.na_convocacao(s, "conv-concorrencia");
            }
            membros.push(MembroConvocado {
                papel: (*papel).into(),
                sessao,
                aguarda,
                entregue,
            });
        }
        self.m.convocacoes.push(ConvocacaoViva {
            id: "conv-concorrencia".into(),
            squad: "concorrencia".into(),
            titulo: tr("Concurrency in hades-core", "Concorrência no hades-core").into(),
            inicio_ms: agora - 61 * MIN,
            custo_usd: 1.02,
            estimado_usd: Some(2.40),
            nota: Some(tr("repro 0 of 1000", "repro 0 de 1000").into()),
            membros,
        });
        self.m.canvas.camera = Camera {
            centro: Ponto {
                x: 1000.0,
                y: 900.0,
            },
            zoom: 0.35,
        };
    }

    fn pedido(&mut self) {
        let agora = self.agora();
        self.coordenador(Estado::Trabalhando, 4 * SEG, 0.40);
        self.m.custos.dia_usd = 4.22;
        self.m.coordenador.conversa = vec![
            Fala {
                quem: Quem::Voce,
                em_ms: agora - MIN,
                texto: tr("Recruit three reviewers for PR #1, one of each type, and tell me when they finish.", "Recrute três revisores para a PR #1, um de cada tipo, e me avise quando terminarem.").into(),
            },
            Fala {
                quem: Quem::Coordenador,
                em_ms: agora - 4 * SEG,
                texto: tr("I will recruit three agents in the `proposta` worktree, each with the review prompt of PR #1. Nothing starts before your ok.", "Vou recrutar três agentes na worktree `proposta`, cada um com o prompt de revisão da PR #1. Nada nasce antes do seu ok.").into(),
            },
        ];
        self.agente(
            a(
                "proposta",
                "claude-code",
                Some("Argos"),
                Estado::Trabalhando,
            )
            .ha(12 * SEG)
            .modelo("sonnet", Some(tr("high", "alto")))
            .custo(0.48, Some(61)),
            Some((0.0, 0.0, 400.0, 300.0)),
            &[
                lendo(tr(
                    "Editing docs/proposta/uso.md",
                    "Editando docs/proposta/uso.md",
                )),
                trf!(
                    "  {VERDE}+ ## Answer without opening the terminal{FIM}\r\n",
                    "  {VERDE}+ ## Responder sem abrir o terminal{FIM}\r\n"
                ),
                trf!(
                    "  {VERDE}+ The decision box shows the whole question.{FIM}\r\n",
                    "  {VERDE}+ A caixa de decisões mostra a pergunta inteira.{FIM}\r\n"
                ),
            ]
            .concat(),
        );
        self.agente(
            a(
                "diario-v2",
                "opencode",
                Some("Hades-Core"),
                Estado::EsperandoVoce {
                    pendencia: pergunta(
                        "pend-diario",
                        tr("Keep the journal's `ts` field in seconds or move to milliseconds?", "Manter o campo `ts` do diário em segundos ou passar para milissegundos?"),
                        &[tr("Milliseconds, with a migration", "Milissegundos, com migração"), tr("Keep seconds", "Manter segundos")],
                        Some(0),
                        agora - 5 * MIN,
                    ),
                },
            )
            .ha(5 * MIN)
            .modelo("qwen3-coder", Some(tr("high", "alto")))
            .custo(0.09, Some(17)),
            Some((0.0, 520.0, 400.0, 300.0)),
            &[
                lendo(tr("Reading crates/core/src/diario.rs", "Lendo crates/core/src/diario.rs")),
                tr("Question: keep the \"ts\" field in seconds\r\n", "Pergunta: manter o campo \"ts\" em segundos\r\n").into(),
                tr("or move to milliseconds?\r\n", "ou passar para milissegundos?\r\n").into(),
            ]
            .concat(),
        );
        self.agente(
            a("lock-ttl", "agy", Some("Hades-Core"), Estado::Trabalhando)
                .ha(3 * MIN)
                .modelo("agy", Some(tr("default", "padrão")))
                .custo(0.31, Some(44)),
            Some((424.0, 520.0, 400.0, 300.0)),
            "$ cargo test -p hades-core lock\r\nrunning 18 tests\r\n",
        );
        self.agente(
            a(
                "icones",
                "codex",
                Some("Hades-UI"),
                Estado::EsperandoVoce {
                    pendencia: Pendencia::padrao(
                        "pend-icones",
                        TipoPendencia::Plano,
                        tr("Copy the new icons\nRead the manifest\nCopy the SVGs\nCheck the license\nGenerate IconName", "Copiar os ícones novos\nLer o manifesto\nCopiar os SVG\nConferir a licença\nGerar IconName"),
                        agora - 9 * MIN,
                        false,
                    ),
                },
            )
            .ha(9 * MIN)
            .modelo("gpt-5", Some(tr("medium", "médio"))),
            Some((900.0, 520.0, 400.0, 300.0)),
            "",
        );
        let p = proposta_aberta(
            "prop-revisores",
            Proposta::Recrutar {
                agentes: vec![
                    revisor(
                        papel("revisor-claude"),
                        "claude-code",
                        "sonnet",
                        Some(tr("high", "alto")),
                    ),
                    revisor(
                        papel("revisor-codex"),
                        "codex",
                        "gpt-5",
                        Some(tr("medium", "médio")),
                    ),
                    revisor(papel("revisor-gemini"), "gemini-cli", "2.5 pro", None),
                ],
                custo_estimado_usd: Some(1.30),
            },
            agora - 4 * SEG,
        );
        self.m.coordenador.proposta_na_conversa = Some(p.id.clone());
        self.m.propostas.push(p);
        self.enquadrar(AlvoEnquadrar::Projeto("Argos".into()));
        self.m.canvas.camera.centro.x += 240.0;
        self.m.canvas.camera.zoom = 0.8;
    }

    /// Quatro agentes, para os cenários de falha.
    fn quatro(&mut self) {
        self.coordenador(Estado::Ocioso, 3 * MIN, 0.12);
        self.m.custos.dia_usd = 1.20;
        for (i, (nome, ad, est)) in [
            ("proposta", "claude-code", Estado::Trabalhando),
            ("diario-v2", "opencode", Estado::Ocioso),
            ("lock-ttl", "agy", Estado::Trabalhando),
            ("ajustes", "shell", Estado::Ocioso),
        ]
        .into_iter()
        .enumerate()
        {
            let x = (i % 2) as f32 * 424.0;
            let y = (i / 2) as f32 * 380.0;
            self.agente(
                a(
                    nome,
                    ad,
                    Some(if i < 2 { "Argos" } else { "Hades-Core" }),
                    est,
                )
                .ha(3 * MIN)
                .modelo("sonnet", Some(tr("high", "alto")))
                .custo(0.3, Some(40)),
                Some((x, y, 400.0, 300.0)),
                &lendo(tr(
                    "Editing docs/proposta/uso.md",
                    "Editando docs/proposta/uso.md",
                )),
            );
        }
        self.enquadrar_tudo();
    }

    // ── Efeitos ───────────────────────────────────────────────────────────────────────────────────────────

    /// Takes the node of the session off the canvas now, to the History.
    fn tirar_do_canvas(&mut self, sessao: &str, agora: i64) {
        self.m.canvas.marcar_encerrado(sessao, agora, false);
        match self.m.canvas.no_da_sessao(sessao).map(|n| n.id.clone()) {
            Some(id) => {
                if let Some(n) = self.m.canvas.remover(&id) {
                    self.para_o_historico(n, agora);
                }
            }
            None => self.m.agentes.retain(|a| a.id() != sessao),
        }
        self.mudou = true;
    }

    /// A node that left the canvas goes to the History, and its agent with it.
    fn para_o_historico(&mut self, n: argos_core::canvas::No, agora: i64) {
        let Some(a) = n.agente() else { return };
        let sessao = a.sessao.clone();
        if let Some(ag) = self.m.agente(&sessao) {
            let motivo = match &ag.estado().estado {
                Estado::Encerrado { motivo } | Estado::Erro { motivo } => motivo.clone(),
                _ => tr("ended", "encerrado").into(),
            };
            self.m.historico.push(argos_core::canvas::EntradaHistorico {
                sessao: sessao.clone(),
                nome: ag.resumo.nome.clone(),
                adaptador: ag.resumo.adaptador.clone(),
                projeto: ag.resumo.projeto.clone(),
                convocacao: ag.resumo.convocacao.clone(),
                sessao_agente: ag.resumo.sessao_agente.clone(),
                inicio_ms: Some(ag.resumo.inicio_ms),
                encerrado_em_ms: a.encerrado_em_ms.unwrap_or(agora),
                motivo,
                custo_usd: ag.estado().custo_usd,
                resumo: None,
            });
        }
        self.m.agentes.retain(|x| x.id() != sessao);
        self.mudou = true;
    }

    fn tocar(&mut self) {
        self.mudou = true;
    }

    fn escrever_na_tela(&self, sessao: &str, s: &str) {
        if let Some(t) = self.telas.get(sessao) {
            t.alimentar(s.as_bytes());
        }
    }

    fn mudar_estado(&mut self, sessao: &str, estado: Estado) {
        let agora = self.agora();
        if let Some(a) = self.m.agente_mut(sessao) {
            a.resumo.estado.estado = estado;
            a.resumo.estado.desde_ms = agora;
            a.resumo.estado.ultimo_sinal_ms = agora;
            a.resumo.estado.inferido = false;
        }
        self.tocar();
    }

    fn erro(&mut self, codigo: CodigoErro, mensagem: impl Into<String>) {
        self.eventos.push(Evento::Erro {
            codigo,
            mensagem: mensagem.into(),
        });
    }

    fn recrutar(&mut self, p: PedidoRecrutar) -> String {
        let agora = self.agora();
        let nome = p
            .nome
            .clone()
            .unwrap_or_else(|| format!("{}-{}", p.adaptador, self.seq + 1));
        let sessao = self.novo_id(&format!("s-{nome}"));
        let estado = EstadoAgente {
            modelo: p.modelo.clone(),
            custo_usd: Some(0.0),
            ..estado_agente(Estado::Iniciando, agora)
        };
        self.m.agentes.push(Agente {
            resumo: ResumoSessao {
                sessao: sessao.clone(),
                nome: nome.clone(),
                adaptador: p.adaptador.clone(),
                dir: p.dir.clone(),
                projeto: p.projeto.clone(),
                convocacao: p.convocacao.clone(),
                sessao_agente: None,
                pid: Some(5000 + self.seq as u32),
                inicio_ms: agora,
                estado,
                dispensando_ate_ms: None,
                coordenador: false,
                teste: false,
            },
            esforco: p.esforco.clone(),
            branch: None,
            retomavel: true,
            troca_modelo: self
                .m
                .registro
                .adaptador(&p.adaptador)
                .is_some_and(|a| a.trocar_modelo.is_some()),
            modelos: self
                .m
                .registro
                .adaptador(&p.adaptador)
                .map(|a| a.modelos_troca().to_vec())
                .unwrap_or_default(),
        });
        let tela = TelaDoTerminal::nova(LINHAS, COLS);
        tela.alimentar(
            trf!(
                "{APAGADO}Starting {} in {}…{FIM}\r\n",
                "{APAGADO}Iniciando {} em {}…{FIM}\r\n",
                p.adaptador,
                p.dir
            )
            .as_bytes(),
        );
        self.telas.insert(sessao.clone(), tela);
        let id_no = format!("no-{sessao}");
        self.m.canvas.adicionar_recrutado(
            id_no,
            NoAgente {
                sessao: sessao.clone(),
                nome,
                adaptador: p.adaptador.clone(),
                projeto: p.projeto.clone(),
                convocacao: p.convocacao.clone(),
                ..Default::default()
            },
        );
        self.m.ja_usado = true;
        self.agenda
            .push((agora + 1_500, Agenda::Pronto(sessao.clone())));
        self.tocar();
        sessao
    }

    fn executar(&mut self, c: Comando) {
        let agora = self.agora();
        match c {
            Comando::Recrutar(p) => {
                let s = self.recrutar(p);
                self.eventos.push(Evento::Recrutado { sessao: s });
            }
            Comando::MandarPrompt { sessao, texto } => {
                if !self.m.supervisor.ligado() {
                    return self.erro(
                        CodigoErro::Interno,
                        tr(
                            "the supervisor does not respond",
                            "o supervisor não responde",
                        ),
                    );
                }
                if self.m.agente(&sessao).is_none() {
                    return self.erro(
                        CodigoErro::SessaoDesconhecida,
                        tr("the agent does not exist", "agente não existe"),
                    );
                }
                self.escrever_na_tela(
                    &sessao,
                    &format!("\r\n{NEGRITO}> {}{FIM}\r\n", texto.replace('\n', "\r\n  ")),
                );
                self.mudar_estado(&sessao, Estado::Trabalhando);
                self.agenda.push((agora + 4_000, Agenda::Terminou(sessao)));
            }
            Comando::PedirAoTime { texto } => {
                self.m.coordenador.conversa.push(Fala {
                    quem: Quem::Voce,
                    em_ms: agora,
                    texto: texto.clone(),
                });
                self.m.coordenador.estado = estado_agente(Estado::Trabalhando, agora);
                self.agenda
                    .push((agora + 2_000, Agenda::CoordenadorPropoe(texto)));
                self.tocar();
            }
            Comando::Escrever { sessao, bytes } => {
                if !self.m.supervisor.ligado() {
                    return;
                }
                // Eco de um shell simples.
                let mut s = String::new();
                for b in bytes {
                    match b {
                        b'\r' => s.push_str("\r\n$ "),
                        0x7f => s.push_str("\x08 \x08"),
                        0x1b => {}
                        b if b >= 0x20 => s.push(b as char),
                        _ => {}
                    }
                }
                self.escrever_na_tela(&sessao, &s);
            }
            Comando::Redimensionar {
                sessao,
                colunas,
                linhas,
            } => {
                if let Some(t) = self.telas.get(&sessao) {
                    t.redimensionar(linhas, colunas);
                }
            }
            Comando::Responder {
                sessao,
                pendencia,
                escolha,
            } => {
                let Some(a) = self.m.agente(&sessao) else {
                    return self.erro(
                        CodigoErro::SessaoDesconhecida,
                        tr("the agent does not exist", "agente não existe"),
                    );
                };
                let Estado::EsperandoVoce { pendencia: p } = &a.estado().estado else {
                    return self.erro(
                        CodigoErro::PendenciaDesconhecida,
                        tr(
                            "the request was already answered",
                            "a pendência já foi respondida",
                        ),
                    );
                };
                if p.id != pendencia {
                    return self.erro(
                        CodigoErro::PendenciaDesconhecida,
                        tr("the request changed", "a pendência mudou"),
                    );
                }
                let resumo = p
                    .opcoes
                    .iter()
                    .find(|o| o.escolha == escolha)
                    .map(|o| o.rotulo.lines().next().unwrap_or_default().to_owned())
                    .unwrap_or_else(|| escolha.descricao());
                self.escrever_na_tela(&sessao, &format!("\r\n{VERDE}✓{FIM} {resumo}\r\n"));
                self.mudar_estado(&sessao, Estado::Trabalhando);
                self.m.ultima_resposta_ms = Some(agora);
                self.agenda
                    .push((agora + 6_000, Agenda::Terminou(sessao.clone())));
                self.eventos.push(Evento::Respondido {
                    sessao: Some(sessao),
                    resumo,
                });
            }
            Comando::Dispensar { sessao } => {
                if self.m.agente(&sessao).is_none() {
                    return self.erro(
                        CodigoErro::SessaoDesconhecida,
                        tr("the agent does not exist", "agente não existe"),
                    );
                }
                let token = self.novo_id("desfazer");
                let ate = agora + JANELA_DESFAZER_MS;
                self.m.dispensas.push(Dispensa {
                    sessao: sessao.clone(),
                    token: token.clone(),
                    ate_ms: ate,
                });
                if let Some(a) = self.m.agente_mut(&sessao) {
                    a.resumo.dispensando_ate_ms = Some(ate);
                }
                self.agenda
                    .push((ate, Agenda::DispensaVenceu(sessao.clone())));
                self.eventos.push(Evento::Dispensando {
                    sessao,
                    token,
                    ate_ms: ate,
                });
                self.tocar();
            }
            Comando::Desfazer { token } => {
                let Some(i) = self.m.dispensas.iter().position(|d| d.token == token) else {
                    return self.erro(
                        CodigoErro::JanelaVencida,
                        tr("the time to undo has passed", "passou o tempo de desfazer"),
                    );
                };
                let d = self.m.dispensas.remove(i);
                if let Some(a) = self.m.agente_mut(&d.sessao) {
                    a.resumo.dispensando_ate_ms = None;
                }
                self.agenda
                    .retain(|(_, g)| *g != Agenda::DispensaVenceu(d.sessao.clone()));
                self.eventos.push(Evento::Desfeito { sessao: d.sessao });
                self.tocar();
            }
            Comando::TrocarModelo { sessao, modelo } => {
                let Some(a) = self.m.agente(&sessao) else {
                    return self.erro(
                        CodigoErro::SessaoDesconhecida,
                        tr("the agent does not exist", "agente não existe"),
                    );
                };
                if !a.troca_modelo {
                    return self.erro(
                        CodigoErro::NaoDeclarado,
                        tr(
                            "The adapter does not declare how to switch the model",
                            "O adaptador não declara como trocar o modelo",
                        ),
                    );
                }
                if let Some(a) = self.m.agente_mut(&sessao) {
                    a.resumo.estado.trocando = Some(TrocaEmCurso {
                        modelo: modelo.clone(),
                        desde_ms: agora,
                        prazo_ms: agora + 20_000,
                    });
                }
                self.agenda
                    .push((agora + 2_500, Agenda::TrocaConfirmou(sessao, modelo)));
                self.tocar();
            }
            Comando::DecidirProposta { proposta, escolha } => {
                let Some(i) = self.m.propostas.iter().position(|p| p.id == proposta) else {
                    return self.erro(
                        CodigoErro::PropostaDesconhecida,
                        tr(
                            "the proposal was already decided",
                            "a proposta já foi decidida",
                        ),
                    );
                };
                let p = self.m.propostas.remove(i);
                if self.m.coordenador.proposta_na_conversa.as_deref() == Some(p.id.as_str()) {
                    self.m.coordenador.proposta_na_conversa = None;
                }
                let resumo = match (&escolha, &p.proposta) {
                    (Escolha::Aceitar, Proposta::Recrutar { agentes, .. }) => {
                        for ag in agentes.clone() {
                            let s = self.recrutar(ag);
                            self.eventos.push(Evento::Recrutado { sessao: s });
                        }
                        trf!("Recruiting {}", "Recrutando {}", agentes.len())
                    }
                    (Escolha::Aceitar, Proposta::Dispensar { sessoes }) => {
                        for s in sessoes.clone() {
                            self.executar(Comando::Dispensar { sessao: s });
                        }
                        tr("Dismissing", "Dispensando").into()
                    }
                    (Escolha::Aceitar, _) => tr("Accepted", "Aceito").into(),
                    (Escolha::Mudar(t), _) => {
                        self.m.coordenador.conversa.push(Fala {
                            quem: Quem::Voce,
                            em_ms: agora,
                            texto: t.clone(),
                        });
                        self.agenda
                            .push((agora + 2_000, Agenda::CoordenadorPropoe(t.clone())));
                        tr("Change requested", "Mudança pedida").into()
                    }
                    _ => tr("Cancelled", "Cancelado").into(),
                };
                self.m.ultima_resposta_ms = Some(agora);
                self.m.coordenador.estado = estado_agente(Estado::Ocioso, agora);
                self.eventos.push(Evento::Respondido {
                    sessao: None,
                    resumo,
                });
                self.tocar();
            }
            Comando::GravarCanvas(c) => self.gravar(*c, true),
            Comando::SubstituirCanvas(c) => self.gravar(*c, false),
            Comando::RestaurarUltimaBoa => {
                if let Some(b) = self.ultima_boa.clone() {
                    // Os vivos continuam; as posições salvas voltam.
                    let mut c = b;
                    for n in &self.m.canvas.nos {
                        if c.no(&n.id).is_none() {
                            c.nos.push(n.clone());
                        }
                    }
                    self.m.canvas = c.clone();
                    self.m.situacao_canvas = SituacaoCanvas::Ok;
                    self.gravar(c, false);
                }
            }
            Comando::TentarSupervisor => {
                if !matches!(self.m.supervisor, EstadoSupervisor::Conectado) {
                    self.m.supervisor = EstadoSupervisor::Conectado;
                    self.eventos.push(Evento::SupervisorVoltou);
                    self.tocar();
                }
            }
            Comando::CriarWorkRoot => {
                if let WorkRoot::Ausente { sugerido } = &self.m.work_root {
                    let s = sugerido.clone();
                    self.eventos.push(Evento::WorkRootCriado {
                        caminho: s.display().to_string(),
                    });
                    self.m.work_root = WorkRoot::Presente(s);
                    self.tocar();
                }
            }
            Comando::TirarDoCanvas { sessao } => {
                self.tirar_do_canvas(&sessao, agora);
                self.tocar();
            }
            Comando::TestarAdaptador { adaptador } => {
                // A demo não sobe processo: os passos passam na hora, sem custo.
                let teste = self.novo_id("teste");
                self.eventos.push(Evento::TesteIniciado {
                    adaptador,
                    teste: teste.clone(),
                    sessao: format!("{teste}-s"),
                });
                for i in 0..argos_core::protocolo::PASSOS_DO_TESTE {
                    self.eventos.push(Evento::PassoDoTeste {
                        teste: teste.clone(),
                        passo: argos_core::protocolo::PassoTeste {
                            indice: i as u8,
                            situacao: argos_core::protocolo::SituacaoPasso::Feito,
                            tempo_ms: Some(300),
                            detalhe: None,
                            ultimas: Vec::new(),
                        },
                    });
                }
                self.eventos.push(Evento::FimDoTeste {
                    teste,
                    ok: true,
                    duracao_ms: 1_500,
                    custo_usd: None,
                    mensagem: tr("Passed", "Passou").into(),
                });
            }
            Comando::PararTeste { .. } | Comando::UseCoordinator { .. } => {}
            Comando::Convocar { squad, .. } => {
                let convocacao = argos_core::squad::novo_id_convocacao(&squad, agora);
                self.eventos.push(Evento::Convocado {
                    squad,
                    convocacao: Some(convocacao),
                    mensagem: tr("Summoned (demo)", "Convocado (demo)").into(),
                });
            }
        }
    }

    /// Gravação com a regra do [`argos_core::canvas::ArquivoCanvas`]: confere a revisão (ou não, quando o dono
    /// escolheu), nunca grava por cima de ilegível sozinha.
    fn gravar(&mut self, c: Canvas, conferir: bool) {
        if conferir && matches!(self.m.situacao_canvas, SituacaoCanvas::Ilegivel { .. }) {
            return;
        }
        if conferir
            && let Some(d) = &self.disco
            && d.revisao != c.revisao
        {
            self.m.situacao_canvas = SituacaoCanvas::Conflito {
                minha: Box::new(c),
                em_disco: Box::new(d.clone()),
            };
            self.tocar();
            return;
        }
        let mut nova = c;
        nova.revisao = self
            .disco
            .as_ref()
            .map_or(0, |d| d.revisao)
            .max(nova.revisao)
            + 1;
        self.disco = Some(nova.clone());
        self.ultima_boa = Some(nova.clone());
        self.m.canvas = nova.clone();
        self.m.situacao_canvas = SituacaoCanvas::Ok;
        self.eventos.push(Evento::CanvasGravado {
            revisao: nova.revisao,
        });
        self.tocar();
    }

    /// Simula outra janela gravando o canvas (para provar o conflito).
    pub fn outra_janela_gravou(&mut self) {
        if let Some(d) = &mut self.disco {
            d.revisao += 1;
        }
    }

    fn cumprir(&mut self, g: Agenda) {
        let agora = self.agora();
        match g {
            Agenda::Pronto(s) => {
                self.escrever_na_tela(&s, tr("Done.\r\n$ ", "Pronto.\r\n$ "));
                self.mudar_estado(&s, Estado::Trabalhando);
                self.agenda.push((agora + 5_000, Agenda::Terminou(s)));
            }
            Agenda::Terminou(s) => {
                if self
                    .m
                    .agente(&s)
                    .is_some_and(|a| a.estado().estado == Estado::Trabalhando)
                {
                    self.mudar_estado(&s, Estado::Ocioso);
                }
            }
            Agenda::CoordenadorPropoe(pedido) => {
                let id = self.novo_id("prop");
                let p = proposta_aberta(
                    &id,
                    Proposta::Recrutar {
                        agentes: vec![
                            revisor(
                                papel("revisor-claude"),
                                "claude-code",
                                "sonnet",
                                Some(tr("high", "alto")),
                            ),
                            revisor(
                                papel("revisor-codex"),
                                "codex",
                                "gpt-5",
                                Some(tr("medium", "médio")),
                            ),
                        ],
                        custo_estimado_usd: Some(1.0),
                    },
                    agora,
                );
                self.m.coordenador.conversa.push(Fala {
                    quem: Quem::Coordenador,
                    em_ms: agora,
                    texto: trf!(
                        "For \"{}\", I propose to recruit two reviewers. Nothing starts before your ok.", "Para \"{}\", proponho recrutar dois revisores. Nada nasce antes do seu ok.",
                        pedido.lines().next().unwrap_or_default()
                    ),
                });
                self.m.coordenador.proposta_na_conversa = Some(id);
                self.m.coordenador.estado = estado_agente(Estado::Ocioso, agora);
                self.m.propostas.push(p);
                self.tocar();
            }
            Agenda::TrocaConfirmou(s, modelo) => {
                if let Some(a) = self.m.agente_mut(&s) {
                    a.resumo.estado.trocando = None;
                    a.resumo.estado.modelo = Some(modelo);
                }
                self.tocar();
            }
            Agenda::DispensaVenceu(s) => {
                self.m.dispensas.retain(|d| d.sessao != s);
                self.mudar_estado(
                    &s,
                    Estado::Encerrado {
                        motivo: tr("dismissed", "dispensado").into(),
                    },
                );
                self.m.canvas.marcar_encerrado(&s, agora, false);
                self.m.dispensados_hoje += 1;
                self.escrever_na_tela(
                    &s,
                    &trf!(
                        "\r\n{APAGADO}[session ended]{FIM}\r\n",
                        "\r\n{APAGADO}[sessão encerrada]{FIM}\r\n"
                    ),
                );
                // Dismissed by the owner, with the 5 s to undo over: it leaves for the History now.
                self.tirar_do_canvas(&s, agora);
                self.eventos.push(Evento::Encerrado { sessao: s });
            }
            Agenda::TentarSupervisor => {
                if let EstadoSupervisor::NaoResponde { desde_ms, .. } = self.m.supervisor {
                    self.m.supervisor = EstadoSupervisor::NaoResponde {
                        desde_ms,
                        proxima_tentativa_ms: agora + 5_000,
                    };
                    self.agenda.push((agora + 5_000, Agenda::TentarSupervisor));
                    self.tocar();
                }
            }
        }
    }
}

impl Fonte for FonteDemo {
    fn modelo(&self) -> &ModeloDoApp {
        &self.m
    }

    fn tela(&self, sessao: &str) -> Option<TelaDoTerminal> {
        self.telas.get(sessao).cloned()
    }

    fn enviar(&mut self, c: Comando) {
        self.executar(c);
    }

    fn passo(&mut self, agora_ms: i64) -> Passo {
        if !self.parado {
            // O relógio da demo anda; a hora mostrada muda por minuto.
            if agora_ms / 1000 != self.m.agora_ms / 1000 {
                self.mudou = true;
            }
            self.m.agora_ms = agora_ms.max(self.m.agora_ms);
        }
        let agora = self.m.agora_ms;
        if let EstadoSupervisor::NaoResponde {
            proxima_tentativa_ms,
            ..
        } = self.m.supervisor
            && agora >= proxima_tentativa_ms
            && !self
                .agenda
                .iter()
                .any(|(_, g)| *g == Agenda::TentarSupervisor)
        {
            self.agenda.push((agora, Agenda::TentarSupervisor));
        }
        let mut vencidos: Vec<(i64, Agenda)> = Vec::new();
        self.agenda.retain(|(t, g)| {
            if *t <= agora {
                vencidos.push((*t, g.clone()));
                false
            } else {
                true
            }
        });
        vencidos.sort_by_key(|(t, _)| *t);
        for (_, g) in vencidos {
            self.cumprir(g);
        }
        if !self.parado {
            let vivos: BTreeSet<String> = self
                .m
                .agentes
                .iter()
                .filter(|a| a.estado().estado == Estado::Trabalhando)
                .map(|a| a.id().to_owned())
                .collect();
            let mut escrever = Vec::new();
            for (s, r) in &mut self.roteiros {
                if vivos.contains(s) && agora >= r.proximo_ms && !r.linhas.is_empty() {
                    escrever.push((s.clone(), r.linhas[r.i % r.linhas.len()].clone()));
                    r.i += 1;
                    r.proximo_ms = agora + r.intervalo_ms;
                }
            }
            for (s, l) in escrever {
                self.escrever_na_tela(&s, &l);
            }
        }
        // Ended 10 min ago: they leave the canvas.
        for n in self.m.canvas.expirar_encerrados(agora) {
            self.para_o_historico(n, agora);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGORA: i64 = 1_797_847_200_000;

    fn demo(c: Cenario) -> FonteDemo {
        let mut f = FonteDemo::nova(c, AGORA);
        f.parado = false;
        f
    }

    #[test]
    fn todo_cenario_tem_nome_e_volta() {
        for c in Cenario::TODOS {
            assert_eq!(Cenario::de_nome(c.nome()), Some(c));
            let f = FonteDemo::nova(c, AGORA);
            for a in &f.modelo().agentes {
                assert!(f.tela(a.id()).is_some(), "{c:?} {}", a.id());
                assert!(f.modelo().canvas.no_da_sessao(a.id()).is_some());
            }
        }
        assert_eq!(Cenario::de_nome("nada"), None);
    }

    #[test]
    fn cenarios_tem_o_tamanho_das_telas() {
        assert_eq!(demo(Cenario::Padrao).m.vivos().count(), 11);
        // Três pendências, a proposta do coordenador e o bench-lock com erro ("precisa de atenção").
        assert_eq!(demo(Cenario::Padrao).m.esperas().len(), 5);
        assert!(demo(Cenario::NinguemEsperando).m.esperas().is_empty());
        assert!(demo(Cenario::Muitos).m.vivos().count() >= 20);
        assert!(demo(Cenario::PrimeiraVez).m.agentes.is_empty());
        let p = demo(Cenario::PedidoAoTime);
        assert!(p.m.proposta_na_conversa().is_some());
        assert_eq!(p.m.esperas().len(), 2);
    }

    #[test]
    fn esperas_em_ordem_de_chegada() {
        let f = demo(Cenario::Padrao);
        let e = f.m.esperas();
        assert!(e.windows(2).all(|w| w[0].desde_ms() <= w[1].desde_ms()));
        assert_eq!(e[0].sessao(), Some("s-diario-v2"));
    }

    #[test]
    fn responder_tira_a_pendencia_e_volta_a_trabalhar() {
        let mut f = demo(Cenario::Padrao);
        f.enviar(Comando::Responder {
            sessao: "s-diario-v2".into(),
            pendencia: "pend-diario".into(),
            escolha: Escolha::Opcao(1),
        });
        let p = f.passo(AGORA + 10);
        assert!(p.mudou);
        assert!(matches!(p.eventos[0], Evento::Respondido { .. }));
        assert_eq!(f.m.esperas().len(), 4);
        assert_eq!(
            f.m.agente("s-diario-v2").unwrap().estado().estado,
            Estado::Trabalhando
        );
        // Responder de novo: a pendência já foi.
        f.enviar(Comando::Responder {
            sessao: "s-diario-v2".into(),
            pendencia: "pend-diario".into(),
            escolha: Escolha::Opcao(1),
        });
        assert!(matches!(
            f.passo(AGORA + 20).eventos[0],
            Evento::Erro {
                codigo: CodigoErro::PendenciaDesconhecida,
                ..
            }
        ));
    }

    #[test]
    fn dispensar_da_5s_e_desfazer_volta() {
        let mut f = demo(Cenario::Padrao);
        f.enviar(Comando::Dispensar {
            sessao: "s-lock-ttl".into(),
        });
        let Evento::Dispensando { token, ate_ms, .. } = f.passo(AGORA).eventos.remove(0) else {
            panic!()
        };
        assert_eq!(ate_ms, AGORA + 5_000);
        f.enviar(Comando::Desfazer { token });
        assert!(matches!(
            f.passo(AGORA + 1_000).eventos[0],
            Evento::Desfeito { .. }
        ));
        f.passo(AGORA + 6_000);
        assert_eq!(
            f.m.agente("s-lock-ttl").unwrap().estado().estado,
            Estado::Trabalhando
        );
        // Without undo, it ends and leaves for the History at once (it does not wait the 10 min).
        f.enviar(Comando::Dispensar {
            sessao: "s-lock-ttl".into(),
        });
        f.passo(AGORA + 7_000);
        let p = f.passo(AGORA + 12_100);
        assert!(
            p.eventos
                .iter()
                .any(|e| matches!(e, Evento::Encerrado { .. }))
        );
        assert!(f.m.canvas.no_da_sessao("s-lock-ttl").is_none());
        assert!(f.m.historico.iter().any(|h| h.sessao == "s-lock-ttl"));
    }

    #[test]
    fn recrutar_nasce_iniciando_ao_lado_do_projeto_e_fica_pronto() {
        let mut f = demo(Cenario::Padrao);
        f.enviar(Comando::Recrutar(PedidoRecrutar {
            adaptador: "codex".into(),
            dir: "~/x".into(),
            projeto: Some("Argos".into()),
            ..Default::default()
        }));
        let Evento::Recrutado { sessao } = f.passo(AGORA).eventos.remove(0) else {
            panic!()
        };
        assert_eq!(
            f.m.agente(&sessao).unwrap().estado().estado,
            Estado::Iniciando
        );
        let no = f.m.canvas.no_da_sessao(&sessao).unwrap();
        let argos = f.m.canvas.no("no-supervisor").unwrap();
        assert!(no.pos.x >= argos.retangulo().direita());
        f.passo(AGORA + 2_000);
        assert_eq!(
            f.m.agente(&sessao).unwrap().estado().estado,
            Estado::Trabalhando
        );
    }

    #[test]
    fn gravar_canvas_confere_a_revisao() {
        let mut f = demo(Cenario::Padrao);
        let c = f.m.canvas.clone();
        f.enviar(Comando::GravarCanvas(Box::new(c.clone())));
        assert!(matches!(
            f.passo(AGORA).eventos[0],
            Evento::CanvasGravado { revisao: 1 }
        ));
        f.outra_janela_gravou();
        let mut c2 = f.m.canvas.clone();
        c2.camera.zoom = 0.5;
        f.enviar(Comando::GravarCanvas(Box::new(c2.clone())));
        f.passo(AGORA);
        assert!(matches!(
            f.m.situacao_canvas,
            SituacaoCanvas::Conflito { .. }
        ));
        f.enviar(Comando::SubstituirCanvas(Box::new(c2)));
        f.passo(AGORA);
        assert_eq!(f.m.situacao_canvas, SituacaoCanvas::Ok);
        assert_eq!(f.m.canvas.camera.zoom, 0.5);
    }

    #[test]
    fn ilegivel_nao_regrava_sozinho_e_volta_com_a_ultima_boa() {
        let mut f = demo(Cenario::CanvasIlegivel);
        f.enviar(Comando::GravarCanvas(Box::new(f.m.canvas.clone())));
        assert!(f.passo(AGORA).eventos.is_empty());
        f.enviar(Comando::RestaurarUltimaBoa);
        f.passo(AGORA);
        assert_eq!(f.m.situacao_canvas, SituacaoCanvas::Ok);
    }

    #[test]
    fn pedido_ao_time_vira_proposta_na_conversa_e_aceitar_recruta() {
        let mut f = demo(Cenario::NinguemEsperando);
        f.enviar(Comando::PedirAoTime {
            texto: "recrute revisores".into(),
        });
        f.passo(AGORA + 2_100);
        let p = f.m.proposta_na_conversa().unwrap().id.clone();
        let antes = f.m.agentes.len();
        f.enviar(Comando::DecidirProposta {
            proposta: p,
            escolha: Escolha::Aceitar,
        });
        f.passo(AGORA + 2_200);
        assert_eq!(f.m.agentes.len(), antes + 2);
        assert!(f.m.proposta_na_conversa().is_none());
    }

    #[test]
    fn supervisor_que_nao_responde_tenta_de_novo_e_volta() {
        let mut f = demo(Cenario::SupervisorNaoResponde);
        f.passo(AGORA + 3_500);
        let EstadoSupervisor::NaoResponde {
            proxima_tentativa_ms,
            ..
        } = f.m.supervisor
        else {
            panic!()
        };
        assert_eq!(proxima_tentativa_ms, AGORA + 3_500 + 5_000);
        f.enviar(Comando::TentarSupervisor);
        assert!(
            f.passo(AGORA + 4_000)
                .eventos
                .contains(&Evento::SupervisorVoltou)
        );
    }

    #[test]
    fn trocar_modelo_sem_a_parte_do_contrato_e_recusado() {
        let mut f = demo(Cenario::Padrao);
        let s =
            f.m.agentes
                .iter()
                .find(|a| !a.troca_modelo)
                .map(|a| a.id().to_owned());
        if let Some(s) = s {
            f.enviar(Comando::TrocarModelo {
                sessao: s,
                modelo: "x".into(),
            });
            assert!(matches!(
                f.passo(AGORA).eventos[0],
                Evento::Erro {
                    codigo: CodigoErro::NaoDeclarado,
                    ..
                }
            ));
        }
    }
}
