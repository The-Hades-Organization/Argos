//! App gpui do Argos: tema, componentes do design system, esqueleto da janela e galeria.
//!
//! - [`tema`]: tokens do Argos sobre o Hades-UI (escuro e claro, segue o sistema).
//! - [`fonte`]: o ponto único de dados (supervisor ou demo) e o mapeamento para os view-models.
//! - [`modelo`]: view-models puros que os componentes recebem (sem `argos-core`).
//! - [`componentes`]: as peças do design system.
//! - [`estado`], [`acoes`], [`app`]: o estado num ponto só, as ações com o mapa de teclas, e a janela.
//! - [`telas`]: o que cada área desenha.
//! - [`galeria`]: `argos-app --galeria [componente]`.
//! - [`embed`]: Argos inside another window (the Hades panel), through the Hades-UI contract.

pub mod acoes;
pub mod app;
pub mod componentes;
pub mod embed;
pub mod estado;
pub mod fonte;
pub mod galeria;
pub mod modelo;
pub mod telas;
pub mod tema;
pub mod terminal;

#[cfg(test)]
mod testes;

pub use app::{Argos, abrir_janela};
pub use embed::EmbeddedArgos;

pub const NOME: &str = "Argos";
