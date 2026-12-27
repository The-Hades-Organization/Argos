//! Decisão: cartão de uma pendência, com a opção recomendada primeiro. Permissão, pergunta, plano, proposta e
//! "precisa de atenção" (agente com erro), no mesmo rosa.

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::botao::{Botao, Forcado, Tamanho, Variante};
use super::chip::Chip;
use super::comum::{ComEstilo, KeyboardTarget, Tecla, coluna, linha};
use super::estado_do_agente::forma;
use crate::modelo::{CartaoDaDecisao, DecisaoVm, Estado, Opcao, Pedido, Trecho};
use crate::tema::{Tema, fonte, tema, tipo};

type AoEscolher = Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App)>;
type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Texto corrido com identificadores em Chip.
pub fn texto_com_chips(_id: &str, trechos: &[Trecho], t: &Tema) -> AnyElement {
    let mut d = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_y(px(2.0))
        .estilo(tipo::BODY)
        .line_height(px(19.0))
        .text_color(t.text);
    for (i, tr) in trechos.iter().enumerate() {
        d = match tr {
            Trecho::Texto(s) => {
                // Uma caixa por palavra, para o texto quebrar entre os chips.
                let mut d = d;
                for (j, p) in s.split_inclusive(' ').enumerate() {
                    let _ = (i, j);
                    d = d.child(
                        div()
                            .whitespace_nowrap()
                            .child(SharedString::from(p.replace(' ', "\u{a0}"))),
                    );
                }
                d
            }
            Trecho::Id(s) => d.child(
                div()
                    .mx(px(3.0))
                    .child(Chip::id(SharedString::from(s.clone()))),
            ),
        };
    }
    d.into_any_element()
}

/// Bloco de comando: `term-bg` com fio, para não sumir no cartão escuro.
pub fn bloco_de_comando(texto: &str, t: &Tema) -> impl IntoElement {
    div()
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .bg(t.term_bg)
        .border_1()
        .border_color(t.border)
        .text_color(t.term_fg)
        .font_family(fonte::MONO)
        .text_size(px(12.0))
        .line_height(px(17.0))
        .child(SharedString::from(texto.to_owned()))
}

/// Estado de uma opção numerada.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EstadoDaOpcao {
    #[default]
    Normal,
    /// Fio `text`.
    Escolhida,
    Desativada,
}

/// Opção numerada: número, título em `body-strong`, descrição em `small`. A recomendada tem `tint-selected` e o
/// selo "Recomendada" com `check`.
#[derive(IntoElement)]
pub struct OpcaoNumerada {
    id: ElementId,
    numero: usize,
    opcao: Opcao,
    estado: EstadoDaOpcao,
    forcado: Forcado,
    ao_clicar: Option<AoClicar>,
}

impl OpcaoNumerada {
    pub fn new(id: impl Into<ElementId>, numero: usize, opcao: &Opcao) -> Self {
        Self {
            id: id.into(),
            numero,
            opcao: opcao.clone(),
            estado: EstadoDaOpcao::Normal,
            forcado: Forcado::Nenhum,
            ao_clicar: None,
        }
    }

    pub fn estado(mut self, e: EstadoDaOpcao) -> Self {
        self.estado = e;
        self
    }

    pub fn forcado(mut self, f: Forcado) -> Self {
        self.forcado = f;
        self
    }

