//! Demo das telas (`ARGOS_DEMO_TELAS=<cenário>`): dados de exemplo para revisar cada tela sem supervisor, nas
//! capturas e na revisão de design. Os comandos simulam a resposta (veja [`super::ponte::demo`]). Quando a `fonte`
//! entrar com `--demo`, ela pode chamar [`aplicar`] para os cenários destas telas.

use argos_core::tr;
use std::collections::BTreeSet;

use argos_core::canvas::EntradaHistorico;
use argos_core::squad::{EntradaBiblioteca, Escopo, Squad, ler_manifesto};
use gpui::{Context, Window};

use super::foco::{AgenteEmFoco, Troca, TrocaOferecida};
use super::recrutar::modelo::{AgenteAnterior, DadosDoLancador, Quando};
use super::squads::{ConvocacaoPassada, Fase};
use super::vazio_erro::{self, Problema};
use crate::app::Argos;
use crate::estado::Area;
use crate::fonte::papel;
use crate::galeria::dados;
use crate::modelo::{Estado, EstadoDoAgente, LinhaDeTerminal};

/// Cenários conhecidos.
pub const CENARIOS: &[&str] = &[
    "recrutar",
    "recrutar-primeira",
    "foco",
    "foco-troca",
    "foco-trocando",
    "foco-encerrado",
    "foco-estreito",
    "adaptadores",
    "adaptadores-teste",
    "adaptadores-erro",
    "squads",
    "squads-proposta",
    "squads-solto",
    "squads-convocado",
    "historico",
    "historico-vazio",
    "nao-responde",
    "morreu",
    "canvas-ilegivel",
    "sem-work-root",
];

fn dados_do_lancador(a: &Argos, com_anteriores: bool) -> DadosDoLancador {
    let mut d = a.estado.recrutar.dados.clone();
    d.projeto = Some("Hades-Core".into());
    d.pasta_do_projeto = "~/Documentos/The-Hades-Organization/Argos".into();
    d.supervisor_ligado = true;
    // Na demo, todos os tipos estão instalados, menos o gemini-cli (para mostrar a linha desativada).
    for t in &mut d.tipos {
        t.disponivel = if t.id == "gemini" {
            super::recrutar::modelo::Disponivel::NaoEncontrado {
                programa: "gemini".into(),
            }
        } else if t.disponivel == super::recrutar::modelo::Disponivel::ComErro {
            t.disponivel.clone()
        } else {
            super::recrutar::modelo::Disponivel::Pronto
        };
    }
    d.nomes_vivos = ["lock-ttl".to_owned(), "codex".to_owned()]
        .into_iter()
        .collect::<BTreeSet<_>>();
    d.anteriores = if com_anteriores {
        vec![
            AgenteAnterior {
                tipo: "codex".into(),
                nome: "codex".into(),
                diretorio: "~/Documentos/The-Hades-Organization/Argos".into(),
                modelo: Some("gpt-5-codex · high".into()),
                prompt: Some(
                    tr("Review PR 12 of hades-core and point out what breaks the journal's concurrency.", "Revise a PR 12 do hades-core e aponte o que quebra a concorrência do diário.")
                        .into(),
                ),
                quando: Quando::Hoje(tr("13:40", "13h40").into()),
                ordem: 30,
            },
            AgenteAnterior {
                tipo: "claude-code".into(),
                nome: "lock-ttl".into(),
                diretorio: "~/Documentos/The-Hades-Organization/Argos".into(),
                modelo: Some("sonnet · high".into()),
                prompt: Some(tr("Investigate why the lock is not released when its owner dies.", "Investigue por que o lock não libera quando o dono morre.").into()),
                quando: Quando::Hoje(tr("11:02", "11h02").into()),
                ordem: 20,
            },
            AgenteAnterior {
                tipo: "opencode".into(),
                nome: "diario-v2".into(),
                diretorio: "~/Documentos/The-Hades-Organization/Argos".into(),
                modelo: None,
                prompt: None,
                quando: Quando::Ontem,
                ordem: 10,
            },
        ]
    } else {
        Vec::new()
    };
    d
}

