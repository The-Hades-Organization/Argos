//! Estado do app num ponto só. Puro (sem gpui de janela), testável. As telas guardam o seu pedaço aqui e o
//! [`crate::app::Argos`] traduz as ações em chamadas destes métodos.

use crate::componentes::Destino;
use crate::modelo::{BarraDeEstadoVm, ColunaVm, Estado, EstadoDoAgente, FaixaVm, Supervisor};
use crate::telas::{adaptadores, canvas, foco, historico, recrutar, squads};

/// A área principal, à direita da coluna.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Area {
    #[default]
    Canvas,
    /// Um agente em tela cheia; `Esc` volta ao canvas na mesma câmera.
    Foco,
    Adaptadores,
    Historico,
    Squads,
}

impl Area {
    /// Destino aceso no trilho (o foco é parte do canvas).
    pub fn destino(self) -> Destino {
        match self {
            Area::Canvas | Area::Foco => Destino::Canvas,
            Area::Adaptadores => Destino::Adaptadores,
            Area::Historico => Destino::Historico,
            Area::Squads => Destino::Squads,
        }
    }

    /// Área de um destino do trilho; Configuração ainda não tem área.
    pub fn de_destino(d: Destino) -> Option<Area> {
        match d {
            Destino::Canvas => Some(Area::Canvas),
            Destino::Squads => Some(Area::Squads),
            Destino::Historico => Some(Area::Historico),
            Destino::Adaptadores => Some(Area::Adaptadores),
            Destino::Configuracao => None,
        }
    }

    /// Nome no contexto de teclas (ver [`crate::acoes::ATALHOS`]).
    pub fn contexto(self) -> &'static str {
        match self {
            Area::Canvas => "Canvas",
            Area::Foco => "Foco",
            Area::Adaptadores => "Adaptadores",
            Area::Historico => "Historico",
            Area::Squads => "Squads",
        }
    }
}

/// Com quem está o teclado.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Teclado {
    /// Atalhos do Argos.
    #[default]
    Argos,
    /// Campo "Peça ao time".
    CampoDoCoordenador,
    /// Campo de prompt de um nó (`P`).
    Prompt { agente: String },
    /// Terminal de um agente; só `Ctrl+]` volta.
    Terminal { agente: String },
}

/// O estado do app.
#[derive(Clone, Debug)]
pub struct EstadoDoApp {
    pub area: Area,
    pub teclado: Teclado,
    pub coluna: ColunaVm,
    /// A decisão aberta tem o foco de `J`/`K`.
    pub decisao_em_foco: bool,
    pub barra: BarraDeEstadoVm,
    /// Faixas na camada do topo da área (a mais grave aparece).
    pub faixas: Vec<FaixaVm>,
    pub canvas: canvas::EstadoDoCanvas,
    pub foco: foco::EstadoDoFoco,
    pub adaptadores: adaptadores::EstadoDosAdaptadores,
    pub historico: historico::EstadoDoHistorico,
    pub squads: squads::EstadoDosSquads,
    pub recrutar: recrutar::EstadoDoRecrutar,
    /// Problemas do sistema com faixa (supervisor, canvas salvo, work root).
    pub sistema: crate::telas::vazio_erro::EstadoDoSistema,
}

impl Default for EstadoDoApp {
    fn default() -> Self {
        Self {
            area: Area::Canvas,
            teclado: Teclado::Argos,
            coluna: ColunaVm {
                coordenador: EstadoDoAgente::new(Estado::Ocioso),
                decisoes: Vec::new(),
                aberta: 0,
                agentes_ativos: 0,
                ultima_resposta: None,
                erro_do_coordenador: None,
                conversa: Vec::new(),
            },
            decisao_em_foco: true,
            barra: BarraDeEstadoVm {
                supervisor: Supervisor::Ligado,
                agentes: 0,
                com_coordenador: true,
                esperando: 0,
                custo_dia_usd: 0.0,
                custo_coordenador_usd: None,
                limite_usd: None,
                hora: String::new(),
            },
            faixas: Vec::new(),
            canvas: Default::default(),
            foco: Default::default(),
            adaptadores: Default::default(),
            historico: Default::default(),
            squads: Default::default(),
            recrutar: Default::default(),
            sistema: Default::default(),
        }
    }
}

impl EstadoDoApp {
    /// Quantas decisões esperam o dono (contador do trilho).
    pub fn esperando(&self) -> u32 {
        self.coluna.decisoes.len() as u32
    }

    /// Clique no trilho. Configuração ainda não tem área: devolve `false` e nada muda.
    pub fn ir_para(&mut self, d: Destino) -> bool {
        match Area::de_destino(d) {
            Some(a) => {
                self.area = a;
                self.teclado = Teclado::Argos;
                self.recrutar.aberto = false;
                true
            }
            None => false,
        }
    }

    /// `F`: abre o foco do agente selecionado no canvas.
    pub fn abrir_foco(&mut self) -> bool {
        match self.canvas.selecionado.clone() {
            Some(agente) if self.area == Area::Canvas => {
                self.foco.agente = Some(agente);
                self.area = Area::Foco;
                true
            }
            _ => false,
        }
    }

