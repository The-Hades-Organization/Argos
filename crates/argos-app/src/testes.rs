//! Real interaction tests: the whole window in gpui's `TestAppContext`, with simulated keys and mouse, over the demo
//! source (deterministic). Each command the app sends to the source is recorded to be checked.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use argos_core::estado::Escolha;
use gpui::{
    AppContext, Entity, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, point, px, size,
};

use crate::acoes;
use crate::app::Argos;
use crate::estado::{Area, EstadoDoApp, Teclado};
use crate::fonte::{Cenario, Comando, Fonte, FonteDemo, ModeloDoApp, Passo, TelaDoTerminal};
use crate::telas::canvas::camera;
use crate::tema::{self, ModoTema};

mod embed;
mod interacao;
mod supervisor;

/// Fixed now of the demos (the same of the captures).
const AGORA: i64 = 1_797_847_200_000;

/// The demo, recording what the app asks for.
struct Gravadora {
    dentro: FonteDemo,
    enviados: Rc<RefCell<Vec<Comando>>>,
}

impl Fonte for Gravadora {
    fn modelo(&self) -> &ModeloDoApp {
        self.dentro.modelo()
    }
    fn tela(&self, sessao: &str) -> Option<TelaDoTerminal> {
        self.dentro.tela(sessao)
    }
    fn enviar(&mut self, c: Comando) {
        self.enviados.borrow_mut().push(c.clone());
        self.dentro.enviar(c);
    }
    fn passo(&mut self, agora_ms: i64) -> Passo {
        self.dentro.passo(agora_ms)
    }
    fn ao_acordar(&mut self, f: Arc<dyn Fn() + Send + Sync>) {
        self.dentro.ao_acordar(f);
    }
}

pub(crate) struct Janela<'a> {
    pub argos: Entity<Argos>,
    pub cx: &'a mut VisualTestContext,
    pub enviados: Rc<RefCell<Vec<Comando>>>,
}

/// Opens the 1440 × 900 window over a source.
pub(crate) fn abrir_com(
    cx: &mut TestAppContext,
    fonte: Box<dyn Fonte>,
) -> (Entity<Argos>, &mut VisualTestContext) {
    cx.update(|cx| {
        tema::instalar(cx, ModoTema::Escuro);
        acoes::registrar_teclas(cx);
    });
    let mut slot = None;
    let (_, vcx) = cx.add_window_view(|window, cx| {
        let a = cx.new(|cx| Argos::new(EstadoDoApp::default(), fonte, window, cx));
        slot = Some(a.clone());
        gpui_component::Root::new(a, window, cx)
    });
    vcx.simulate_resize(size(px(1440.0), px(900.0)));
    let argos = slot.expect("janela aberta");
    andar(vcx, 300);
    (argos, vcx)
}

fn abrir(cx: &mut TestAppContext, c: Cenario) -> Janela<'_> {
    let enviados = Rc::new(RefCell::new(Vec::new()));
    let f = Gravadora {
        dentro: FonteDemo::nova(c, AGORA),
        enviados: enviados.clone(),
    };
    let (argos, cx) = abrir_com(cx, Box::new(f));
    Janela {
        argos,
        cx,
        enviados,
    }
}

