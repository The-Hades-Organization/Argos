//! Trilho: barra de 56 px à esquerda, escura nos dois temas, com a marca e os destinos em ícone.

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::tooltip::Tooltip;
use hades_ui::{Icon, IconName};

use super::botao::Forcado;
use super::comum::{ComEstilo, KeyboardTarget};
use crate::tema::{medida, tema};

/// Destinos do trilho. Configuração fica no pé.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Destino {
    Canvas,
    Squads,
    Historico,
    Adaptadores,
    Configuracao,
}

impl Destino {
    pub const TODOS: [Destino; 5] = [
        Destino::Canvas,
        Destino::Squads,
        Destino::Historico,
        Destino::Adaptadores,
        Destino::Configuracao,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Destino::Canvas => "Canvas",
            Destino::Squads => "Squads",
            Destino::Historico => tr("History", "Histórico"),
            Destino::Adaptadores => tr("Adapters", "Adaptadores"),
            Destino::Configuracao => tr("Settings", "Configuração"),
        }
    }

    pub fn icone(self) -> IconName {
        match self {
            Destino::Canvas => IconName::LayoutDashboard,
            Destino::Squads => IconName::Users,
            Destino::Historico => IconName::History,
            Destino::Adaptadores => IconName::Plug,
            Destino::Configuracao => IconName::SlidersHorizontal,
        }
    }
}

type AoIr = Rc<dyn Fn(Destino, &ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Trilho {
    atual: Destino,
    esperando: u32,
    ao_ir: Option<AoIr>,
    forcado: Vec<(Destino, Forcado)>,
    /// Button to collapse/show the coordinator's column (`[`): whether it is collapsed, and what to do.
    coluna: Option<(bool, AoClicar)>,
}

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

impl Trilho {
    pub fn new(atual: Destino, esperando: u32) -> Self {
        Self {
            atual,
            esperando,
            ao_ir: None,
            forcado: Vec::new(),
            coluna: None,
        }
    }

    pub fn ao_ir(
        mut self,
        f: impl Fn(Destino, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_ir = Some(Rc::new(f));
        self
    }

    /// Button of the coordinator's column, at the foot, above Settings.
    pub fn coluna(
        mut self,
        recolhida: bool,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.coluna = Some((recolhida, Rc::new(f)));
        self
    }

    /// Estado forçado de um destino (galeria).
    pub fn forcado(mut self, d: Destino, f: Forcado) -> Self {
        self.forcado.push((d, f));
        self
    }
}

impl RenderOnce for Trilho {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let botao = |d: Destino| {
            let atual = d == self.atual;
            let forcado = self.forcado.iter().find(|(x, _)| *x == d).map(|(_, f)| *f);
            let fundo_hover = t.on_rail.opacity(0.08);
            let mut b = div()
                .id(d.nome())
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .size(px(medida::BOTAO_TRILHO))
                .text_color(t.on_rail)
                .role(Role::Tab)
                .aria_label(if d == Destino::Canvas && self.esperando > 0 {
                    trf!(
                        "{}, {} waiting for you",
                        "{}, {} esperando você",
                        d.nome(),
                        self.esperando
                    )
                } else {
                    d.nome().to_owned()
                })
                .cursor_pointer()
                .keyboard_target()
                .child(
                    div()
                        .opacity(if atual || forcado == Some(Forcado::Hover) {
                            1.0
                        } else {
                            0.72
                        })
                        .child(Icon::new(d.icone()).size(px(16.0)).color(t.on_rail)),
                )
                .hover(move |s| s.bg(fundo_hover))
                .tooltip(move |w, cx| Tooltip::new(d.nome()).build(w, cx));
            if atual {
                b = b.bg(t.on_rail.opacity(0.12));
            } else if forcado == Some(Forcado::Hover) {
                b = b.bg(fundo_hover);
            }
            let anel = t.anel_de_foco_sobre(t.rail);
            b = b.focus_visible(move |s| s.shadow(anel.clone()));
            if forcado == Some(Forcado::Foco) {
                b = b.shadow(t.anel_de_foco_sobre(t.rail));
            }
            if d == Destino::Canvas && self.esperando > 0 {
                b = b.child(
                    div()
                        .absolute()
                        .top(px(3.0))
                        .right(px(2.0))
                        .min_w(px(15.0))
                        .h(px(15.0))
                        .px(px(3.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(t.agent_waiting)
                        .text_color(t.on_agent_waiting)
                        .mono(10.0, 15.0)
                        .peso(600.0)
                        .child(self.esperando.to_string()),
                );
            }
            if let Some(f) = self.ao_ir.clone() {
                b = b.on_click(move |e, w, cx| f(d, e, w, cx));
            }
            b
        };
        let mut c = div()
            .id("trilho")
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .py(px(12.0))
            .w(px(medida::TRILHO))
            .h_full()
            .flex_none()
            .bg(t.rail)
            .border_r_1()
            .border_color(t.border)
            .role(Role::TabList)
            .aria_label(tr("Destinations", "Destinos"))
            .child(
                div()
                    .mb(px(14.0))
                    .size(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(Icon::new(IconName::Argos).size(px(20.0)).color(t.on_rail)),
            );
        for d in [
            Destino::Canvas,
            Destino::Squads,
            Destino::Historico,
            Destino::Adaptadores,
        ] {
            c = c.child(botao(d));
        }
        c = c.child(div().flex_1());
        if let Some((recolhida, f)) = self.coluna.clone() {
            let nome = if recolhida {
                tr(
                    "Show the coordinator's column ([)",
                    "Mostrar a coluna do coordenador ([)",
                )
            } else {
                tr(
                    "Collapse the coordinator's column ([)",
                    "Recolher a coluna do coordenador ([)",
                )
            };
            let fundo_hover = t.on_rail.opacity(0.08);
            let anel = t.anel_de_foco_sobre(t.rail);
            c = c.child(
                div()
                    .id("trilho-coluna")
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(medida::BOTAO_TRILHO))
                    .cursor_pointer()
                    .tab_stop(true)
                    .role(Role::Button)
                    .aria_label(nome)
                    .aria_keyshortcuts("[")
                    .hover(move |s| s.bg(fundo_hover))
                    .focus_visible(move |s| s.shadow(anel.clone()))
                    .tooltip(move |w, cx| Tooltip::new(nome).build(w, cx))
                    .child(
                        div().opacity(0.72).child(
                            Icon::new(if recolhida {
                                IconName::PanelLeftOpen
                            } else {
                                IconName::PanelLeftClose
                            })
                            .size(px(16.0))
                            .color(t.on_rail),
                        ),
                    )
                    .on_click(move |e, w, cx| f(e, w, cx)),
            );
        }
        c.child(botao(Destino::Configuracao))
    }
}
