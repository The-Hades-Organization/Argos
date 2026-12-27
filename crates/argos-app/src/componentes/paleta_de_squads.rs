//! Paleta de squads (`S`): busca, os squads salvos, o selecionado aberto com as últimas convocações.

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, ClickEvent, ElementId, InteractiveElement, IntoElement,
    ParentElement, Render, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::botao::{Botao, Forcado, Tamanho};
use super::comum::{ComEstilo, KeyboardTarget, coluna, linha};
use crate::modelo::{ItemDeSquad, PaletaDeSquadsVm, UsoDoSquad};
use crate::tema::{Tema, fonte, tema, tipo};

type AoIndice = Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App)>;
type AoClicar = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// O squad que está sendo arrastado da paleta para o quadro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SquadArrastado {
    /// Índice na lista da paleta.
    pub indice: usize,
    pub nome: String,
}

impl Render for SquadArrastado {
    fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        div()
            .px(px(10.0))
            .py(px(6.0))
            .bg(t.surface)
            .border_1()
            .border_dashed()
            .border_color(t.border_hover)
            .shadow(t.elev_float())
            .estilo(tipo::LABEL)
            .text_color(t.text)
            .child(SharedString::from(self.nome.clone()))
    }
}

/// Um squad da lista.
#[derive(IntoElement)]
pub struct ItemDaPaleta {
    id: ElementId,
    item: ItemDeSquad,
    selecionado: bool,
    forcado: Forcado,
    aberto: Option<AnyElement>,
    ao_clicar: Option<AoClicar>,
    ao_abrir_arquivo: Option<AoClicar>,
}

