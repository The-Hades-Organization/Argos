//! Galeria: `argos-app --galeria [componente]` mostra cada componente em todos os estados, com dados
//! fictícios. `Ctrl+Shift+T` troca o tema; `--tema escuro|claro|sistema` escolhe o de partida.

pub mod dados;

use gpui::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyContext, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::InputState;
use hades_ui::IconName;

use crate::acoes::{self, AlternarTema};
use crate::componentes::comum::{ComEstilo, Contador, Tecla, coluna, linha};
use crate::componentes::decisao::{EstadoDaOpcao, OpcaoNumerada};
use crate::componentes::estado_do_agente::IndicadorDeEstado;
use crate::componentes::lista_de_adaptadores::ItemDaLista;
use crate::componentes::*;
use crate::modelo::*;
use crate::tema::{self, Tema, fonte, tema, tipo};

/// Os componentes, na ordem do design system.
pub const COMPONENTES: [&str; 21] = [
    "EstadoDoAgente",
    "Chip",
    "Botao",
    "Campo",
    "NoDeAgente",
    "Decisao",
    "ColunaDoCoordenador",
    "BarraDeEstado",
    "Trilho",
    "Faixa",
    "Vazio",
    "LinhaDaSessao",
    "PainelDeDetalhes",
    "ListaDeComandos",
    "ListaDeAdaptadores",
    "SecaoDoContrato",
    "PassosDoTeste",
    "PlantaDoSquad",
    "PaletaDeSquads",
    "FaixaDoSquad",
    "BalaoDeTarefa",
];

fn normalizar(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ã' | 'á' | 'â' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'õ' | 'ô' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Componentes a mostrar. Sem filtro, todos; com filtro, o de mesmo nome (sem caixa, acento, `-` nem `_`).
pub fn escolher(filtro: Option<&str>) -> Result<Vec<&'static str>, String> {
    match filtro {
        None => Ok(COMPONENTES.to_vec()),
        Some(f) => {
            let n = normalizar(f);
            COMPONENTES
                .iter()
                .find(|c| normalizar(c) == n)
                .map(|c| vec![*c])
                .ok_or_else(|| {
                    format!(
                        "Não conheço o componente \"{f}\". Os que existem: {}.",
                        COMPONENTES.join(", ")
                    )
                })
        }
    }
}

/// Entradas de texto dos exemplos, criadas uma vez.
struct Campos {
    resposta: Vec<Entity<InputState>>,
    pedido: Vec<Entity<CampoDePrompt>>,
    prompt_no: Vec<Entity<CampoDePrompt>>,
}

pub struct Galeria {
    componentes: Vec<&'static str>,
    rolagem: gpui::ScrollHandle,
    campos: Campos,
    foco: FocusHandle,
}

impl Galeria {
    /// `rolar` abre já rolada (em px), para capturar as páginas de baixo.
    pub fn new(
        componentes: Vec<&'static str>,
        rolar: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let rolagem = gpui::ScrollHandle::new();
        rolagem.set_offset(gpui::point(px(0.0), px(-rolar)));
        let resposta = (0..5)
            .map(|i| {
                cx.new(|cx| {
                    let mut s = InputState::new(window, cx).placeholder("Ou responda com texto");
                    if i == 3 {
                        s.set_value("No passo 3, mantenha os nomes", window, cx);
                    }
                    s
                })
            })
            .collect();
        let pedido = (0..5)
            .map(|i| {
                cx.new(|cx| {
                    let mut c = CampoDePrompt::new(
                        "Peça ao time: recrutar, enquadrar, dispensar",
                        4,
                        window,
                        cx,
                    );
                    if i == 3 {
                        c.definir_texto("Recrute três revisores para a PR #1", window, cx);
                    }
                    if i == 4 {
                        c.definir_desativado(true, cx);
                    }
                    c
                })
            })
            .collect();
        let textos = [
            "",
            "Siga com o passo 1",
            "Siga com o passo 1. Abra a PR em draft com o campo ts_ms ao lado de ts, os testes de concorrência rodando nos dois campos e a migração com rollback. Depois, avise na decisão.",
        ];
        let prompt_no = textos
            .iter()
            .map(|t| {
                cx.new(|cx| {
                    let mut c = CampoDePrompt::new("Mande um prompt a migra-db", 4, window, cx);
                    if !t.is_empty() {
                        c.definir_texto(t, window, cx);
                    }
                    c
                })
            })
            .collect();
        let foco = cx.focus_handle();
        window.focus(&foco, cx);
        Self {
            componentes,
            rolagem,
            campos: Campos {
                resposta,
                pedido,
                prompt_no,
            },
            foco,
        }
    }
}

impl Focusable for Galeria {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.foco.clone()
    }
}

/// Um caso rotulado ("Normal", "Hover"...).
fn caso(id: impl Into<SharedString>, rotulo: &str, t: &Tema, el: impl IntoElement) -> AnyElement {
    coluna(8.0)
        .id(ElementId::Name(id.into()))
        .flex_none()
        .items_start()
        .child(
            div()
                .estilo(tipo::CAPTION)
                .peso(600.0)
                .text_color(t.text_muted)
                .child(SharedString::from(rotulo.to_owned())),
        )
        .child(el)
        .into_any_element()
}

fn subtitulo(s: &str, t: &Tema) -> AnyElement {
    div()
        .mt(px(12.0))
        .estilo(tipo::PANEL_TITLE)
        .peso(400.0)
        .text_color(t.text)
        .child(SharedString::from(s.to_owned()))
        .into_any_element()
}

fn grade() -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap_x(px(22.0))
        .gap_y(px(20.0))
}

