//! Squads as a plan on the board: the coordinator's proposal appears dashed, with cables labelled by what goes from
//! one role to the other; the floating palette (`S`) shows the global and the project library with the last summons;
//! dropping a squad (`Enter` in the palette, second click or dragging it to the board) asks for the task in a balloon
//! with the estimated cost; once summoned, the squad collapses into a strip that unfolds with `F`. Edit asks the
//! coordinator for a proposal (which comes back with the difference) and Retire takes the squad out of the palette.

pub mod modelo;

use argos_core::tr;
use argos_core::trf;
use std::path::PathBuf;
use std::time::Duration;

use argos_core::caminhos::Caminhos;
use argos_core::squad::{EntradaBiblioteca, Manifesto};
use gpui::{
    AnyElement, AppContext, Bounds, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div,
    point, px, size,
};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputEvent, InputState};
use hades_ui::IconName;

pub use modelo::*;

use crate::app::Argos;
use crate::componentes::comum::{ComEstilo, coluna, linha};
use crate::componentes::paleta_de_squads::SquadArrastado;
use crate::componentes::{
    BalaoDeTarefa, Botao, Faixa, FaixaDoSquad, PaletaDeSquads, PlantaDoSquad, Tamanho, Vazio,
};
use crate::estado::{Area, EstadoDoApp};
use crate::modelo::{EstadoDoPapel, FaixaVm, PaletaDeSquadsVm, TomDaFaixa, VazioVm};
use crate::tema::{Tema, tema, tipo};

/// The piece of the state of the app that belongs to Squads.
#[derive(Clone, Debug, Default)]
pub struct EstadoDosSquads {
    pub paleta: PaletaDeSquadsVm,
    pub paleta_aberta: bool,
    /// Ids in the order of the palette.
    pub ids: Vec<String>,
    pub biblioteca: Vec<EntradaBiblioteca>,
    pub passadas: Vec<ConvocacaoPassada>,
    pub busca: String,
    pub selecionado: Option<String>,
    pub fase: Option<Fase>,
    pub carregado: bool,
    /// Root folder of the project (for the squads of the project and the worktree).
    pub raiz: Option<PathBuf>,
    pub entrada_busca: Option<Entity<InputState>>,
    pub entrada_tarefa: Option<Entity<InputState>>,
    /// Short notice after retiring, declining or failing to save.
    pub aviso: Option<FaixaVm>,
}

impl EstadoDosSquads {
    pub fn fase(&self) -> &Fase {
        static LIVRE: Fase = Fase::Livre;
        self.fase.as_ref().unwrap_or(&LIVRE)
    }

    pub(crate) fn fase_mut(&mut self) -> &mut Fase {
        self.fase.get_or_insert(Fase::Livre)
    }

    /// Recalcula a paleta.
    pub fn atualizar(&mut self) {
        let (p, ids) = paleta(
            &self.biblioteca,
            &self.passadas,
            &self.busca,
            self.selecionado.as_deref(),
        );
        self.paleta = p;
        self.ids = ids;
    }

    pub fn manifesto(&self, id: &str) -> Option<&Manifesto> {
        self.biblioteca
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.squad.as_ref().ok())
            .map(|s| &s.manifesto)
    }

    fn mover(&mut self, passo: i32) {
        if self.ids.is_empty() {
            return;
        }
        let i = self
            .selecionado
            .as_ref()
            .and_then(|s| self.ids.iter().position(|x| x == s))
            .map(|i| (i as i32 + passo).clamp(0, self.ids.len() as i32 - 1) as usize)
            .unwrap_or(0);
        self.selecionado = Some(self.ids[i].clone());
        self.atualizar();
    }
}

/// Reads the library and the history outside the UI thread. Outside the demo of the screens, both come from the
/// source (`ponte::sincronizar`).
pub fn carregar(cx: &mut Context<Argos>) {
    if !crate::telas::ponte::demo() {
        return;
    }
    cx.spawn(async move |this, cx| {
        let raiz = this
            .update(cx, |a, _| a.estado.squads.raiz.clone())
            .ok()
            .flatten();
        let (bib, passadas) = cx
            .background_executor()
            .spawn(async move {
                let c = Caminhos::do_ambiente(&hades_core::Env::from_process());
                let bib = argos_core::squad::biblioteca(&c.squads_globais(), raiz.as_deref());
                let h = argos_core::canvas::ler_historico(&c.historico());
                (bib, convocacoes(&h))
            })
            .await;
        let _ = this.update(cx, |a, cx| {
            let s = &mut a.estado.squads;
            s.biblioteca = bib;
            s.passadas = passadas;
            s.carregado = true;
            s.atualizar();
            cx.notify();
        });
    })
    .detach();
}

