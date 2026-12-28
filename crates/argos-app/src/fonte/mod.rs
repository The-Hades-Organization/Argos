//! Fonte de dados do app: o ponto único entre as telas e o supervisor (`argos serve`).
//!
//! - [`ModeloDoApp`]: o retrato atual, nos tipos do `argos-core` (agentes com [`EstadoAgente`], propostas, canvas,
//!   adaptadores com o [`Registro`], squads, histórico, situação do supervisor).
//! - [`Comando`]: o que o app pede (recrutar, mandar prompt, responder, dispensar, desfazer, trocar modelo,
//!   decidir proposta, gravar o canvas, escrever teclas, redimensionar).
//! - [`Evento`]: o que volta de cada pedido (o retrato também muda; o evento é para avisos, toasts e faixas).
//! - [`TelaDoTerminal`]: a grade vt100 de cada sessão, alimentada fora da thread de UI.
//! - [`mapear`]: funções puras do `argos-core` para os view-models de [`crate::modelo`].
//!
//! **Duas fontes.** [`FonteSupervisor`] fala com o `argos serve` de verdade (cliente do socket numa thread, a grade
//! vt100 alimentada noutra, canvas, histórico, squads e adaptadores lidos e gravados numa terceira); [`FonteDemo`] é
//! falsa e determinística (`argos-app --demo [cenario]`). [`abrir`] escolhe.
//!
//! Regra de concorrência: [`Fonte::passo`] roda na thread de UI e só drena o que as threads de IO já deixaram
//! pronto; nada de IO nele.
//!
//! [`EstadoAgente`]: argos_core::estado::EstadoAgente
//! [`Registro`]: argos_core::adaptador::Registro

mod demo;
pub mod mapear;
mod modelo;
mod supervisor;
mod tela;

pub(crate) use demo::papel;
pub use demo::{Cenario, FonteDemo};
pub use modelo::*;
pub use supervisor::{COORDENADOR_PADRAO, ENV_COORDENADOR, FonteSupervisor, OpcoesFonte};
pub use tela::{HISTORICO, TelaDoTerminal};

use std::sync::Arc;

use argos_core::adaptador::Recarga;
use argos_core::canvas::Canvas;
use argos_core::estado::Escolha;
use argos_core::proposta::{AlvoEnquadrar, PedidoRecrutar};
use argos_core::protocolo::{CodigoErro, PassoTeste};

/// O que o app pede à fonte. O resultado volta como [`Evento`] num [`Fonte::passo`] seguinte.
#[derive(Clone, Debug, PartialEq)]
pub enum Comando {
    Recrutar(PedidoRecrutar),
    /// Prompt ao agente (campo do nó ou do foco), pelo "Mandar prompt" do adaptador.
    MandarPrompt {
        sessao: String,
        texto: String,
    },
    /// Pedido ao time: vai ao coordenador.
    PedirAoTime {
        texto: String,
    },
    /// Teclas digitadas no terminal.
    Escrever {
        sessao: String,
        bytes: Vec<u8>,
    },
    /// Tamanho do terminal deste cliente.
    Redimensionar {
        sessao: String,
        colunas: u16,
        linhas: u16,
    },
    Responder {
        sessao: String,
        pendencia: String,
        escolha: Escolha,
    },
    /// Começa a dispensa (5 s para desfazer).
    Dispensar {
        sessao: String,
    },
    Desfazer {
        token: String,
    },
    TrocarModelo {
        sessao: String,
        modelo: String,
    },
    DecidirProposta {
        proposta: String,
        escolha: Escolha,
    },
    /// Grava o canvas (posições, notas, cabos, câmera) com a revisão que o app tem.
    GravarCanvas(Box<Canvas>),
    /// O dono escolheu uma versão (conflito ou ilegível): grava por cima, sem conferir revisão.
    SubstituirCanvas(Box<Canvas>),
    /// Canvas ilegível: volta à última cópia boa.
    RestaurarUltimaBoa,
    /// Supervisor: tentar de novo já (sem esperar os 5 s) ou subir outro.
    TentarSupervisor,
    /// Cria o work root na regra do Hades-Core.
    CriarWorkRoot,
    /// Tira do canvas um encerrado que ficava até o dono decidir.
    TirarDoCanvas {
        sessao: String,
    },
    /// Testa um adaptador pelo supervisor (passos do contrato, custo no fim).
    TestarAdaptador {
        adaptador: String,
    },
    /// Para o teste em curso.
    PararTeste {
        teste: String,
    },
    /// Convoca um squad para uma tarefa (o dono já confirmou a tarefa, o diretório e o custo estimado).
    Convocar {
        squad: String,
        tarefa: String,
        dir: String,
    },
    /// Settings: the next coordinator starts with this adapter.
    UseCoordinator {
        adapter: String,
    },
}

