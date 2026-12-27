//! Demo das telas (`ARGOS_DEMO_TELAS=<cenário>`): dados de exemplo para revisar cada tela sem supervisor, nas
//! capturas e na revisão de design. Os comandos simulam a resposta (veja [`super::ponte::demo`]). Quando a `fonte`
//! entrar com `--demo`, ela pode chamar [`aplicar`] para os cenários destas telas.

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
                    "Revise a PR 12 do hades-core e aponte o que quebra a concorrência do diário."
                        .into(),
                ),
                quando: Quando::Hoje("13h40".into()),
                ordem: 30,
            },
            AgenteAnterior {
                tipo: "claude-code".into(),
                nome: "lock-ttl".into(),
                diretorio: "~/Documentos/The-Hades-Organization/Argos".into(),
                modelo: Some("sonnet · high".into()),
                prompt: Some("Investigue por que o lock não libera quando o dono morre.".into()),
                quando: Quando::Hoje("11h02".into()),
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
    let mut det = dados::detalhes();
    det.modelo = Some("sonnet · high".into());
    vec![
        AgenteEmFoco {
            id: "autor".into(),
            nome: "autor".into(),
            tipo: "claude-code".into(),
            projeto: Some("Hades-Core".into()),
            estado: EstadoDoAgente::new(Estado::EsperandoVoce).com("permissão"),
            sessao: sessao.clone(),
            detalhes: det.clone(),
            pendencia: Some(dados::permissao(
                "autor",
                "claude-code",
                "Hades-Core",
                "cargo test -p hades-core concorrencia",
            )),
            linhas: linhas(&[
                "● Lendo crates/hades-core/src/lock.rs",
                "● O lock guarda o pid do dono, mas não confere se ele ainda vive.",
                "  Vou propor uma verificação com kill(pid, 0) antes de esperar.",
                "",
                "● Editando crates/hades-core/src/lock.rs",
                "  + fn dono_vivo(pid: u32) -> bool {",
                "  +     unsafe { libc::kill(pid as i32, 0) == 0 }",
                "  + }",
                "",
                "● Quero rodar os testes de concorrência para confirmar.",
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
                "● Comparando campos com o contrato v1",
                "Pergunta: manter o campo \"ts\" em segundos",
                "ou passar para milissegundos?",
                "  1. Milissegundos, com migração",
                "  2. Manter segundos",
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
                motivo_sem_troca: Some("O adaptador opencode não declara troca de modelo".into()),
            },
        },
    ]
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
        let m = ler_manifesto(texto).expect("manifesto da demo");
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
    let rev = CONC
        .replace("\"concorrencia\"", "\"revisao-pr\"")
        .replace("Concorrência no hades-core", "Revisão de PR em trio")
        .replace("orcamento = 5.0\n", "");
    let mig = CONC
        .replace("\"concorrencia\"", "\"migracao\"")
        .replace("Concorrência no hades-core", "Migração de contrato");
    let mut apos = CONC
        .replace("\"concorrencia\"", "\"deploy\"")
        .replace("Concorrência no hades-core", "Deploy assistido");
    apos = apos.replace("estado = \"ativo\"", "estado = \"aposentado\"");
    vec![
        mk("concorrencia", CONC),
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
        c("revisao-pr", 0, 1.18, true, "Pronto", "PR #31 · Hades-Core"),
        c("revisao-pr", 3, 1.30, true, "Pronto", "PR #28 · Minos"),
        c(
            "revisao-pr",
            7,
            0.41,
            false,
            "Parou: revisor sem crédito",
            "PR #25 · Caronte",
        ),
        c(
            "migracao",
            2,
            1.85,
            true,
            "Pronto",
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
            "dispensado por você",
            "Achou o teste que trava: o lock espera o TTL inteiro quando o dono morre. Deixou a repro em tests/lock_ttl.rs.",
        ),
        e(
            "bench",
            "shell",
            agora - 95 * min,
            12,
            None,
            0.0,
            "dispensado por você",
            "",
        ),
        e(
            "investigador",
            "claude-code",
            agora - dia + 30 * min,
            38,
            Some("concorrencia-20261220-140000"),
            0.42,
            "pronto",
            "Entregou causa.md: o pid do dono não é conferido antes de esperar.",
        ),
        e(
            "autor",
            "codex",
            agora - dia + 70 * min,
            41,
            Some("concorrencia-20261220-140000"),
            0.61,
            "pronto",
            "Patch com kill(pid, 0) e teste de repro que passa 1000 vezes.",
        ),
        e(
            "revisor",
            "gemini-cli",
            agora - dia + 80 * min,
            9,
            Some("concorrencia-20261220-140000"),
            0.17,
            "pronto",
            "Parecer: não bloqueia; pediu um comentário no lock.",
        ),
        e(
            "revisor",
            "gemini-cli",
            agora - 6 * dia,
            4,
            Some("revisao-pr-20261215-100000"),
            0.05,
            "erro: sem crédito",
            "Parou no meio da leitura da PR #25.",
        ),
        e(
            "autor",
            "claude-code",
            agora - 6 * dia + 10 * min,
            22,
            Some("revisao-pr-20261215-100000"),
            0.36,
            "pronto",
            "Revisou a PR #25 e deixou 3 comentários.",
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
                        x.encerrado = Some(("dispensado pela CLI".into(), "14h52".into()));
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
                        celulas[0].estado =
                            EstadoDoAgente::new(Estado::Encerrado).rotulo("Entregue");
                        celulas[1].estado = EstadoDoAgente::new(Estado::EsperandoVoce);
                        celulas[2].estado =
                            EstadoDoAgente::new(Estado::Iniciando).rotulo("Aguarda patch.diff");
                    }
                    a.estado.squads.fase = Some(Fase::Convocado {
                        id: "concorrencia".into(),
                        convocacao: "concorrencia-demo".into(),
                        hora: "14h12".into(),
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
                causa: Some("sem memória (OOM)".into()),
            },
            cx,
        ),
        "canvas-ilegivel" => vazio_erro::por(
            a,
            Problema::CanvasIlegivel {
                caminho: "~/.config/argos/canvas.json".into(),
                motivo: "não é JSON válido na linha 3".into(),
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
                    .replace("nome = \"Shell (cópia)\"", "nome = \"Aider\"");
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
