//! State of the agent: the six states, the request, the machine that combines the signals and the readers of the
//! sources.
//!
//! Sources, from the most to the least reliable: structured event (Hades-Core journal) > session file > screen
//! pattern (state marked as inferred). Output of the process is the universal signal, below the three.

mod leitores;
mod maquina;

use crate::lang::tr;
use crate::trf;
pub use leitores::{
    CasamentoTela, CodexAgent, LeitorDiario, LeitorSessao, LeituraSessao, OpcaoTela, OpiniaoSessao,
    arquivo_diario, casar_tela, dir_slug, session_files, ultimas_linhas,
};
pub use maquina::{AvisoTroca, MaquinaEstado, Sinal, SinalEvento, TrocaEmCurso};

use serde::{Deserialize, Serialize};

use crate::proposta::Proposta;

/// Who speaks in a conversation read from the agent's session file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuemFala {
    /// What reached the agent as a prompt (from the owner, Argos or the coordinator).
    Dono,
    /// What the agent answered in text.
    Agente,
}

/// A line of an agent's conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FalaSessao {
    pub quem: QuemFala,
    pub texto: String,
}

/// The six states of an agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "estado", rename_all = "snake_case")]
pub enum Estado {
    /// The session opened and the agent has not given the first sign of being ready.
    Iniciando,
    /// Producing.
    Trabalhando,
    /// Finished what it had and asked for nothing.
    Ocioso,
    /// Stopped at a request that only the owner can answer.
    EsperandoVoce { pendencia: Pendencia },
    /// Exited with a code other than zero, the adapter does not read the state, or it took too long to be ready.
    Erro { motivo: String },
    /// Dismissed or finished.
    Encerrado { motivo: String },
}

impl Estado {
    /// Word shown ("Waiting for you").
    pub fn palavra(&self) -> &'static str {
        match self {
            Estado::Iniciando => tr("Starting", "Iniciando"),
            Estado::Trabalhando => tr("Working", "Trabalhando"),
            Estado::Ocioso => tr("Idle", "Ocioso"),
            Estado::EsperandoVoce { .. } => tr("Waiting for you", "Esperando você"),
            Estado::Erro { .. } => tr("Error", "Erro"),
            Estado::Encerrado { .. } => tr("Ended", "Encerrado"),
        }
    }

    /// `true` in Encerrado (ended): no signal takes the agent out of it.
    pub fn terminal(&self) -> bool {
        matches!(self, Estado::Encerrado { .. })
    }

    /// Needs the owner (goes into the decision box): waiting or error.
    pub fn precisa_de_voce(&self) -> bool {
        matches!(self, Estado::EsperandoVoce { .. } | Estado::Erro { .. })
    }
}

/// Kind of request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoPendencia {
    Permissao,
    Pergunta,
    Plano,
    Proposta,
}

impl TipoPendencia {
    /// Nome mostrado.
    pub fn nome(self) -> &'static str {
        match self {
            TipoPendencia::Permissao => tr("permission", "permissão"),
            TipoPendencia::Pergunta => tr("question", "pergunta"),
            TipoPendencia::Plano => tr("plan", "plano"),
            TipoPendencia::Proposta => tr("proposal", "proposta"),
        }
    }
}

/// What the agent expects from the owner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pendencia {
    /// Stable id while the request lives (the protocol answers by it).
    pub id: String,
    pub tipo: TipoPendencia,
    /// One line: what is asked ("Bash: cargo test", "Recruit 3 reviewers").
    pub resumo: String,
    /// Options, in the order shown.
    pub opcoes: Vec<Opcao>,
    /// Index in `opcoes` of the recommended one, when the agent points to one.
    pub recomendada: Option<usize>,
    /// Takes free text besides the options.
    pub aceita_texto: bool,
    /// Since when it waits (ms since the epoch).
    pub desde_ms: i64,
    /// Came only from the screen.
    pub inferida: bool,
    /// What an agent wants to do, when `tipo = proposta`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposta: Option<Proposta>,
    /// Cursor menu: the number of the option under the cursor when the screen was read. Choosing is walking with the
    /// arrows from here to the option and confirming. A `u16` keeps
    /// `Pendencia` (and the `Estado` that carries it) at the size it had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<u16>,
}

/// An option of answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opcao {
    pub rotulo: String,
    pub escolha: Escolha,
}

