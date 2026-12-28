//! Terminal ao vivo desenhado em gpui, sobre a [`TelaDoTerminal`] (grade vt100) que a fonte alimenta. Serve ao nó do
//! canvas (com escala do zoom) e ao foco.
//!
//! - Desenho por linha, em trechos de mesmo estilo ([`vm::linha`]), só da área visível; as linhas prontas ficam em
//!   cache e só são refeitas quando a tela muda (geração), a seleção muda, o foco muda ou o tema troca.
//! - Teclado completo quando o terminal tem o foco (setas, Home, End, PgUp, PgDn, Delete, Ctrl/Alt, colagem entre
//!   colchetes); `Ctrl+]` devolve o teclado ([`EventoDoTerminal::Devolver`]) e nunca vai ao agente; `Esc` vai.
//! - Seleção com o mouse; `Ctrl+Shift+C` copia, e soltar o mouse copia para a seleção primária.
//! - Rolagem do histórico com a roda quando o terminal tem o teclado (sem ele, a roda é do canvas).
//!
//! O terminal não fala com a fonte: emite [`EventoDoTerminal`] e quem o usa repassa (bytes, tamanho).

pub mod vm;

use argos_core::tr;
use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Font, FontStyle,
    FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Render, Role, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, StyledText, TextRun, UnderlineStyle, Window, canvas, div,
    font, px, rgb,
};
use hades_ui::Palette;

use crate::acoes::CONTEXTO_TERMINAL;
use crate::fonte::TelaDoTerminal;
use crate::tema::{Tema, fonte as familia, tema};
use vm::{Cor, Estilo, Gesto, Selecao, Tecla};

/// O que o terminal pede a quem o usa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventoDoTerminal {
    /// Bytes para o agente.
    Bytes(Vec<u8>),
    /// A grade mudou de tamanho (colunas, linhas).
    Redimensionar { colunas: u16, linhas: u16 },
    /// Um clique deu o teclado ao terminal.
    PegouTeclado,
    /// `Ctrl+]`: devolve o teclado.
    Devolver,
}

/// Linha pronta para desenhar.
#[derive(Clone)]
struct LinhaPronta {
    texto: SharedString,
    runs: Vec<TextRun>,
}

/// Bounds da grade, largura e altura da célula, medidos no último desenho.
type Medida = (Bounds<Pixels>, f32, f32);

#[derive(Clone, Copy, PartialEq)]
struct ChaveDoCache {
    geracao: u64,
    tamanho_fonte: f32,
    focado: bool,
    fundo: Hsla,
    texto: Hsla,
    selecao: Option<Selecao>,
}

/// Terminal de uma sessão.
pub struct Terminal {
    tela: TelaDoTerminal,
    foco: FocusHandle,
    /// Tamanho da fonte e altura de linha a 100% (11/15 no nó, 13/17 no foco).
    base: (f32, f32),
    escala: f32,
    /// Encerrado ou supervisor parado: lê, rola e seleciona, mas não digita.
    so_leitura: bool,
    selecao: Option<Selecao>,
    arrastando: bool,
    cache: Option<(ChaveDoCache, Vec<LinhaPronta>)>,
    /// Origem da grade e tamanho da célula, medidos no último desenho.
    medida: Rc<Cell<Option<Medida>>>,
    /// Último tamanho pedido (colunas, linhas).
    pedido: Option<(u16, u16)>,
    /// The node is being resized: the PTY changes size only on release, not at every pixel.
    adiado: bool,
}

impl EventEmitter<EventoDoTerminal> for Terminal {}

impl Focusable for Terminal {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Terminal {
    pub fn new(tela: TelaDoTerminal, cx: &mut Context<Self>) -> Self {
        Self {
            tela,
            foco: cx.focus_handle(),
            base: (11.0, 15.0),
            escala: 1.0,
            so_leitura: false,
            selecao: None,
            arrastando: false,
            cache: None,
            medida: Rc::new(Cell::new(None)),
            pedido: None,
            adiado: false,
        }
    }

    /// Holds (or releases) the PTY size request; `true` when it changed (the caller redraws, and drawing asks for the
    /// new size).
    pub fn definir_adiado(&mut self, a: bool) -> bool {
        let mudou = a != self.adiado;
        self.adiado = a;
        mudou
    }

