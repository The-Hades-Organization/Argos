//! Lançador de Recrutar (`R`): flutua no canto de cima à direita da área, com a forma da paleta de squads. Duas letras
//! filtram o tipo, `Enter` recruta com os campos do último agente daquele tipo no projeto, `Tab` edita antes; no
//! prompt, `Enter` quebra linha e `Ctrl+Enter` recruta. `Esc` fecha (com filtro sem resultado, limpa o filtro).

pub mod modelo;

use argos_core::tr;
use argos_core::trf;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    HighlightStyle, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, StyledText, Subscription, UnderlineStyle, Window, div, px,
};
use gpui_component::Sizable;
use gpui_component::input::{
    Enter, Escape, IndentInline, Input, InputEvent, InputState, MoveDown, MoveUp,
};
use hades_ui::{Icon, IconName};

pub use modelo::*;

use crate::app::Argos;
use crate::componentes::comum::{ComEstilo, coluna, linha};
use crate::componentes::{Botao, CampoDePrompt, EventoDoPrompt, Tamanho, Tecla};
use crate::estado::EstadoDoApp;
use crate::telas::giro;
use crate::tema::{Tema, fonte, tema, tipo};

/// O pedaço do estado do app que é do lançador.
#[derive(Clone, Debug, Default)]
pub struct EstadoDoRecrutar {
    pub aberto: bool,
    /// O que o lançador mostra ao abrir (vem da fonte de dados).
    pub dados: DadosDoLancador,
    /// A vista aberta; some ao fechar, e o próximo `R` começa limpo.
    pub vista: Option<Entity<VistaDoLancador>>,
    /// Último pedido feito, para o canvas enquadrar o nó que nasce.
    pub ultimo_pedido: Option<PedidoDeRecrutar>,
}

/// O que o lançador pede ao app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventoDoLancador {
    Recrutar(PedidoDeRecrutar),
    Fechar,
    /// "Configurar adaptadores" ou o link de um tipo indisponível (com o id dele).
    Configurar(Option<String>),
}

/// A vista do lançador: o modelo e as entradas de texto.
pub struct VistaDoLancador {
    pub modelo: Lancador,
    filtro: Entity<InputState>,
    diretorio: Entity<InputState>,
    modelo_do_agente: Entity<InputState>,
    nome: Entity<InputState>,
    prompt: Entity<CampoDePrompt>,
    foco: FocusHandle,
    _assinaturas: Vec<Subscription>,
}

impl EventEmitter<EventoDoLancador> for VistaDoLancador {}