impl ItemDaPaleta {
    pub fn new(id: impl Into<ElementId>, item: &ItemDeSquad) -> Self {
        Self {
            id: id.into(),
            item: item.clone(),
            selecionado: false,
            forcado: Forcado::Nenhum,
            aberto: None,
            ao_clicar: None,
            ao_abrir_arquivo: None,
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

    /// Conteúdo extra do selecionado (últimas convocações).
    pub fn aberto(mut self, el: impl IntoElement) -> Self {
        self.aberto = Some(el.into_any_element());
        self
    }

    pub fn ao_clicar(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_clicar = Some(Rc::new(f));
        self
    }

    pub fn ao_abrir_arquivo(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_abrir_arquivo = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ItemDaPaleta {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let it = &self.item;
        let (hov, anel) = (t.tint_hover, t.anel_de_foco());
        let aposentado = matches!(it.uso, UsoDoSquad::Aposentado(_));
        let mut c = coluna(2.0)
            .id(self.id)
            .px(px(12.0))
            .py(px(10.0))
            .cursor_pointer()
            .keyboard_target()
            .role(Role::ListItem)
            .aria_label(format!("{}: {}", it.nome, it.papeis))
            .aria_selected(self.selecionado)
            .focus_visible(move |s| s.shadow(anel.clone()))
            .child(
                div()
                    .estilo(tipo::BODY_STRONG)
                    .text_color(if aposentado { t.text_muted } else { t.text })
                    .child(SharedString::from(it.nome.clone())),
            );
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
        let mono = |s: String, cor| {
            div()
                .font_family(fonte::MONO)
                .text_size(px(11.0))
                .line_height(px(16.0))
                .text_color(cor)
                .child(SharedString::from(s))
        };
        match &it.uso {
            UsoDoSquad::Invalido { arquivo, erro } => {
                let mut abrir = div()
                    .id("abrir-arquivo")
                    .cursor_pointer()
                    .role(Role::Link)
                    .aria_label(tr("Open the file", "Abrir o arquivo"))
                    .child(tr("Open the file", "Abrir o arquivo"));
                if let Some(f) = self.ao_abrir_arquivo.clone() {
                    abrir = abrir.on_click(move |e, w, cx| f(e, w, cx));
                }
                c = c
                    .child(
                        div()
                            .estilo(tipo::SMALL)
                            .text_color(t.text_muted)
                            .child(SharedString::from(arquivo.clone())),
                    )
                    .child(
                        linha(12.0)
                            .font_family(fonte::MONO)
                            .text_size(px(11.0))
                            .text_color(t.danger)
                            .child(SharedString::from(erro.clone()))
                            .child(abrir),
                    );
            }
            uso => {
                c = c.child(
                    div()
                        .estilo(tipo::SMALL)
                        .text_color(t.text_muted)
                        .child(SharedString::from(it.papeis.clone())),
                );
                let s = match uso {
                    UsoDoSquad::Convocado(s) | UsoDoSquad::Aposentado(s) => s.clone(),
                    _ => tr("proposal", "proposta").to_owned(),
                };
                c = c.child(mono(s, t.text_muted));
            }
        }
        if let Some(a) = self.aberto {
            c = c.child(a);
        }
        if let Some(f) = self.ao_clicar {
            c = c.on_click(move |e, w, cx| f(e, w, cx));
        }
        c
    }
}

fn convocacoes(vm: &PaletaDeSquadsVm, t: &Tema, ao_historico: Option<AoClicar>) -> gpui::Div {
    let mut c = coluna(8.0)
        .mt(px(10.0))
        .pt(px(10.0))
        .border_t_1()
        .border_color(t.divider)
        .child(
            div()
                .estilo(tipo::LABEL)
                .text_color(t.text_muted)
                .child(tr("Last summons", "Últimas convocações")),
        );
    for cv in &vm.historico {
        c = c.child(
            linha(12.0)
                .items_start()
                .child(
                    div()
                        .w(px(44.0))
                        .flex_none()
                        .mono(11.0, 16.0)
                        .text_color(t.text_muted)
                        .child(SharedString::from(cv.data.clone())),
                )
                .child(
                    coluna(0.0)
                        .flex_1()
                        .child(
                            div()
                                .estilo(tipo::SMALL)
                                .text_color(t.text)
                                .child(SharedString::from(cv.alvo.clone())),
                        )
                        .child(
                            div()
                                .estilo(tipo::CAPTION)
                                .peso(400.0)
                                .text_color(if cv.ok { t.success } else { t.danger })
                                .child(SharedString::from(cv.resultado.clone())),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .mono(11.0, 16.0)
                        .text_color(t.text_muted)
                        .child(SharedString::from(cv.custo.clone())),
                ),
        );
    }
    let mut ver = Botao::new(
        "ver-historico",
        SharedString::from(trf!(
            "See all {} in History",
            "Ver as {} no Histórico",
            vm.total_convocacoes
        )),
    )
    .fantasma()
    .tamanho(Tamanho::Xs)
    .com_icone(IconName::History);
    if let Some(f) = ao_historico {
        ver = ver.ao_clicar(move |e, w, cx| f(e, w, cx));
    }
    c.child(div().flex().ml(px(-6.0)).child(ver))
}

#[derive(IntoElement)]
pub struct PaletaDeSquads {
    vm: PaletaDeSquadsVm,
    busca: Option<AnyElement>,
    ao_escolher: Option<AoIndice>,
    ao_novo: Option<AoClicar>,
    ao_aposentados: Option<AoClicar>,
    ao_historico: Option<AoClicar>,
}

impl PaletaDeSquads {
    pub fn new(vm: &PaletaDeSquadsVm) -> Self {
        Self {
            vm: vm.clone(),
            busca: None,
            ao_escolher: None,
            ao_novo: None,
            ao_aposentados: None,
            ao_historico: None,
        }
    }

    /// O campo de busca (um [`super::Campo`] de uma linha). Sem ele, mostra o texto parado.
    pub fn busca(mut self, el: impl IntoElement) -> Self {
        self.busca = Some(el.into_any_element());
        self
    }

    pub fn ao_escolher(
        mut self,
        f: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_escolher = Some(Rc::new(f));
        self
    }

    pub fn ao_novo(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ao_novo = Some(Rc::new(f));
        self
    }

    pub fn ao_aposentados(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_aposentados = Some(Rc::new(f));
        self
    }

    pub fn ao_historico(
        mut self,
        f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_historico = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PaletaDeSquads {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let busca = self.busca.unwrap_or_else(|| {
            linha(0.0)
                .h(px(28.0))
                .px(px(10.0))
                .bg(t.fill_1)
                .border_1()
                .border_color(t.border)
                .estilo(tipo::BODY)
                .text_color(if vm.busca.is_empty() {
                    t.text_placeholder
                } else {
                    t.text
                })
                .child(SharedString::from(if vm.busca.is_empty() {
                    tr("Search squads", "Buscar squad").to_owned()
                } else {
                    vm.busca.clone()
                }))
                .into_any_element()
        });
        let cabeca = coluna(10.0)
            .px(px(12.0))
            .pt(px(12.0))
            .pb(px(10.0))
            .border_b_1()
            .border_color(t.border)
            .child(
                linha(8.0)
                    .child(
                        Icon::new(IconName::Users)
                            .size(px(16.0))
                            .color(t.text_muted),
                    )
                    .child(
                        div()
                            .font_family(fonte::DISPLAY)
                            .text_size(px(15.0))
                            .line_height(px(20.0))
                            .text_color(t.text)
                            .child("Squads"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .estilo(tipo::CAPTION)
                            .peso(400.0)
                            .text_color(t.text_muted)
                            .child(tr("drag to the canvas", "arraste para o canvas")),
                    ),
            )
            .child(busca);
        let mut lista = coluna(0.0)
            .id("paleta-lista")
            .max_h(px(560.0))
            .overflow_y_scroll()
            .role(Role::List)
            .aria_label(tr("Saved squads", "Squads salvos"));
        if vm.vazia() || vm.sem_resultado() {
            let (titulo, texto) = if vm.vazia() {
                (
                    Some(tr("No saved squad", "Nenhum squad salvo")),
                    tr("Ask the coordinator for one or start from scratch. Each squad is a file in squads/.", "Peça um ao coordenador ou crie do zero. Cada squad é um arquivo em squads/.")
                        .to_owned(),
                )
            } else {
                (
                    None,
                    trf!(
                        "No squad with \"{}\". Search by role or agent type.",
                        "Nenhum squad com \"{}\". Busque por papel ou tipo de agente.",
                        vm.busca
                    ),
                )
            };
            let mut v = coluna(6.0).px(px(12.0)).py(px(14.0));
            if let Some(ti) = titulo {
                v = v.child(div().estilo(tipo::LABEL).text_color(t.text).child(ti));
            }
            lista = lista.child(
                v.child(
                    div()
                        .estilo(tipo::SMALL)
                        .line_height(px(17.0))
                        .text_color(t.text_muted)
                        .child(SharedString::from(texto)),
                ),
            );
        }
        for (i, it) in vm.itens.iter().enumerate() {
            let sel = vm.selecionado == Some(i);
            let mut item = ItemDaPaleta::new(("squad", i), it).selecionado(sel);
            if sel && !vm.historico.is_empty() {
                item = item.aberto(convocacoes(vm, &t, self.ao_historico.clone()));
            }
            let arrastavel = self.ao_escolher.is_some();
            if let Some(f) = self.ao_escolher.clone() {
                item = item.ao_clicar(move |e, w, cx| f(i, e, w, cx));
            }
            if arrastavel {
                // Arrastar o item até o quadro solta o squad lá (o mesmo que o segundo clique).
                let arrasto = SquadArrastado {
                    indice: i,
                    nome: it.nome.clone(),
                };
                lista = lista.child(
                    div()
                        .id(("arrastar-squad", i))
                        .on_drag(arrasto, |a: &SquadArrastado, _, _, cx| {
                            cx.new(|_| a.clone())
                        })
                        .child(item),
                );
            } else {
                lista = lista.child(item);
            }
        }
        let mut novo = Botao::new("novo-squad", tr("New squad", "Novo squad"))
            .fantasma()
            .tamanho(Tamanho::Xs)
            .com_icone(IconName::Plus)
            .vao_do_foco(t.surface);
        if let Some(f) = self.ao_novo {
            novo = novo.ao_clicar(move |e, w, cx| f(e, w, cx));
        }
        let mut pe = linha(8.0)
            .h(px(40.0))
            .px(px(12.0))
            .border_t_1()
            .border_color(t.border)
            .child(novo)
            .child(div().flex_1());
        if vm.aposentados > 0 {
            let rotulo = if vm.aposentados == 1 {
                tr("1 retired", "1 aposentado").to_owned()
            } else {
                trf!("{} retired", "{} aposentados", vm.aposentados)
            };
            let mut b = Botao::new("aposentados", SharedString::from(rotulo))
                .fantasma()
                .tamanho(Tamanho::Xs)
                .vao_do_foco(t.surface);
            if let Some(f) = self.ao_aposentados {
                b = b.ao_clicar(move |e, w, cx| f(e, w, cx));
            }
            pe = pe.child(div().mr(px(-6.0)).child(b));
        }
        coluna(0.0)
            .id("paleta-de-squads")
            .w(px(340.0))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .shadow(t.elev_float())
            .role(Role::Dialog)
            .aria_label("Squads")
            .child(cabeca)
            .child(lista)
            .child(pe)
    }
}