/// Lets the clock of the window run for `ms` (33 ms frames) and draws.
pub(crate) fn andar(cx: &mut VisualTestContext, ms: u64) {
    let mut feito = 0;
    while feito < ms {
        cx.executor().advance_clock(Duration::from_millis(33));
        cx.run_until_parked();
        feito += 33;
    }
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

impl Janela<'_> {
    fn ler<R>(&mut self, f: impl FnOnce(&Argos) -> R) -> R {
        self.argos.read_with(&*self.cx, |a, _| f(a))
    }

    fn teclas(&mut self, t: &str) {
        self.cx.simulate_keystrokes(t);
        andar(self.cx, 100);
    }

    fn enviados(&self) -> Vec<Comando> {
        self.enviados.borrow().clone()
    }

    fn limpar(&self) {
        self.enviados.borrow_mut().clear();
    }

    /// Point of the window for a point of the canvas.
    fn na_janela(&mut self, x: f32, y: f32) -> Point<Pixels> {
        self.ler(|a| {
            let c = &a.estado.canvas;
            let (lx, ly) = camera::para_tela(&c.camera, c.area, argos_core::canvas::Ponto { x, y });
            point(px(lx + c.origem.0), px(ly + c.origem.1))
        })
    }

    /// Box (as shown) of the node of the session.
    fn caixa_do_no(&mut self, sessao: &str) -> argos_core::canvas::Retangulo {
        self.ler(|a| {
            a.estado
                .canvas
                .caixa_do_agente(sessao)
                .expect("nó no canvas")
        })
    }

    /// An empty point of the canvas area (away from any node).
    fn ponto_vazio(&mut self) -> Point<Pixels> {
        self.ler(|a| {
            let c = &a.estado.canvas;
            let e = c.exibicao();
            for i in 1..40 {
                for j in 1..30 {
                    let (lx, ly) = (i as f32 * 25.0, 80.0 + j as f32 * 25.0);
                    if lx > c.area.w - 40.0 || ly > c.area.h - 60.0 {
                        continue;
                    }
                    let p = camera::para_canvas(&c.camera, c.area, lx, ly);
                    let livre = e.nos.iter().all(|n| {
                        let r = n.caixa;
                        p.x < r.x - 30.0
                            || p.x > r.direita() + 30.0
                            || p.y < r.y - 30.0
                            || p.y > r.baixo() + 30.0
                    }) && e.quadros.iter().all(|q| {
                        let r = q.caixa;
                        p.x < r.x - 30.0
                            || p.x > r.direita() + 30.0
                            || p.y < r.y - 60.0
                            || p.y > r.baixo() + 30.0
                    });
                    if livre {
                        return point(px(lx + c.origem.0), px(ly + c.origem.1));
                    }
                }
            }
            panic!("sem ponto vazio no canvas");
        })
    }

    fn primeira_sessao(&mut self) -> String {
        self.ler(|a| {
            let m = a.fonte.modelo();
            m.vivos()
                .find(|x| a.estado.canvas.caixa_do_agente(x.id()).is_some())
                .map(|x| x.id().to_owned())
                .expect("um agente vivo no canvas")
        })
    }

    fn arrastar(&mut self, de: Point<Pixels>, para: Point<Pixels>) {
        self.arrastar_com(de, para, MouseButton::Left, Modifiers::default());
    }

    fn arrastar_com(
        &mut self,
        de: Point<Pixels>,
        para: Point<Pixels>,
        botao: MouseButton,
        mods: Modifiers,
    ) {
        self.cx.simulate_mouse_down(de, botao, mods);
        andar(self.cx, 33);
        let passos = 6;
        for i in 1..=passos {
            let f = i as f32 / passos as f32;
            let p = point(de.x + (para.x - de.x) * f, de.y + (para.y - de.y) * f);
            self.cx.simulate_event(gpui::MouseMoveEvent {
                position: p,
                pressed_button: Some(botao),
                modifiers: mods,
            });
            andar(self.cx, 33);
        }
        self.cx.simulate_mouse_up(para, botao, mods);
        andar(self.cx, 66);
    }
}

#[gpui::test]
fn pan_pelo_botao_do_meio_move_a_camera(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let antes = j.ler(|a| a.estado.canvas.camera);
    let de = j.ponto_vazio();
    let para = point(de.x + px(120.0), de.y + px(60.0));
    j.arrastar_com(de, para, MouseButton::Middle, Modifiers::default());
    let depois = j.ler(|a| a.estado.canvas.camera);
    assert!(
        (antes.centro.x - depois.centro.x - 120.0 / antes.zoom).abs() < 2.0,
        "{antes:?} → {depois:?}"
    );
    assert!((antes.centro.y - depois.centro.y - 60.0 / antes.zoom).abs() < 2.0);
    assert!(
        !j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::GravarCanvas(_))),
        "pan não grava o canvas"
    );
}

