//! Nó de agente: cabeçalho com nome, tipo e estado; terminal ao vivo (slot); rodapé com modelo, custo e contexto.
//! Mais a célula do zoom distante (168 × 44), que também serve à faixa do squad.

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::botao::Forcado;
use super::comum::{ComEstilo, KeyboardTarget, Tecla, colchetes, linha};
use super::estado_do_agente::IndicadorDeEstado;
use crate::modelo::{Estado, Leitura, LinhaDeTerminal, NoDeAgenteVm};
use crate::tema::{Tema, medida, tema, tipo};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// O que ocupa o rodapé do nó.
pub enum RodapeDoNo {
    /// Modelo · esforço à esquerda; custo · contexto à direita, com a barra de 2 px.
    Normal,
    /// `P` abriu o campo de prompt no lugar do rodapé (o elemento é o campo, já em foco).
    Prompt(AnyElement),
    /// Um clique no corpo deu o teclado ao agente.
    TecladoNoTerminal,
}

#[derive(IntoElement)]
pub struct NoDeAgente {
    vm: NoDeAgenteVm,
    largura: f32,
    altura: f32,
    selecionado: bool,
    forcado: Forcado,
    terminal: Option<AnyElement>,
    rodape: RodapeDoNo,
    zoom_afastado: bool,
    ao_ir_ao_fim: Option<AoClicar>,
    ao_ver_ultimas: Option<AoClicar>,
    ao_clicar: Option<AoClicar>,
    linhas_novas_forcado: Forcado,
}

impl NoDeAgente {
    pub fn new(vm: &NoDeAgenteVm) -> Self {
        Self {
            vm: vm.clone(),
            largura: medida::NO_L,
            altura: medida::NO_A,
            selecionado: false,
            forcado: Forcado::Nenhum,
            terminal: None,
            rodape: RodapeDoNo::Normal,
            zoom_afastado: false,
            ao_ir_ao_fim: None,
            ao_ver_ultimas: None,
            ao_clicar: None,
            linhas_novas_forcado: Forcado::Nenhum,
        }
    }

    /// Tamanho na tela (o canvas aplica o zoom); padrão 480 × 320.
    pub fn tamanho(mut self, largura: f32, altura: f32) -> Self {
        self.largura = largura;
        self.altura = altura;
        self
    }

    /// Colchetes de canto em `select-mark`.
    pub fn selecionado(mut self, s: bool) -> Self {
        self.selecionado = s;
        self
    }

    /// Hover ou foco mostrados sem o ponteiro (galeria). O foco real vem do terminal com o teclado.
    pub fn forcado(mut self, f: Forcado) -> Self {
        self.forcado = f;
        self
    }

    /// O terminal de verdade; sem ele, o nó mostra as `linhas` do view-model.
    pub fn terminal(mut self, el: impl IntoElement) -> Self {
        self.terminal = Some(el.into_any_element());
        self
    }

    pub fn rodape(mut self, r: RodapeDoNo) -> Self {
        self.rodape = r;
        self
    }

    /// Zoom semântico afastado: vira célula com nome e estado.
    pub fn zoom_afastado(mut self, z: bool) -> Self {
        self.zoom_afastado = z;
        self
    }

    /// Clique ou `Enter` em "↓ N linhas novas": volta ao fim.
    pub fn ao_ir_ao_fim(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_ir_ao_fim = Some(Rc::new(f));
        self
    }

    /// "Ver as últimas linhas" do nó com erro.
    pub fn ao_ver_ultimas(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_ver_ultimas = Some(Rc::new(f));
        self
    }

    /// Clique no nó (seleciona).
    pub fn ao_clicar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_clicar = Some(Rc::new(f));
        self
    }

    /// Estado do aviso de linhas novas (galeria).
    pub fn linhas_novas_forcado(mut self, f: Forcado) -> Self {
        self.linhas_novas_forcado = f;
        self
    }
}

fn terminal_falso(linhas: &[LinhaDeTerminal], t: &Tema) -> AnyElement {
    let mut c = div().flex().flex_col();
    for l in linhas {
        let cor = if l.apagada { t.term_muted } else { t.term_fg };
        c = c.child(
            div()
                .whitespace_nowrap()
                .text_color(cor)
                .child(SharedString::from(l.texto.clone())),
        );
    }
    c.into_any_element()
}

/// Barra cheia do esqueleto.
fn barra_do_esqueleto(largura: Option<f32>, altura: f32, cor: gpui::Hsla) -> gpui::Div {
    let b = div().h(px(altura)).bg(cor);
    match largura {
        Some(w) => b.w(px(w)),
        None => b.w_full(),
    }
}

