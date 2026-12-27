//! Linha da sessão: os dados do agente no topo do foco, numa linha de 30 px. Abaixo de 900 px vira a forma
//! curta, e branch, diretório e squad vão para os Detalhes (`I`).

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, px,
};
use hades_ui::IconName;

use super::botao::{Botao, Forcado, Tamanho};
use super::comum::{ComEstilo, linha};
use crate::modelo::{Contexto, FormaDaLinha, LinhaDaSessaoVm, formato};
use crate::tema::{Tema, fonte, medida, tema, tipo};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Botão "Copiar" que vira "Copiado" por 2 s sem mudar de largura.
pub fn botao_copiar(id: impl Into<ElementId>, copiado: bool, o_que: &str) -> Botao {
    let b = if copiado {
        Botao::new(id, tr("Copied", "Copiado")).com_icone(IconName::Check)
    } else {
        Botao::new(id, tr("Copy", "Copiar"))
    };
    b.fantasma()
        .tamanho(Tamanho::Xs)
        .largura_minima(64.0)
        .nome_acessivel(if copiado {
            trf!("Copied {o_que}", "{o_que} copiado")
        } else {
            trf!("Copy {o_que}", "Copiar {o_que}")
        })
}

/// Medidor do contexto: número e uma barrinha de 40 px.
pub fn medidor_de_contexto(c: Contexto, t: &Tema) -> gpui::Div {
    let cheio = c.quase_cheio();
    let cor = if cheio { t.agent_error } else { t.text_muted };
    let mut d = linha(6.0).text_color(cor);
    match c.porcentagem() {
        Some(p) => {
            d = d
                .child(
                    div()
                        .font_family(fonte::SANS)
                        .child(tr("context", "contexto")),
                )
                .child(div().when_peso(cheio).child(SharedString::from(if cheio {
                    trf!(
                        "{} · almost full",
                        "{} · quase cheio",
                        formato::porcentagem(p)
                    )
                } else {
                    formato::porcentagem(p)
                })))
                .child(
                    div().relative().w(px(40.0)).h(px(2.0)).bg(t.divider).child(
                        div()
                            .absolute()
                            .left_0()
                            .top_0()
                            .h(px(2.0))
                            .w(px(40.0 * f32::from(p.min(100)) / 100.0))
                            .bg(if cheio { t.agent_error } else { t.text }),
                    ),
                );
        }
        None => d = d.child(tr("context not reported", "contexto não informado")),
    }
    d
}

trait Peso: Styled + Sized {
    fn when_peso(self, forte: bool) -> Self {
        if forte { self.peso(600.0) } else { self }
    }
}
impl<T: Styled> Peso for T {}

#[derive(IntoElement)]
pub struct LinhaDaSessao {
    vm: LinhaDaSessaoVm,
    forma: FormaDaLinha,
    detalhes_abertos: bool,
    copiado: bool,
    forcado: Option<(&'static str, Forcado)>,
    ao_copiar: Option<AoClicar>,
    ao_abrir_squad: Option<AoClicar>,
    ao_detalhes: Option<AoClicar>,
}

impl LinhaDaSessao {
    pub fn new(vm: &LinhaDaSessaoVm) -> Self {
        Self {
            vm: vm.clone(),
            forma: FormaDaLinha::Inteira,
            detalhes_abertos: false,
            copiado: false,
            forcado: None,
            ao_copiar: None,
            ao_abrir_squad: None,
            ao_detalhes: None,
        }
    }

    pub fn forma(mut self, f: FormaDaLinha) -> Self {
        self.forma = f;
        self
    }

    pub fn detalhes_abertos(mut self, a: bool) -> Self {
        self.detalhes_abertos = a;
        self
    }

    pub fn copiado(mut self, c: bool) -> Self {
        self.copiado = c;
        self
    }

    /// Estado forçado de um controle ("copiar", "squad" ou "detalhes"), para a galeria.
    pub fn forcado(mut self, controle: &'static str, f: Forcado) -> Self {
        self.forcado = Some((controle, f));
        self
    }

    pub fn ao_copiar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_copiar = Some(Rc::new(f));
        self
    }

    pub fn ao_abrir_squad(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_abrir_squad = Some(Rc::new(f));
        self
    }

