//! Adaptadores: abre no lugar do canvas, com a coluna do coordenador ao lado. À esquerda, os tipos em De fábrica e
//! Seus, com o estado e quantos vivos usam cada um; à direita, o contrato do escolhido em oito partes, só leitura,
//! cada uma dizendo quando vale. `O` abre o arquivo no editor (na linha do erro), e salvar recarrega com a faixa do
//! que foi aplicado; `T` testa com os passos e o custo no fim; `Esc` para o teste ou volta ao canvas; Duplicar copia
//! o escolhido para a pasta do dono.

pub mod modelo;

use argos_core::tr;
use argos_core::trf;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use argos_core::adaptador::{Origem, Registro};
use argos_core::caminhos::Caminhos;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputEvent, InputState};
use hades_ui::{Icon, IconName};

pub use modelo::*;

use crate::app::Argos;
use crate::componentes::comum::{ComEstilo, coluna, linha};
use crate::componentes::lista_de_adaptadores::estado_do_adaptador;
use crate::componentes::{
    Botao, Faixa, ListaDeAdaptadores, PassosDoTeste, SecaoDoContrato, Tamanho, Vazio, botao_copiar,
};
use crate::estado::{Area, EstadoDoApp};
use crate::modelo::{
    EstadoDoPasso, GrupoDeAdaptadores, LinhaDeTerminal, ParteDoContrato, PassosDoTesteVm,
    ResultadoDoTeste, VazioVm,
};
use crate::tema::{Tema, fonte, medida, tema, tipo};

/// Um teste em curso (ou terminado, até o dono sair).
#[derive(Clone, Debug, PartialEq)]
pub struct TesteVista {
    pub id: String,
    pub passos: PassosDoTesteVm,
    /// Terminal de prova, à parte.
    pub linhas: Vec<LinhaDeTerminal>,
    pub pasta: String,
    pub rodando: bool,
    /// Identifica o teste (para o temporizador de um teste parado não mexer no próximo).
    pub rodada: u64,
    /// Id do teste no supervisor e a sessão do agente de prova, quando ele começou.
    pub no_supervisor: Option<(String, String)>,
    /// Quando começou (para o "N s" do passo em curso).
    pub inicio_ms: i64,
}

/// O pedaço do estado do app que é dos Adaptadores.
#[derive(Clone, Debug, Default)]
pub struct EstadoDosAdaptadores {
    pub grupos: Vec<GrupoDeAdaptadores>,
    pub selecionado: Option<String>,
    pub filtro: String,
    pub registro: Option<Registro>,
    pub contexto: Contexto,
    pub recarga: Option<RecargaVista>,
    pub teste: Option<TesteVista>,
    /// "lido às 9h12".
    pub lido_as: Option<String>,
    /// Pasta dos adaptadores do dono.
    pub pasta: Option<PathBuf>,
    /// Pasta de estado (onde fica a cópia de leitura dos de fábrica).
    pub pasta_estado: Option<PathBuf>,
    pub entrada_do_filtro: Option<Entity<InputState>>,
    pub copiado: bool,
    /// Falha ao ler a pasta dos adaptadores (a tela mostra os de fábrica e o motivo).
    pub erro_da_pasta: Option<String>,
    /// O que deu para ler dos arquivos do dono que não carregam, por id (lido fora da thread de UI).
    pub parciais: BTreeMap<String, LeituraParcial>,
}

/// Lê, dos arquivos do dono que não carregam e não têm versão válida, o que der.
pub(crate) fn ler_parciais(r: &Registro) -> BTreeMap<String, LeituraParcial> {
    r.entradas()
        .filter(|e| e.adaptador.is_none())
        .filter_map(|e| {
            let erro = e.erro.as_ref()?;
            let argos_core::adaptador::Origem::Usuario(p) = &e.origem else {
                return None;
            };
            let texto = std::fs::read_to_string(p).ok()?;
            Some((
                e.id.clone(),
                leitura_parcial(&texto, erro.linha, &erro.mensagem),
            ))
        })
        .collect()
}

impl EstadoDosAdaptadores {
    /// Recalcula a lista (filtro, vivos, teste) e garante um escolhido.
    pub fn atualizar(&mut self) {
        let Some(r) = &self.registro else {
            return;
        };
        self.contexto.testando = self
            .teste
            .as_ref()
            .filter(|t| t.rodando)
            .map(|t| t.id.clone());
        self.grupos = grupos(r, &self.contexto, &self.filtro);
        let o = ordem(&self.grupos);
        if self
            .selecionado
            .as_ref()
            .is_none_or(|s| r.entrada(s).is_none())
        {
            self.selecionado = o.first().cloned();
        }
    }

