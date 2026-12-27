//! Lista de comandos: abre sobre o campo de prompt quando o texto começa com `/`. Oito itens à vista, os do
//! projeto num grupo, a assinatura quando o comando já foi escolhido.

use argos_core::tr;
use argos_core::trf;
use std::rc::Rc;

use gpui::{
    App, ClickEvent, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use hades_ui::{Icon, IconName};

use super::comum::{ComEstilo, Tecla, coluna, linha};
use crate::modelo::{Comando, ConteudoDaLista, ITENS_A_VISTA, ListaDeComandosVm};
use crate::tema::{Tema, fonte, tema, tipo};

type AoEscolher = Rc<dyn Fn(usize, &ClickEvent, &mut Window, &mut App)>;

const ALTURA_DO_ITEM: f32 = 29.0;

#[derive(IntoElement)]
pub struct ListaDeComandos {
    vm: ListaDeComandosVm,
    hover: Option<usize>,
    ao_escolher: Option<AoEscolher>,
}

impl ListaDeComandos {
    pub fn new(vm: &ListaDeComandosVm) -> Self {
        Self {
            vm: vm.clone(),
            hover: None,
            ao_escolher: None,
        }
    }

    /// Item com hover forçado (galeria), pelo índice em `comandos`.
    pub fn hover(mut self, i: usize) -> Self {
        self.hover = Some(i);
        self
    }

    /// Clique num item (índice em `comandos`) ou num valor do argumento (índice em `valores`).
    pub fn ao_escolher(
        mut self,
        f: impl Fn(usize, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.ao_escolher = Some(Rc::new(f));
        self
    }
}

fn nome_e_assinatura(c: &Comando, t: &Tema) -> gpui::Div {
    let mut d = linha(6.0).flex_none().child(
        div()
            .font_family(fonte::MONO)
            .text_size(px(13.0))
            .line_height(px(18.0))
            .peso(600.0)
            .text_color(t.text)
            .child(SharedString::from(format!("/{}", c.nome))),
    );
    if let Some(a) = &c.argumento {
        d = d.child(
            div()
                .font_family(fonte::MONO)
                .text_size(px(13.0))
                .line_height(px(18.0))
                .text_color(t.text_muted)
                .child(SharedString::from(a.assinatura())),
        );
    }
    d
}

fn dica(itens: &[(&[&str], &'static str)], t: &Tema) -> gpui::Div {
    let mut d = linha(4.0)
        .estilo(tipo::CAPTION)
        .peso(400.0)
        .text_color(t.text_muted)
        .whitespace_nowrap();
    for (i, (teclas, texto)) in itens.iter().enumerate() {
        if i > 0 {
            d = d.child(div().w(px(8.0)));
        }
        for k in teclas.iter() {
            d = d.child(if *k == "ou" {
                div().child(tr("or", "ou")).into_any_element()
            } else {
                Tecla::new(SharedString::from((*k).to_owned())).into_any_element()
            });
        }
        d = d.child(*texto);
    }
    d
}

impl RenderOnce for ListaDeComandos {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tema(cx);
        let vm = &self.vm;
        let mut caixa = coluna(0.0)
            .id("lista-de-comandos")
            .w(px(440.0))
            .p(px(4.0))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .shadow(t.elev_float())
            .role(Role::ListBox)
            .aria_label(trf!("Commands of {}", "Comandos do {}", vm.tipo));
        let pe = |d: gpui::Div| {
            div()
                .mt(px(4.0))
                .px(px(8.0))
                .pt(px(8.0))
                .pb(px(4.0))
                .border_t_1()
                .border_color(t.divider)
                .child(d)
        };
        let cabeca = linha(8.0)
            .px(px(8.0))
            .pt(px(6.0))
            .pb(px(4.0))
            .estilo(tipo::CAPTION)
            .peso(600.0)
            .text_color(t.text_muted)
            .child(SharedString::from(trf!(
                "Commands of {}",
                "Comandos do {}",
                vm.tipo
            )))
            .child(div().flex_1())
            .child(
                div()
                    .font_family(fonte::MONO)
                    .peso(400.0)
                    .child(SharedString::from(vm.contagem())),
            );
        let item = |i: usize, c: &Comando, escolhido: bool, hover: bool| {
            let (sel, hov) = (t.tint_selected, t.tint_hover);
            let mut it = linha(10.0)
                .id(SharedString::from(format!("cmd-{}", c.nome)))
                .items_start()
                .px(px(8.0))
                .py(px(5.0))
                .min_h(px(ALTURA_DO_ITEM))
                .cursor_pointer()
                .role(Role::ListBoxOption)
                .aria_label(format!("/{}: {}", c.nome, c.descricao))
                .aria_selected(escolhido)
                .child(nome_e_assinatura(c, &t))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pt(px(1.0))
                        .estilo(tipo::SMALL)
                        .text_color(t.text_muted)
                        .child(SharedString::from(c.descricao.clone())),
                );
            it = if escolhido {
                it.bg(sel)
            } else {
                if hover {
                    it = it.bg(hov);
                }
                it.whitespace_nowrap().hover(move |s| s.bg(hov))
            };
            if let Some(f) = self.ao_escolher.clone() {
                it = it.on_click(move |e, w, cx| f(i, e, w, cx));
            }
            it
        };
        match &vm.conteudo {
            ConteudoDaLista::SemComandos => {
                return caixa
                    .p(px(12.0))
                    .gap(px(4.0))
                    .child(
                        div()
                            .estilo(tipo::LABEL)
                            .text_color(t.text)
                            .child(SharedString::from(trf!("{} does not declare commands", "O {} não declara comandos", vm.tipo))),
                    )
                    .child(
                        div()
                            .estilo(tipo::SMALL)
                            .line_height(px(17.0))
                            .text_color(t.text_muted)
                            .child(tr("The / goes as text. The commands of each type are in the adapter's configuration.", "O / vai como texto. Os comandos de cada tipo ficam na configuração do adaptador.")),
                    );
            }
            ConteudoDaLista::SemResultado { consulta } => {
                caixa = caixa.child(cabeca).child(
                    coluna(4.0)
                        .px(px(8.0))
                        .py(px(6.0))
                        .child(div().estilo(tipo::LABEL).text_color(t.text).child(
                            SharedString::from(trf!(
                                "No command with {consulta}",
                                "Nenhum comando com {consulta}"
                            )),
                        ))
                        .child(dica(
                            &[(
                                &["Ctrl", "Enter"],
                                tr("sends the text as it is", "manda o texto como está"),
                            )],
                            &t,
                        )),
                );
            }
            ConteudoDaLista::Assinatura { comando, escolhido } => {
                let c = &vm.comandos[*comando];
                caixa = caixa.child(
                    coluna(2.0)
                        .px(px(8.0))
                        .pt(px(8.0))
                        .pb(px(6.0))
                        .child(nome_e_assinatura(c, &t))
                        .child(
                            div()
                                .estilo(tipo::SMALL)
                                .text_color(t.text_muted)
                                .child(SharedString::from(c.descricao.clone())),
                        ),
                );
                let arg = c.argumento.clone();
                let valores = arg.as_ref().map(|a| a.valores.clone()).unwrap_or_default();
                if !valores.is_empty() {
                    let mut l = coluna(0.0)
                        .mt(px(4.0))
                        .pt(px(4.0))
                        .border_t_1()
                        .border_color(t.divider);
                    for (i, v) in valores.iter().enumerate() {
                        let atual = arg.as_ref().and_then(|a| a.atual.as_ref()) == Some(v);
                        let hov = t.tint_hover;
                        let mut it = linha(10.0)
                            .id(SharedString::from(format!("valor-{v}")))
                            .px(px(8.0))
                            .h(px(ALTURA_DO_ITEM))
                            .cursor_pointer()
                            .role(Role::ListBoxOption)
                            .aria_selected(i == *escolhido)
                            .aria_label(if atual {
                                trf!("{v}, current", "{v}, atual")
                            } else {
                                v.clone()
                            })
                            .hover(move |s| s.bg(hov))
                            .child(
                                div()
                                    .font_family(fonte::MONO)
                                    .text_size(px(13.0))
                                    .peso(600.0)
                                    .text_color(t.text)
                                    .child(SharedString::from(v.clone())),
                            );
                        if atual {
                            it = it.child(
                                div()
                                    .estilo(tipo::SMALL)
                                    .text_color(t.text_muted)
                                    .child(tr("current", "atual")),
                            );
                        }
                        if i == *escolhido {
                            it = it.bg(t.tint_selected);
                        }
                        if let Some(f) = self.ao_escolher.clone() {
                            it = it.on_click(move |e, w, cx| f(i, e, w, cx));
                        }
                        l = l.child(it);
                    }
                    caixa = caixa.child(l).child(pe(dica(
                        &[
                            (&["↑", "↓"], tr("choose", "escolhem")),
                            (&["Tab"], tr("completes", "completa")),
                            (&["Ctrl", "Enter"], tr("sends", "envia")),
                        ],
                        &t,
                    )));
                } else {
                    let rotulo = if arg.is_some_and(|a| a.obrigatorio) {
                        tr("Required argument", "Argumento obrigatório")
                    } else {
                        tr("Optional argument", "Argumento opcional")
                    };
                    caixa = caixa.child(pe(linha(12.0)
                        .child(
                            div()
                                .estilo(tipo::CAPTION)
                                .peso(400.0)
                                .text_color(t.text_muted)
                                .child(rotulo),
                        )
                        .child(dica(
                            &[
                                (&["Ctrl", "Enter"], tr("sends", "envia")),
                                (&["Esc"], tr("closes the list", "fecha a lista")),
                            ],
                            &t,
                        ))));
                }
                return caixa;
            }
            ConteudoDaLista::Itens {
                visiveis,
                escolhido,
            } => {
                caixa = caixa.child(cabeca);
                let gerais: Vec<usize> = visiveis
                    .iter()
                    .copied()
                    .filter(|&i| !vm.comandos[i].do_projeto)
                    .collect();
                let do_projeto: Vec<usize> = visiveis
                    .iter()
                    .copied()
                    .filter(|&i| vm.comandos[i].do_projeto)
                    .collect();
                let escolhido_i = visiveis.get(*escolhido).copied();
                let mut rolagem = coluna(0.0)
                    .id("lista-de-comandos-rolagem")
                    .max_h(px(ALTURA_DO_ITEM * ITENS_A_VISTA as f32 + 4.0))
                    .overflow_y_scroll();
                for &i in &gerais {
                    rolagem = rolagem.child(item(
                        i,
                        &vm.comandos[i],
                        escolhido_i == Some(i),
                        self.hover == Some(i),
                    ));
                }
                if !do_projeto.is_empty() || vm.erro_do_projeto.is_some() {
                    let pasta = vm
                        .pasta_do_projeto
                        .clone()
                        .unwrap_or_else(|| ".claude/commands".into());
                    rolagem = rolagem.child(
                        div()
                            .mt(px(4.0))
                            .px(px(8.0))
                            .pt(px(10.0))
                            .pb(px(4.0))
                            .border_t_1()
                            .border_color(t.divider)
                            .estilo(tipo::CAPTION)
                            .peso(600.0)
                            .text_color(t.text_muted)
                            .child(SharedString::from(trf!(
                                "From this project · {pasta}",
                                "Deste projeto · {pasta}"
                            ))),
                    );
                    for &i in &do_projeto {
                        rolagem = rolagem.child(item(
                            i,
                            &vm.comandos[i],
                            escolhido_i == Some(i),
                            self.hover == Some(i),
                        ));
                    }
                    if let Some(e) = &vm.erro_do_projeto {
                        rolagem = rolagem.child(
                            linha(8.0)
                                .px(px(8.0))
                                .py(px(4.0))
                                .estilo(tipo::CAPTION)
                                .peso(400.0)
                                .text_color(t.danger)
                                .child(
                                    Icon::new(IconName::TriangleAlert)
                                        .size(px(14.0))
                                        .color(t.danger),
                                )
                                .child(SharedString::from(e.clone())),
                        );
                    }
                }
                caixa = caixa.child(rolagem).child(pe(dica(
                    &[
                        (&["↑", "↓"], tr("choose", "escolhem")),
                        (&["Tab", "ou", "Enter"], tr("complete", "completam")),
                        (&["Esc"], tr("closes the list", "fecha a lista")),
                    ],
                    &t,
                )));
            }
        }
        caixa
    }
}
