//! Histórico: os agentes encerrados e as convocações de squad, por dia, com o que cada agente fez e quanto custou.
//! Filtra por squad (botões em cima, ou vindo da paleta com "Ver no Histórico") e por texto.

pub mod modelo;

use argos_core::caminhos::Caminhos;
use argos_core::canvas::EntradaHistorico;
use argos_core::tr;
use argos_core::trf;
use gpui::{
    AnyElement, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputEvent, InputState};
use hades_ui::{Icon, IconName};

pub use modelo::*;

use crate::app::Argos;
use crate::componentes::comum::{ComEstilo, coluna, linha};
use crate::componentes::{Botao, Tamanho, Vazio};
use crate::estado::{Area, EstadoDoApp};
use crate::modelo::VazioVm;
use crate::tema::{Tema, fonte, tema, tipo};

#[derive(Clone, Debug, Default)]
pub struct EstadoDoHistorico {
    pub entradas: Vec<EntradaHistorico>,
    pub carregado: bool,
    /// A leitura já foi pedida.
    pub lendo: bool,
    /// Filtro por squad (id).
    pub squad: Option<String>,
    pub texto: String,
    pub entrada_busca: Option<Entity<InputState>>,
}

impl EstadoDoHistorico {
    pub fn filtro(&self) -> FiltroDoHistorico {
        FiltroDoHistorico {
            squad: self.squad.clone(),
            texto: self.texto.clone(),
        }
    }
}

fn fuso_s() -> i64 {
    use chrono::Offset;
    chrono::Local::now().offset().fix().local_minus_utc() as i64
}

/// Lê o histórico fora da thread de UI. Fora da demo das telas, o histórico vem da fonte (`ponte::sincronizar`).
pub fn carregar(cx: &mut Context<Argos>) {
    if !crate::telas::ponte::demo() {
        return;
    }
    cx.spawn(async move |this, cx| {
        let h = cx
            .background_executor()
            .spawn(async move {
                let c = Caminhos::do_ambiente(&hades_core::Env::from_process());
                argos_core::canvas::ler_historico(&c.historico())
            })
            .await;
        let _ = this.update(cx, |a, cx| {
            a.estado.historico.entradas = h;
            a.estado.historico.carregado = true;
            cx.notify();
        });
    })
    .detach();
}