    fn mover(&mut self, passo: i32) {
        let o = ordem(&self.grupos);
        if let Some(v) = vizinho(&o, self.selecionado.as_deref(), passo) {
            self.selecionado = Some(v);
        }
    }
}

/// Demo das telas: carrega o registro do disco (fora da thread de UI) e vigia a pasta do dono, salvar recarrega.
/// Fora da demo, o registro vem da fonte (`ponte::sincronizar`), que é quem recarrega.
pub fn carregar(cx: &mut Context<Argos>) {
    cx.spawn(async move |this, cx| {
        let (r, pasta, estado, sem, parciais) = cx
            .background_executor()
            .spawn(async move {
                let c = Caminhos::do_ambiente(&hades_core::Env::from_process());
                let pasta = c.adaptadores();
                let r = Registro::carregar(&pasta);
                let path = std::env::var("PATH").ok();
                let sem: std::collections::BTreeSet<String> = r
                    .entradas()
                    .filter_map(|e| {
                        let a = e.adaptador.as_ref()?;
                        matches!(
                            argos_core::adaptador::disponibilidade(a, path.as_deref()),
                            argos_core::adaptador::Disponibilidade::Indisponivel { .. }
                        )
                        .then(|| e.id.clone())
                    })
                    .collect();
                let parciais = ler_parciais(&r);
                (r, pasta, c.estado.clone(), sem, parciais)
            })
            .await;
        let _ = this.update(cx, |a, cx| {
            let s = &mut a.estado.adaptadores;
            s.registro = Some(r);
            s.parciais = parciais;
            s.pasta = Some(pasta);
            s.pasta_estado = Some(estado);
            s.contexto.sem_programa = sem;
            if crate::telas::ponte::demo() {
                // A demo finge os programas instalados, menos o gemini-cli.
                s.contexto.sem_programa.retain(|x| x == "gemini");
            }
            s.lido_as = Some(crate::telas::ponte::hora_agora());
            s.atualizar();
            if let Some(r) = &s.registro {
                a.estado.recrutar.dados.tipos =
                    crate::telas::recrutar::modelo::tipos_do_registro(r, &s.contexto.sem_programa);
            }
            cx.notify();
        });
        vigiar(this, cx).await;
    })
    .detach();
}

/// Confere a cada segundo se algum arquivo da pasta do dono mudou; mudou, recarrega só ele.
async fn vigiar(this: gpui::WeakEntity<Argos>, cx: &mut gpui::AsyncApp) {
    let mut vistos: BTreeMap<PathBuf, Option<SystemTime>> = BTreeMap::new();
    let mut primeira = true;
    loop {
        let Ok(Some(pasta)) = this.update(cx, |a, _| a.estado.adaptadores.pasta.clone()) else {
            return;
        };
        let agora = cx
            .background_executor()
            .spawn(async move {
                let mut m = BTreeMap::new();
                if let Ok(rd) = std::fs::read_dir(&pasta) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.extension().is_some_and(|x| x == "toml") {
                            m.insert(p, e.metadata().ok().and_then(|m| m.modified().ok()));
                        }
                    }
                }
                m
            })
            .await;
        if !primeira {
            let mut mudados: Vec<PathBuf> = agora
                .iter()
                .filter(|(p, t)| vistos.get(*p) != Some(*t))
                .map(|(p, _)| p.clone())
                .collect();
            mudados.extend(vistos.keys().filter(|p| !agora.contains_key(*p)).cloned());
            for p in mudados {
                recarregar(&this, p, cx).await;
            }
        }
        primeira = false;
        vistos = agora;
        cx.background_executor().timer(Duration::from_secs(1)).await;
    }
}

async fn recarregar(this: &gpui::WeakEntity<Argos>, caminho: PathBuf, cx: &mut gpui::AsyncApp) {
    let Ok(Some(mut r)) = this.update(cx, |a, _| a.estado.adaptadores.registro.clone()) else {
        return;
    };
    let (r, recarga, parciais) = cx
        .background_executor()
        .spawn(async move {
            let rc = r.recarregar(&caminho);
            let parciais = ler_parciais(&r);
            (r, rc, parciais)
        })
        .await;
    let _ = this.update(cx, |a, cx| {
        let s = &mut a.estado.adaptadores;
        let hora = crate::telas::ponte::hora_agora();
        let vivos = |id: &str| s.contexto.vivos.get(id).copied().unwrap_or(0);
        match &recarga {
            argos_core::adaptador::Recarga::Aplicada { id, .. } => {
                s.recarga = recarga_vista(&recarga, vivos(id), &hora);
            }
            argos_core::adaptador::Recarga::Novo { id } => {
                s.selecionado = Some(id.clone());
                s.recarga = None;
            }
            argos_core::adaptador::Recarga::Invalida { id, .. } => {
                s.selecionado = Some(id.clone());
                s.recarga = None;
            }
            _ => {}
        }
        s.registro = Some(r);
        s.parciais = parciais;
        s.atualizar();
        if let Some(r) = &s.registro {
            a.estado.recrutar.dados.tipos =
                crate::telas::recrutar::modelo::tipos_do_registro(r, &s.contexto.sem_programa);
        }
        cx.notify();
    });
}