/// O que volta dos pedidos e do mundo.
#[derive(Clone, Debug, PartialEq)]
pub enum Evento {
    Recrutado {
        sessao: String,
    },
    Respondido {
        sessao: Option<String>,
        resumo: String,
    },
    Dispensando {
        sessao: String,
        token: String,
        ate_ms: i64,
    },
    Desfeito {
        sessao: String,
    },
    /// A dispensa venceu: o processo encerrou.
    Encerrado {
        sessao: String,
    },
    CanvasGravado {
        revisao: u64,
    },
    /// O supervisor voltou a responder (faixa verde por 5 s).
    SupervisorVoltou,
    WorkRootCriado {
        caminho: String,
    },
    /// Pedido recusado.
    Erro {
        codigo: CodigoErro,
        mensagem: String,
    },
    /// O canvas enquadra o alvo (proposta de enquadrar aceita, `argos frame`, convocação nova).
    Enquadrar(AlvoEnquadrar),
    /// Um arquivo de adaptador mudou: a recarga lida pelo app e a frase do supervisor.
    AdaptadorRecarregado {
        recarga: Recarga,
        mensagem: String,
    },
    TesteIniciado {
        adaptador: String,
        teste: String,
        sessao: String,
    },
    PassoDoTeste {
        teste: String,
        passo: PassoTeste,
    },
    FimDoTeste {
        teste: String,
        ok: bool,
        duracao_ms: u64,
        custo_usd: Option<f64>,
        mensagem: String,
    },
    /// O teste não começou (adaptador indisponível, supervisor fora).
    TesteRecusado {
        adaptador: String,
        mensagem: String,
    },
    Convocado {
        squad: String,
        convocacao: Option<String>,
        mensagem: String,
    },
    ConvocacaoFalhou {
        squad: String,
        mensagem: String,
    },
}

/// Resultado de um passo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Passo {
    /// O retrato mudou ([`ModeloDoApp::versao`] subiu).
    pub mudou: bool,
    pub eventos: Vec<Evento>,
}

/// A fonte de dados. Uma por app, dona do retrato.
pub trait Fonte {
    /// O retrato atual.
    fn modelo(&self) -> &ModeloDoApp;
    /// A tela vt100 da sessão, se a fonte já a conhece.
    fn tela(&self, sessao: &str) -> Option<TelaDoTerminal>;
    /// Pede algo; nunca bloqueia.
    fn enviar(&mut self, c: Comando);
    /// Drena o que chegou até `agora_ms` e aplica no retrato. Barato: roda na thread de UI a cada quadro.
    fn passo(&mut self, agora_ms: i64) -> Passo;
    /// Função que as threads da fonte chamam quando algo chega (o app acorda a interface na hora, sem esperar o
    /// próximo quadro). A demo não precisa.
    fn ao_acordar(&mut self, _acordar: Arc<dyn Fn() + Send + Sync>) {}
    /// The window closed: save what is pending and drop the connection without blocking longer than needed. The
    /// supervisor and the agents stay alive. The demo needs nothing.
    fn encerrar(&mut self) {}
}

/// Abre a fonte: a demo no cenário pedido (`--demo`) ou o supervisor real.
pub fn abrir(demo: Option<Cenario>, agora_ms: i64) -> Box<dyn Fonte> {
    match demo {
        Some(c) => Box::new(FonteDemo::nova(c, agora_ms)),
        None => Box::new(FonteSupervisor::abrir(OpcoesFonte::do_ambiente(), agora_ms)),
    }
}