pub fn render(estado: &EstadoDoApp, window: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let t = tema(cx);
    let s = &estado.historico;
    if s.entrada_busca.is_none() || (!s.carregado && !s.lendo) {
        cx.defer_in(window, |a: &mut Argos, window, cx| {
            garantir_busca(a, window, cx);
            if !a.estado.historico.carregado && !a.estado.historico.lendo {
                a.estado.historico.lendo = true;
                carregar(cx);
            }
        });
    }
    let f = s.filtro();
    let agora = chrono::Utc::now().timestamp_millis();
    let dias_ = dias(&s.entradas, &f, agora, fuso_s());
    let mut corpo = coluna(20.0)
        .w_full()
        .max_w(px(880.0))
        .px(px(24.0))
        .pt(px(16.0))
        .pb(px(32.0));
    if !s.carregado {
        corpo = corpo.child(
            div()
                .pt(px(24.0))
                .estilo(tipo::SMALL)
                .text_color(t.text_muted)
                .child(tr("Reading the history", "Lendo o histórico")),
        );
    } else if s.entradas.is_empty() {
        corpo = corpo.child(
            div().pt(px(24.0)).child(
                Vazio::new(
                    "historico-vazio",
                    &VazioVm::Lista {
                        titulo: tr("Nothing in the history yet", "Nada no histórico ainda").into(),
                        texto: tr("When an agent ends or a squad finishes, it appears here with what it did and how much it cost.", "Quando um agente encerrar ou um squad terminar, ele aparece aqui com o que fez e quanto custou.")
                            .into(),
                        acao: Some(tr("Recruit", "Recrutar").into()),
                    },
                )
                .ao_agir(cx.listener(|a: &mut Argos, _, window, cx| {
                    a.estado.area = Area::Canvas;
                    crate::telas::recrutar::abrir(a, window, cx);
                })),
            ),
        );
    } else if dias_.is_empty() {
        let o_que = match (&f.squad, f.texto.trim()) {
            (Some(sq), "") => trf!("Nothing from the squad {sq}", "Nada do squad {sq}"),
            (_, q) => trf!("Nothing with \"{q}\"", "Nada com \"{q}\""),
        };
        corpo = corpo.child(
            div().pt(px(24.0)).child(
                Vazio::new(
                    "historico-sem-resultado",
                    &VazioVm::Lista {
                        titulo: o_que,
                        texto: tr(
                            "The filter hides everything in the history.",
                            "O filtro esconde tudo o que está no histórico.",
                        )
                        .into(),
                        acao: Some(tr("Clear the filter", "Limpar o filtro").into()),
                    },
                )
                .ao_agir(cx.listener(|a: &mut Argos, _, window, cx| limpar(a, window, cx))),
            ),
        );
    } else {
        corpo = corpo.child(
            div()
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(SharedString::from(resumo(&dias_, &s.entradas, &f))),
        );
        for (di, d) in dias_.iter().enumerate() {
            let mut bloco = coluna(8.0).w_full().child(
                linha(8.0)
                    .h(px(24.0))
                    .border_b_1()
                    .border_color(t.divider)
                    .child(
                        div()
                            .estilo(tipo::LABEL)
                            .text_color(t.text)
                            .child(SharedString::from(d.titulo.clone())),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .mono(11.0, 14.0)
                            .text_color(t.text_muted)
                            .child(SharedString::from(d.custo.clone())),
                    ),
            );
            for (ii, it) in d.itens.iter().enumerate() {
                bloco = bloco.child(match it {
                    ItemDoHistorico::Agente(l) => {
                        linha_do_agente(l, &format!("h-{di}-{ii}"), false, &t)
                    }
                    ItemDoHistorico::Convocacao {
                        squad,
                        hora,
                        custo,
                        ok,
                        membros,
                        ..
                    } => convocacao(
                        squad,
                        hora,
                        custo.as_deref(),
                        *ok,
                        membros,
                        &format!("h-{di}-{ii}"),
                        s,
                        &t,
                        cx,
                    ),
                });
            }
            corpo = corpo.child(bloco);
        }
    }
    coluna(0.0)
        .id("historico")
        .size_full()
        .bg(t.surface)
        .role(Role::Region)
        .aria_label(tr("History", "Histórico"))
        .child(cabecalho(s, &t, cx))
        .child(
            div()
                .id("historico-lista")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .justify_center()
                .child(corpo),
        )
        .into_any_element()
}