/// Ids e textos que vão para a tela, do escolhido.
fn escolhido(s: &EstadoDosAdaptadores) -> Option<&argos_core::adaptador::EntradaRegistro> {
    s.registro.as_ref()?.entrada(s.selecionado.as_deref()?)
}

pub fn render(estado: &EstadoDoApp, window: &mut Window, cx: &mut Context<Argos>) -> AnyElement {
    let t = tema(cx);
    let s = &estado.adaptadores;
    let largura = f32::from(window.viewport_size().width) - medida::TRILHO - medida::COLUNA;
    let estreito = largura < 900.0;
    let mut tela = coluna(0.0)
        .id("adaptadores")
        .size_full()
        .bg(t.surface)
        .role(Role::Region)
        .aria_label(tr("Adapters", "Adaptadores"))
        .child(cabecalho_da_area(s, &t, cx));
    let Some(_) = &s.registro else {
        return tela
            .child(
                div().flex_1().flex().items_center().justify_center().child(
                    div()
                        .estilo(tipo::SMALL)
                        .text_color(t.text_muted)
                        .child(tr("Reading the adapters", "Lendo os adaptadores")),
                ),
            )
            .into_any_element();
    };
    let eu = cx.entity().downgrade();
    let mut lista = ListaDeAdaptadores::new(&s.grupos)
        .estreito(estreito)
        .ao_escolher(move |id, _, _, cx| {
            if let Some(e) = eu.upgrade() {
                e.update(cx, |ar, cx| {
                    ar.estado.adaptadores.selecionado = Some(id.to_owned());
                    cx.notify();
                });
            }
        });
    if let Some(sel) = &s.selecionado {
        lista = lista.selecionado(sel.clone());
    }
    let sem_resultado = s.grupos.iter().all(|g| g.itens.is_empty()) && !s.filtro.is_empty();
    let direita: AnyElement = if sem_resultado {
        sem_resultado_do_filtro(s, &t, cx)
    } else {
        match escolhido(s) {
            Some(e) => detalhe(s, e, estreito, &t, cx),
            None => Vazio::new(
                "adaptador-nenhum",
                &VazioVm::Lista {
                    titulo: tr("Choose an adapter", "Escolha um adaptador").into(),
                    texto: tr(
                        "The contract and the test of the chosen one appear here.",
                        "O contrato e o teste do escolhido aparecem aqui.",
                    )
                    .into(),
                    acao: None,
                },
            )
            .into_any_element(),
        }
    };
    tela = tela.child(
        linha(0.0)
            .flex_1()
            .min_h_0()
            .items_start()
            .child(div().h_full().flex_none().flex().child(lista))
            .child(div().flex_1().min_w_0().h_full().child(direita)),
    );
    tela.into_any_element()
}

