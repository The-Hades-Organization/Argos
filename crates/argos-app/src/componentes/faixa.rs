//! Faixa: aviso no topo da área, sem bloquear. Fio de 2 px à esquerda no tom, fundo do tom, primeira frase em 600.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::botao::{Botao, Tamanho};
use super::comum::{ComEstilo, linha};
use crate::modelo::{FaixaVm, TomDaFaixa, Trecho};
use crate::tema::{Tema, fonte, tema, tipo};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Cor, fundo e ícone do tom.
pub fn tom(t: &Tema, tom: TomDaFaixa) -> (gpui::Hsla, gpui::Hsla, IconName) {
    match tom {
        TomDaFaixa::Info => (t.info, t.info_bg, IconName::RefreshCw),
        TomDaFaixa::Sucesso => (t.success, t.success_bg, IconName::Check),
        TomDaFaixa::Aviso => (t.warn, t.warn_bg, IconName::TriangleAlert),
        TomDaFaixa::Erro => (t.danger, t.danger_bg, IconName::TriangleAlert),
    }
}

#[derive(IntoElement)]
pub struct Faixa {
    id: ElementId,
    vm: FaixaVm,
    ao_agir: Option<AoClicar>,
}

impl Faixa {
    pub fn new(id: impl Into<ElementId>, vm: &FaixaVm) -> Self {
        Self {
            id: id.into(),
            vm: vm.clone(),
            ao_agir: None,
        }
    }

    pub fn ao_agir(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_agir = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Faixa {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let (cor, fundo, icone) = tom(&t, self.vm.tom);
        // Texto corrido por palavra, para quebrar natural com o caminho em mono no meio.
        let mut corpo = div()
            .flex()
            .flex_wrap()
            .flex_1()
            .min_w_0()
            .estilo(tipo::SMALL)
            .line_height(px(17.0))
            .text_color(t.text);
        let palavras = |d: gpui::Div, s: &str, f: &dyn Fn(gpui::Div) -> gpui::Div| {
            let mut d = d;
            for p in s.split_inclusive(' ') {
                d = d.child(
                    f(div().whitespace_nowrap())
                        .child(SharedString::from(p.replace(' ', "\u{a0}"))),
                );
            }
            d
        };
        corpo = palavras(corpo, &format!("{} ", self.vm.titulo), &|d| d.peso(600.0));
        for tr in &self.vm.texto {
            corpo = match tr {
                Trecho::Texto(s) => palavras(corpo, s, &|d| d),
                Trecho::Id(s) => palavras(corpo, s, &|d| d.font_family(fonte::MONO)),
            };
        }
        if let Some(c) = &self.vm.complemento {
            corpo = palavras(corpo, &format!(" {c}"), &|d| d.text_color(t.text_muted));
        }
        let mut f = linha(10.0)
            .items_start()
            .w_full()
            .px(px(12.0))
            .py(px(7.0))
            .bg(fundo)
            .border_l_2()
            .border_color(cor)
            .child(
                div()
                    .pt(px(1.0))
                    .flex_none()
                    .child(Icon::new(icone).size(px(16.0)).color(cor)),
            )
            .child(corpo);
        if let Some(a) = &self.vm.acao {
            let mut b = Botao::new(self.id, SharedString::from(a.clone()))
                .fantasma()
                .tamanho(Tamanho::Xs)
                .vao_do_foco(fundo);
            if let Some(g) = self.ao_agir {
                b = b.ao_clicar(move |e, w, cx| g(e, w, cx));
            }
            f = f.child(div().flex_none().my(px(-2.0)).child(b));
        }
        f
    }
}
