//! Foco de um agente (direção A): abre no lugar do canvas, com a coluna do coordenador ao lado. Cabeçalho, linha da
//! sessão de 30 px (curta abaixo de 900 px, com `I` para Detalhes), o terminal ocupando o espaço e a pendência no pé
//! até metade da altura. `L`/`M` recolhem e o app lembra; `P` manda prompt, `/` busca na saída, `D` dispensa com 5 s
//! para desfazer, `J`/`K` passam ao próximo que espera, `Esc` volta ao canvas no mesmo enquadramento. Agente
//! encerrado fica cinza, só leitura. "Trocar modelo" é a parte 8 do contrato (decisão do dono, 21/12).

pub mod modelo;

use argos_core::tr;
use argos_core::trf;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, StyledText, Window, div,
    prelude::FluentBuilder, px, relative,
};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputEvent, InputState};
use hades_ui::{Icon, IconName};

pub use modelo::*;

use crate::app::Argos;
use crate::componentes::comum::{ComEstilo, coluna, dica_de_teclas, linha};
use crate::telas::giro;

use crate::componentes::{
    Botao, CampoDePrompt, Decisao, EventoDoPrompt, Faixa, IndicadorDeEstado, LinhaDaSessao,
    PainelDeDetalhes, Tamanho, Tecla, Vazio, botao_da_sessao,
};
use crate::estado::{Area, EstadoDoApp, Teclado};
use crate::modelo::{Estado, FaixaVm, FormaDaLinha, Pedido, TomDaFaixa, VazioVm};
use crate::telas::vazio_erro::centralizado;
use crate::tema::{Tema, fonte, medida, tema, tipo};

/// O pedaço do estado do app que é do foco.
#[derive(Clone, Debug, Default)]
pub struct EstadoDoFoco {
    /// Id do agente em foco.
    pub agente: Option<String>,
    /// `L`: lembrado para todos os agentes.
    pub sessao_recolhida: bool,
    /// `M`: lembrado para todos os agentes.
    pub pendencia_recolhida: bool,
    /// `I`: balão de Detalhes.
    pub detalhes_abertos: bool,
    /// Os agentes que a fonte entrega (vivos e encerrados há pouco).
    pub agentes: Vec<AgenteEmFoco>,
    /// Ids na ordem da caixa de decisões (para "1 de 4 esperando").
    pub fila: Vec<String>,
    pub busca: Option<Busca>,
    pub prompt_aberto: bool,
    pub dispensa: Option<Dispensa>,
    pub troca: Option<Troca>,
    /// "Copiado" por 2 s depois de copiar o diretório.
    pub copiado: bool,
    pub entradas: Option<EntradasDoFoco>,
    /// O terminal de verdade do agente em foco (tela vt100 da fonte, fonte 13/17), com o id da sessão.
    pub vivo: Option<(String, Entity<crate::terminal::Terminal>)>,
}

/// As entradas de texto do foco, criadas ao abrir a busca ou o prompt.
#[derive(Clone, Debug)]
pub struct EntradasDoFoco {
    pub busca: Entity<InputState>,
    pub prompt: Entity<CampoDePrompt>,
}

impl EstadoDoFoco {
    pub fn agente_em_foco(&self) -> Option<&AgenteEmFoco> {
        let id = self.agente.as_deref()?;
        self.agentes.iter().find(|a| a.id == id)
    }

    /// O que se lembra, para gravar.
    pub fn lembrado(&self) -> Lembrado {
        Lembrado {
            sessao_recolhida: self.sessao_recolhida,
            pendencia_recolhida: self.pendencia_recolhida,
        }
    }

    /// Troca de agente (J/K ou outro foco): busca, prompt, menu e detalhes fecham; o lembrado fica.
    pub fn focar(&mut self, agente: &str) {
        if self.agente.as_deref() != Some(agente) {
            self.agente = Some(agente.to_owned());
            self.busca = None;
            self.prompt_aberto = false;
            self.detalhes_abertos = false;
            if matches!(self.troca, Some(Troca::Menu { .. })) {
                self.troca = None;
            }
        }
    }

    /// `Esc` no foco: fecha o que está por cima. `false` quando não havia nada (então volta ao canvas).
    pub fn fechar_o_de_cima(&mut self) -> bool {
        if matches!(self.troca, Some(Troca::Menu { .. })) {
            self.troca = None;
        } else if self.busca.is_some() {
            self.busca = None;
        } else if self.prompt_aberto {
            self.prompt_aberto = false;
        } else if self.detalhes_abertos {
            self.detalhes_abertos = false;
        } else {
            return false;
        }
        true
    }
}

/// Largura da área do foco (janela menos trilho e coluna).
fn largura_da_area(window: &Window) -> f32 {
    f32::from(window.viewport_size().width) - medida::TRILHO - medida::COLUNA
}

