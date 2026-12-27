//! Chip: pílula monoespaçada para identificador dentro do texto e para o tipo de agente.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::comum::{ComEstilo, KeyboardTarget};
use crate::tema::{tema, tipo};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TipoDeChip {
    /// Identificador (crate, arquivo, campo, worktree): texto em `text`.
    Identificador,
    /// Tipo de agente: texto em `text-muted`. Nada de cor por tipo.
    TipoDeAgente,
}

#[derive(IntoElement)]
pub struct Chip {
    texto: SharedString,
    tipo: TipoDeChip,
    clicavel: Option<(ElementId, AoClicar)>,
    foco: bool,
}

impl Chip {
    pub fn id(texto: impl Into<SharedString>) -> Self {
        Self {
            texto: texto.into(),
            tipo: TipoDeChip::Identificador,
            clicavel: None,
            foco: false,
        }
    }

    pub fn tipo(texto: impl Into<SharedString>) -> Self {
        Self {
            tipo: TipoDeChip::TipoDeAgente,
            ..Self::id(texto)
        }
    }

    /// Chip que abre o arquivo ou filtra pelo tipo: hover escurece o fio, foco com o anel, mesmo tamanho.
    pub fn ao_clicar(
        mut self,
        id: impl Into<ElementId>,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clicavel = Some((id.into(), Rc::new(f)));
        self
    }

    /// Mostra o anel de foco (galeria).
    pub fn foco(mut self, foco: bool) -> Self {
        self.foco = foco;
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let cor = match self.tipo {
            TipoDeChip::Identificador => t.text,
            TipoDeChip::TipoDeAgente => t.text_muted,
        };
        let mut base = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .h(px(20.0))
            .px(px(6.0))
            .border_1()
            .border_color(t.border)
            .text_color(cor)
            .estilo(tipo::MONO_SMALL)
            .peso(500.0)
            .whitespace_nowrap();
        if self.foco {
            base = base.shadow(t.anel_de_foco());
        }
        let base = base.child(self.texto.clone());
        match self.clicavel {
            Some((id, f)) => {
                let anel = t.anel_de_foco();
                let hover = t.border_hover;
                base.id(id)
                    .role(Role::Link)
                    .aria_label(self.texto)
                    .cursor_pointer()
                    .keyboard_target()
                    .hover(move |s| s.border_color(hover))
                    .focus_visible(move |s| s.shadow(anel.clone()))
                    .on_click(move |e, w, cx| f(e, w, cx))
                    .into_any_element()
            }
            None => base.into_any_element(),
        }
    }
}