fn linhas(textos: &[&str]) -> Vec<LinhaDeTerminal> {
    textos.iter().map(|t| LinhaDeTerminal::new(*t)).collect()
}

fn agentes_do_foco() -> Vec<AgenteEmFoco> {
    let troca = |atual: &str| TrocaOferecida {
        modelos: vec![
            "opus".into(),
            "sonnet".into(),
            "haiku".into(),
            "sonnet-lento".into(),
        ],
        atual: Some(atual.into()),
        prazo_s: 20,
        motivo_sem_troca: None,
    };
    let mut sessao = dados::sessao();
    sessao.modelo = Some("sonnet · high".into());
    sessao.squad = Some(tr("Concurrency in hades-core", "Concorrência no hades-core").into());
    let mut det = dados::detalhes();
    det.modelo = Some("sonnet · high".into());
    det.squad = sessao.squad.clone();
    vec![
        AgenteEmFoco {
            id: "autor".into(),
            nome: papel("autor").into(),
            tipo: "claude-code".into(),
            projeto: Some("Hades-Core".into()),
            estado: EstadoDoAgente::new(Estado::EsperandoVoce).com(tr("permission", "permissão")),
            sessao: sessao.clone(),
            detalhes: det.clone(),
            pendencia: Some(dados::permissao(
                papel("autor"),
                "claude-code",
                "Hades-Core",
                "cargo test -p hades-core concorrencia",
            )),
            linhas: linhas(&[
                tr(
                    "● Reading crates/hades-core/src/lock.rs",
                    "● Lendo crates/hades-core/src/lock.rs",
                ),
                tr(
                    "● The lock keeps the owner's pid, but does not check whether it is still alive.",
                    "● O lock guarda o pid do dono, mas não confere se ele ainda vive.",
                ),
                tr(
                    "  I will propose a check with kill(pid, 0) before waiting.",
                    "  Vou propor uma verificação com kill(pid, 0) antes de esperar.",
                ),
                "",
                tr(
                    "● Editing crates/hades-core/src/lock.rs",
                    "● Editando crates/hades-core/src/lock.rs",
                ),
                "  + fn dono_vivo(pid: u32) -> bool {",
                "  +     unsafe { libc::kill(pid as i32, 0) == 0 }",
                "  + }",
                "",
                tr(
                    "● I want to run the concurrency tests to confirm.",
                    "● Quero rodar os testes de concorrência para confirmar.",
                ),
                "  $ cargo test -p hades-core concorrencia",
            ]),
            total_linhas: 4812,
            descartadas: None,
            coordenador: false,
            encerrado: None,
            erro: None,
            retoma: true,
            reconectando: false,
            troca: troca("sonnet"),
        },
        AgenteEmFoco {
            id: "diario-v2".into(),
            nome: "diario-v2".into(),
            tipo: "opencode".into(),
            projeto: Some("Hades-Core".into()),
            estado: EstadoDoAgente::new(Estado::EsperandoVoce).com("pergunta"),
            sessao: crate::modelo::LinhaDaSessaoVm {
                modelo: Some("qwen3-coder · alto".into()),
                custo_usd: Some(0.09),
                contexto: Some(crate::modelo::Contexto::Usado(17)),
                branch: Some("feat/diario-v2".into()),
                diretorio: Some("~/Documentos/The-Hades-Organization/Hades-Core".into()),
                squad: None,
            },
            detalhes: dados::detalhes(),
            pendencia: Some(dados::pergunta()),
            linhas: linhas(&[
                tr(
                    "● Comparing fields with the v1 contract",
                    "● Comparando campos com o contrato v1",
                ),
                tr(
                    "Question: keep the \"ts\" field in seconds",
                    "Pergunta: manter o campo \"ts\" em segundos",
                ),
                tr("or move to milliseconds?", "ou passar para milissegundos?"),
                tr(
                    "  1. Milliseconds, with a migration",
                    "  1. Milissegundos, com migração",
                ),
                tr("  2. Keep seconds", "  2. Manter segundos"),
            ]),
            total_linhas: 212,
            descartadas: None,
            coordenador: false,
            encerrado: None,
            erro: None,
            retoma: true,
            reconectando: false,
            troca: TrocaOferecida {
                modelos: vec![],
                atual: None,
                prazo_s: 20,
                motivo_sem_troca: Some(
                    tr(
                        "The opencode adapter does not declare model switching",
                        "O adaptador opencode não declara troca de modelo",
                    )
                    .into(),
                ),
            },
        },
    ]
}