pub fn render(estado: &EstadoDoApp, window: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let t = tema(cx);
    let f = &estado.foco;
    let Some(a) = f.agente_em_foco() else {
        return centralizado(Vazio::new(
            "foco-vazio",
            &VazioVm::Lista {
                titulo: tr("No agent in focus", "Nenhum agente em foco").into(),
                texto: tr(
                    "Select a node on the canvas and press F.",
                    "Selecione um nó no canvas e aperte F.",
                )
                .into(),
                acao: None,
            },
        ));
    };
    let largura = largura_da_area(window);
    let forma_ = FormaDaLinha::para_largura(largura);
    let teclado_no_terminal =
        matches!(&estado.teclado, Teclado::Terminal { agente } if *agente == a.id);

    let mut pilha = coluna(0.0)
        .id("foco")
        .size_full()
        .bg(t.surface)
        .role(Role::Region)
        .aria_label(SharedString::from(trf!(
            "Focus of {}",
            "Foco de {}",
            a.nome
        )))
        .child(cabecalho(
            estado,
            a,
            largura >= medida::FOCO_ESTREITO,
            &t,
            cx,
        ));
    if let Some(Troca::NaoConfirmou {
        modelo, anterior, ..
    }) = &f.troca
    {
        let mut vm = FaixaVm::new(
            TomDaFaixa::Aviso,
            tr(
                "The model switch was not confirmed.",
                "A troca de modelo não confirmou.",
            ),
        )
        .texto(trf!(
            " The request for {modelo} did not take effect in time",
            " O pedido de {modelo} não pegou no prazo"
        ));
        if let Some(an) = anterior {
            vm = vm.texto(trf!("; {} stays on {an}.", "; {} segue em {an}.", a.nome));
        }
        vm = vm.acao(tr("Try again", "Tentar de novo"));
        let modelo = modelo.clone();
        pilha = pilha.child(Faixa::new("faixa-troca", &vm).ao_agir(cx.listener(
            move |ar: &mut Argos, _, window, cx| {
                pedir_troca(ar, modelo.clone(), window, cx);
            },
        )));
    }
    let mut corpo = coluna(0.0).relative().flex_1().min_h_0();
    if !f.sessao_recolhida {
        let eu = cx.entity().downgrade();
        let eu2 = cx.entity().downgrade();
        let eu3 = cx.entity().downgrade();
        corpo = corpo.child(
            LinhaDaSessao::new(&a.sessao)
                .forma(forma_)
                .detalhes_abertos(f.detalhes_abertos)
                .copiado(f.copiado)
                .ao_copiar(move |_, _, cx| {
                    if let Some(e) = eu.upgrade() {
                        e.update(cx, copiar_diretorio);
                    }
                })
                .ao_detalhes(move |_, _, cx| {
                    if let Some(e) = eu2.upgrade() {
                        e.update(cx, |ar, cx| {
                            ar.estado.foco.detalhes_abertos = !ar.estado.foco.detalhes_abertos;
                            cx.notify();
                        });
                    }
                })
                .ao_abrir_squad(move |_, _, cx| {
                    if let Some(e) = eu3.upgrade() {
                        e.update(cx, |ar, cx| {
                            ar.estado.ir_para(crate::componentes::Destino::Squads);
                            cx.notify();
                        });
                    }
                }),
        );
    }
    corpo = corpo
        .child(terminal(estado, a, teclado_no_terminal, &t, cx))
        .child(pe_do_terminal(
            estado,
            a,
            teclado_no_terminal,
            &t,
            window,
            cx,
        ));
    if let Some(d) = pe_da_pendencia(estado, a, &t, cx) {
        corpo = corpo.child(d);
    }
    if f.detalhes_abertos {
        let eu = cx.entity().downgrade();
        corpo = corpo.child(
            div()
                .absolute()
                .top(px(if f.sessao_recolhida { 4.0 } else { 34.0 }))
                .right(px(6.0))
                .child(
                    PainelDeDetalhes::new(&a.detalhes)
                        .copiado(f.copiado)
                        .ao_copiar(move |_, _, cx| {
                            if let Some(e) = eu.upgrade() {
                                e.update(cx, copiar_diretorio);
                            }
                        }),
                ),
        );
    }
    if let Some(Troca::Menu { realce }) = &f.troca {
        corpo = corpo.child(menu_de_modelos(a, *realce, &t, cx));
    }
    pilha.child(corpo).into_any_element()
}

