//! As telas da área principal. Cada arquivo guarda o seu estado (dentro de [`crate::estado::EstadoDoApp`]) e
//! desenha a sua área. Divisão de trabalho: `canvas` (com nó, coluna e decisões) fica com um agente; `recrutar`,
//! `foco`, `adaptadores`, `vazio_erro`, `squads` e `historico` com outro.

pub mod adaptadores;
pub mod canvas;
pub mod foco;
pub mod historico;
pub mod recrutar;
pub mod squads;
pub mod vazio_erro;
