//! Cliente do supervisor do Argos (`argos serve`), sem gpui: o app e a CLI falam com o supervisor por aqui.
//!
//! - [`vida`]: o supervisor está vivo? (pidfile com lock: "não responde" é diferente de "morreu").
//! - [`subir`]: sobe o supervisor quando não há um vivo.
//! - [`Conexao`]: conexão síncrona, um pedido por vez (a CLI usa).
//! - [`Cliente`]: conexão em segundo plano para o app (threads e canais): reconecta a cada 5 s, sobe o supervisor
//!   quando ele morre, reenvia as assinaturas e os tamanhos, e entrega tudo como [`EventoCliente`].
//! - [`BRIEF_COORDENADOR`]: o brief de sistema do coordenador.

mod brief;
mod cliente;
mod conexao;
mod vida;

pub use brief::{BRIEF_COORDENADOR, ENV_PAPEL, ENV_SESSAO, PAPEL_COORDENADOR, prompt_coordenador};
pub use cliente::{Cliente, EventoCliente, OpcoesCliente};
pub use conexao::{Conexao, ErroCliente};
pub use vida::{ENV_BIN, Vida, ler_pid, programa_argos, subir, vida};