impl Focusable for VistaDoLancador {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

impl VistaDoLancador {
    pub fn new(dados: DadosDoLancador, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filtro = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("Filter agent types", "Filtrar tipo de agente"))
        });
        let diretorio = cx.new(|cx| InputState::new(window, cx));
        let modelo_do_agente = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("the agent's default model", "modelo padrão do agente"))
        });
        let nome = cx.new(|cx| InputState::new(window, cx));
        let prompt = cx.new(|cx| {
            CampoDePrompt::new(
                tr(
                    "No prompt: the agent opens idle",
                    "Sem prompt: o agente abre ocioso",
                ),
                6,
                window,
                cx,
            )
        });
        let mut subs = Vec::new();
        subs.push(
            cx.subscribe_in(&filtro, window, |this, e, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let v = e.read(cx).value().to_string();
                    this.modelo.filtrar(&v);
                    cx.notify();
                }
            }),
        );
        for (entrada, campo) in [
            (&diretorio, CampoDoLancador::Diretorio),
            (&modelo_do_agente, CampoDoLancador::Modelo),
            (&nome, CampoDoLancador::Nome),
        ] {
            subs.push(
                cx.subscribe_in(entrada, window, move |this, e, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Change) {
                        let v = e.read(cx).value().to_string();
                        this.modelo.editar(campo, &v);
                        if campo == CampoDoLancador::Diretorio {
                            this.conferir_diretorio(cx);
                        }
                        cx.notify();
                    }
                }),
            );
        }
        subs.push(
            cx.subscribe_in(&prompt, window, |this, _, ev: &EventoDoPrompt, _, cx| {
                match ev {
                    EventoDoPrompt::Mudou(t) => this.modelo.editar(CampoDoLancador::Prompt, t),
                    EventoDoPrompt::Enviar(t) => {
                        this.modelo.editar(CampoDoLancador::Prompt, t);
                        this.recrutar(cx);
                    }
                    EventoDoPrompt::Fechar => cx.emit(EventoDoLancador::Fechar),
                    _ => {}
                }
                cx.notify();
            }),
        );
        let foco = cx.focus_handle();
        filtro.update(cx, |f, cx| f.focus(window, cx));
        let v = Self {
            modelo: Lancador::new(dados),
            filtro,
            diretorio,
            modelo_do_agente,
            nome,
            prompt,
            foco,
            _assinaturas: subs,
        };
        v.conferir_diretorio(cx);
        v
    }

    /// Confere, fora da thread de UI, se o diretório do campo existe.
    fn conferir_diretorio(&self, cx: &mut Context<Self>) {
        let Some(dir) = self.modelo.campos.as_ref().map(|c| c.diretorio.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let d = dir.clone();
            let existe = cx
                .background_executor()
                .spawn(async move { caminho_existe(&d) })
                .await;
            let _ = this.update(cx, |v, cx| {
                v.modelo.diretorio_conferido(&dir, existe);
                cx.notify();
            });
        })
        .detach();
    }

    fn recrutar(&mut self, cx: &mut Context<Self>) {
        if let Ok(p) = self.modelo.pedido() {
            cx.emit(EventoDoLancador::Recrutar(p));
        }
    }

    fn mover(&mut self, passo: i32, cx: &mut Context<Self>) {
        self.modelo.mover(passo);
        self.conferir_diretorio(cx);
        cx.notify();
    }

    fn realcar(&mut self, linha: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.modelo.realcar(linha);
        self.conferir_diretorio(cx);
        self.filtro.update(cx, |f, cx| f.focus(window, cx));
        cx.notify();
    }

    /// `Tab`: entra no próximo campo, com o valor atual dentro.
    fn tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modelo.tab();
        let Some(c) = self.modelo.campos.clone() else {
            return;
        };
        match self.modelo.editando {
            Some(CampoDoLancador::Diretorio) => {
                self.diretorio
                    .update(cx, |e, cx| e.set_value(c.diretorio.clone(), window, cx));
            }
            Some(CampoDoLancador::Modelo) => {
                let m = c.modelo.clone().unwrap_or_default();
                self.modelo_do_agente
                    .update(cx, |e, cx| e.set_value(m, window, cx));
            }
            Some(CampoDoLancador::Prompt) => {
                let p = c.prompt.clone();
                let vazio = self.modelo.prompt_vazio();
                self.prompt.update(cx, |e, cx| {
                    e.definir_texto(&p, window, cx);
                    e.estado()
                        .update(cx, |s, cx| s.set_placeholder(vazio, window, cx));
                    e.focar(window, cx);
                });
            }
            Some(CampoDoLancador::Nome) => {
                self.nome
                    .update(cx, |e, cx| e.set_value(c.nome.clone(), window, cx));
            }
            None => {}
        }
        cx.notify();
    }

    fn esc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modelo.esc_fecha() {
            cx.emit(EventoDoLancador::Fechar);
        } else {
            self.filtro.update(cx, |f, cx| f.set_value("", window, cx));
            cx.notify();
        }
    }
}

/// `~` vira a casa; confere se a pasta existe.
pub fn caminho_existe(dir: &str) -> bool {
    let p = match dir.strip_prefix("~/") {
        Some(resto) => std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join(resto))
            .unwrap_or_else(|| dir.into()),
        None if dir == "~" => std::env::var_os("HOME").map(Into::into).unwrap_or_default(),
        None => dir.into(),
    };
    p.is_dir()
}

