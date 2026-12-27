//! Lista de adaptadores: grupos "De fábrica" e "Seus", cada item com nome, id, vivos e estado.

use argos_core::tr;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::botao::Forcado;
use super::comum::{ComEstilo, KeyboardTarget, coluna, giro, linha};
use crate::modelo::{EstadoDoAdaptador, GrupoDeAdaptadores, ItemDeAdaptador, TomDoEstado};
use crate::tema::{Tema, fonte, tema, tipo};

type AoEscolher = Rc<dyn Fn(&str, &ClickEvent, &mut Window, &mut App)>;

/// Estado do adaptador: ícone e palavra no tom.
pub fn estado_do_adaptador(item: &ItemDeAdaptador, t: &Tema) -> gpui::Div {
    let (cor, peso) = match item.estado.tom() {
        TomDoEstado::Ok | TomDoEstado::Neutro => (t.text_muted, 400.0),
        TomDoEstado::Aviso => (t.warn, 600.0),
        TomDoEstado::Erro => (t.danger, 600.0),
    };
    let icone = match item.estado {
        EstadoDoAdaptador::Pronto => Icon::new(IconName::Check)
            .size(px(12.0))
            .color(cor)
            .into_any_element(),
        EstadoDoAdaptador::NaoLido => Icon::new(IconName::CircleDashed)
            .size(px(12.0))
            .color(cor)
            .into_any_element(),
        EstadoDoAdaptador::Testando => {
            giro(SharedString::from(format!("giro-{}", item.id)), 12.0, cor)
        }
        _ => Icon::new(IconName::TriangleAlert)
            .size(px(12.0))
            .color(cor)
            .into_any_element(),
    };
    linha(4.0)
        .estilo(tipo::CAPTION)
        .peso(peso)
        .text_color(cor)
        .whitespace_nowrap()
        .child(icone)
        .child(SharedString::from(item.texto_estado()))
}

/// Um item da lista.
#[derive(IntoElement)]
pub struct ItemDaLista {
    item: ItemDeAdaptador,
    selecionado: bool,
    estreito: bool,
    forcado: Forcado,
    ao_escolher: Option<AoEscolher>,
}

impl ItemDaLista {
    pub fn new(item: &ItemDeAdaptador) -> Self {
        Self {
            item: item.clone(),
            selecionado: false,
            estreito: false,
            forcado: Forcado::Nenhum,
            ao_escolher: None,
        }
    }

    pub fn selecionado(mut self, s: bool) -> Self {
        self.selecionado = s;
        self
    }

    /// Janela estreita: só nome e estado.
    pub fn estreito(mut self, e: bool) -> Self {
        self.estreito = e;
        self
    }

    pub fn forcado(mut self, f: Forcado) -> Self {
        self.forcado = f;
        self
    }

