//! View-models: dados simples que os componentes recebem, sem gpui e sem o `argos-core`. Quem tiver os dados do
//! núcleo monta estes structs; os componentes não sabem de onde eles vieram.

pub mod adaptadores;
pub mod agente;
pub mod comandos;
pub mod decisao;
pub mod formato;
pub mod sessao;
pub mod sistema;
pub mod squads;

pub use adaptadores::*;
pub use agente::{Contexto, Estado, EstadoDoAgente, Leitura, LinhaDeTerminal, NoDeAgenteVm};
pub use comandos::*;
pub use decisao::{
    CartaoDaDecisao, ColunaVm, DecisaoVm, Opcao, PapelDoBotao, PassoDoPlano, Pedido, Resposta,
    Trecho,
};
pub use sessao::*;
pub use sistema::{BarraDeEstadoVm, FaixaVm, Supervisor, TomDaFaixa, VazioVm};
pub use squads::*;