    /// Fonte a 100% (tamanho, altura de linha).
    pub fn definir_base(&mut self, tamanho: f32, linha: f32) {
        self.base = (tamanho, linha);
    }

    /// Escala do zoom do canvas; `true` quando mudou (quem chama redesenha).
    pub fn definir_escala(&mut self, e: f32) -> bool {
        let e = e.clamp(0.1, 4.0);
        let mudou = (e - self.escala).abs() > f32::EPSILON;
        self.escala = e;
        mudou
    }

    /// Só leitura: lê, rola e seleciona, mas não digita. `true` quando mudou.
    pub fn definir_so_leitura(&mut self, s: bool) -> bool {
        let mudou = s != self.so_leitura;
        self.so_leitura = s;
        mudou
    }

    pub fn tela(&self) -> &TelaDoTerminal {
        &self.tela
    }

    /// O último tamanho que este terminal pediu (colunas, linhas), para pedir de novo quando ele volta a mandar.
    pub fn pedido(&self) -> Option<(u16, u16)> {
        self.pedido
    }

    /// Troca a tela (a fonte recriou a sessão).
    pub fn definir_tela(&mut self, tela: TelaDoTerminal) {
        self.tela = tela;
        self.cache = None;
        self.selecao = None;
    }

    pub fn focar(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.foco, cx);
    }

    pub fn focado(&self, window: &Window) -> bool {
        self.foco.is_focused(window)
    }

    /// Geração da tela, para quem decide se redesenha.
    pub fn geracao(&self) -> u64 {
        self.tela.geracao()
    }

    fn tamanhos(&self) -> (f32, f32) {
        (self.base.0 * self.escala, self.base.1 * self.escala)
    }