/// Cabeçalho de 48 px: voltar, nome, tipo e projeto, estado, posição na fila, Trocar modelo, Sessão e Dispensar.
fn cabecalho(
    estado: &EstadoDoApp,
    a: &AgenteEmFoco,
    largo: bool,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let f = &estado.foco;
    let esperando = a.estado.estado == Estado::EsperandoVoce;
    let erro = a.estado.estado == Estado::Erro || a.erro.is_some();
    let encerrado = a.encerrado.is_some();
    let saindo = f.dispensa.as_ref().is_some_and(|d| d.agente == a.id);
    let voltar = Botao::new(
        "voltar-ao-canvas",
        tr("Back to the canvas", "Voltar ao canvas"),
    )
    .fantasma()
    .tecla("Esc")
    .vao_do_foco(t.node_header)
    .ao_clicar(cx.listener(|ar: &mut Argos, _, window, cx| {
        ar.estado.foco.fechar_o_de_cima();
        ar.estado.area = Area::Canvas;
        ar.estado.teclado = Teclado::Argos;
        let fh = gpui::Focusable::focus_handle(ar, cx);
        window.focus(&fh, cx);
        cx.notify();
    }));
    let cor_nome = if encerrado { t.text_disabled } else { t.text };
    let mut esq = linha(8.0)
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .child(div().flex_none().child(voltar))
        .child(div().flex_none().w(px(1.0)).h(px(20.0)).bg(t.divider))
        .child(
            div()
                .flex_shrink_1()
                .min_w(px(64.0))
                .max_w(relative(0.4))
                .truncate()
                .font_family(fonte::SANS)
                .text_size(px(15.0))
                .line_height(px(20.0))
                .peso(600.0)
                .text_color(cor_nome)
                .child(SharedString::from(a.nome.clone())),
        )
        .child(
            div()
                .when(largo, |d| d.flex_none())
                .when(!largo, |d| d.flex_shrink_1().min_w_0())
                .truncate()
                .mono(11.0, 14.0)
                .text_color(if encerrado {
                    t.text_disabled
                } else {
                    t.text_muted
                })
                .child(SharedString::from(a.tipo_e_projeto())),
        );
    let mut estado_ag = a.estado.clone();
    if let Some((motivo, _)) = &a.encerrado {
        estado_ag = crate::modelo::EstadoDoAgente::new(Estado::Encerrado).com(motivo.clone());
    }
    if a.reconectando {
        esq = esq.child(
            linha(6.0)
                .flex_none()
                .ml(px(4.0))
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(giro("giro-reconectando", 12.0, t.text_muted))
                .child(tr("Reconnecting", "Reconectando")),
        );
    } else {
        esq = esq.child(
            div()
                .when(largo, |d| d.flex_none())
                .when(!largo, |d| {
                    d.flex_shrink_1().min_w(px(80.0)).overflow_hidden()
                })
                .ml(px(4.0))
                .child(IndicadorDeEstado::new("foco-estado", &estado_ag)),
        );
    }
    // Na janela estreita a posição na fila sai: J e K seguem valendo, e o estado diz que espera.
    if largo
        && esperando
        && let Some(p) = posicao_na_fila(&f.fila, &a.id)
    {
        esq = esq.child(
            linha(6.0)
                .flex_shrink_1()
                .min_w_0()
                .overflow_hidden()
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(div().truncate().child(SharedString::from(p)))
                .child(Tecla::new("J"))
                .child(Tecla::new("K")),
        );
    }
    // Trocar modelo: botão com os modelos do adaptador; trocando, o prazo; desabilitado com o motivo.
    let mut acoes = linha(6.0).flex_none();
    if !a.coordenador {
        acoes = acoes.child(controle_de_troca(f, a, largo, t, cx));
    }
    let contexto_cheio = a
        .sessao
        .contexto
        .filter(|c| c.quase_cheio())
        .and_then(|c| c.porcentagem());
    acoes = acoes.child(
        botao_da_sessao(f.sessao_recolhida, contexto_cheio, Default::default())
            .vao_do_foco(t.node_header)
            .ao_clicar(cx.listener(|ar: &mut Argos, _, _, cx| {
                alternar_sessao(ar, cx);
            })),
    );
    if encerrado || erro {
        let rotulo = if a.retoma {
            tr(
                "Recruit again with the same session",
                "Recrutar de novo com a mesma sessão",
            )
        } else {
            tr("Recruit again", "Recrutar de novo")
        };
        let id = a.id.clone();
        acoes = acoes.child(
            Botao::new("recrutar-de-novo", rotulo)
                .fantasma()
                .com_icone(IconName::RotateCw)
                .largura_maxima(220.0)
                .vao_do_foco(t.node_header)
                .ao_clicar(cx.listener(move |ar: &mut Argos, _, _, cx| {
                    crate::telas::ponte::recrutar_de_novo(ar, &id, cx);
                })),
        );
    } else if !a.coordenador {
        let mut d = Botao::new("dispensar", tr("Dismiss", "Dispensar"))
            .fantasma()
            .tecla("D")
            .vao_do_foco(t.node_header)
            .ao_clicar(cx.listener(|ar: &mut Argos, _, _, cx| dispensar(ar, cx)));
        if saindo {
            d = d.desativado(tr(
                "Dismissed: undo it in the notice of the terminal",
                "Dispensado: desfaça no aviso do terminal",
            ));
        }
        acoes = acoes.child(d);
    }
    let mut h = linha(8.0)
        .id("foco-cabecalho")
        .relative()
        .flex_none()
        .h(px(48.0))
        .pl(px(6.0))
        .pr(px(12.0))
        .min_w_0()
        .bg(if esperando {
            t.agent_waiting_bg
        } else {
            t.node_header
        })
        .border_b_1()
        .border_color(if erro { t.agent_error } else { t.border })
        .child(esq)
        .child(acoes);
    if esperando {
        h = h.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(3.0))
                .bg(t.agent_waiting),
        );
    }
    if erro {
        h = h.border_1().border_color(t.agent_error);
    }
    if saindo {
        h = h.opacity(0.85);
    }
    h.into_any_element()
}

fn controle_de_troca(
    f: &EstadoDoFoco,
    a: &AgenteEmFoco,
    largo: bool,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    if let Some(Troca::Trocando { agente, modelo, .. }) = &f.troca
        && *agente == a.id
    {
        let falta = f
            .troca
            .as_ref()
            .and_then(|x| x.restante_s(Instant::now()))
            .unwrap_or(0);
        return linha(6.0)
            .flex_none()
            .h(px(28.0))
            .px(px(8.0))
            .estilo(tipo::CAPTION)
            .peso(400.0)
            .text_color(t.text_muted)
            .id("trocando")
            .role(Role::Status)
            .aria_label(SharedString::from(trf!(
                "Switching to {modelo}",
                "Trocando para {modelo}"
            )))
            .child(giro("giro-troca", 12.0, t.text_muted))
            .child(
                div()
                    .text_color(t.text)
                    .peso(600.0)
                    .child(SharedString::from(trf!(
                        "Switching to {modelo}",
                        "Trocando para {modelo}"
                    ))),
            )
            .child(SharedString::from(format!("· {falta} s")))
            .into_any_element();
    }
    let aberto = matches!(f.troca, Some(Troca::Menu { .. }));
    // Na janela estreita o rótulo encurta; o nome acessível segue inteiro.
    let mut b = Botao::new(
        "trocar-modelo",
        if largo {
            tr("Switch model", "Trocar modelo")
        } else {
            tr("Model", "Modelo")
        },
    )
    .fantasma()
    .icone_depois(if aberto {
        IconName::ChevronUp
    } else {
        IconName::ChevronDown
    })
    .selecionado(aberto)
    .vao_do_foco(t.node_header)
    .nome_acessivel(tr(
        "Switch the model of this agent",
        "Trocar o modelo deste agente",
    ));
    match a.motivo_sem_troca() {
        Some(m) => b = b.desativado(m),
        None => {
            b = b.ao_clicar(cx.listener(|ar: &mut Argos, _, _, cx| {
                abrir_menu_de_troca(ar, cx);
            }))
        }
    }
    b.into_any_element()
}