/// The sample squad in the current language.
fn in_this_language(manifest: &str) -> String {
    if argos_core::lang::is_portuguese() {
        return manifest.to_owned();
    }
    [
        (
            "Bugs de concorrência no hades-core",
            "Concurrency bugs in hades-core",
        ),
        ("Concorrência no hades-core", "Concurrency in hades-core"),
        (
            "o teste de repro passa 1000 vezes e a revisão não bloqueia",
            "the repro test passes 1000 times and the review does not block",
        ),
        (
            "issue #212: lock não libera quando o dono morre",
            "issue #212: the lock is not released when its owner dies",
        ),
        ("Raiz do repositório", "Root of the repository"),
        ("investigador", "investigator"),
        ("autor", "author"),
        ("revisor", "reviewer"),
        ("patch + teste de repro", "patch + repro test"),
        ("parecer: bloqueia ou não", "verdict: blocks or not"),
    ]
    .into_iter()
    .fold(manifest.to_owned(), |m, (pt, en)| m.replace(pt, en))
}

fn biblioteca() -> Vec<EntradaBiblioteca> {
    const CONC: &str = r#"contrato = 1
id = "concorrencia"
nome = "Concorrência no hades-core"
especialidade = "Bugs de concorrência no hades-core"
estado = "ativo"
revisao = 2
pronto_quando = "o teste de repro passa 1000 vezes e a revisão não bloqueia"
orcamento = 5.0

[entrada]
tarefa = "issue #212: lock não libera quando o dono morre"
dir = "Raiz do repositório"

[[membros]]
papel = "investigador"
adaptador = "claude-code"
modelo = "opus"
brief = "membros/investigador.md"
le = ["crates/hades-core/src/lock.rs"]
entrega = { descricao = "causa.md", arquivo = "causa.md" }

[[membros]]
papel = "autor"
adaptador = "codex"
modelo = "gpt-5"
brief = "membros/autor.md"
le = ["{entrega:investigador}"]
entrega = { descricao = "patch + teste de repro", arquivo = "patch.diff" }
depende_de = ["investigador"]

[[membros]]
papel = "revisor"
adaptador = "gemini-cli"
modelo = "2.5 pro"
brief = "membros/revisor.md"
le = ["{entrega:autor}"]
entrega = { descricao = "parecer: bloqueia ou não", arquivo = "parecer.md" }
depende_de = ["autor"]
"#;
    let mk = |id: &str, texto: &str| {
        let m = ler_manifesto(texto).expect("demo manifest");
        EntradaBiblioteca {
            id: id.into(),
            escopo: Escopo::Projeto,
            pasta: Default::default(),
            squad: Ok(Squad {
                manifesto: m,
                briefs: Default::default(),
                pasta: Default::default(),
                escopo: Escopo::Projeto,
            }),
            vence_global: false,
        }
    };
    let conc = in_this_language(CONC);
    let name_of_conc = tr("Concurrency in hades-core", "Concorrência no hades-core");
    let rev = conc
        .replace("\"concorrencia\"", "\"revisao-pr\"")
        .replace(
            name_of_conc,
            tr("PR review by three", "Revisão de PR em trio"),
        )
        .replace("orcamento = 5.0\n", "");
    let mig = conc.replace("\"concorrencia\"", "\"migracao\"").replace(
        name_of_conc,
        tr("Contract migration", "Migração de contrato"),
    );
    let mut apos = conc
        .replace("\"concorrencia\"", "\"deploy\"")
        .replace(name_of_conc, tr("Assisted deploy", "Deploy assistido"));
    apos = apos.replace("estado = \"ativo\"", "estado = \"aposentado\"");
    vec![
        mk("concorrencia", &conc),
        mk("revisao-pr", &rev),
        mk("migracao", &mig),
        mk("deploy", &apos),
    ]
}