/// Dots of the grid of the board, every 24 px.
fn grade(cor: gpui::Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b: Bounds<gpui::Pixels>, _, window, _| {
            let passo = 24.0;
            let (x0, y0) = (f32::from(b.origin.x), f32::from(b.origin.y));
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let mut y = passo;
            while y < h {
                let mut x = passo;
                while x < w {
                    window.paint_quad(gpui::fill(
                        Bounds::new(point(px(x0 + x), px(y0 + y)), size(px(1.0), px(1.0))),
                        cor,
                    ));
                    x += passo;
                }
                y += passo;
            }
        },
    )
    .absolute()
    .inset_0()
}

pub fn render(estado: &EstadoDoApp, _: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let t = tema(cx);
    let s = &estado.squads;
    let mut area = div()
        .id("squads")
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(t.canvas)
        .role(Role::Region)
        .aria_label("Squads")
        .child(grade(t.canvas_grid));
    let mut conteudo = coluna(24.0).relative().p(px(32.0)).items_start();
    if let Some(a) = &s.aviso {
        conteudo = conteudo.child(div().w_full().child(Faixa::new("aviso-squads", a)));
    }
    let fase = s.fase();
    match fase {
        Fase::Livre => {
            if !s.paleta_aberta {
                conteudo = conteudo.child(
                    div().w(px(420.0)).child(
                        Vazio::new(
                            "squads-vazio",
                            &VazioVm::Lista {
                                titulo: tr("No squad on the board", "Nenhum squad no quadro").into(),
                                texto: tr("S opens the palette with your library. For a new team, ask the coordinator.", "S abre a paleta com a sua biblioteca. Para um time novo, peça ao coordenador.")
                                    .into(),
                                acao: Some(tr("Open the palette", "Abrir a paleta").into()),
                            },
                        )
                        .ao_agir(cx.listener(|a: &mut Argos, _, window, cx| {
                            alternar_paleta(a, window, cx)
                        })),
                    ),
                );
            }
        }
        Fase::Proposta {
            id,
            manifesto,
            anterior,
            versao,
        } => {
            conteudo = conteudo
                .child(barra_da_proposta(
                    *versao,
                    anterior.as_ref().map(|x| mudancas(manifesto, x)),
                    &t,
                    cx,
                ))
                .child(PlantaDoSquad::new(&planta(
                    manifesto,
                    EstadoDoPapel::Proposta,
                    anterior.as_ref(),
                    &resumo_da_planta(s, id, manifesto, "proposta"),
                )))
                .child(pronto_quando(manifesto, &t));
        }
        Fase::Solto { id, .. } | Fase::Convocando { id, .. } | Fase::Falhou { id, .. } => {
            if let Some(m) = s.manifesto(id) {
                conteudo = conteudo
                    .child(barra_do_solto(id, &t, cx))
                    .child(PlantaDoSquad::new(&planta(
                        m,
                        EstadoDoPapel::ARecrutar,
                        None,
                        &resumo_da_planta(
                            s,
                            id,
                            m,
                            tr(
                                "dropped · waiting for the task",
                                "solto · esperando a tarefa",
                            ),
                        ),
                    )));
            }
        }
        Fase::Convocado {
            id,
            hora,
            desdobrado,
            celulas,
            ..
        } => {
            if let Some(m) = s.manifesto(id) {
                let est = custo_estimado(m, id, &s.passadas);
                if *desdobrado {
                    conteudo = conteudo
                        .child(
                            Botao::new("recolher-squad", tr("Collapse", "Recolher"))
                                .fantasma()
                                .tamanho(Tamanho::Xs)
                                .com_icone(IconName::Minimize2)
                                .tecla("F")
                                .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| dobrar(a, cx))),
                        )
                        .child(PlantaDoSquad::new(&planta(
                            m,
                            EstadoDoPapel::Proposta,
                            None,
                            &trf!("summoned {hora}", "convocado {hora}"),
                        )));
                } else {
                    conteudo = conteudo.child(
                        FaixaDoSquad::new(&faixa(&m.nome, hora, None, est.as_deref(), celulas))
                            .ao_desdobrar(cx.listener(|a: &mut Argos, _, _, cx| dobrar(a, cx))),
                    );
                }
            }
        }
    }
    // The plan is wider than a narrow window: the board scrolls both ways instead of cutting roles.
    area = area.child(
        div()
            .id("squads-conteudo")
            .absolute()
            .inset_0()
            .overflow_scroll()
            .child(conteudo),
    );
    // Dropping a squad dragged from the palette anywhere on the board: the same as the second click.
    let realce = t.tint_hover;
    area = area
        .drag_over::<SquadArrastado>(move |st, _, _, _| st.bg(realce))
        .on_drop(
            cx.listener(|a: &mut Argos, d: &SquadArrastado, window, cx| {
                let s = &mut a.estado.squads;
                if let Some(id) = s.ids.get(d.indice).cloned() {
                    s.selecionado = Some(id);
                    s.atualizar();
                    soltar(a, window, cx);
                }
            }),
        );

    // Task balloon, at the bottom in the middle.
    if let Some(id) = fase.id()
        && let Some(m) = s.manifesto(id)
        && let Some(vm) = balao(
            fase,
            &m.nome,
            m.membros.len() as u32,
            &trf!(
                "worktree: {} (new)",
                "worktree: {} (nova)",
                worktree_da_tarefa(match fase {
                    Fase::Solto { tarefa, .. }
                    | Fase::Convocando { tarefa, .. }
                    | Fase::Falhou { tarefa, .. } => tarefa,
                    _ => "",
                })
            ),
            custo_estimado(m, id, &s.passadas),
        )
    {
        let mut b = BalaoDeTarefa::new(&vm)
            .ao_convocar(cx.listener(|a: &mut Argos, _, window, cx| {
                enter(a, window, cx);
            }))
            .ao_tirar(cx.listener(|a: &mut Argos, _, _, cx| {
                esc(a, cx);
            }));
        if let Some(e) = &s.entrada_tarefa {
            b = b.campo(
                div().flex_1().font_family(crate::tema::fonte::SANS).child(
                    Input::new(e)
                        .appearance(false)
                        .small()
                        .aria_label(tr("Task", "Tarefa")),
                ),
            );
        }
        area = area.child(
            div()
                .absolute()
                .bottom(px(24.0))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(b),
        );
    }

    if s.paleta_aberta {
        area = area.child(
            div()
                .absolute()
                .top(px(12.0))
                .right(px(12.0))
                .child(paleta_flutuante(s, &t, cx)),
        );
    }
    area.into_any_element()
}

