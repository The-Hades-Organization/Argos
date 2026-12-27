//! Propostas do coordenador: o que ele quer fazer e que muda o canvas ou o disco. Cada uma vira pendência do tipo
//! proposta e só executa depois que o dono aceita.

use crate::lang::tr;
use crate::trf;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Pedido de recrutamento de um agente (avulso, por proposta ou por convocação).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PedidoRecrutar {
    /// Id do adaptador (`claude-code`).
    pub adaptador: String,
    /// Diretório de trabalho.
    pub dir: String,
    /// The owner picked `dir` for this request (`--dir`), so nothing stored replaces it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dir_chosen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_inicial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub esforco: Option<String>,
    /// Nome mostrado no nó; sem ele, o supervisor dá um.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nome: Option<String>,
    /// Retomar esta sessão do agente (quando o adaptador declara retomada).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retomar_sessao: Option<String>,
    /// Projeto (agrupa no canvas).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projeto: Option<String>,
    /// Convocação de squad a que pertence (agrupa no canvas).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convocacao: Option<String>,
}

/// Escopo de um squad.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Escopo {
    /// `<config do Argos>/squads/<id>/`.
    Global,
    /// `<raiz do projeto>/.argos/squads/<id>/`; vence o global de mesmo id.
    Projeto,
}

/// Alvo de enquadrar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "alvo", content = "id", rename_all = "snake_case")]
pub enum AlvoEnquadrar {
    /// Um agente (id da sessão).
    Agente(String),
    /// O grupo de um projeto.
    Projeto(String),
    /// O grupo de uma convocação.
    Convocacao(String),
}

/// O que o coordenador quer fazer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "acao", rename_all = "snake_case")]
pub enum Proposta {
    /// Recrutar N agentes.
    Recrutar {
        agentes: Vec<PedidoRecrutar>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        custo_estimado_usd: Option<f64>,
    },
    /// Dispensar agentes (ids de sessão).
    Dispensar { sessoes: Vec<String> },
    /// Salvar (ou editar) um squad: o manifesto e os briefs como texto.
    SalvarSquad {
        escopo: Escopo,
        id: String,
        manifesto: String,
        briefs: BTreeMap<String, String>,
        /// Revisão sobre a qual a edição foi feita (`None` para squad novo).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        revisao_base: Option<u64>,
    },
    /// Convocar um squad para uma tarefa.
    Convocar {
        squad: String,
        tarefa: String,
        dir: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        branch: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        referencias: Vec<String>,
    },
    /// Enquadrar um grupo ou agente.
    Enquadrar { alvo: AlvoEnquadrar },
}

impl Proposta {
    /// Uma linha para a caixa de decisões.
    pub fn resumo(&self) -> String {
        match self {
            Proposta::Recrutar { agentes, .. } => match agentes.len() {
                1 => trf!(
                    "Recruit 1 agent ({})",
                    "Recrutar 1 agente ({})",
                    agentes[0].adaptador
                ),
                n => trf!("Recruit {n} agents", "Recrutar {n} agentes"),
            },
            Proposta::Dispensar { sessoes } => match sessoes.len() {
                1 => tr("Dismiss 1 agent", "Dispensar 1 agente").into(),
                n => trf!("Dismiss {n} agents", "Dispensar {n} agentes"),
            },
            Proposta::SalvarSquad {
                id, revisao_base, ..
            } => match revisao_base {
                None => trf!("Save the squad {id}", "Salvar o squad {id}"),
                Some(r) => trf!(
                    "Edit the squad {id} (revision {r})",
                    "Editar o squad {id} (revisão {r})"
                ),
            },
            Proposta::Convocar { squad, .. } => {
                trf!("Summon the squad {squad}", "Convocar o squad {squad}")
            }
            Proposta::Enquadrar { .. } => tr("Frame", "Enquadrar").into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resumo_conta_agentes() {
        let p = Proposta::Recrutar {
            agentes: vec![PedidoRecrutar::default(); 3],
            custo_estimado_usd: None,
        };
        assert_eq!(p.resumo(), "Recrutar 3 agentes");
        let j = serde_json::to_string(&p).unwrap();
        assert!(j.starts_with("{\"acao\":\"recrutar\""));
        assert_eq!(serde_json::from_str::<Proposta>(&j).unwrap(), p);
    }
}