    pub fn ao_clicar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_clicar = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for OpcaoNumerada {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let desativada = self.estado == EstadoDaOpcao::Desativada;
        let rec = self.opcao.recomendada && !desativada;
        let (mut fundo, mut fio) = if desativada {
            (None, t.divider)
        } else if rec {
            (Some(t.tint_selected), t.border_hover)
        } else {
            (Some(t.fill_1), t.border)
        };
        match (self.forcado, self.estado) {
            (_, EstadoDaOpcao::Escolhida) => fio = t.text,
            (Forcado::Hover, _) if !desativada => fio = t.border_hover,
            (Forcado::Pressionado, _) if !desativada => fundo = Some(t.tint_pressed),
            _ => {}
        }
        let cor_t = if desativada { t.text_disabled } else { t.text };
        let cor_d = if desativada {
            t.text_disabled
        } else {
            t.text_muted
        };
        let mut texto = coluna(0.0).flex_1().min_w_0().child(
            div()
                .estilo(tipo::BODY_STRONG)
                .text_color(cor_t)
                .child(SharedString::from(self.opcao.titulo.clone())),
        );
        if let Some(d) = &self.opcao.descricao {
            texto = texto.child(
                div()
                    .estilo(tipo::SMALL)
                    .line_height(px(17.0))
                    .text_color(cor_d)
                    .child(SharedString::from(d.clone())),
            );
        }
        let mut o = div()
            .id(self.id)
            .flex()
            .items_start()
            .gap(px(8.0))
            .px(px(10.0))
            .py(px(8.0))
            .border_1()
            .border_color(fio)
            .role(Role::RadioButton)
            .aria_label(format!(
                "{} {}{}",
                self.numero,
                self.opcao.titulo,
                if rec {
                    tr(", recommended", ", recomendada")
                } else {
                    ""
                }
            ))
            .aria_keyshortcuts(self.numero.to_string())
            .child(
                div()
                    .w(px(12.0))
                    .flex_none()
                    .mono(11.0, 18.0)
                    .peso(600.0)
                    .text_color(if desativada {
                        t.text_disabled
                    } else {
                        t.text_muted
                    })
                    .child(self.numero.to_string()),
            )
            .child(texto);
        if let Some(f) = fundo {
            o = o.bg(f);
        }
        if rec {
            o = o.child(
                linha(4.0)
                    .flex_none()
                    .estilo(tipo::CAPTION)
                    .peso(600.0)
                    .text_color(t.text)
                    .child(Icon::new(IconName::Check).size(px(12.0)).color(t.text))
                    .child(tr("Recommended", "Recomendada")),
            );
        }
        if self.forcado == Forcado::Foco {
            o = o.shadow(t.anel_de_foco());
        }
        if desativada {
            return o.into_any_element();
        }
        let (hover, press, anel) = (t.border_hover, t.tint_pressed, t.anel_de_foco());
        let mut o = o
            .cursor_pointer()
            .keyboard_target()
            .hover(move |s| s.border_color(hover))
            .active(move |s| s.bg(press))
            .focus_visible(move |s| s.shadow(anel.clone()));
        if let Some(f) = self.ao_clicar {
            o = o.on_click(move |e, w, cx| f(e, w, cx));
        }
        o.into_any_element()
    }
}

/// Cartão de uma decisão.
#[derive(IntoElement)]
pub struct Decisao {
    vm: DecisaoVm,
    cartao: CartaoDaDecisao,
    recolhida: bool,
    /// No pé do foco: resumo na cabeça e "Recolher/Expandir M".
    no_pe_do_foco: bool,
    respondendo: Option<usize>,
    campo_livre: Option<AnyElement>,
    ao_responder: Option<AoEscolher>,
    ao_escolher: Option<AoEscolher>,
    ao_recolher: Option<AoClicar>,
    ao_abrir_terminal: Option<AoClicar>,
    ao_clicar: Option<AoClicar>,
    forcado_recolher: Forcado,
}

impl Decisao {
    pub fn new(vm: &DecisaoVm) -> Self {
        Self {
            vm: vm.clone(),
            cartao: CartaoDaDecisao::NaFila,
            recolhida: false,
            no_pe_do_foco: false,
            respondendo: None,
            campo_livre: None,
            ao_responder: None,
            ao_escolher: None,
            ao_recolher: None,
            ao_abrir_terminal: None,
            ao_clicar: None,
            forcado_recolher: Forcado::Nenhum,
        }
    }

    /// Em foco (`J`/`K`): fio `agent-waiting` e ponto pulsando.
    pub fn em_foco(mut self, f: bool) -> Self {
        self.cartao = if f {
            CartaoDaDecisao::EmFoco
        } else {
            CartaoDaDecisao::NaFila
        };
        self
    }

    /// Só a cabeça (as decisões de baixo na coluna; a pendência recolhida no foco).
    pub fn recolhida(mut self, r: bool) -> Self {
        self.recolhida = r;
        self
    }

