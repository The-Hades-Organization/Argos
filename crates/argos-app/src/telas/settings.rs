//! Settings: opens in place of the canvas, with the coordinator column beside it. One row per choice, applied on the
//! spot and kept in `<state>/preferencias.json`. `↑ ↓` pick the row, `← →` change it, `Esc` goes back to the canvas.
//!
//! What the start of the app fixed (`ARGOS_COORDENADOR`, `ARGOS_MOVIMENTO=0`, `ARGOS_LANG`) wins over the file, and its row says so.

use argos_core::tr;
use argos_core::trf;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use argos_core::caminhos::Caminhos;
use argos_core::lang::{self, Lang};
use argos_core::preferences::{self, Preferences};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::IconName;
use serde_json::Value;

use crate::app::Argos;
use crate::componentes::comum::{ComEstilo, coluna, dica_de_teclas, fio, linha};
use crate::componentes::{Botao, Tamanho};
use crate::estado::{Area, EstadoDoApp};
use crate::fonte::{COORDENADOR_PADRAO, Comando, ENV_COORDENADOR};
use crate::modelo::formato;
use crate::tema::{self, ModoTema, Tema, fonte, movimento, tema, tipo};

/// Daily limits offered, in US$. One written by hand in the file joins them.
const LIMITS: [f64; 4] = [5.0, 10.0, 25.0, 50.0];

/// One setting, in the order of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Theme,
    Motion,
    Coordinator,
    DailyLimit,
    Language,
}

impl Row {
    pub const ALL: [Row; 5] = [
        Row::Theme,
        Row::Motion,
        Row::Coordinator,
        Row::DailyLimit,
        Row::Language,
    ];

    fn title(self) -> &'static str {
        match self {
            Row::Theme => tr("Theme", "Tema"),
            Row::Motion => tr("Motion", "Movimento"),
            Row::Coordinator => tr("Coordinator", "Coordenador"),
            Row::DailyLimit => tr("Daily cost limit", "Limite de custo por dia"),
            Row::Language => tr("Language", "Idioma"),
        }
    }

    fn about(self) -> &'static str {
        match self {
            Row::Theme => tr(
                "Ctrl+Shift+T switches between dark and light.",
                "Ctrl+Shift+T troca entre escuro e claro.",
            ),
            Row::Motion => tr(
                "Camera, the pulse of who waits for you and spinners.",
                "Câmera, pulso de quem espera você e giros.",
            ),
            Row::Coordinator => tr(
                "Adapter that takes what you ask the team. Applies to the next coordinator that starts.",
                "Adaptador que recebe o pedido ao time. Vale para o próximo coordenador que subir.",
            ),
            Row::DailyLimit => tr(
                "Above it, the status bar warns. No agent stops.",
                "Passou dele, a barra de estado avisa. Nenhum agente para.",
            ),
            Row::Language => tr(
                "Of the app, of the argos command and of the brief of the next coordinator.",
                "Do app, do comando argos e do brief do próximo coordenador.",
            ),
        }
    }
}

/// The line under the title of a row. Inside the Hades panel the theme row says whose theme it is.
fn about(e: &EstadoDoApp, row: Row) -> &'static str {
    if row == Row::Theme && e.settings.theme_from_host {
        return tr(
            "Follows the theme of the Hades panel. Change it there.",
            "Segue o tema do painel do Hades. Troque por lá.",
        );
    }
    row.about()
}

/// What a choice stores.
#[derive(Clone, Debug, PartialEq)]
pub enum Set {
    Theme(ModoTema),
    Motion(bool),
    Coordinator(String),
    DailyLimit(Option<f64>),
    Language(Lang),
}

impl Set {
    fn key(&self) -> &'static str {
        match self {
            Set::Theme(_) => preferences::THEME,
            Set::Motion(_) => preferences::MOTION,
            Set::Coordinator(_) => preferences::COORDINATOR,
            Set::DailyLimit(_) => preferences::DAILY_LIMIT_USD,
            Set::Language(_) => preferences::LANGUAGE,
        }
    }

    /// `Null` takes the key out of the file.
    fn value(&self) -> Value {
        match self {
            Set::Theme(m) => m.name().into(),
            Set::Motion(on) => (*on).into(),
            Set::Coordinator(id) => id.clone().into(),
            Set::DailyLimit(l) => l.map_or(Value::Null, Into::into),
            Set::Language(l) => l.code().into(),
        }
    }
}

