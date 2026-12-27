//! `argos adapters`: lists the types (with the state of each) and tests the contract of one.

use argos_core::tr;
use argos_core::trf;
use std::time::{Duration, Instant};

use argos_core::adaptador::{
    Adaptador, Disponibilidade, MandarPrompt, Origem, Registro, disponibilidade,
};
use argos_core::estado::Estado;
use argos_core::proposta::PedidoRecrutar;
use argos_core::protocolo::{CorpoPedido, CorpoServidor};
use clap::Subcommand;

use super::{
    Falha, Resultado, caminhos, codigo, conectar, dolares, imprimir_json, inesperada, sessoes,
    tabela,
};

#[derive(Subcommand)]
pub enum ComandoAdaptadores {
    /// The agent types: built-in and yours, ready or with the reason.
    #[command(name = "list", alias = "listar")]
    Listar {
        #[arg(long)]
        json: bool,
    },
    /// Starts a trial agent and checks each part of the contract.
    #[command(name = "test", alias = "testar")]
    Testar {
        id: String,
        /// Directory of the trial agent (default: the current one).
        #[arg(long)]
        dir: Option<String>,
    },
}

pub fn rodar(c: ComandoAdaptadores) -> Resultado {
    match c {
        ComandoAdaptadores::Listar { json } => listar(json),
        ComandoAdaptadores::Testar { id, dir } => testar(&id, dir),
    }
}

fn registro() -> Registro {
    let (_, c) = caminhos();
    Registro::carregar(&c.adaptadores())
}

struct Row {
    id: String,
    nome: String,
    origem: String,
    /// The same as `origem`, for programs.
    source: &'static str,
    /// Ready, or the reason.
    estado: Result<String, String>,
    state: &'static str,
}

fn listar(json: bool) -> Resultado {
    let r = registro();
    let path = std::env::var("PATH").ok();
    let linhas: Vec<Row> = r
        .entradas()
        .map(|e| {
            let origem = match &e.origem {
                Origem::Fabrica => tr("built-in", "de fábrica").to_owned(),
                Origem::Usuario(p) if e.tem_fabrica => {
                    trf!(
                        "yours, instead of the built-in one ({})",
                        "seu, no lugar do de fábrica ({})",
                        p.display()
                    )
                }
                Origem::Usuario(p) => trf!("yours ({})", "seu ({})", p.display()),
            };
            let source = match &e.origem {
                Origem::Fabrica => "built_in",
                Origem::Usuario(_) if e.tem_fabrica => "user_override",
                Origem::Usuario(_) => "user",
            };
            let (nome, estado) = match (&e.adaptador, &e.erro) {
                (Some(a), _) => (
                    a.identidade.nome.clone(),
                    match disponibilidade(a, path.as_deref()) {
                        Disponibilidade::Pronto { .. } => Ok(tr("ready", "pronto").to_owned()),
                        Disponibilidade::Indisponivel { motivo } => Err(motivo),
                    },
                ),
                (None, Some(err)) => (
                    e.id.clone(),
                    Err(trf!("does not load: {err}", "não carrega: {err}")),
                ),
                (None, None) => (
                    e.id.clone(),
                    Err(tr("does not load", "não carrega").to_owned()),
                ),
            };
            let state = match (&e.adaptador, &estado) {
                (None, _) => "invalid",
                (_, Ok(_)) => "ready",
                (_, Err(_)) => "unavailable",
            };
            Row {
                id: e.id.clone(),
                nome,
                origem,
                source,
                estado,
                state,
            }
        })
        .collect();
    if json {
        let v: Vec<serde_json::Value> = linhas
            .iter()
            .map(|row| {
                let troca = r
                    .adaptador(&row.id)
                    .map(|a| a.motivo_sem_troca().is_none())
                    .unwrap_or(false);
                serde_json::json!({
                    "id": row.id,
                    "nome": row.nome,
                    "origem": row.origem,
                    "source": row.source,
                    "pronto": row.estado.is_ok(),
                    "state": row.state,
                    "motivo": row.estado.as_ref().err(),
                    "trocar_modelo": troca,
                })
            })
            .collect();
        return imprimir_json(&v);
    }
    let t: Vec<Vec<String>> = linhas
        .into_iter()
        .map(|row| {
            vec![
                row.id,
                row.nome,
                row.origem,
                match row.estado {
                    Ok(s) => s,
                    Err(m) => trf!("unavailable: {m}", "indisponível: {m}"),
                },
            ]
        })
        .collect();
    println!(
        "{}",
        tabela(
            &[
                "ID",
                tr("NAME", "NOME"),
                tr("SOURCE", "ORIGEM"),
                tr("STATE", "ESTADO")
            ],
            &t
        )
    );
    Ok(())
}

