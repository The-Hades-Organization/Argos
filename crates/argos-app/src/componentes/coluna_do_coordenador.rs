//! Coluna do coordenador: 392 px fixos à esquerda. Pedido ao time no topo, decisões embaixo, a de cima aberta.
//! Collapses (`[`) into a 44 px strip that still says, in pink, how many are waiting for the owner.

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::botao::{Botao, Tamanho as TamanhoBotao};
use super::comum::{ComEstilo, Contador, Tecla, coluna, linha};
use super::decisao::Decisao;
use super::estado_do_agente::IndicadorDeEstado;
use super::estado_do_agente::forma;
use crate::modelo::ColunaVm;
use crate::tema::{Tema, fonte, medida, tema, tipo};

type AoDecidir = Rc<dyn Fn(usize, usize, &ClickEvent, &mut Window, &mut App)>;
type AoIndice = Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App)>;
type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Título de seção da coluna em display 15.
pub fn titulo_de_secao(s: impl Into<SharedString>, t: &Tema) -> gpui::Div {
    div()
        .font_family(fonte::DISPLAY)
        .text_size(px(15.0))
        .line_height(px(20.0))
        .text_color(t.text)
        .child(s.into())
}

/// Campo parado (sem entidade), para a galeria e para o primeiro quadro antes do foco.
pub fn campo_parado(exemplo: &str, desativado: bool, erro: bool, t: &Tema) -> gpui::Div {
    linha(8.0)
        .items_start()
        .w_full()
        .min_h(px(56.0))
        .px(px(9.0))
        .py(px(8.0))
        .border_1()
        .border_color(if erro {
            t.danger
        } else if desativado {
            t.divider
        } else {
            t.border
        })
        .when_fundo(!desativado, t.fill_1)
        .child(
            Icon::new(IconName::MessagesSquare)
                .size(px(16.0))
                .color(if desativado {
                    t.text_disabled
                } else {
                    t.text_muted
                }),
        )
        .child(
            div()
                .estilo(tipo::BODY)
                .text_color(if desativado {
                    t.text_disabled
                } else {
                    t.text_placeholder
                })
                .child(SharedString::from(exemplo.to_owned())),
        )
}

trait Fundo: gpui::Styled + Sized {
    fn when_fundo(self, sim: bool, c: gpui::Hsla) -> Self {
        if sim { self.bg(c) } else { self }
    }
}
impl<T: gpui::Styled> Fundo for T {}

#[derive(IntoElement)]
pub struct ColunaDoCoordenador {
    vm: ColunaVm,
    campo: Option<AnyElement>,
    /// The request to the team has the focus: the foot shows its keys.
    campo_focado: bool,
    campo_livre: Option<AnyElement>,
    em_foco: bool,
    respondendo: Option<(usize, usize)>,
    ao_responder: Option<AoDecidir>,
    ao_escolher: Option<AoDecidir>,
    ao_abrir: Option<AoIndice>,
    ao_abrir_terminal: Option<AoIndice>,
    ao_recrutar_outro: Option<AoClicar>,
    proposta: Option<AnyElement>,
    largura: f32,
    ao_ver_historico: Option<AoClicar>,
    cabem: Option<usize>,
    recrutando: usize,
    ao_recolher: Option<AoClicar>,
}

impl ColunaDoCoordenador {
    pub fn new(vm: &ColunaVm) -> Self {
        Self {
            vm: vm.clone(),
            campo: None,
            campo_focado: false,
            campo_livre: None,
            em_foco: true,
            respondendo: None,
            ao_responder: None,
            ao_escolher: None,
            ao_abrir: None,
            ao_abrir_terminal: None,
            ao_recrutar_outro: None,
            proposta: None,
            largura: medida::COLUNA,
            ao_ver_historico: None,
            cabem: None,
            recrutando: 0,
            ao_recolher: None,
        }
    }

    /// Proposta do coordenador na conversa (o cartão da proposta, com Aceitar, Mudar e Cancelar).
    pub fn proposta(mut self, el: impl IntoElement) -> Self {
        self.proposta = Some(el.into_any_element());
        self
    }