/// One choice of a row.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: String,
    pub selected: bool,
    /// Why it cannot be picked.
    pub blocked: Option<String>,
    pub set: Set,
}

/// The Settings part of the app state.
#[derive(Clone, Debug, Default)]
pub struct SettingsState {
    pub prefs: Preferences,
    /// `preferencias.json`. `None` keeps nothing (the demo and the tests).
    pub file: Option<PathBuf>,
    /// Adapter fixed by `ARGOS_COORDENADOR`.
    pub coordinator_from_env: Option<String>,
    /// Language fixed by `ARGOS_LANG`.
    pub language_from_env: bool,
    /// Argos runs inside another window (the Hades panel), whose theme it follows and must not change.
    pub theme_from_host: bool,
    /// Folders shown at the foot: the configuration and the state.
    pub folders: Vec<PathBuf>,
    /// Row under the arrows.
    pub row: usize,
    /// Why the last change was not saved.
    pub error: Option<String>,
    /// Values still to write, by key: writes may run out of order, and the last value has to win.
    pending: Arc<Mutex<BTreeMap<&'static str, Value>>>,
}

impl SettingsState {
    /// Reads the preferences. With `keep` off, the changes last until the app closes.
    pub fn open(env: &argos_core::Env, keep: bool) -> Self {
        let paths = Caminhos::do_ambiente(env);
        let file = paths.preferencias();
        Self {
            prefs: Preferences::load(&file),
            file: keep.then_some(file),
            coordinator_from_env: env
                .get(ENV_COORDENADOR)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            language_from_env: lang::from_env(env).is_some(),
            folders: vec![paths.config.clone(), paths.estado.clone()],
            ..Self::default()
        }
    }

    /// The theme chosen before, if any.
    pub fn theme(&self) -> Option<ModoTema> {
        self.prefs.theme.as_deref().and_then(ModoTema::de_nome)
    }

    fn coordinator(&self) -> &str {
        self.coordinator_from_env
            .as_deref()
            .or(self.prefs.coordinator.as_deref())
            .unwrap_or(COORDENADOR_PADRAO)
    }
}