impl RenderOnce for NoDeAgente {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        if self.zoom_afastado {
            return CelulaDoAgente::new(&self.vm.id, &self.vm.nome, &self.vm.estado)
                .selecionado(self.selecionado)
                .into_any_element();
        }
        let vm = &self.vm;
        let estado = vm.estado.estado;
        let esperando = estado == Estado::EsperandoVoce;
        let erro = estado == Estado::Erro;
        let encerrado = estado == Estado::Encerrado;
        let (desatualizado, esqueleto) = match &vm.leitura {
            Leitura::AoVivo => (None, false),
            Leitura::Desatualizado { hora } => (Some(hora.clone()), false),
            Leitura::Esqueleto => (None, true),
        };
        let teclado = matches!(self.rodape, RodapeDoNo::TecladoNoTerminal);
        let fio = if esperando {
            t.agent_waiting
        } else if erro {
            t.agent_error
        } else if self.forcado == Forcado::Hover {
            t.border_hover
        } else {
            t.border
        };
        let id_no = ElementId::Name(SharedString::from(vm.id.clone()));

        // Cabeçalho.
        let cor_nome = if encerrado {
            t.text_disabled
        } else if esqueleto {
            t.text_muted
        } else {
            t.text
        };
        let cor_tipo = if encerrado {
            t.text_disabled
        } else {
            t.text_muted
        };
        let indicador = if esqueleto {
            IndicadorDeEstado::new(
                (id_no.clone(), "estado"),
                &crate::modelo::EstadoDoAgente::new(Estado::Iniciando)
                    .rotulo(tr("Reading", "Lendo")),
            )
        } else {
            let i = IndicadorDeEstado::new((id_no.clone(), "estado"), &vm.estado);
            if desatualizado.is_some() {
                i.sem_pulso()
            } else {
                i
            }
        };
        let mut cab = linha(8.0)
            .flex_none()
            .px(px(10.0))
            .py(px(7.0))
            .min_w_0()
            .bg(if esperando {
                t.agent_waiting_bg
            } else {
                t.node_header
            })
            .border_b_1()
            .border_color(t.border)
            .child(
                div()
                    .min_w_0()
                    .flex_shrink_1()
                    .truncate()
                    .estilo(tipo::BODY_STRONG)
                    .text_color(cor_nome)
                    .child(SharedString::from(vm.nome.clone())),
            )
            .child(
                div()
                    .flex_none()
                    .estilo(tipo::MONO_SMALL)
                    .text_color(cor_tipo)
                    .child(SharedString::from(vm.tipo.clone())),
            )
            .child(div().flex_1().min_w(px(4.0)))
            .child(indicador);
        if let Some(hora) = &desatualizado {
            cab = cab.child(
                linha(4.0)
                    .flex_none()
                    .estilo(tipo::MONO_SMALL)
                    .text_color(t.text_muted)
                    .child(
                        Icon::new(IconName::CircleDashed)
                            .size(px(12.0))
                            .color(t.text_muted),
                    )
                    .child(SharedString::from(trf!("at {hora}", "às {hora}"))),
            );
        }

