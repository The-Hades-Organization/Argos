//! Coluna do coordenador: 392 px fixos à esquerda. Pedido ao time no topo, decisões embaixo, a de cima aberta.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::comum::{ComEstilo, Contador, Tecla, coluna, linha};
use super::decisao::Decisao;
use super::estado_do_agente::IndicadorDeEstado;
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
    campo_livre: Option<AnyElement>,
    em_foco: bool,
    respondendo: Option<(usize, usize)>,
    ao_responder: Option<AoDecidir>,
    ao_escolher: Option<AoDecidir>,
    ao_abrir: Option<AoIndice>,
    ao_abrir_terminal: Option<AoIndice>,
    ao_recrutar_outro: Option<AoClicar>,
}

impl ColunaDoCoordenador {
    pub fn new(vm: &ColunaVm) -> Self {
        Self {
            vm: vm.clone(),
            campo: None,
            campo_livre: None,
            em_foco: true,
            respondendo: None,
            ao_responder: None,
            ao_escolher: None,
            ao_abrir: None,
            ao_abrir_terminal: None,
            ao_recrutar_outro: None,
        }
    }

    /// O campo "Peça ao time" (um [`super::Campo`] com [`super::CampoDePrompt`]). Sem ele, mostra o campo parado.
    pub fn campo(mut self, el: impl IntoElement) -> Self {
        self.campo = Some(el.into_any_element());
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
            .child(
                linha(8.0)
                    .child(titulo_de_secao("Coordenador", &t))
                    .child(div().flex_1())
                    .child(IndicadorDeEstado::new(
                        "coordenador-estado",
                        &vm.coordenador,
                    )),
            )
            .child(match self.campo {
                Some(c) => c,
                None => campo_parado(
                    if com_erro {
                        "Peça ao time"
                    } else {
                        "Peça ao time: recrutar, enquadrar, dispensar"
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
                .aria_label("Recrutar outro coordenador")
                .child("Recrutar outro");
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

        // Decisões.
        let mut titulo = linha(8.0).child(titulo_de_secao("Decisões", &t));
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
            .aria_label("Decisões")
            .child(titulo);
        if vm.vazia() {
            lista = lista.child(
                coluna(6.0)
                    .pt(px(36.0))
                    .px(px(4.0))
                    .child(
                        div()
                            .font_family(fonte::DISPLAY)
                            .text_size(px(18.0))
                            .line_height(px(24.0))
                            .text_color(t.text)
                            .child("Ninguém espera você."),
                    )
                    .child(
                        div()
                            .estilo(tipo::BODY)
                            .line_height(px(19.0))
                            .text_color(t.text_muted)
                            .child(SharedString::from(vm.texto_do_vazio())),
                    ),
            );
        }
        let mut campo_livre = self.campo_livre;
        for (i, d) in vm.decisoes.iter().enumerate() {
            let aberta = i == vm.aberta;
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
            pe.child("As decisões dos agentes continuam aqui.")
        } else {
            if vm.vazia() {
                pe.child(Tecla::new("/")).child("pedir ao time")
            } else {
                pe.child(Tecla::new("Enter"))
                    .child("aceita a recomendada")
                    .child(div().w(px(8.0)))
                    .child(Tecla::new("1"))
                    .child(Tecla::new("2"))
                    .child("escolhem")
                    .child(div().w(px(8.0)))
                    .child(Tecla::new("J"))
                    .child(Tecla::new("K"))
                    .child("passam")
            }
        };

        coluna(0.0)
            .id("coluna-do-coordenador")
            .flex_none()
            .w(px(medida::COLUNA))
            .h_full()
            .bg(t.surface)
            .border_r_1()
            .border_color(t.border)
            .role(Role::Complementary)
            .aria_label("Coordenador e decisões")
            .child(topo)
            .child(lista)
            .child(pe)
    }
}
