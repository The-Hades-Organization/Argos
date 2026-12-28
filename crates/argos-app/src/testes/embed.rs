//! Argos inside a host like the Hades panel: a 220 px rail on the left, a root with the host's own keys (which writes
//! down everything that reaches it) and the theme the host installed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Styled, TestAppContext, Window, div, point, px, size,
};
use hades_ui::{FerramentaEmbutida, ThemeMode};

use super::{AGORA, Gravadora, Janela, andar};
use crate::embed::EmbeddedArgos;
use crate::estado::{Area, Teclado};
use crate::fonte::{Cenario, Fonte, FonteDemo, ModeloDoApp, Passo, TelaDoTerminal};
use crate::telas::canvas::camera;
use crate::tema;

/// The recording demo, which tells when it is dropped.
struct Watched {
    inner: Gravadora,
    dropped: Rc<Cell<bool>>,
}

impl Fonte for Watched {
    fn modelo(&self) -> &ModeloDoApp {
        self.inner.modelo()
    }
    fn tela(&self, sessao: &str) -> Option<TelaDoTerminal> {
        self.inner.tela(sessao)
    }
    fn enviar(&mut self, c: crate::fonte::Comando) {
        self.inner.enviar(c);
    }
    fn passo(&mut self, agora_ms: i64) -> Passo {
        self.inner.passo(agora_ms)
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        self.dropped.set(true);
    }
}

/// The key as `simulate_keystrokes` writes it (`ctrl-shift-t`).
fn key(k: &gpui::Keystroke) -> String {
    let m = &k.modifiers;
    let mut s = String::new();
    for (on, name) in [(m.control, "ctrl-"), (m.alt, "alt-"), (m.shift, "shift-")] {
        if on {
            s.push_str(name);
        }
    }
    s + &k.key
}

struct Host {
    embedded: Option<Entity<EmbeddedArgos>>,
    screen: &'static str,
    focus: FocusHandle,
    keys: Rc<RefCell<Vec<String>>>,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Like the panel: when the view that had the focus goes away, the host takes it back.
        if window.focused(cx).is_none() {
            window.focus(&self.focus, cx);
        }
        let screen = self.screen;
        let body = self
            .embedded
            .clone()
            .map(|e| e.update(cx, |e, cx| e.render_tela(screen, window, cx)));
        let keys = self.keys.clone();
        div()
            .id("host")
            .track_focus(&self.focus)
            .on_key_down(move |ev: &KeyDownEvent, _, _| {
                keys.borrow_mut().push(key(&ev.keystroke));
            })
            .size_full()
            .flex()
            .child(div().w(px(220.0)).h_full())
            .child(div().flex_1().min_w_0().h_full().flex().children(body))
    }
}

struct Mounted<'a> {
    j: Janela<'a>,
    host: Entity<Host>,
    keys: Rc<RefCell<Vec<String>>>,
    dropped: Rc<Cell<bool>>,
}

impl Mounted<'_> {
    /// The keys that reached the host since the last call.
    fn reached_host(&self) -> Vec<String> {
        std::mem::take(&mut *self.keys.borrow_mut())
    }
}

fn mount(cx: &mut TestAppContext, c: Cenario, mode: ThemeMode) -> Mounted<'_> {
    cx.update(|cx| hades_ui::init(cx, mode));
    let enviados = Rc::new(RefCell::new(Vec::new()));
    let dropped = Rc::new(Cell::new(false));
    let keys = Rc::new(RefCell::new(Vec::new()));
    let source = Watched {
        inner: Gravadora {
            dentro: FonteDemo::nova(c, AGORA),
            enviados: enviados.clone(),
        },
        dropped: dropped.clone(),
    };
    let mut slot = None;
    let k = keys.clone();
    let (host, vcx) = cx.add_window_view(|window, cx| {
        let e = cx.new(|cx| EmbeddedArgos::with_source(Box::new(source), None, window, cx));
        cx.observe(&e, |_, _, cx| cx.notify()).detach();
        slot = Some(e.read(cx).argos().clone());
        Host {
            embedded: Some(e),
            screen: "canvas",
            focus: cx.focus_handle(),
            keys: k,
        }
    });
    vcx.simulate_resize(size(px(1440.0), px(900.0)));
    let argos = slot.expect("embedded Argos");
    andar(vcx, 300);
    Mounted {
        j: Janela {
            argos,
            cx: vcx,
            enviados,
        },
        host,
        keys,
        dropped,
    }
}