fn passadas() -> Vec<ConvocacaoPassada> {
    let dia = 86_400_000;
    let base = 1_795_780_800_000; // 27/11
    let c = |sq: &str, d: i64, custo: f64, ok: bool, res: &str, alvo: &str| ConvocacaoPassada {
        id: format!("{sq}-{d}"),
        squad: sq.into(),
        fim_ms: base - d * dia,
        custo,
        ok,
        resultado: res.into(),
        alvo: alvo.into(),
    };
    vec![
        c(
            "revisao-pr",
            0,
            1.18,
            true,
            tr("Ready", "Pronto"),
            "PR #31 · Hades-Core",
        ),
        c(
            "revisao-pr",
            3,
            1.30,
            true,
            tr("Ready", "Pronto"),
            "PR #28 · Minos",
        ),
        c(
            "revisao-pr",
            7,
            0.41,
            false,
            tr(
                "Stopped: reviewer out of credit",
                "Parou: revisor sem crédito",
            ),
            "PR #25 · Caronte",
        ),
        c(
            "migracao",
            2,
            1.85,
            true,
            tr("Ready", "Pronto"),
            "contrato v2 · Hades-Core",
        ),
    ]
}

fn historico() -> Vec<EntradaHistorico> {
    let agora = chrono::Utc::now().timestamp_millis();
    let min = 60_000;
    let dia = 86_400_000;
    let e = |nome: &str,
             tipo: &str,
             fim: i64,
             dur: i64,
             conv: Option<&str>,
             custo: f64,
             motivo: &str,
             resumo: &str| {
        EntradaHistorico {
            sessao: format!("s-{nome}-{fim}"),
            nome: nome.into(),
            adaptador: tipo.into(),
            projeto: Some("Hades-Core".into()),
            convocacao: conv.map(str::to_owned),
            sessao_agente: None,
            inicio_ms: Some(fim - dur * min),
            encerrado_em_ms: fim,
            motivo: motivo.into(),
            custo_usd: Some(custo),
            resumo: Some(resumo.into()).filter(|r: &String| !r.is_empty()),
        }
    };
    vec![
        e(
            "lock-ttl",
            "agy",
            agora - 40 * min,
            52,
            None,
            0.31,
            tr("dismissed by you", "dispensado por você"),
            tr(
                "Found the test that hangs: the lock waits the whole TTL when the owner dies. Left the repro in tests/lock_ttl.rs.",
                "Achou o teste que trava: o lock espera o TTL inteiro quando o dono morre. Deixou a repro em tests/lock_ttl.rs.",
            ),
        ),
        e(
            "bench",
            "shell",
            agora - 95 * min,
            12,
            None,
            0.0,
            tr("dismissed by you", "dispensado por você"),
            "",
        ),
        e(
            papel("investigador"),
            "claude-code",
            agora - dia + 30 * min,
            38,
            Some("concorrencia-20261220-140000"),
            0.42,
            tr("ready", "pronto"),
            tr(
                "Delivered causa.md: the owner's pid is not checked before waiting.",
                "Entregou causa.md: o pid do dono não é conferido antes de esperar.",
            ),
        ),
        e(
            papel("autor"),
            "codex",
            agora - dia + 70 * min,
            41,
            Some("concorrencia-20261220-140000"),
            0.61,
            tr("ready", "pronto"),
            tr(
                "Patch with kill(pid, 0) and a repro test that passes 1000 times.",
                "Patch com kill(pid, 0) e teste de repro que passa 1000 vezes.",
            ),
        ),
        e(
            papel("revisor"),
            "gemini-cli",
            agora - dia + 80 * min,
            9,
            Some("concorrencia-20261220-140000"),
            0.17,
            tr("ready", "pronto"),
            tr(
                "Verdict: does not block; asked for a comment in the lock.",
                "Parecer: não bloqueia; pediu um comentário no lock.",
            ),
        ),
        e(
            papel("revisor"),
            "gemini-cli",
            agora - 6 * dia,
            4,
            Some("revisao-pr-20261215-100000"),
            0.05,
            tr("error: out of credit", "erro: sem crédito"),
            tr(
                "Stopped in the middle of reading PR #25.",
                "Parou no meio da leitura da PR #25.",
            ),
        ),
        e(
            papel("autor"),
            "claude-code",
            agora - 6 * dia + 10 * min,
            22,
            Some("revisao-pr-20261215-100000"),
            0.36,
            tr("ready", "pronto"),
            tr(
                "Reviewed PR #25 and left 3 comments.",
                "Revisou a PR #25 e deixou 3 comentários.",
            ),
        ),
    ]
}