#[gpui::test]
fn zoom_com_ctrl_e_roda_aproxima_e_afasta(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let z0 = j.ler(|a| a.estado.canvas.camera.zoom);
    let p = j.ponto_vazio();
    let rodar = |j: &mut Janela, dy: f32| {
        j.cx.simulate_event(ScrollEvent {
            position: p,
            delta: ScrollDelta::Pixels(point(px(0.0), px(dy))),
            modifiers: Modifiers {
                control: true,
                ..Default::default()
            },
            ..Default::default()
        });
        andar(j.cx, 66);
    };
    // in gpui, the wheel up comes with a positive y
    rodar(&mut j, 120.0);
    let z1 = j.ler(|a| a.estado.canvas.camera.zoom);
    assert!(z1 > z0, "rodar para cima com Ctrl aproxima: {z0} → {z1}");
    rodar(&mut j, -240.0);
    let z2 = j.ler(|a| a.estado.canvas.camera.zoom);
    assert!(z2 < z1, "rodar para baixo afasta: {z1} → {z2}");
}

#[gpui::test]
fn arrastar_no_pelo_cabecalho_move_e_grava(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let s = j.primeira_sessao();
    let r = j.caixa_do_no(&s);
    let id = j.ler(|a| a.estado.canvas.canvas.no_da_sessao(&s).unwrap().id.clone());
    let pos0 = j.ler(|a| a.estado.canvas.canvas.no(&id).unwrap().pos);
    let de = j.na_janela(r.x + 60.0, r.y + 10.0);
    let para = point(de.x + px(90.0), de.y + px(45.0));
    j.arrastar(de, para);
    let zoom = j.ler(|a| a.estado.canvas.camera.zoom);
    let pos1 = j.ler(|a| a.estado.canvas.canvas.no(&id).unwrap().pos);
    assert!(
        (pos1.x - pos0.x - 90.0 / zoom).abs() < 2.0,
        "{pos0:?} → {pos1:?}"
    );
    assert!((pos1.y - pos0.y - 45.0 / zoom).abs() < 2.0);
    let gravou = j.enviados().into_iter().find_map(|c| match c {
        Comando::GravarCanvas(c) => Some(c),
        _ => None,
    });
    let gravou = gravou.expect("soltar o nó grava o canvas");
    assert_eq!(gravou.no(&id).unwrap().pos, pos1);
}

#[gpui::test]
fn teclado_no_terminal_manda_as_teclas_e_ctrl_colchete_devolve(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let s = j.primeira_sessao();
    let r = j.caixa_do_no(&s);
    // the middle of the node is the terminal
    let p = j.na_janela(r.x + r.w / 2.0, r.y + r.h / 2.0);
    j.cx.simulate_click(p, Modifiers::default());
    andar(j.cx, 100);
    assert_eq!(
        j.ler(|a| a.estado.teclado.clone()),
        Teclado::Terminal { agente: s.clone() },
        "clicar no terminal dá o teclado a ele"
    );
    j.limpar();
    j.teclas("home end pageup pagedown delete a escape");
    let bytes: Vec<u8> = j
        .enviados()
        .into_iter()
        .filter_map(|c| match c {
            Comando::Escrever { sessao, bytes } if sessao == s => Some(bytes),
            _ => None,
        })
        .flatten()
        .collect();
    assert_eq!(
        bytes,
        b"\x1b[H\x1b[F\x1b[5~\x1b[6~\x1b[3~a\x1b".to_vec(),
        "Home, End, PgUp, PgDn, Delete, letra e Esc vão ao agente"
    );
    assert_eq!(
        j.ler(|a| a.estado.area),
        Area::Canvas,
        "Esc fica com o agente"
    );
    j.teclas("ctrl-]");
    assert_eq!(j.ler(|a| a.estado.teclado.clone()), Teclado::Argos);
    j.limpar();
    j.teclas("x");
    assert!(
        !j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::Escrever { .. })),
        "depois de Ctrl+], a tecla não vai mais ao terminal"
    );
}