impl Render for VistaDoLancador {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        let m = &self.modelo;
        let projeto = m
            .dados
            .projeto
            .clone()
            .map(|p| trf!("in {p}", "em {p}"))
            .unwrap_or_else(|| tr("no project", "avulso").to_owned());
        let cabeca = linha(8.0)
            .px(px(12.0))
            .pt(px(10.0))
            .pb(px(6.0))
            .child(Icon::new(IconName::Plus).size(px(16.0)).color(t.text_muted))
            .child(
                div()
                    .font_family(fonte::DISPLAY)
                    .text_size(px(15.0))
                    .line_height(px(20.0))
                    .text_color(t.text)
                    .child(tr("Recruit", "Recrutar")),
            )
            .child(div().flex_1())
            .child(
                div()
                    .mono(11.0, 14.0)
                    .text_color(t.text_muted)
                    .child(SharedString::from(projeto)),
            );
        let mut campo_filtro = linha(8.0)
            .mx(px(12.0))
            .mb(px(8.0))
            .h(px(28.0))
            .pl(px(2.0))
            .pr(px(10.0))
            .bg(t.fill_1)
            .border_1()
            .border_color(t.border)
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.filtro)
                        .appearance(false)
                        .small()
                        .aria_label(tr("Filter agent types", "Filtrar tipo de agente")),
                ),
            );
        if let Some(n) = m.contagem() {
            campo_filtro = campo_filtro.child(
                div()
                    .flex_none()
                    .mono(11.0, 14.0)
                    .text_color(t.text_muted)
                    .child(SharedString::from(n)),
            );
        }
        let linhas = m.linhas();
        let mut lista = coluna(0.0)
            .id("lancador-lista")
            .max_h(px(36.0 * LINHAS_VISIVEIS as f32 + 260.0))
            .overflow_y_scroll()
            .role(Role::List)
            .aria_label(tr("Agent types", "Tipos de agente"));
        if linhas.is_empty() {
            lista = lista.child(self.sem_resultado(&t, cx));
        }
        for (i, l) in linhas.iter().enumerate() {
            lista = lista.child(self.linha_do_tipo(i, l, &t, window, cx));
        }
        if m.dados.tipos.len() == 1 && m.dados.tipos[0].generico {
            lista = lista.child(
                div()
                    .px(px(12.0))
                    .py(px(12.0))
                    .border_t_1()
                    .border_color(t.divider)
                    .estilo(tipo::SMALL)
                    .line_height(px(17.0))
                    .text_color(t.text_muted)
                    .child(tr(
                        "Add your agent's adapter in Configure adapters.",
                        "Adicione o adaptador do seu agente em Configurar adaptadores.",
                    )),
            );
        }
        let eu = cx.entity().downgrade();
        let configurar = Botao::new(
            "configurar-adaptadores",
            tr("Configure adapters", "Configurar adaptadores"),
        )
        .fantasma()
        .tamanho(Tamanho::Xs)
        .com_icone(IconName::Plug)
        .vao_do_foco(t.surface)
        .ao_clicar(move |_, _, cx| {
            if let Some(e) = eu.upgrade() {
                e.update(cx, |_, cx| cx.emit(EventoDoLancador::Configurar(None)));
            }
        });
        let dica_pe = if linhas.len() > LINHAS_VISIVEIS && m.filtro.is_empty() {
            dica(&[("↑", ""), ("↓", tr("move", "passam"))], &t)
        } else {
            dica(&[("Esc", tr("closes", "fecha"))], &t)
        };
        let pe = linha(8.0)
            .pl(px(4.0))
            .pr(px(12.0))
            .py(px(6.0))
            .border_t_1()
            .border_color(t.divider)
            .child(configurar)
            .child(div().flex_1())
            .child(dica_pe);

        coluna(0.0)
            .id("lancador")
            .track_focus(&self.foco)
            .key_context("Lancador")
            .w(px(340.0))
            .bg(t.surface)
            .border_1()
            .border_color(t.border)
            .shadow(t.elev_float())
            .role(Role::Dialog)
            .aria_label(tr("Recruit", "Recrutar"))
            .estilo(tipo::SMALL)
            .line_height(px(17.0))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if this.modelo.editando.is_none() {
                    cx.stop_propagation();
                    this.mover(-1, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                if this.modelo.editando.is_none() {
                    cx.stop_propagation();
                    this.mover(1, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                cx.stop_propagation();
                this.tab(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.esc(window, cx);
            }))
            .capture_action(cx.listener(|this, a: &Enter, _, cx| {
                // No prompt, `Enter` quebra linha; `Ctrl+Enter` recruta de qualquer campo.
                if this.modelo.editando == Some(CampoDoLancador::Prompt) && !a.secondary {
                    return;
                }
                cx.stop_propagation();
                this.recrutar(cx);
            }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(EventoDoLancador::Fechar)))
            .child(cabeca)
            .child(campo_filtro)
            .child(lista)
            .child(pe)
    }
}