/// The choice of the owner for a request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "escolha", content = "texto", rename_all = "snake_case")]
pub enum Escolha {
    /// Permission: allow once.
    Permitir,
    /// Permission: always in this project.
    Sempre,
    /// Permission: deny.
    Negar,
    /// Question: option by number (from 1 on), as the agent numbered it.
    Opcao(u32),
    /// Question: free text.
    Texto(String),
    /// Plan: approve.
    AprovarPlano,
    /// Plan: ask for changes, with text.
    PedirMudanca(String),
    /// Plan: decline.
    RecusarPlano,
    /// Proposal: accept.
    Aceitar,
    /// Proposal: change, with text.
    Mudar(String),
    /// Proposal: cancel.
    Cancelar,
}

impl Escolha {
    /// Kind of request the choice is for.
    pub fn tipo(&self) -> TipoPendencia {
        match self {
            Escolha::Permitir | Escolha::Sempre | Escolha::Negar => TipoPendencia::Permissao,
            Escolha::Opcao(_) | Escolha::Texto(_) => TipoPendencia::Pergunta,
            Escolha::AprovarPlano | Escolha::PedirMudanca(_) | Escolha::RecusarPlano => {
                TipoPendencia::Plano
            }
            Escolha::Aceitar | Escolha::Mudar(_) | Escolha::Cancelar => TipoPendencia::Proposta,
        }
    }

    /// Short description for the journal ("allow once", "option 2").
    pub fn descricao(&self) -> String {
        match self {
            Escolha::Permitir => tr("allow once", "permitir uma vez").into(),
            Escolha::Sempre => tr("always in this project", "sempre neste projeto").into(),
            Escolha::Negar => tr("deny", "negar").into(),
            Escolha::Opcao(n) => trf!("option {n}", "opção {n}"),
            Escolha::Texto(t) => trf!("text: {t}", "texto: {t}"),
            Escolha::AprovarPlano => tr("approve plan", "aprovar plano").into(),
            Escolha::PedirMudanca(t) => trf!("ask for changes: {t}", "pedir mudança: {t}"),
            Escolha::RecusarPlano => tr("decline plan", "recusar plano").into(),
            Escolha::Aceitar => tr("accept", "aceitar").into(),
            Escolha::Mudar(t) => trf!("change: {t}", "mudar: {t}"),
            Escolha::Cancelar => tr("cancel", "cancelar").into(),
        }
    }
}

impl Pendencia {
    /// Request with the default options of its kind (Allow once / Always in this project / Deny; Approve plan / Ask
    /// for changes / Decline; Accept / Change / Cancel). `sempre` says whether the adapter offers "always".
    pub fn padrao(
        id: impl Into<String>,
        tipo: TipoPendencia,
        resumo: impl Into<String>,
        desde_ms: i64,
        sempre: bool,
    ) -> Pendencia {
        let op = |r: &str, e: Escolha| Opcao {
            rotulo: r.into(),
            escolha: e,
        };
        let (opcoes, recomendada, aceita_texto) = match tipo {
            TipoPendencia::Permissao => {
                let mut v = vec![op(tr("Allow once", "Permitir uma vez"), Escolha::Permitir)];
                if sempre {
                    v.push(op(
                        tr("Always in this project", "Sempre neste projeto"),
                        Escolha::Sempre,
                    ));
                }
                v.push(op(tr("Deny", "Negar"), Escolha::Negar));
                (v, Some(0), false)
            }
            TipoPendencia::Pergunta => (Vec::new(), None, true),
            TipoPendencia::Plano => (
                vec![
                    op(tr("Approve plan", "Aprovar plano"), Escolha::AprovarPlano),
                    op(
                        tr("Ask for changes", "Pedir mudança"),
                        Escolha::PedirMudanca(String::new()),
                    ),
                    op(tr("Decline", "Recusar"), Escolha::RecusarPlano),
                ],
                Some(0),
                true,
            ),
            TipoPendencia::Proposta => (
                vec![
                    op(tr("Accept", "Aceitar"), Escolha::Aceitar),
                    op(tr("Change", "Mudar"), Escolha::Mudar(String::new())),
                    op(tr("Cancel", "Cancelar"), Escolha::Cancelar),
                ],
                Some(0),
                true,
            ),
        };
        Pendencia {
            id: id.into(),
            tipo,
            resumo: resumo.into(),
            opcoes,
            recomendada,
            aceita_texto,
            desde_ms,
            inferida: false,
            proposta: None,
            cursor: None,
        }
    }

