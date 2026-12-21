//! Vazios e telas de falha que ocupam a área inteira.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};

use crate::componentes::Vazio;
use crate::modelo::VazioVm;

/// Centraliza um vazio (ou falha) na área.
pub fn centralizado(el: impl IntoElement) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(px(24.0))
        .child(el)
        .into_any_element()
}

/// O supervisor não subiu: a tela inteira explica e oferece Tentar de novo.
pub fn supervisor_nao_subiu(motivo: &str, log: &str) -> AnyElement {
    centralizado(Vazio::new(
        "falha-supervisor",
        &VazioVm::Falha {
            titulo: "O supervisor não subiu".into(),
            texto: "Sem ele, o Argos não inicia terminais nem lê o estado dos agentes. Nada foi perdido: o canvas salvo abre quando ele subir.".into(),
            motivo: motivo.into(),
            log: log.into(),
        },
    ))
}