fn cabecalho(s: &EstadoDoHistorico, t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    let voltar = Botao::new(
        "historico-voltar",
        tr("Back to the canvas", "Voltar ao canvas"),
    )
    .fantasma()
    .tecla("Esc")
    .tamanho(Tamanho::Xs)
    .vao_do_foco(t.node_header)
    .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
        a.estado.area = Area::Canvas;
        cx.notify();
    }));
    let mut filtros = linha(2.0);
    let squads_ = squads(&s.entradas);
    if !squads_.is_empty() {
        let todos = Botao::new("filtro-todos", tr("All", "Todos"))
            .fantasma()
            .tamanho(Tamanho::Xs)
            .selecionado(s.squad.is_none())
            .vao_do_foco(t.node_header)
            .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
                a.estado.historico.squad = None;
                cx.notify();
            }));
        filtros = filtros.child(todos);
        for sq in squads_.iter().take(6) {
            let id = sq.clone();
            filtros = filtros.child(
                Botao::new(
                    SharedString::from(format!("filtro-{sq}")),
                    SharedString::from(sq.clone()),
                )
                .fantasma()
                .tamanho(Tamanho::Xs)
                .com_icone(IconName::Users)
                .selecionado(s.squad.as_deref() == Some(sq.as_str()))
                .vao_do_foco(t.node_header)
                .nome_acessivel(trf!("Only the squad {sq}", "Só o squad {sq}"))
                .ao_clicar(cx.listener(move |a: &mut Argos, _, _, cx| {
                    a.estado.historico.squad = Some(id.clone());
                    cx.notify();
                })),
            );
        }
    } else if let Some(sq) = &s.squad {
        filtros = filtros.child(
            Botao::new("filtro-ativo", SharedString::from(format!("Squad {sq}")))
                .fantasma()
                .tamanho(Tamanho::Xs)
                .selecionado(true)
                .icone_depois(IconName::CircleX)
                .vao_do_foco(t.node_header)
                .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
                    a.estado.historico.squad = None;
                    cx.notify();
                })),
        );
    }
    let busca: AnyElement = match &s.entrada_busca {
        Some(e) => linha(0.0)
            .w(px(220.0))
            .h(px(28.0))
            .bg(t.fill_1)
            .border_1()
            .border_color(t.border)
            .child(
                div().flex_1().child(
                    Input::new(e)
                        .appearance(false)
                        .small()
                        .aria_label(tr("Search the history", "Buscar no histórico")),
                ),
            )
            .into_any_element(),
        None => div().into_any_element(),
    };
    linha(12.0)
        .flex_none()
        .h(px(48.0))
        .pl(px(6.0))
        .pr(px(8.0))
        .bg(t.node_header)
        .border_b_1()
        .border_color(t.border)
        .child(voltar)
        .child(div().w(px(1.0)).h(px(20.0)).bg(t.divider))
        .child(
            div()
                .font_family(fonte::DISPLAY)
                .text_size(px(18.0))
                .line_height(px(24.0))
                .text_color(t.text)
                .child(tr("History", "Histórico")),
        )
        .child(div().flex_1())
        .child(filtros)
        .child(busca)
        .into_any_element()
}

fn linha_do_agente(l: &LinhaDoHistorico, id: &str, dentro: bool, t: &Tema) -> AnyElement {
    let mut cima = linha(8.0)
        .min_w_0()
        .child(
            div()
                .flex_none()
                .estilo(tipo::BODY_STRONG)
                .text_color(t.text)
                .child(SharedString::from(l.nome.clone())),
        )
        .child(
            div()
                .flex_none()
                .mono(11.0, 14.0)
                .text_color(t.text_muted)
                .child(SharedString::from(l.tipo.clone())),
        );
    if let Some(p) = &l.projeto
        && !dentro
    {
        cima = cima.child(
            div()
                .min_w_0()
                .truncate()
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(SharedString::from(p.clone())),
        );
    }
    let mut medida = trf!("ended {}", "encerrado {}", l.hora);
    if let Some(d) = &l.duracao {
        medida.push_str(&format!(" · {d}"));
    }
    cima = cima
        .child(div().flex_1())
        .child(
            div()
                .flex_none()
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(SharedString::from(medida)),
        )
        .child(
            div()
                .flex_none()
                .w(px(72.0))
                .text_right()
                .mono(11.0, 14.0)
                .text_color(t.text)
                .child(SharedString::from(
                    l.custo.clone().unwrap_or_else(|| "—".into()),
                )),
        );
    let mut baixo = linha(8.0).items_start().min_w_0();
    baixo = baixo.child(
        div()
            .flex_1()
            .min_w_0()
            .line_clamp(2)
            .estilo(tipo::SMALL)
            .text_color(if l.resumo.is_some() {
                t.text
            } else {
                t.text_muted
            })
            .child(SharedString::from(l.resumo.clone().unwrap_or_else(|| {
                tr(
                    "No summary: the adapter did not read the last answer.",
                    "Sem resumo: o adaptador não leu a última resposta.",
                )
                .into()
            }))),
    );
    baixo = baixo.child(
        linha(4.0)
            .flex_none()
            .estilo(tipo::CAPTION)
            .peso(400.0)
            .text_color(if l.problema { t.danger } else { t.text_muted })
            .when_some_icone(l.problema, t)
            .child(SharedString::from(l.motivo.clone())),
    );
    coluna(4.0)
        .id(SharedString::from(id.to_owned()))
        .px(px(if dentro { 12.0 } else { 0.0 }))
        .py(px(8.0))
        .child(cima)
        .child(baixo)
        .into_any_element()
}