fn passo(ok: Option<bool>, parte: &str, detalhe: &str) {
    let marca = match ok {
        Some(true) => "ok",
        Some(false) => tr("FAILED", "FALHOU"),
        None => "—",
    };
    println!("{marca:>6}  {parte}: {detalhe}");
}

/// What the contract declares, part by part (without a process).
fn declarado(a: &Adaptador) {
    let mp = match &a.mandar_prompt {
        Some(MandarPrompt::Colar { .. }) => tr(
            "pastes between paste markers",
            "cola entre marcadores de colagem",
        ),
        Some(MandarPrompt::Digitar { .. }) => tr("types the text", "digita o texto"),
        Some(MandarPrompt::Arquivo { .. }) => {
            tr("writes to a file and says so", "grava num arquivo e avisa")
        }
        Some(MandarPrompt::Argumento { .. }) => tr(
            "recreates the process with the text (not supported yet)",
            "recria o processo com o texto (não suportado ainda)",
        ),
        None => tr("not declared", "não declara"),
    };
    passo(
        Some(a.mandar_prompt.is_some()),
        tr("Send prompt", "Mandar prompt"),
        mp,
    );
    let n = a.comandos.as_ref().map_or(0, |c| c.nativos.len());
    passo(
        None,
        tr("Commands", "Comandos"),
        &trf!("{n} native", "{n} nativos"),
    );
    let le = &a.ler_estado;
    let mut fontes = Vec::new();
    if le.eventos.is_some() {
        fontes.push(tr("journal events", "eventos do diário").to_owned());
    }
    if le.sessao.is_some() {
        fontes.push(tr("session file", "arquivo de sessão").to_owned());
    }
    if !le.tela.is_empty() {
        fontes.push(trf!(
            "{} screen patterns",
            "{} padrões de tela",
            le.tela.len()
        ));
    }
    if fontes.is_empty() {
        fontes.push(tr("only the exit of the process", "só a saída do processo").into());
    }
    passo(None, tr("Read state", "Ler estado"), &fontes.join(", "));
    let r = a.responder.as_ref();
    let mut resp = Vec::new();
    if r.is_some_and(|r| r.permissao.is_some()) {
        resp.push(tr("permission", "permissão"));
    }
    if r.is_some_and(|r| r.pergunta.is_some()) {
        resp.push(tr("question", "pergunta"));
    }
    if r.is_some_and(|r| r.plano.is_some()) {
        resp.push(tr("plan", "plano"));
    }
    passo(
        None,
        tr("Answer", "Responder"),
        &if resp.is_empty() {
            tr("not declared", "não declara").to_owned()
        } else {
            resp.join(", ")
        },
    );
    passo(
        None,
        tr("Cost and context", "Custo e contexto"),
        if a.custo_contexto.is_some() {
            tr("declared", "declara")
        } else {
            tr("not declared", "não declara")
        },
    );
    passo(
        None,
        tr("Switch model", "Trocar modelo"),
        a.motivo_sem_troca().unwrap_or(tr("declared", "declara")),
    );
}

