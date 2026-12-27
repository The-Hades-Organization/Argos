//! O nó de agente no canvas, na escala do zoom: a mesma peça do design system ([`crate::componentes::NoDeAgente`]),
//! desenhada com cada medida multiplicada pelo zoom, com o terminal vivo no corpo, o cabeçalho que arrasta e o
//! rodapé que vira campo de prompt ou "Teclado no terminal". E a célula do zoom distante.

use argos_core::tr;
use argos_core::trf;
use gpui::{
    AnyElement, Div, ElementId, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, div, px,
};
use hades_ui::{Icon, IconName};

use crate::componentes::estado_do_agente::{cor_do_estado, forma, triangulo};
use crate::componentes::{ComEstilo, Tecla};
use crate::modelo::{Estado, EstadoDoAgente, Leitura, NoDeAgenteVm};
use crate::tema::medidas::Estilo;
use crate::tema::{Tema, medida, tipo};

/// Estilo de texto na escala.
pub trait NaEscala: Styled + Sized {
    fn estilo_z(self, e: Estilo, z: f32) -> Self {
        self.font_family(e.familia)
            .text_size(px(e.tamanho * z))
            .line_height(px(e.linha * z))
            .font_weight(FontWeight(e.peso))
    }
}

impl<T: Styled> NaEscala for T {}

/// Linha com vão na escala.
pub fn linha_z(vao: f32, z: f32) -> Div {
    div().flex().flex_row().items_center().gap(px(vao * z))
}

/// Indicador de estado na escala: forma + palavra (+ "(inferido)").
pub fn indicador(
    id: impl Into<ElementId>,
    e: &EstadoDoAgente,
    pulso: bool,
    z: f32,
    t: &Tema,
) -> Div {
    indicador_com(id, e, SharedString::from(e.texto()), pulso, z, t)
}

/// Indicador da célula (zoom distante e faixa do squad): "Esperando você" sem o tipo do pedido, que está na
/// caixa de decisões.
pub fn indicador_curto(
    id: impl Into<ElementId>,
    e: &EstadoDoAgente,
    pulso: bool,
    z: f32,
    t: &Tema,
) -> Div {
    let texto = if e.estado == Estado::EsperandoVoce {
        SharedString::from(e.estado.palavra())
    } else {
        SharedString::from(e.texto())
    };
    indicador_com(id, e, texto, pulso, z, t)
}

fn indicador_com(
    id: impl Into<ElementId>,
    e: &EstadoDoAgente,
    texto: SharedString,
    pulso: bool,
    z: f32,
    t: &Tema,
) -> Div {
    let est = e.estado;
    let (cor, peso) = if est.enfatizado() {
        (cor_do_estado(est, t), 600.0)
    } else {
        (t.text_muted, 500.0)
    };
    let mut l = linha_z(6.0, z)
        .flex_none()
        .whitespace_nowrap()
        .estilo_z(tipo::CAPTION, z)
        .font_weight(FontWeight(peso))
        .text_color(cor)
        .child(forma(id, est, pulso && est.pulsa(), t))
        .child(texto);
    if e.inferido {
        l = l.child(
            div()
                .font_weight(FontWeight(400.0))
                .text_color(t.text_muted)
                .child(tr("(inferred)", "(inferido)")),
        );
    }
    l
}

/// Colchetes de canto da seleção (medidas fixas: marcam, não escalam).
pub fn colchetes(t: &Tema) -> AnyElement {
    crate::componentes::comum::colchetes(t)
}

/// O que o rodapé mostra.
pub enum Rodape {
    Normal,
    /// Campo de prompt aberto (`P`), com a lista de comandos acima quando houver.
    Prompt(AnyElement),
    TecladoNoTerminal,
}

/// Ações do rodapé do erro e do encerrado.
pub struct AcoesDoRodape {
    pub recrutar_de_novo: Option<(SharedString, AnyElement)>,
    pub ver_ultimas: Option<AnyElement>,
}