/// The choices of a row, in order.
pub fn choices(e: &EstadoDoApp, row: Row, theme: ModoTema) -> Vec<Choice> {
    let s = &e.settings;
    let choice = |label: &str, selected: bool, set: Set| Choice {
        label: label.to_owned(),
        selected,
        blocked: None,
        set,
    };
    match row {
        Row::Theme => [
            (ModoTema::Sistema, tr("System", "Do sistema")),
            (ModoTema::Escuro, tr("Dark", "Escuro")),
            (ModoTema::Claro, tr("Light", "Claro")),
        ]
        .into_iter()
        .map(|(m, label)| {
            let mut c = choice(label, m == theme, Set::Theme(m));
            if s.theme_from_host {
                c.blocked = Some(
                    tr(
                        "Follows the theme of the Hades panel",
                        "Segue o tema do painel do Hades",
                    )
                    .to_owned(),
                );
            }
            c
        })
        .collect(),
        Row::Motion => {
            let on = s.prefs.motion.unwrap_or(true) && !movimento::off_by_env();
            let mut v = vec![
                choice(tr("On", "Ligado"), on, Set::Motion(true)),
                choice(tr("Off", "Desligado"), !on, Set::Motion(false)),
            ];
            if movimento::off_by_env() {
                v[0].blocked = Some(
                    tr(
                        "Turned off by ARGOS_MOVIMENTO=0",
                        "Desligado por ARGOS_MOVIMENTO=0",
                    )
                    .to_owned(),
                );
            }
            v
        }
        Row::Coordinator => {
            let current = s.coordinator();
            let missing = &e.adaptadores.contexto.sem_programa;
            // A shell cannot coordinate: it does not read a request.
            let mut ids: Vec<String> = e
                .adaptadores
                .registro
                .iter()
                .flat_map(|r| r.entradas())
                .filter(|x| x.adaptador.is_some() && x.id != "shell")
                .map(|x| x.id.clone())
                .collect();
            if !ids.iter().any(|x| x == current) {
                ids.insert(0, current.to_owned());
            }
            ids.into_iter()
                .map(|id| {
                    let selected = id == current;
                    let mut c = choice(&id, selected, Set::Coordinator(id.clone()));
                    c.blocked = if s.coordinator_from_env.is_some() {
                        Some(trf!(
                            "Fixed by {ENV_COORDENADOR}",
                            "Fixado por {ENV_COORDENADOR}"
                        ))
                    } else if missing.contains(&id) && !selected {
                        Some(
                            tr(
                                "The program is not installed",
                                "O programa não está instalado",
                            )
                            .to_owned(),
                        )
                    } else {
                        None
                    };
                    c
                })
                .collect()
        }
        Row::DailyLimit => {
            let current = s.prefs.daily_limit_usd;
            let mut limits = LIMITS.to_vec();
            if let Some(l) = current
                && !limits.contains(&l)
            {
                limits.push(l);
                limits.sort_by(f64::total_cmp);
            }
            std::iter::once(choice(
                tr("No limit", "Sem limite"),
                current.is_none(),
                Set::DailyLimit(None),
            ))
            .chain(limits.into_iter().map(|l| {
                choice(
                    &formato::custo(l),
                    current == Some(l),
                    Set::DailyLimit(Some(l)),
                )
            }))
            .collect()
        }
        // Each language in its own words, so that whoever picked the wrong one finds the way back.
        Row::Language => [
            (Lang::English, "English"),
            (Lang::Portuguese, "Português (Brasil)"),
        ]
        .into_iter()
        .map(|(l, label)| {
            let mut c = choice(label, l == lang::current(), Set::Language(l));
            if s.language_from_env {
                c.blocked = Some(trf!("Fixed by {}", "Fixado por {}", lang::ENV_LANG));
            }
            c
        })
        .collect(),
    }
}

/// The choice `step` places away that can be picked, stopping at the ends.
fn neighbour(choices: &[Choice], step: i32) -> Option<&Choice> {
    let at = choices.iter().position(|c| c.selected)?;
    if step < 0 {
        choices[..at].iter().rev().find(|c| c.blocked.is_none())
    } else {
        choices[at + 1..].iter().find(|c| c.blocked.is_none())
    }
}

/// `↑ ↓`: another row.
pub fn move_row(a: &mut Argos, step: i32, cx: &mut Context<Argos>) {
    let s = &mut a.estado.settings;
    s.row = (s.row as i32 + step).clamp(0, Row::ALL.len() as i32 - 1) as usize;
    cx.notify();
}

/// `← →`: the next choice of the row, applied at once.
pub fn move_choice(a: &mut Argos, step: i32, window: &mut Window, cx: &mut Context<Argos>) {
    let row = Row::ALL[a.estado.settings.row.min(Row::ALL.len() - 1)];
    let list = choices(&a.estado, row, tema::modo(cx));
    if let Some(c) = neighbour(&list, step) {
        let set = c.set.clone();
        apply(a, set, window, cx);
    }
}

/// Applies a choice and saves it.
pub fn apply(a: &mut Argos, set: Set, window: &mut Window, cx: &mut Context<Argos>) {
    // Inside the Hades panel the theme is the panel's: changing it here would change the whole window.
    if matches!(set, Set::Theme(_)) && a.estado.settings.theme_from_host {
        return;
    }
    let prefs = &mut a.estado.settings.prefs;
    match &set {
        Set::Theme(m) => {
            prefs.theme = Some(m.name().to_owned());
            tema::aplicar_modo(cx, *m, window);
        }
        Set::Motion(on) => {
            prefs.motion = Some(*on);
            movimento::set(*on);
            a.estado.canvas.movimento = movimento::on();
        }
        Set::Coordinator(id) => {
            prefs.coordinator = Some(id.clone());
            a.fonte.enviar(Comando::UseCoordinator {
                adapter: id.clone(),
            });
        }
        Set::DailyLimit(l) => {
            prefs.daily_limit_usd = *l;
            a.estado.barra.limite_usd = *l;
        }
        Set::Language(l) => {
            prefs.language = Some(l.code().to_owned());
            lang::set(*l);
            a.relabel(window, cx);
        }
    }
    save(a, &set, cx);
    cx.notify();
}

