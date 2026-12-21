//! Adaptadores: lista à esquerda, contrato do escolhido à direita. Esqueleto.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::Argos;
use crate::componentes::{ListaDeAdaptadores, Vazio};
use crate::estado::EstadoDoApp;
use crate::modelo::{GrupoDeAdaptadores, VazioVm};

#[derive(Clone, Debug, Default)]
pub struct EstadoDosAdaptadores {
    pub grupos: Vec<GrupoDeAdaptadores>,
    pub selecionado: Option<String>,
}

pub fn render(estado: &EstadoDoApp, _: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let a = &estado.adaptadores;
    let eu = cx.entity().downgrade();
    let mut lista = ListaDeAdaptadores::new(&a.grupos).ao_escolher(move |id, _, _, cx| {
        if let Some(e) = eu.upgrade() {
            e.update(cx, |ar, cx| {
                ar.estado.adaptadores.selecionado = Some(id.to_owned());
                cx.notify();
            });
        }
    });
    if let Some(s) = &a.selecionado {
        lista = lista.selecionado(s.clone());
    }
    div()
        .size_full()
        .flex()
        .gap(px(24.0))
        .p(px(24.0))
        .child(lista)
        .child(div().flex_1().child(Vazio::new(
            "adaptador-nenhum",
            &VazioVm::Lista {
                titulo: "Escolha um adaptador".into(),
                texto: "O contrato e o teste do escolhido aparecem aqui.".into(),
                acao: None,
            },
        )))
        .into_any_element()
}
