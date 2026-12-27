//! View-models dos squads: planta, paleta, faixa recolhida e balão de tarefa.

use super::agente::EstadoDoAgente;
use argos_core::tr;
use argos_core::trf;

/// Estado de um nó tracejado da planta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EstadoDoPapel {
    /// Tipo do agente no cabeçalho.
    Proposta,
    /// Mudou desde a versão anterior: selo "Mudou · era …".
    Mudou { era: String },
    /// Solto, esperando a tarefa: "A recrutar" no lugar do tipo.
    ARecrutar,
}

/// Um papel planejado (nó tracejado, 230 × 116).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PapelDaPlantaVm {
    pub papel: String,
    pub tipo: String,
    pub modelo: String,
    pub entrega: String,
    pub estado: EstadoDoPapel,
}

/// Cabo com rótulo entre dois papéis (índices em `papeis`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaboDaPlanta {
    pub de: usize,
    pub para: usize,
    pub rotulo: String,
}

/// O squad desenhado no canvas antes de existir.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlantaDoSquadVm {
    pub nome: String,
    /// "proposta · 4 agentes · ~US$ 2,40".
    pub resumo: String,
    pub papeis: Vec<PapelDaPlantaVm>,
    pub cabos: Vec<CaboDaPlanta>,
}

/// Uso de um squad na paleta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsoDoSquad {
    /// "12× · US$ 1,22 em média · última 27/11".
    Convocado(String),
    /// Até a primeira convocação.
    Proposta,
    /// "aposentado em 12/11 · 7×".
    Aposentado(String),
    /// Manifesto inválido: arquivo e erro.
    Invalido { arquivo: String, erro: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDeSquad {
    pub nome: String,
    /// "investigador · autor · revisor · testador".
    pub papeis: String,
    pub uso: UsoDoSquad,
}

/// Uma convocação no histórico do selecionado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Convocacao {
    /// "27/11".
    pub data: String,
    /// "PR #31 · Hades-Core".
    pub alvo: String,
    /// "Pronto" ou "Parou: revisor sem crédito".
    pub resultado: String,
    pub ok: bool,
    pub custo: String,
}

/// Biblioteca de squads como paleta flutuante.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PaletaDeSquadsVm {
    pub busca: String,
    pub itens: Vec<ItemDeSquad>,
    pub selecionado: Option<usize>,
    /// Até três; "Ver as N no Histórico" usa `total_convocacoes`.
    pub historico: Vec<Convocacao>,
    pub total_convocacoes: u32,
    pub aposentados: u32,
}

impl PaletaDeSquadsVm {
    /// Busca sem resultado: tem texto e nenhum item.
    pub fn sem_resultado(&self) -> bool {
        !self.busca.is_empty() && self.itens.is_empty()
    }

    /// Nenhum squad salvo.
    pub fn vazia(&self) -> bool {
        self.busca.is_empty() && self.itens.is_empty()
    }
}

/// Uma célula da faixa (a peça de zoom distante do nó).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CelulaVm {
    pub nome: String,
    pub estado: EstadoDoAgente,
}

/// Squad convocado recolhido numa faixa de 96 px.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaixaDoSquadVm {
    pub nome: String,
    /// "convocado 14h12 · US$ 1,02 de ~US$ 2,40 · repro 0 de 1000".
    pub resumo: String,
    pub celulas: Vec<CelulaVm>,
    /// Todas entregues: rótulo em `text-muted`.
    pub pronto: bool,
}

/// Estado do balão de tarefa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EstadoDoBalao {
    Vazio,
    Preenchido,
    Convocando,
    /// Quem falhou e o que não foi iniciado.
    Erro(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BalaoDeTarefaVm {
    pub squad: String,
    pub membros: u32,
    /// "lock-dono (nova)".
    pub worktree: String,
    pub custo_estimado: String,
    pub estado: EstadoDoBalao,
}

impl BalaoDeTarefaVm {
    /// "Convocar 4", ou "Tentar de novo" depois de erro.
    pub fn rotulo_da_acao(&self) -> String {
        match self.estado {
            EstadoDoBalao::Erro(_) => tr("Try again", "Tentar de novo").to_owned(),
            _ => trf!("Summon {}", "Convocar {}", self.membros),
        }
    }

    pub fn pode_convocar(&self) -> bool {
        matches!(
            self.estado,
            EstadoDoBalao::Preenchido | EstadoDoBalao::Erro(_)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balao_vazio_nao_convoca_e_erro_vira_tentar_de_novo() {
        let mut b = BalaoDeTarefaVm {
            squad: "Concorrência".into(),
            membros: 4,
            worktree: "lock-dono (nova)".into(),
            custo_estimado: "~US$ 2,40".into(),
            estado: EstadoDoBalao::Vazio,
        };
        assert!(!b.pode_convocar());
        assert_eq!(b.rotulo_da_acao(), "Convocar 4");
        b.estado = EstadoDoBalao::Erro("gemini-cli não respondeu".into());
        assert!(b.pode_convocar());
        assert_eq!(b.rotulo_da_acao(), "Tentar de novo");
    }

    #[test]
    fn paleta_vazia_e_sem_resultado() {
        let mut p = PaletaDeSquadsVm {
            busca: String::new(),
            itens: vec![],
            selecionado: None,
            historico: vec![],
            total_convocacoes: 0,
            aposentados: 1,
        };
        assert!(p.vazia() && !p.sem_resultado());
        p.busca = "deploy".into();
        assert!(p.sem_resultado() && !p.vazia());
    }
}