/// Cabeçalho da área: Voltar ao canvas, título e o filtro.
fn cabecalho_da_area(s: &EstadoDosAdaptadores, t: &Tema, cx: &mut Context<Argos>) -> AnyElement {
    let voltar = Botao::new(
        "adaptadores-voltar",
        tr("Back to the canvas", "Voltar ao canvas"),
    )
    .fantasma()
    .tecla("Esc")
    .tamanho(Tamanho::Xs)
    .vao_do_foco(t.node_header)
    .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
        a.estado.area = Area::Canvas;
        cx.notify();
    }));
    let filtro: AnyElement = match &s.entrada_do_filtro {
        Some(e) => {
            let mut c = linha(8.0)
                .w(px(200.0))
                .h(px(28.0))
                .pr(px(10.0))
                .bg(t.fill_1)
                .border_1()
                .border_color(t.border)
                .child(
                    div().flex_1().min_w_0().child(
                        Input::new(e)
                            .appearance(false)
                            .small()
                            .aria_label(tr("Filter adapters", "Filtrar adaptadores")),
                    ),
                );
            if !s.filtro.is_empty() {
                let n: usize = s.grupos.iter().map(|g| g.itens.len()).sum();
                let total = s
                    .registro
                    .as_ref()
                    .map(|r| r.entradas().count())
                    .unwrap_or(0);
                c = c.child(
                    div()
                        .flex_none()
                        .mono(11.0, 14.0)
                        .text_color(t.text_muted)
                        .child(SharedString::from(trf!("{n} of {total}", "{n} de {total}"))),
                );
            }
            c.into_any_element()
        }
        None => div()
            .id("filtro-parado")
            .w(px(200.0))
            .h(px(28.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .bg(t.fill_1)
            .border_1()
            .border_color(t.border)
            .cursor_text()
            .estilo(tipo::SMALL)
            .text_color(t.text_placeholder)
            .child(tr("Type to filter", "Digite para filtrar"))
            .on_click(cx.listener(|a: &mut Argos, _, window, cx| focar_filtro(a, window, cx)))
            .into_any_element(),
    };
    linha(12.0)
        .flex_none()
        .h(px(48.0))
        .pl(px(6.0))
        .pr(px(8.0))
        .bg(t.node_header)
        .border_b_1()
        .border_color(t.border)
        .child(voltar)
        .child(div().w(px(1.0)).h(px(20.0)).bg(t.divider))
        .child(
            div()
                .font_family(fonte::DISPLAY)
                .text_size(px(18.0))
                .line_height(px(24.0))
                .text_color(t.text)
                .child(tr("Adapters", "Adaptadores")),
        )
        .child(div().flex_1())
        .child(filtro)
        .into_any_element()
}

pub(crate) fn filter_placeholder() -> &'static str {
    tr("Type to filter", "Digite para filtrar")
}

fn focar_filtro(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    let e = match &a.estado.adaptadores.entrada_do_filtro {
        Some(e) => e.clone(),
        None => {
            let e = cx.new(|cx| InputState::new(window, cx).placeholder(filter_placeholder()));
            cx.subscribe_in(&e, window, |a: &mut Argos, e, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    let v = e.read(cx).value().to_string();
                    a.estado.adaptadores.filtro = v;
                    a.estado.adaptadores.atualizar();
                    cx.notify();
                }
            })
            .detach();
            a.estado.adaptadores.entrada_do_filtro = Some(e.clone());
            e
        }
    };
    e.update(cx, |s, cx| s.focus(window, cx));
    cx.notify();
}

fn sem_resultado_do_filtro(
    s: &EstadoDosAdaptadores,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    div()
        .p(px(16.0))
        .child(
            coluna(8.0)
                .p(px(16.0))
                .border_1()
                .border_dashed()
                .border_color(t.border)
                .child(div().estilo(tipo::BODY_STRONG).text_color(t.text).child(
                    SharedString::from(trf!(
                        "No adapter with \"{}\"",
                        "Nenhum adaptador com \"{}\"",
                        s.filtro.trim()
                    )),
                ))
                .child(div().estilo(tipo::SMALL).text_color(t.text_muted).child(tr(
                    "For a new type, start from one that only uses the terminal.",
                    "Para um tipo novo, comece de um que só usa o terminal.",
                )))
                .child(
                    div().flex().ml(px(-10.0)).child(
                        Botao::new(
                            "duplicar-shell",
                            tr("Duplicate the shell one", "Duplicar o shell"),
                        )
                        .fantasma()
                        .com_icone(IconName::Copy)
                        .ao_clicar(cx.listener(
                            |a: &mut Argos, _, _, cx| duplicar(a, Some("shell".to_owned()), cx),
                        )),
                    ),
                ),
        )
        .into_any_element()
}

