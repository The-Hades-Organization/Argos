//! Quadro do squad (sala tracejada com título sobre o fio) e a faixa do squad dobrado: uma célula por papel.

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::IconName;

use super::botao::{Botao, Forcado, Tamanho};
use super::comum::{ComEstilo, colchetes, linha};
use super::no_de_agente::CelulaDoAgente;
use crate::modelo::FaixaDoSquadVm;
use crate::tema::{fonte, tema};

type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Sala tracejada: o título em display 15 senta sobre o fio de cima, com o resumo em mono ao lado.
#[derive(IntoElement)]
pub struct Quadro {
    id: ElementId,
    titulo: SharedString,
    resumo: SharedString,
    titulo_apagado: bool,
    fundo: Option<Hsla>,
    selecionado: bool,
    forcado: Forcado,
    acao: Option<AnyElement>,
    conteudo: Vec<AnyElement>,
}

impl Quadro {
    pub fn new(id: impl Into<ElementId>, titulo: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            titulo: titulo.into(),
            resumo: SharedString::default(),
            titulo_apagado: false,
            fundo: None,
            selecionado: false,
            forcado: Forcado::Nenhum,
            acao: None,
            conteudo: Vec::new(),
        }
    }

    pub fn resumo(mut self, r: impl Into<SharedString>) -> Self {
        self.resumo = r.into();
        self
    }

    /// Título em `text-muted` (squad pronto).
    pub fn titulo_apagado(mut self, a: bool) -> Self {
        self.titulo_apagado = a;
        self
    }

    /// Cor do chão atrás do título (padrão `canvas`).
    pub fn fundo(mut self, c: Hsla) -> Self {
        self.fundo = Some(c);
        self
    }

    pub fn selecionado(mut self, s: bool) -> Self {
        self.selecionado = s;
        self
    }

    pub fn forcado(mut self, f: Forcado) -> Self {
        self.forcado = f;
        self
    }

    /// Ação no canto de cima à direita (Desdobrar / Dobrar).
    pub fn acao(mut self, el: impl IntoElement) -> Self {
        self.acao = Some(el.into_any_element());
        self
    }

    pub fn conteudo(mut self, el: impl IntoElement) -> Self {
        self.conteudo.push(el.into_any_element());
        self
    }
}

impl RenderOnce for Quadro {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let fundo = self.fundo.unwrap_or(t.canvas);
        let fio = if self.forcado == Forcado::Hover {
            t.text_muted
        } else {
            t.border_hover
        };
        let mut q = div()
            .id(self.id)
            .relative()
            .mt(px(11.0))
            .px(px(13.0))
            .pt(px(21.0))
            .pb(px(17.0))
            .role(Role::Group)
            .aria_label(format!("{}, {}", self.titulo, self.resumo))
            // The wire is a layer of its own: a border is painted after the children and would cross the title.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .border_1()
                    .border_dashed()
                    .border_color(fio),
            )
            .child(
                linha(8.0)
                    .absolute()
                    .top(px(-11.0))
                    .left(px(13.0))
                    .px(px(6.0))
                    .bg(fundo)
                    .whitespace_nowrap()
                    .child(
                        div()
                            .font_family(fonte::DISPLAY)
                            .text_size(px(15.0))
                            .line_height(px(22.0))
                            .text_color(if self.titulo_apagado {
                                t.text_muted
                            } else {
                                t.text
                            })
                            .child(self.titulo),
                    )
                    .child(
                        div()
                            .mono(11.0, 22.0)
                            .text_color(t.text_muted)
                            .child(self.resumo),
                    ),
            );
        if self.forcado == Forcado::Foco {
            q = q.shadow(t.anel_de_foco());
        }
        if let Some(a) = self.acao {
            q = q.child(
                div()
                    .flex()
                    .justify_end()
                    .mt(px(-14.0))
                    .mb(px(4.0))
                    .child(a),
            );
        }
        for c in self.conteudo {
            q = q.child(c);
        }
        if self.selecionado {
            q = q.child(colchetes(&t));
        }
        q
    }
}

/// Faixa do squad dobrado: as células dos papéis dentro do quadro.
#[derive(IntoElement)]
pub struct FaixaDoSquad {
    vm: FaixaDoSquadVm,
    selecionado: bool,
    forcado: Forcado,
    ao_desdobrar: Option<AoClicar>,
}

impl FaixaDoSquad {
    pub fn new(vm: &FaixaDoSquadVm) -> Self {
        Self {
            vm: vm.clone(),
            selecionado: false,
            forcado: Forcado::Nenhum,
            ao_desdobrar: None,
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

    pub fn ao_desdobrar(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_desdobrar = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for FaixaDoSquad {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let vm = &self.vm;
        let id = SharedString::from(format!("squad-{}", vm.nome));
        let mut desdobrar = Botao::new(
            ElementId::Name(SharedString::from(format!("{id}-desdobrar"))),
            tr("Unfold", "Desdobrar"),
        )
        .fantasma()
        .tamanho(Tamanho::Xs)
        .com_icone(IconName::Maximize)
        .tecla("F")
        .nome_acessivel(trf!("Unfold the squad {}", "Desdobrar o squad {}", vm.nome));
        if let Some(f) = self.ao_desdobrar {
            desdobrar = desdobrar.ao_clicar(move |e, w, cx| f(e, w, cx));
        }
        let mut celulas = linha(12.0);
        for c in &vm.celulas {
            celulas = celulas.child(CelulaDoAgente::new(
                &format!("{}-{}", vm.nome, c.nome),
                &c.nome,
                &c.estado,
            ));
        }
        Quadro::new(ElementId::Name(id), SharedString::from(vm.nome.clone()))
            .resumo(SharedString::from(vm.resumo.clone()))
            .titulo_apagado(vm.pronto)
            .selecionado(self.selecionado)
            .forcado(self.forcado)
            .acao(desdobrar)
            .conteudo(celulas)
    }
}
