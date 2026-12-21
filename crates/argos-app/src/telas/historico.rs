//! Histórico: agentes encerrados e convocações. Esqueleto.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::Argos;
use crate::componentes::Vazio;
use crate::estado::EstadoDoApp;
use crate::modelo::VazioVm;

#[derive(Clone, Debug, Default)]
pub struct EstadoDoHistorico {
    pub itens: Vec<String>,
}

pub fn render(_: &EstadoDoApp, _: &mut Window, _: &mut Context<Argos>) -> AnyElement {
    div()
        .p(px(24.0))
        .w(px(480.0))
        .child(Vazio::new(
            "historico-vazio",
            &VazioVm::Lista {
                titulo: "Nada no histórico ainda".into(),
                texto: "Agentes encerrados e squads convocados aparecem aqui.".into(),
                acao: None,
            },
        ))
        .into_any_element()
}