#[gpui::test]
fn prompt_do_no_enter_quebra_ctrl_enter_envia_esc_fecha(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let s = j.primeira_sessao();
    j.cx.update(|_, cx| {
        j.argos.update(cx, |a, cx| {
            a.estado.canvas.selecionado = Some(s.clone());
            cx.notify();
        })
    });
    andar(j.cx, 66);
    j.teclas("p");
    assert_eq!(j.ler(|a| a.estado.canvas.prompt.clone()), Some(s.clone()));
    j.cx.simulate_input("linha um");
    j.teclas("enter");
    j.cx.simulate_input("linha dois");
    andar(j.cx, 66);
    assert!(
        !j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::MandarPrompt { .. })),
        "Enter quebra a linha, não envia"
    );
    j.teclas("ctrl-enter");
    let enviados = j.enviados();
    let texto = enviados.iter().find_map(|c| match c {
        Comando::MandarPrompt { sessao, texto } if *sessao == s => Some(texto.clone()),
        _ => None,
    });
    assert_eq!(texto.as_deref(), Some("linha um\nlinha dois"));
    j.teclas("p");
    assert!(j.ler(|a| a.estado.canvas.prompt.is_some()));
    j.cx.simulate_input("não vai");
    j.teclas("escape");
    assert_eq!(j.ler(|a| a.estado.canvas.prompt.clone()), None, "Esc fecha");
    assert_eq!(
        j.enviados()
            .iter()
            .filter(|c| matches!(c, Comando::MandarPrompt { .. }))
            .count(),
        1,
        "Esc não envia"
    );
}

#[gpui::test]
fn decisoes_j_k_enter_e_numeros(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::Padrao);
    let n = j.ler(|a| a.estado.coluna.decisoes.len());
    assert!(n >= 3, "o cenário padrão tem decisões: {n}");
    let aberta0 = j.ler(|a| a.estado.coluna.aberta);
    j.teclas("j");
    assert_eq!(
        j.ler(|a| a.estado.coluna.aberta),
        aberta0 + 1,
        "J passa para a próxima"
    );
    j.teclas("k");
    assert_eq!(j.ler(|a| a.estado.coluna.aberta), aberta0, "K volta");
    // Enter accepts the recommended option of the open one
    let id = j.ler(|a| a.estado.coluna.decisoes[a.estado.coluna.aberta].id.clone());
    j.limpar();
    j.teclas("enter");
    let respondeu = j.enviados().into_iter().any(|c| match c {
        Comando::Responder { pendencia, .. } => pendencia == id,
        Comando::DecidirProposta { proposta, escolha } => {
            proposta == id && escolha == Escolha::Aceitar
        }
        _ => false,
    });
    assert!(
        respondeu,
        "Enter responde a decisão aberta {id}: {:?}",
        j.enviados()
    );
    andar(j.cx, 200);
    assert!(
        !j.ler(|a| a.estado.coluna.decisoes.iter().any(|d| d.id == id)),
        "respondida sai da caixa"
    );
    // a number chooses the option by index
    j.limpar();
    j.teclas("2");
    let escolheu = j.enviados().into_iter().find_map(|c| match c {
        Comando::Responder { escolha, .. } => Some(escolha),
        Comando::DecidirProposta { escolha, .. } => Some(escolha),
        _ => None,
    });
    assert!(
        escolheu.is_some(),
        "2 escolhe a segunda opção: {:?}",
        j.enviados()
    );
}

