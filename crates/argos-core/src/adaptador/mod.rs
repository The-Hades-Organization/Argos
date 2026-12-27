//! Contrato de adaptador: um arquivo TOML versionado por tipo de agente, com oito partes (Identidade, Iniciar, Mandar
//! prompt, Comandos, Ler estado, Responder, Custo e contexto e, opcional, Trocar modelo). Nenhum `if claude` no
//! código: o que é próprio de um agente mora no arquivo dele.
//!
//! - [`carregar`] / [`carregar_arquivo`]: carga estrita, erro com linha e coluna ([`ErroCarga`]).
//! - [`Registro`]: de fábrica ([`FABRICA`], embutidos) + pasta do dono, recarga com [`Diferenca`].
//! - [`disponibilidade`]: o programa está no PATH?
//! - [`montar_processo`]: o que o supervisor abre no PTY.
//! - [`comandos_do_projeto`] e [`completar`]: a lista de `/` do prompt.

mod carga;
mod comandos;
mod contrato;
mod iniciar;
pub mod molde;
mod registro;
mod texts;

pub use carga::{
    ErroCarga, Trecho, carregar, carregar_arquivo, erro_em, linha_coluna, posicao, toml_estrito,
};
pub use comandos::{
    ComandoInvalido, ComandoProjeto, GrupoComando, ListaComandosProjeto, Sugestao,
    comandos_do_projeto, completar,
};
pub use contrato::*;
pub use iniciar::{ProcessoAgente, montar_processo, novo_id_sessao, valores_base};
pub use molde::{Molde, Padrao, Teclas};
pub use registro::{
    Diferenca, Disponibilidade, EntradaRegistro, FABRICA, Origem, Recarga, Registro, diferenca,
    disponibilidade,
};
pub use texts::description;
