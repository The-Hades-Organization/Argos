//! Estado do agente: os seis estados, a pendência, a máquina que combina os sinais e os leitores das fontes.
//!
//! Fontes, da mais confiável à menos: evento estruturado (diário do Hades-Core) > arquivo de sessão > padrão de tela
//! (estado marcado como inferido). Saída do processo é o sinal universal, abaixo das três.

mod leitores;
mod maquina;

use crate::lang::tr;
use crate::trf;
pub use leitores::{
    CasamentoTela, LeitorDiario, LeitorSessao, LeituraSessao, OpcaoTela, OpiniaoSessao,
    arquivo_diario, casar_tela, dir_slug, resolver_arquivo_sessao, ultimas_linhas,
};
pub use maquina::{AvisoTroca, MaquinaEstado, Sinal, SinalEvento, TrocaEmCurso};

use serde::{Deserialize, Serialize};

use crate::proposta::Proposta;

/// Os seis estados de um agente.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "estado", rename_all = "snake_case")]
pub enum Estado {
    /// A sessão abriu e o agente ainda não deu o primeiro sinal de pronto.
    Iniciando,
    /// Produzindo.
    Trabalhando,
    /// Terminou o que tinha e não pediu nada.
    Ocioso,
    /// Parou numa pendência que só o dono resolve.
    EsperandoVoce { pendencia: Pendencia },
    /// Saiu com código diferente de zero, o adaptador não lê o estado ou passou do prazo de pronto.
    Erro { motivo: String },
    /// Dispensado ou terminou.
    Encerrado { motivo: String },
}

impl Estado {
    /// Palavra mostrada ("Esperando você").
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

    /// `true` em Encerrado: nenhum sinal tira o agente daí.
    pub fn terminal(&self) -> bool {
        matches!(self, Estado::Encerrado { .. })
    }

    /// Precisa do dono (entra na caixa de decisões): esperando ou erro.
    pub fn precisa_de_voce(&self) -> bool {
        matches!(self, Estado::EsperandoVoce { .. } | Estado::Erro { .. })
    }
}

/// Tipo de pendência.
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

/// O que o agente espera do dono.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pendencia {
    /// Id estável enquanto a pendência vive (o protocolo responde por ele).
    pub id: String,
    pub tipo: TipoPendencia,
    /// Uma linha: o que se pede ("Bash: cargo test", "Recrutar 3 revisores").
    pub resumo: String,
    /// Opções, na ordem mostrada.
    pub opcoes: Vec<Opcao>,
    /// Índice em `opcoes` da recomendada, quando o agente indica.
    pub recomendada: Option<usize>,
    /// Aceita texto livre além das opções.
    pub aceita_texto: bool,
    /// Desde quando espera (ms desde a época).
    pub desde_ms: i64,
    /// Veio só da tela.
    pub inferida: bool,
    /// O que o coordenador quer fazer, quando `tipo = proposta`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposta: Option<Proposta>,
}

/// Uma opção de resposta.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Opcao {
    pub rotulo: String,
    pub escolha: Escolha,
}

/// A escolha do dono numa pendência.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "escolha", content = "texto", rename_all = "snake_case")]
pub enum Escolha {
    /// Permissão: Permitir uma vez.
    Permitir,
    /// Permissão: Sempre neste projeto.
    Sempre,
    /// Permissão: Negar.
    Negar,
    /// Pergunta: opção pelo número (1 em diante), como o agente a numerou.
    Opcao(u32),
    /// Pergunta: texto livre.
    Texto(String),
    /// Plano: Aprovar plano.
    AprovarPlano,
    /// Plano: Pedir mudança, com texto.
    PedirMudanca(String),
    /// Plano: Recusar.
    RecusarPlano,
    /// Proposta: Aceitar.
    Aceitar,
    /// Proposta: Mudar, com texto.
    Mudar(String),
    /// Proposta: Cancelar.
    Cancelar,
}

impl Escolha {
    /// Tipo de pendência a que a escolha serve.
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

    /// Descrição curta para o diário ("permitir", "opção 2").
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
    /// Pendência com as opções padrão do tipo (Permitir uma vez / Sempre neste projeto / Negar; Aprovar plano /
    /// Pedir mudança / Recusar; Aceitar / Mudar / Cancelar). `sempre` diz se o adaptador oferece "sempre".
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
        }
    }

    /// A opção recomendada, se houver.
    pub fn opcao_recomendada(&self) -> Option<&Opcao> {
        self.recomendada.and_then(|i| self.opcoes.get(i))
    }
}

/// De que fonte veio o estado atual.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fonte {
    /// Sinal universal de saída do processo (ou nenhum ainda).
    Saida,
    /// Padrão de tela (inferido).
    Tela,
    /// Arquivo de sessão.
    Sessao,
    /// Evento estruturado.
    Evento,
    /// Ciclo de vida do processo (nasceu, saiu, dispensado) e prazos: vence tudo.
    Processo,
}

/// Uso de contexto.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contexto {
    pub usados: u64,
    pub janela: Option<u64>,
}

impl Contexto {
    /// Fração usada (0 a 1), quando a janela é conhecida.
    pub fn fracao(&self) -> Option<f64> {
        self.janela
            .filter(|j| *j > 0)
            .map(|j| (self.usados as f64 / j as f64).min(1.0))
    }

    /// De 90% em diante: "quase cheio".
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

/// Retrato do estado de um agente, o que o app e a CLI mostram.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EstadoAgente {
    #[serde(flatten)]
    pub estado: Estado,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    pub fonte: Fonte,
    /// Só a tela sustenta o estado: mostrar "(inferido)".
    pub inferido: bool,
    /// Desde quando está neste estado (ms).
    pub desde_ms: i64,
    /// Último sinal de qualquer fonte (ms), para "Trabalhando · 12s".
    pub ultimo_sinal_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custo_usd: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contexto: Option<Contexto>,
    /// Troca de modelo em curso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trocando: Option<TrocaEmCurso>,
    /// Avisos (troca que não confirmou).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub avisos: Vec<AvisoTroca>,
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