#[gpui::test]
fn recrutar_r_filtra_tab_edita_enter_recruta(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    j.teclas("r");
    assert!(j.ler(|a| a.estado.recrutar.aberto), "R abre o lançador");
    j.cx.simulate_input("sh");
    andar(j.cx, 66);
    j.teclas("tab");
    assert!(
        j.ler(|a| a.estado.recrutar.aberto),
        "Tab edita, não recruta"
    );
    assert!(
        !j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::Recrutar(_))),
        "Tab não recruta"
    );
    j.teclas("escape");
    assert!(!j.ler(|a| a.estado.recrutar.aberto), "Esc fecha o lançador");
    j.teclas("r");
    j.cx.simulate_input("sh");
    andar(j.cx, 66);
    j.teclas("enter");
    let p = j.enviados().into_iter().find_map(|c| match c {
        Comando::Recrutar(p) => Some(p),
        _ => None,
    });
    let p = p.expect("R, duas letras e Enter recrutam");
    assert_eq!(p.adaptador, "shell");
    assert!(!j.ler(|a| a.estado.recrutar.aberto), "recrutou e fechou");
}

#[gpui::test]
fn foco_f_abre_e_esc_volta_na_mesma_camera(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let s = j.primeira_sessao();
    j.cx.update(|_, cx| {
        j.argos.update(cx, |a, cx| {
            a.estado.canvas.selecionado = Some(s.clone());
            cx.notify();
        })
    });
    andar(j.cx, 66);
    let cam = j.ler(|a| a.estado.canvas.camera);
    j.teclas("f");
    assert_eq!(j.ler(|a| a.estado.area), Area::Foco);
    assert_eq!(j.ler(|a| a.estado.foco.agente.clone()), Some(s.clone()));
    // focus shows the larger terminal: it decides the size of the PTY
    andar(j.cx, 200);
    let do_foco = j.enviados().into_iter().rev().find_map(|c| match c {
        Comando::Redimensionar {
            sessao,
            colunas,
            linhas,
        } if sessao == s => Some((colunas, linhas)),
        _ => None,
    });
    assert!(do_foco.is_some(), "o foco pede o tamanho dele");
    j.limpar();
    j.teclas("escape");
    assert_eq!(j.ler(|a| a.estado.area), Area::Canvas);
    assert_eq!(
        j.ler(|a| a.estado.canvas.camera),
        cam,
        "volta no mesmo enquadramento"
    );
    andar(j.cx, 100);
    assert!(
        j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::Redimensionar { sessao, .. } if *sessao == s)),
        "ao voltar, o nó pede o tamanho dele de novo"
    );
}

/// Enter "confirms" a row in many apps. Here it must not approve what an agent is asking for.
#[gpui::test]
fn the_keyboard_in_settings_never_answers_an_agent(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::Padrao);
    assert!(j.ler(|a| !a.estado.coluna.decisoes.is_empty()));
    j.argos.update(j.cx, |a, cx| {
        a.estado.ir_para(crate::componentes::Destino::Configuracao);
        cx.notify();
    });
    andar(j.cx, 66);
    j.limpar();
    j.teclas("down enter 1 tab enter 2");
    let answered = j.enviados().into_iter().any(|c| {
        matches!(
            c,
            Comando::Responder { .. } | Comando::DecidirProposta { .. }
        )
    });
    assert!(!answered);
}

#[gpui::test]
fn settings_change_with_the_arrows_and_are_saved(cx: &mut TestAppContext) {
    use argos_core::preferences::Preferences;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("preferencias.json");
    std::fs::write(&file, r#"{"foco_sessao_recolhida": true}"#).unwrap();
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let f = file.clone();
    j.argos.update(j.cx, |a, cx| {
        a.estado.settings.file = Some(f);
        a.estado.ir_para(crate::componentes::Destino::Configuracao);
        cx.notify();
    });
    andar(j.cx, 66);
    j.limpar();
    // The theme starts dark in the tests; right is light.
    j.teclas("right");
    assert!(!j.cx.update(|_, cx| tema::tema(cx).escuro));
    // Two rows down, the coordinator.
    j.teclas("down down right");
    let chosen = j.enviados().into_iter().find_map(|c| match c {
        Comando::UseCoordinator { adapter } => Some(adapter),
        _ => None,
    });
    let chosen = chosen.expect("right picks another coordinator");
    // One more, the daily limit: from none to the first one offered.
    j.teclas("down right");
    assert_eq!(j.ler(|a| a.estado.barra.limite_usd), Some(5.0));
    andar(j.cx, 100);
    let p = Preferences::load(&file);
    assert_eq!(p.theme.as_deref(), Some("light"));
    assert_eq!(p.coordinator, Some(chosen));
    assert_eq!(p.daily_limit_usd, Some(5.0));
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("foco_sessao_recolhida"),
        "the other keys stay"
    );
    assert_eq!(j.ler(|a| a.estado.settings.error.clone()), None);
    j.teclas("escape");
    assert_eq!(j.ler(|a| a.estado.area), Area::Canvas);
}