trait ComIconeDeProblema {
    fn when_some_icone(self, problema: bool, t: &Tema) -> Self;
}

impl ComIconeDeProblema for gpui::Div {
    fn when_some_icone(self, problema: bool, t: &Tema) -> Self {
        if problema {
            self.child(
                Icon::new(IconName::TriangleAlert)
                    .size(px(12.0))
                    .color(t.danger),
            )
        } else {
            self
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn convocacao(
    squad: &str,
    hora: &str,
    custo: Option<&str>,
    ok: bool,
    membros: &[LinhaDoHistorico],
    id: &str,
    s: &EstadoDoHistorico,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let sq = squad.to_owned();
    let mut cab = linha(8.0)
        .h(px(32.0))
        .px(px(12.0))
        .bg(t.fill_1)
        .border_b_1()
        .border_color(t.border)
        .child(
            Icon::new(IconName::Users)
                .size(px(14.0))
                .color(t.text_muted),
        )
        .child(
            div()
                .estilo(tipo::LABEL)
                .text_color(t.text)
                .child(SharedString::from(squad.to_owned())),
        )
        .child(
            div()
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(SharedString::from(trf!(
                    "summons · {} agents · finished {hora}",
                    "convocação · {} agentes · terminou {hora}",
                    membros.len()
                ))),
        )
        .child(
            div()
                .estilo(tipo::CAPTION)
                .text_color(if ok { t.success } else { t.danger })
                .child(if ok {
                    tr("Ready", "Pronto")
                } else {
                    tr("Stopped", "Parou")
                }),
        )
        .child(div().flex_1());
    if s.squad.is_none() {
        cab = cab.child(
            Botao::new(
                SharedString::from(format!("{id}-filtrar")),
                tr("Only this squad", "Só este squad"),
            )
            .fantasma()
            .tamanho(Tamanho::Xs)
            .vao_do_foco(t.fill_1)
            .ao_clicar(cx.listener(move |a: &mut Argos, _, _, cx| {
                a.estado.historico.squad = Some(sq.clone());
                cx.notify();
            })),
        );
    }
    cab = cab.child(
        div()
            .w(px(72.0))
            .text_right()
            .mono(11.0, 14.0)
            .text_color(t.text)
            .child(SharedString::from(custo.unwrap_or("—").to_owned())),
    );
    let mut c = coluna(0.0)
        .id(SharedString::from(id.to_owned()))
        .border_1()
        .border_color(t.border)
        .child(cab);
    for (i, m) in membros.iter().enumerate() {
        let mut l = div().child(linha_do_agente(m, &format!("{id}-{i}"), true, t));
        if i > 0 {
            l = l.border_t_1().border_color(t.divider);
        }
        c = c.child(l);
    }
    c.into_any_element()
}

pub(crate) fn search_placeholder() -> &'static str {
    tr(
        "Search by name, type or what it did",
        "Buscar por nome, tipo ou o que fez",
    )
}

fn garantir_busca(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    if a.estado.historico.entrada_busca.is_some() {
        return;
    }
    let e = cx.new(|cx| InputState::new(window, cx).placeholder(search_placeholder()));
    cx.subscribe_in(&e, window, |a: &mut Argos, e, ev: &InputEvent, _, cx| {
        if matches!(ev, InputEvent::Change) {
            a.estado.historico.texto = e.read(cx).value().to_string();
            cx.notify();
        }
    })
    .detach();
    a.estado.historico.entrada_busca = Some(e);
    cx.notify();
}

fn limpar(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    let s = &mut a.estado.historico;
    s.squad = None;
    s.texto.clear();
    if let Some(e) = s.entrada_busca.clone() {
        e.update(cx, |e, cx| e.set_value("", window, cx));
        let f = a.focus_handle(cx);
        window.focus(&f, cx);
    }
    cx.notify();
}

/// `Esc` no Histórico: limpa o filtro, se houver; senão deixa a moldura voltar ao canvas.
pub fn esc(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) -> bool {
    let s = &a.estado.historico;
    if s.squad.is_some() || !s.texto.is_empty() {
        limpar(a, window, cx);
        return true;
    }
    false
}