/// Writes what was chosen and is not on disk yet. After a failure it stays pending, and goes with the next choice.
fn write_pending(
    file: &Path,
    pending: &Mutex<BTreeMap<&'static str, Value>>,
) -> Result<(), String> {
    let lock = || pending.lock().unwrap_or_else(|e| e.into_inner());
    let mut wrote = BTreeMap::new();
    preferences::update(file, |keys| {
        // Read here, under the lock of the file: the last choice is the one that stays.
        wrote.clone_from(&lock());
        for (k, v) in &wrote {
            if v.is_null() {
                keys.remove(*k);
            } else {
                keys.insert((*k).to_owned(), v.clone());
            }
        }
    })
    .map_err(|e| format!("{}: {e}", file.display()))?;
    lock().retain(|k, v| wrote.get(k) != Some(&*v));
    Ok(())
}

fn save(a: &mut Argos, set: &Set, cx: &mut Context<Argos>) {
    remember(a, [(set.key(), set.value())], cx);
}

/// Saves keys of the preferences off the UI thread. All of them go through the same list, so two choices in a row are
/// both kept, whichever thread writes last.
pub fn remember(
    a: &mut Argos,
    keys: impl IntoIterator<Item = (&'static str, Value)>,
    cx: &mut Context<Argos>,
) {
    let s = &a.estado.settings;
    // Without a file (the demo and the tests), the choice is of this window only.
    let Some(file) = s.file.clone() else {
        return;
    };
    let pending = s.pending.clone();
    pending
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .extend(keys);
    cx.spawn(async move |this, cx| {
        let done = cx
            .background_executor()
            .spawn(async move { write_pending(&file, &pending) })
            .await;
        let _ = this.update(cx, |a, cx| {
            a.estado.settings.error = done.err();
            cx.notify();
        });
    })
    .detach();
}

fn open_folder(dir: PathBuf, cx: &mut Context<Argos>) {
    cx.background_executor()
        .spawn(async move {
            let _ = std::process::Command::new("xdg-open")
                .arg(dir)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        })
        .detach();
}

pub fn render(e: &EstadoDoApp, cx: &mut Context<Argos>) -> AnyElement {
    let t = tema(cx);
    let mode = tema::modo(cx);
    let mut rows = coluna(0.0).w_full();
    for (i, row) in Row::ALL.into_iter().enumerate() {
        if i > 0 {
            rows = rows.child(fio(t.divider));
        }
        rows = rows.child(row_line(e, i, row, mode, &t, cx));
    }
    let mut body = coluna(16.0)
        .max_w(px(820.0))
        .p(px(16.0))
        .child(rows)
        .child(folders(&e.settings, &t, cx));
    if let Some(err) = &e.settings.error {
        body = body.child(
            div()
                .id("settings-error")
                .role(Role::Status)
                .estilo(tipo::SMALL)
                .text_color(t.danger)
                .child(SharedString::from(trf!(
                    "The choice holds until you close the app: could not write {err}",
                    "A escolha vale até fechar o app: não deu para gravar em {err}"
                ))),
        );
    } else if e.settings.file.is_none() {
        body = body.child(div().estilo(tipo::SMALL).text_color(t.text_muted).child(tr(
            "Demo: the choices hold until you close the app.",
            "Demo: as escolhas valem até fechar o app.",
        )));
    }
    coluna(0.0)
        .id("settings")
        .size_full()
        .bg(t.surface)
        .role(Role::Region)
        .aria_label(tr("Settings", "Configuração"))
        .child(header(&t, cx))
        .child(
            div()
                .id("settings-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        )
        .into_any_element()
}

fn header(t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    linha(12.0)
        .flex_none()
        .h(px(48.0))
        .pl(px(6.0))
        .pr(px(16.0))
        .bg(t.node_header)
        .border_b_1()
        .border_color(t.border)
        .child(
            Botao::new(
                "settings-back",
                tr("Back to the canvas", "Voltar ao canvas"),
            )
            .fantasma()
            .tecla("Esc")
            .tamanho(Tamanho::Xs)
            .vao_do_foco(t.node_header)
            .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
                a.estado.area = Area::Canvas;
                cx.notify();
            })),
        )
        .child(div().w(px(1.0)).h(px(20.0)).bg(t.divider))
        .child(
            div()
                .font_family(fonte::DISPLAY)
                .text_size(px(18.0))
                .line_height(px(24.0))
                .text_color(t.text)
                .child(tr("Settings", "Configuração")),
        )
        .child(div().flex_1())
        .child(dica_de_teclas(
            &[
                (&["↑", "↓"], tr("row", "linha")),
                (&["←", "→"], tr("changes", "troca")),
            ],
            t,
        ))
        .into_any_element()
}