/// O escolhido: cabeça com as ações, a faixa (erro ou recarga), o contrato e o teste.
fn detalhe(
    s: &EstadoDosAdaptadores,
    e: &argos_core::adaptador::EntradaRegistro,
    estreito: bool,
    t: &Tema,
    cx: &mut Context<Argos>,
) -> AnyElement {
    let item = item(e, &s.contexto);
    let vivos = item.vivos;
    let nao_carrega = e.erro.is_some();
    let testando = s.teste.as_ref().is_some_and(|x| x.rodando && x.id == e.id);
    let linha_erro = e.erro.as_ref().and_then(|x| x.linha);

    // Ações: sem primária, exceto no que não carrega.
    let rotulo_abrir = match linha_erro {
        Some(l) => trf!("Open the file at line {l}", "Abrir o arquivo na linha {l}"),
        None => tr("Open the file", "Abrir o arquivo").to_owned(),
    };
    let mut abrir = Botao::new("abrir-arquivo", SharedString::from(rotulo_abrir))
        .com_icone(IconName::FilePen)
        .tecla("O")
        .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| abrir_arquivo(a, cx)));
    if nao_carrega {
        abrir = abrir.primaria();
    }
    let duplicar_b = Botao::new("duplicar", tr("Duplicate", "Duplicar"))
        .fantasma()
        .com_icone(IconName::Copy)
        .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| duplicar(a, None, cx)));
    let testar_b = if testando {
        Botao::new("parar-teste", tr("Stop the test", "Parar o teste"))
            .com_icone(IconName::CircleStop)
            .tecla("Esc")
            .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| {
                parar_teste(a, cx);
            }))
    } else {
        let mut b = Botao::new("testar", tr("Test", "Testar"))
            .com_icone(IconName::Play)
            .tecla("T")
            .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| testar(a, cx)));
        if nao_carrega {
            b = b.desativado(tr(
                "Fix the file before testing",
                "Conserte o arquivo antes de testar",
            ));
        } else if s.contexto.sem_programa.contains(&e.id) {
            b = b.desativado(tr(
                "The program is not on the PATH",
                "O programa não está no PATH",
            ));
        }
        b
    };
    let acoes = linha(8.0)
        .flex_none()
        .child(abrir)
        .child(duplicar_b)
        .child(testar_b);
    let titulo = linha(8.0)
        .min_w_0()
        .child(
            div()
                .flex_shrink_1()
                .min_w_0()
                .truncate()
                .estilo(tipo::PANEL_TITLE)
                .peso(500.0)
                .text_color(t.text)
                .child(SharedString::from(item.nome.clone())),
        )
        .child(
            div()
                .flex_none()
                .mono(11.0, 14.0)
                .text_color(t.text_muted)
                .child(SharedString::from(e.id.clone())),
        )
        .child(div().flex_none().child(estado_do_adaptador(&item, t)));
    let (caminho, origem) = match &e.origem {
        Origem::Fabrica => (
            trf!(
                "embedded in Argos · {}.toml",
                "embutido no Argos · {}.toml",
                e.id
            ),
            trf!(
                "built-in · read at {}",
                "de fábrica · lido às {}",
                s.lido_as.clone().unwrap_or_default()
            ),
        ),
        Origem::Usuario(p) => (
            abreviar_casa(&p.display().to_string()),
            if e.tem_fabrica {
                tr(
                    "yours · replaces the built-in one",
                    "seu · substitui o de fábrica",
                )
                .to_owned()
            } else {
                tr("yours", "seu").to_owned()
            },
        ),
    };
    let copiar = botao_copiar("copiar-caminho", s.copiado, tr("the path", "o caminho"))
        .ao_clicar(cx.listener(|a: &mut Argos, _, _, cx| copiar_caminho(a, cx)));
    let linha_caminho = linha(8.0)
        .min_w_0()
        .child(
            div()
                .min_w_0()
                .flex_shrink_1()
                .overflow_hidden()
                .text_ellipsis_start()
                .whitespace_nowrap()
                .mono(11.0, 14.0)
                .text_color(t.text_muted)
                .child(SharedString::from(caminho)),
        )
        .child(div().flex_none().child(copiar))
        .child(div().flex_1())
        .child(
            div()
                .flex_none()
                .estilo(tipo::CAPTION)
                .peso(400.0)
                .text_color(t.text_muted)
                .child(SharedString::from(origem)),
        );
    let cabeca = if estreito {
        coluna(8.0)
            .px(px(14.0))
            .py(px(10.0))
            .child(titulo)
            .child(acoes)
            .child(linha_caminho)
    } else {
        coluna(6.0)
            .px(px(14.0))
            .py(px(10.0))
            .child(
                linha(12.0)
                    .child(div().flex_1().min_w_0().child(titulo))
                    .child(acoes),
            )
            .child(linha_caminho)
    };
    let mut c = coluna(0.0)
        .id("adaptador-detalhe")
        .size_full()
        .overflow_y_scroll()
        .child(cabeca.border_b_1().border_color(t.border));

    // Faixa: o erro de carga (com a ação que resolve) ou o que a recarga aplicou.
    if let Some(f) = faixa_de_erro(e, vivos) {
        c = c.child(
            Faixa::new("faixa-adaptador", &f)
                .ao_agir(cx.listener(|a: &mut Argos, _, _, cx| abrir_arquivo(a, cx))),
        );
    } else if let Some(r) = s.recarga.as_ref().filter(|r| r.id == e.id) {
        c = c.child(Faixa::new("faixa-recarga", &r.faixa()));
    }
    if matches!(e.origem, Origem::Usuario(_)) && e.tem_fabrica {
        c = c.child(
            linha(8.0)
                .px(px(14.0))
                .py(px(8.0))
                .bg(t.info_bg)
                .border_b_1()
                .border_color(t.info)
                .estilo(tipo::SMALL)
                .text_color(t.text)
                .child(Icon::new(IconName::Info).size(px(14.0)).color(t.info))
                .child(SharedString::from(trf!(
                    "This file of yours has the id {} and is used instead of the built-in one.",
                    "Este arquivo seu tem o id {} e vale no lugar do de fábrica.",
                    e.id
                ))),
        );
    }
    if let Some(m) = &s.erro_da_pasta {
        c = c.child(Faixa::new(
            "faixa-pasta",
            &crate::modelo::FaixaVm::new(
                crate::modelo::TomDaFaixa::Aviso,
                tr(
                    "The adapters folder cannot be read.",
                    "Pasta de adaptadores ilegível.",
                ),
            )
            .texto(trf!(
                " {m} The built-in ones still work.",
                " {m} Os de fábrica seguem valendo."
            )),
        ));
    }

    let secoes_ = secoes_da_entrada(e, s.parciais.get(&e.id), s.recarga.as_ref());
    let col = |partes: &[ParteDoContrato]| {
        let mut k = coluna(0.0).flex_1().min_w_0();
        for p in partes {
            if let Some(sv) = secoes_.iter().find(|x| x.parte == *p) {
                k = k.child(SecaoDoContrato::new(sv));
            }
        }
        k
    };
    let esq = [
        ParteDoContrato::Identidade,
        ParteDoContrato::Iniciar,
        ParteDoContrato::MandarPrompt,
        ParteDoContrato::Comandos,
    ];
    let dir = [
        ParteDoContrato::LerEstado,
        ParteDoContrato::Responder,
        ParteDoContrato::CustoEContexto,
        ParteDoContrato::TrocarModelo,
    ];
    // O que tem erro sobe na coluna da direita, para ficar à vista.
    c = if estreito {
        let mut todas = col(&esq);
        for p in dir {
            if let Some(sv) = secoes_.iter().find(|x| x.parte == p) {
                todas = todas.child(SecaoDoContrato::new(sv));
            }
        }
        c.child(todas)
    } else {
        let mut d: Vec<ParteDoContrato> = dir.to_vec();
        d.sort_by_key(|p| {
            secoes_
                .iter()
                .find(|x| x.parte == *p)
                .is_none_or(|x| x.erro.is_none())
        });
        c.child(linha(0.0).items_start().child(col(&esq)).child(col(&d)))
    };
    if let Some(te) = s.teste.as_ref().filter(|x| x.id == e.id) {
        c = c.child(painel_do_teste(te, t));
    }
    c.into_any_element()
}

