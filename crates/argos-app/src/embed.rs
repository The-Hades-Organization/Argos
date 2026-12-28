//! Argos inside another window (the Hades panel), through the [`FerramentaEmbutida`] contract of Hades-UI.
//!
//! - No window of its own and no `cx.quit`: the view lives in the host's window and goes away when the host drops it.
//! - Theme: the mode is the host's ([`tema::follow_host`]). Argos does not touch the Hades-UI palette nor the
//!   `gpui-component` theme, and its Settings screen shows the theme row as following the panel.
//! - Language: one per process, picked once ([`language`]): `ARGOS_LANG`, then the choice made in Settings, then
//!   Portuguese, the language of the panel.
//! - Keys: the Argos keymap only holds inside the `Argos` context (the root of the view). Outside it the keys are the
//!   host's; inside it, what Argos does not use (Ctrl K, Ctrl B, the theme switch, an `Esc` with nothing to go back
//!   from) goes on to the host. An agent's terminal keeps every key until `Ctrl+]`, as in the own window.
//! - End: dropping the [`EmbeddedArgos`] drops the [`Argos`] and its source, which closes the connection. The
//!   supervisor (`argos serve`) and the agents stay alive, shared with the own window and the CLI.

use std::path::{Path, PathBuf};
use std::sync::Once;

use argos_core::lang::{self, Lang};
use argos_core::preferences::Preferences;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, Global, IntoElement,
    ParentElement, Render, Styled, Subscription, Window, div,
};
use hades_core::Env;
use hades_ui::icons::IconName;
use hades_ui::{Comando, Embutida, FerramentaEmbutida, FerramentaInfo, TelaInfo};

use crate::acoes;
use crate::app::Argos;
use crate::componentes::Destino;
use crate::estado::{EstadoDoApp, Teclado};
use crate::fonte::{Fonte, FonteSupervisor, OpcoesFonte};
use crate::telas::settings::SettingsState;
use crate::tema;

/// Id of Argos in the host (stable across versions).
pub const ID: &str = "argos";

const fn screen(id: &'static str, label: &'static str, icon: IconName) -> TelaInfo {
    TelaInfo {
        id,
        rotulo: label,
        icone: icon,
    }
}

/// The screens of the own rail, in the same order, with the labels of [`Destino::nome`].
const SCREENS_EN: &[TelaInfo] = &[
    screen("canvas", "Canvas", IconName::LayoutDashboard),
    screen("squads", "Squads", IconName::Users),
    screen("historico", "History", IconName::History),
    screen("adaptadores", "Adapters", IconName::Plug),
    screen("settings", "Settings", IconName::SlidersHorizontal),
];

const SCREENS_PT: &[TelaInfo] = &[
    screen("canvas", "Canvas", IconName::LayoutDashboard),
    screen("squads", "Squads", IconName::Users),
    screen("historico", "Histórico", IconName::History),
    screen("adaptadores", "Adaptadores", IconName::Plug),
    screen("settings", "Configuração", IconName::SlidersHorizontal),
];

const RECRUIT: &str = "canvas.recrutar";
const ASK_TEAM: &str = "coordenador.pedir";

const COMMANDS_EN: &[Comando] = &[
    Comando {
        id: ASK_TEAM,
        grupo: "Coordinator",
        rotulo: "Ask the team",
        descricao: Some("Focuses the coordinator field in the column"),
        icone: IconName::MessagesSquare,
        atalho: Some("/"),
    },
    Comando {
        id: RECRUIT,
        grupo: "Canvas",
        rotulo: "Recruit agents",
        descricao: Some("Opens the recruit launcher on the canvas"),
        icone: IconName::Plus,
        atalho: Some("R"),
    },
];

const COMMANDS_PT: &[Comando] = &[
    Comando {
        id: ASK_TEAM,
        grupo: "Coordenador",
        rotulo: "Pedir ao time",
        descricao: Some("Foca o campo do coordenador na coluna"),
        icone: IconName::MessagesSquare,
        atalho: Some("/"),
    },
    Comando {
        id: RECRUIT,
        grupo: "Canvas",
        rotulo: "Recrutar agentes",
        descricao: Some("Abre o lançador de recrutar no canvas"),
        icone: IconName::Plus,
        atalho: Some("R"),
    },
];

