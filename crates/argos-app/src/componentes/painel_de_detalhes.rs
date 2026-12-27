//! Painel de detalhes: balão de 380 px com o que a linha da sessão curta escondeu (`I`).

use argos_core::tr;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use super::botao::{Botao, Forcado, Tamanho};
use super::comum::{ComEstilo, coluna, linha};
use super::linha_da_sessao::botao_copiar;
use crate::modelo::DetalhesVm;
use crate::tema::{fonte, tema, tipo};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct PainelDeDetalhes {
    vm: DetalhesVm,
    copiado: bool,
    forcado_copiar: Forcado,
    ao_copiar: Option<AoClicar>,
    ao_abrir_brief: Option<AoClicar>,
}

impl PainelDeDetalhes {
    pub fn new(vm: &DetalhesVm) -> Self {
        Self {
            vm: vm.clone(),
            copiado: false,
            forcado_copiar: Forcado::Nenhum,
            ao_copiar: None,
            ao_abrir_brief: None,
        }
    }

    pub fn copiado(mut self, c: bool) -> Self {
        self.copiado = c;
        self
    }

    pub fn forcado_copiar(mut self, f: Forcado) -> Self {
        self.forcado_copiar = f;
        self
    }

    pub fn ao_copiar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_copiar = Some(Rc::new(f));
        self
    }

    pub fn ao_abrir_brief(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_abrir_brief = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PainelDeDetalhes {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let mut c = coluna(0.0)
            .id("detalhes")
            .w(px(380.0))
            .px(px(12.0))
            .py(px(8.0))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .shadow(t.elev_float())
            .role(Role::Dialog)
            .aria_label(tr("Session details", "Detalhes da sessão"));
        for (rotulo, valor, mono, acao) in self.vm.linhas() {
            let mut v = div()
                .flex_1()
                .min_w_0()
                .text_color(t.text)
                .child(SharedString::from(valor.to_owned()));
            v = if mono {
                v.font_family(fonte::MONO)
                    .text_size(px(12.0))
                    .line_height(px(17.0))
            } else {
                v.estilo(tipo::SMALL).line_height(px(17.0))
            };
            let mut l = linha(0.0)
                .items_start()
                .py(px(5.0))
                .child(
                    div()
                        .w(px(88.0))
                        .flex_none()
                        .estilo(tipo::CAPTION)
                        .peso(600.0)
                        .line_height(px(17.0))
                        .text_color(t.text_muted)
                        .child(rotulo),
                )
                .child(v);
            match acao {
                Some(a) if a == tr("Copy", "Copiar") => {
                    let mut b = botao_copiar(
                        "detalhes-copiar",
                        self.copiado,
                        tr("the directory", "o diretório"),
                    )
                    .forcado(self.forcado_copiar)
                    .vao_do_foco(t.surface);
                    if let Some(f) = self.ao_copiar.clone() {
                        b = b.ao_clicar(move |e, w, cx| f(e, w, cx));
                    }
                    l = l.child(div().flex_none().ml(px(8.0)).mt(px(-2.0)).child(b));
                }
                Some(a) => {
                    let mut b = Botao::new("detalhes-brief", a)
                        .fantasma()
                        .tamanho(Tamanho::Xs)
                        .vao_do_foco(t.surface);
                    if let Some(f) = self.ao_abrir_brief.clone() {
                        b = b.ao_clicar(move |e, w, cx| f(e, w, cx));
                    }
                    l = l.child(div().flex_none().ml(px(8.0)).mt(px(-2.0)).child(b));
                }
                None => {}
            }
            c = c.child(l);
        }
        c
    }
}