/// Menu de modelos no estilo do menu do Hades-UI: fundo de superfície, 4 px de respiro, linha de base `primary` de
/// 2 px e a sombra flutuante. O atual leva o visto; `↑ ↓` passam e `Enter` troca.
fn menu_de_modelos(
    a: &AgenteEmFoco,
    realce: usize,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let mut m = coluna(0.0)
        .id("menu-de-modelos")
        .absolute()
        .top(px(-4.0))
        .right(px(150.0))
        .min_w(px(220.0))
        .p(px(4.0))
        .pb(px(6.0))
        .bg(t.surface)
        .border_1()
        .border_color(t.border)
        .border_b_2()
        .shadow(t.elev_float())
        .role(Role::Menu)
        .aria_label(tr("Models of the adapter", "Modelos do adaptador"))
        .child(
            div()
                .px(px(8.0))
                .pt(px(4.0))
                .pb(px(6.0))
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(SharedString::from(trf!(
                    "Models of {}",
                    "Modelos de {}",
                    a.tipo
                ))),
        );
    m = m.border_color(t.border);
    for (i, mo) in a.troca.modelos.iter().enumerate() {
        let atual = a.troca.atual.as_deref() == Some(mo.as_str());
        let mo2 = mo.clone();
        let hov = t.tint_hover;
        let mut item = linha(8.0)
            .id(("modelo", i))
            .px(px(8.0))
            .py(px(6.0))
            .cursor_pointer()
            .role(Role::MenuItem)
            .aria_label(SharedString::from(if atual {
                trf!("{mo}, in use", "{mo}, em uso")
            } else {
                mo.clone()
            }))
            .hover(move |s| s.bg(hov))
            .child(div().w(px(14.0)).flex_none().child(if atual {
                Icon::new(IconName::Check)
                    .size(px(14.0))
                    .color(t.text)
                    .into_any_element()
            } else {
                div().into_any_element()
            }))
            .child(
                div()
                    .flex_1()
                    .mono(12.0, 17.0)
                    .text_color(t.text)
                    .child(SharedString::from(mo.clone())),
            )
            .on_click(cx.listener(move |ar: &mut Argos, _, window, cx| {
                pedir_troca(ar, mo2.clone(), window, cx);
            }));
        if atual {
            item = item.child(
                div()
                    .flex_none()
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.text_muted)
                    .child(tr("in use", "em uso")),
            );
        }
        if i == realce {
            item = item.bg(t.tint_hover);
        }
        m = m.child(item);
    }
    m = m.child(div().px(px(8.0)).pt(px(6.0)).child(dica_de_teclas(
        &[
            (&["↑", "↓"], tr("move ·", "passam ·")),
            (&["Enter"], tr("switches ·", "troca ·")),
            (&["Esc"], tr("closes", "fecha")),
        ],
        t,
    )));
    // Linha de base `primary` de 2 px, como no menu do Hades-UI.
    m = m.child(
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(2.0))
            .bg(t.primary),
    );
    m.on_mouse_down_out(cx.listener(|ar: &mut Argos, _, _, cx| {
        if matches!(ar.estado.foco.troca, Some(Troca::Menu { .. })) {
            ar.estado.foco.troca = None;
            cx.notify();
        }
    }))
    .into_any_element()
}

