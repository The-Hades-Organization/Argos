//! `argos proposal`: what the coordinator uses to propose (and the owner, to list and decide).
//!
//! Do coordenador, os comandos diretos (`recrutar`, `dispensar`, `enquadrar`, `squad salvar`, `squad convocar`) já
//! viram proposta no supervisor; `proposta …` propõe explicitamente, de quem quer que venha.

use argos_core::estado::Escolha;
use argos_core::proposta::{PedidoRecrutar, Proposta};
use argos_core::protocolo::{CorpoPedido, CorpoServidor};
use argos_core::tr;
use argos_core::trf;
use clap::{Subcommand, ValueEnum};

use super::agentes::{OpcoesRecrutar, TipoAlvo, alvo};
use super::{
    Falha, Resultado, achar, codigo, conectar, dolares, imprimir_json, inesperada, sessoes, tabela,
    texto_ou_stdin,
};

#[derive(Subcommand)]
pub enum ComandoProposta {
    /// Open proposals.
    #[command(name = "list", alias = "listar")]
    Listar {
        #[arg(long)]
        json: bool,
    },
    /// The owner decides: accept, change (with --text) or cancel.
    #[command(name = "decide", alias = "decidir")]
    Decidir {
        #[arg(value_name = "PROPOSAL")]
        proposta: String,
        #[arg(value_name = "DECISION")]
        decisao: Decisao,
        /// What to change (with `change`); `-` reads it from the standard input.
        #[arg(long = "text", alias = "texto", value_name = "TEXT")]
        texto: Option<String>,
    },
    /// Proposes to recruit one or more agents of the same type.
    #[command(name = "recruit", alias = "recrutar")]
    Recrutar {
        #[command(flatten)]
        recrutar: OpcoesRecrutar,
        /// How many agents.
        #[arg(
            long = "count",
            alias = "quantos",
            value_name = "N",
            default_value_t = 1
        )]
        quantos: usize,
        /// Estimated cost, in US$.
        #[arg(long = "cost", alias = "custo", value_name = "USD")]
        custo: Option<f64>,
    },
    /// Proposes to dismiss agents.
    #[command(name = "dismiss", alias = "dispensar")]
    Dispensar {
        #[arg(required = true, value_name = "AGENT")]
        agentes: Vec<String>,
    },
    /// Proposes to frame the canvas.
    #[command(name = "frame", alias = "enquadrar")]
    Enquadrar {
        #[arg(value_name = "KIND")]
        tipo: TipoAlvo,
        id: String,
    },
    /// Proposes to summon a squad.
    #[command(name = "summon", alias = "convocar")]
    Convocar {
        squad: String,
        #[command(flatten)]
        convocar: super::squads::OpcoesConvocar,
    },
    /// Proposes to save a squad (folder with `squad.toml` and `membros/<role>.md`).
    #[command(name = "save-squad", alias = "salvar-squad")]
    SalvarSquad {
        #[command(flatten)]
        salvar: super::squads::OpcoesSalvar,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Decisao {
    #[value(name = "accept", alias = "aceitar")]
    Aceitar,
    #[value(name = "change", alias = "mudar")]
    Mudar,
    #[value(name = "cancel", alias = "cancelar")]
    Cancelar,
}

fn propor(proposta: Proposta) -> Resultado {
    let mut c = conectar(true)?;
    match c.pedir(CorpoPedido::Propor {
        proposta,
        autor: std::env::var(argos_sessao::ENV_SESSAO).ok(),
    })? {
        CorpoServidor::PropostaRegistrada { proposta } => {
            println!(
                "{}",
                trf!(
                    "Proposal {proposta} sent to the owner; nothing happens until they accept it.",
                    "Proposta {proposta} enviada ao dono; nada acontece até ele aceitar."
                )
            );
            Ok(())
        }
        outro => Err(inesperada(&outro)),
    }
}

pub fn rodar(c: ComandoProposta) -> Resultado {
    match c {
        ComandoProposta::Listar { json } => listar(json),
        ComandoProposta::Decidir {
            proposta,
            decisao,
            texto,
        } => {
            let escolha = match decisao {
                Decisao::Aceitar => Escolha::Aceitar,
                Decisao::Cancelar => Escolha::Cancelar,
                Decisao::Mudar => Escolha::Mudar(
                    texto
                        .as_deref()
                        .map(texto_ou_stdin)
                        .transpose()?
                        .filter(|t| !t.trim().is_empty())
                        .ok_or_else(|| {
                            Falha::uso(tr("`change` needs `--text`", "`mudar` precisa de `--text`"))
                        })?,
                ),
            };
            let mut c = conectar(false)?;
            match c.pedir(CorpoPedido::DecidirProposta { proposta, escolha })? {
                CorpoServidor::Executado { sessoes, mensagem } => {
                    println!("{mensagem}");
                    for s in sessoes {
                        println!("  {s}");
                    }
                    Ok(())
                }
                outro => Err(inesperada(&outro)),
            }
        }
        ComandoProposta::Recrutar {
            recrutar,
            quantos,
            custo,
        } => {
            if quantos == 0 {
                return Err(Falha::uso(tr(
                    "`--count` has to be 1 or more",
                    "`--count` precisa ser 1 ou mais",
                )));
            }
            let p: PedidoRecrutar = recrutar.pedido()?;
            propor(Proposta::Recrutar {
                agentes: vec![p; quantos],
                custo_estimado_usd: custo,
            })
        }
        ComandoProposta::Dispensar { agentes } => {
            let mut c = conectar(false)?;
            let l = sessoes(&mut c)?;
            let ids = agentes
                .iter()
                .map(|a| achar(&l, a).map(|s| s.sessao.clone()))
                .collect::<Result<Vec<_>, _>>()?;
            propor(Proposta::Dispensar { sessoes: ids })
        }
        ComandoProposta::Enquadrar { tipo, id } => {
            let mut c = conectar(false)?;
            let a = alvo(&mut c, tipo, &id)?;
            propor(Proposta::Enquadrar { alvo: a })
        }
        ComandoProposta::Convocar { squad, convocar } => propor(convocar.proposta(squad)?),
        ComandoProposta::SalvarSquad { salvar } => propor(salvar.proposta()?),
    }
}

fn listar(json: bool) -> Resultado {
    let mut c = match conectar(false) {
        Ok(c) => c,
        Err(f) if f.codigo == codigo::SUPERVISOR && !json => {
            println!(
                "{}",
                tr(
                    "No proposals: the supervisor is not running.",
                    "Nenhuma proposta: o supervisor não está rodando."
                )
            );
            return Ok(());
        }
        Err(f) => return Err(f),
    };
    let ps = match c.pedir(CorpoPedido::ListarPropostas)? {
        CorpoServidor::Propostas { propostas } => propostas,
        outro => return Err(inesperada(&outro)),
    };
    if json {
        return imprimir_json(&ps);
    }
    if ps.is_empty() {
        println!("{}", tr("No open proposals.", "Nenhuma proposta aberta."));
        return Ok(());
    }
    let linhas: Vec<Vec<String>> = ps
        .iter()
        .map(|p| {
            let custo = match &p.proposta {
                Proposta::Recrutar {
                    custo_estimado_usd: Some(v),
                    ..
                } => format!(" · {}", dolares(*v)),
                _ => String::new(),
            };
            vec![
                p.id.clone(),
                p.autor.clone().unwrap_or_else(|| "—".into()),
                format!("{}{custo}", p.pendencia.resumo),
            ]
        })
        .collect();
    println!(
        "{}",
        tabela(
            &[
                tr("PROPOSAL", "PROPOSTA"),
                tr("AUTHOR", "AUTOR"),
                tr("WHAT", "O QUÊ")
            ],
            &linhas
        )
    );
    Ok(())
}