    pub fn ao_detalhes(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_detalhes = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for LinhaDaSessao {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let forcado = |c: &str| {
            self.forcado
                .filter(|(x, _)| *x == c)
                .map(|(_, f)| f)
                .unwrap_or_default()
        };
        let mut l = linha(16.0)
            .flex_none()
            .w_full()
            .h(px(medida::LINHA_DA_SESSAO))
            .px(px(12.0))
            .bg(t.surface)
            .border_b_1()
            .border_color(t.border)
            .estilo(tipo::MONO_SMALL)
            .text_color(t.text_muted)
            .whitespace_nowrap()
            .overflow_hidden();
        if let Some(m) = &vm.modelo {
            l = l.child(div().flex_none().child(SharedString::from(m.clone())));
        }
        if let Some(c) = vm.custo_usd {
            l = l.child(
                div()
                    .flex_none()
                    .child(SharedString::from(formato::custo(c))),
            );
        }
        if let Some(c) = vm.contexto {
            l = l.child(div().flex_none().child(medidor_de_contexto(c, &t)));
        }
        match self.forma {
            FormaDaLinha::Inteira => {
                if let Some(b) = &vm.branch {
                    l = l.child(div().flex_none().child(SharedString::from(b.clone())));
                }
                if let Some(d) = &vm.diretorio {
                    let mut copiar = botao_copiar(
                        "sessao-copiar",
                        self.copiado,
                        tr("the directory", "o diretório"),
                    )
                    .forcado(forcado("copiar"))
                    .vao_do_foco(t.surface);
                    if let Some(f) = self.ao_copiar.clone() {
                        copiar = copiar.ao_clicar(move |e, w, cx| f(e, w, cx));
                    }
                    let mut caixa = linha(4.0).min_w(px(80.0)).flex_shrink_1();
                    if vm.squad.is_none() {
                        caixa = caixa.flex_1();
                    }
                    l = l.child(
                        caixa
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_shrink_1()
                                    .overflow_hidden()
                                    .text_ellipsis_start()
                                    .child(SharedString::from(d.clone())),
                            )
                            .child(div().flex_none().child(copiar)),
                    );
                }
                if let Some(s) = &vm.squad {
                    let mut b =
                        Botao::new("sessao-squad", SharedString::from(format!("Squad {s}")))
                            .fantasma()
                            .tamanho(Tamanho::Xs)
                            .nome_acessivel(trf!(
                                "Open the brief of the squad {s}",
                                "Abrir o brief do squad {s}"
                            ))
                            .forcado(forcado("squad"))
                            .largura_maxima(190.0)
                            .vao_do_foco(t.surface);
                    if let Some(f) = self.ao_abrir_squad.clone() {
                        b = b.ao_clicar(move |e, w, cx| f(e, w, cx));
                    }
                    l = l.child(
                        div()
                            .flex_grow(1.0)
                            .flex_shrink_0()
                            .flex()
                            .justify_end()
                            .child(b),
                    );
                } else if vm.diretorio.is_none() {
                    l = l.child(div().flex_1());
                }
            }
            FormaDaLinha::Curta => {
                let mut b = Botao::new("sessao-detalhes", tr("Details", "Detalhes"))
                    .fantasma()
                    .tamanho(Tamanho::Xs)
                    .tecla("I")
                    .selecionado(self.detalhes_abertos)
                    .forcado(forcado("detalhes"))
                    .vao_do_foco(t.surface);
                if let Some(f) = self.ao_detalhes.clone() {
                    b = b.ao_clicar(move |e, w, cx| f(e, w, cx));
                }
                l = l.child(div().flex_1()).child(b);
            }
        }
        l
    }
}

/// Botão "Sessão" do cabeçalho do foco, que recolhe a linha (`L`). Recolhida com contexto ≥ 90%, avisa.
pub fn botao_da_sessao(recolhida: bool, contexto_cheio: Option<u8>, forcado: Forcado) -> Botao {
    let rotulo = match (recolhida, contexto_cheio) {
        (true, Some(p)) => trf!(
            "Session · context {}",
            "Sessão · contexto {}",
            formato::porcentagem(p)
        ),
        _ => tr("Session", "Sessão").to_owned(),
    };
    Botao::new("recolher-sessao", rotulo)
        .fantasma()
        .icone_depois(if recolhida {
            IconName::ChevronDown
        } else {
            IconName::ChevronUp
        })
        .tecla("L")
        .nome_acessivel(if recolhida {
            tr("Expand the session line", "Expandir a linha da sessão")
        } else {
            tr("Collapse the session line", "Recolher a linha da sessão")
        })
        .forcado(forcado)
}