fn painel_do_teste(te: &TesteVista, t: &Tema) -> AnyElement {
    let mut term = coluna(0.0)
        .flex_1()
        .min_w_0()
        .min_h(px(160.0))
        .bg(t.term_bg)
        .px(px(12.0))
        .py(px(10.0))
        .font_family(fonte::MONO)
        .text_size(px(12.0))
        .line_height(px(17.0))
        .id("terminal-de-prova")
        .role(Role::Log)
        .aria_label(tr("Trial terminal", "Terminal de prova"));
    for l in &te.linhas {
        term = term.child(
            div()
                .whitespace_nowrap()
                .text_color(if l.apagada { t.term_muted } else { t.term_fg })
                .child(SharedString::from(l.texto.clone())),
        );
    }
    coluna(0.0)
        .border_t_1()
        .border_color(t.border)
        .child(
            linha(8.0)
                .px(px(14.0))
                .h(px(32.0))
                .estilo(tipo::LABEL)
                .text_color(t.text)
                .child(tr("Test", "Teste"))
                .child(
                    div()
                        .estilo(tipo::CAPTION)
                        .peso(400.0)
                        .text_color(t.text_muted)
                        .child(tr(
                            "separate trial agent · does not go to the canvas or to History",
                            "agente de prova à parte · não vai ao canvas nem ao Histórico",
                        )),
                ),
        )
        .child(
            linha(0.0)
                .items_start()
                .child(
                    div()
                        .w(px(300.0))
                        .flex_none()
                        .p(px(12.0))
                        .child(PassosDoTeste::new(&te.passos)),
                )
                .child(
                    coluna(0.0).flex_1().min_w_0().child(term).child(
                        div()
                            .px(px(10.0))
                            .py(px(4.0))
                            .border_t_1()
                            .border_color(t.border)
                            .estilo(tipo::CAPTION)
                            .peso(400.0)
                            .text_color(t.text_muted)
                            .child(SharedString::from(if te.pasta.is_empty() {
                                tr("Trial terminal", "Terminal de prova").to_owned()
                            } else {
                                trf!(
                                    "Trial terminal · in {}",
                                    "Terminal de prova · em {}",
                                    te.pasta
                                )
                            })),
                    ),
                ),
        )
        .into_any_element()
}