fn resumo_da_planta(s: &EstadoDosSquads, id: &str, m: &Manifesto, fase: &str) -> String {
    let mut r = trf!("{fase} · {} agents", "{fase} · {} agentes", m.membros.len());
    if let Some(c) = custo_estimado(m, id, &s.passadas) {
        r.push_str(&format!(" · {c}"));
    }
    r
}

fn barra_da_proposta(
    versao: u32,
    mudancas: Option<usize>,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let mut texto = trf!(
        "Proposal of the coordinator · version {versao}",
        "Proposta do coordenador · versão {versao}"
    );
    if let Some(n) = mudancas {
        texto.push_str(&format!(" · {}", texto_de_mudancas(n)));
    }
    linha(4.0)
        .pl(px(10.0))
        .pr(px(2.0))
        .py(px(2.0))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .child(
            div()
                .mr(px(8.0))
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(SharedString::from(texto)),
        )
        .child(
            Botao::new("proposta-recusar", tr("Decline", "Recusar"))
                .fantasma()
                .tamanho(Tamanho::Xs)
                .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| recusar(a, cx))),
        )
        .child(
            Botao::new("proposta-editar", tr("Edit", "Editar"))
                .tamanho(Tamanho::Xs)
                .ao_clicar(cx.listener(|a: &mut Argos, _, window, cx| editar(a, window, cx))),
        )
        .child(
            Botao::new(
                "proposta-aprovar",
                tr("Approve and summon", "Aprovar e convocar"),
            )
            .primaria()
            .tamanho(Tamanho::Xs)
            .tecla("Enter")
            .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
                aprovar(a, cx);
            })),
        )
        .into_any_element()
}

