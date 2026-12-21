//! Núcleo do Argos, sem interface: contrato de adaptador, estado do agente, responder, canvas, squads, protocolo do
//! supervisor e caminhos. Sem gpui e sem PTY (o PTY é do supervisor).
//!
//! Tempo sempre injetado (`agora_ms`): quem chama lê de `hades_core::clock::now_ms`, que respeita `HADES_NOW`.

pub mod adaptador;
pub mod caminhos;
pub mod canvas;
pub mod estado;
pub mod proposta;
pub mod responder;
pub mod squad;