fn abreviar_casa(p: &str) -> String {
    match std::env::var("HOME") {
        Ok(h) if !h.is_empty() && p.starts_with(&h) => format!("~{}", &p[h.len()..]),
        _ => p.to_owned(),
    }
}

fn copiar_caminho(a: &mut Argos, cx: &mut Context<Argos>) {
    let s = &a.estado.adaptadores;
    let Some(e) = escolhido(s) else {
        return;
    };
    let Some(estado) = s.pasta_estado.clone() else {
        return;
    };
    let p = arquivo_do_adaptador(e, &estado).display().to_string();
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(p));
    a.estado.adaptadores.copiado = true;
    cx.notify();
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(crate::tema::medidas::movimento::COPIADO)
            .await;
        let _ = this.update(cx, |a, cx| {
            a.estado.adaptadores.copiado = false;
            cx.notify();
        });
    })
    .detach();
}

/// `O`: abre o arquivo no editor do dono, na linha do erro quando há. O de fábrica abre a cópia de leitura.
pub fn abrir_arquivo(a: &mut Argos, cx: &mut Context<Argos>) {
    if a.estado.area != Area::Adaptadores {
        return;
    }
    let s = &a.estado.adaptadores;
    let (Some(e), Some(estado)) = (escolhido(s), s.pasta_estado.clone()) else {
        return;
    };
    let caminho = arquivo_do_adaptador(e, &estado);
    let linha = e.erro.as_ref().and_then(|x| x.linha);
    let fabrica = matches!(e.origem, Origem::Fabrica)
        .then(|| texto_de_fabrica(&e.id))
        .flatten();
    abrir_no_editor(caminho, linha, fabrica.map(str::to_owned), cx);
}

fn abrir_no_editor(
    caminho: PathBuf,
    linha: Option<usize>,
    conteudo: Option<String>,
    cx: &mut Context<Argos>,
) {
    cx.background_executor()
        .spawn(async move {
            if let Some(texto) = conteudo {
                if let Some(pai) = caminho.parent() {
                    let _ = std::fs::create_dir_all(pai);
                }
                let _ = std::fs::write(&caminho, texto);
            }
            let cmd = comando_do_editor(
                std::env::var("VISUAL").ok().as_deref(),
                std::env::var("EDITOR").ok().as_deref(),
                std::env::var("TERMINAL").ok().as_deref(),
                &caminho,
                linha,
            );
            if let Some((prog, args)) = cmd.split_first() {
                let _ = std::process::Command::new(prog)
                    .args(args)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn();
            }
        })
        .detach();
}

/// Duplicar: copia o escolhido (ou o id dado) para a pasta do dono com um id livre e abre o arquivo.
pub fn duplicar(a: &mut Argos, id: Option<String>, cx: &mut Context<Argos>) {
    let s = &a.estado.adaptadores;
    let (Some(r), Some(pasta)) = (s.registro.as_ref(), s.pasta.clone()) else {
        return;
    };
    let Some(id) = id.or_else(|| s.selecionado.clone()) else {
        return;
    };
    let Some(e) = r.entrada(&id) else {
        return;
    };
    let existentes = r.entradas().map(|e| e.id.clone()).collect();
    let novo = id_da_copia(&id, &existentes);
    let origem = match &e.origem {
        Origem::Fabrica => texto_de_fabrica(&id).map(|t| (t.to_owned(), None)),
        Origem::Usuario(p) => Some((String::new(), Some(p.clone()))),
    };
    let Some((texto, arquivo)) = origem else {
        return;
    };
    let destino = pasta.join(format!("{novo}.toml"));
    let id2 = id.clone();
    let novo2 = novo.clone();
    cx.spawn(async move |this, cx| {
        let d = destino.clone();
        let ok = cx
            .background_executor()
            .spawn(async move {
                let original = match arquivo {
                    Some(p) => std::fs::read_to_string(p).ok()?,
                    None => texto,
                };
                std::fs::create_dir_all(d.parent()?).ok()?;
                std::fs::write(&d, texto_da_copia(&original, &id2, &novo2)).ok()
            })
            .await;
        if ok.is_some() {
            let _ = this.update(cx, |a, cx| {
                a.estado.adaptadores.selecionado = Some(novo.clone());
                abrir_no_editor(destino.clone(), None, None, cx);
                cx.notify();
            });
        }
    })
    .detach();
}