/// The language of Argos inside the panel: `ARGOS_LANG`, then the choice made in Settings, then Portuguese.
pub fn language(env: &Env, preferences: &Path) -> Lang {
    lang::from_env(env)
        .or_else(|| Preferences::load(preferences).language())
        .unwrap_or(Lang::Portuguese)
}

/// Sets the language of this process once, before the host reads the labels. The tests pick theirs.
fn load_language() {
    static ONCE: Once = Once::new();
    if cfg!(test) {
        return;
    }
    ONCE.call_once(|| {
        let env = Env::from_process();
        let file = argos_core::caminhos::Caminhos::do_ambiente(&env).preferencias();
        lang::set(language(&env, &file));
    });
}

/// The screens the view shows. Argos has no settings the host takes over: integrated or not, they are the same.
pub fn telas(_opts: Embutida) -> &'static [TelaInfo] {
    load_language();
    if lang::is_portuguese() {
        SCREENS_PT
    } else {
        SCREENS_EN
    }
}

/// Destination of the own rail for a screen; an unknown id gives the canvas.
fn destination(id: &str) -> Destino {
    match id {
        "squads" => Destino::Squads,
        "historico" => Destino::Historico,
        "adaptadores" => Destino::Adaptadores,
        "settings" => Destino::Configuracao,
        _ => Destino::Canvas,
    }
}

/// The screen of a destination of the own rail: the reverse of [`destination`].
fn screen_of(d: Destino) -> &'static str {
    match d {
        Destino::Canvas => "canvas",
        Destino::Squads => "squads",
        Destino::Historico => "historico",
        Destino::Adaptadores => "adaptadores",
        Destino::Configuracao => "settings",
    }
}

/// The supervisor source with the host's environment and folder. The rest (the program that starts the supervisor,
/// the coordinator adapter) comes from the process, as in the own window.
pub fn source_options(env: Env, cwd: PathBuf) -> OpcoesFonte {
    let mut o = OpcoesFonte::do_ambiente();
    o.caminhos = argos_core::caminhos::Caminhos::do_ambiente(&env);
    o.env = env;
    o.dir_inicial = cwd;
    o
}

/// The Argos keymap goes in once per app, however many times the host opens and drops the view.
struct KeysInHost;

impl Global for KeysInHost {}

fn prepare(cx: &mut App) {
    load_language();
    if !cx.has_global::<KeysInHost>() {
        acoes::registrar_teclas(cx);
        cx.set_global(KeysInHost);
    }
    tema::follow_host(cx);
}

/// The whole of Argos but the rail and the status bar, for the host to draw in its body.
pub struct EmbeddedArgos {
    argos: Entity<Argos>,
    /// The last screen the host asked for. Only a new one takes Argos there, so that moving inside Argos (the
    /// column's "see history", the focus of a node) is not undone on the next frame.
    screen: &'static str,
    /// The screen Argos is on, which it may reach by itself; a change notifies, for the host's rail to follow.
    shown: &'static str,
    _theme: Subscription,
    _area: Subscription,
}

impl EmbeddedArgos {
    /// On any source (the demo, in tests and captures), on the screen `focus` when there is one. The settings live
    /// for this view only.
    pub fn with_source(
        source: Box<dyn Fonte>,
        focus: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::open(source, SettingsState::default(), focus, window, cx)
    }

    fn open(
        source: Box<dyn Fonte>,
        settings: SettingsState,
        focus: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        prepare(cx);
        let mut settings = settings;
        settings.theme_from_host = true;
        let estado = EstadoDoApp {
            settings,
            ..Default::default()
        };
        let argos = cx.new(|cx| {
            let mut a = Argos::new(estado, source, window, cx);
            a.embedded = true;
            a
        });
        // The host switches the mode through Hades-UI, which switches the `gpui-component` theme.
        let theme = cx.observe_global::<gpui_component::Theme>(|e: &mut Self, cx| {
            tema::follow_host(cx);
            e.argos.update(cx, |_, cx| cx.notify());
            cx.notify();
        });
        let area = cx.observe(&argos, |e: &mut Self, argos, cx| {
            let now = screen_of(argos.read(cx).estado.area.destino());
            if now != e.shown {
                e.shown = now;
                cx.notify();
            }
        });
        let mut e = Self {
            argos,
            screen: SCREENS_EN[0].id,
            shown: SCREENS_EN[0].id,
            _theme: theme,
            _area: area,
        };
        if let Some(t) = focus {
            e.go(t, window, cx);
        }
        e
    }

    /// The Argos view inside.
    pub fn argos(&self) -> &Entity<Argos> {
        &self.argos
    }

