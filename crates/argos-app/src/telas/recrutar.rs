//! Lançador de recrutar (`R`), na camada flutuante sobre a área. Esqueleto.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::Argos;
use crate::componentes::comum::{ComEstilo, coluna};
use crate::estado::EstadoDoApp;
use crate::tema::{fonte, tema, tipo};

#[derive(Clone, Debug, Default)]
pub struct EstadoDoRecrutar {
    pub aberto: bool,
}

/// O que vai na camada flutuante, se houver.
pub fn render(estado: &EstadoDoApp, _: &mut Window, cx: &mut Context<Argos>) -> Option<AnyElement> {
    if !estado.recrutar.aberto {
        return None;
    }
    let t = tema(cx);
    Some(
        div()
            .absolute()
            .top(px(48.0))
            .left(px(24.0))
            .child(
                coluna(8.0)
                    .w(px(440.0))
                    .p(px(16.0))
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border)
                    .shadow(t.elev_float())
                    .child(
                        div()
                            .font_family(fonte::DISPLAY)
                            .text_size(px(15.0))
                            .text_color(t.text)
                            .child("Recrutar"),
                    )
                    .child(
                        div()
                            .estilo(tipo::SMALL)
                            .text_color(t.text_muted)
                            .child("Esc fecha."),
                    ),
            )
            .into_any_element(),
    )
}
