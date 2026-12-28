//! Campo: resposta de uma linha ou pedido de várias, sempre com o ícone do que faz. E o [`CampoDePrompt`], o campo
//! de prompt do Argos: `Enter` quebra linha, `Ctrl+Enter` envia, `Esc` fecha (no pedido ao time, `Enter` envia e
//! `Shift+Enter` quebra linha: [`CampoDePrompt::com_enter_que_envia`]).

use argos_core::tr;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render, RenderOnce, SharedString,
    Styled, Window, div, px,
};
use gpui_component::Sizable;
use gpui_component::input::{
    Enter, Escape, IndentInline, Input, InputEvent, InputState, MoveDown, MoveUp, Textarea,
    TextareaState,
};
use hades_ui::{Icon, IconName};

use super::botao::Forcado;
use super::comum::{ComEstilo, coluna, dica_de_teclas};
use crate::tema::{Tema, medida, tema, tipo};

/// A entrada de texto que o campo envolve.
#[derive(Clone)]
pub enum Entrada {
    /// Uma linha: na resposta livre, `Enter` envia (quem escuta é o chamador, pelo `InputEvent::PressEnter`).
    Linha(Entity<InputState>),
    /// Várias linhas sem as teclas do prompt.
    Varias(Entity<TextareaState>),
    /// Campo de prompt (pedido ao time, lançador): `Enter` quebra linha, `Ctrl+Enter` envia.
    Prompt(Entity<CampoDePrompt>),
}

impl Entrada {
    fn foco(&self, cx: &App) -> FocusHandle {
        match self {
            Entrada::Linha(e) => e.read(cx).focus_handle(cx),
            Entrada::Varias(e) => e.read(cx).focus_handle(cx),
            Entrada::Prompt(e) => e.read(cx).focus_handle(cx),
        }
    }
}

/// Moldura do campo: fundo `fill-1`, fio `border`, ícone à esquerda, erro embaixo.
#[derive(IntoElement)]
pub struct Campo {
    entrada: Entrada,
    icone: Option<IconName>,
    nome_acessivel: SharedString,
    erro: Option<SharedString>,
    ajuda: Option<SharedString>,
    desativado: Option<SharedString>,
    forcado: Forcado,
    /// Fio `focus` de 1 px enquanto edita (campo do nó), em vez do anel.
    fio_de_edicao: bool,
}

impl Campo {
    pub fn new(entrada: Entrada, nome_acessivel: impl Into<SharedString>) -> Self {
        Self {
            entrada,
            icone: None,
            nome_acessivel: nome_acessivel.into(),
            erro: None,
            ajuda: None,
            desativado: None,
            forcado: Forcado::Nenhum,
            fio_de_edicao: false,
        }
    }

    pub fn icone(mut self, i: IconName) -> Self {
        self.icone = Some(i);
        self
    }

    /// Erro: fio `danger` e a mensagem embaixo, dizendo o que houve e o que fazer.
    pub fn erro(mut self, msg: impl Into<SharedString>) -> Self {
        self.erro = Some(msg.into());
        self
    }

    pub fn ajuda(mut self, msg: impl Into<SharedString>) -> Self {
        self.ajuda = Some(msg.into());
        self
    }

    /// Desativado com o motivo, que aparece embaixo.
    pub fn desativado(mut self, motivo: impl Into<SharedString>) -> Self {
        self.desativado = Some(motivo.into());
        self
    }

    pub fn forcado(mut self, f: Forcado) -> Self {
        self.forcado = f;
        self
    }

    pub fn fio_de_edicao(mut self) -> Self {
        self.fio_de_edicao = true;
        self
    }
}

