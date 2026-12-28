//! Tema do Argos em cima do Hades-UI v0.3.1.
//!
//! Os neutros (chão, superfície, texto, fio, trilho, terminal, cores de sistema) vêm da [`Palette`] do Hades-UI e não
//! são repetidos aqui. O que é só do Argos (estado do agente, nó, cabo, foco azul, seleção neutra, ação principal
//! neutra, tons de fundo) é somado por cima. Os valores batem com `design/design-system/project/tokens.json`; o teste
//! `tokens_batem_com_o_design_system` confere um por um.
//!
//! Os componentes leem o tema ativo com [`tema`]. A troca de modo passa por [`aplicar_modo`], que também troca a
//! paleta do Hades-UI e o tema do `gpui-component`, para as peças reaproveitadas seguirem juntas.

pub mod contraste;
pub mod medidas;

use gpui::{App, BoxShadow, Global, Hsla, Rgba, Window, WindowAppearance, px, rgb};
use gpui_component::Theme;
use hades_ui::{Palette, ThemeMode};

pub use medidas::{espaco, fonte, medida, movimento, tipo};

/// Escolha do dono. `Sistema` segue a aparência da janela (escuro quando o sistema não diz).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ModoTema {
    #[default]
    Sistema,
    Escuro,
    Claro,
}

impl ModoTema {
    /// Lê `escuro`, `claro` ou `sistema` (como na linha de comando).
    pub fn de_nome(nome: &str) -> Option<Self> {
        match nome {
            "escuro" | "dark" => Some(Self::Escuro),
            "claro" | "light" => Some(Self::Claro),
            "sistema" | "system" => Some(Self::Sistema),
            _ => None,
        }
    }

    /// Name written in the preferences; [`Self::de_nome`] reads it back.
    pub fn name(self) -> &'static str {
        match self {
            Self::Sistema => "system",
            Self::Escuro => "dark",
            Self::Claro => "light",
        }
    }

    /// Se o modo resolve para escuro, dada a aparência do sistema (`None` quando ele não informa).
    pub fn resolve_escuro(self, sistema_escuro: Option<bool>) -> bool {
        match self {
            Self::Escuro => true,
            Self::Claro => false,
            Self::Sistema => sistema_escuro.unwrap_or(true),
        }
    }
}