    /// "Ver as respondidas no Histórico", no vazio.
    pub fn ao_ver_historico(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_ver_historico = Some(Rc::new(f));
        self
    }

    /// Quantas decisões recolhidas cabem abaixo da aberta; as outras viram "+N abaixo", com os nomes.
    pub fn cabem(mut self, n: usize) -> Self {
        self.cabem = Some(n);
        self
    }

    /// Proposta de recrutar `n` agentes na conversa: o pé diz o que Enter e Esc fazem com ela.
    pub fn recrutando(mut self, n: usize) -> Self {
        self.recrutando = n;
        self
    }

    /// Largura da coluna (392 px; 320 px em janelas estreitas).
    pub fn largura(mut self, l: f32) -> Self {
        self.largura = l;
        self
    }

    /// O campo "Peça ao time" (um [`super::Campo`] com [`super::CampoDePrompt`]). Sem ele, mostra o campo parado.
    pub fn campo(mut self, el: impl IntoElement) -> Self {
        self.campo = Some(el.into_any_element());
        self
    }

    pub fn campo_focado(mut self, focado: bool) -> Self {
        self.campo_focado = focado;
        self
    }

    /// Campo de texto livre da pergunta aberta.
    pub fn campo_livre(mut self, el: impl IntoElement) -> Self {
        self.campo_livre = Some(el.into_any_element());
        self
    }

    /// A decisão aberta tem o foco de `J`/`K` (fio rosa e ponto pulsando).
    pub fn em_foco(mut self, f: bool) -> Self {
        self.em_foco = f;
        self
    }

    /// (decisão, resposta) que está sendo enviada.
    pub fn respondendo(mut self, r: Option<(usize, usize)>) -> Self {
        self.respondendo = r;
        self
    }

