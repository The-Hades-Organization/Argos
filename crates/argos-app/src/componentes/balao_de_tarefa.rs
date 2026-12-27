//! Balão de tarefa: aparece quando um squad cai no canvas. A tarefa, a worktree e o custo; Convocar.

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, px,
};

use super::botao::Botao;
use super::comum::{ComEstilo, coluna, linha};
use crate::modelo::{BalaoDeTarefaVm, EstadoDoBalao};
use crate::tema::{fonte, tema, tipo};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct BalaoDeTarefa {
    vm: BalaoDeTarefaVm,
    campo: Option<AnyElement>,
    tarefa: Option<String>,
    ao_convocar: Option<AoClicar>,
    ao_tirar: Option<AoClicar>,
}

impl BalaoDeTarefa {
    pub fn new(vm: &BalaoDeTarefaVm) -> Self {
        Self {
            vm: vm.clone(),
            campo: None,
            tarefa: None,
            ao_convocar: None,
            ao_tirar: None,
        }
    }

    /// O campo da tarefa (um [`super::Campo`]). Sem ele, mostra `tarefa` parada.
    pub fn campo(mut self, el: impl IntoElement) -> Self {
        self.campo = Some(el.into_any_element());
        self
    }

    pub fn tarefa(mut self, t: impl Into<String>) -> Self {
        self.tarefa = Some(t.into());
        self
    }

    pub fn ao_convocar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_convocar = Some(Rc::new(f));
        self
    }

    pub fn ao_tirar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_tirar = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for BalaoDeTarefa {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let convocando = vm.estado == EstadoDoBalao::Convocando;
        let erro = match &vm.estado {
            EstadoDoBalao::Erro(e) => Some(e.clone()),
            _ => None,
        };
        let campo = self.campo.unwrap_or_else(|| {
            let vazio = self.tarefa.as_deref().unwrap_or("").is_empty();
            linha(0.0)
                .h(px(32.0))
                .px(px(10.0))
                .border_1()
                .border_color(if erro.is_some() {
                    t.danger
                } else if convocando {
                    t.divider
                } else {
                    t.border
                })
                .bg(if convocando { t.surface } else { t.fill_1 })
                .estilo(tipo::BODY)
                .text_color(if vazio {
                    t.text_placeholder
                } else if convocando {
                    t.text_disabled
                } else {
                    t.text
                })
                .child(SharedString::from(if vazio {
                    tr(
                        "Describe the task or paste the issue",
                        "Descreva a tarefa ou cole a issue",
                    )
                    .to_owned()
                } else {
                    self.tarefa.clone().unwrap_or_default()
                }))
                .into_any_element()
        });
        let mut tirar = Botao::new(
            "tirar-do-canvas",
            tr("Take off the canvas", "Tirar do canvas"),
        )
        .fantasma()
        .vao_do_foco(t.surface);
        if let Some(f) = self.ao_tirar {
            tirar = tirar.ao_clicar(move |e, w, cx| f(e, w, cx));
        }
        let mut convocar = Botao::new("convocar", SharedString::from(vm.rotulo_da_acao()))
            .primaria()
            .tamanho(super::botao::Tamanho::Md)
            .tecla("Enter")
            .carregando(convocando)
            .vao_do_foco(t.surface);
        if !vm.pode_convocar() && !convocando {
            convocar = convocar.desativado(tr("Write the task first", "Escreva a tarefa primeiro"));
        }
        if let Some(f) = self.ao_convocar {
            convocar = convocar.ao_clicar(move |e, w, cx| f(e, w, cx));
        }
        let mut c = coluna(12.0)
            .w(px(600.0))
            .p(px(16.0))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .shadow(t.elev_float())
            .child(
                div()
                    .font_family(fonte::DISPLAY)
                    .text_size(px(15.0))
                    .line_height(px(20.0))
                    .text_color(t.text)
                    .child(SharedString::from(trf!(
                        "Task for {}",
                        "Tarefa para {}",
                        vm.squad
                    ))),
            )
            .child(campo);
        if let Some(e) = erro {
            c = c.child(
                div()
                    .mt(px(-4.0))
                    .estilo(tipo::SMALL)
                    .text_color(t.danger)
                    .child(SharedString::from(e)),
            );
        }
        c.child(
            linha(8.0)
                .child(
                    div()
                        .flex_shrink_1()
                        .min_w_0()
                        .truncate()
                        .px(px(6.0))
                        .border_1()
                        .border_color(t.border)
                        .bg(t.term_bg)
                        .mono(11.0, 18.0)
                        .text_color(t.term_fg)
                        .child(SharedString::from(format!("worktree: {}", vm.worktree))),
                )
                .child(
                    div()
                        .flex_none()
                        .estilo(tipo::BODY)
                        .text_color(t.text_muted)
                        .child(SharedString::from(vm.custo_estimado.clone())),
                )
                .child(div().flex_1())
                .child(div().flex_none().child(tirar))
                .child(div().flex_none().child(convocar)),
        )
    }
}