/// Teclas com o que fazem, em `caption`.
fn dica(itens: &[(&str, &str)], t: &Tema) -> gpui::Div {
    let mut d = linha(4.0)
        .flex_none()
        .estilo(tipo::CAPTION)
        .peso(400.0)
        .text_color(t.text_muted);
    for (k, faz) in itens {
        d = d.child(Tecla::new(SharedString::from((*k).to_owned())));
        if !faz.is_empty() {
            d = d.child(SharedString::from((*faz).to_owned()));
        }
    }
    d
}

/// Nome mono com o trecho do filtro sublinhado.
fn nome_com_trecho(
    nome: &str,
    trecho: Option<(usize, usize)>,
    cor: Option<gpui::Hsla>,
) -> StyledText {
    let mut s = StyledText::new(SharedString::from(nome.to_owned()));
    if let Some((a, b)) = trecho
        && b <= nome.len()
        && nome.is_char_boundary(a)
        && nome.is_char_boundary(b)
    {
        s = s.with_highlights([(
            a..b,
            HighlightStyle {
                underline: Some(UnderlineStyle {
                    thickness: px(1.0),
                    color: cor,
                    wavy: false,
                }),
                ..Default::default()
            },
        )]);
    }
    s
}

impl VistaDoLancador {
    fn sem_resultado(&self, t: &Tema, cx: &mut Context<Self>) -> AnyElement {
        let eu = cx.entity().downgrade();
        coluna(6.0)
            .p(px(12.0))
            .border_t_1()
            .border_color(t.divider)
            .child(
                div()
                    .estilo(tipo::BODY_STRONG)
                    .text_color(t.text)
                    .child(SharedString::from(trf!(
                        "No type with \"{}\"",
                        "Nenhum tipo com \"{}\"",
                        self.modelo.filtro.trim()
                    ))),
            )
            .child(div().text_color(t.text_muted).child(tr(
                "Search by the agent's name, such as codex or claude-code.",
                "Procure pelo nome do agente, como codex ou claude-code.",
            )))
            .child(
                linha(10.0)
                    .mt(px(4.0))
                    .child(
                        Botao::new(
                            "configurar-vazio",
                            tr("Configure adapters", "Configurar adaptadores"),
                        )
                        .com_icone(IconName::Plug)
                        .ao_clicar(move |_, _, cx| {
                            if let Some(e) = eu.upgrade() {
                                e.update(cx, |_, cx| cx.emit(EventoDoLancador::Configurar(None)));
                            }
                        }),
                    )
                    .child(dica(
                        &[("Esc", tr("clears the filter", "limpa o filtro"))],
                        t,
                    )),
            )
            .into_any_element()
    }