    pub fn ao_responder(
        mut self,
        f: impl Fn(usize, usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_responder = Some(Rc::new(f));
        self
    }

    pub fn ao_escolher(
        mut self,
        f: impl Fn(usize, usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_escolher = Some(Rc::new(f));
        self
    }

    /// Clique numa decisão recolhida: abre.
    pub fn ao_abrir(
        mut self,
        f: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_abrir = Some(Rc::new(f));
        self
    }

    pub fn ao_abrir_terminal(
        mut self,
        f: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_abrir_terminal = Some(Rc::new(f));
        self
    }

    /// "Collapse the column" button in the header (`[`).
    pub fn ao_recolher(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_recolher = Some(Rc::new(f));
        self
    }

    pub fn ao_recrutar_outro(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_recrutar_outro = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ColunaDoCoordenador {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let com_erro = vm.erro_do_coordenador.is_some();

        // Topo: coordenador e o pedido ao time.
        let mut topo = coluna(10.0)
            .flex_none()
            .px(px(14.0))
            .pt(px(12.0))
            .pb(px(14.0))
            .border_b_1()
            .border_color(t.border)
            .child({
                let mut l = linha(8.0)
                    .child(titulo_de_secao(tr("Coordinator", "Coordenador"), &t))
                    .child(div().flex_1())
                    .child(IndicadorDeEstado::new(
                        "coordenador-estado",
                        &vm.coordenador,
                    ));
                if let Some(f) = self.ao_recolher.clone() {
                    l = l.child(
                        Botao::icone(
                            "recolher-coluna",
                            IconName::PanelLeftClose,
                            tr("Collapse the column ([)", "Recolher a coluna ([)"),
                        )
                        .tamanho(TamanhoBotao::Xs)
                        .vao_do_foco(t.surface)
                        .ao_clicar(move |e, w, cx| f(e, w, cx)),
                    );
                }
                l
            })
            .child(match self.campo {
                Some(c) => c,
                None => campo_parado(
                    if com_erro {
                        tr("Ask the team", "Peça ao time")
                    } else {
                        tr(
                            "Ask the team: recruit, frame, dismiss",
                            "Peça ao time: recrutar, enquadrar, dispensar",
                        )
                    },
                    false,
                    com_erro,
                    &t,
                )
                .into_any_element(),
            });
        if let Some(e) = &vm.erro_do_coordenador {
            let mut link = div()
                .id("recrutar-outro")
                .underline()
                .cursor_pointer()
                .role(Role::Link)
                .aria_label(tr(
                    "Recruit another coordinator",
                    "Recrutar outro coordenador",
                ))
                .child(tr("Recruit another", "Recrutar outro"));
            if let Some(f) = self.ao_recrutar_outro.clone() {
                link = link.on_click(move |ev, w, cx| f(ev, w, cx));
            }
            topo = topo.child(
                linha(4.0)
                    .mt(px(-4.0))
                    .flex_wrap()
                    .estilo(tipo::SMALL)
                    .text_color(t.danger)
                    .child(SharedString::from(e.clone()))
                    .child(link),
            );
        }
        for c in &vm.conversa {
            topo = topo.child(
                div()
                    .estilo(tipo::SMALL)
                    .line_height(px(17.0))
                    .text_color(t.text_muted)
                    .child(SharedString::from(c.clone())),
            );
        }

        if let Some(p) = self.proposta {
            topo = topo.child(p);
        }

        // Decisões.
        let mut titulo = linha(8.0).child(titulo_de_secao(tr("Decisions", "Decisões"), &t));
        if !vm.decisoes.is_empty() {
            titulo = titulo.child(Contador::new(vm.decisoes.len() as u32));
        }
        let mut lista = coluna(8.0)
            .id("decisoes")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(14.0))
            .pt(px(12.0))
            .pb(px(12.0))
            .role(Role::List)
            .aria_label(tr("Decisions", "Decisões"))
            .child(titulo);
        if vm.vazia() {
            // Caixa tracejada: check, "Ninguém espera você", quantos trabalham e o caminho para as respondidas.
            let mut link = linha(4.0)
                .id("ver-respondidas")
                .mt(px(4.0))
                .estilo(tipo::SMALL)
                .peso(600.0)
                .text_color(t.text)
                .cursor_pointer()
                .role(Role::Link)
                .aria_label(tr(
                    "See the answered ones in History",
                    "Ver as respondidas no Histórico",
                ))
                .child(tr(
                    "See the answered ones in History",
                    "Ver as respondidas no Histórico",
                ))
                .child(Icon::new(IconName::ChevronRight).size(px(12.0)));
            if let Some(f) = self.ao_ver_historico.clone() {
                link = link.on_click(move |ev, w, cx| f(ev, w, cx));
            }
            lista = lista.child(
                coluna(6.0)
                    .id("ninguem-espera")
                    .p(px(14.0))
                    .border_1()
                    .border_dashed()
                    .border_color(t.border_hover)
                    .role(Role::Status)
                    .child(Icon::new(IconName::Check).size(px(16.0)).color(t.success))
                    .child(
                        div()
                            .estilo(tipo::BODY_STRONG)
                            .text_color(t.text)
                            .child(tr("Nobody is waiting for you", "Ninguém espera você")),
                    )
                    .child(
                        div()
                            .estilo(tipo::SMALL)
                            .line_height(px(17.0))
                            .text_color(t.text_muted)
                            .child(SharedString::from(vm.texto_do_vazio())),
                    )
                    .child(link),
            );
        }
        let mut campo_livre = self.campo_livre;
        let mut recolhidas = 0usize;
        let mut abaixo: Vec<(usize, &str)> = Vec::new();
        for (i, d) in vm.decisoes.iter().enumerate() {
            let aberta = i == vm.aberta;
            if !aberta {
                recolhidas += 1;
                if self.cabem.is_some_and(|n| recolhidas > n) {
                    abaixo.push((i, d.agente.as_str()));
                    continue;
                }
            }
            let mut card = Decisao::new(d)
                .recolhida(!aberta)
                .em_foco(aberta && self.em_foco);
            if aberta {
                if let Some(c) = campo_livre.take() {
                    card = card.campo_livre(c);
                }
                card = card.respondendo(self.respondendo.filter(|(j, _)| *j == i).map(|(_, r)| r));
                if let Some(f) = self.ao_responder.clone() {
                    card = card.ao_responder(move |r, e, w, cx| f(i, r, e, w, cx));
                }
                if let Some(f) = self.ao_escolher.clone() {
                    card = card.ao_escolher(move |r, e, w, cx| f(i, r, e, w, cx));
                }
                if let Some(f) = self.ao_abrir_terminal.clone() {
                    card = card.ao_abrir_terminal(move |e, w, cx| f(i, e, w, cx));
                }
            } else if let Some(f) = self.ao_abrir.clone() {
                card = card.ao_clicar(move |e, w, cx| f(i, e, w, cx));
            }
            lista = lista.child(card);
        }
        if let Some(&(primeira, _)) = abaixo.first() {
            let nomes = abaixo
                .iter()
                .map(|(_, n)| *n)
                .collect::<Vec<_>>()
                .join(", ");
            let mut mais =
                linha(8.0)
                    .id("decisoes-abaixo")
                    .flex_none()
                    .h(px(32.0))
                    .px(px(10.0))
                    .border_1()
                    .border_dashed()
                    .border_color(t.border_hover)
                    .estilo(tipo::CAPTION)
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .cursor_pointer()
                    .role(Role::Button)
                    .aria_label(trf!(
                        "{} more decisions below: {nomes}",
                        "Mais {} decisões abaixo: {nomes}",
                        abaixo.len()
                    ))
                    .child(div().flex_none().peso(600.0).text_color(t.text).child(
                        SharedString::from(trf!("+{} below", "+{} abaixo", abaixo.len())),
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(t.text_muted)
                            .child(SharedString::from(nomes)),
                    );
            if let Some(f) = self.ao_abrir.clone() {
                mais = mais.on_click(move |e, w, cx| f(primeira, e, w, cx));
            }
            lista = lista.child(mais);
        }

        // Pé: dica de teclas.
        let pe = linha(4.0)
            .flex_none()
            .h(px(34.0))
            .px(px(14.0))
            .border_t_1()
            .border_color(t.border)
            .estilo(tipo::CAPTION)
            .peso(400.0)
            .text_color(t.text_muted)
            .whitespace_nowrap();
        let pe = if com_erro {
            pe.child(tr(
                "The agents' decisions are still here.",
                "As decisões dos agentes continuam aqui.",
            ))
        } else if self.campo_focado {
            pe.child(Tecla::new("Enter"))
                .child(tr("sends", "envia"))
                .child(div().w(px(8.0)))
                .child(Tecla::new("Shift"))
                .child(Tecla::new("Enter"))
                .child(tr("new line", "nova linha"))
        } else if self.recrutando > 0 {
            let recruta = match self.recrutando {
                1 => tr("recruits", "recruta").to_owned(),
                n => trf!("recruits all {n}", "recruta os {n}"),
            };
            pe.child(Tecla::new("Enter"))
                .child(SharedString::from(recruta))
                .child(div().w(px(8.0)))
                .child(Tecla::new("Esc"))
                .child(tr(
                    "cancels and goes back to the decisions",
                    "cancela e volta às decisões",
                ))
        } else {
            if vm.vazia() {
                pe.child(Tecla::new("/"))
                    .child(tr("ask the team", "pedir ao time"))
            } else {
                // Na coluna estreita (320 px) a dica encurta para caber numa linha.
                let aceita = if self.largura < medida::COLUNA {
                    tr("accepts", "aceita")
                } else {
                    tr("accepts the recommended", "aceita a recomendada")
                };
                pe.child(Tecla::new("Enter"))
                    .child(aceita)
                    .child(div().w(px(8.0)))
                    .child(Tecla::new("1"))
                    .child(Tecla::new("2"))
                    .child(tr("choose", "escolhem"))
                    .child(div().w(px(8.0)))
                    .child(Tecla::new("J"))
                    .child(Tecla::new("K"))
                    .child(tr("move", "passam"))
            }
        };

        coluna(0.0)
            .id("coluna-do-coordenador")
            .flex_none()
            .w(px(self.largura))
            .h_full()
            .bg(t.surface)
            .border_r_1()
            .border_color(t.border)
            .role(Role::Complementary)
            .aria_label(tr("Coordinator and decisions", "Coordenador e decisões"))
            .child(topo)
            .child(lista)
            .child(pe)
    }
}

/// Width of the collapsed column.
pub const LARGURA_RECOLHIDA: f32 = 44.0;

/// The collapsed column: a narrow strip with the expand button, the coordinator's state and, when someone waits for the
/// owner, the pink mark with the number (clicking expands). Nothing vanishes without a trace: the number is the
/// decision box's.
#[derive(IntoElement)]
pub struct ColunaRecolhida {
    vm: ColunaVm,
    ao_expandir: Option<AoClicar>,
}

impl ColunaRecolhida {
    pub fn new(vm: &ColunaVm) -> Self {
        Self {
            vm: vm.clone(),
            ao_expandir: None,
        }
    }

    pub fn ao_expandir(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_expandir = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ColunaRecolhida {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let n = self.vm.decisoes.len();
        let mut expandir = Botao::icone(
            "expandir-coluna",
            IconName::PanelLeftOpen,
            tr(
                "Show the coordinator's column ([)",
                "Mostrar a coluna do coordenador ([)",
            ),
        )
        .tamanho(TamanhoBotao::Sm)
        .vao_do_foco(t.surface);
        if let Some(f) = self.ao_expandir.clone() {
            expandir = expandir.ao_clicar(move |e, w, cx| f(e, w, cx));
        }
        let estado = self.vm.coordenador.estado;
        let mut c = coluna(10.0)
            .id("coluna-recolhida")
            .flex_none()
            .items_center()
            .w(px(LARGURA_RECOLHIDA))
            .h_full()
            .pt(px(8.0))
            .bg(t.surface)
            .border_r_1()
            .border_color(t.border)
            .role(Role::Complementary)
            .aria_label(match n {
                0 => tr(
                    "Coordinator and decisions, collapsed; no one is waiting for you",
                    "Coordenador e decisões, recolhidos; ninguém espera você",
                )
                .to_owned(),
                n => trf!(
                    "Coordinator and decisions, collapsed; {n} waiting for you",
                    "Coordenador e decisões, recolhidos; {n} esperando você"
                ),
            })
            .child(expandir)
            .child(
                div()
                    .id("coordenador-recolhido")
                    .size(px(20.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(trf!(
                            "Coordinator: {}",
                            "Coordenador: {}",
                            estado.palavra()
                        ))
                        .build(w, cx)
                    })
                    .child(forma("coordenador-recolhido-forma", estado, false, &t)),
            );
        if n > 0 {
            // Pink only for "waiting for you", with the number and the shape (state never by color alone).
            let mut marca = coluna(4.0)
                .id("esperando-recolhido")
                .items_center()
                .w(px(32.0))
                .py(px(6.0))
                .bg(t.agent_waiting_bg)
                .border_1()
                .border_color(t.agent_waiting)
                .cursor_pointer()
                .role(Role::Button)
                .aria_label(trf!(
                    "{n} waiting for you: show the decisions",
                    "{n} esperando você: mostrar as decisões"
                ))
                .tooltip(move |w, cx| {
                    gpui_component::tooltip::Tooltip::new(trf!(
                        "{n} waiting for you · show the decisions",
                        "{n} esperando você · mostrar as decisões"
                    ))
                    .build(w, cx)
                })
                .child(forma(
                    "esperando-recolhido-forma",
                    crate::modelo::Estado::EsperandoVoce,
                    false,
                    &t,
                ))
                .child(Contador::new(n as u32));
            if let Some(f) = self.ao_expandir {
                marca = marca.on_click(move |e, w, cx| f(e, w, cx));
            }
            c = c.child(marca);
        } else {
            c = c.child(
                div()
                    .id("ninguem-espera-recolhido")
                    .tooltip(|w, cx| {
                        gpui_component::tooltip::Tooltip::new(tr(
                            "No one is waiting for you",
                            "Ninguém espera você",
                        ))
                        .build(w, cx)
                    })
                    .child(Icon::new(IconName::Check).size(px(14.0)).color(t.success)),
            );
        }
        c
    }
}