    /// `Esc`: fecha o que estiver por cima; do foco volta ao canvas.
    pub fn voltar(&mut self) -> bool {
        if self.recrutar.aberto {
            self.recrutar.aberto = false;
            return true;
        }
        if self.teclado != Teclado::Argos && !matches!(self.teclado, Teclado::Terminal { .. }) {
            self.teclado = Teclado::Argos;
            return true;
        }
        match self.area {
            Area::Foco => {
                self.area = Area::Canvas;
                true
            }
            Area::Adaptadores | Area::Historico | Area::Squads => {
                self.area = Area::Canvas;
                true
            }
            Area::Canvas => false,
        }
    }

    /// `Ctrl+]`: o terminal devolve o teclado.
    pub fn devolver_teclado(&mut self) -> bool {
        if matches!(self.teclado, Teclado::Terminal { .. }) {
            self.teclado = Teclado::Argos;
            true
        } else {
            false
        }
    }

    /// `J`.
    pub fn proxima_decisao(&mut self) {
        let n = self.coluna.decisoes.len();
        if n > 0 {
            self.coluna.aberta = (self.coluna.aberta + 1).min(n - 1);
            self.decisao_em_foco = true;
        }
    }

    /// `K`.
    pub fn decisao_anterior(&mut self) {
        if !self.coluna.decisoes.is_empty() {
            self.coluna.aberta = self.coluna.aberta.saturating_sub(1);
            self.decisao_em_foco = true;
        }
    }

    /// Respondeu a decisão aberta: sai da fila e a de baixo sobe.
    pub fn decisao_respondida(&mut self, hora: &str) {
        if self.coluna.aberta < self.coluna.decisoes.len() {
            self.coluna.decisoes.remove(self.coluna.aberta);
            self.coluna.ultima_resposta = Some(hora.to_owned());
            if self.coluna.aberta >= self.coluna.decisoes.len() {
                self.coluna.aberta = self.coluna.decisoes.len().saturating_sub(1);
            }
            self.barra.esperando = self.esperando();
        }
    }

    /// Faixa que aparece no topo da área agora.
    pub fn faixa_visivel(&self) -> Option<&FaixaVm> {
        crate::modelo::sistema::faixa_da_area(&self.faixas)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::{DecisaoVm, Pedido, TomDaFaixa};

    fn decisao(id: &str) -> DecisaoVm {
        DecisaoVm {
            id: id.into(),
            agente: id.into(),
            tipo_agente: "codex".into(),
            projeto: None,
            idade: "1 min".into(),
            inferido: false,
            pedido: Pedido::Permissao {
                ferramenta: "Bash".into(),
                comando: "ls".into(),
            },
        }
    }

    #[test]
    fn trilho_troca_a_area_e_configuracao_ainda_nao() {
        let mut e = EstadoDoApp::default();
        assert!(e.ir_para(Destino::Squads));
        assert_eq!(e.area, Area::Squads);
        assert_eq!(e.area.destino(), Destino::Squads);
        assert!(!e.ir_para(Destino::Configuracao));
        assert_eq!(e.area, Area::Squads);
    }

    #[test]
    fn foco_so_abre_com_no_selecionado_e_esc_volta() {
        let mut e = EstadoDoApp::default();
        assert!(!e.abrir_foco());
        e.canvas.selecionado = Some("lock-ttl".into());
        assert!(e.abrir_foco());
        assert_eq!(e.area, Area::Foco);
        assert_eq!(e.area.destino(), Destino::Canvas);
        assert!(e.voltar());
        assert_eq!(e.area, Area::Canvas);
        assert!(!e.voltar());
    }

    #[test]
    fn esc_nao_tira_o_teclado_do_terminal_mas_ctrl_colchete_tira() {
        let mut e = EstadoDoApp {
            teclado: Teclado::Terminal { agente: "a".into() },
            ..Default::default()
        };
        e.voltar();
        assert!(matches!(e.teclado, Teclado::Terminal { .. }));
        assert!(e.devolver_teclado());
        assert_eq!(e.teclado, Teclado::Argos);
    }

    #[test]
    fn j_e_k_param_nas_pontas() {
        let mut e = EstadoDoApp::default();
        e.proxima_decisao();
        assert_eq!(e.coluna.aberta, 0);
        e.coluna.decisoes = vec![decisao("a"), decisao("b")];
        e.proxima_decisao();
        e.proxima_decisao();
        assert_eq!(e.coluna.aberta, 1);
        e.decisao_anterior();
        e.decisao_anterior();
        assert_eq!(e.coluna.aberta, 0);
    }

    #[test]
    fn responder_tira_da_fila_e_guarda_a_hora() {
        let mut e = EstadoDoApp::default();
        e.coluna.decisoes = vec![decisao("a"), decisao("b")];
        e.coluna.aberta = 1;
        e.decisao_respondida("14h05");
        assert_eq!(e.coluna.decisoes.len(), 1);
        assert_eq!(e.coluna.aberta, 0);
        assert_eq!(e.coluna.ultima_resposta.as_deref(), Some("14h05"));
        assert_eq!(e.barra.esperando, 1);
    }

    #[test]
    fn faixa_mais_grave_aparece() {
        let e = EstadoDoApp {
            faixas: vec![
                FaixaVm::new(TomDaFaixa::Info, "a"),
                FaixaVm::new(TomDaFaixa::Erro, "b"),
            ],
            ..Default::default()
        };
        assert_eq!(e.faixa_visivel().unwrap().titulo, "b");
    }
}
