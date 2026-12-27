//! Estado do agente: forma + palavra + número, nunca só cor.

use argos_core::tr;
use gpui::{
    Animation, AnimationExt, AnyElement, App, BoxShadow, ElementId, Hsla, IntoElement,
    ParentElement, PathBuilder, RenderOnce, Styled, Window, canvas, div, point, px,
};

use super::comum::{ComEstilo, linha};
use crate::modelo::{Estado, EstadoDoAgente};
use crate::tema::{Tema, medida, movimento, tema, tipo};

/// Cor do estado.
pub fn cor_do_estado(estado: Estado, t: &Tema) -> Hsla {
    match estado {
        Estado::Iniciando => t.agent_starting,
        Estado::Trabalhando => t.agent_working,
        Estado::Ocioso => t.agent_idle,
        Estado::EsperandoVoce => t.agent_waiting,
        Estado::Erro => t.agent_error,
        Estado::Encerrado => t.agent_ended,
    }
}

/// Triângulo de erro (10 × 9), pintado.
pub fn triangulo(cor: Hsla) -> AnyElement {
    div()
        .flex_none()
        .w(px(10.0))
        .h(px(9.0))
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let mut p = PathBuilder::fill();
                    let o = b.origin;
                    p.move_to(point(o.x + px(5.0), o.y));
                    p.line_to(point(o.x + px(10.0), o.y + px(9.0)));
                    p.line_to(point(o.x, o.y + px(9.0)));
                    p.close();
                    if let Ok(path) = p.build() {
                        window.paint_path(path, cor);
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

/// Forma de 8 px de um estado. `pulso` liga o halo de "esperando você" (desligado no desatualizado).
pub fn forma(id: impl Into<ElementId>, estado: Estado, pulso: bool, t: &Tema) -> AnyElement {
    let cor = cor_do_estado(estado, t);
    let s = px(medida::FORMA_ESTADO);
    let base = div().flex_none().size(s).rounded_full();
    match estado {
        Estado::Iniciando => base
            .border_1()
            .border_dashed()
            .border_color(cor)
            .into_any_element(),
        Estado::Ocioso => base.border_1().border_color(cor).into_any_element(),
        Estado::Trabalhando | Estado::Encerrado => base.bg(cor).into_any_element(),
        Estado::Erro => triangulo(cor),
        Estado::EsperandoVoce => {
            let halo = t.agent_waiting_bg;
            let ponto = base.bg(cor);
            let sombra = move |raio: f32, opac: f32| {
                vec![BoxShadow::new(px(0.0), px(0.0), halo.opacity(opac)).spread_radius(px(raio))]
            };
            if pulso && movimento::on() {
                ponto
                    .with_animation(
                        id,
                        Animation::new(movimento::PULSO).repeat(),
                        move |el, t| {
                            let (r, o) = movimento::halo_do_pulso(t);
                            el.shadow(sombra(r, o))
                        },
                    )
                    .into_any_element()
            } else {
                ponto.shadow(sombra(3.0, 1.0)).into_any_element()
            }
        }
    }
}

/// Indicador de estado: forma, palavra com o tempo e "(inferido)".
#[derive(IntoElement)]
pub struct IndicadorDeEstado {
    id: ElementId,
    estado: EstadoDoAgente,
    pulso: bool,
}

impl IndicadorDeEstado {
    pub fn new(id: impl Into<ElementId>, estado: &EstadoDoAgente) -> Self {
        Self {
            id: id.into(),
            estado: estado.clone(),
            pulso: true,
        }
    }

    /// Desliga o pulso (nó desatualizado: o último estado, parado).
    pub fn sem_pulso(mut self) -> Self {
        self.pulso = false;
        self
    }
}

impl RenderOnce for IndicadorDeEstado {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let e = self.estado.estado;
        let (cor_texto, peso) = if e.enfatizado() {
            (cor_do_estado(e, &t), 600.0)
        } else {
            (t.text_muted, 500.0)
        };
        let mut l = linha(6.0)
            .flex_none()
            .whitespace_nowrap()
            .estilo(tipo::CAPTION)
            .peso(peso)
            .text_color(cor_texto)
            .child(forma(self.id, e, self.pulso && e.pulsa(), &t))
            .child(self.estado.texto());
        if self.estado.inferido {
            l = l.child(
                div()
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.text_muted)
                    .child(tr("(inferred)", "(inferido)")),
            );
        }
        l
    }
}