    /// The screen Argos is on now, also when it got there by itself (the column's "see history"): the host's rail
    /// highlights it. The view notifies when it changes.
    pub fn current_screen(&self, cx: &App) -> &'static str {
        screen_of(self.argos.read(cx).estado.area.destino())
    }

    /// Takes Argos to the screen `id`, if it is a new one.
    fn go(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let t = SCREENS_EN
            .iter()
            .find(|t| t.id == id)
            .unwrap_or(&SCREENS_EN[0]);
        if t.id == self.screen {
            return;
        }
        self.screen = t.id;
        let d = destination(t.id);
        self.argos.update(cx, |a, cx| {
            if a.estado.area.destino() != d {
                a.estado.ir_para(d);
                window.focus(&a.focus_handle(cx), cx);
                cx.notify();
            }
        });
    }
}

impl FerramentaEmbutida for EmbeddedArgos {
    /// Environment of the process and folder of the project.
    type Ambiente = (Env, PathBuf);

    fn info() -> FerramentaInfo {
        load_language();
        FerramentaInfo {
            id: ID,
            titulo: crate::NOME,
            icone: IconName::Argos,
            telas: telas(Embutida::default()),
            comandos: if lang::is_portuguese() {
                COMMANDS_PT
            } else {
                COMMANDS_EN
            },
        }
    }

    fn embutida(
        (env, cwd): Self::Ambiente,
        foco: Option<&str>,
        _opts: Embutida,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let now = argos_core::agora_ms(&env).unwrap_or(0);
        let settings = SettingsState::open(&env, true);
        let source = FonteSupervisor::abrir(source_options(env, cwd), now);
        Self::open(Box::new(source), settings, foco, window, cx)
    }

    fn render_tela(
        &mut self,
        tela: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        tema::follow_host(cx);
        self.go(tela, window, cx);
        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .child(self.argos.clone())
            .into_any_element()
    }

    fn executar(&mut self, comando: &str, window: &mut Window, cx: &mut Context<Self>) {
        match comando {
            RECRUIT => self.argos.update(cx, |a, cx| {
                a.estado.ir_para(Destino::Canvas);
                a.estado.recrutar.aberto = true;
                window.focus(&a.focus_handle(cx), cx);
                cx.notify();
            }),
            ASK_TEAM => self.argos.update(cx, |a, cx| {
                a.estado.teclado = Teclado::CampoDoCoordenador;
                let field = a.campo_do_coordenador.read(cx).estado().clone();
                field.update(cx, |f, cx| f.focus(window, cx));
                cx.notify();
            }),
            _ => {}
        }
    }
}

impl Render for EmbeddedArgos {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = self.screen;
        self.render_tela(screen, window, cx)
    }
}

impl Focusable for EmbeddedArgos {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.argos.read(cx).focus_handle(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contract_has_no_repeated_ids_and_both_languages_match() {
        let info = EmbeddedArgos::info();
        assert!(info.ids_repetidos().is_empty());
        assert_eq!(telas(Embutida { integrado: true }), info.telas);
        let ids = |v: &[TelaInfo]| v.iter().map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(ids(SCREENS_EN), ids(SCREENS_PT));
        let cmds = |v: &[Comando]| v.iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(cmds(COMMANDS_EN), cmds(COMMANDS_PT));
    }

    #[test]
    fn each_screen_is_a_destination_of_the_own_rail() {
        for (l, screens) in [(Lang::English, SCREENS_EN), (Lang::Portuguese, SCREENS_PT)] {
            lang::set_for_this_thread(Some(l));
            for t in screens {
                let d = destination(t.id);
                assert_eq!((t.rotulo, t.icone), (d.nome(), d.icone()), "{}", t.id);
                assert_eq!(screen_of(d), t.id, "the way back");
            }
        }
        lang::set_for_this_thread(None);
        assert_eq!(destination("nothing"), Destino::Canvas);
    }

    #[test]
    fn the_language_is_the_variable_then_settings_then_portuguese() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferencias.json");
        let env = Env::empty();
        assert_eq!(language(&env, &file), Lang::Portuguese);
        std::fs::write(&file, r#"{"language":"en"}"#).unwrap();
        assert_eq!(language(&env, &file), Lang::English);
        let env = Env::empty().with(lang::ENV_LANG, "pt-BR");
        assert_eq!(language(&env, &file), Lang::Portuguese);
    }
}