/// Partes do nó que o canvas monta (com os ouvintes) e entrega.
pub struct PartesDoNo {
    pub cabecalho_extra: Option<AnyElement>,
    pub corpo: AnyElement,
    pub rodape: Rodape,
    pub acoes: AcoesDoRodape,
    pub aviso_linhas_novas: Option<AnyElement>,
}

/// Monta o nó. `largura`/`altura` já na tela; `z` é o zoom.
#[allow(clippy::too_many_arguments)]
pub fn no_de_agente(
    vm: &NoDeAgenteVm,
    largura: f32,
    altura: f32,
    z: f32,
    selecionado: bool,
    esmaecido: bool,
    pulso: bool,
    cabecalho: impl FnOnce(Div) -> gpui::Stateful<Div>,
    partes: PartesDoNo,
    t: &Tema,
) -> AnyElement {
    let s = |v: f32| px(v * z);
    let estado = vm.estado.estado;
    let esperando = estado == Estado::EsperandoVoce;
    let erro = estado == Estado::Erro;
    let encerrado = estado == Estado::Encerrado;
    let desatualizado = match &vm.leitura {
        Leitura::Desatualizado { hora } => Some(hora.clone()),
        _ => None,
    };
    let teclado = matches!(partes.rodape, Rodape::TecladoNoTerminal);
    let fio = if esperando {
        t.agent_waiting
    } else if erro {
        t.agent_error
    } else {
        t.border
    };
    let id_no = ElementId::Name(SharedString::from(vm.id.clone()));

    // Cabeçalho.
    let cor_nome = if encerrado { t.text_disabled } else { t.text };
    let cor_tipo = if encerrado {
        t.text_disabled
    } else {
        t.text_muted
    };
    let mut cab = linha_z(8.0, z)
        .flex_none()
        .px(s(10.0))
        .py(s(7.0))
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
                .estilo_z(tipo::BODY_STRONG, z)
                .text_color(cor_nome)
                .child(SharedString::from(vm.nome.clone())),
        )
        .child(
            div()
                .flex_none()
                .estilo_z(tipo::MONO_SMALL, z)
                .text_color(cor_tipo)
                .child(SharedString::from(vm.tipo.clone())),
        )
        .child(div().flex_1().min_w(s(4.0)))
        .child(indicador(
            ElementId::Name(SharedString::from(format!("{}-estado", vm.id))),
            &vm.estado,
            pulso && desatualizado.is_none(),
            z,
            t,
        ));
    if let Some(hora) = &desatualizado {
        cab = cab.child(
            linha_z(4.0, z)
                .flex_none()
                .estilo_z(tipo::MONO_SMALL, z)
                .text_color(t.text_muted)
                .child(
                    Icon::new(IconName::CircleDashed)
                        .size(s(12.0))
                        .color(t.text_muted),
                )
                .child(SharedString::from(trf!("at {hora}", "às {hora}"))),
        );
    }
    if let Some(extra) = partes.cabecalho_extra {
        cab = cab.child(extra);
    }
    let cab = cabecalho(cab);

    // Corpo.
    let fundo_term = if encerrado { t.fill_1 } else { t.term_bg };
    let mut corpo = div()
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_hidden()
        .bg(fundo_term)
        .px(s(10.0))
        .py(s(8.0))
        .child(partes.corpo);
    if let Some(a) = partes.aviso_linhas_novas {
        corpo = corpo.child(a);
    }
    if let Some(hora) = &desatualizado {
        corpo = corpo.child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .px(s(10.0))
                .py(s(3.0))
                .bg(t.term_bg)
                .border_t_1()
                .border_color(t.term_fg.opacity(0.14))
                .text_color(t.term_fg)
                .estilo_z(tipo::CAPTION, z)
                .font_weight(FontWeight(400.0))
                .child(trf!(
                    "Stopped at the screen of {hora} · does not take typing",
                    "Parado na tela de {hora} · não aceita digitação"
                )),
        );
    }

    // Rodapé.
    let rodape: AnyElement = match partes.rodape {
        Rodape::Prompt(campo) => div()
            .flex()
            .flex_col()
            .gap(s(4.0))
            .flex_none()
            .px(s(10.0))
            .pt(s(6.0))
            .pb(s(5.0))
            .border_t_1()
            .border_color(t.border)
            .child(campo)
            .into_any_element(),
        Rodape::TecladoNoTerminal => linha_z(10.0, z)
            .flex_none()
            .px(s(10.0))
            .py(s(5.0))
            .border_t_1()
            .border_color(t.border)
            .estilo_z(tipo::CAPTION, z)
            .font_weight(FontWeight(600.0))
            .text_color(t.text)
            .whitespace_nowrap()
            .overflow_hidden()
            .child(tr("Keyboard in the terminal", "Teclado no terminal"))
            .child(div().flex_1())
            .child(
                linha_z(4.0, z)
                    .font_weight(FontWeight(400.0))
                    .text_color(t.text_muted)
                    .child(Tecla::new("Ctrl"))
                    .child(Tecla::new("]"))
                    .child(tr(
                        "or a click outside goes back to the canvas",
                        "ou clique fora volta ao canvas",
                    )),
            )
            .into_any_element(),
        Rodape::Normal => {
            let mut r = linha_z(10.0, z)
                .relative()
                .flex_none()
                .px(s(10.0))
                .py(s(5.0))
                .border_t_1()
                .border_color(t.border)
                .estilo_z(tipo::MONO_SMALL, z)
                .text_color(if desatualizado.is_some() || encerrado {
                    t.text_disabled
                } else {
                    t.text_muted
                })
                .whitespace_nowrap()
                .overflow_hidden()
                .child(SharedString::from(vm.rodape_modelo()))
                .child(div().flex_1());
            let acoes = partes.acoes;
            if acoes.recrutar_de_novo.is_some() || acoes.ver_ultimas.is_some() {
                if let Some((_, el)) = acoes.recrutar_de_novo {
                    r = r.child(el);
                }
                if let Some(el) = acoes.ver_ultimas {
                    r = r.child(el);
                }
            } else if encerrado {
                if let Some(c) = vm.rodape_custo() {
                    r = r.child(SharedString::from(trf!("{c} in total", "{c} no total")));
                }
            } else {
                let cheio = vm.contexto.quase_cheio();
                let mut partes_txt = Vec::new();
                if let Some(c) = vm.rodape_custo() {
                    partes_txt.push(c);
                }
                let mut direita = linha_z(0.0, z);
                if !partes_txt.is_empty() {
                    direita = direita
                        .child(SharedString::from(partes_txt.join(" · ")))
                        .child(" · ");
                }
                let mut ctx = div().child(SharedString::from(vm.contexto.texto()));
                if cheio {
                    ctx = ctx.text_color(t.agent_error).font_weight(FontWeight(600.0));
                }
                r = r.child(direita.child(ctx));
                if let Some(p) = vm.contexto.porcentagem() {
                    let w = largura * f32::from(p) / 100.0;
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
            r.into_any_element()
        }
    };

    let mut no = div()
        .id(id_no)
        .relative()
        .flex()
        .flex_col()
        .w(px(largura))
        .h(px(altura))
        .bg(if encerrado { t.fill_1 } else { t.surface })
        .border_1()
        .border_color(fio)
        .role(Role::Group)
        .aria_label(vm.nome_acessivel());
    if !esperando && !erro {
        let hover = t.border_hover;
        no = no.hover(move |st| st.border_color(hover));
    }
    if teclado {
        no = no.shadow(t.anel_de_foco());
    }
    no = no.child(cab).child(corpo).child(rodape);
    if esperando {
        no = no.child(
            div()
                .absolute()
                .top(px(-1.0))
                .left(px(-1.0))
                .right(px(-1.0))
                .h(px((3.0 * z).max(2.0)))
                .bg(t.agent_waiting),
        );
    }
    if esmaecido {
        no = no.opacity(0.55);
    }
    if selecionado {
        no = no.child(colchetes(t));
    }
    no.into_any_element()
}

/// Célula do zoom distante (168 × 44 px de tela): nome e estado. Esperando e erro mantêm fio e fundo.
pub fn celula(
    id: &str,
    nome: &str,
    e: &EstadoDoAgente,
    selecionado: bool,
    pulso: bool,
    t: &Tema,
) -> gpui::Stateful<Div> {
    let (fio, fundo) = match e.estado {
        Estado::EsperandoVoce => (t.agent_waiting, Some(t.agent_waiting_bg)),
        Estado::Erro => (t.agent_error, None),
        _ => (t.border, None),
    };
    let mut c = div()
        .id(ElementId::Name(SharedString::from(format!("celula-{id}"))))
        .relative()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(2.0))
        .w(px(medida::CELULA_L))
        .h(px(medida::CELULA_A))
        .px(px(8.0))
        .bg(t.surface)
        .border_1()
        .border_color(fio)
        .role(Role::Group)
        .aria_label(format!("{nome}, {}", e.texto_acessivel()));
    if let Some(f) = fundo {
        c = c.child(div().absolute().inset_0().bg(f));
    }
    c = c
        .child(
            div()
                .relative()
                .truncate()
                .estilo(tipo::LABEL)
                .text_color(if e.estado == Estado::Encerrado {
                    t.text_disabled
                } else {
                    t.text
                })
                .child(SharedString::from(nome.to_owned())),
        )
        .child(div().relative().child(indicador_curto(
            ElementId::Name(SharedString::from(format!("celula-estado-{id}"))),
            e,
            pulso,
            1.0,
            t,
        )));
    if selecionado {
        c = c.child(colchetes(t));
    }
    c
}