fn barra_do_solto(id: &str, t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    let _ = id;
    linha(4.0)
        .pl(px(10.0))
        .pr(px(2.0))
        .py(px(2.0))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .child(
            div()
                .mr(px(8.0))
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(tr(
                    "Dropped on the board · the nodes become agents when you summon",
                    "Solto no quadro · os nós viram agentes ao convocar",
                )),
        )
        .child(
            Botao::new("solto-editar", tr("Edit", "Editar"))
                .fantasma()
                .tamanho(Tamanho::Xs)
                .com_icone(IconName::Pencil)
                .ao_clicar(cx.listener(|a: &mut Argos, _, window, cx| editar(a, window, cx))),
        )
        .child(
            Botao::new("solto-aposentar", tr("Retire", "Aposentar"))
                .fantasma()
                .tamanho(Tamanho::Xs)
                .com_icone(IconName::Package)
                .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| aposentar(a, cx))),
        )
        .into_any_element()
}

fn pronto_quando(m: &Manifesto, t: &Tema) -> AnyElement {
    let bloco = |r: &str, v: &str| {
        coluna(2.0)
            .child(
                div()
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.text_muted)
                    .child(SharedString::from(r.to_owned())),
            )
            .child(
                div()
                    .estilo(tipo::SMALL)
                    .text_color(t.text)
                    .child(SharedString::from(v.to_owned())),
            )
    };
    coluna(12.0)
        .w(px(350.0))
        .p(px(10.0))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .child(bloco(tr("Done when", "Pronto quando"), &m.pronto_quando))
        .child(bloco(tr("Task", "Tarefa"), &m.entrada.tarefa))
        .into_any_element()
}

fn paleta_flutuante(s: &EstadoDosSquads, t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    let eu = cx.entity().downgrade();
    let mut p = PaletaDeSquads::new(&s.paleta)
        .ao_escolher(move |i, _, window, cx| {
            if let Some(e) = eu.upgrade() {
                e.update(cx, |a: &mut Argos, cx| {
                    let s = &mut a.estado.squads;
                    let id = s.ids.get(i).cloned();
                    if id.is_some() && id == s.selecionado {
                        // Second click on the chosen one: drops it on the board.
                        soltar(a, window, cx);
                    } else {
                        s.selecionado = id;
                        s.atualizar();
                    }
                    cx.notify();
                });
            }
        })
        .ao_novo(cx.listener(|a: &mut Argos, _, window, cx| {
            a.estado.squads.paleta_aberta = false;
            crate::telas::ponte::pedir_ao_coordenador(
                a,
                tr("Put together a squad to ", "Monte um squad para "),
                window,
                cx,
            );
        }))
        .ao_historico(cx.listener(|a: &mut Argos, _, _, cx| {
            let sel = a.estado.squads.selecionado.clone();
            a.estado.ir_para(crate::componentes::Destino::Historico);
            a.estado.historico.squad = sel;
            cx.notify();
        }));
    if let Some(e) = &s.entrada_busca {
        p = p.busca(
            linha(0.0)
                .h(px(28.0))
                .bg(t.fill_1)
                .border_1()
                .border_color(t.border)
                .child(
                    div().flex_1().child(
                        Input::new(e)
                            .appearance(false)
                            .small()
                            .aria_label(tr("Search squads", "Buscar squad")),
                    ),
                ),
        );
    }
    p.into_any_element()
}

pub(crate) fn search_placeholder() -> &'static str {
    tr("Search squads", "Buscar squad")
}

pub(crate) fn task_placeholder() -> &'static str {
    tr(
        "What the squad has to do, with the link of the issue",
        "O que o squad deve fazer, com o link da issue",
    )
}

fn garantir_entradas(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    let s = &mut a.estado.squads;
    if s.entrada_busca.is_none() {
        let e = cx.new(|cx| InputState::new(window, cx).placeholder(search_placeholder()));
        cx.subscribe_in(&e, window, |a: &mut Argos, e, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                a.estado.squads.busca = e.read(cx).value().to_string();
                a.estado.squads.atualizar();
                cx.notify();
            }
        })
        .detach();
        s.entrada_busca = Some(e);
    }
    if s.entrada_tarefa.is_none() {
        let e = cx.new(|cx| InputState::new(window, cx).placeholder(task_placeholder()));
        cx.subscribe_in(
            &e,
            window,
            |a: &mut Argos, e, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let v = e.read(cx).value().to_string();
                    a.estado.squads.fase_mut().definir_tarefa(&v);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    enter(a, window, cx);
                }
                _ => {}
            },
        )
        .detach();
        s.entrada_tarefa = Some(e);
    }
}