    /// A pendência deitada no pé do terminal do foco, com "Recolher M" / "Expandir M".
    pub fn no_pe_do_foco(mut self) -> Self {
        self.no_pe_do_foco = true;
        self
    }

    /// O botão de índice `i` mostra o giro; os outros ficam desativados.
    pub fn respondendo(mut self, i: Option<usize>) -> Self {
        self.respondendo = i;
        self
    }

    /// Campo de texto livre da pergunta ("Ou responda com texto"); o chamador guarda o estado.
    pub fn campo_livre(mut self, el: impl IntoElement) -> Self {
        self.campo_livre = Some(el.into_any_element());
        self
    }

    /// Botão de resposta `i` (na ordem de [`DecisaoVm::respostas`]).
    pub fn ao_responder(
        mut self,
        f: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_responder = Some(Rc::new(f));
        self
    }

    /// Opção `i` (na ordem de [`DecisaoVm::opcoes_em_ordem`]).
    pub fn ao_escolher(
        mut self,
        f: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_escolher = Some(Rc::new(f));
        self
    }

    pub fn ao_recolher(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_recolher = Some(Rc::new(f));
        self
    }

    /// Estado inferido: abrir o terminal antes de responder (`T`).
    pub fn ao_abrir_terminal(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_abrir_terminal = Some(Rc::new(f));
        self
    }

    /// Clique na cabeça (abre a decisão recolhida).
    pub fn ao_clicar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_clicar = Some(Rc::new(f));
        self
    }

    pub fn forcado_recolher(mut self, f: Forcado) -> Self {
        self.forcado_recolher = f;
        self
    }
}

impl RenderOnce for Decisao {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let id = ElementId::Name(SharedString::from(format!("decisao-{}", vm.id)));
        let em_foco = self.cartao == CartaoDaDecisao::EmFoco || self.no_pe_do_foco;
        let atencao = matches!(vm.pedido, Pedido::Atencao { .. });