fn testar(id: &str, dir: Option<String>) -> Resultado {
    let r = registro();
    let e = r.entrada(id).ok_or_else(|| {
        Falha::nova(
            codigo::NAO_ACHOU,
            trf!("There is no adapter `{id}`", "Não há adaptador `{id}`"),
        )
    })?;
    println!(
        "{}",
        trf!("Test of the adapter {id}", "Teste do adaptador {id}")
    );
    let a = match (&e.adaptador, &e.erro) {
        (Some(a), _) => {
            passo(
                Some(true),
                tr("Identity", "Identidade"),
                &trf!(
                    "{} (contract {})",
                    "{} (contrato {})",
                    a.identidade.nome,
                    a.contrato
                ),
            );
            a.clone()
        }
        (None, err) => {
            let m = err.as_ref().map_or_else(
                || tr("does not load", "não carrega").to_owned(),
                |e| e.to_string(),
            );
            passo(Some(false), tr("Identity", "Identidade"), &m);
            return Err(Falha::nova(
                codigo::RECUSADO,
                trf!(
                    "The adapter `{id}` does not load",
                    "O adaptador `{id}` não carrega"
                ),
            ));
        }
    };
    if let Disponibilidade::Indisponivel { motivo } =
        disponibilidade(&a, std::env::var("PATH").ok().as_deref())
    {
        passo(Some(false), tr("Start", "Iniciar"), &motivo);
        return Err(Falha::nova(codigo::RECUSADO, motivo));
    }
    let dir = super::agentes::dir_ou_atual(dir)?;
    let mut c = conectar(true)?;
    let pedido = PedidoRecrutar {
        adaptador: id.to_owned(),
        dir,
        nome: Some(trf!("test of {id}", "teste de {id}")),
        ..Default::default()
    };
    let sessao = match c.pedir(CorpoPedido::Recrutar { pedido }) {
        Ok(CorpoServidor::Recrutado { sessao }) => sessao,
        Ok(outro) => return Err(inesperada(&outro)),
        Err(e) => {
            let f: Falha = e.into();
            passo(Some(false), tr("Start", "Iniciar"), &f.mensagem);
            return Err(f);
        }
    };
    let inicio = Instant::now();
    let prazo = Duration::from_secs(a.iniciar.prazo_pronto_s.max(1) + 2);
    let mut pronto = None;
    while inicio.elapsed() < prazo {
        let l = sessoes(&mut c)?;
        if let Some(s) = l.iter().find(|s| s.sessao == sessao) {
            match &s.estado.estado {
                Estado::Iniciando => {}
                Estado::Erro { motivo } | Estado::Encerrado { motivo } => {
                    pronto = Some(Err(motivo.clone()));
                    break;
                }
                _ => {
                    pronto = Some(Ok(inicio.elapsed()));
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let ok_iniciar = match &pronto {
        Some(Ok(t)) => {
            passo(
                Some(true),
                tr("Start", "Iniciar"),
                &trf!(
                    "session {sessao}, ready in {} s",
                    "sessão {sessao}, pronto em {} s",
                    argos_core::decimal(t.as_secs_f64(), 1)
                ),
            );
            true
        }
        Some(Err(m)) => {
            passo(Some(false), tr("Start", "Iniciar"), m);
            false
        }
        None => {
            passo(
                Some(false),
                tr("Start", "Iniciar"),
                &trf!(
                    "no ready signal in {} s",
                    "sem sinal de pronto em {} s",
                    a.iniciar.prazo_pronto_s
                ),
            );
            false
        }
    };
    declarado(&a);
    let custo = sessoes(&mut c)?
        .into_iter()
        .find(|s| s.sessao == sessao)
        .and_then(|s| s.estado.custo_usd);
    let _ = c.pedir(CorpoPedido::Dispensar {
        sessao: sessao.clone(),
    });
    println!(
        "{}",
        trf!(
            "Cost of the test: {}",
            "Custo do teste: {}",
            custo.map_or_else(|| tr("not reported", "não informado").to_owned(), dolares)
        )
    );
    if ok_iniciar {
        Ok(())
    } else {
        Err(Falha::nova(
            codigo::RECUSADO,
            trf!("The test of `{id}` failed", "O teste de `{id}` falhou"),
        ))
    }
}
