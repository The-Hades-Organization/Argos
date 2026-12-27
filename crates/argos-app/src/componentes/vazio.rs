//! Vazio: lista (tracejado), canvas na primeira vez, canvas enxuto e tela de falha.

use argos_core::tr;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::botao::{Botao, Tamanho};
use super::comum::{ComEstilo, KeyboardTarget, coluna, linha};
use crate::modelo::VazioVm;
use crate::tema::{fonte, tema, tipo};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Vazio {
    id: ElementId,
    vm: VazioVm,
    ao_agir: Option<AoClicar>,
    ao_secundario: Option<AoClicar>,
    ao_copiar: Option<AoClicar>,
}

impl Vazio {
    pub fn new(id: impl Into<ElementId>, vm: &VazioVm) -> Self {
        Self {
            id: id.into(),
            vm: vm.clone(),
            ao_agir: None,
            ao_secundario: None,
            ao_copiar: None,
        }
    }

    /// Ação principal: Recrutar, Tentar de novo, ou a ação da lista.
    pub fn ao_agir(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_agir = Some(Rc::new(f));
        self
    }

    /// Ação secundária: o link do Histórico ou "Abrir o log".
    pub fn ao_secundario(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_secundario = Some(Rc::new(f));
        self
    }

    /// Copiar o caminho do log.
    pub fn ao_copiar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_copiar = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Vazio {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let id = self.id;
        let recrutar = |ao: Option<AoClicar>| {
            let mut b = Botao::new((id.clone(), "recrutar"), tr("Recruit", "Recrutar"))
                .primaria()
                .tecla("R")
                .vao_do_foco(t.surface);
            if let Some(f) = ao {
                b = b.ao_clicar(move |e, w, cx| f(e, w, cx));
            }
            b
        };
        let grande = |titulo: String, tam: (f32, f32)| {
            div()
                .font_family(fonte::DISPLAY)
                .text_size(px(tam.0))
                .line_height(px(tam.1))
                .text_color(t.text)
                .child(SharedString::from(titulo))
        };
        let frase = |s: String| {
            div()
                .estilo(tipo::BODY)
                .line_height(px(19.0))
                .text_color(t.text_muted)
                .child(SharedString::from(s))
        };
        let caixa = |largura: f32| {
            coluna(0.0)
                .w(px(largura))
                .max_w_full()
                .bg(t.surface)
                .border_1()
                .border_color(t.border)
        };
        match self.vm {
            VazioVm::Lista {
                titulo,
                texto,
                acao,
            } => {
                let mut c = coluna(4.0)
                    .w_full()
                    .px(px(16.0))
                    .py(px(20.0))
                    .border_1()
                    .border_dashed()
                    .border_color(t.border_hover)
                    .child(
                        div()
                            .estilo(tipo::BODY_STRONG)
                            .text_color(t.text)
                            .child(SharedString::from(titulo)),
                    )
                    .child(
                        div()
                            .estilo(tipo::SMALL)
                            .line_height(px(17.0))
                            .text_color(t.text_muted)
                            .child(SharedString::from(texto)),
                    );
                if let Some(a) = acao {
                    let mut b = Botao::new((id.clone(), "acao"), SharedString::from(a))
                        .fantasma()
                        .tamanho(Tamanho::Xs);
                    if let Some(f) = self.ao_agir {
                        b = b.ao_clicar(move |e, w, cx| f(e, w, cx));
                    }
                    c = c.child(div().flex().mt(px(6.0)).ml(px(-6.0)).child(b));
                }
                c.into_any_element()
            }
            VazioVm::PrimeiraVez { exemplo } => caixa(440.0)
                .px(px(28.0))
                .pt(px(28.0))
                .pb(px(24.0))
                .gap(px(8.0))
                .child(grande(tr("No agents yet", "Nenhum agente ainda").into(), (24.0, 30.0)))
                .child(frase(
                    tr("Each agent runs in a terminal here on the canvas. The built-in types are ready to use.", "Cada agente roda num terminal aqui no canvas. Os tipos de fábrica já estão prontos.")
                        .into(),
                ))
                .child(
                    coluna(4.0)
                        .mt(px(12.0))
                        .pt(px(14.0))
                        .border_t_1()
                        .border_color(t.divider)
                        .child(
                            div()
                                .estilo(tipo::SMALL)
                                .text_color(t.text_muted)
                                .child(tr("Or ask the coordinator, in the column beside:", "Ou peça ao coordenador, na coluna ao lado:")),
                        )
                        .child(
                            div()
                                .estilo(tipo::MONO)
                                .line_height(px(19.0))
                                .text_color(t.text)
                                .child(SharedString::from(exemplo)),
                        ),
                )
                .child(div().flex().mt(px(8.0)).child(recrutar(self.ao_agir)))
                .into_any_element(),
            VazioVm::Enxuto {
                titulo,
                texto,
                link,
            } => {
                let largura = 360.0;
                let mut f = linha(6.0)
                    .flex_wrap()
                    .estilo(tipo::BODY)
                    .line_height(px(19.0))
                    .text_color(t.text_muted)
                    .child(SharedString::from(texto));
                if let Some(l) = link {
                    let anel = t.anel_de_foco();
                    let mut a = linha(2.0)
                        .id((id.clone(), "link"))
                        .estilo(tipo::CAPTION)
                        .peso(600.0)
                        .text_color(t.text)
                        .cursor_pointer()
                        .keyboard_target()
                        .role(Role::Link)
                        .aria_label(SharedString::from(l.clone()))
                        .focus_visible(move |s| s.shadow(anel.clone()))
                        .child(SharedString::from(l))
                        .child(Icon::new(IconName::ChevronRight).size(px(12.0)).color(t.text_muted));
                    if let Some(g) = self.ao_secundario {
                        a = a.on_click(move |e, w, cx| g(e, w, cx));
                    }
                    f = f.child(a);
                }
                caixa(largura)
                    .p(px(20.0))
                    .gap(px(6.0))
                    .child(grande(titulo, (18.0, 24.0)))
                    .child(f)
                    .child(div().flex().mt(px(8.0)).child(recrutar(self.ao_agir)))
                    .into_any_element()
            }
            VazioVm::Falha {
                titulo,
                texto,
                motivo,
                log,
            } => {
                let rotulo = |s: &'static str| {
                    div()
                        .w(px(58.0))
                        .flex_none()
                        .estilo(tipo::CAPTION)
                        .peso(400.0)
                        .text_color(t.text_muted)
                        .pt(px(1.0))
                        .child(s)
                };
                let valor = |s: String| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .estilo(tipo::MONO)
                        .line_height(px(16.0))
                        .text_color(t.text)
                        .child(SharedString::from(s))
                };
                let mut copiar = Botao::new((id.clone(), "copiar"), tr("Copy", "Copiar"))
                    .fantasma()
                    .tamanho(Tamanho::Xs)
                    .com_icone(IconName::Copy)
                    .nome_acessivel(tr("Copy the path of the log", "Copiar o caminho do log"));
                if let Some(f) = self.ao_copiar {
                    copiar = copiar.ao_clicar(move |e, w, cx| f(e, w, cx));
                }
                let mut tentar = Botao::new((id.clone(), "tentar"), tr("Try again", "Tentar de novo"))
                    .primaria()
                    .tecla("Enter")
                    .vao_do_foco(t.surface);
                if let Some(f) = self.ao_agir {
                    tentar = tentar.ao_clicar(move |e, w, cx| f(e, w, cx));
                }
                let mut abrir = Botao::new((id.clone(), "abrir-log"), tr("Open the log", "Abrir o log")).vao_do_foco(t.surface);
                if let Some(f) = self.ao_secundario {
                    abrir = abrir.ao_clicar(move |e, w, cx| f(e, w, cx));
                }
                caixa(440.0)
                    .relative()
                    .px(px(28.0))
                    .pt(px(28.0))
                    .pb(px(24.0))
                    .gap(px(8.0))
                    .child(
                        div()
                            .absolute()
                            .left(px(-1.0))
                            .top(px(-1.0))
                            .bottom(px(-1.0))
                            .w(px(2.0))
                            .bg(t.danger),
                    )
                    .child(
                        linha(10.0)
                            .child(
                                Icon::new(IconName::TriangleAlert)
                                    .size(px(20.0))
                                    .color(t.danger),
                            )
                            .child(grande(titulo, (24.0, 30.0))),
                    )
                    .child(frase(texto))
                    .child(
                        coluna(10.0)
                            .mt(px(8.0))
                            .child(linha(0.0).items_start().child(rotulo(tr("Reason", "Motivo"))).child(valor(motivo)))
                            .child(
                                linha(0.0)
                                    .items_start()
                                    .child(rotulo("Log"))
                                    .child(valor(log))
                                    .child(div().mt(px(-3.0)).child(copiar)),
                            ),
                    )
                    .child(linha(6.0).mt(px(12.0)).child(tentar).child(abrir))
                    .into_any_element()
            }
        }
    }
}