/// O terminal do agente. Até o terminal desenhado do canvas entrar, mostra as linhas que a fonte entrega, com os
/// achados da busca marcados.
fn terminal(
    estado: &EstadoDoApp,
    a: &AgenteEmFoco,
    teclado: bool,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let f = &estado.foco;
    let encerrado = a.encerrado.is_some();
    let saindo = f.dispensa.as_ref().is_some_and(|d| d.agente == a.id);
    let mut saida = coluna(0.0)
        .id("foco-terminal")
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .justify_end()
        .px(px(12.0))
        .py(px(10.0))
        .bg(if encerrado { t.fill_1 } else { t.term_bg })
        .font_family(fonte::MONO)
        .text_size(px(12.0))
        .line_height(px(17.0))
        .role(Role::Log)
        .aria_label(SharedString::from(trf!(
            "Terminal of {}",
            "Terminal de {}",
            a.nome
        )));
    if teclado {
        saida = saida.border_2().border_color(t.focus);
    }
    if let Some(n) = a.descartadas {
        saida = saida.child(
            div()
                .mb(px(6.0))
                .pb(px(4.0))
                .border_b_1()
                .border_dashed()
                .border_color(t.term_muted)
                .estilo(tipo::CAPTION)
                .text_color(t.term_muted)
                .child(SharedString::from(trf!(
                    "The {} earlier lines were dropped · the scroll limit is 10,000", "As {} linhas anteriores foram descartadas · o limite de rolagem é 10\u{202f}000",
                    milhar(n)
                ))),
        );
    }
    if a.reconectando {
        saida = saida.child(
            linha(6.0)
                .mb(px(6.0))
                .estilo(tipo::CAPTION)
                .text_color(t.term_fg)
                .child(giro("giro-terminal", 12.0, t.term_fg))
                .child(tr(
                    "Reconnecting to the terminal",
                    "Reconectando ao terminal",
                )),
        );
    }
    // Com a tela da fonte, o foco mostra o terminal de verdade (cores, cursor, rolagem, seleção e teclado).
    if let Some((id, term)) = &f.vivo
        && *id == a.id
        && f.busca.is_none()
    {
        return saida
            .justify_start()
            .child(div().size_full().child(term.clone()))
            .into_any_element();
    }
    let achados = f.busca.as_ref();
    for (i, l) in a.linhas.iter().enumerate() {
        let cor = if encerrado || a.reconectando || l.apagada {
            t.term_muted
        } else {
            t.term_fg
        };
        let mut s = StyledText::new(SharedString::from(l.texto.clone()));
        if let Some(b) = achados {
            let marcas: Vec<_> = b
                .achados
                .iter()
                .enumerate()
                .filter(|(_, x)| x.linha == i)
                .map(|(k, x)| {
                    (
                        x.inicio..x.fim,
                        gpui::HighlightStyle {
                            background_color: Some(t.term_selection),
                            underline: (k == b.atual).then_some(gpui::UnderlineStyle {
                                thickness: px(1.0),
                                color: Some(t.term_fg),
                                wavy: false,
                            }),
                            ..Default::default()
                        },
                    )
                })
                .collect();
            if !marcas.is_empty() {
                s = s.with_highlights(marcas);
            }
        }
        let mut lin = div().whitespace_nowrap().text_color(cor).child(s);
        if saindo {
            lin = lin.opacity(0.5);
        }
        saida = saida.child(lin);
    }
    if teclado && a.aceita_digitacao() {
        saida = saida.child(
            linha(0.0)
                .text_color(t.term_fg)
                .child("> ")
                .child(div().w(px(7.0)).h(px(14.0)).bg(t.term_cursor)),
        );
    }
    if let Some(d) = &f.dispensa
        && d.agente == a.id
    {
        saida =
            saida.child(
                div()
                    .absolute()
                    .bottom(px(12.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        linha(12.0)
                            .pl(px(12.0))
                            .pr(px(4.0))
                            .py(px(4.0))
                            .bg(t.surface)
                            .border_1()
                            .border_color(t.border)
                            .shadow(t.elev_float())
                            .id("aviso-dispensa")
                            .role(Role::Status)
                            .estilo(tipo::SMALL)
                            .text_color(t.text)
                            .child(SharedString::from(d.texto(Instant::now())))
                            .child(Botao::new("desfazer", tr("Undo", "Desfazer")).ao_clicar(
                                cx.listener(|ar: &mut Argos, _, _, cx| desfazer(ar, cx)),
                            )),
                    ),
            );
    }
    if !encerrado && a.aceita_digitacao() {
        let id = a.id.clone();
        saida = saida
            .cursor_text()
            .on_click(cx.listener(move |ar: &mut Argos, _, _, cx| {
                ar.estado.teclado = Teclado::Terminal { agente: id.clone() };
                cx.notify();
            }));
    }
    saida.into_any_element()
}

/// Pé do terminal: contagem, e Buscar / Prompt; ou o campo de busca; ou o campo de prompt; ou "Teclado no terminal".
fn pe_do_terminal(
    estado: &EstadoDoApp,
    a: &AgenteEmFoco,
    teclado: bool,
    t: &Tema,
    window: &mut Window,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let f = &estado.foco;
    let base = || {
        linha(8.0)
            .flex_none()
            .min_w_0()
            .border_t_1()
            .border_color(t.border)
            .bg(t.surface)
            .whitespace_nowrap()
    };
    if teclado {
        return base()
            .h(px(32.0))
            .pl(px(12.0))
            .pr(px(6.0))
            .estilo(tipo::CAPTION)
            .peso(600.0)
            .text_color(t.text)
            .child(tr("Keyboard in the terminal", "Teclado no terminal"))
            .child(div().flex_1())
            .child(dica_de_teclas(
                &[
                    (
                        &["Ctrl", "]"],
                        tr("goes back to the focus · then", "volta ao foco · depois"),
                    ),
                    (&["Esc"], tr("goes back to the canvas", "volta ao canvas")),
                ],
                t,
            ))
            .into_any_element();
    }
    if let (Some(b), Some(e)) = (&f.busca, &f.entradas) {
        let focado = gpui::Focusable::focus_handle(e.busca.read(cx), cx).is_focused(window);
        let mut campo = linha(8.0)
            .w(px(260.0))
            .h(px(28.0))
            .pr(px(10.0))
            .bg(t.fill_1)
            .border_1()
            .border_color(t.focus)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&e.busca)
                        .appearance(false)
                        .small()
                        .aria_label(tr("Search the output", "Buscar na saída")),
                ),
            )
            .child(
                div()
                    .flex_none()
                    .mono(11.0, 14.0)
                    .text_color(t.text_muted)
                    .child(SharedString::from(b.contador())),
            );
        if focado && window.last_input_was_keyboard() {
            campo = campo.shadow(t.anel_de_foco());
        }
        return base()
            .px(px(12.0))
            .py(px(4.0))
            .gap(px(10.0))
            .child(campo)
            .child(dica_de_teclas(
                &[
                    (&["Enter"], tr("next ·", "próxima ·")),
                    (&["Esc"], tr("closes", "fecha")),
                ],
                t,
            ))
            .into_any_element();
    }
    if f.prompt_aberto
        && let Some(e) = &f.entradas
    {
        return coluna(4.0)
            .flex_none()
            .px(px(12.0))
            .pt(px(6.0))
            .pb(px(5.0))
            .border_t_1()
            .border_color(t.border)
            .bg(t.surface)
            .child(
                div()
                    .px(px(8.0))
                    .py(px(4.0))
                    .bg(t.fill_1)
                    .border_1()
                    .border_color(t.focus)
                    .child(e.prompt.clone()),
            )
            .child(dica_de_teclas(
                &[
                    (&["Ctrl", "Enter"], tr("sends ·", "envia ·")),
                    (&["Enter"], tr("breaks the line ·", "quebra linha ·")),
                    (&["Esc"], tr("closes", "fecha")),
                ],
                t,
            ))
            .into_any_element();
    }
    let mut p = base()
        .h(px(32.0))
        .pl(px(12.0))
        .pr(px(6.0))
        .mono(11.0, 14.0)
        .text_color(t.text_muted);
    let no_fim = true;
    p = p.child(SharedString::from(
        if a.encerrado.is_some() || a.reconectando {
            trf!("{} lines", "{} linhas", milhar(a.total_linhas))
        } else {
            contagem_de_linhas(a.total_linhas, no_fim)
        },
    ));
    p = p.child(div().flex_1());
    if let Some((_, hora)) = &a.encerrado {
        return p
            .child(
                div()
                    .font_family(fonte::SANS)
                    .child(SharedString::from(trf!(
                        "Read only · the process exited at {hora}",
                        "Só leitura · o processo saiu às {hora}"
                    ))),
            )
            .into_any_element();
    }
    if a.reconectando {
        return p
            .child(div().font_family(fonte::SANS).child(tr(
                "Read only until it reconnects",
                "Só leitura até reconectar",
            )))
            .into_any_element();
    }
    p = p
        .child(
            div()
                .font_family(fonte::SANS)
                .truncate()
                .min_w_0()
                .child(tr(
                    "Click the terminal to type",
                    "Clique no terminal para digitar",
                )),
        )
        .child(
            Botao::new("buscar", tr("Search", "Buscar"))
                .fantasma()
                .tamanho(Tamanho::Xs)
                .tecla("/")
                .vao_do_foco(t.surface)
                .ao_clicar(
                    cx.listener(|ar: &mut Argos, _, window, cx| abrir_busca(ar, window, cx)),
                ),
        )
        .child(
            Botao::new("prompt", "Prompt")
                .fantasma()
                .tamanho(Tamanho::Xs)
                .tecla("P")
                .vao_do_foco(t.surface)
                .ao_clicar(
                    cx.listener(|ar: &mut Argos, _, window, cx| abrir_prompt(ar, window, cx)),
                ),
        );
    p.into_any_element()
}

