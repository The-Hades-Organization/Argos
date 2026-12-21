//! Canvas: os agentes vivos. Esqueleto: os nós em fila, com seleção e foco. A câmera, a grade, os quadros por
//! projeto e os cabos ficam para a tela do canvas.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, px};

use crate::app::Argos;
use crate::componentes::{NoDeAgente, Vazio};
use crate::estado::EstadoDoApp;
use crate::modelo::{NoDeAgenteVm, VazioVm};
use crate::telas::vazio_erro::centralizado;

#[derive(Clone, Debug, Default)]
pub struct EstadoDoCanvas {
    pub agentes: Vec<NoDeAgenteVm>,
    /// Id do nó selecionado (colchetes de canto).
    pub selecionado: Option<String>,
    /// Já houve agentes nesta instalação (muda o vazio).
    pub ja_usado: bool,
    /// Dispensados hoje, para o vazio "Os N dispensados hoje estão no Histórico".
    pub dispensados_hoje: u32,
}

pub fn render(estado: &EstadoDoApp, _: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let c = &estado.canvas;
    if c.agentes.is_empty() {
        let vm = if c.ja_usado {
            VazioVm::Enxuto {
                titulo: "Nenhum agente no canvas".into(),
                texto: format!("Os {} dispensados hoje estão no", c.dispensados_hoje),
                link: Some("Histórico".into()),
            }
        } else {
            VazioVm::PrimeiraVez {
                exemplo: "recrute um claude-code para revisar a PR 12".into(),
            }
        };
        let recrutar = cx.listener(|a: &mut Argos, _, _, cx| {
            a.estado.recrutar.aberto = true;
            cx.notify();
        });
        let historico = cx.listener(|a: &mut Argos, _, _, cx| {
            a.estado.ir_para(crate::componentes::Destino::Historico);
            cx.notify();
        });
        return centralizado(
            Vazio::new("vazio-canvas", &vm)
                .ao_agir(recrutar)
                .ao_secundario(historico),
        );
    }
    let mut fila = div().flex().flex_wrap().gap(px(24.0)).p(px(24.0));
    for vm in &c.agentes {
        let id = vm.id.clone();
        fila = fila.child(
            NoDeAgente::new(vm)
                .selecionado(c.selecionado.as_deref() == Some(vm.id.as_str()))
                .ao_clicar(cx.listener(move |a: &mut Argos, _, _, cx| {
                    a.estado.canvas.selecionado = Some(id.clone());
                    cx.notify();
                })),
        );
    }
    fila.into_any_element()
}