/// Aplica um cenário. Desconhecido: não muda nada.
/// Abre uma área sobre a fonte de verdade (`ARGOS_DEMO_TELAS=fonte-foco`, com `--demo padrao`), sem dados das telas.
pub fn abrir_sobre_a_fonte(
    a: &mut Argos,
    area: &str,
    window: &mut Window,
    cx: &mut Context<Argos>,
) {
    redimensionar(window);
    match area {
        "foco" => {
            let primeiro = a
                .estado
                .foco
                .fila
                .first()
                .cloned()
                .or_else(|| a.estado.foco.agentes.first().map(|x| x.id.clone()));
            if let Some(id) = primeiro {
                a.estado.foco.focar(&id);
                a.estado.area = Area::Foco;
            }
        }
        "recrutar" => super::recrutar::abrir(a, window, cx),
        "adaptadores" => a.estado.area = Area::Adaptadores,
        "squads" => a.estado.area = Area::Squads,
        "historico" => a.estado.area = Area::Historico,
        "settings" => a.estado.area = Area::Settings,
        // Screenshots of the canvas interaction (`fonte-canvas-…`).
        "canvas-recolhida" => a.estado.coluna_recolhida = true,
        "canvas-selecao" => {
            // Two agents and a note selected, and the selection rectangle mid-gesture.
            let (lx, ly) = (a.estado.canvas.area.w * 0.25, a.estado.canvas.area.h * 0.3);
            let c = &a.estado.canvas;
            let p = super::canvas::camera::para_canvas(&c.camera, c.area, lx, ly);
            a.estado.canvas.canvas.adicionar_nota(
                "nota-captura",
                argos_core::canvas::Ponto { x: p.x, y: p.y },
                tr(
                    "Check the lock before the merge",
                    "Conferir o lock antes do merge",
                ),
            );
            let ids: Vec<String> = a
                .estado
                .canvas
                .exibicao()
                .nos
                .iter()
                .map(|n| n.id.clone())
                .filter(|id| !a.estado.canvas.eh_nota(id))
                .take(2)
                .chain(["nota-captura".to_owned()])
                .collect();
            a.estado.canvas.aplicar_retangulo(&Default::default(), ids);
            let w = a.estado.canvas.area.w;
            a.estado.canvas.arrasto = Some(super::canvas::Arrasto::Retangulo {
                de: (w * 0.55, 120.0),
                ate: (w * 0.8, 260.0),
                base: Default::default(),
            });
        }
        "canvas-nota" => {
            let c = &a.estado.canvas;
            let p = c.camera.centro;
            a.estado.canvas.canvas.adicionar_nota(
                "nota-ligada",
                argos_core::canvas::Ponto {
                    x: p.x - 120.0,
                    y: p.y - 80.0,
                },
                tr(
                    "Wait for PR #25 before\ntouching the journal",
                    "Esperar a PR #25 antes\nde mexer no diário",
                ),
            );
            if let Some(alvo) = a
                .estado
                .canvas
                .exibicao()
                .nos
                .iter()
                .map(|n| n.id.clone())
                .find(|id| !a.estado.canvas.eh_nota(id))
            {
                let _ = a.estado.canvas.canvas.ligar(
                    "nota-ligada",
                    &alvo,
                    argos_core::canvas::FormaCabo::Reto,
                    None,
                );
            }
            a.estado.canvas.selecionar_so("nota-ligada");
            a.gravar_canvas_publico();
            a.nova_nota(false, window, cx);
            cx.notify();
            return;
        }
        "canvas-aviso" => {
            let ids: Vec<String> = a
                .estado
                .canvas
                .exibicao()
                .nos
                .iter()
                .map(|n| n.id.clone())
                .take(2)
                .collect();
            a.estado.canvas.aplicar_retangulo(&Default::default(), ids);
            a.apagar_selecao(cx);
        }
        _ => {}
    }
    cx.notify();
}