/// A pendência deitada no pé, até metade da altura (acima disso, rola por dentro); ou o motivo do erro.
fn pe_da_pendencia(
    estado: &EstadoDoApp,
    a: &AgenteEmFoco,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> Option<AnyElement> {
    let f = &estado.foco;
    if let Some((motivo, ultima)) = &a.erro {
        let id = a.tipo.clone();
        return Some(
            coluna(8.0)
                .flex_none()
                .px(px(12.0))
                .py(px(10.0))
                .border_t_1()
                .border_color(t.agent_error)
                .bg(t.surface)
                .estilo(tipo::SMALL)
                .line_height(px(17.0))
                .text_color(t.text)
                .child(SharedString::from(motivo.clone()))
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(8.0))
                        .bg(t.term_bg)
                        .mono(12.0, 17.0)
                        .text_color(t.term_fg)
                        .child(SharedString::from(ultima.clone())),
                )
                .child(div().flex().child(
                    Botao::new("ver-adaptador", tr("See adapter", "Ver adaptador")).ao_clicar(
                        cx.listener(move |ar: &mut Argos, _, _, cx| {
                            ar.estado.ir_para(crate::componentes::Destino::Adaptadores);
                            ar.estado.adaptadores.selecionado = Some(id.clone());
                            cx.notify();
                        }),
                    ),
                ))
                .into_any_element(),
        );
    }
    let p = a.pendencia.as_ref()?;
    let id_dec = p.id.clone();
    let id_dec2 = p.id.clone();
    let dec = Decisao::new(p)
        .no_pe_do_foco()
        .recolhida(f.pendencia_recolhida)
        .ao_recolher(cx.listener(|ar: &mut Argos, _, _, cx| alternar_pendencia(ar, cx)))
        .ao_responder({
            let eu = cx.entity().downgrade();
            move |i, _, _, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |ar, cx| {
                        crate::telas::ponte::responder(ar, &id_dec, i, cx)
                    });
                }
            }
        })
        .ao_escolher({
            let eu = cx.entity().downgrade();
            move |i, _, _, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |ar, cx| {
                        crate::telas::ponte::escolher(ar, &id_dec2, i, cx)
                    });
                }
            }
        });
    let longo = matches!(p.pedido, Pedido::Plano { .. } | Pedido::Pergunta { .. });
    Some(
        div()
            .id("foco-pendencia")
            .flex_none()
            .max_h(relative(0.5))
            .when_some_scroll(longo)
            .px(px(12.0))
            .py(px(if f.pendencia_recolhida { 6.0 } else { 10.0 }))
            .border_t_1()
            .border_color(t.border)
            .bg(t.surface)
            .child(dec)
            .into_any_element(),
    )
}

/// Rola por dentro quando o conteúdo pode passar da metade.
trait RolaSe {
    fn when_some_scroll(self, rola: bool) -> Self;
}

impl RolaSe for gpui::Stateful<gpui::Div> {
    fn when_some_scroll(self, rola: bool) -> Self {
        if rola { self.overflow_y_scroll() } else { self }
    }
}

// --- Ações do foco (chamadas pelo mapa de teclas em `telas::ligar_acoes`) ---

/// Grava o lembrado em `preferencias.json`, fora da thread de UI.
fn lembrar(a: &Argos, cx: &mut Context<Argos>) {
    // Without a file (the demo and the tests), the choice is of this window only.
    let Some(caminho) = a.estado.settings.file.clone() else {
        return;
    };
    let l = a.estado.foco.lembrado();
    cx.background_executor()
        .spawn(async move {
            let _ = argos_core::preferences::update(&caminho, |keys| {
                let mut v = serde_json::Value::Object(std::mem::take(keys));
                l.no_json(&mut v);
                if let serde_json::Value::Object(o) = v {
                    *keys = o;
                }
            });
        })
        .detach();
}

/// Lê o lembrado ao subir o app (fora da thread de UI).
pub fn carregar_lembrado(cx: &mut Context<Argos>) {
    cx.spawn(async move |this, cx| {
        let l = cx
            .background_executor()
            .spawn(async move {
                let caminho =
                    argos_core::caminhos::Caminhos::do_ambiente(&hades_core::Env::from_process())
                        .preferencias();
                std::fs::read_to_string(caminho)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .map(|v| Lembrado::de_json(&v))
            })
            .await;
        if let Some(l) = l {
            let _ = this.update(cx, |a, cx| {
                a.estado.foco.sessao_recolhida = l.sessao_recolhida;
                a.estado.foco.pendencia_recolhida = l.pendencia_recolhida;
                cx.notify();
            });
        }
    })
    .detach();
}