#[gpui::test]
fn the_language_changes_on_the_spot_and_is_saved(cx: &mut TestAppContext) {
    use crate::telas::settings::{Set, apply};
    use argos_core::lang::{Lang, set_for_this_thread, tr};
    // From here on the language belongs to this thread, and the other tests keep theirs.
    set_for_this_thread(Some(Lang::Portuguese));
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("preferencias.json");
    let j = abrir(cx, Cenario::NinguemEsperando);
    let f = file.clone();
    j.cx.update(|window, cx| {
        j.argos.update(cx, |a, cx| {
            a.estado.settings.file = Some(f);
            apply(a, Set::Language(Lang::English), window, cx);
        });
    });
    andar(j.cx, 100);
    assert_eq!(tr("yes", "sim"), "yes");
    let p = argos_core::preferences::Preferences::load(&file);
    assert_eq!(p.language(), Some(Lang::English));
    set_for_this_thread(None);
}

/// The window's root has the keyboard, so the shortcuts work.
fn root_has_the_keyboard(j: &mut Janela) -> bool {
    use gpui::Focusable;
    let root = j.cx.read(|cx| j.argos.focus_handle(cx));
    j.cx.update(|window, _| root.is_focused(window))
}

/// Outside Settings, Enter on a button that Tab reached presses the button. It must not also answer whoever waits.
#[gpui::test]
fn enter_on_a_button_reached_by_tab_only_presses_that_button(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::Padrao);
    assert!(j.ler(|a| !a.estado.coluna.decisoes.is_empty()));
    j.limpar();
    // The rail comes first: the canvas, and then Squads.
    j.teclas("tab tab");
    assert!(!root_has_the_keyboard(&mut j), "Tab reaches the buttons");
    j.teclas("enter");
    j.cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    andar(j.cx, 66);
    assert_eq!(j.ler(|a| a.estado.area), Area::Squads, "it was pressed");
    let answered = j.enviados().into_iter().any(|c| {
        matches!(
            c,
            Comando::Responder { .. } | Comando::DecidirProposta { .. } | Comando::Recrutar(_)
        )
    });
    assert!(!answered, "{:?}", j.enviados());
}

/// The same in Squads, where Enter has a meaning of its own: here it would summon.
#[gpui::test]
fn enter_on_a_button_in_squads_does_not_summon(cx: &mut TestAppContext) {
    use crate::telas::squads::modelo::Fase;
    let mut j = abrir(cx, Cenario::Padrao);
    let loose = |a: &mut Argos| {
        a.estado.ir_para(crate::componentes::Destino::Squads);
        *a.estado.squads.fase_mut() = Fase::Solto {
            id: "x".into(),
            tarefa: "y".into(),
        };
    };
    // The demo answers at once, so the phase has moved on by then: what counts is what was sent.
    let summons = |j: &Janela<'_>| {
        j.enviados()
            .iter()
            .any(|c| matches!(c, Comando::Convocar { .. }))
    };
    j.argos.update(j.cx, |a, cx| {
        loose(a);
        cx.notify();
    });
    andar(j.cx, 66);
    j.teclas("tab");
    assert!(!root_has_the_keyboard(&mut j));
    j.teclas("enter");
    assert!(!summons(&j), "only the button");

    // With the keyboard on the screen itself, it does.
    j.cx.update(|window, cx| {
        let root = gpui::Focusable::focus_handle(&j.argos, cx);
        window.focus(&root, cx);
        j.argos.update(cx, |a, cx| {
            loose(a);
            cx.notify();
        });
    });
    andar(j.cx, 66);
    j.teclas("enter");
    assert!(summons(&j));
}