        // Cabeça.
        let mut cab = linha(8.0)
            .id((id.clone(), "cabeca"))
            .flex_none()
            .min_w_0()
            .px(px(10.0))
            .py(px(7.0))
            .bg(t.agent_waiting_bg)
            .child(forma(
                (id.clone(), "ponto"),
                Estado::EsperandoVoce,
                em_foco,
                &t,
            ))
            .child(
                div()
                    .flex_none()
                    .max_w(px(160.0))
                    .truncate()
                    .estilo(tipo::BODY_STRONG)
                    .text_color(t.text)
                    .child(SharedString::from(vm.agente.clone())),
            );
        if self.recolhida {
            cab = cab.child(
                div()
                    .flex_none()
                    .estilo(tipo::CAPTION)
                    .peso(600.0)
                    .text_color(t.text)
                    .whitespace_nowrap()
                    .child(SharedString::from(vm.tipo_do_pedido())),
            );
            if self.no_pe_do_foco {
                cab = cab.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .ml(px(4.0))
                        .truncate()
                        .estilo(tipo::MONO_SMALL)
                        .text_color(t.text_muted)
                        .child(SharedString::from(vm.resumo())),
                );
            } else {
                cab = cab.child(div().flex_1());
            }
        } else {
            cab = cab.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .estilo(tipo::MONO_SMALL)
                    .text_color(t.text_muted)
                    .child(SharedString::from(vm.tipo_e_projeto())),
            );
            if atencao {
                cab = cab.child(
                    div()
                        .flex_none()
                        .estilo(tipo::CAPTION)
                        .peso(600.0)
                        .text_color(t.text)
                        .child(tr("Needs attention", "Precisa de atenção")),
                );
            }
        }
        if vm.inferido {
            cab = cab.child(
                div()
                    .flex_none()
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.text_muted)
                    .child(tr("(inferred)", "(inferido)")),
            );
        }
        cab = cab.child(
            div()
                .flex_none()
                .estilo(tipo::MONO_SMALL)
                .text_color(t.text_muted)
                .child(SharedString::from(vm.idade.clone())),
        );
        if self.no_pe_do_foco {
            let (rotulo, seta) = if self.recolhida {
                (tr("Expand", "Expandir"), IconName::ChevronUp)
            } else {
                (tr("Collapse", "Recolher"), IconName::ChevronDown)
            };
            let mut b = Botao::new((id.clone(), "recolher"), rotulo)
                .fantasma()
                .tamanho(Tamanho::Xs)
                .icone_depois(seta)
                .tecla("M")
                .forcado(self.forcado_recolher)
                .vao_do_foco(t.surface);
            if let Some(f) = self.ao_recolher.clone() {
                b = b.ao_clicar(move |e, w, cx| f(e, w, cx));
            }
            cab = cab.child(div().my(px(-3.0)).mr(px(-4.0)).child(b));
        }
        if let Some(f) = self.ao_clicar.clone() {
            cab = cab.cursor_pointer().on_click(move |e, w, cx| f(e, w, cx));
        }

        let mut cartao = div()
            .id(id.clone())
            .flex()
            .flex_col()
            .w_full()
            .min_w_0()
            .bg(t.canvas)
            .border_1()
            .border_color(if em_foco { t.agent_waiting } else { t.border })
            .role(Role::Group)
            .aria_label(vm.nome_acessivel())
            .child(cab);
        if self.recolhida {
            return cartao;
        }

        // Corpo.
        let mut corpo = coluna(8.0).p(px(10.0)).min_w_0();
        // No pé do foco, a permissão fica deitada: o comando à esquerda e as respostas à direita.
        let mut comando_deitado = None;
        match &vm.pedido {
            Pedido::Permissao {
                ferramenta,
                comando,
            } => {
                corpo = corpo.child(
                    div()
                        .estilo(tipo::BODY)
                        .line_height(px(19.0))
                        .text_color(t.text)
                        .child(trf!(
                            "Permission · {ferramenta}",
                            "Permissão · {ferramenta}"
                        )),
                );
                if self.no_pe_do_foco {
                    comando_deitado = Some(bloco_de_comando(comando, &t));
                } else {
                    corpo = corpo.child(bloco_de_comando(comando, &t));
                }
            }
            Pedido::Pergunta {
                texto, texto_livre, ..
            } => {
                corpo = corpo.child(texto_com_chips(&format!("{id}-q"), texto, &t));
                for (i, o) in vm.opcoes_em_ordem().into_iter().enumerate() {
                    let mut op = OpcaoNumerada::new((id.clone(), i.to_string()), i + 1, o);
                    if self.respondendo.is_some() {
                        op = op.estado(if self.respondendo == Some(i) {
                            EstadoDaOpcao::Escolhida
                        } else {
                            EstadoDaOpcao::Desativada
                        });
                    }
                    if let Some(f) = self.ao_escolher.clone() {
                        op = op.ao_clicar(move |e, w, cx| f(i, e, w, cx));
                    }
                    corpo = corpo.child(op);
                }
                if *texto_livre && let Some(c) = self.campo_livre {
                    corpo = corpo.child(c);
                }
            }
            Pedido::Plano { resumo, passos } => {
                corpo = corpo.child(
                    div()
                        .estilo(tipo::BODY)
                        .line_height(px(19.0))
                        .text_color(t.text)
                        .child(trf!(
                            "Plan · {} steps: {resumo}",
                            "Plano · {} passos: {resumo}",
                            passos.len()
                        )),
                );
                let mut lista = coluna(0.0);
                for (i, p) in passos.iter().enumerate() {
                    let mut c = coluna(2.0).flex_1().min_w_0().child(texto_com_chips(
                        &format!("{id}-p{i}"),
                        &p.texto,
                        &t,
                    ));
                    if let Some(d) = &p.desvio {
                        c = c.child(
                            linha(6.0)
                                .estilo(tipo::SMALL)
                                .text_color(t.text_muted)
                                .child(
                                    Icon::new(IconName::CornerDownLeft)
                                        .size(px(14.0))
                                        .color(t.text_muted),
                                )
                                .child(SharedString::from(d.clone())),
                        );
                    }
                    let mut passo = div().flex().gap(px(8.0)).py(px(6.0)).child(
                        div()
                            .w(px(14.0))
                            .flex_none()
                            .mono(11.0, 18.0)
                            .text_color(t.text_muted)
                            .child((i + 1).to_string()),
                    );
                    if i > 0 {
                        passo = passo.border_t_1().border_color(t.divider);
                    }
                    lista = lista.child(passo.child(c));
                }
                corpo = corpo.child(lista);
            }
            Pedido::Proposta { texto, .. } => {
                corpo = corpo.child(
                    div()
                        .estilo(tipo::BODY)
                        .line_height(px(19.0))
                        .text_color(t.text)
                        .child(SharedString::from(texto.clone())),
                );
                for (i, o) in vm.opcoes_em_ordem().into_iter().enumerate() {
                    let op = OpcaoNumerada::new(
                        (id.clone(), i.to_string()),
                        i + 1,
                        &Opcao {
                            recomendada: false,
                            ..o.clone()
                        },
                    );
                    corpo = corpo.child(op);
                }
            }
            Pedido::Atencao {
                motivo,
                ultimas_linhas,
            } => {
                corpo = corpo
                    .child(
                        div()
                            .estilo(tipo::BODY)
                            .line_height(px(19.0))
                            .text_color(t.text)
                            .child(SharedString::from(motivo.clone())),
                    )
                    .child(bloco_de_comando(ultimas_linhas, &t));
            }
        }
        if vm.inferido {
            let mut abrir = Botao::new(
                (id.clone(), "terminal"),
                tr("Open the terminal", "Abrir o terminal"),
            )
            .fantasma()
            .tamanho(Tamanho::Xs)
            .com_icone(IconName::SquareTerminal)
            .tecla("T");
            if let Some(f) = self.ao_abrir_terminal.clone() {
                abrir = abrir.ao_clicar(move |e, w, cx| f(e, w, cx));
            }
            corpo = corpo.child(
                linha(8.0)
                    .flex_wrap()
                    .estilo(tipo::SMALL)
                    .text_color(t.text_muted)
                    .child(tr(
                        "State read from the screen only. Check it before you answer.",
                        "Estado lido só da tela. Confira antes de responder.",
                    ))
                    .child(abrir),
            );
        }
        let respostas = vm.respostas();
        if !respostas.is_empty() {
            let mut fila = linha(6.0).flex_wrap();
            for (i, r) in respostas.iter().enumerate() {
                let mut b = Botao::new(
                    (id.clone(), format!("resposta-{i}")),
                    SharedString::from(r.rotulo.clone()),
                )
                .variante(Variante::from(r.papel))
                .vao_do_foco(t.canvas);
                if let Some(k) = &r.tecla {
                    b = b.tecla(SharedString::from(k.clone()));
                }
                match self.respondendo {
                    Some(j) if j == i => b = b.carregando(true),
                    Some(_) => b = b.desativado(tr("Answering", "Respondendo")),
                    None => {}
                }
                if let Some(f) = self.ao_responder.clone() {
                    b = b.ao_clicar(move |e, w, cx| f(i, e, w, cx));
                }
                fila = fila.child(b);
            }
            corpo = match comando_deitado.take() {
                Some(c) => corpo.child(
                    linha(12.0)
                        .items_start()
                        .child(div().flex_1().min_w_0().child(c))
                        .child(fila.flex_none()),
                ),
                None => corpo.child(fila),
            };
        }
        if let Some(c) = comando_deitado {
            corpo = corpo.child(c);
        }
        cartao = cartao.child(corpo);
        cartao
    }
}

/// Dica de teclas do rodapé da coluna.
pub fn dica_da_caixa(t: &Tema) -> impl IntoElement {
    linha(4.0)
        .estilo(tipo::CAPTION)
        .peso(400.0)
        .text_color(t.text_muted)
        .whitespace_nowrap()
        .child(Tecla::new("Enter"))
        .child(tr("accepts the recommended", "aceita a recomendada"))
        .child(div().w(px(8.0)))
        .child(Tecla::new("1"))
        .child(Tecla::new("2"))
        .child(tr("choose", "escolhem"))
        .child(div().w(px(8.0)))
        .child(Tecla::new("J"))
        .child(Tecla::new("K"))
        .child(tr("move", "passam"))
}
