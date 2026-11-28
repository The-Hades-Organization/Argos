//! Regra de negócio do Argos, sem interface: estados do agente, pendências, canvas e contratos em disco do Hades-Core.
//!
//! Os nomes seguem o vocabulário de `docs/proposta/conceitos.md`. Tudo que decide é função pura sobre dados e um
//! instante recebido por parâmetro; disco e relógio ficam nas bordas (`armazem`, `hades`, `relogio`).

pub mod adapter;
pub mod armazem;
pub mod canvas;
pub mod estado;
pub mod hades;
pub mod maquina;
pub mod pendencia;
pub mod relogio;