#[gpui::test]
fn argos_keys_stay_in_it_and_the_host_keys_reach_the_host(cx: &mut TestAppContext) {
    let mut m = mount(cx, Cenario::Padrao, ThemeMode::Dark);
    let open0 = m.j.ler(|a| a.estado.coluna.aberta);
    m.j.teclas("j");
    assert_eq!(m.j.ler(|a| a.estado.coluna.aberta), open0 + 1, "J moves");
    assert!(m.reached_host().is_empty(), "J belongs to Argos");

    m.j.teclas("ctrl-k");
    assert_eq!(m.reached_host(), ["ctrl-k"], "Ctrl K reaches the host");
    m.j.teclas("ctrl-b");
    assert_eq!(m.reached_host(), ["ctrl-b"], "Ctrl B reaches the host");

    m.j.teclas("r");
    assert!(m.j.ler(|a| a.estado.recrutar.aberto), "R opens recruiting");
    m.reached_host();
    m.j.teclas("escape");
    assert!(
        !m.j.ler(|a| a.estado.recrutar.aberto),
        "Esc closes recruiting"
    );
    assert!(m.reached_host().is_empty(), "that Esc belongs to Argos");

    // With nothing to go back from (no node selected, no proposal in the conversation), Esc goes on to the host.
    m.j.argos
        .update(m.j.cx, |a, _| a.estado.canvas.limpar_selecao());
    let proposal =
        m.j.ler(|a| a.fonte.modelo().proposta_na_conversa().is_some());
    if !proposal {
        m.j.teclas("escape");
        assert_eq!(m.reached_host(), ["escape"]);
    }

    let dark = m.j.cx.update(|_, cx| hades_ui::is_dark(cx));
    m.j.teclas("ctrl-shift-t");
    assert_eq!(
        m.j.cx.update(|_, cx| hades_ui::is_dark(cx)),
        dark,
        "Argos does not switch the host's theme"
    );
    assert_eq!(m.reached_host(), ["ctrl-shift-t"]);
}

#[gpui::test]
fn typing_in_the_coordinator_field_is_not_a_shortcut(cx: &mut TestAppContext) {
    let mut m = mount(cx, Cenario::Padrao, ThemeMode::Dark);
    let e = m
        .host
        .read_with(&*m.j.cx, |h, _| h.embedded.clone().unwrap());
    m.j.cx.update(|window, cx| {
        e.update(cx, |e, cx| e.executar("coordenador.pedir", window, cx));
    });
    andar(m.j.cx, 66);
    assert_eq!(
        m.j.ler(|a| a.estado.teclado.clone()),
        Teclado::CampoDoCoordenador
    );
    let open0 = m.j.ler(|a| a.estado.coluna.aberta);
    m.j.teclas("j k r");
    assert_eq!(
        m.j.ler(|a| a.estado.coluna.aberta),
        open0,
        "letters are text"
    );
    assert!(!m.j.ler(|a| a.estado.recrutar.aberto));
    m.reached_host();
    m.j.teclas("ctrl-k");
    assert_eq!(
        m.reached_host(),
        ["ctrl-k"],
        "Ctrl K reaches the host while typing"
    );
}

#[gpui::test]
fn asking_the_team_from_the_host_brings_the_collapsed_column_back(cx: &mut TestAppContext) {
    let mut m = mount(cx, Cenario::Padrao, ThemeMode::Dark);
    let e = m
        .host
        .read_with(&*m.j.cx, |h, _| h.embedded.clone().unwrap());
    m.j.teclas("[");
    assert!(m.j.ler(|a| a.estado.coluna_recolhida));
    m.j.cx.update(|window, cx| {
        e.update(cx, |e, cx| e.executar("coordenador.pedir", window, cx));
    });
    andar(m.j.cx, 66);
    assert!(!m.j.ler(|a| a.estado.coluna_recolhida));
    assert_eq!(
        m.j.ler(|a| a.estado.teclado.clone()),
        Teclado::CampoDoCoordenador
    );
}

#[gpui::test]
fn the_mouse_works_on_the_canvas_beside_the_host_rail(cx: &mut TestAppContext) {
    let mut m = mount(cx, Cenario::NinguemEsperando, ThemeMode::Dark);
    let origin = m.j.ler(|a| a.estado.canvas.origem);
    assert!(
        origin.0 >= 220.0,
        "the canvas starts after the host's rail: {origin:?}"
    );
    // a click on a node's terminal gives it the keyboard, as in the own window; Ctrl+] gives it back
    andar(m.j.cx, 1500);
    assert_eq!(
        m.j.ler(|a| a.estado.canvas.detalhe),
        argos_core::canvas::Detalhe::Terminal
    );
    // the agent whose terminal is nearest the middle of the area, clear of the pills on top
    let (s, p) = m.j.ler(|a| {
        let c = &a.estado.canvas;
        let middle = (c.origem.0 + c.area.w / 2.0, c.origem.1 + c.area.h / 2.0);
        a.fonte
            .modelo()
            .vivos()
            .filter_map(|x| {
                let r = c.caixa_do_agente(x.id())?;
                let centre = argos_core::canvas::Ponto {
                    x: r.x + r.w / 2.0,
                    y: r.y + r.h / 2.0,
                };
                let (lx, ly) = camera::para_tela(&c.camera, c.area, centre);
                let p = (lx + c.origem.0, ly + c.origem.1);
                let d = (p.0 - middle.0).powi(2) + (p.1 - middle.1).powi(2);
                Some((d, x.id().to_owned(), point(px(p.0), px(p.1))))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, s, p)| (s, p))
            .expect("an agent on the canvas")
    });
    m.j.cx.simulate_click(p, gpui::Modifiers::default());
    andar(m.j.cx, 100);
    assert_eq!(
        m.j.ler(|a| a.estado.teclado.clone()),
        Teclado::Terminal { agente: s },
        "{p:?}"
    );
    m.j.teclas("ctrl-]");
    assert_eq!(m.j.ler(|a| a.estado.teclado.clone()), Teclado::Argos);
    // dragging the background with the middle button pans
    let before = m.j.ler(|a| a.estado.canvas.camera);
    let from = m.j.ponto_vazio();
    let to = point(from.x + px(120.0), from.y + px(60.0));
    m.j.arrastar_com(
        from,
        to,
        gpui::MouseButton::Middle,
        gpui::Modifiers::default(),
    );
    let after = m.j.ler(|a| a.estado.canvas.camera);
    assert!(
        (before.centro.x - after.centro.x - 120.0 / before.zoom).abs() < 2.0,
        "{before:?} → {after:?}"
    );
}

