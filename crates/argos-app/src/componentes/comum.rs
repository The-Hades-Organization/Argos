//! Peças pequenas que os componentes dividem: estilo de texto, tecla, contador, colchetes de seleção e giro.

use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::components::Spinner;

use crate::tema::medidas::Estilo;
use crate::tema::{Tema, fonte, medida, movimento, tema, tipo};

/// Aplica um estilo de texto (família, tamanho, linha e peso).
pub trait ComEstilo: Styled + Sized {
    fn estilo(self, e: Estilo) -> Self {
        self.font_family(e.familia)
            .text_size(px(e.tamanho))
            .line_height(px(e.linha))
            .font_weight(FontWeight(e.peso))
    }

    /// Números alinhados em coluna (Geist Mono já é tabular).
    fn mono(self, tamanho: f32, linha: f32) -> Self {
        self.font_family(fonte::MONO)
            .text_size(px(tamanho))
            .line_height(px(linha))
            .font_weight(FontWeight(400.0))
    }

    fn peso(self, peso: f32) -> Self {
        self.font_weight(FontWeight(peso))
    }
}

impl<T: Styled> ComEstilo for T {}

/// What **Tab** reaches. gpui only gives the focus to an element that is a tab stop and also focusable.
pub trait KeyboardTarget {
    /// Takes the focus from **Tab**, never from the mouse: after a click the keyboard goes back to the root of the
    /// window ([`crate::app::Argos`] takes it when nobody has it), and the shortcuts go on.
    fn keyboard_target(self) -> Self;
}

impl KeyboardTarget for Stateful<Div> {
    fn keyboard_target(self) -> Self {
        self.focusable()
            .tab_stop(true)
            .on_any_mouse_down(|_, window, cx| {
                window.prevent_default();
                window.blur(cx);
            })
    }
}

/// Texto numa caixa com o estilo.
pub fn texto(e: Estilo, s: impl Into<SharedString>) -> Div {
    div().estilo(e).child(s.into())
}

/// Linha de flex com itens centralizados e um vão.
pub fn linha(vao: f32) -> Div {
    div().flex().flex_row().items_center().gap(px(vao))
}

/// Coluna de flex com um vão.
pub fn coluna(vao: f32) -> Div {
    div().flex().flex_col().gap(px(vao))
}

/// Tecla de atalho (`kbd` do bundle): mono 10/16 500, fio de 1 px. Dentro de botão, `cor` é a do rótulo.
#[derive(IntoElement)]
pub struct Tecla {
    teclas: SharedString,
    cor: Option<Hsla>,
}

impl Tecla {
    pub fn new(teclas: impl Into<SharedString>) -> Self {
        Self {
            teclas: teclas.into(),
            cor: None,
        }
    }

    /// Fio e texto na cor dada (`border-color: currentColor` dentro do botão).
    pub fn cor(mut self, cor: Hsla) -> Self {
        self.cor = Some(cor);
        self
    }
}

impl RenderOnce for Tecla {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let (fio, texto) = match self.cor {
            Some(c) => (c, c),
            None => (t.border, t.text_muted),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(16.0))
            .px(px(4.0))
            .border_1()
            .border_color(fio)
            .text_color(texto)
            .font_family(fonte::MONO)
            .text_size(px(10.0))
            .line_height(px(14.0))
            .font_weight(FontWeight(500.0))
            .child(self.teclas)
    }
}

/// Teclas lado a lado com o texto do que fazem ("Ctrl Enter envia").
pub fn dica_de_teclas(itens: &[(&[&str], &str)], t: &Tema) -> Div {
    let mut d = linha(4.0)
        .flex_wrap()
        .estilo(tipo::CAPTION)
        .peso(400.0)
        .text_color(t.text_muted);
    for (i, (teclas, faz)) in itens.iter().enumerate() {
        if i > 0 {
            d = d.child(div().w(px(6.0)));
        }
        for k in teclas.iter() {
            d = d.child(Tecla::new(SharedString::from((*k).to_owned())));
        }
        d = d.child(SharedString::from((*faz).to_owned()));
    }
    d
}

/// Contador de quem espera você: a única pílula redonda (fora o ponto de estado).
#[derive(IntoElement)]
pub struct Contador {
    n: u32,
}

impl Contador {
    pub fn new(n: u32) -> Self {
        Self { n }
    }
}

impl RenderOnce for Contador {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(18.0))
            .min_w(px(18.0))
            .px(px(6.0))
            .rounded_full()
            .bg(t.agent_waiting)
            .text_color(t.on_agent_waiting)
            .mono(11.0, 18.0)
            .peso(600.0)
            .child(self.n.to_string())
    }
}

/// Colchetes de canto da seleção (12 × 2 px em `select-mark`, 7 px para fora). Vai como filho de uma peça
/// `relative`; não recebe clique.
pub fn colchetes(t: &Tema) -> AnyElement {
    let (b, e, f) = (
        medida::COLCHETE_BRACO,
        medida::COLCHETE_TRACO,
        medida::COLCHETE_FORA,
    );
    let c = t.select_mark;
    let barra = |w: f32, h: f32| div().absolute().w(px(w)).h(px(h)).bg(c);
    div()
        .absolute()
        .top(px(-f))
        .left(px(-f))
        .right(px(-f))
        .bottom(px(-f))
        .child(barra(b, e).top_0().left_0())
        .child(barra(e, b).top_0().left_0())
        .child(barra(b, e).top_0().right_0())
        .child(barra(e, b).top_0().right_0())
        .child(barra(b, e).bottom_0().left_0())
        .child(barra(e, b).bottom_0().left_0())
        .child(barra(b, e).bottom_0().right_0())
        .child(barra(e, b).bottom_0().right_0())
        .into_any_element()
}

/// Spinner of the Hades-UI in the given size and colour. With motion off it is a still dot: the text beside it says
/// what is being waited for.
pub fn giro(id: impl Into<gpui::ElementId>, tamanho: f32, cor: Hsla) -> AnyElement {
    if !movimento::on() {
        let side = (tamanho / 3.0).max(4.0);
        return div()
            .size(px(tamanho))
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(side)).rounded_full().bg(cor))
            .into_any_element();
    }
    Spinner::new(id).size(tamanho).color(cor).into_any_element()
}

/// Fio horizontal de 1 px na cor dada.
pub fn fio(cor: Hsla) -> Div {
    div().h(px(1.0)).w_full().flex_none().bg(cor)
}