    fn tecla(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let t = Tecla {
            nome: &k.key,
            caractere: k.key_char.as_deref(),
            ctrl: k.modifiers.control,
            alt: k.modifiers.alt,
            shift: k.modifiers.shift,
            super_: k.modifiers.platform,
        };
        let (cursor_app, colchetes) = self.tela.modos();
        match vm::gesto(&t, cursor_app) {
            Some(Gesto::Devolver) => {
                cx.stop_propagation();
                cx.emit(EventoDoTerminal::Devolver);
            }
            Some(Gesto::Copiar) => {
                cx.stop_propagation();
                if let Some(s) = &self.selecao {
                    let texto = self.tela.com(|tela| s.texto(tela));
                    if !texto.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(texto));
                    }
                }
            }
            Some(Gesto::Colar) => {
                cx.stop_propagation();
                if self.so_leitura {
                    return;
                }
                if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.enviar(vm::colagem(&t, colchetes), cx);
                }
            }
            Some(Gesto::Bytes(b)) => {
                cx.stop_propagation();
                if !self.so_leitura {
                    self.enviar(b, cx);
                }
            }
            None => {}
        }
    }

    fn enviar(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if self.tela.rolagem() > 0 {
            self.tela.ir_ao_fim();
        }
        self.selecao = None;
        cx.emit(EventoDoTerminal::Bytes(bytes));
        cx.notify();
    }

    fn celula_em(&self, pos: gpui::Point<Pixels>) -> Option<(u16, u16)> {
        let (b, cl, ca) = self.medida.get()?;
        let x = f32::from(pos.x - b.origin.x);
        let y = f32::from(pos.y - b.origin.y);
        Some(vm::celula(x, y, cl, ca, self.tela.tamanho()))
    }

    fn mouse_desce(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.celula_em(ev.position) {
            self.selecao = Some(Selecao {
                ancora: c,
                ponta: c,
            });
            self.arrastando = true;
        }
        if !self.foco.is_focused(window) {
            window.focus(&self.foco, cx);
            cx.emit(EventoDoTerminal::PegouTeclado);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        if !self.arrastando || ev.pressed_button != Some(MouseButton::Left) {
            return;
        }
        if let (Some(c), Some(s)) = (self.celula_em(ev.position), self.selecao.as_mut())
            && s.ponta != c
        {
            s.ponta = c;
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn mouse_sobe(&mut self, _: &MouseUpEvent, cx: &mut Context<Self>) {
        self.arrastando = false;
        match &self.selecao {
            Some(s) if !s.vazia() => {
                let texto = self.tela.com(|tela| s.texto(tela));
                if !texto.is_empty() {
                    cx.write_to_primary(ClipboardItem::new_string(texto));
                }
            }
            _ => self.selecao = None,
        }
        cx.notify();
    }

    fn rolar(&mut self, ev: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Sem o teclado ou com Ctrl, a roda é do canvas (pan e zoom).
        if !self.foco.is_focused(window) || ev.modifiers.control {
            return;
        }
        let (_, linha) = self.tamanhos();
        let dy = f32::from(ev.delta.pixel_delta(px(linha)).y);
        let passos = (dy / linha).round() as isize;
        if passos != 0 {
            self.tela.rolar(passos);
            self.selecao = None;
            cx.notify();
        }
        cx.stop_propagation();
    }

    /// Linhas prontas da área visível, do cache quando nada mudou.
    fn linhas(&mut self, focado: bool, t: &Tema, p: &Palette) -> Vec<LinhaPronta> {
        let (tam, _) = self.tamanhos();
        let chave = ChaveDoCache {
            geracao: self.tela.geracao(),
            tamanho_fonte: tam,
            focado,
            fundo: t.term_bg,
            texto: t.term_fg,
            selecao: self.selecao,
        };
        if let Some((c, l)) = &self.cache
            && *c == chave
        {
            return l.clone();
        }
        let base = font(familia::MONO);
        let sel = self.selecao;
        let linhas: Vec<LinhaPronta> = self.tela.com(|tela| {
            let (n, _) = tela.size();
            let cursor = (focado && tela.scrollback() == 0 && !tela.hide_cursor())
                .then(|| tela.cursor_position());
            (0..n.get())
                .map(|l| {
                    let trechos = vm::linha(tela, l, cursor, sel.as_ref());
                    let texto: String = trechos.iter().map(|(s, _)| s.as_str()).collect();
                    let runs = trechos
                        .iter()
                        .map(|(s, e)| run(t, p, &base, s, e))
                        .collect();
                    LinhaPronta {
                        texto: SharedString::from(texto),
                        runs,
                    }
                })
                .collect()
        });
        self.cache = Some((chave, linhas.clone()));
        linhas
    }
}

/// As 16 cores sobre os tokens (verde, azul e afins da paleta escura, porque o terminal é escuro nos dois temas);
/// as outras são RGB da própria saída do programa.
fn cor_hsla(t: &Tema, p: &Palette, c: Cor, frente: bool) -> Hsla {
    match c {
        Cor::Padrao => {
            if frente {
                t.term_fg
            } else {
                t.term_bg
            }
        }
        Cor::Ansi(i) => match i % 8 {
            0 => {
                if i < 8 {
                    t.term_bg
                } else {
                    t.term_muted
                }
            }
            1 => p.term_bad,
            2 => p.ok,
            3 => p.term_warn,
            4..=6 => p.info,
            _ => {
                if i < 8 {
                    t.term_muted
                } else {
                    t.term_fg
                }
            }
        },
        Cor::Rgb(r, g, b) => rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)).into(),
    }
}

fn run(t: &Tema, p: &Palette, base: &Font, texto: &str, e: &Estilo) -> TextRun {
    let (mut f, mut b) = (
        cor_hsla(t, p, e.frente, true),
        cor_hsla(t, p, e.fundo, false),
    );
    if e.inverso {
        std::mem::swap(&mut f, &mut b);
        if e.frente == Cor::Padrao && e.fundo == Cor::Padrao {
            (f, b) = (t.term_bg, t.term_cursor);
        }
    }
    if e.fraco {
        f = t.term_muted;
    }
    if e.selecionado {
        b = t.term_selection;
    }
    let mut fonte = base.clone();
    if e.negrito {
        fonte.weight = FontWeight::BOLD;
    }
    if e.italico {
        fonte.style = FontStyle::Italic;
    }
    TextRun {
        len: texto.len(),
        font: fonte,
        color: f,
        background_color: (b != t.term_bg).then_some(b),
        underline: e.sublinhado.then(|| UnderlineStyle {
            thickness: px(1.0),
            color: Some(f),
            wavy: false,
        }),
        strikethrough: None,
    }
}