#[gpui::test]
fn opens_on_a_legible_agent_even_with_many(cx: &mut TestAppContext) {
    for c in [Cenario::Muitos, Cenario::NinguemEsperando, Cenario::Padrao] {
        let mut m = mount(cx, c, ThemeMode::Dark);
        andar(m.j.cx, 1500);
        let (detail, framed) =
            m.j.ler(|a| (a.estado.canvas.detalhe, a.estado.canvas.enquadrado.clone()));
        assert_eq!(detail, argos_core::canvas::Detalhe::Terminal, "{c:?}");
        assert!(framed.is_some(), "{c:?}: an agent is framed");
    }
}

#[gpui::test]
fn the_host_screen_takes_argos_and_does_not_undo_moving_inside(cx: &mut TestAppContext) {
    let mut m = mount(cx, Cenario::Padrao, ThemeMode::Dark);
    m.host.update(m.j.cx, |h, cx| {
        h.screen = "historico";
        cx.notify();
    });
    andar(m.j.cx, 66);
    assert_eq!(m.j.ler(|a| a.estado.area), Area::Historico);
    // inside, Argos goes to the squads; the host keeps asking for history and does not pull it back, and Argos
    // tells it, for the host's rail to highlight the squads
    let e = m
        .host
        .read_with(&*m.j.cx, |h, _| h.embedded.clone().unwrap());
    let notified = Rc::new(Cell::new(0));
    let n = notified.clone();
    let _watch =
        m.j.cx
            .update(|_, cx| cx.observe(&e, move |_, _| n.set(n.get() + 1)));
    m.j.argos.update(m.j.cx, |a, cx| {
        a.estado.ir_para(crate::componentes::Destino::Squads);
        cx.notify();
    });
    andar(m.j.cx, 66);
    assert_eq!(m.j.ler(|a| a.estado.area), Area::Squads);
    assert_eq!(
        m.j.cx.update(|_, cx| e.read(cx).current_screen(cx)),
        "squads"
    );
    assert!(notified.get() > 0, "a new screen notifies the host");
    m.host.update(m.j.cx, |h, cx| {
        h.screen = "settings";
        cx.notify();
    });
    andar(m.j.cx, 66);
    assert_eq!(m.j.ler(|a| a.estado.area), Area::Settings);
    assert!(m.j.ler(|a| a.estado.settings.theme_from_host));
}

#[gpui::test]
fn follows_the_host_theme_without_touching_it(cx: &mut TestAppContext) {
    let mut m = mount(cx, Cenario::Padrao, ThemeMode::Light);
    let read = |m: &mut Mounted| {
        m.j.cx.update(|_, cx| {
            (
                tema::tema(cx).escuro,
                gpui_component::Theme::global(cx).ring,
                hades_ui::palette(cx).primary,
            )
        })
    };
    let (dark, ring, primary) = read(&mut m);
    assert!(!dark, "light, like the host");
    assert_eq!(ring, primary, "the gpui-component ring stays the host's");
    m.j.cx.update(|_, cx| {
        hades_ui::toggle_mode(cx);
    });
    andar(m.j.cx, 66);
    let (dark, ring, primary) = read(&mut m);
    assert!(dark, "the host switched to dark and Argos went along");
    assert_eq!(ring, primary);
}

#[gpui::test]
fn dropping_the_view_drops_argos_and_its_source(cx: &mut TestAppContext) {
    let m = mount(cx, Cenario::Padrao, ThemeMode::Dark);
    let weak = m.j.argos.downgrade();
    assert!(!m.dropped.get());
    let Mounted {
        j, host, dropped, ..
    } = m;
    let Janela { argos, cx: vcx, .. } = j;
    drop(argos);
    host.update(vcx, |h, cx| {
        h.embedded = None;
        cx.notify();
    });
    andar(vcx, 100);
    assert!(weak.upgrade().is_none(), "nothing holds Argos");
    assert!(
        dropped.get(),
        "the source was dropped (the connection closes)"
    );
    // the host keeps its own keys
    vcx.simulate_keystrokes("ctrl-k");
    vcx.run_until_parked();
    let reached = host.read_with(&*vcx, |h, _| h.keys.borrow().clone());
    assert!(reached.contains(&"ctrl-k".to_owned()), "{reached:?}");
}