/// A click presses a button without leaving the keyboard on it: J, K and Enter go on answering.
#[gpui::test]
fn a_click_on_a_button_leaves_the_keyboard_with_the_shortcuts(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::Padrao);
    let mut y = 20.0;
    while j.ler(|a| a.estado.area) == Area::Canvas && y < 600.0 {
        j.cx.simulate_click(point(px(24.0), px(y)), Modifiers::default());
        andar(j.cx, 66);
        y += 16.0;
    }
    assert_ne!(j.ler(|a| a.estado.area), Area::Canvas, "the rail was hit");
    assert!(root_has_the_keyboard(&mut j));
}

/// What the app asked the team for, in order.
fn requests_to_the_team(j: &Janela) -> Vec<String> {
    j.enviados()
        .iter()
        .filter_map(|c| match c {
            Comando::PedirAoTime { texto } => Some(texto.clone()),
            _ => None,
        })
        .collect()
}

fn text_of_the_request(j: &mut Janela) -> String {
    let a = j.argos.clone();
    j.cx.read(|cx| a.read(cx).campo_do_coordenador.read(cx).texto(cx))
}

/// The request to the team is a chat box: Enter sends, Shift+Enter breaks the line, Ctrl+Enter also sends, and Enter
/// with nothing written does nothing.
#[gpui::test]
fn the_request_to_the_team_sends_with_enter(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    j.limpar();
    j.teclas("/");
    assert_eq!(
        j.ler(|a| a.estado.teclado.clone()),
        Teclado::CampoDoCoordenador
    );
    j.cx.simulate_input("line one");
    j.teclas("shift-enter");
    j.cx.simulate_input("line two");
    andar(j.cx, 66);
    assert!(
        requests_to_the_team(&j).is_empty(),
        "Shift+Enter breaks the line"
    );
    j.teclas("enter");
    assert_eq!(requests_to_the_team(&j), ["line one\nline two"]);
    assert_eq!(text_of_the_request(&mut j), "", "the box empties");
    j.teclas("enter");
    assert_eq!(
        requests_to_the_team(&j).len(),
        1,
        "Enter with nothing does nothing"
    );
    assert_eq!(text_of_the_request(&mut j), "", "and adds no blank line");
    j.cx.simulate_input("again");
    j.teclas("ctrl-enter");
    assert_eq!(requests_to_the_team(&j), ["line one\nline two", "again"]);
}

/// A click anywhere in the box (its icon, the space under the line) gives it the keyboard, not only on the line of
/// text.
#[gpui::test]
fn a_click_anywhere_in_the_request_box_focuses_it(cx: &mut TestAppContext) {
    let mut j = abrir(cx, Cenario::NinguemEsperando);
    let fora = j.ponto_vazio();
    // The line of text, the icon, and the empty space at the bottom of the box (56 px high with one line of text).
    for (x, y, onde) in [
        (250.0, 62.0, "text"),
        (88.0, 60.0, "icon"),
        (250.0, 92.0, "bottom"),
    ] {
        j.cx.simulate_click(fora, Modifiers::default());
        andar(j.cx, 66);
        assert!(
            root_has_the_keyboard(&mut j),
            "{onde}: the canvas has the keyboard first"
        );
        j.cx.simulate_click(point(px(x), px(y)), Modifiers::default());
        andar(j.cx, 66);
        assert_eq!(
            j.ler(|a| a.estado.teclado.clone()),
            Teclado::CampoDoCoordenador,
            "{onde}"
        );
        j.cx.simulate_input("x");
        andar(j.cx, 66);
        assert_eq!(
            text_of_the_request(&mut j),
            "x",
            "{onde}: what is typed goes in"
        );
        j.cx.update(|window, cx| {
            j.argos.update(cx, |a, cx| {
                a.campo_do_coordenador
                    .update(cx, |c, cx| c.definir_texto("", window, cx))
            })
        });
    }
}