impl RenderOnce for Campo {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let varias = !matches!(self.entrada, Entrada::Linha(_));
        let desativado = self.desativado.is_some();
        let focado = self.entrada.foco(cx).is_focused(window);
        let anel = self.forcado == Forcado::Foco
            || (focado && window.last_input_was_keyboard() && !self.fio_de_edicao);
        let fio = if desativado {
            t.divider
        } else if self.erro.is_some() {
            t.danger
        } else if self.fio_de_edicao && (focado || self.forcado == Forcado::Foco) {
            t.focus
        } else if self.forcado == Forcado::Hover {
            t.border_hover
        } else {
            t.border
        };
        let cor_icone = if desativado {
            t.text_disabled
        } else {
            t.text_muted
        };
        let entrada: AnyElement = match &self.entrada {
            Entrada::Linha(e) => Input::new(e)
                .appearance(false)
                .small()
                .disabled(desativado)
                .aria_label(self.nome_acessivel.clone())
                .into_any_element(),
            Entrada::Varias(e) => Textarea::new(e)
                .appearance(false)
                .small()
                .disabled(desativado)
                .aria_label(self.nome_acessivel.clone())
                .into_any_element(),
            Entrada::Prompt(e) => e.clone().into_any_element(),
        };
        let mut moldura = div()
            .flex()
            // O campo do gpui-component (tamanho pequeno) já traz 8 px dos lados e 2 px em cima e embaixo.
            .pl(px(9.0))
            .pr(px(1.0))
            .w_full()
            .border_1()
            .border_color(fio)
            .text_color(if desativado { t.text_disabled } else { t.text })
            .estilo(tipo::BODY);
        moldura = if varias {
            moldura.items_start().min_h(px(56.0)).py(px(6.0))
        } else {
            moldura.items_center().h(px(medida::CONTROLE_MD))
        };
        if !desativado {
            moldura = moldura.bg(t.fill_1);
            let hover = t.border_hover;
            if self.erro.is_none() && !self.fio_de_edicao {
                moldura = moldura.hover(move |s| s.border_color(hover));
            }
        }
        if anel {
            moldura = moldura.shadow(t.anel_de_foco());
        }
        if !desativado {
            // A click anywhere in the frame (icon and padding too) focuses the entry, not only on its line of text. It
            // stops here: an ancestor that tracks focus (the window's root) would take the focus back on the way up.
            let foco = self.entrada.foco(cx);
            moldura =
                moldura
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if !foco.is_focused(window) {
                            window.focus(&foco, cx);
                        }
                        cx.stop_propagation();
                    });
        }
        if let Some(i) = self.icone {
            let mut ic = div()
                .flex_none()
                .child(Icon::new(i).size(px(16.0)).color(cor_icone));
            if varias {
                ic = ic.mt(px(3.0));
            }
            moldura = moldura.child(ic);
        }
        moldura = moldura.child(div().flex_1().min_w_0().child(entrada));
        let mut c = coluna(4.0).w_full().child(moldura);
        let baixo = self
            .erro
            .map(|e| (e, t.danger))
            .or_else(|| self.desativado.map(|m| (m, t.text_muted)))
            .or_else(|| self.ajuda.map(|m| (m, t.text_muted)));
        if let Some((msg, cor)) = baixo {
            c = c.child(ajuda(msg, cor));
        }
        c
    }
}

fn ajuda(msg: SharedString, cor: Hsla) -> impl IntoElement {
    div().estilo(tipo::SMALL).text_color(cor).child(msg)
}

/// O que o campo de prompt pede a quem o usa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventoDoPrompt {
    /// `Ctrl+Enter` (ou `Enter`, com [`CampoDePrompt::com_enter_que_envia`]): o texto inteiro (o campo esvazia
    /// sozinho).
    Enviar(String),
    /// `Esc`: fechar sem enviar (o texto fica).
    Fechar,
    /// Texto mudou (para abrir a lista de comandos quando começa com `/`).
    Mudou(String),
    /// Com a lista de comandos aberta: `Enter` ou `Tab` completa o escolhido.
    Completar,
    /// Com a lista aberta: `↑` (-1) e `↓` (+1).
    Mover(i32),
}

/// Campo de prompt de várias linhas, igual em toda parte (lançador, nó, foco, pedido ao time). `Enter` quebra
/// linha, `Ctrl+Enter` envia, `Esc` fecha. Com a lista de comandos aberta, `Enter`/`Tab` completam e `↑ ↓`
/// escolhem; `Ctrl+Enter` envia como sempre.
pub struct CampoDePrompt {
    estado: Entity<TextareaState>,
    lista_aberta: bool,
    desativado: bool,
    nome_acessivel: SharedString,
    /// `Enter` envia e `Shift+Enter` quebra linha (o pedido ao time); `Ctrl+Enter` envia do mesmo jeito.
    enter_envia: bool,
}

impl EventEmitter<EventoDoPrompt> for CampoDePrompt {}