        // Corpo (terminal).
        let (fundo_term, cor_term) = if encerrado {
            (t.fill_1, t.text_muted)
        } else if desatualizado.is_some() {
            (t.term_bg, t.term_muted)
        } else {
            (t.term_bg, t.term_fg)
        };
        let mut corpo = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(fundo_term)
            .text_color(cor_term)
            .font_family(crate::tema::fonte::MONO)
            .text_size(px(11.0))
            .line_height(px(15.0))
            .px(px(10.0))
            .py(px(8.0));
        if esqueleto {
            let barra = t.term_fg.opacity(0.12);
            corpo = corpo
                .pt(px(12.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(barra_do_esqueleto(Some(220.0), 8.0, barra))
                .child(barra_do_esqueleto(Some(300.0), 8.0, barra))
                .child(barra_do_esqueleto(Some(180.0), 8.0, barra));
        } else {
            let conteudo = match self.terminal {
                Some(el) => el,
                None => {
                    let mut linhas = vm.linhas.clone();
                    if desatualizado.is_some() {
                        for l in &mut linhas {
                            l.apagada = true;
                        }
                    }
                    let tt = Tema {
                        term_fg: cor_term,
                        ..t
                    };
                    terminal_falso(&linhas, &tt)
                }
            };
            corpo = corpo.child(conteudo);
        }
        if let (Some(n), None) = (vm.linhas_novas, &desatualizado) {
            let hover = t.border_hover;
            let anel = t.anel_de_foco();
            let mut aviso = div()
                .id((id_no.clone(), "linhas-novas"))
                .absolute()
                .right(px(10.0))
                .bottom(px(8.0))
                .px(px(8.0))
                .py(px(2.0))
                .bg(t.surface)
                .text_color(t.text)
                .border_1()
                .border_color(if self.linhas_novas_forcado == Forcado::Hover {
                    t.border_hover
                } else {
                    t.border
                })
                .estilo(tipo::CAPTION)
                .peso(600.0)
                .line_height(px(16.0))
                .cursor_pointer()
                .keyboard_target()
                .role(Role::Button)
                .aria_label(trf!(
                    "{n} new lines: go to the end",
                    "{n} linhas novas: ir ao fim"
                ))
                .hover(move |s| s.border_color(hover))
                .focus_visible(move |s| s.shadow(anel.clone()))
                .child(trf!("↓ {n} new lines", "↓ {n} linhas novas"));
            if self.linhas_novas_forcado == Forcado::Foco {
                aviso = aviso.shadow(t.anel_de_foco());
            }
            if let Some(f) = self.ao_ir_ao_fim.clone() {
                aviso = aviso.on_click(move |e, w, cx| f(e, w, cx));
            }
            corpo = corpo.child(aviso);
        }
        if let Some(hora) = &desatualizado {
            corpo = corpo.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .px(px(10.0))
                    .py(px(3.0))
                    .bg(t.term_bg)
                    .border_t_1()
                    .border_color(t.term_fg.opacity(0.14))
                    .text_color(t.term_fg)
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .child(trf!(
                        "Stopped at the screen of {hora} · does not take typing",
                        "Parado na tela de {hora} · não aceita digitação"
                    )),
            );
        }

        // Rodapé.
        let rodape: Option<AnyElement> = if encerrado {
            None
        } else {
            Some(match self.rodape {
                RodapeDoNo::Prompt(campo) => div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .flex_none()
                    .px(px(10.0))
                    .pt(px(6.0))
                    .pb(px(5.0))
                    .border_t_1()
                    .border_color(t.border)
                    .child(campo)
                    .child(super::campo::dica_do_prompt(&t))
                    .into_any_element(),
                RodapeDoNo::TecladoNoTerminal => linha(10.0)
                    .flex_none()
                    .px(px(10.0))
                    .py(px(5.0))
                    .border_t_1()
                    .border_color(t.border)
                    .estilo(tipo::CAPTION)
                    .peso(600.0)
                    .text_color(t.text)
                    .whitespace_nowrap()
                    .child(tr("Keyboard in the terminal", "Teclado no terminal"))
                    .child(div().flex_1())
                    .child(
                        linha(4.0)
                            .peso(400.0)
                            .text_color(t.text_muted)
                            .child(Tecla::new("Ctrl"))
                            .child(Tecla::new("]"))
                            .child(tr(
                                "or a click outside goes back to the canvas",
                                "ou clique fora volta ao canvas",
                            )),
                    )
                    .into_any_element(),
                RodapeDoNo::Normal => {
                    let mut r = linha(10.0)
                        .relative()
                        .flex_none()
                        .px(px(10.0))
                        .py(px(5.0))
                        .border_t_1()
                        .border_color(t.border)
                        .estilo(tipo::MONO_SMALL)
                        .text_color(if desatualizado.is_some() {
                            t.text_disabled
                        } else {
                            t.text_muted
                        })
                        .whitespace_nowrap();
                    if esqueleto {
                        r = r
                            .py(px(9.0))
                            .child(barra_do_esqueleto(Some(88.0), 6.0, t.fill_1))
                            .child(div().flex_1())
                            .child(barra_do_esqueleto(Some(64.0), 6.0, t.fill_1));
                    } else {
                        r = r
                            .child(SharedString::from(vm.rodape_modelo()))
                            .child(div().flex_1());
                        if erro {
                            let mut ver = linha(4.0)
                                .id((id_no.clone(), "ultimas"))
                                .font_family(crate::tema::fonte::SANS)
                                .peso(600.0)
                                .text_color(t.text)
                                .cursor_pointer()
                                .role(Role::Link)
                                .aria_label(tr("See the last lines", "Ver as últimas linhas"))
                                .child(tr("See the last lines", "Ver as últimas linhas"))
                                .child(Icon::new(IconName::ChevronRight).size(px(12.0)));
                            if let Some(f) = self.ao_ver_ultimas.clone() {
                                ver = ver.on_click(move |e, w, cx| f(e, w, cx));
                            }
                            r = r.child(ver);
                        } else {
                            let cheio = vm.contexto.quase_cheio();
                            let mut direita = linha(0.0);
                            let mut partes = Vec::new();
                            if let Some(c) = vm.rodape_custo() {
                                partes.push(c);
                            }
                            if !partes.is_empty() {
                                direita = direita
                                    .child(SharedString::from(partes.join(" · ")))
                                    .child(" · ");
                            }
                            direita = direita.child(
                                div()
                                    .when_cheio(cheio, &t)
                                    .child(SharedString::from(vm.contexto.texto())),
                            );
                            r = r.child(direita);
                            if let Some(p) = vm.contexto.porcentagem() {
                                let w = self.largura * f32::from(p) / 100.0;
                                r = r.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .bottom(px(-1.0))
                                        .h(px(2.0))
                                        .w(px(w))
                                        .bg(if cheio { t.agent_error } else { t.text_muted }),
                                );
                            }
                        }
                    }
                    r.into_any_element()
                }
            })
        };