pub fn alternar_sessao(a: &mut Argos, cx: &mut Context<Argos>) {
    a.estado.foco.sessao_recolhida = !a.estado.foco.sessao_recolhida;
    lembrar(a, cx);
    cx.notify();
}

pub fn alternar_pendencia(a: &mut Argos, cx: &mut Context<Argos>) {
    a.estado.foco.pendencia_recolhida = !a.estado.foco.pendencia_recolhida;
    lembrar(a, cx);
    cx.notify();
}

fn copiar_diretorio(a: &mut Argos, cx: &mut Context<Argos>) {
    let Some(dir) = a
        .estado
        .foco
        .agente_em_foco()
        .and_then(|x| x.detalhes.diretorio.clone().or(x.sessao.diretorio.clone()))
    else {
        return;
    };
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(dir));
    a.estado.foco.copiado = true;
    cx.notify();
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(crate::tema::medidas::movimento::COPIADO)
            .await;
        let _ = this.update(cx, |a, cx| {
            a.estado.foco.copiado = false;
            cx.notify();
        });
    })
    .detach();
}

pub(crate) fn search_placeholder() -> &'static str {
    tr("Search the output", "Buscar na saída")
}

pub(crate) fn prompt_placeholder() -> &'static str {
    tr("Send a prompt to the agent", "Mande um prompt ao agente")
}

fn garantir_entradas(
    a: &mut Argos,
    window: &mut Window,
    cx: &mut Context<Argos>,
) -> EntradasDoFoco {
    if let Some(e) = &a.estado.foco.entradas {
        return e.clone();
    }
    let busca = cx.new(|cx| InputState::new(window, cx).placeholder(search_placeholder()));
    let prompt = cx.new(|cx| CampoDePrompt::new(prompt_placeholder(), 4, window, cx));
    cx.subscribe_in(
        &busca,
        window,
        |a: &mut Argos, e, ev: &InputEvent, window, cx| {
            match ev {
                InputEvent::Change => {
                    let q = e.read(cx).value().to_string();
                    let linhas = a
                        .estado
                        .foco
                        .agente_em_foco()
                        .map(|x| x.linhas.clone())
                        .unwrap_or_default();
                    if let Some(b) = a.estado.foco.busca.as_mut() {
                        b.procurar(&linhas, &q);
                    }
                }
                InputEvent::PressEnter { .. } => {
                    if let Some(b) = a.estado.foco.busca.as_mut() {
                        b.proximo();
                    }
                }
                InputEvent::Blur => {}
                _ => {}
            }
            let _ = window;
            cx.notify();
        },
    )
    .detach();
    cx.subscribe_in(
        &prompt,
        window,
        |a: &mut Argos, _, ev: &EventoDoPrompt, window, cx| {
            match ev {
                EventoDoPrompt::Enviar(texto) => {
                    if let Some(id) = a.estado.foco.agente.clone() {
                        crate::telas::ponte::mandar_prompt(a, &id, texto, cx);
                    }
                    a.estado.foco.prompt_aberto = false;
                    let fh = gpui::Focusable::focus_handle(a, cx);
                    window.focus(&fh, cx);
                }
                EventoDoPrompt::Fechar => {
                    a.estado.foco.prompt_aberto = false;
                    let fh = gpui::Focusable::focus_handle(a, cx);
                    window.focus(&fh, cx);
                }
                _ => {}
            }
            cx.notify();
        },
    )
    .detach();
    let e = EntradasDoFoco { busca, prompt };
    a.estado.foco.entradas = Some(e.clone());
    e
}

/// `/` no foco, com o teclado fora do terminal.
pub fn abrir_busca(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    let e = garantir_entradas(a, window, cx);
    a.estado.foco.prompt_aberto = false;
    a.estado.foco.busca = Some(Busca::default());
    e.busca.update(cx, |s, cx| s.set_value("", window, cx));
    cx.notify();
}

/// `P` no foco.
pub fn abrir_prompt(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    if !a
        .estado
        .foco
        .agente_em_foco()
        .is_some_and(AgenteEmFoco::aceita_digitacao)
    {
        return;
    }
    let e = garantir_entradas(a, window, cx);
    a.estado.foco.busca = None;
    a.estado.foco.prompt_aberto = true;
    e.prompt.update(cx, |p, cx| p.focar(window, cx));
    cx.notify();
}

/// `Esc` com a busca aberta fecha a busca (e devolve o teclado ao app).
pub fn esc(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) -> bool {
    if a.estado.foco.fechar_o_de_cima() {
        let fh = gpui::Focusable::focus_handle(a, cx);
        window.focus(&fh, cx);
        cx.notify();
        true
    } else {
        false
    }
}

/// `D`: dispensa com 5 s para desfazer; depois a sessão fecha.
pub fn dispensar(a: &mut Argos, cx: &mut Context<Argos>) {
    let Some(ag) = a.estado.foco.agente_em_foco() else {
        return;
    };
    if ag.coordenador || ag.encerrado.is_some() || a.estado.foco.dispensa.is_some() {
        return;
    }
    let d = Dispensa {
        agente: ag.id.clone(),
        nome: ag.nome.clone(),
        desde: Instant::now(),
    };
    let desde = d.desde;
    crate::telas::ponte::comecar_dispensa(a, &d.agente);
    a.estado.foco.dispensa = Some(d);
    cx.notify();
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let Ok(seguir) = this.update(cx, |a, cx| {
                let Some(d) = a.estado.foco.dispensa.clone() else {
                    return false;
                };
                if d.desde != desde {
                    return false;
                }
                if d.venceu(Instant::now()) {
                    a.estado.foco.dispensa = None;
                    crate::telas::ponte::dispensar(a, &d.agente, cx);
                    cx.notify();
                    return false;
                }
                cx.notify();
                true
            }) else {
                break;
            };
            if !seguir {
                break;
            }
        }
    })
    .detach();
}

