//! Seção do contrato: uma das oito partes do adaptador, com quando vale e o que muda se faltar.

use argos_core::tr;
use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};
use hades_ui::{Icon, IconName};

use super::comum::{ComEstilo, coluna, linha};
use crate::modelo::SecaoDoContratoVm;
use crate::tema::{fonte, tema, tipo};

#[derive(IntoElement)]
pub struct SecaoDoContrato {
    vm: SecaoDoContratoVm,
}

impl SecaoDoContrato {
    pub fn new(vm: &SecaoDoContratoVm) -> Self {
        Self { vm: vm.clone() }
    }
}

impl RenderOnce for SecaoDoContrato {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let mut titulo = linha(8.0).child(
            div()
                .estilo(tipo::LABEL)
                .text_color(t.text)
                .child(vm.parte.titulo()),
        );
        if vm.mudou {
            titulo = titulo.child(div().size(px(6.0)).rounded_full().bg(t.info));
        }
        if vm.parte.opcional() {
            titulo = titulo.child(
                div()
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.text_muted)
                    .child(tr("optional", "opcional")),
            );
        }
        titulo = titulo.child(div().flex_1());
        titulo = match &vm.aplicado {
            Some(a) => titulo.child(
                linha(4.0)
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.info)
                    .child(Icon::new(IconName::Check).size(px(12.0)).color(t.info))
                    .child(SharedString::from(a.clone())),
            ),
            None => titulo.child(
                div()
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.text_muted)
                    .child(vm.parte.quando_vale().texto()),
            ),
        };
        let mut c = coluna(0.0)
            .w_full()
            .px(px(16.0))
            .py(px(12.0))
            .gap(px(4.0))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .child(titulo);
        if vm.ausente {
            return c.child(
                div()
                    .flex()
                    .flex_wrap()
                    .estilo(tipo::SMALL)
                    .line_height(px(17.0))
                    .text_color(t.text_muted)
                    .child(
                        div()
                            .peso(600.0)
                            .text_color(t.text)
                            .child(tr("Not declared.\u{a0}", "Não declarada.\u{a0}")),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .max_w_full()
                            .child(vm.parte.consequencia_se_ausente()),
                    ),
            );
        }
        if let Some(e) = &vm.erro {
            c = c.child(
                linha(6.0)
                    .items_start()
                    .font_family(fonte::MONO)
                    .text_size(px(12.0))
                    .line_height(px(17.0))
                    .text_color(t.danger)
                    .child(
                        div().pt(px(2.0)).child(
                            Icon::new(IconName::TriangleAlert)
                                .size(px(14.0))
                                .color(t.danger),
                        ),
                    )
                    .child(SharedString::from(e.clone())),
            );
        }
        for l in &vm.linhas {
            let cor = if l.invalido { t.danger } else { t.text };
            let mut v = coluna(0.0).flex_1().min_w_0();
            let mut texto = div()
                .text_color(cor)
                .child(SharedString::from(l.valor.clone()));
            texto = if l.mono {
                texto
                    .font_family(fonte::MONO)
                    .text_size(px(12.0))
                    .line_height(px(17.0))
            } else {
                texto.estilo(tipo::SMALL).line_height(px(17.0))
            };
            v = v.child(texto);
            if let Some(f) = &l.fonte {
                v = v.child(
                    div()
                        .estilo(tipo::CAPTION)
                        .peso(400.0)
                        .text_color(t.text_muted)
                        .child(SharedString::from(f.clone())),
                );
            }
            c = c.child(
                linha(0.0)
                    .items_start()
                    .py(px(4.0))
                    .child(
                        div()
                            .w(px(144.0))
                            .flex_none()
                            .estilo(tipo::SMALL)
                            .line_height(px(17.0))
                            .text_color(t.text_muted)
                            .child(SharedString::from(l.rotulo.clone())),
                    )
                    .child(v),
            );
        }
        c
    }
}