/// `S`: opens or closes the palette.
pub fn alternar_paleta(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    if a.estado.area != Area::Squads {
        a.estado.area = Area::Squads;
    }
    let s = &mut a.estado.squads;
    s.paleta_aberta = !s.paleta_aberta;
    if s.paleta_aberta && s.selecionado.is_none() {
        s.selecionado = s.ids.first().cloned();
        s.atualizar();
    }
    if !s.carregado {
        carregar(cx);
    }
    garantir_entradas(a, window, cx);
    if a.estado.squads.paleta_aberta
        && let Some(e) = a.estado.squads.entrada_busca.clone()
    {
        e.update(cx, |s, cx| s.focus(window, cx));
    } else {
        let f = a.focus_handle(cx);
        window.focus(&f, cx);
    }
    cx.notify();
}

/// Drops the chosen one on the board: the dashed plan in "To recruit" and the task balloon.
pub fn soltar(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    let s = &mut a.estado.squads;
    let Some(id) = s.selecionado.clone() else {
        return;
    };
    if s.manifesto(&id).is_none() {
        return;
    }
    if matches!(s.fase(), Fase::Convocando { .. } | Fase::Convocado { .. }) {
        s.aviso = Some(
            FaixaVm::new(TomDaFaixa::Aviso, tr("There is already a summoned squad on this board.", "Já há um squad convocado neste quadro."))
                .texto(tr(" It goes on in its strip; the new one comes in when you collapse it or it finishes.", " Ele segue na faixa; o novo entra quando você o recolher ou ele terminar.")),
        );
        cx.notify();
        return;
    }
    *s.fase_mut() = Fase::Solto {
        id,
        tarefa: String::new(),
    };
    s.paleta_aberta = false;
    s.aviso = None;
    garantir_entradas(a, window, cx);
    if let Some(e) = a.estado.squads.entrada_tarefa.clone() {
        e.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
    }
    cx.notify();
}

/// `Enter`: in the palette, drops the chosen one; on a proposal, approves; with the balloon, summons.
pub fn enter(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) -> bool {
    if a.estado.area != Area::Squads {
        return false;
    }
    if a.estado.squads.paleta_aberta {
        soltar(a, window, cx);
        return true;
    }
    match a.estado.squads.fase().clone() {
        Fase::Proposta { .. } => aprovar(a, cx),
        Fase::Solto { .. } | Fase::Falhou { .. } => {
            let Some((id, tarefa)) = a.estado.squads.fase_mut().convocar() else {
                return true;
            };
            crate::telas::ponte::convocar_squad(a, &id, &tarefa, cx);
            cx.notify();
            true
        }
        _ => false,
    }
}

/// `Esc`: closes the palette; otherwise takes the dropped squad off the board.
pub fn esc(a: &mut Argos, cx: &mut Context<Argos>) -> bool {
    let s = &mut a.estado.squads;
    if s.paleta_aberta {
        s.paleta_aberta = false;
        cx.notify();
        return true;
    }
    if s.fase_mut().esc() {
        cx.notify();
        return true;
    }
    false
}

/// `F`: collapses or unfolds the summoned one.
pub fn dobrar(a: &mut Argos, cx: &mut Context<Argos>) {
    if a.estado.area == Area::Squads && a.estado.squads.fase_mut().dobrar() {
        cx.notify();
    }
}

/// `↑ ↓` in the palette.
pub fn mover(a: &mut Argos, passo: i32, cx: &mut Context<Argos>) -> bool {
    if a.estado.area != Area::Squads || !a.estado.squads.paleta_aberta {
        return false;
    }
    a.estado.squads.mover(passo);
    cx.notify();
    true
}

/// Approve the proposal: saves the squad (outside the UI thread) and drops it on the board waiting for the task.
pub fn aprovar(a: &mut Argos, cx: &mut Context<Argos>) -> bool {
    let Fase::Proposta { id, .. } = a.estado.squads.fase().clone() else {
        return false;
    };
    crate::telas::ponte::aprovar_squad(a, &id, cx);
    true
}