    /// The recommended option, if any.
    pub fn opcao_recomendada(&self) -> Option<&Opcao> {
        self.recomendada.and_then(|i| self.opcoes.get(i))
    }
}

/// Which source the current state came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fonte {
    /// Universal signal of output of the process (or none yet).
    Saida,
    /// Screen pattern (inferred).
    Tela,
    /// Session file.
    Sessao,
    /// Structured event.
    Evento,
    /// Life cycle of the process (born, exited, dismissed) and deadlines: wins over everything.
    Processo,
}

/// Use of the context.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contexto {
    pub usados: u64,
    pub janela: Option<u64>,
}

impl Contexto {
    /// Fraction used (0 to 1), when the window is known.
    pub fn fracao(&self) -> Option<f64> {
        self.janela
            .filter(|j| *j > 0)
            .map(|j| (self.usados as f64 / j as f64).min(1.0))
    }

    /// From 90% on: "almost full".
    pub fn quase_cheio(&self) -> bool {
        self.fracao().is_some_and(|f| f >= 0.9)
    }
}

/// Why an agent is in error or ended, for programs: the text of the state follows the language, this does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// The process ended by itself, without an error.
    Finished,
    Dismissed,
    SupervisorStopped,
    /// The process ended with a code other than zero.
    ExitCode,
    /// A signal ended the process.
    Signal,
    /// No sign of being ready within the time its adapter gives.
    NotReady,
    /// The agent itself reported it.
    Agent,
    /// From a newer supervisor.
    #[serde(other)]
    Other,
}

/// Picture of the state of an agent, which the app and the CLI show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EstadoAgente {
    #[serde(flatten)]
    pub estado: Estado,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    pub fonte: Fonte,
    /// Only the screen supports the state: show "(inferred)".
    pub inferido: bool,
    /// Since when it is in this state (ms).
    pub desde_ms: i64,
    /// Last signal of any source (ms), for "Working · 12s".
    pub ultimo_sinal_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custo_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contexto: Option<Contexto>,
    /// Model switch in course.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trocando: Option<TrocaEmCurso>,
    /// Warnings (a switch that was not confirmed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avisos: Vec<AvisoTroca>,
    /// The last text the agent wrote, in one line, when its session file is read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultima_resposta: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissao_padrao_sem_e_com_sempre() {
        let p = Pendencia::padrao("p1", TipoPendencia::Permissao, "Bash", 0, false);
        assert_eq!(p.opcoes.len(), 2);
        assert_eq!(p.opcao_recomendada().unwrap().escolha, Escolha::Permitir);
        let p = Pendencia::padrao("p1", TipoPendencia::Permissao, "Bash", 0, true);
        assert_eq!(p.opcoes[1].rotulo, "Sempre neste projeto");
    }

    #[test]
    fn escolha_conhece_o_tipo() {
        assert_eq!(Escolha::Sempre.tipo(), TipoPendencia::Permissao);
        assert_eq!(Escolha::Opcao(2).tipo(), TipoPendencia::Pergunta);
        assert_eq!(Escolha::Mudar("x".into()).tipo(), TipoPendencia::Proposta);
        assert_eq!(Escolha::Opcao(2).descricao(), "opção 2");
    }

    #[test]
    fn contexto_quase_cheio_de_90_em_diante() {
        let c = Contexto {
            usados: 180_000,
            janela: Some(200_000),
        };
        assert!(c.quase_cheio());
        let c = Contexto {
            usados: 179_999,
            janela: Some(200_000),
        };
        assert!(!c.quase_cheio());
        assert!(
            Contexto {
                usados: 1,
                janela: None
            }
            .fracao()
            .is_none()
        );
    }

    #[test]
    fn estado_serializa_com_tag() {
        let e = Estado::Erro { motivo: "x".into() };
        let j = serde_json::to_string(&e).unwrap();
        assert_eq!(j, r#"{"estado":"erro","motivo":"x"}"#);
        assert_eq!(serde_json::from_str::<Estado>(&j).unwrap(), e);
    }
}