fn row_line(
    e: &EstadoDoApp,
    i: usize,
    row: Row,
    mode: ModoTema,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let here = i == e.settings.row;
    let mut options = div()
        .id(("settings-options", i))
        .flex()
        .flex_wrap()
        .flex_1()
        .min_w_0()
        .gap(px(6.0))
        .role(Role::Group)
        .aria_label(row.title());
    for (k, c) in choices(e, row, mode).into_iter().enumerate() {
        let name = if c.selected {
            trf!("{}: {}, in use", "{}: {}, em uso", row.title(), c.label)
        } else {
            format!("{}: {}", row.title(), c.label)
        };
        let mut b = Botao::new(("settings-choice", i * 100 + k), c.label.clone())
            .selecionado(c.selected)
            .vao_do_foco(t.surface)
            .nome_acessivel(name);
        if c.selected {
            b = b.com_icone(IconName::Check);
        }
        b = match c.blocked {
            Some(why) => b.desativado(why),
            None => {
                let set = c.set;
                b.ao_clicar(cx.listener(move |a: &mut Argos, _, window, cx| {
                    a.estado.settings.row = i;
                    apply(a, set.clone(), window, cx);
                }))
            }
        };
        options = options.child(b);
    }
    // The row under the arrows: a mark at the left edge, besides the background.
    let mut l = linha(16.0)
        .w_full()
        .items_start()
        .px(px(12.0))
        .py(px(12.0))
        .border_l_2()
        .border_color(gpui::transparent_black())
        .child(
            coluna(2.0)
                .w(px(260.0))
                .flex_none()
                .child(
                    div()
                        .estilo(tipo::BODY_STRONG)
                        .text_color(t.text)
                        .child(row.title()),
                )
                .child(
                    div()
                        .estilo(tipo::SMALL)
                        .text_color(t.text_muted)
                        .child(about(e, row)),
                ),
        )
        .child(options);
    if here {
        l = l.bg(t.tint_hover).border_color(t.select_mark);
    }
    l.into_any_element()
}