fn redimensionar(window: &mut Window) {
    if let Ok(t) = std::env::var("ARGOS_DEMO_TAMANHO")
        && let Some((l, h)) = t.split_once('x')
        && let (Ok(l), Ok(h)) = (l.parse::<f32>(), h.parse::<f32>())
    {
        window.resize(gpui::size(gpui::px(l), gpui::px(h)));
    }
}

pub fn aplicar(a: &mut Argos, cenario: &str, window: &mut Window, cx: &mut Context<Argos>) {
    // `ARGOS_DEMO_TAMANHO=1024x768` redimensiona a janela (para as capturas estreitas).
    redimensionar(window);
    let e = &mut a.estado;
    e.barra.hora = super::ponte::hora_agora();
    e.recrutar.dados.supervisor_ligado = true;
    match cenario {
        "recrutar" | "recrutar-primeira" => {
            let d = dados_do_lancador(a, cenario == "recrutar");
            a.estado.recrutar.dados = d;
            super::recrutar::abrir(a, window, cx);
        }
        c if c.starts_with("foco") => {
            e.coluna = dados::coluna_com_decisoes();
            e.foco.agentes = agentes_do_foco();
            e.foco.fila = vec!["diario-v2".into(), "autor".into()];
            e.foco.focar("autor");
            e.area = Area::Foco;
            match c {
                "foco-troca" => {
                    e.foco.troca = Some(Troca::Menu { realce: 0 });
                }
                "foco-trocando" => {
                    e.foco.troca = Some(Troca::Trocando {
                        agente: "autor".into(),
                        modelo: "opus".into(),
                        desde: std::time::Instant::now(),
                        prazo: std::time::Duration::from_secs(20),
                    });
                }
                "foco-encerrado" => {
                    if let Some(x) = e.foco.agentes.iter_mut().find(|x| x.id == "autor") {
                        x.encerrado = Some((
                            tr("dismissed from the CLI", "dispensado pela CLI").into(),
                            tr("14:52", "14h52").into(),
                        ));
                        x.estado = EstadoDoAgente::new(Estado::Encerrado);
                        x.pendencia = None;
                    }
                }
                _ => {}
            }
        }
        c if c.starts_with("adaptadores") => {
            e.area = Area::Adaptadores;
            e.adaptadores.contexto.vivos = [
                ("claude-code".to_owned(), 3),
                ("codex".to_owned(), 2),
                ("shell".to_owned(), 1),
            ]
            .into();
            e.adaptadores.contexto.coordenador = Some("claude-code".into());
            e.adaptadores.selecionado = Some("claude-code".into());
            if c == "adaptadores-erro" {
                carregar_com_erro(a, cx);
                return;
            }
            a.estado.adaptadores.atualizar();
            if c == "adaptadores-teste" {
                a.estado.adaptadores.selecionado = Some("shell".into());
                super::adaptadores::testar(a, cx);
            }
        }
        c if c.starts_with("squads") => {
            e.area = Area::Squads;
            e.coluna = dados::coluna_com_decisoes();
            e.squads.biblioteca = biblioteca();
            e.squads.passadas = passadas();
            e.squads.carregado = true;
            e.squads.selecionado = Some("revisao-pr".into());
            e.squads.atualizar();
            match c {
                "squads" => {
                    e.squads.paleta_aberta = false;
                    super::squads::alternar_paleta(a, window, cx);
                }
                "squads-proposta" => {
                    let m = a
                        .estado
                        .squads
                        .manifesto("concorrencia")
                        .cloned()
                        .expect("demo");
                    let mut ant = m.clone();
                    ant.membros[2].adaptador = "claude-code".into();
                    ant.membros[2].modelo = "sonnet".into();
                    super::squads::mostrar_proposta(a, "concorrencia", m, Some(ant), 2, cx);
                }
                "squads-solto" => {
                    a.estado.squads.selecionado = Some("concorrencia".into());
                    super::squads::soltar(a, window, cx);
                }
                "squads-convocado" => {
                    let m = a
                        .estado
                        .squads
                        .manifesto("concorrencia")
                        .cloned()
                        .expect("demo");
                    let mut celulas = super::squads::celulas_iniciais(&m);
                    if celulas.len() >= 3 {
                        celulas[0].estado = EstadoDoAgente::new(Estado::Encerrado)
                            .rotulo(tr("Delivered", "Entregue"));
                        celulas[1].estado = EstadoDoAgente::new(Estado::EsperandoVoce);
                        celulas[2].estado = EstadoDoAgente::new(Estado::Iniciando)
                            .rotulo(tr("Waiting for patch.diff", "Aguarda patch.diff"));
                    }
                    a.estado.squads.fase = Some(Fase::Convocado {
                        id: "concorrencia".into(),
                        convocacao: "concorrencia-demo".into(),
                        hora: tr("14:12", "14h12").into(),
                        desdobrado: false,
                        celulas,
                    });
                }
                _ => {}
            }
        }
        "historico" => {
            e.area = Area::Historico;
            e.historico.entradas = historico();
            e.historico.carregado = true;
            e.historico.lendo = true;
        }
        "historico-vazio" => {
            e.area = Area::Historico;
            e.historico.entradas.clear();
            e.historico.carregado = true;
            e.historico.lendo = true;
        }
        "nao-responde" => {
            e.barra.supervisor = crate::modelo::Supervisor::Desligado {
                estado_de: "14h31".into(),
            };
            e.recrutar.dados.supervisor_ligado = false;
            vazio_erro::por(
                a,
                Problema::SupervisorNaoResponde {
                    desde: "14h31".into(),
                    proxima_s: 5,
                },
                cx,
            );
        }
        "morreu" => vazio_erro::por(
            a,
            Problema::SupervisorMorreu {
                hora: "14h31".into(),
                encerrados: 4,
                retomam: 3,
                do_zero: vec!["o shell".into()],
                causa: Some(tr("out of memory (OOM)", "sem memória (OOM)").into()),
            },
            cx,
        ),
        "canvas-ilegivel" => vazio_erro::por(
            a,
            Problema::CanvasIlegivel {
                caminho: "~/.config/argos/canvas.json".into(),
                motivo: tr("not valid JSON at line 3", "não é JSON válido na linha 3").into(),
                vivos: 4,
                copia: Some("13h40".into()),
            },
            cx,
        ),
        "sem-work-root" => vazio_erro::por(
            a,
            Problema::SemWorkRoot {
                sugerido: "~/.hades".into(),
            },
            cx,
        ),
        _ => {}
    }
    cx.notify();
}

