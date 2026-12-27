//! Barra de estado: 26 px no pé da janela, em números mono; supervisor, contagem, custo do dia e hora.

use argos_core::tr;
use argos_core::trf;
use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};

use super::comum::{ComEstilo, linha};
use super::estado_do_agente::triangulo;
use crate::modelo::{BarraDeEstadoVm, Supervisor};
use crate::tema::{fonte, medida, tema, tipo};

#[derive(IntoElement)]
pub struct BarraDeEstado {
    vm: BarraDeEstadoVm,
}

impl BarraDeEstado {
    pub fn new(vm: &BarraDeEstadoVm) -> Self {
        Self { vm: vm.clone() }
    }
}

impl RenderOnce for BarraDeEstado {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let mut b = linha(16.0)
            .flex_none()
            .w_full()
            .h(px(medida::BARRA_DE_ESTADO))
            .px(px(12.0))
            .bg(t.surface)
            .border_t_1()
            .border_color(t.border)
            .estilo(tipo::CAPTION)
            .peso(400.0)
            .text_color(t.text_muted)
            .whitespace_nowrap()
            .overflow_hidden();
        let mono = |s: String| div().font_family(fonte::MONO).child(SharedString::from(s));
        match &vm.supervisor {
            Supervisor::Ligado => {
                b = b
                    .child(
                        linha(6.0)
                            .child(div().size(px(6.0)).rounded_full().bg(t.success))
                            .child(tr("Supervisor on", "Supervisor ligado")),
                    )
                    .child(mono(vm.contagem()))
                    .child(div().flex_1());
                let custo = mono(vm.custo());
                b = b.child(if vm.custo_alto() {
                    custo.text_color(t.warn)
                } else {
                    custo
                });
            }
            Supervisor::Desligado { estado_de } => {
                b = b
                    .child(
                        linha(6.0)
                            .text_color(t.danger)
                            .peso(600.0)
                            .child(triangulo(t.danger))
                            .child(tr(
                                "Supervisor off · reconnecting",
                                "Supervisor desligado · reconectando",
                            )),
                    )
                    .child(mono(trf!(
                        "state from {estado_de}",
                        "estado de {estado_de}"
                    )))
                    .child(div().flex_1());
            }
        }
        b.child(mono(vm.hora.clone()))
    }
}
