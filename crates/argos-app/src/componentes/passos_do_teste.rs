//! Passos do teste: os cinco passos do teste de um adaptador, com o resultado no topo.

use argos_core::tr;
use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};
use hades_ui::{Icon, IconName};

use super::comum::{ComEstilo, coluna, giro, linha};
use crate::modelo::{EstadoDoPasso, PassosDoTesteVm, ResultadoDoTeste};
use crate::tema::{fonte, tema, tipo};

#[derive(IntoElement)]
pub struct PassosDoTeste {
    vm: PassosDoTesteVm,
}

impl PassosDoTeste {
    pub fn new(vm: &PassosDoTesteVm) -> Self {
        Self { vm: vm.clone() }
    }
}

impl RenderOnce for PassosDoTeste {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let mut c = coluna(0.0)
            .w_full()
            .px(px(14.0))
            .py(px(10.0))
            .gap(px(2.0))
            .bg(t.surface)
            .border_1()
            .border_color(t.border);
        if let Some(r) = &self.vm.resultado {
            let (cor, icone, titulo, medida) = match r {
                ResultadoDoTeste::Passou { titulo, medida } => {
                    (t.success, IconName::Check, titulo, medida)
                }
                ResultadoDoTeste::Falhou { titulo, medida } => {
                    (t.danger, IconName::CircleX, titulo, medida)
                }
            };
            let cor_titulo = if matches!(r, ResultadoDoTeste::Passou { .. }) {
                t.text
            } else {
                t.danger
            };
            c = c.child(
                linha(6.0)
                    .h(px(24.0))
                    .child(Icon::new(icone).size(px(14.0)).color(cor))
                    .child(
                        div()
                            .estilo(tipo::LABEL)
                            .text_color(cor_titulo)
                            .child(SharedString::from(titulo.clone())),
                    )
                    .child(
                        div()
                            .font_family(fonte::MONO)
                            .text_size(px(11.0))
                            .text_color(t.text_muted)
                            .child(SharedString::from(medida.clone())),
                    ),
            );
        }
        for (i, p) in self.vm.passos.iter().enumerate() {
            let (icone, cor_t, peso, tempo, sufixo) = match &p.estado {
                EstadoDoPasso::Feito { tempo } => (
                    Icon::new(IconName::Check)
                        .size(px(14.0))
                        .color(t.success)
                        .into_any_element(),
                    t.text,
                    400.0,
                    tempo.clone(),
                    None,
                ),
                EstadoDoPasso::Rodando { tempo } => (
                    giro(("passo", i), 14.0, t.text),
                    t.text,
                    600.0,
                    Some(tempo.clone()),
                    None,
                ),
                EstadoDoPasso::Falhou { tempo, .. } => (
                    Icon::new(IconName::CircleX)
                        .size(px(14.0))
                        .color(t.danger)
                        .into_any_element(),
                    t.danger,
                    600.0,
                    tempo.clone(),
                    None,
                ),
                EstadoDoPasso::AEspera => (
                    Icon::new(IconName::CircleDashed)
                        .size(px(14.0))
                        .color(t.text_disabled)
                        .into_any_element(),
                    t.text_muted,
                    400.0,
                    None,
                    None,
                ),
                EstadoDoPasso::NaoTestado => (
                    Icon::new(IconName::CircleDashed)
                        .size(px(14.0))
                        .color(t.text_disabled)
                        .into_any_element(),
                    t.text_muted,
                    400.0,
                    None,
                    Some(tr(" · not tested", " · não testado")),
                ),
            };
            let mut l = linha(8.0)
                .h(px(27.0))
                .child(div().w(px(14.0)).flex_none().child(icone))
                .child(
                    div()
                        .flex_1()
                        .estilo(tipo::SMALL)
                        .peso(peso)
                        .text_color(cor_t)
                        .child(SharedString::from(format!(
                            "{}{}",
                            p.texto,
                            sufixo.unwrap_or("")
                        ))),
                );
            if let Some(tm) = tempo {
                l = l.child(
                    div()
                        .font_family(fonte::MONO)
                        .text_size(px(11.0))
                        .text_color(t.text_muted)
                        .child(SharedString::from(tm)),
                );
            }
            c = c.child(l);
            if let EstadoDoPasso::Falhou {
                motivo,
                ultimas_linhas,
                ..
            } = &p.estado
            {
                let mut bloco = coluna(0.0)
                    .mt(px(8.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .bg(t.term_bg)
                    .font_family(fonte::MONO)
                    .text_size(px(12.0))
                    .line_height(px(17.0))
                    .text_color(t.term_fg);
                for (j, u) in ultimas_linhas.iter().enumerate() {
                    let d = div().child(SharedString::from(u.clone()));
                    bloco = bloco.child(if j == 0 {
                        d.text_color(t.term_muted)
                    } else {
                        d
                    });
                }
                c = c.child(
                    coluna(0.0)
                        .pl(px(22.0))
                        .pb(px(8.0))
                        .child(
                            div()
                                .estilo(tipo::SMALL)
                                .text_color(t.text)
                                .child(SharedString::from(motivo.clone())),
                        )
                        .child(bloco),
                );
            }
        }
        c
    }
}