/// Desfazer no aviso.
pub fn desfazer(a: &mut Argos, cx: &mut Context<Argos>) {
    if let Some(d) = a.estado.foco.dispensa.take() {
        crate::telas::ponte::desfazer_dispensa(a, &d.agente);
    }
    cx.notify();
}

fn abrir_menu_de_troca(a: &mut Argos, cx: &mut Context<Argos>) {
    let f = &mut a.estado.foco;
    f.troca = match f.troca {
        Some(Troca::Menu { .. }) => None,
        _ => {
            let atual = f
                .agente_em_foco()
                .and_then(|x| {
                    let at = x.troca.atual.as_deref()?;
                    x.troca.modelos.iter().position(|m| m == at)
                })
                .unwrap_or(0);
            Some(Troca::Menu { realce: atual })
        }
    };
    f.detalhes_abertos = false;
    cx.notify();
}

/// `↑ ↓` com o menu de modelos aberto.
pub fn mover_no_menu(a: &mut Argos, passo: i32, cx: &mut Context<Argos>) -> bool {
    let n = a
        .estado
        .foco
        .agente_em_foco()
        .map(|x| x.troca.modelos.len())
        .unwrap_or(0);
    if let Some(Troca::Menu { realce }) = &mut a.estado.foco.troca
        && n > 0
    {
        *realce = (*realce as i32 + passo).clamp(0, n as i32 - 1) as usize;
        cx.notify();
        return true;
    }
    false
}

/// `Enter` com o menu aberto: troca para o realçado.
pub fn escolher_no_menu(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) -> bool {
    let Some(Troca::Menu { realce }) = a.estado.foco.troca else {
        return false;
    };
    let Some(m) = a
        .estado
        .foco
        .agente_em_foco()
        .and_then(|x| x.troca.modelos.get(realce).cloned())
    else {
        return false;
    };
    pedir_troca(a, m, window, cx);
    true
}

/// Pede a troca e espera a confirmação até o prazo do adaptador; não confirmando, vira aviso.
fn pedir_troca(a: &mut Argos, modelo: String, _: &mut Window, cx: &mut Context<Argos>) {
    let Some(ag) = a.estado.foco.agente_em_foco().cloned() else {
        return;
    };
    if ag.troca.atual.as_deref() == Some(modelo.as_str()) {
        a.estado.foco.troca = None;
        cx.notify();
        return;
    }
    let prazo = Duration::from_secs(ag.troca.prazo_s.max(1));
    let desde = Instant::now();
    a.estado.foco.troca = Some(Troca::Trocando {
        agente: ag.id.clone(),
        modelo: modelo.clone(),
        desde,
        prazo,
    });
    crate::telas::ponte::trocar_modelo(a, &ag.id, &modelo, cx);
    cx.notify();
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let Ok(seguir) = this.update(cx, |a, cx| {
                let anterior = a
                    .estado
                    .foco
                    .agentes
                    .iter()
                    .find(|x| x.id == ag.id)
                    .and_then(|x| x.troca.atual.clone());
                let Some(tr) = a.estado.foco.troca.as_mut() else {
                    return false;
                };
                let Troca::Trocando { desde: d, .. } = tr else {
                    return false;
                };
                if *d != desde {
                    return false;
                }
                // Confirmou: o modelo atual do agente passou a ser o pedido.
                if anterior.as_deref() == Some(modelo.as_str()) {
                    a.estado.foco.troca = None;
                    cx.notify();
                    return false;
                }
                let virou_aviso = tr.conferir_prazo(Instant::now(), anterior);
                cx.notify();
                !virou_aviso
            }) else {
                break;
            };
            if !seguir {
                break;
            }
        }
    })
    .detach();
}

/// `J`/`K` no foco: o foco passa ao agente da próxima ou da decisão anterior, sem voltar ao canvas.
pub fn seguir_a_decisao(a: &mut Argos, cx: &mut Context<Argos>) {
    let i = a.estado.coluna.aberta;
    if let Some(d) = a.estado.coluna.decisoes.get(i) {
        let nome = d.agente.clone();
        let id = a
            .estado
            .foco
            .agentes
            .iter()
            .find(|x| x.nome == nome || x.id == nome)
            .map(|x| x.id.clone());
        if let Some(id) = id {
            a.estado.foco.focar(&id);
        }
    }
    cx.notify();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modelo::EstadoDoAgente;

    #[test]
    fn esc_fecha_o_de_cima_na_ordem_e_depois_deixa_voltar() {
        let mut f = EstadoDoFoco {
            troca: Some(Troca::Menu { realce: 0 }),
            busca: Some(Busca::default()),
            detalhes_abertos: true,
            ..Default::default()
        };
        assert!(f.fechar_o_de_cima());
        assert!(f.troca.is_none());
        assert!(f.fechar_o_de_cima());
        assert!(f.busca.is_none());
        assert!(f.fechar_o_de_cima());
        assert!(!f.detalhes_abertos);
        assert!(!f.fechar_o_de_cima());
    }

    #[test]
    fn focar_outro_agente_fecha_busca_e_mantem_o_lembrado() {
        let mut f = EstadoDoFoco {
            agente: Some("a".into()),
            sessao_recolhida: true,
            busca: Some(Busca::default()),
            prompt_aberto: true,
            agentes: vec![AgenteEmFoco::new(
                "b",
                "b",
                "codex",
                EstadoDoAgente::new(Estado::Ocioso),
            )],
            ..Default::default()
        };
        f.focar("b");
        assert_eq!(f.agente_em_foco().unwrap().id, "b");
        assert!(f.busca.is_none());
        assert!(!f.prompt_aberto);
        assert!(f.sessao_recolhida);
    }
}