    fn linha_do_tipo(
        &self,
        i: usize,
        l: &LinhaDoTipo,
        t: &Tema,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let m = &self.modelo;
        let tipo_ = &m.dados.tipos[l.tipo];
        let realcado = i == m.realce && tipo_.pronto();
        let pronto = tipo_.pronto();
        let cor_nome = if pronto { t.text } else { t.text_disabled };
        let icone: AnyElement = if tipo_.tem_icone {
            let ic = if tipo_.generico {
                IconName::SquareTerminal
            } else {
                IconName::Bot
            };
            Icon::new(ic)
                .size(px(14.0))
                .color(if pronto { t.text } else { t.text_disabled })
                .into_any_element()
        } else {
            div()
                .font_family(fonte::MONO)
                .text_size(px(11.0))
                .peso(600.0)
                .text_color(t.text_muted)
                .child(SharedString::from(
                    tipo_
                        .id
                        .chars()
                        .next()
                        .unwrap_or('?')
                        .to_uppercase()
                        .to_string(),
                ))
                .into_any_element()
        };
        let tile = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(20.0))
            .border_1()
            .border_color(if pronto { t.border } else { t.divider })
            .bg(t.surface)
            .child(icone);
        let direita: AnyElement = match &tipo_.disponivel {
            Disponivel::Pronto => div()
                .flex_none()
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(SharedString::from(m.quando_do_tipo(tipo_)))
                .into_any_element(),
            Disponivel::ComErro => {
                let eu = cx.entity().downgrade();
                let id = tipo_.id.clone();
                linha(4.0)
                    .flex_none()
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.danger)
                    .child(
                        Icon::new(IconName::TriangleAlert)
                            .size(px(12.0))
                            .color(t.danger),
                    )
                    .child(tr("Adapter with an error ·", "Adaptador com erro ·"))
                    .child(link(
                        ("ver-config", i),
                        tr("see the configuration", "ver configuração"),
                        move |cx| {
                            if let Some(e) = eu.upgrade() {
                                let id = id.clone();
                                e.update(cx, |_, cx| {
                                    cx.emit(EventoDoLancador::Configurar(Some(id)))
                                });
                            }
                        },
                    ))
                    .into_any_element()
            }
            Disponivel::NaoEncontrado { programa } => {
                let eu = cx.entity().downgrade();
                let id = tipo_.id.clone();
                linha(4.0)
                    .flex_none()
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.text_muted)
                    .child(SharedString::from(trf!(
                        "{programa} not found ·",
                        "{programa} não encontrado ·"
                    )))
                    .child(link(
                        ("configurar", i),
                        tr("set up", "configurar"),
                        move |cx| {
                            if let Some(e) = eu.upgrade() {
                                let id = id.clone();
                                e.update(cx, |_, cx| {
                                    cx.emit(EventoDoLancador::Configurar(Some(id)))
                                });
                            }
                        },
                    ))
                    .into_any_element()
            }
        };
        let cabeca = linha(8.0)
            .min_w_0()
            .child(tile)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(fonte::MONO)
                    .text_size(px(13.0))
                    .line_height(px(18.0))
                    .peso(500.0)
                    .text_color(cor_nome)
                    .child(nome_com_trecho(&tipo_.id, l.trecho, Some(cor_nome))),
            )
            .child(direita);
        let eu = cx.entity().downgrade();
        let mut item = coluna(8.0)
            .id(("tipo", i))
            .px(px(12.0))
            .py(px(8.0))
            .border_t_1()
            .border_color(t.divider)
            .role(Role::ListItem)
            .aria_label(SharedString::from(format!(
                "{}: {}",
                tipo_.id,
                if pronto {
                    m.quando_do_tipo(tipo_)
                } else {
                    tr("unavailable", "indisponível").to_owned()
                }
            )))
            .aria_selected(realcado)
            .child(cabeca);
        if pronto {
            let (hov, sel) = (t.fill_1, t.tint_selected);
            item = if realcado {
                item.bg(sel)
            } else {
                item.cursor_pointer().hover(move |s| s.bg(hov))
            };
            item = item.on_click(move |_, window, cx| {
                if let Some(e) = eu.upgrade() {
                    e.update(cx, |v, cx| v.realcar(i, window, cx));
                }
            });
        }
        if realcado {
            item = item.child(self.campos(t, window, cx));
        }
        item.into_any_element()
    }

    /// Os campos do realçado, o botão e de onde vieram.
    fn campos(&self, t: &Tema, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.modelo;
        let Some(c) = &m.campos else {
            return div().into_any_element();
        };
        let editando = m.editando;
        let rotulo = |s: &'static str| {
            div()
                .w(px(64.0))
                .flex_none()
                .font_family(fonte::SANS)
                .text_size(px(11.0))
                .line_height(px(17.0))
                .peso(600.0)
                .text_color(t.text_muted)
                .child(s)
        };
        let mono = |s: String, cor| {
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .mono(12.0, 17.0)
                .text_color(cor)
                .child(SharedString::from(s))
        };
        let nota = |s: &'static str| {
            div()
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(s)
        };
        let fio_de_campo = |erro: bool, focado: bool| {
            let mut d = div()
                .flex()
                .items_center()
                .min_w_0()
                .h(px(28.0))
                .pl(px(0.0))
                .bg(t.fill_1)
                .border_1()
                .border_color(if erro { t.danger } else { t.border });
            if focado {
                d = d.shadow(t.anel_de_foco());
            }
            d
        };
        let entrada = |e: &Entity<InputState>, nome: &'static str| {
            div()
                .flex_1()
                .min_w_0()
                .font_family(fonte::MONO)
                .child(Input::new(e).appearance(false).small().aria_label(nome))
        };
        let par = |r: gpui::Div, v: AnyElement| {
            linha(8.0)
                .items_start()
                .min_w_0()
                .child(r)
                .child(div().flex_1().min_w_0().child(v))
        };

        let mut kv = coluna(6.0).pl(px(28.0));
        // Diretório
        let dir: AnyElement = if editando == Some(CampoDoLancador::Diretorio)
            || m.diretorio_inexistente
        {
            let mut c2 = coluna(2.0);
            if editando == Some(CampoDoLancador::Diretorio) {
                c2 = c2.child(
                    fio_de_campo(m.diretorio_inexistente, window.last_input_was_keyboard())
                        .child(entrada(&self.diretorio, tr("Directory", "Diretório"))),
                );
            } else {
                c2 = c2.child(
                    fio_de_campo(true, false)
                        .px(px(8.0))
                        .child(mono(c.diretorio.clone(), t.text)),
                );
            }
            if m.diretorio_inexistente {
                c2 = c2.child(
                    div()
                        .estilo(tipo::CAPTION)
                        .peso(400.0)
                        .text_color(t.danger)
                        .child(tr(
                            "This folder no longer exists. Choose another one to recruit.",
                            "Essa pasta não existe mais. Escolha outra para recrutar.",
                        )),
                );
            }
            c2.into_any_element()
        } else {
            // O fim do caminho é o que distingue uma pasta da outra: a reticência vai no começo.
            let mut c2 = coluna(2.0).child(mono(c.diretorio.clone(), t.text).text_ellipsis_start());
            if matches!(c.origem, Origem::PrimeiraVez) {
                c2 = c2.child(nota(tr("project folder", "pasta do projeto")));
            }
            c2.into_any_element()
        };
        kv = kv.child(par(rotulo(tr("Directory", "Diretório")), dir));
        // Modelo (o shell não declara: some)
        let tipo_ = m.tipo_realcado();
        let declara_modelo = tipo_.is_some_and(|t| !t.modelos.is_empty());
        if declara_modelo || c.modelo.is_some() || !tipo_.is_some_and(|t| t.generico) {
            let v: AnyElement = if editando == Some(CampoDoLancador::Modelo) {
                fio_de_campo(false, window.last_input_was_keyboard())
                    .child(entrada(&self.modelo_do_agente, tr("Model", "Modelo")))
                    .into_any_element()
            } else {
                match &c.modelo {
                    Some(mo) => {
                        let mut c2 = coluna(2.0).child(mono(mo.clone(), t.text));
                        if c.modelo_padrao && matches!(c.origem, Origem::PrimeiraVez) {
                            c2 = c2.child(nota(tr("adapter default", "padrão do adaptador")));
                        }
                        c2.into_any_element()
                    }
                    None => div()
                        .text_size(px(12.0))
                        .line_height(px(17.0))
                        .text_color(t.text_muted)
                        .child(tr("the agent's default model", "modelo padrão do agente"))
                        .into_any_element(),
                }
            };
            kv = kv.child(par(rotulo(tr("Model", "Modelo")), v));
        }
        // Prompt
        let pr: AnyElement = if editando == Some(CampoDoLancador::Prompt) {
            div()
                .px(px(8.0))
                .py(px(4.0))
                .bg(t.fill_1)
                .border_1()
                .border_color(t.border)
                .child(self.prompt.clone())
                .into_any_element()
        } else if c.prompt.trim().is_empty() {
            div()
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(t.text_muted)
                .child(m.prompt_vazio())
                .into_any_element()
        } else {
            div()
                .id("prompt-lido")
                .max_h(px(6.0 * 17.0))
                .overflow_y_scroll()
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(t.text)
                .child(SharedString::from(c.prompt.clone()))
                .into_any_element()
        };
        kv = kv.child(par(rotulo("Prompt"), pr));
        // Nome
        let nome: AnyElement = if editando == Some(CampoDoLancador::Nome) {
            fio_de_campo(false, window.last_input_was_keyboard())
                .child(entrada(&self.nome, tr("Name", "Nome")))
                .into_any_element()
        } else {
            let mut n = div().flex().child(mono(c.nome.clone(), t.text));
            if m.nome_mudou {
                // Pisca uma vez (com movimento reduzido, só o contorno): o contorno fica até a próxima mudança.
                n = n
                    .px(px(4.0))
                    .ml(px(-4.0))
                    .bg(t.info_bg)
                    .border_1()
                    .border_color(t.info);
            }
            n.into_any_element()
        };
        kv = kv.child(par(rotulo(tr("Name", "Nome")), nome));

        // Botão (ou o motivo de não recrutar)
        let mut go = linha(10.0).pl(px(28.0)).min_w_0();
        match m.bloqueio() {
            Some(Bloqueio::SupervisorDesligado) => {
                go = go.child(
                    linha(6.0)
                        .h(px(28.0))
                        .estilo(tipo::LABEL)
                        .text_color(t.text_muted)
                        .child(giro("giro-supervisor", 14.0, t.text_muted))
                        .child(tr(
                            "Supervisor off · reconnecting",
                            "Supervisor desligado · reconectando",
                        )),
                );
            }
            b => {
                let eu = cx.entity().downgrade();
                let mut botao = Botao::new("recrutar", SharedString::from(m.rotulo_do_botao()))
                    .primaria()
                    .tecla("Enter")
                    .largura_maxima(220.0)
                    .ao_clicar(move |_, _, cx| {
                        if let Some(e) = eu.upgrade() {
                            e.update(cx, |v, cx| v.recrutar(cx));
                        }
                    });
                if let Some(b) = b {
                    botao = botao.desativado(match b {
                        Bloqueio::DiretorioInexistente => {
                            tr("The folder no longer exists", "A pasta não existe mais")
                        }
                        Bloqueio::NomeVazio => tr("Give the agent a name", "Dê um nome ao agente"),
                        _ => tr("Choose a type that is ready", "Escolha um tipo pronto"),
                    });
                }
                let ajuda = match (m.diretorio_inexistente, editando) {
                    (true, _) => tr("goes to the directory", "vai ao diretório"),
                    (false, None) => tr("edits first", "edita antes"),
                    (false, Some(_)) => tr("next field", "próximo campo"),
                };
                go = go.child(botao).child(dica(&[("Tab", ajuda)], t));
            }
        }
        let mut c3 = coluna(8.0).child(kv).child(go);
        if let Some(o) = m.texto_da_origem() {
            c3 = c3.child(
                div()
                    .pl(px(28.0))
                    .estilo(tipo::CAPTION)
                    .peso(400.0)
                    .text_color(t.text_muted)
                    .child(SharedString::from(o)),
            );
        }
        c3.into_any_element()
    }
}