/// Se a aparência da janela é escura.
pub fn aparencia_escura(aparencia: WindowAppearance) -> bool {
    matches!(
        aparencia,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

/// Todos os papéis de cor do Argos num modo. Os nomes seguem os tokens (`fill-1` vira `fill_1`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tema {
    pub escuro: bool,
    // Superfícies
    pub canvas: Hsla,
    pub surface: Hsla,
    pub fill_1: Hsla,
    pub rail: Hsla,
    // Texto
    pub text: Hsla,
    pub text_muted: Hsla,
    pub text_placeholder: Hsla,
    pub text_disabled: Hsla,
    pub on_rail: Hsla,
    // Linhas
    pub border: Hsla,
    pub border_hover: Hsla,
    pub divider: Hsla,
    // Camadas
    pub tint_hover: Hsla,
    pub tint_selected: Hsla,
    pub tint_pressed: Hsla,
    // Ação
    pub primary: Hsla,
    pub primary_hover: Hsla,
    pub primary_pressed: Hsla,
    pub on_primary: Hsla,
    // Foco e seleção
    pub focus: Hsla,
    pub select_mark: Hsla,
    pub overlay: Hsla,
    pub shadow: Hsla,
    pub shadow_strong: Hsla,
    // Sistema
    pub success: Hsla,
    pub success_bg: Hsla,
    pub warn: Hsla,
    pub warn_bg: Hsla,
    pub danger: Hsla,
    pub danger_bg: Hsla,
    pub info: Hsla,
    pub info_bg: Hsla,
    // Estado do agente
    pub agent_starting: Hsla,
    pub agent_working: Hsla,
    pub agent_idle: Hsla,
    pub agent_waiting: Hsla,
    pub agent_waiting_bg: Hsla,
    pub on_agent_waiting: Hsla,
    pub agent_error: Hsla,
    pub agent_ended: Hsla,
    // Canvas
    pub node_header: Hsla,
    pub cable: Hsla,
    pub cable_active: Hsla,
    pub canvas_grid: Hsla,
    // Terminal
    pub term_bg: Hsla,
    pub term_fg: Hsla,
    pub term_muted: Hsla,
    pub term_cursor: Hsla,
    pub term_selection: Hsla,
}

fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

/// Cor com alfa em 0..=255, como no `#rrggbbaa` do tokens.json.
fn com_alfa(c: Hsla, alfa: u8) -> Hsla {
    let mut c = c;
    c.a = f32::from(alfa) / 255.0;
    c
}

impl Tema {
    /// Tema escuro (padrão).
    pub fn escuro() -> Self {
        Self::de(&Palette::dark(), true)
    }

    pub fn claro() -> Self {
        Self::de(&Palette::light(), false)
    }

    pub fn do_modo(escuro: bool) -> Self {
        if escuro {
            Self::escuro()
        } else {
            Self::claro()
        }
    }

    /// Soma os tokens do Argos aos neutros da paleta do Hades-UI.
    fn de(p: &Palette, escuro: bool) -> Self {
        let linha = p.line;
        let texto = p.fg;
        // Valores próprios do Argos, por modo.
        let (placeholder, desativado, primario_hover, primario_press, on_primary) = if escuro {
            (0xa58d9b, 0x6e5664, 0xfff3e6, 0xe3d3c4, 0x190d14)
        } else {
            (0x765a6a, 0xa68f9b, 0x4a2439, 0x1d0f17, 0xf8ecf1)
        };
        let (esperando, on_esperando, encerrado) = if escuro {
            (0xff8fbd, 0x391a2c, 0x7d6573)
        } else {
            (0xc2185b, 0xfff8fb, 0x977d8b)
        };
        // Alfas: (selecionado, pressionado, sombra, sombra forte, overlay, fundo de tom, fundo de esperando).
        let (a_sel, a_press, a_fundo_tom, a_esperando) = if escuro {
            (0x29, 0x38, 0x1f, 0x24)
        } else {
            (0x24, 0x33, 0x1a, 0x17)
        };
        let (overlay, shadow, shadow_strong) = if escuro {
            (
                com_alfa(p.bg, 0xb3),
                com_alfa(hex(0x000000), 0x66),
                com_alfa(hex(0x000000), 0x99),
            )
        } else {
            (
                com_alfa(texto, 0x66),
                com_alfa(texto, 0x29),
                com_alfa(texto, 0x40),
            )
        };
        let term_claro = hex(0xa8929f);
        let rosa_metal = hex(0xffc6df);
        Self {
            escuro,
            canvas: p.bg,
            surface: p.card,
            fill_1: p.muted,
            rail: p.rail,
            text: texto,
            text_muted: p.muted_fg,
            text_placeholder: hex(placeholder),
            text_disabled: hex(desativado),
            on_rail: p.rail_fg,
            border: p.border,
            border_hover: p.border_strong,
            divider: com_alfa(linha, 0x33),
            tint_hover: p.hover,
            tint_selected: com_alfa(texto, a_sel),
            tint_pressed: com_alfa(texto, a_press),
            primary: texto,
            primary_hover: hex(primario_hover),
            primary_pressed: hex(primario_press),
            on_primary: hex(on_primary),
            focus: p.info,
            select_mark: texto,
            overlay,
            shadow,
            shadow_strong,
            success: p.ok,
            success_bg: com_alfa(p.ok, a_fundo_tom),
            warn: p.warn,
            warn_bg: com_alfa(p.warn, a_fundo_tom),
            danger: p.bad,
            danger_bg: com_alfa(p.bad, a_fundo_tom),
            info: p.info,
            info_bg: com_alfa(p.info, a_fundo_tom),
            agent_starting: p.muted_fg,
            agent_working: p.ok,
            agent_idle: p.muted_fg,
            agent_waiting: hex(esperando),
            agent_waiting_bg: com_alfa(hex(esperando), a_esperando),
            on_agent_waiting: hex(on_esperando),
            agent_error: p.bad,
            agent_ended: hex(encerrado),
            node_header: p.muted,
            cable: linha,
            cable_active: texto,
            canvas_grid: com_alfa(linha, 0x26),
            term_bg: p.term,
            term_fg: p.term_fg,
            term_muted: term_claro,
            term_cursor: rosa_metal,
            term_selection: com_alfa(rosa_metal, 0x38),
        }
    }

    /// Cada papel com o nome do token, na ordem do `tokens.json` (para a galeria e para os testes).
    pub fn papeis(&self) -> [(&'static str, Hsla); 49] {
        [
            ("canvas", self.canvas),
            ("surface", self.surface),
            ("fill-1", self.fill_1),
            ("rail", self.rail),
            ("text", self.text),
            ("text-muted", self.text_muted),
            ("text-placeholder", self.text_placeholder),
            ("text-disabled", self.text_disabled),
            ("on-rail", self.on_rail),
            ("border", self.border),
            ("border-hover", self.border_hover),
            ("divider", self.divider),
            ("tint-hover", self.tint_hover),
            ("tint-selected", self.tint_selected),
            ("tint-pressed", self.tint_pressed),
            ("primary", self.primary),
            ("primary-hover", self.primary_hover),
            ("primary-pressed", self.primary_pressed),
            ("on-primary", self.on_primary),
            ("focus", self.focus),
            ("select-mark", self.select_mark),
            ("overlay", self.overlay),
            ("shadow", self.shadow),
            ("shadow-strong", self.shadow_strong),
            ("success", self.success),
            ("success-bg", self.success_bg),
            ("warn", self.warn),
            ("warn-bg", self.warn_bg),
            ("danger", self.danger),
            ("danger-bg", self.danger_bg),
            ("info", self.info),
            ("info-bg", self.info_bg),
            ("agent-starting", self.agent_starting),
            ("agent-working", self.agent_working),
            ("agent-idle", self.agent_idle),
            ("agent-waiting", self.agent_waiting),
            ("agent-waiting-bg", self.agent_waiting_bg),
            ("on-agent-waiting", self.on_agent_waiting),
            ("agent-error", self.agent_error),
            ("agent-ended", self.agent_ended),
            ("node-header", self.node_header),
            ("cable", self.cable),
            ("cable-active", self.cable_active),
            ("canvas-grid", self.canvas_grid),
            ("term-bg", self.term_bg),
            ("term-fg", self.term_fg),
            ("term-muted", self.term_muted),
            ("term-cursor", self.term_cursor),
            ("term-selection", self.term_selection),
        ]
    }

    /// `elev-float`: menu, popover, balão junto do nó. `0 4px 16px` na cor `shadow`.
    pub fn elev_float(&self) -> Vec<BoxShadow> {
        vec![BoxShadow::new(px(0.0), px(4.0), self.shadow).blur_radius(px(16.0))]
    }

    /// `elev-dialog`: diálogo, lançador de recrutar e toast. `0 12px 40px` na cor `shadow-strong`.
    pub fn elev_dialog(&self) -> Vec<BoxShadow> {
        vec![BoxShadow::new(px(0.0), px(12.0), self.shadow_strong).blur_radius(px(40.0))]
    }

    /// Anel de foco por fora: 2 px de vão na cor do chão e 2 px de `focus` (`0 0 0 2px canvas, 0 0 0 4px focus`).
    pub fn anel_de_foco(&self) -> Vec<BoxShadow> {
        self.anel_de_foco_sobre(self.canvas)
    }

    /// Anel de foco com o vão na cor `vao` (o chão em volta da peça).
    pub fn anel_de_foco_sobre(&self, vao: Hsla) -> Vec<BoxShadow> {
        vec![
            BoxShadow::new(px(0.0), px(0.0), self.focus).spread_radius(px(4.0)),
            BoxShadow::new(px(0.0), px(0.0), vao).spread_radius(px(2.0)),
        ]
    }

    /// Anel de foco por dentro, para item de lista (`inset 0 0 0 2px focus`).
    pub fn anel_de_foco_dentro(&self) -> Vec<BoxShadow> {
        vec![BoxShadow {
            color: self.focus,
            offset: gpui::point(px(0.0), px(0.0)),
            blur_radius: px(0.0),
            spread_radius: px(2.0),
            inset: true,
        }]
    }
}

/// Tema ativo, guardado como global do app.
#[derive(Clone, Copy)]
struct TemaAtivo {
    tema: Tema,
    modo: ModoTema,
}

impl Global for TemaAtivo {}

/// Tema ativo. Antes de [`instalar`] devolve o escuro, que é o padrão.
pub fn tema(cx: &App) -> Tema {
    cx.try_global::<TemaAtivo>()
        .map(|t| t.tema)
        .unwrap_or_else(Tema::escuro)
}

/// Modo escolhido (não o resolvido).
pub fn modo(cx: &App) -> ModoTema {
    cx.try_global::<TemaAtivo>()
        .map(|t| t.modo)
        .unwrap_or_default()
}

/// Registra fontes e `gpui-component` pelo Hades-UI e instala o tema no modo pedido. `Sistema` começa escuro e é
/// resolvido na primeira janela por [`seguir_sistema`].
pub fn instalar(cx: &mut App, modo: ModoTema) {
    let escuro = modo.resolve_escuro(None);
    hades_ui::init(
        cx,
        if escuro {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
    );
    aplicar(cx, modo, escuro);
}

/// Troca o modo escolhido e reaplica com a aparência atual da janela.
pub fn aplicar_modo(cx: &mut App, modo: ModoTema, window: &Window) {
    let escuro = modo.resolve_escuro(Some(aparencia_escura(window.appearance())));
    aplicar(cx, modo, escuro);
}

/// Faz a janela seguir a aparência do sistema enquanto o modo for `Sistema`.
pub fn seguir_sistema(window: &mut Window, cx: &mut App) {
    aplicar_modo(cx, modo(cx), window);
    window
        .observe_window_appearance(|window, cx| {
            if modo(cx) == ModoTema::Sistema {
                aplicar_modo(cx, ModoTema::Sistema, window);
                window.refresh();
            }
        })
        .detach();
}

/// The other theme, from what is on the screen (it becomes an explicit choice).
pub fn toggled(cx: &App) -> ModoTema {
    if tema(cx).escuro {
        ModoTema::Claro
    } else {
        ModoTema::Escuro
    }
}

/// Inside another window: the mode is the host's (the Hades-UI palette it installed), and only the Argos tokens follow
/// it. The Hades-UI palette and the `gpui-component` theme stay as the host left them.
pub fn follow_host(cx: &mut App) {
    let dark = hades_ui::is_dark(cx);
    if cx
        .try_global::<TemaAtivo>()
        .is_some_and(|t| t.tema.escuro == dark)
    {
        return;
    }
    let modo = if dark {
        ModoTema::Escuro
    } else {
        ModoTema::Claro
    };
    cx.set_global(TemaAtivo {
        tema: Tema::do_modo(dark),
        modo,
    });
}

fn aplicar(cx: &mut App, modo: ModoTema, escuro: bool) {
    hades_ui::set_mode(
        cx,
        if escuro {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
    );
    let t = Tema::do_modo(escuro);
    cx.set_global(TemaAtivo { tema: t, modo });
    // O Hades-UI põe o rosa como anel e ação principal; no Argos o anel é azul e a ação principal é neutra.
    Theme::update(cx, |theme| {
        let c = &mut theme.colors;
        c.ring = t.focus;
        c.caret = t.text;
        c.selection = t.tint_selected;
        c.primary = t.primary;
        c.primary_hover = t.primary_hover;
        c.primary_active = t.primary_pressed;
        c.primary_foreground = t.on_primary;
        c.input = t.border;
        c.border = t.border;
        c.muted_foreground = t.text_placeholder;
        c.link_hover = t.text;
        c.link_active = t.text;
        // O `gpui-component` desenha os campos em `text_sm` (0,875 rem): com este rem, o texto digitado fica em 13 px.
        theme.font_size = px(tipo::BODY.tamanho / 0.875);
    });
}

/// Converte para `Rgba` (para conferir contraste e valores).
pub fn rgba(c: Hsla) -> Rgba {
    Rgba::from(c)
}

#[cfg(test)]
mod tests;