impl CampoDePrompt {
    /// `linhas_max` é a altura antes de rolar por dentro (quatro no nó).
    pub fn new(
        exemplo: impl Into<SharedString>,
        linhas_max: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let exemplo = exemplo.into();
        let nome_acessivel = exemplo.clone();
        let estado = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, linhas_max.max(1))
                .placeholder(exemplo)
        });
        cx.subscribe(&estado, |_, e, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                let texto = e.read(cx).value().to_string();
                cx.emit(EventoDoPrompt::Mudou(texto));
            }
        })
        .detach();
        Self {
            estado,
            lista_aberta: false,
            desativado: false,
            nome_acessivel,
            enter_envia: false,
        }
    }

    /// `Enter` sends and `Shift+Enter` breaks the line, as in a chat box; `Ctrl+Enter` still sends.
    pub fn com_enter_que_envia(mut self) -> Self {
        self.enter_envia = true;
        self
    }

    /// Desativa (coordenador com erro); o motivo fica com a moldura ([`Campo::desativado`]).
    pub fn definir_desativado(&mut self, d: bool, cx: &mut Context<Self>) {
        self.desativado = d;
        cx.notify();
    }

    pub fn estado(&self) -> &Entity<TextareaState> {
        &self.estado
    }

    pub fn texto(&self, cx: &App) -> String {
        self.estado.read(cx).value().to_string()
    }

    pub fn definir_texto(&mut self, texto: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.estado
            .update(cx, |e, cx| e.set_value(texto.to_owned(), window, cx));
    }

    /// The example, which is also the accessible name.
    pub fn set_placeholder(
        &mut self,
        text: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.nome_acessivel = text.into();
        self.estado
            .update(cx, |e, cx| e.set_placeholder(text, window, cx));
        cx.notify();
    }

    /// Quem mostra a lista de comandos avisa aqui, para `Enter` completar em vez de quebrar linha.
    pub fn definir_lista_aberta(&mut self, aberta: bool) {
        self.lista_aberta = aberta;
    }

    pub fn focar(&self, window: &mut Window, cx: &mut App) {
        self.estado.update(cx, |e, cx| e.focus(window, cx));
    }

    fn enviar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texto = self.texto(cx);
        if texto.trim().is_empty() {
            return;
        }
        self.estado.update(cx, |e, cx| e.set_value("", window, cx));
        cx.emit(EventoDoPrompt::Enviar(texto));
    }
}

impl Focusable for CampoDePrompt {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.estado.read(cx).focus_handle(cx)
    }
}

impl Render for CampoDePrompt {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .capture_action(cx_enter(_cx))
            .capture_action(_cx.listener(|this, _: &Escape, _, cx| {
                cx.stop_propagation();
                this.lista_aberta = false;
                cx.emit(EventoDoPrompt::Fechar);
            }))
            .capture_action(_cx.listener(|this, _: &MoveUp, _, cx| {
                if this.lista_aberta {
                    cx.stop_propagation();
                    cx.emit(EventoDoPrompt::Mover(-1));
                }
            }))
            .capture_action(_cx.listener(|this, _: &MoveDown, _, cx| {
                if this.lista_aberta {
                    cx.stop_propagation();
                    cx.emit(EventoDoPrompt::Mover(1));
                }
            }))
            .capture_action(_cx.listener(|this, _: &IndentInline, _, cx| {
                if this.lista_aberta {
                    cx.stop_propagation();
                    cx.emit(EventoDoPrompt::Completar);
                }
            }))
            .child(
                Textarea::new(&self.estado)
                    .appearance(false)
                    .small()
                    .disabled(self.desativado)
                    .aria_label(self.nome_acessivel.clone()),
            )
    }
}

fn cx_enter(cx: &mut Context<CampoDePrompt>) -> impl Fn(&Enter, &mut Window, &mut App) + 'static {
    cx.listener(|this, a: &Enter, window, cx| {
        if a.secondary {
            cx.stop_propagation();
            this.enviar(window, cx);
        } else if this.lista_aberta {
            cx.stop_propagation();
            cx.emit(EventoDoPrompt::Completar);
        } else if this.enter_envia && !a.shift {
            // Empty, it does nothing: no blank line and nothing sent.
            cx.stop_propagation();
            this.enviar(window, cx);
        }
        // Otherwise `Enter` goes on to the field and breaks the line.
    })
}

/// Dica de teclas do prompt: "Ctrl Enter envia · Esc fecha".
pub fn dica_do_prompt(t: &Tema) -> impl IntoElement {
    dica_de_teclas(
        &[
            (&["Ctrl", "Enter"], tr("sends ·", "envia ·")),
            (&["Esc"], tr("closes", "fecha")),
        ],
        t,
    )
}