/// Link sublinhado em `caption`.
fn link(
    id: impl Into<gpui::ElementId>,
    texto: &'static str,
    f: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .cursor_pointer()
        .role(Role::Link)
        .aria_label(texto)
        .child(nome_com_trecho(texto, Some((0, texto.len())), None))
        .on_click(move |_, _, cx| f(cx))
}

/// `R`: abre o lançador com os dados do momento. Já aberto, só devolve o foco ao filtro.
pub fn abrir(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    if let Some(v) = &a.estado.recrutar.vista
        && a.estado.recrutar.aberto
    {
        let f = v.read(cx).filtro.clone();
        f.update(cx, |f, cx| f.focus(window, cx));
        return;
    }
    let dados = a.estado.recrutar.dados.clone();
    let vista = cx.new(|cx| VistaDoLancador::new(dados, window, cx));
    cx.subscribe_in(
        &vista,
        window,
        |a: &mut Argos, _, ev: &EventoDoLancador, window, cx| {
            match ev {
                EventoDoLancador::Recrutar(p) => {
                    a.estado.recrutar.ultimo_pedido = Some(p.clone());
                    crate::telas::ponte::recrutar(a, p.clone(), cx);
                    fechar(a, window, cx);
                }
                EventoDoLancador::Fechar => fechar(a, window, cx),
                EventoDoLancador::Configurar(id) => {
                    fechar(a, window, cx);
                    a.estado.ir_para(crate::componentes::Destino::Adaptadores);
                    if let Some(id) = id {
                        a.estado.adaptadores.selecionado = Some(id.clone());
                    }
                }
            }
            cx.notify();
        },
    )
    .detach();
    a.estado.recrutar.vista = Some(vista);
    a.estado.recrutar.aberto = true;
    cx.notify();
}

/// Fecha e devolve o teclado ao app.
pub fn fechar(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    a.estado.recrutar.aberto = false;
    a.estado.recrutar.vista = None;
    let f = a.focus_handle(cx);
    window.focus(&f, cx);
    cx.notify();
}

/// O que vai na camada flutuante, se houver: o lançador no canto de cima à direita da área.
pub fn render(
    estado: &EstadoDoApp,
    window: &mut Window,
    cx: &mut Context<Argos>,
) -> Option<AnyElement> {
    if !estado.recrutar.aberto {
        return None;
    }
    let Some(v) = estado.recrutar.vista.clone() else {
        // Aberto por quem só liga a bandeira (o vazio do canvas, o trilho): cria o lançador no próximo quadro.
        cx.defer_in(window, |a: &mut Argos, window, cx| {
            if a.estado.recrutar.aberto && a.estado.recrutar.vista.is_none() {
                a.estado.recrutar.aberto = false;
                abrir(a, window, cx);
            }
        });
        return None;
    };
    Some(
        div()
            .absolute()
            .top(px(12.0))
            .right(px(12.0))
            .child(v)
            .into_any_element(),
    )
}