    pub fn ao_escolher(
        mut self,
        f: impl Fn(&str, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_escolher = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ItemDaLista {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let it = &self.item;
        let erro = it.estado.tom() == TomDoEstado::Erro;
        // Nome com o trecho do filtro em 600.
        let nome = match it.trecho {
            Some((a, b))
                if b <= it.nome.len()
                    && it.nome.is_char_boundary(a)
                    && it.nome.is_char_boundary(b) =>
            {
                div()
                    .flex()
                    .child(SharedString::from(it.nome[..a].to_owned()))
                    .child(
                        div()
                            .peso(700.0)
                            .child(SharedString::from(it.nome[a..b].to_owned())),
                    )
                    .child(SharedString::from(it.nome[b..].to_owned()))
            }
            _ => div().child(SharedString::from(it.nome.clone())),
        };
        let nome = nome
            .estilo(tipo::BODY)
            .peso(500.0)
            .text_size(px(14.0))
            .line_height(px(20.0))
            .text_color(t.text);
        let id_item = SharedString::from(format!("adaptador-{}", it.id));
        let (hov, anel) = (t.tint_hover, t.anel_de_foco());
        let mut c = div()
            .id(id_item)
            .relative()
            .flex()
            .px(px(10.0))
            .py(px(6.0))
            .cursor_pointer()
            .keyboard_target()
            .role(Role::ListItem)
            .aria_label(format!("{}, {}", it.nome, it.texto_estado()))
            .aria_selected(self.selecionado)
            .focus_visible(move |s| s.shadow(anel.clone()));
        if self.selecionado {
            c = c.bg(t.tint_selected);
        } else {
            c = c.hover(move |s| s.bg(hov));
            if self.forcado == Forcado::Hover {
                c = c.bg(t.tint_hover);
            }
        }
        if self.forcado == Forcado::Foco {
            c = c.shadow(t.anel_de_foco());
        }
        if erro {
            c = c.child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .w(px(2.0))
                    .bg(t.danger),
            );
        }
        if self.estreito {
            c = c.child(coluna(2.0).child(nome).child(estado_do_adaptador(it, &t)));
        } else {
            let mut esq = coluna(0.0).flex_1().min_w_0().child(nome).child(
                div()
                    .font_family(fonte::MONO)
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(t.text_muted)
                    .child(SharedString::from(it.id.clone())),
            );
            if let Some(n) = &it.nota {
                esq = esq.child(
                    div()
                        .estilo(tipo::CAPTION)
                        .peso(400.0)
                        .text_color(t.text_muted)
                        .child(SharedString::from(n.clone())),
                );
            }
            let mut dir = coluna(2.0).flex_none().items_end().pt(px(2.0));
            dir = dir.child(
                div()
                    .h(px(16.0))
                    .font_family(fonte::MONO)
                    .text_size(px(11.0))
                    .text_color(t.text_muted)
                    .children(it.texto_vivos().map(SharedString::from)),
            );
            dir = dir.child(estado_do_adaptador(it, &t));
            c = c.child(esq).child(dir);
        }
        if let Some(f) = self.ao_escolher {
            let id = it.id.clone();
            c = c.on_click(move |e, w, cx| f(&id, e, w, cx));
        }
        c
    }
}

/// A lista inteira, com os grupos.
#[derive(IntoElement)]
pub struct ListaDeAdaptadores {
    grupos: Vec<GrupoDeAdaptadores>,
    selecionado: Option<String>,
    estreito: bool,
    ao_escolher: Option<AoEscolher>,
}

impl ListaDeAdaptadores {
    pub fn new(grupos: &[GrupoDeAdaptadores]) -> Self {
        Self {
            grupos: grupos.to_vec(),
            selecionado: None,
            estreito: false,
            ao_escolher: None,
        }
    }

    pub fn selecionado(mut self, id: impl Into<String>) -> Self {
        self.selecionado = Some(id.into());
        self
    }

    pub fn estreito(mut self, e: bool) -> Self {
        self.estreito = e;
        self
    }

    pub fn ao_escolher(
        mut self,
        f: impl Fn(&str, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_escolher = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ListaDeAdaptadores {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let mut c = coluna(0.0)
            .id("lista-de-adaptadores")
            .w(px(if self.estreito { 200.0 } else { 280.0 }))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .overflow_y_scroll()
            .role(Role::List)
            .aria_label(tr("Adapters", "Adaptadores"));
        for g in &self.grupos {
            c = c.child(
                linha(6.0)
                    .px(px(12.0))
                    .h(px(30.0))
                    .border_b_1()
                    .border_color(t.divider)
                    .estilo(tipo::CAPTION)
                    .peso(600.0)
                    .text_color(t.text)
                    .child(SharedString::from(g.titulo.clone()))
                    .child(
                        div()
                            .font_family(fonte::MONO)
                            .peso(400.0)
                            .text_color(t.text_muted)
                            .child(g.itens.len().to_string()),
                    ),
            );
            let mut corpo = coluna(0.0).p(px(4.0));
            if g.itens.is_empty() {
                corpo = corpo.p(px(8.0)).child(super::vazio::Vazio::new(
                    SharedString::from(format!("vazio-{}", g.titulo)),
                    &crate::modelo::VazioVm::Lista {
                        titulo: tr("No adapter of yours", "Nenhum adaptador seu").into(),
                        texto: tr(
                            "Copy a built-in one with Duplicate and edit the file.",
                            "Copie um de fábrica com Duplicar e edite o arquivo.",
                        )
                        .into(),
                        acao: None,
                    },
                ));
            }
            for it in &g.itens {
                let mut i = ItemDaLista::new(it)
                    .estreito(self.estreito)
                    .selecionado(self.selecionado.as_deref() == Some(it.id.as_str()));
                if let Some(f) = self.ao_escolher.clone() {
                    i = i.ao_escolher(move |id, e, w, cx| f(id, e, w, cx));
                }
                corpo = corpo.child(i);
            }
            c = c.child(corpo);
        }
        c
    }
}