/// Adaptadores com um arquivo do dono que não carrega (aider.toml com erro na linha 14) e um que substitui o de
/// fábrica, numa pasta temporária.
fn carregar_com_erro(a: &mut Argos, cx: &mut Context<Argos>) {
    cx.spawn(async move |this, cx| {
        let r = cx
            .background_executor()
            .spawn(async move {
                let pasta = std::env::temp_dir()
                    .join("argos-demo-telas")
                    .join("adapters");
                let _ = std::fs::create_dir_all(&pasta);
                let shell = argos_core::adaptador::FABRICA
                    .iter()
                    .find(|(i, _)| *i == "shell")
                    .map(|(_, t)| *t)
                    .unwrap_or_default();
                let mut aider = super::adaptadores::texto_da_copia(shell, "shell", "aider")
                    .replace(
                        tr("nome = \"Shell (copy)\"", "nome = \"Shell (cópia)\""),
                        "nome = \"Aider\"",
                    );
                aider.push_str("\n[responder.permissao]\npermitir = \"y\"\n");
                let _ = std::fs::write(pasta.join("aider.toml"), aider);
                let r = argos_core::adaptador::Registro::carregar(&pasta);
                let parciais = super::adaptadores::ler_parciais(&r);
                (r, parciais)
            })
            .await;
        let (r, parciais) = r;
        let _ = this.update(cx, |a, cx| {
            let s = &mut a.estado.adaptadores;
            s.registro = Some(r);
            s.parciais = parciais;
            s.selecionado = Some("aider".into());
            s.atualizar();
            cx.notify();
        });
    })
    .detach();
    let _ = a;
}