/// Tabela com rótulo de linha à esquerda e colunas de estado.
fn tabela(
    colunas: &[&str],
    linhas: Vec<(&str, Vec<AnyElement>)>,
    largura: f32,
    t: &Tema,
) -> AnyElement {
    let mut c = coluna(14.0);
    let mut cab = linha(0.0).child(div().w(px(134.0)));
    for k in colunas {
        cab = cab.child(
            div()
                .w(px(largura))
                .estilo(tipo::CAPTION)
                .peso(600.0)
                .text_color(t.text_muted)
                .child(SharedString::from((*k).to_owned())),
        );
    }
    c = c.child(cab);
    for (rotulo, celulas) in linhas {
        let mut l = linha(0.0).child(
            div()
                .w(px(134.0))
                .estilo(tipo::LABEL)
                .text_color(t.text)
                .child(SharedString::from(rotulo.to_owned())),
        );
        for el in celulas {
            l = l.child(div().w(px(largura)).flex().items_center().child(el));
        }
        c = c.child(l);
    }
    c.into_any_element()
}

impl Galeria {
    fn estado_do_agente(&self, t: &Tema) -> AnyElement {
        let linhas = [
            (
                "Iniciando",
                EstadoDoAgente::new(Estado::Iniciando),
                "Anel tracejado",
                "agent-starting",
            ),
            (
                "Trabalhando",
                EstadoDoAgente::new(Estado::Trabalhando).com("12s"),
                "Ponto cheio",
                "agent-working",
            ),
            (
                "Ocioso",
                EstadoDoAgente::new(Estado::Ocioso).com("4 min"),
                "Ponto vazado",
                "agent-idle",
            ),
            (
                "Esperando você",
                EstadoDoAgente::new(Estado::EsperandoVoce).com("permissão"),
                "Ponto cheio com halo, pulso",
                "agent-waiting",
            ),
            (
                "Erro",
                EstadoDoAgente::new(Estado::Erro).com("saiu com código 1"),
                "Triângulo",
                "agent-error",
            ),
            (
                "Encerrado",
                EstadoDoAgente::new(Estado::Encerrado),
                "Ponto apagado",
                "agent-ended",
            ),
            (
                "Inferido",
                EstadoDoAgente::new(Estado::Trabalhando)
                    .com("40s")
                    .inferido(),
                "Mesma forma + sufixo",
                "Estado vindo só da tela",
            ),
        ];
        tabela(
            &["Indicador", "Forma", "Token"],
            linhas
                .into_iter()
                .enumerate()
                .map(|(i, (r, e, forma, token))| {
                    (
                        r,
                        vec![
                            IndicadorDeEstado::new(("ind", i), &e).into_any_element(),
                            div().estilo(tipo::BODY).child(forma).into_any_element(),
                            div()
                                .font_family(if i == 6 { fonte::SANS } else { fonte::MONO })
                                .text_size(px(13.0))
                                .child(token)
                                .into_any_element(),
                        ],
                    )
                })
                .collect(),
            178.0,
            t,
        )
    }

    fn chip(&self, t: &Tema) -> AnyElement {
        let frase = linha(4.0)
            .estilo(tipo::BODY)
            .child("Roda os testes do crate")
            .child(Chip::id("argos-core"))
            .child("na worktree")
            .child(Chip::id("proposta"))
            .child(".");
        tabela(
            &["Normal", "Foco (clicável)", "Em uso"],
            vec![
                (
                    "Identificador",
                    vec![
                        Chip::id("argos-core").into_any_element(),
                        Chip::id("argos-core")
                            .ao_clicar("chip-foco", |_, _, _| {})
                            .foco(true)
                            .into_any_element(),
                        frase.into_any_element(),
                    ],
                ),
                (
                    "Tipo de agente",
                    vec![
                        Chip::tipo("claude-code").into_any_element(),
                        Chip::tipo("codex")
                            .ao_clicar("chip-tipo-foco", |_, _, _| {})
                            .foco(true)
                            .into_any_element(),
                        linha(4.0)
                            .child(Chip::tipo("gemini-cli"))
                            .child(Chip::tipo("opencode"))
                            .child(Chip::tipo("agy"))
                            .into_any_element(),
                    ],
                ),
                (
                    "Contador",
                    vec![
                        Contador::new(3).into_any_element(),
                        div()
                            .w(px(22.0))
                            .rounded_full()
                            .shadow(t.anel_de_foco())
                            .child(Contador::new(3))
                            .into_any_element(),
                        linha(8.0)
                            .child(crate::componentes::coluna_do_coordenador::titulo_de_secao(
                                "Decisões",
                                t,
                            ))
                            .child(Contador::new(3))
                            .into_any_element(),
                    ],
                ),
            ],
            100.0,
            t,
        )
    }

    fn botao(&self, t: &Tema) -> AnyElement {
        let estados = [
            Forcado::Nenhum,
            Forcado::Hover,
            Forcado::Pressionado,
            Forcado::Foco,
        ];
        let linha_de = |nome: &'static str,
                        base: &dyn Fn(usize) -> Botao|
         -> (&'static str, Vec<AnyElement>) {
            let mut v: Vec<AnyElement> = estados
                .iter()
                .enumerate()
                .map(|(i, f)| base(i).forcado(*f).into_any_element())
                .collect();
            v.push(base(4).desativado("Exemplo desativado").into_any_element());
            v.push(
                base(5)
                    .carregando(true)
                    .largura_minima(150.0)
                    .into_any_element(),
            );
            (nome, v)
        };
        tabela(
            &[
                "Normal",
                "Hover",
                "Pressionado",
                "Foco (teclado)",
                "Desativado",
                "Carregando",
            ],
            vec![
                linha_de("Primária", &|i| {
                    Botao::new(("b-p", i), "Aprovar plano")
                        .primaria()
                        .tecla("1")
                }),
                linha_de("Secundária", &|i| Botao::new(("b-s", i), "Pedir mudança")),
                linha_de("Fantasma", &|i| {
                    Botao::new(("b-f", i), "Cancelar").fantasma()
                }),
                linha_de("Ícone", &|i| {
                    Botao::icone(("b-i", i), IconName::Maximize, "Desdobrar")
                }),
            ],
            136.0,
            t,
        )
    }

