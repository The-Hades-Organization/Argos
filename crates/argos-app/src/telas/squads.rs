//! Squads: a paleta e as plantas. Esqueleto.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::Argos;
use crate::componentes::PaletaDeSquads;
use crate::estado::EstadoDoApp;
use crate::modelo::PaletaDeSquadsVm;

#[derive(Clone, Debug, Default)]
pub struct EstadoDosSquads {
    pub paleta: PaletaDeSquadsVm,
}

pub fn render(estado: &EstadoDoApp, _: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let eu = cx.entity().downgrade();
    div()
        .p(px(24.0))
        .child(
            PaletaDeSquads::new(&estado.squads.paleta).ao_escolher(move |i, _, _, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |a: &mut Argos, cx| {
                        a.estado.squads.paleta.selecionado = Some(i);
                        cx.notify();
                    });
                }
            }),
        )
        .into_any_element()
}
