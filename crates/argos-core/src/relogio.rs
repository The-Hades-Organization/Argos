//! Relógio injetado. A regra recebe o instante por parâmetro; quem chama o obtém de um `Relogio`.

use std::cell::Cell;

use hades_core::Env;
use hades_core::clock::{ClockError, now_ms};

/// Fonte de "agora", em milissegundos desde a época (UTC).
pub trait Relogio {
    fn agora_ms(&self) -> Result<i64, ClockError>;
}

/// O relógio do `hades-core`: `HADES_NOW` quando definido, senão o do sistema.
#[derive(Clone, Debug)]
pub struct RelogioDoHades {
    env: Env,
}

impl RelogioDoHades {
    pub fn new(env: Env) -> Self {
        Self { env }
    }

    pub fn do_processo() -> Self {
        Self::new(Env::from_process())
    }
}

impl Relogio for RelogioDoHades {
    fn agora_ms(&self) -> Result<i64, ClockError> {
        now_ms(&self.env)
    }
}

/// Relógio que só anda quando mandado; para os testes de quem usa o núcleo.
#[derive(Debug)]
pub struct RelogioManual {
    agora_ms: Cell<i64>,
}

impl RelogioManual {
    pub fn new(agora_ms: i64) -> Self {
        Self {
            agora_ms: Cell::new(agora_ms),
        }
    }

    pub fn avancar_ms(&self, ms: i64) {
        self.agora_ms.set(self.agora_ms.get() + ms);
    }
}

impl Relogio for RelogioManual {
    fn agora_ms(&self) -> Result<i64, ClockError> {
        Ok(self.agora_ms.get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relogio_do_hades_obedece_hades_now() {
        let r = RelogioDoHades::new(Env::empty().with("HADES_NOW", "2026-11-20T12:00:00Z"));
        assert_eq!(r.agora_ms().unwrap(), 1_795_176_000_000);
    }

    #[test]
    fn hades_now_invalido_e_erro() {
        let r = RelogioDoHades::new(Env::empty().with("HADES_NOW", "ontem"));
        assert!(r.agora_ms().is_err());
    }

    #[test]
    fn relogio_manual_so_anda_quando_mandado() {
        let r = RelogioManual::new(1_000);
        assert_eq!(r.agora_ms().unwrap(), 1_000);
        r.avancar_ms(250);
        assert_eq!(r.agora_ms().unwrap(), 1_250);
    }
}