    fn campo(&self, t: &Tema) -> AnyElement {
        let forcados = [
            Forcado::Nenhum,
            Forcado::Hover,
            Forcado::Foco,
            Forcado::Nenhum,
            Forcado::Nenhum,
        ];
        let resposta = self
            .campos
            .resposta
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut c = Campo::new(Entrada::Linha(e.clone()), "Responder com texto")
                    .icone(IconName::CornerDownLeft)
                    .forcado(forcados[i]);
                if i == 4 {
                    c = c.desativado("Coordenador com erro");
                }
                div().w(px(200.0)).child(c).into_any_element()
            })
            .collect();
        let pedido = self
            .campos
            .pedido
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let mut c = Campo::new(Entrada::Prompt(e.clone()), "Peça ao time")
                    .icone(IconName::MessagesSquare)
                    .forcado(forcados[i]);
                if i == 4 {
                    c = c.desativado("Coordenador com erro");
                }
                div().w(px(200.0)).child(c).into_any_element()
            })
            .collect();
        let erro = Campo::new(
            Entrada::Linha(self.campos.resposta[0].clone()),
            "Responder com texto",
        )
        .icone(IconName::CornerDownLeft)
        .erro("Mande ao menos uma palavra.");
        coluna(18.0)
            .child(tabela(
                &[
                    "Vazio",
                    "Hover",
                    "Foco (teclado)",
                    "Preenchido",
                    "Desativado",
                ],
                vec![("Resposta", resposta), ("Pedido ao time", pedido)],
                214.0,
                t,
            ))
            .child(caso(
                "campo-erro",
                "Erro",
                t,
                div().w(px(280.0)).child(erro),
            ))
            .child(
                div()
                    .estilo(tipo::SMALL)
                    .text_color(t.text_muted)
                    .child("Pedido ao time: Enter quebra linha, Ctrl+Enter envia, Esc fecha."),
            )
            .into_any_element()
    }

    fn no_de_agente(&self, t: &Tema) -> AnyElement {
        let mut g = grade();
        for (i, (r, vm)) in dados::nos_por_estado().into_iter().enumerate() {
            g = g.child(caso(
                format!("no-{i}"),
                r,
                t,
                NoDeAgente::new(&vm).tamanho(290.0, 150.0),
            ));
        }
        let l = dados::lock_ttl();
        g = g
            .child(caso(
                "no-sel",
                "Selecionado",
                t,
                NoDeAgente::new(&l).tamanho(290.0, 150.0).selecionado(true),
            ))
            .child(caso(
                "no-hover",
                "Hover",
                t,
                NoDeAgente::new(&l)
                    .tamanho(290.0, 150.0)
                    .forcado(Forcado::Hover),
            ))
            .child(caso(
                "no-foco",
                "Foco (teclado)",
                t,
                NoDeAgente::new(&l)
                    .tamanho(290.0, 150.0)
                    .forcado(Forcado::Foco),
            ));
        let estados = dados::nos_por_estado();
        for (i, k) in [1usize, 3, 4].iter().enumerate() {
            let rot = [
                "Zoom distante",
                "Zoom distante · esperando",
                "Zoom distante · erro",
            ][i];
            g = g.child(caso(
                format!("zoom-{i}"),
                rot,
                t,
                NoDeAgente::new(&estados[*k].1).zoom_afastado(true),
            ));
        }
        let mut ctx = grade();
        for (i, (r, vm)) in [
            (
                "Normal · 38%",
                dados::com_contexto("c1", Contexto::Usado(38), Some(0.42), Some("sonnet · alto")),
            ),
            (
                "Quase cheio · 90% ou mais",
                dados::com_contexto("c2", Contexto::Usado(93), Some(2.10), Some("sonnet · alto")),
            ),
            (
                "Não informado",
                dados::com_contexto("c3", Contexto::NaoInformado, None, None),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            ctx = ctx.child(caso(
                format!("ctx-{i}"),
                r,
                t,
                NoDeAgente::new(&vm).tamanho(360.0, 150.0),
            ));
        }
        let mut novas = grade();
        for (i, (r, f)) in [
            ("Normal", Forcado::Nenhum),
            ("Hover", Forcado::Hover),
            ("Foco (teclado)", Forcado::Foco),
        ]
        .into_iter()
        .enumerate()
        {
            let vm = dados::com_linhas_novas(&format!("novas-{i}"));
            novas = novas.child(caso(
                format!("novas-{i}"),
                r,
                t,
                NoDeAgente::new(&vm)
                    .tamanho(360.0, 150.0)
                    .linhas_novas_forcado(f),
            ));
        }
        let mut prompt = grade();
        for (i, r) in ["Vazio", "Escrevendo", "Quatro linhas (rola dentro)"]
            .into_iter()
            .enumerate()
        {
            let vm = dados::migra_db(&format!("migra-{i}"));
            let campo = div()
                .py(px(4.0))
                .border_1()
                .border_color(t.focus)
                .bg(t.fill_1)
                .child(self.campos.prompt_no[i].clone());
            prompt = prompt.child(caso(
                format!("prompt-{i}"),
                r,
                t,
                NoDeAgente::new(&vm)
                    .tamanho(360.0, if i == 2 { 230.0 } else { 180.0 })
                    .selecionado(true)
                    .rodape(RodapeDoNo::Prompt(campo.into_any_element())),
            ));
        }
        let teclado = caso(
            "teclado",
            "Foco no terminal",
            t,
            NoDeAgente::new(&dados::no_com_teclado())
                .tamanho(360.0, 150.0)
                .rodape(RodapeDoNo::TecladoNoTerminal),
        );
        let mut sem = grade();
        for (i, (r, vm)) in dados::desatualizados().into_iter().enumerate() {
            sem = sem.child(caso(
                format!("sem-{i}"),
                r,
                t,
                NoDeAgente::new(&vm).tamanho(360.0, 150.0),
            ));
        }
        coluna(16.0)
            .child(g)
            .child(subtitulo("Barra de contexto", t))
            .child(ctx)
            .child(subtitulo("Linhas novas", t))
            .child(novas)
            .child(subtitulo("Campo de prompt", t))
            .child(prompt)
            .child(subtitulo("Teclado no terminal", t))
            .child(teclado)
            .child(subtitulo("Sem o supervisor", t))
            .child(sem)
            .into_any_element()
    }

    fn decisao(&self, t: &Tema) -> AnyElement {
        let w = |el: AnyElement, l: f32| div().w(px(l)).child(el).into_any_element();
        let g = grade()
            .child(caso(
                "dec-perg",
                "Pergunta · em foco, com recomendada",
                t,
                w(
                    Decisao::new(&dados::pergunta())
                        .em_foco(true)
                        .into_any_element(),
                    340.0,
                ),
            ))
            .child(caso(
                "dec-perm",
                "Permissão",
                t,
                w(
                    Decisao::new(&dados::permissao(
                        "proposta",
                        "claude-code",
                        "Argos",
                        "cargo test -p argos-core",
                    ))
                    .into_any_element(),
                    340.0,
                ),
            ))
            .child(caso(
                "dec-plano",
                "Plano com desvio",
                t,
                w(Decisao::new(&dados::plano()).into_any_element(), 340.0),
            ))
            .child(caso(
                "dec-prop",
                "Proposta do coordenador",
                t,
                w(Decisao::new(&dados::proposta()).into_any_element(), 340.0),
            ))
            .child(caso(
                "dec-aten",
                "Precisa de atenção (agente com erro)",
                t,
                w(Decisao::new(&dados::atencao()).into_any_element(), 340.0),
            ))
            .child(caso(
                "dec-inf",
                "Estado inferido: abrir o terminal antes",
                t,
                w(Decisao::new(&dados::inferida()).into_any_element(), 340.0),
            ))
            .child(caso(
                "dec-resp",
                "Respondendo",
                t,
                w(
                    Decisao::new(&dados::permissao(
                        "autor",
                        "claude-code",
                        "Hades-Core",
                        "cargo build",
                    ))
                    .respondendo(Some(0))
                    .into_any_element(),
                    340.0,
                ),
            ));
        let op = Opcao::new("Milissegundos").descricao("Com migração.");
        let mut ops = grade();
        for (i, (r, f, e, rec)) in [
            ("Normal", Forcado::Nenhum, EstadoDaOpcao::Normal, true),
            ("Hover", Forcado::Hover, EstadoDaOpcao::Normal, false),
            (
                "Pressionado",
                Forcado::Pressionado,
                EstadoDaOpcao::Normal,
                false,
            ),
            (
                "Foco (teclado)",
                Forcado::Foco,
                EstadoDaOpcao::Normal,
                false,
            ),
            (
                "Escolhida",
                Forcado::Nenhum,
                EstadoDaOpcao::Escolhida,
                false,
            ),
            (
                "Desativada",
                Forcado::Nenhum,
                EstadoDaOpcao::Desativada,
                false,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let o = Opcao {
                recomendada: rec,
                ..op.clone()
            };
            ops = ops.child(caso(
                format!("op-{i}"),
                r,
                t,
                div()
                    .w(px(250.0))
                    .child(OpcaoNumerada::new(("op", i), 1, &o).forcado(f).estado(e)),
            ));
        }
        let autor = dados::permissao(
            "autor",
            "claude-code",
            "Hades-Core",
            "cargo test -p hades-core concorrencia",
        );
        let pe = coluna(16.0)
            .child(caso(
                "pe-aberta",
                "Aberta: Recolher na cabeça, depois da idade",
                t,
                w(
                    Decisao::new(&autor).no_pe_do_foco().into_any_element(),
                    620.0,
                ),
            ))
            .child(caso(
                "pe-rec",
                "Recolhida: a cabeça com o resumo numa linha",
                t,
                w(
                    Decisao::new(&autor)
                        .no_pe_do_foco()
                        .recolhida(true)
                        .into_any_element(),
                    620.0,
                ),
            ))
            .child(caso(
                "pe-hover",
                "Recolhida, Expandir · hover",
                t,
                w(
                    Decisao::new(&autor)
                        .no_pe_do_foco()
                        .recolhida(true)
                        .forcado_recolher(Forcado::Hover)
                        .into_any_element(),
                    620.0,
                ),
            ))
            .child(caso(
                "pe-foco",
                "Recolhida, Expandir · foco (teclado)",
                t,
                w(
                    Decisao::new(&autor)
                        .no_pe_do_foco()
                        .recolhida(true)
                        .forcado_recolher(Forcado::Foco)
                        .into_any_element(),
                    620.0,
                ),
            ));
        coluna(16.0)
            .child(g)
            .child(subtitulo("Opção", t))
            .child(ops)
            .child(subtitulo(
                "Pendência no pé do foco: recolher e expandir (M)",
                t,
            ))
            .child(pe)
            .into_any_element()
    }

    fn coluna_do_coordenador(&self, t: &Tema) -> AnyElement {
        let alto = |el: ColunaDoCoordenador| div().h(px(640.0)).child(el).into_any_element();
        grade()
            .child(caso(
                "col-dec",
                "Com decisões",
                t,
                alto(ColunaDoCoordenador::new(&dados::coluna_com_decisoes())),
            ))
            .child(caso(
                "col-vazia",
                "Vazia",
                t,
                alto(ColunaDoCoordenador::new(&dados::coluna_vazia())),
            ))
            .child(caso(
                "col-erro",
                "Coordenador com erro",
                t,
                alto(ColunaDoCoordenador::new(&dados::coluna_com_erro())),
            ))
            .into_any_element()
    }

    fn barra_de_estado(&self, _t: &Tema) -> AnyElement {
        let mut c = coluna(10.0);
        for (i, (r, vm)) in dados::barras().into_iter().enumerate() {
            c = c.child(
                linha(0.0)
                    .id(("barra", i))
                    .child(div().w(px(134.0)).estilo(tipo::LABEL).child(r))
                    .child(div().w(px(820.0)).child(BarraDeEstado::new(&vm))),
            );
        }
        c.into_any_element()
    }

    fn trilho(&self, t: &Tema) -> AnyElement {
        let legenda = |s: &'static str| {
            div()
                .h(px(28.0))
                .flex()
                .items_center()
                .estilo(tipo::SMALL)
                .text_color(t.text_muted)
                .child(s)
        };
        linha(14.0)
            .items_start()
            .child(
                div().h(px(420.0)).child(
                    Trilho::new(Destino::Canvas, 3)
                        .forcado(Destino::Squads, Forcado::Hover)
                        .forcado(Destino::Historico, Forcado::Foco),
                ),
            )
            .child(
                coluna(12.0)
                    .pt(px(52.0))
                    .child(legenda("Canvas · selecionado, com 3 esperando você"))
                    .child(legenda("Squads · hover"))
                    .child(legenda("Histórico · foco (teclado)"))
                    .child(legenda("Adaptadores · normal"))
                    .child(div().h(px(130.0)))
                    .child(legenda("Configuração · normal")),
            )
            .into_any_element()
    }

    fn faixa(&self, t: &Tema) -> AnyElement {
        let mut g = grade();
        for (i, (r, vm)) in dados::faixas().into_iter().enumerate() {
            let l = if i == 4 { 420.0 } else { 620.0 };
            g = g.child(caso(
                format!("faixa-{i}"),
                r,
                t,
                div().w(px(l)).child(Faixa::new(("faixa", i), &vm)),
            ));
        }
        g.into_any_element()
    }

    fn vazio(&self, t: &Tema) -> AnyElement {
        let mut g = grade();
        for (i, (r, vm, _)) in dados::vazios().into_iter().enumerate() {
            let el = Vazio::new(("vazio", i), &vm);
            let el = if i == 0 {
                div().w(px(244.0)).child(el).into_any_element()
            } else {
                el.into_any_element()
            };
            g = g.child(caso(format!("vazio-{i}"), r, t, el));
        }
        g.into_any_element()
    }

    fn linha_da_sessao(&self, t: &Tema) -> AnyElement {
        let vm = dados::sessao();
        let larga = |el: LinhaDaSessao| {
            div()
                .w(px(1040.0))
                .border_1()
                .border_color(t.border)
                .child(el)
                .into_any_element()
        };
        let curta = |el: LinhaDaSessao| {
            div()
                .w(px(640.0))
                .border_1()
                .border_color(t.border)
                .child(el)
                .into_any_element()
        };
        let mut cheio = vm.clone();
        cheio.contexto = Some(Contexto::Usado(93));
        let shell = LinhaDaSessaoVm {
            diretorio: Some("~/projetos/hades-core".into()),
            ..Default::default()
        };
        let mut sem_squad = vm.clone();
        sem_squad.squad = None;
        let mut longo = vm.clone();
        longo.custo_usd = Some(1284.07);
        longo.diretorio = Some("~/.herdr/worktrees/Hades-Core/revisao-da-concorrencia-do-diario-v2-com-migracao-para-milissegundos".into());
        let mut botoes = grade();
        for (i, (r, rec, cheio, f)) in [
            ("Expandida (padrão)", false, None, Forcado::Nenhum),
            ("Recolhida", true, None, Forcado::Nenhum),
            (
                "Recolhida com contexto de 90% ou mais",
                true,
                Some(93u8),
                Forcado::Nenhum,
            ),
            ("Hover", false, None, Forcado::Hover),
            ("Foco (teclado)", false, None, Forcado::Foco),
            ("Pressionado", true, None, Forcado::Pressionado),
        ]
        .into_iter()
        .enumerate()
        {
            botoes = botoes.child(caso(
                format!("sessao-b-{i}"),
                r,
                t,
                botao_da_sessao(rec, cheio, f).vao_do_foco(t.canvas),
            ));
        }
        coluna(14.0)
            .child(subtitulo("Largura", t))
            .child(caso(
                "ls-0",
                "Normal: modelo, custo, contexto, branch, diretório e squad",
                t,
                larga(LinhaDaSessao::new(&vm)),
            ))
            .child(caso(
                "ls-1",
                "Janela estreita (área do foco abaixo de 900 px)",
                t,
                curta(LinhaDaSessao::new(&vm).forma(FormaDaLinha::Curta)),
            ))
            .child(caso(
                "ls-2",
                "Janela estreita com Detalhes aberto (I)",
                t,
                curta(
                    LinhaDaSessao::new(&vm)
                        .forma(FormaDaLinha::Curta)
                        .detalhes_abertos(true),
                ),
            ))
            .child(subtitulo("Dados", t))
            .child(caso(
                "ls-3",
                "Contexto de 90% ou mais",
                t,
                larga(LinhaDaSessao::new(&cheio)),
            ))
            .child(caso(
                "ls-4",
                "Campo faltando: shell sem modelo, custo, contexto, branch nem squad",
                t,
                larga(LinhaDaSessao::new(&shell)),
            ))
            .child(caso(
                "ls-5",
                "Agente fora de squad: o botão some e o diretório leva o espaço",
                t,
                larga(LinhaDaSessao::new(&sem_squad)),
            ))
            .child(caso(
                "ls-6",
                "Diretório longo e custo de quatro dígitos: o caminho corta no começo",
                t,
                larga(LinhaDaSessao::new(&longo)),
            ))
            .child(subtitulo("Ações", t))
            .child(caso(
                "ls-7",
                "Copiar · hover",
                t,
                larga(LinhaDaSessao::new(&vm).forcado("copiar", Forcado::Hover)),
            ))
            .child(caso(
                "ls-8",
                "Copiar · foco (teclado)",
                t,
                larga(LinhaDaSessao::new(&vm).forcado("copiar", Forcado::Foco)),
            ))
            .child(caso(
                "ls-9",
                "Copiado (volta a Copiar em 2 s)",
                t,
                larga(LinhaDaSessao::new(&vm).copiado(true)),
            ))
            .child(caso(
                "ls-10",
                "Squad · foco (teclado): abre o brief",
                t,
                larga(LinhaDaSessao::new(&vm).forcado("squad", Forcado::Foco)),
            ))
            .child(caso(
                "ls-11",
                "Detalhes · foco (teclado)",
                t,
                curta(
                    LinhaDaSessao::new(&vm)
                        .forma(FormaDaLinha::Curta)
                        .forcado("detalhes", Forcado::Foco),
                ),
            ))
            .child(subtitulo(
                "Recolher (L): o botão mora no cabeçalho do foco",
                t,
            ))
            .child(botoes)
            .into_any_element()
    }

    fn painel_de_detalhes(&self, t: &Tema) -> AnyElement {
        let vm = dados::detalhes();
        let faltando = DetalhesVm {
            diretorio: Some("~/projetos/hades-core".into()),
            iniciado: Some("14h31 · há 9 min".into()),
            ..Default::default()
        };
        let longo = DetalhesVm {
            diretorio: Some("~/.herdr/worktrees/Hades-Core/revisao-da-concorrencia-do-diario-v2-com-migracao-para-milissegundos/crates/core".into()),
            branch: Some("feat/diario-v2-ts-em-milissegundos-com-migracao-do-v1".into()),
            ..vm.clone()
        };
        grade()
            .child(caso(
                "pd-0",
                "Normal: as cinco linhas",
                t,
                PainelDeDetalhes::new(&vm),
            ))
            .child(caso(
                "pd-1",
                "Campo faltando: shell, só diretório e início",
                t,
                PainelDeDetalhes::new(&faltando),
            ))
            .child(caso(
                "pd-2",
                "Texto longo: caminho e branch quebram dentro da coluna",
                t,
                PainelDeDetalhes::new(&longo),
            ))
            .child(caso(
                "pd-3",
                "Copiar · hover",
                t,
                PainelDeDetalhes::new(&vm).forcado_copiar(Forcado::Hover),
            ))
            .child(caso(
                "pd-4",
                "Copiar · foco (teclado)",
                t,
                PainelDeDetalhes::new(&vm).forcado_copiar(Forcado::Foco),
            ))
            .child(caso(
                "pd-5",
                "Copiado (volta a Copiar em 2 s)",
                t,
                PainelDeDetalhes::new(&vm).copiado(true),
            ))
            .into_any_element()
    }

    fn lista_de_comandos(&self, t: &Tema) -> AnyElement {
        let mut g = grade();
        for (i, (r, vm)) in dados::listas_de_comandos().into_iter().enumerate() {
            g = g.child(caso(format!("lc-{i}"), r, t, ListaDeComandos::new(&vm)));
        }
        let hover = ListaDeComandosVm::para_texto(
            "claude-code",
            dados::comandos(),
            Some(".claude/commands".into()),
            "/",
        );
        g.child(caso(
            "lc-hover",
            "Hover (mais fraco que o selecionado)",
            t,
            ListaDeComandos::new(&hover).hover(1),
        ))
        .into_any_element()
    }

    fn lista_de_adaptadores(&self, t: &Tema) -> AnyElement {
        let base = dados::adaptador("Codex", "codex", 1, EstadoDoAdaptador::Pronto);
        let claude = dados::adaptador("Claude Code", "claude-code", 3, EstadoDoAdaptador::Pronto);
        let aider = dados::adaptador("aider", "aider", 0, EstadoDoAdaptador::NaoCarrega);
        let caixa = |el: ItemDaLista| {
            div()
                .w(px(280.0))
                .p(px(4.0))
                .bg(t.surface)
                .border_1()
                .border_color(t.border)
                .child(el)
                .into_any_element()
        };
        let g = grade()
            .child(caso("la-0", "Normal", t, caixa(ItemDaLista::new(&base))))
            .child(caso(
                "la-1",
                "Hover",
                t,
                caixa(ItemDaLista::new(&base).forcado(Forcado::Hover)),
            ))
            .child(caso(
                "la-2",
                "Selecionado",
                t,
                caixa(ItemDaLista::new(&claude).selecionado(true)),
            ))
            .child(caso(
                "la-3",
                "Foco por teclado",
                t,
                caixa(ItemDaLista::new(&base).forcado(Forcado::Foco)),
            ))
            .child(caso(
                "la-4",
                "Não carrega",
                t,
                caixa(ItemDaLista::new(&aider)),
            ))
            .child(caso(
                "la-5",
                "Não carrega, selecionado",
                t,
                caixa(ItemDaLista::new(&aider).selecionado(true)),
            ));
        let mut estados = grade();
        for (i, (r, it)) in dados::itens_de_adaptador().into_iter().enumerate() {
            estados = estados.child(caso(format!("lae-{i}"), r, t, caixa(ItemDaLista::new(&it))));
        }
        let filtro = filtrar_adaptadores(&dados::grupos_de_adaptadores()[0].itens, "cod");
        let mut f = coluna(0.0)
            .w(px(280.0))
            .p(px(4.0))
            .bg(t.surface)
            .border_1()
            .border_color(t.border);
        for it in &filtro {
            f = f.child(ItemDaLista::new(it));
        }
        estados = estados.child(caso("lae-filtro", "Filtro \"cod\"", t, f));
        let grupos = dados::grupos_de_adaptadores();
        let estreita = vec![GrupoDeAdaptadores {
            titulo: "De fábrica".into(),
            itens: vec![grupos[0].itens[0].clone(), grupos[0].itens[2].clone()],
        }];
        let seus_vazio = vec![GrupoDeAdaptadores {
            titulo: "Seus".into(),
            itens: Vec::new(),
        }];
        let listas = grade()
            .child(caso(
                "lal-0",
                "Janela estreita: nome e estado",
                t,
                ListaDeAdaptadores::new(&estreita)
                    .estreito(true)
                    .selecionado("claude-code"),
            ))
            .child(caso(
                "lal-1",
                "Grupo Seus vazio",
                t,
                ListaDeAdaptadores::new(&seus_vazio),
            ))
            .child(caso(
                "lal-2",
                "Lista inteira",
                t,
                div()
                    .h(px(520.0))
                    .child(ListaDeAdaptadores::new(&grupos).selecionado("claude-code")),
            ));
        coluna(16.0)
            .child(subtitulo("Item: estados de interação", t))
            .child(g)
            .child(subtitulo("Item: estado do adaptador", t))
            .child(estados)
            .child(subtitulo("Grupos, vazio e janela estreita", t))
            .child(listas)
            .into_any_element()
    }

    fn secao_do_contrato(&self, t: &Tema) -> AnyElement {
        let mut g = grade();
        for (i, (r, vm)) in dados::secoes_do_contrato().into_iter().enumerate() {
            g = g.child(caso(
                format!("sc-{i}"),
                r,
                t,
                div().w(px(520.0)).child(SecaoDoContrato::new(&vm)),
            ));
        }
        g.into_any_element()
    }

    fn passos_do_teste(&self, t: &Tema) -> AnyElement {
        let mut g = grade();
        for (i, (r, vm)) in dados::passos().into_iter().enumerate() {
            g = g.child(caso(
                format!("pt-{i}"),
                r,
                t,
                div().w(px(400.0)).child(PassosDoTeste::new(&vm)),
            ));
        }
        g.into_any_element()
    }

    fn planta_do_squad(&self, t: &Tema) -> AnyElement {
        let p = dados::planta();
        let a_recrutar = dados::papel(
            "autor",
            "codex",
            "gpt-5",
            "patch + teste de repro",
            EstadoDoPapel::ARecrutar,
        );
        let testador = dados::papel(
            "testador",
            "agy",
            "padrão",
            "1000 execuções do repro",
            EstadoDoPapel::Proposta,
        );
        let g = grade()
            .child(caso(
                "pl-0",
                "Proposta",
                t,
                PapelDaPlanta::new(&p.papeis[0]),
            ))
            .child(caso(
                "pl-1",
                "Mudou desde a versão anterior",
                t,
                PapelDaPlanta::new(&p.papeis[2]),
            ))
            .child(caso(
                "pl-2",
                "A recrutar (solto, sem tarefa)",
                t,
                PapelDaPlanta::new(&a_recrutar),
            ))
            .child(caso(
                "pl-3",
                "Hover",
                t,
                PapelDaPlanta::new(&testador).forcado(Forcado::Hover),
            ))
            .child(caso(
                "pl-4",
                "Selecionado",
                t,
                PapelDaPlanta::new(&p.papeis[0]).selecionado(true),
            ))
            .child(caso(
                "pl-5",
                "Foco (teclado)",
                t,
                PapelDaPlanta::new(&p.papeis[0]).forcado(Forcado::Foco),
            ));
        let mut so_cabos = p.clone();
        so_cabos.papeis[2].estado = EstadoDoPapel::Proposta;
        coluna(16.0)
            .child(g)
            .child(caso(
                "pl-cabos",
                "Cabo com rótulo · normal e do nó selecionado",
                t,
                PlantaDoSquad::new(&so_cabos).sem_quadro().selecionado(2),
            ))
            .child(caso(
                "pl-quadro",
                "Quadro do squad",
                t,
                div().w(px(880.0)).child(PlantaDoSquad::new(&p)),
            ))
            .into_any_element()
    }

    fn paleta_de_squads(&self, t: &Tema) -> AnyElement {
        let vazia = PaletaDeSquadsVm {
            aposentados: 1,
            ..Default::default()
        };
        let busca = PaletaDeSquadsVm {
            busca: "deploy".into(),
            aposentados: 1,
            ..Default::default()
        };
        let mut itens = grade();
        for (i, (r, it)) in dados::itens_da_paleta().into_iter().enumerate() {
            itens = itens.child(caso(
                format!("pi-{i}"),
                r,
                t,
                div()
                    .w(px(300.0))
                    .bg(t.surface)
                    .border_1()
                    .border_color(t.border)
                    .child(ItemDaPaleta::new(("pi", i), &it)),
            ));
        }
        let normal = dados::itens_da_paleta()[1].1.clone();
        let caixa = |el: ItemDaPaleta| {
            div()
                .w(px(300.0))
                .bg(t.surface)
                .border_1()
                .border_color(t.border)
                .child(el)
                .into_any_element()
        };
        itens = itens
            .child(caso(
                "pi-h",
                "Hover",
                t,
                caixa(ItemDaPaleta::new("pi-h", &normal).forcado(Forcado::Hover)),
            ))
            .child(caso(
                "pi-f",
                "Foco (teclado)",
                t,
                caixa(ItemDaPaleta::new("pi-f", &normal).forcado(Forcado::Foco)),
            ));
        coluna(16.0)
            .child(
                grade()
                    .child(caso(
                        "pa-0",
                        "Com o selecionado aberto",
                        t,
                        PaletaDeSquads::new(&dados::paleta()),
                    ))
                    .child(caso("pa-1", "Vazia", t, PaletaDeSquads::new(&vazia)))
                    .child(caso(
                        "pa-2",
                        "Busca sem resultado",
                        t,
                        PaletaDeSquads::new(&busca),
                    )),
            )
            .child(itens)
            .into_any_element()
    }

    fn faixa_do_squad(&self, t: &Tema) -> AnyElement {
        let mut c = coluna(16.0);
        let faixas = dados::faixas_do_squad();
        for (i, (r, vm)) in faixas.iter().enumerate() {
            c = c.child(caso(
                format!("fs-{i}"),
                r,
                t,
                div().w(px(740.0)).child(FaixaDoSquad::new(vm)),
            ));
        }
        let base = &faixas[0].1;
        c.child(caso(
            "fs-h",
            "Hover",
            t,
            div()
                .w(px(740.0))
                .child(FaixaDoSquad::new(base).forcado(Forcado::Hover)),
        ))
        .child(caso(
            "fs-s",
            "Selecionado",
            t,
            div()
                .w(px(740.0))
                .child(FaixaDoSquad::new(base).selecionado(true)),
        ))
        .child(caso(
            "fs-f",
            "Foco (teclado)",
            t,
            div()
                .w(px(740.0))
                .child(FaixaDoSquad::new(base).forcado(Forcado::Foco)),
        ))
        .into_any_element()
    }

    fn balao_de_tarefa(&self, t: &Tema) -> AnyElement {
        let mut g = grade();
        for (i, (r, vm, tarefa)) in dados::baloes().into_iter().enumerate() {
            g = g.child(caso(
                format!("bt-{i}"),
                r,
                t,
                BalaoDeTarefa::new(&vm).tarefa(tarefa),
            ));
        }
        g.into_any_element()
    }

    fn secao(&self, nome: &str, t: &Tema) -> AnyElement {
        let corpo = match nome {
            "EstadoDoAgente" => self.estado_do_agente(t),
            "Chip" => self.chip(t),
            "Botao" => self.botao(t),
            "Campo" => self.campo(t),
            "NoDeAgente" => self.no_de_agente(t),
            "Decisao" => self.decisao(t),
            "ColunaDoCoordenador" => self.coluna_do_coordenador(t),
            "BarraDeEstado" => self.barra_de_estado(t),
            "Trilho" => self.trilho(t),
            "Faixa" => self.faixa(t),
            "Vazio" => self.vazio(t),
            "LinhaDaSessao" => self.linha_da_sessao(t),
            "PainelDeDetalhes" => self.painel_de_detalhes(t),
            "ListaDeComandos" => self.lista_de_comandos(t),
            "ListaDeAdaptadores" => self.lista_de_adaptadores(t),
            "SecaoDoContrato" => self.secao_do_contrato(t),
            "PassosDoTeste" => self.passos_do_teste(t),
            "PlantaDoSquad" => self.planta_do_squad(t),
            "PaletaDeSquads" => self.paleta_de_squads(t),
            "FaixaDoSquad" => self.faixa_do_squad(t),
            "BalaoDeTarefa" => self.balao_de_tarefa(t),
            _ => div().into_any_element(),
        };
        coluna(16.0)
            .id(ElementId::Name(SharedString::from(format!("secao-{nome}"))))
            .pb(px(40.0))
            .child(
                div()
                    .estilo(tipo::SECTION)
                    .text_color(t.text)
                    .child(SharedString::from(nome.to_owned())),
            )
            .child(corpo)
            .into_any_element()
    }
}