impl Render for Terminal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        // O terminal é escuro nos dois temas: as cores da saída vêm sempre da paleta escura.
        let p = Palette::dark();
        let focado = self.foco.is_focused(window);
        let (tam, alt) = self.tamanhos();
        let linhas = self.linhas(focado, &t, &p);

        // Largura da célula pela fonte real.
        let id = window.text_system().resolve_font(&font(familia::MONO));
        let cel_l = window
            .text_system()
            .advance(id, px(tam), 'm')
            .map(|s| f32::from(s.width))
            .unwrap_or(tam * 0.6);
        let (base_t, base_a) = self.base;
        let cel_base = window
            .text_system()
            .advance(id, px(base_t), 'm')
            .map(|s| f32::from(s.width))
            .unwrap_or(base_t * 0.6);
        let escala = self.escala;

        // Mede a área e pede o tamanho da grade (em células a 100%: o zoom não muda colunas nem linhas).
        let medida = self.medida.clone();
        let eu = cx.entity().downgrade();
        let pedido = self.pedido;
        let adiado = self.adiado;
        let medidor = canvas(
            move |bounds, _, cx| {
                medida.set(Some((bounds, cel_l, alt)));
                // Em células a 100%: o zoom não muda colunas nem linhas.
                let (cols, linhas) = vm::grade(
                    f32::from(bounds.size.width) / escala,
                    f32::from(bounds.size.height) / escala,
                    cel_base,
                    base_a,
                );
                if pedido != Some((cols, linhas)) && !adiado {
                    let eu = eu.clone();
                    cx.defer(move |cx| {
                        if let Some(e) = eu.upgrade() {
                            e.update(cx, |term, cx| {
                                if term.pedido != Some((cols, linhas)) {
                                    term.pedido = Some((cols, linhas));
                                    cx.emit(EventoDoTerminal::Redimensionar {
                                        colunas: cols,
                                        linhas,
                                    });
                                }
                            });
                        }
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        // Cursor oco quando o terminal não tem o teclado (com o teclado, a célula fica inversa).
        let cursor_oco = (!focado)
            .then(|| {
                self.tela.com(|tela| {
                    (tela.scrollback() == 0 && !tela.hide_cursor()).then(|| tela.cursor_position())
                })
            })
            .flatten()
            .filter(|_| !self.so_leitura);

        let mut grade = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(medidor)
            .children(linhas.into_iter().map(|l| {
                div()
                    .h(px(alt))
                    .whitespace_nowrap()
                    .child(StyledText::new(l.texto).with_runs(l.runs))
            }));
        if let Some((l, c)) = cursor_oco {
            grade = grade.child(
                div()
                    .absolute()
                    .left(px(f32::from(c) * cel_l))
                    .top(px(f32::from(l) * alt))
                    .w(px(cel_l))
                    .h(px(alt))
                    .border_1()
                    .border_color(t.term_cursor),
            );
        }

        div()
            .id("terminal")
            .role(Role::Terminal)
            .aria_label(if self.so_leitura {
                tr(
                    "Terminal of the agent, read only",
                    "Terminal do agente, só leitura",
                )
            } else if focado {
                tr(
                    "Terminal of the agent, with the keyboard; Ctrl ] goes back to the canvas",
                    "Terminal do agente, com o teclado; Ctrl ] devolve ao canvas",
                )
            } else {
                tr(
                    "Terminal of the agent; click to type in it",
                    "Terminal do agente; clique para digitar nele",
                )
            })
            .key_context(CONTEXTO_TERMINAL)
            .track_focus(&self.foco)
            .size_full()
            .bg(t.term_bg)
            .text_color(t.term_fg)
            .font_family(familia::MONO)
            .text_size(px(tam))
            .line_height(px(alt))
            .cursor_text()
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, _, cx| v.tecla(ev, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, ev: &MouseDownEvent, w, cx| v.mouse_desce(ev, w, cx)),
            )
            .on_mouse_move(cx.listener(|v, ev: &MouseMoveEvent, _, cx| v.mouse_move(ev, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, ev: &MouseUpEvent, _, cx| v.mouse_sobe(ev, cx)),
            )
            .on_scroll(cx.listener(|v, ev: &ScrollEvent, w, cx| v.rolar(ev, w, cx)))
            .child(grade)
    }
}