        let mut no = div()
            .id(id_no.clone())
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.largura))
            .h(px(self.altura))
            .bg(t.surface)
            .border_1()
            .border_color(fio)
            .role(Role::Group)
            .aria_label(vm.nome_acessivel());
        if !esperando && !erro {
            let hover = t.border_hover;
            no = no.hover(move |s| s.border_color(hover));
        }
        if self.forcado == Forcado::Foco || teclado {
            no = no.shadow(t.anel_de_foco());
        }
        no = no.child(cab).child(corpo);
        if let Some(r) = rodape {
            no = no.child(r);
        }
        if esperando {
            no = no.child(
                div()
                    .absolute()
                    .top(px(-1.0))
                    .left(px(-1.0))
                    .right(px(-1.0))
                    .h(px(3.0))
                    .bg(t.agent_waiting),
            );
        }
        if self.selecionado {
            no = no.child(colchetes(&t));
        }
        if let Some(f) = self.ao_clicar {
            no = no.on_click(move |e, w, cx| f(e, w, cx));
        }
        no.into_any_element()
    }
}

trait QuaseCheio: Styled + Sized {
    fn when_cheio(self, cheio: bool, t: &Tema) -> Self {
        if cheio {
            self.text_color(t.agent_error)
                .font_weight(gpui::FontWeight(600.0))
        } else {
            self
        }
    }
}

impl<T: Styled> QuaseCheio for T {}

/// Célula do zoom distante (168 × 44): nome e estado, na posição do nó. Esperando e erro mantêm fio e fundo.
#[derive(IntoElement)]
pub struct CelulaDoAgente {
    id: ElementId,
    nome: SharedString,
    estado: crate::modelo::EstadoDoAgente,
    selecionado: bool,
}

impl CelulaDoAgente {
    pub fn new(id: &str, nome: &str, estado: &crate::modelo::EstadoDoAgente) -> Self {
        Self {
            id: ElementId::Name(SharedString::from(format!("celula-{id}"))),
            nome: SharedString::from(nome.to_owned()),
            estado: estado.clone(),
            selecionado: false,
        }
    }

    pub fn selecionado(mut self, s: bool) -> Self {
        self.selecionado = s;
        self
    }
}

impl RenderOnce for CelulaDoAgente {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let (fio, fundo) = match self.estado.estado {
            Estado::EsperandoVoce => (t.agent_waiting, Some(t.agent_waiting_bg)),
            Estado::Erro => (t.agent_error, None),
            _ => (t.border, None),
        };
        let mut c = div()
            .id(self.id.clone())
            .relative()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.0))
            .flex_none()
            .w(px(medida::CELULA_L))
            .h(px(medida::CELULA_A))
            .px(px(8.0))
            .bg(t.surface)
            .border_1()
            .border_color(fio)
            .role(Role::Group)
            .aria_label(format!("{}, {}", self.nome, self.estado.texto_acessivel()));
        if let Some(f) = fundo {
            c = c.child(div().absolute().inset_0().bg(f));
        }
        c = c
            .child(
                div()
                    .relative()
                    .truncate()
                    .estilo(tipo::LABEL)
                    .text_color(t.text)
                    .child(self.nome),
            )
            .child(
                div()
                    .relative()
                    .child(IndicadorDeEstado::new((self.id, "estado"), &self.estado)),
            );
        if self.selecionado {
            c = c.child(colchetes(&t));
        }
        c
    }
}