impl Render for Galeria {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tema(cx);
        let mut k = KeyContext::default();
        k.add(acoes::CONTEXTO);
        k.add("Galeria");
        let mut corpo = coluna(0.0).px(px(16.0)).py(px(16.0));
        corpo = corpo.child(
            linha(12.0)
                .pb(px(20.0))
                .child(
                    div()
                        .font_family(fonte::DISPLAY)
                        .text_size(px(24.0))
                        .line_height(px(30.0))
                        .child("Argos · galeria"),
                )
                .child(div().flex_1())
                .child(
                    linha(4.0)
                        .estilo(tipo::SMALL)
                        .text_color(t.text_muted)
                        .child(if t.escuro {
                            "Tema escuro ·"
                        } else {
                            "Tema claro ·"
                        })
                        .child(Tecla::new("Ctrl"))
                        .child(Tecla::new("Shift"))
                        .child(Tecla::new("T"))
                        .child("troca"),
                ),
        );
        for nome in self.componentes.clone() {
            corpo = corpo.child(self.secao(nome, &t));
        }
        div()
            .id("galeria")
            .key_context(k)
            .track_focus(&self.foco)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.rolagem)
            .bg(t.canvas)
            .text_color(t.text)
            .font_family(fonte::SANS)
            .text_size(px(tipo::BODY.tamanho))
            .line_height(px(tipo::BODY.linha))
            .on_action(cx.listener(|_, _: &AlternarTema, window, cx| {
                let next = tema::toggled(cx);
                tema::aplicar_modo(cx, next, window);
                cx.notify();
            }))
            .child(corpo)
    }
}

