//! Planta do squad: os papéis propostos, tracejados (ainda não existem), com cabos rotulados entre eles.

use argos_core::tr;
use argos_core::trf;
use gpui::{
    App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::botao::Forcado;
use super::comum::{ComEstilo, colchetes, coluna, linha};
use super::faixa_do_squad::Quadro;
use crate::modelo::{EstadoDoPapel, PapelDaPlantaVm, PlantaDoSquadVm};
use crate::tema::{fonte, medida, tema, tipo};

/// Um papel proposto (230 × 116, tracejado).
#[derive(IntoElement)]
pub struct PapelDaPlanta {
    vm: PapelDaPlantaVm,
    selecionado: bool,
    forcado: Forcado,
}

impl PapelDaPlanta {
    pub fn new(vm: &PapelDaPlantaVm) -> Self {
        Self {
            vm: vm.clone(),
            selecionado: false,
            forcado: Forcado::Nenhum,
        }
    }

    pub fn selecionado(mut self, s: bool) -> Self {
        self.selecionado = s;
        self
    }

    pub fn forcado(mut self, f: Forcado) -> Self {
        self.forcado = f;
        self
    }
}

impl RenderOnce for PapelDaPlanta {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let mudou = matches!(vm.estado, EstadoDoPapel::Mudou { .. });
        let fio = if mudou {
            t.info
        } else if self.forcado == Forcado::Hover {
            t.text_muted
        } else {
            t.border_hover
        };
        let mut cab = linha(8.0)
            .px(px(12.0))
            .h(px(34.0))
            .border_b_1()
            .border_dashed()
            .border_color(fio)
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .estilo(tipo::BODY_STRONG)
                    .text_color(t.text)
                    .child(SharedString::from(vm.papel.clone())),
            );
        cab = if vm.estado == EstadoDoPapel::ARecrutar {
            cab.child(
                linha(4.0)
                    .estilo(tipo::CAPTION)
                    .peso(500.0)
                    .text_color(t.text_muted)
                    .child(
                        Icon::new(IconName::CircleDashed)
                            .size(px(10.0))
                            .color(t.text_muted),
                    )
                    .child(tr("To recruit", "A recrutar")),
            )
        } else {
            cab.child(
                div()
                    .mono(11.0, 14.0)
                    .text_color(t.text_muted)
                    .child(SharedString::from(vm.tipo.clone())),
            )
        };
        let par = |r: &'static str, v: &str, mono: bool| {
            let mut val = div()
                .text_color(t.text)
                .child(SharedString::from(v.to_owned()));
            val = if mono {
                val.font_family(fonte::MONO).text_size(px(12.0))
            } else {
                val.estilo(tipo::SMALL)
            };
            linha(0.0)
                .child(
                    div()
                        .w(px(64.0))
                        .flex_none()
                        .estilo(tipo::CAPTION)
                        .peso(600.0)
                        .text_color(t.text_muted)
                        .child(r),
                )
                .child(val)
        };
        let mut corpo = coluna(4.0)
            .px(px(12.0))
            .py(px(10.0))
            .child(par(tr("Model", "Modelo"), &vm.modelo, true))
            .child(par(tr("Delivers", "Entrega"), &vm.entrega, false));
        if let EstadoDoPapel::Mudou { era } = &vm.estado {
            corpo = corpo.child(
                div()
                    .mt(px(4.0))
                    .px(px(6.0))
                    .py(px(1.0))
                    .bg(t.info_bg)
                    .text_color(t.info)
                    .estilo(tipo::CAPTION)
                    .peso(500.0)
                    .child(SharedString::from(trf!(
                        "Changed · was {era}",
                        "Mudou · era {era}"
                    ))),
            );
        }
        let mut c = div()
            .id(ElementId::Name(SharedString::from(format!(
                "papel-{}",
                vm.papel
            ))))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(medida::PLANTA_L))
            .min_h(px(medida::PLANTA_A))
            .bg(t.surface)
            .border_1()
            .border_dashed()
            .border_color(fio)
            .role(Role::Group)
            .aria_label(trf!(
                "Proposed role {}, {}, {}",
                "Papel proposto {}, {}, {}",
                vm.papel,
                vm.tipo,
                vm.modelo
            ))
            .child(cab)
            .child(corpo);
        if self.forcado == Forcado::Foco {
            c = c.shadow(t.anel_de_foco());
        }
        if self.selecionado {
            c = c.child(colchetes(&t));
        }
        c
    }
}

/// A planta inteira: os papéis em fila, cabos entre vizinhos, dentro do quadro do squad.
#[derive(IntoElement)]
pub struct PlantaDoSquad {
    vm: PlantaDoSquadVm,
    selecionado: Option<usize>,
    sem_quadro: bool,
}

impl PlantaDoSquad {
    pub fn new(vm: &PlantaDoSquadVm) -> Self {
        Self {
            vm: vm.clone(),
            selecionado: None,
            sem_quadro: false,
        }
    }

    pub fn selecionado(mut self, i: usize) -> Self {
        self.selecionado = Some(i);
        self
    }

    /// Só os papéis e cabos, sem a sala em volta.
    pub fn sem_quadro(mut self) -> Self {
        self.sem_quadro = true;
        self
    }
}

impl RenderOnce for PlantaDoSquad {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let mut fila = linha(0.0).items_center();
        for (i, p) in vm.papeis.iter().enumerate() {
            if i > 0 {
                let cabo = vm.cabos.iter().find(|c| c.de == i - 1 && c.para == i);
                let ativo = self.selecionado.is_some_and(|s| s == i || s == i - 1);
                let mut c = coluna(2.0).w(px(70.0)).items_center();
                if let Some(cb) = cabo {
                    c = c
                        .child(
                            div()
                                .mono(11.0, 14.0)
                                .text_color(t.text_muted)
                                .child(SharedString::from(cb.rotulo.clone())),
                        )
                        .child(div().w_full().h(px(1.5)).bg(if ativo {
                            t.cable_active
                        } else {
                            t.cable
                        }));
                } else {
                    c = c.child(div().w_full().h(px(1.5)).bg(t.cable));
                }
                fila = fila.child(c);
            }
            fila = fila.child(PapelDaPlanta::new(p).selecionado(self.selecionado == Some(i)));
        }
        if self.sem_quadro {
            return fila.into_any_element();
        }
        Quadro::new(
            ElementId::Name(SharedString::from(format!("planta-{}", vm.nome))),
            SharedString::from(vm.nome.clone()),
        )
        .resumo(SharedString::from(vm.resumo.clone()))
        .conteudo(div().pt(px(8.0)).px(px(8.0)).child(fila))
        .into_any_element()
    }
}
