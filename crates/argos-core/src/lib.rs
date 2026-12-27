//! Núcleo do Argos, sem interface: contrato de adaptador, estado do agente, responder, canvas, squads, protocolo do
//! supervisor e caminhos. Sem gpui e sem PTY (o PTY é do supervisor).
//!
//! Tempo sempre injetado (`agora_ms`): quem chama lê de `hades_core::clock::now_ms`, que respeita `HADES_NOW`.

pub mod adaptador;
pub mod caminhos;
pub mod canvas;
pub mod diario;
pub mod estado;
pub mod lang;
pub mod preferences;
pub mod proposta;
pub mod protocolo;
pub mod responder;
pub mod squad;

pub use hades_core::Env;
pub use lang::{decimal, tr};

/// Agora, em ms desde a época, pelo relógio do Hades-Core (`HADES_NOW` fixa o instante nos testes).
pub fn agora_ms(env: &Env) -> Result<i64, hades_core::clock::ClockError> {
    hades_core::clock::now_ms(env)
}

#[cfg(test)]
mod tests {
    #[test]
    fn relogio_injetavel() {
        let env = super::Env::empty().with("HADES_NOW", "2026-12-21T10:00:00Z");
        assert_eq!(super::agora_ms(&env), Ok(1_797_847_200_000));
    }
}
