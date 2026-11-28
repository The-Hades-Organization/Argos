//! Contrato de adaptador de agente: o arquivo TOML que diz como iniciar, ler e responder um agente, o registro dos
//! tipos (fábrica e dono), a recarga e os leitores de sinal que alimentam a máquina de estados.
//!
//! Nada aqui conhece um agente pelo nome: o que é específico de um agente mora no arquivo do adaptador.

pub mod contrato;
pub mod erro;
pub mod eventos;
pub mod fabrica;
mod leitor;
pub mod recarga;
pub mod registro;
pub mod responder;
pub mod sessao;
pub mod tela;

pub use contrato::{Adaptador, VERSAO_DO_CONTRATO};
pub use erro::{CodigoDeCarga, ErroDeCarga};
pub use recarga::{Observador, Parte, PartesMudadas, Recarga};
pub use registro::{OrigemDoTipo, PathDoSistema, ProgramaNoPath, Registro, SituacaoDoTipo, TipoDeAgente};
pub use responder::ErroDeResposta;