/// Decline the proposal: leaves the board, and the coordinator is told.
pub fn recusar(a: &mut Argos, cx: &mut Context<Argos>) {
    let Fase::Proposta { id, .. } = a.estado.squads.fase().clone() else {
        return;
    };
    crate::telas::ponte::recusar_squad(a, &id, cx);
    *a.estado.squads.fase_mut() = Fase::Livre;
    cx.notify();
}

/// Edit: asks the coordinator for a new version; it comes back as a proposal, with what changed marked.
pub fn editar(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    let Some(id) = a.estado.squads.fase().id().map(str::to_owned) else {
        return;
    };
    let nome = a
        .estado
        .squads
        .manifesto(&id)
        .map(|m| m.nome.clone())
        .unwrap_or(id);
    crate::telas::ponte::pedir_ao_coordenador(
        a,
        &trf!("Edit the squad {nome}: ", "Edite o squad {nome}: "),
        window,
        cx,
    );
}

/// Retire the dropped squad: leaves the palette (the file stays, with `estado = "aposentado"`).
pub fn aposentar(a: &mut Argos, cx: &mut Context<Argos>) {
    let Some(id) = a.estado.squads.fase().id().map(str::to_owned) else {
        return;
    };
    let Some(e) = a.estado.squads.biblioteca.iter().find(|e| e.id == id) else {
        return;
    };
    let (pasta, escopo) = (e.pasta.clone(), e.escopo);
    cx.spawn(async move |this, cx| {
        let r = cx
            .background_executor()
            .spawn(async move { argos_core::squad::aposentar(&pasta, escopo) })
            .await;
        let _ = this.update(cx, |a, cx| {
            let s = &mut a.estado.squads;
            match r {
                Ok(sq) => {
                    *s.fase_mut() = Fase::Livre;
                    s.aviso = Some(
                        FaixaVm::new(
                            TomDaFaixa::Info,
                            trf!("{} retired.", "{} aposentado.", sq.manifesto.nome),
                        )
                        .texto(tr(
                            " It left the palette; the file stays, and History keeps the summons.",
                            " Saiu da paleta; o arquivo fica, e o Histórico guarda as convocações.",
                        )),
                    );
                    carregar(cx);
                }
                Err(e) => {
                    s.aviso = Some(
                        FaixaVm::new(
                            TomDaFaixa::Erro,
                            tr("Could not retire it.", "Não deu para aposentar."),
                        )
                        .texto(format!(" {}", e.mensagem)),
                    );
                }
            }
            cx.notify();
        });
    })
    .detach();
}

/// Shows a squad proposal (from the coordinator).
pub fn mostrar_proposta(
    a: &mut Argos,
    id: &str,
    manifesto: Manifesto,
    anterior: Option<Manifesto>,
    versao: u32,
    cx: &mut Context<Argos>,
) {
    a.estado.squads.paleta_aberta = false;
    *a.estado.squads.fase_mut() = Fase::Proposta {
        id: id.to_owned(),
        manifesto,
        anterior,
        versao,
    };
    cx.notify();
}

/// The summons worked: the strip appears, collapsed.
pub fn convocado(a: &mut Argos, convocacao: &str, cx: &mut Context<Argos>) {
    let s = &mut a.estado.squads;
    let Fase::Convocando { id, .. } = s.fase().clone() else {
        return;
    };
    let celulas = s.manifesto(&id).map(celulas_iniciais).unwrap_or_default();
    *s.fase_mut() = Fase::Convocado {
        id,
        convocacao: convocacao.to_owned(),
        hora: crate::telas::ponte::hora_agora(),
        desdobrado: false,
        celulas,
    };
    if let Some(e) = s.entrada_tarefa.take() {
        drop(e);
    }
    cx.notify();
}

/// The summons failed: the balloon comes back with the reason and "Try again".
pub fn falhou(a: &mut Argos, motivo: &str, cx: &mut Context<Argos>) {
    let s = &mut a.estado.squads;
    if let Fase::Convocando { id, tarefa } = s.fase().clone() {
        *s.fase_mut() = Fase::Falhou {
            id,
            tarefa,
            motivo: motivo.to_owned(),
        };
        cx.notify();
    }
}

/// Takes the notice away after a while.
pub fn limpar_aviso_depois(cx: &mut Context<Argos>) {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(Duration::from_secs(8)).await;
        let _ = this.update(cx, |a, cx| {
            a.estado.squads.aviso = None;
            cx.notify();
        });
    })
    .detach();
}