/// `T`: testa o escolhido. O agente de prova sobe num terminal à parte; cada passo é conferido e o custo aparece
/// no fim.
pub fn testar(a: &mut Argos, cx: &mut Context<Argos>) {
    if a.estado.area != Area::Adaptadores {
        return;
    }
    let s = &mut a.estado.adaptadores;
    let Some(e) = escolhido(s) else {
        return;
    };
    if e.erro.is_some()
        || s.teste.as_ref().is_some_and(|x| x.rodando)
        || s.contexto.sem_programa.contains(&e.id)
    {
        return;
    }
    let prazo = e
        .adaptador
        .as_ref()
        .map(|x| x.iniciar.prazo_pronto_s)
        .unwrap_or(120);
    let id = e.id.clone();
    let rodada = s.teste.as_ref().map(|x| x.rodada + 1).unwrap_or(1);
    let mut passos = passos_iniciais(prazo);
    passos.passos[0].estado = EstadoDoPasso::Rodando {
        tempo: "0 s".into(),
    };
    s.teste = Some(TesteVista {
        id: id.clone(),
        passos,
        linhas: Vec::new(),
        pasta: String::new(),
        rodando: true,
        rodada,
        no_supervisor: None,
        inicio_ms: chrono::Utc::now().timestamp_millis(),
    });
    s.atualizar();
    crate::telas::ponte::testar_adaptador(a, &id, rodada, prazo, cx);
    cx.notify();
}

/// Para o teste em curso.
pub fn parar_teste(a: &mut Argos, cx: &mut Context<Argos>) -> bool {
    let s = &mut a.estado.adaptadores;
    let Some(te) = s.teste.as_mut().filter(|x| x.rodando) else {
        return false;
    };
    te.rodando = false;
    if let Some((teste, _)) = te.no_supervisor.clone() {
        a.fonte.enviar(crate::fonte::Comando::PararTeste { teste });
    }
    let s = &mut a.estado.adaptadores;
    let Some(te) = s.teste.as_mut() else {
        return false;
    };
    if let Some(i) = te.passos.passos.iter().position(|p| {
        matches!(
            p.estado,
            EstadoDoPasso::Rodando { .. } | EstadoDoPasso::AEspera
        )
    }) {
        te.passos
            .marcar_falha(i, tr("Stopped by you", "Parado por você"), vec![]);
    }
    te.passos.resultado = Some(ResultadoDoTeste::Falhou {
        titulo: tr("Stopped", "Parado").into(),
        medida: tr("nothing was saved", "nada foi gravado").into(),
    });
    s.atualizar();
    cx.notify();
    true
}

/// `Esc`: com teste rodando, para o teste; senão, com o filtro aberto, limpa; senão volta ao canvas.
pub fn esc(a: &mut Argos, cx: &mut Context<Argos>) -> bool {
    if parar_teste(a, cx) {
        return true;
    }
    let s = &mut a.estado.adaptadores;
    if !s.filtro.is_empty() {
        s.filtro.clear();
        s.entrada_do_filtro = None;
        s.atualizar();
        cx.notify();
        return true;
    }
    false
}

/// `↑ ↓` na lista.
pub fn mover(a: &mut Argos, passo: i32, cx: &mut Context<Argos>) {
    a.estado.adaptadores.mover(passo);
    cx.notify();
}

/// Entrou digitando: o filtro ganha o teclado.
pub fn comecar_filtro(a: &mut Argos, window: &mut Window, cx: &mut Context<Argos>) {
    focar_filtro(a, window, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolhe_o_primeiro_e_anda_pela_lista() {
        let mut s = EstadoDosAdaptadores {
            registro: Some(Registro::de_fabrica()),
            ..Default::default()
        };
        s.atualizar();
        let primeiro = s.selecionado.clone().unwrap();
        s.mover(1);
        assert_ne!(s.selecionado.as_ref(), Some(&primeiro));
        s.mover(-1);
        assert_eq!(s.selecionado.as_ref(), Some(&primeiro));
        s.filtro = "shell".into();
        s.atualizar();
        assert_eq!(
            s.selecionado.as_deref(),
            Some(&*primeiro),
            "o escolhido fica mesmo fora do filtro"
        );
    }
}