/// Nó tracejado de uma proposta ("A recrutar"), na escala.
pub fn no_proposto(
    nome: &str,
    tipo_txt: &str,
    pasta: &str,
    largura: f32,
    altura: f32,
    z: f32,
    t: &Tema,
) -> AnyElement {
    let s = |v: f32| px(v * z);
    let rotulo = |r: &str, v: &str| {
        linha_z(0.0, z)
            .estilo_z(tipo::SMALL, z)
            .child(
                div()
                    .w(s(56.0))
                    .text_color(t.text_muted)
                    .child(SharedString::from(r.to_owned())),
            )
            .child(
                div()
                    .text_color(t.text)
                    .truncate()
                    .child(SharedString::from(v.to_owned())),
            )
    };
    div()
        .id(ElementId::Name(SharedString::from(format!(
            "proposto-{nome}"
        ))))
        .w(px(largura))
        .h(px(altura))
        .flex()
        .flex_col()
        .border_1()
        .border_dashed()
        .border_color(t.border_hover)
        .role(Role::Group)
        .aria_label(trf!("{nome}, to recruit", "{nome}, a recrutar"))
        .child(
            linha_z(8.0, z)
                .px(s(10.0))
                .py(s(7.0))
                .border_b_1()
                .border_dashed()
                .border_color(t.border)
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .estilo_z(tipo::BODY_STRONG, z)
                        .text_color(t.text)
                        .child(SharedString::from(nome.to_owned())),
                )
                .child(indicador(
                    ElementId::Name(SharedString::from(format!("proposto-{nome}"))),
                    &EstadoDoAgente::new(Estado::Iniciando).rotulo(tr("To recruit", "A recrutar")),
                    false,
                    z,
                    t,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(s(4.0))
                .px(s(10.0))
                .py(s(10.0))
                .child(rotulo(tr("Type", "Tipo"), tipo_txt))
                .child(rotulo(tr("Folder", "Pasta"), pasta)),
        )
        .into_any_element()
}

/// Ícone de triângulo de erro (para a contagem fora do quadro).
pub fn marca(estado: Estado, t: &Tema) -> AnyElement {
    match estado {
        Estado::Erro => triangulo(cor_do_estado(estado, t)),
        e => div()
            .size(px(medida::FORMA_ESTADO))
            .rounded_full()
            .bg(cor_do_estado(e, t))
            .into_any_element(),
    }
}

/// Cor neutra de um fio de grupo.
pub fn fio_do_quadro(t: &Tema) -> Hsla {
    t.border_hover
}
