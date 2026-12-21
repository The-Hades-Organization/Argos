//! `argos adaptadores`: listar os tipos (com o estado de cada um) e testar o contrato de um.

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
    /// Os tipos de agente: de fábrica e seus, prontos ou com o motivo.
    Listar {
        #[arg(long)]
        json: bool,
    },
    /// Sobe um agente de prova e confere cada parte do contrato.
    Testar {
        id: String,
        /// Diretório do agente de prova (padrão: o atual).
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

fn listar(json: bool) -> Resultado {
    let r = registro();
    let path = std::env::var("PATH").ok();
    let linhas: Vec<(String, String, String, Result<String, String>)> = r
        .entradas()
        .map(|e| {
            let origem = match &e.origem {
                Origem::Fabrica => "de fábrica".to_owned(),
                Origem::Usuario(p) if e.tem_fabrica => {
                    format!("seu, no lugar do de fábrica ({})", p.display())
                }
                Origem::Usuario(p) => format!("seu ({})", p.display()),
            };
            let (nome, estado) = match (&e.adaptador, &e.erro) {
                (Some(a), _) => (
                    a.identidade.nome.clone(),
                    match disponibilidade(a, path.as_deref()) {
                        Disponibilidade::Pronto { .. } => Ok("pronto".to_owned()),
                        Disponibilidade::Indisponivel { motivo } => Err(motivo),
                    },
                ),
                (None, Some(err)) => (e.id.clone(), Err(format!("não carrega: {err}"))),
                (None, None) => (e.id.clone(), Err("não carrega".to_owned())),
            };
            (e.id.clone(), nome, origem, estado)
        })
        .collect();
    if json {
        let v: Vec<serde_json::Value> = linhas
            .iter()
            .map(|(id, nome, origem, estado)| {
                let troca = r
                    .adaptador(id)
                    .map(|a| a.motivo_sem_troca().is_none())
                    .unwrap_or(false);
                serde_json::json!({
                    "id": id,
                    "nome": nome,
                    "origem": origem,
                    "pronto": estado.is_ok(),
                    "motivo": estado.as_ref().err(),
                    "trocar_modelo": troca,
                })
            })
            .collect();
        return imprimir_json(&v);
    }
    let t: Vec<Vec<String>> = linhas
        .into_iter()
        .map(|(id, nome, origem, estado)| {
            vec![
                id,
                nome,
                origem,
                match estado {
                    Ok(s) => s,
                    Err(m) => format!("indisponível: {m}"),
                },
            ]
        })
        .collect();
    println!("{}", tabela(&["ID", "NOME", "ORIGEM", "ESTADO"], &t));
    Ok(())
}

fn passo(ok: Option<bool>, parte: &str, detalhe: &str) {
    let marca = match ok {
        Some(true) => "ok",
        Some(false) => "FALHOU",
        None => "—",
    };
    println!("{marca:>6}  {parte}: {detalhe}");
}

/// O que o contrato declara, parte a parte (sem processo).
fn declarado(a: &Adaptador) {
    let mp = match &a.mandar_prompt {
        Some(MandarPrompt::Colar { .. }) => "cola entre marcadores de colagem",
        Some(MandarPrompt::Digitar { .. }) => "digita o texto",
        Some(MandarPrompt::Arquivo { .. }) => "grava num arquivo e avisa",
        Some(MandarPrompt::Argumento { .. }) => {
            "recria o processo com o texto (não suportado ainda)"
        }
        None => "não declara",
    };
    passo(Some(a.mandar_prompt.is_some()), "Mandar prompt", mp);
    let n = a.comandos.as_ref().map_or(0, |c| c.nativos.len());
    passo(None, "Comandos", &format!("{n} nativos"));
    let le = &a.ler_estado;
    let mut fontes = Vec::new();
    if le.eventos.is_some() {
        fontes.push("eventos do diário".to_owned());
    }
    if le.sessao.is_some() {
        fontes.push("arquivo de sessão".to_owned());
    }
    if !le.tela.is_empty() {
        fontes.push(format!("{} padrões de tela", le.tela.len()));
    }
    if fontes.is_empty() {
        fontes.push("só a saída do processo".into());
    }
    passo(None, "Ler estado", &fontes.join(", "));
    let r = a.responder.as_ref();
    let mut resp = Vec::new();
    if r.is_some_and(|r| r.permissao.is_some()) {
        resp.push("permissão");
    }
    if r.is_some_and(|r| r.pergunta.is_some()) {
        resp.push("pergunta");
    }
    if r.is_some_and(|r| r.plano.is_some()) {
        resp.push("plano");
    }
    passo(
        None,
        "Responder",
        &if resp.is_empty() {
            "não declara".to_owned()
        } else {
            resp.join(", ")
        },
    );
    passo(
        None,
        "Custo e contexto",
        if a.custo_contexto.is_some() {
            "declara"
        } else {
            "não declara"
        },
    );
    passo(
        None,
        "Trocar modelo",
        a.motivo_sem_troca().unwrap_or("declara"),
    );
}

fn testar(id: &str, dir: Option<String>) -> Resultado {
    let r = registro();
    let e = r
        .entrada(id)
        .ok_or_else(|| Falha::nova(codigo::NAO_ACHOU, format!("Não há adaptador `{id}`")))?;
    println!("Teste do adaptador {id}");
    let a = match (&e.adaptador, &e.erro) {
        (Some(a), _) => {
            passo(
                Some(true),
                "Identidade",
                &format!("{} (contrato {})", a.identidade.nome, a.contrato),
            );
            a.clone()
        }
        (None, err) => {
            let m = err
                .as_ref()
                .map_or_else(|| "não carrega".to_owned(), |e| e.to_string());
            passo(Some(false), "Identidade", &m);
            return Err(Falha::nova(
                codigo::RECUSADO,
                format!("O adaptador `{id}` não carrega"),
            ));
        }
    };
    if let Disponibilidade::Indisponivel { motivo } =
        disponibilidade(&a, std::env::var("PATH").ok().as_deref())
    {
        passo(Some(false), "Iniciar", &motivo);
        return Err(Falha::nova(codigo::RECUSADO, motivo));
    }
    let dir = match dir {
        Some(d) => d,
        None => std::env::current_dir()
            .map(|d| d.to_string_lossy().into_owned())
            .map_err(|e| Falha::nova(codigo::FALHA, format!("diretório atual: {e}")))?,
    };
    let mut c = conectar(true)?;
    let pedido = PedidoRecrutar {
        adaptador: id.to_owned(),
        dir,
        nome: Some(format!("teste de {id}")),
        ..Default::default()
    };
    let sessao = match c.pedir(CorpoPedido::Recrutar { pedido }) {
        Ok(CorpoServidor::Recrutado { sessao }) => sessao,
        Ok(outro) => return Err(inesperada(&outro)),
        Err(e) => {
            let f: Falha = e.into();
            passo(Some(false), "Iniciar", &f.mensagem);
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
                "Iniciar",
                &format!("sessão {sessao}, pronto em {:.1} s", t.as_secs_f32()).replace('.', ","),
            );
            true
        }
        Some(Err(m)) => {
            passo(Some(false), "Iniciar", m);
            false
        }
        None => {
            passo(
                Some(false),
                "Iniciar",
                &format!("sem sinal de pronto em {} s", a.iniciar.prazo_pronto_s),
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
        "Custo do teste: {}",
        custo.map_or_else(|| "não informado".to_owned(), dolares)
    );
    if ok_iniciar {
        Ok(())
    } else {
        Err(Falha::nova(
            codigo::RECUSADO,
            format!("O teste de `{id}` falhou"),
        ))
    }
}
