//! Foco: um agente em tela cheia, com a linha da sessão e a pendência no pé. Esqueleto.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::Argos;
use crate::componentes::{LinhaDaSessao, Vazio};
use crate::estado::EstadoDoApp;
use crate::modelo::{FormaDaLinha, LinhaDaSessaoVm, VazioVm};
use crate::telas::vazio_erro::centralizado;
use crate::tema::tema;

#[derive(Clone, Debug, Default)]
pub struct EstadoDoFoco {
    /// Id do agente em foco.
    pub agente: Option<String>,
    pub sessao: LinhaDaSessaoVm,
    pub sessao_recolhida: bool,
    pub pendencia_recolhida: bool,
    pub detalhes_abertos: bool,
}

pub fn render(estado: &EstadoDoApp, window: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let t = tema(cx);
    let f = &estado.foco;
    let Some(id) = &f.agente else {
        return centralizado(Vazio::new(
            "foco-vazio",
            &VazioVm::Lista {
                titulo: "Nenhum agente em foco".into(),
                texto: "Selecione um nó no canvas e aperte F.".into(),
                acao: None,
            },
        ));
    };
    let largura = f32::from(window.viewport_size().width);
    let mut c = div().size_full().flex().flex_col();
    if !f.sessao_recolhida {
        c = c.child(
            LinhaDaSessao::new(&f.sessao)
                .forma(FormaDaLinha::para_largura(largura))
                .detalhes_abertos(f.detalhes_abertos),
        );
    }
    c.child(
        div()
            .flex_1()
            .bg(t.term_bg)
            .text_color(t.term_muted)
            .p(px(12.0))
            .child(format!("Terminal de {id}")),
    )
    .into_any_element()
}