/// Abre a galeria numa janela própria.
pub fn abrir_galeria(
    cx: &mut App,
    componentes: Vec<&'static str>,
    tamanho: Option<(f32, f32)>,
    rolar: f32,
) {
    let mut opcoes = crate::app::janela(cx);
    if let Some((l, a)) = tamanho {
        opcoes.window_bounds = Some(gpui::WindowBounds::Windowed(gpui::Bounds::new(
            gpui::point(px(0.0), px(0.0)),
            gpui::size(px(l), px(a)),
        )));
    }
    let aberta = cx.open_window(opcoes, |window, cx| {
        window.set_window_title("Argos · galeria");
        tema::seguir_sistema(window, cx);
        let g = cx.new(|cx| Galeria::new(componentes, rolar, window, cx));
        cx.new(|cx| gpui_component::Root::new(g, window, cx))
    });
    if aberta.is_err() {
        cx.quit();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolhe_sem_caixa_acento_nem_separador() {
        assert_eq!(escolher(Some("no-de-agente")).unwrap(), vec!["NoDeAgente"]);
        assert_eq!(escolher(Some("decisão")).unwrap(), vec!["Decisao"]);
        assert_eq!(
            escolher(Some("barra_de_estado")).unwrap(),
            vec!["BarraDeEstado"]
        );
        assert_eq!(escolher(None).unwrap().len(), COMPONENTES.len());
    }

    #[test]
    fn nome_desconhecido_lista_os_que_existem() {
        let e = escolher(Some("botaozinho")).unwrap_err();
        assert!(e.contains("Botao"));
    }

    #[test]
    fn dados_da_galeria_cobrem_os_estados() {
        assert_eq!(dados::nos_por_estado().len(), Estado::TODOS.len());
        assert!(
            dados::secoes_do_contrato()
                .iter()
                .any(|(_, s)| s.parte == ParteDoContrato::TrocarModelo)
        );
        assert_eq!(dados::listas_de_comandos().len(), 8);
    }
}