fn folders(s: &SettingsState, t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    let mut c = coluna(8.0).px(px(12.0));
    let names = [
        tr("Adapters and squads", "Adaptadores e squads"),
        tr("Canvas, history and log", "Canvas, histórico e log"),
    ];
    for (i, (name, dir)) in names.into_iter().zip(&s.folders).enumerate() {
        let open = dir.clone();
        c = c.child(
            linha(16.0)
                .child(
                    div()
                        .w(px(260.0))
                        .flex_none()
                        .estilo(tipo::SMALL)
                        .text_color(t.text_muted)
                        .child(name),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .mono(12.0, 16.0)
                        .text_color(t.text)
                        .child(SharedString::from(crate::fonte::mapear::encurtar_casa(
                            &dir.to_string_lossy(),
                        ))),
                )
                .child(
                    Botao::new(
                        ("settings-folder", i),
                        tr("Open the folder", "Abrir a pasta"),
                    )
                    .fantasma()
                    .vao_do_foco(t.surface)
                    .nome_acessivel(trf!("Open the folder: {name}", "Abrir a pasta: {name}"))
                    .ao_clicar(cx.listener(move |_, _, _, cx| open_folder(open.clone(), cx))),
                ),
        );
    }
    c.child(
        div()
            .estilo(tipo::CAPTION)
            .peso(400.0)
            .text_color(t.text_muted)
            .child(concat!("Argos ", env!("CARGO_PKG_VERSION"))),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_that_was_not_written_goes_with_the_next_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferencias.json");
        let pending = Mutex::new(BTreeMap::from([("theme", Value::from("light"))]));
        std::fs::create_dir(&file).unwrap();
        assert!(write_pending(&file, &pending).is_err());
        std::fs::remove_dir(&file).unwrap();
        pending.lock().unwrap().insert("motion", false.into());
        write_pending(&file, &pending).unwrap();
        assert!(pending.lock().unwrap().is_empty());
        let p = Preferences::load(&file);
        assert_eq!((p.theme.as_deref(), p.motion), (Some("light"), Some(false)));
    }

    #[test]
    fn the_language_can_be_picked_unless_the_variable_fixed_it() {
        let mut e = EstadoDoApp::default();
        let v = choices(&e, Row::Language, ModoTema::Sistema);
        assert_eq!(labels(&v), ["English", "Português (Brasil)"]);
        assert!(v[1].selected && v.iter().all(|c| c.blocked.is_none()));
        e.settings.language_from_env = true;
        let v = choices(&e, Row::Language, ModoTema::Sistema);
        assert!(v.iter().all(|c| c.blocked.is_some()));
    }

    #[test]
    fn inside_the_hades_panel_the_theme_cannot_be_picked() {
        let mut e = EstadoDoApp::default();
        e.settings.theme_from_host = true;
        let v = choices(&e, Row::Theme, ModoTema::Escuro);
        assert!(v[1].selected, "shows the host's mode");
        assert!(v.iter().all(|c| c.blocked.is_some()));
        assert!(neighbour(&v, 1).is_none() && neighbour(&v, -1).is_none());
        assert_ne!(about(&e, Row::Theme), Row::Theme.about());
        e.settings.theme_from_host = false;
        assert_eq!(about(&e, Row::Theme), Row::Theme.about());
    }

    fn labels(v: &[Choice]) -> Vec<&str> {
        v.iter().map(|c| c.label.as_str()).collect()
    }

    #[test]
    fn a_limit_written_by_hand_joins_the_offered_ones() {
        let mut e = EstadoDoApp::default();
        e.settings.prefs.daily_limit_usd = Some(12.5);
        let v = choices(&e, Row::DailyLimit, ModoTema::Sistema);
        assert_eq!(v.len(), LIMITS.len() + 2);
        let at = v.iter().position(|c| c.selected).unwrap();
        assert_eq!(v[at].set, Set::DailyLimit(Some(12.5)));
        assert_eq!(v[at - 1].set, Set::DailyLimit(Some(10.0)));
    }

    #[test]
    fn a_coordinator_fixed_by_the_variable_cannot_be_changed() {
        let mut e = EstadoDoApp::default();
        e.settings.prefs.coordinator = Some("codex".into());
        e.settings.coordinator_from_env = Some("mine".into());
        let v = choices(&e, Row::Coordinator, ModoTema::Sistema);
        assert_eq!(labels(&v), ["mine"]);
        assert!(v[0].selected && v[0].blocked.is_some());
        e.settings.coordinator_from_env = None;
        let v = choices(&e, Row::Coordinator, ModoTema::Sistema);
        assert_eq!(labels(&v), ["codex"]);
    }

    #[test]
    fn the_arrows_skip_what_cannot_be_picked_and_stop_at_the_ends() {
        let c = |label: &str, selected: bool, blocked: bool| Choice {
            label: label.into(),
            selected,
            blocked: blocked.then(|| "no".into()),
            set: Set::Motion(true),
        };
        let v = [
            c("a", true, false),
            c("b", false, true),
            c("c", false, false),
        ];
        assert_eq!(neighbour(&v, 1).map(|c| c.label.as_str()), Some("c"));
        assert_eq!(neighbour(&v, -1), None);
        assert_eq!(neighbour(&[], 1), None);
    }
}
