//! `argos proposta`: o que o coordenador usa para propor (e o dono, para listar e decidir).
//!
//! Do coordenador, os comandos diretos (`recrutar`, `dispensar`, `enquadrar`, `squad salvar`, `squad convocar`) já
//! viram proposta no supervisor; `proposta …` propõe explicitamente, de quem quer que venha.

use argos_core::estado::Escolha;
use argos_core::proposta::{PedidoRecrutar, Proposta};
use argos_core::protocolo::{CorpoPedido, CorpoServidor};
use clap::{Subcommand, ValueEnum};

use super::agentes::{OpcoesRecrutar, TipoAlvo, alvo};
use super::{
    Falha, Resultado, achar, codigo, conectar, dolares, imprimir_json, inesperada, sessoes, tabela,
    texto_ou_stdin,
};

#[derive(Subcommand)]
pub enum ComandoProposta {
    /// Propostas abertas.
    Listar {
        #[arg(long)]
        json: bool,
    },
    /// O dono decide: aceitar, mudar (com --texto) ou cancelar.
    Decidir {
        proposta: String,
        decisao: Decisao,
        /// O que mudar (com `mudar`); `-` lê da entrada padrão.
        #[arg(long)]
        texto: Option<String>,
    },
    /// Propõe recrutar um ou mais agentes do mesmo tipo.
    Recrutar {
        #[command(flatten)]
        recrutar: OpcoesRecrutar,
        /// Quantos agentes.
        #[arg(long, default_value_t = 1)]
        quantos: usize,
        /// Custo estimado, em US$.
        #[arg(long)]
        custo: Option<f64>,
    },
    /// Propõe dispensar agentes.
    Dispensar {
        #[arg(required = true)]
        agentes: Vec<String>,
    },
    /// Propõe enquadrar o canvas.
    Enquadrar { tipo: TipoAlvo, id: String },
    /// Propõe convocar um squad.
    Convocar {
        squad: String,
        #[command(flatten)]
        convocar: super::squads::OpcoesConvocar,
    },
    /// Propõe salvar um squad (pasta com `squad.toml` e `membros/<papel>.md`).
    SalvarSquad {
        #[command(flatten)]
        salvar: super::squads::OpcoesSalvar,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Decisao {
    Aceitar,
    Mudar,
    Cancelar,
}

fn propor(proposta: Proposta) -> Resultado {
    let mut c = conectar(true)?;
    match c.pedir(CorpoPedido::Propor {
        proposta,
        autor: std::env::var(argos_sessao::ENV_SESSAO).ok(),
    })? {
        CorpoServidor::PropostaRegistrada { proposta } => {
            println!("Proposta {proposta} enviada ao dono; nada acontece até ele aceitar.");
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
                        .ok_or_else(|| Falha::uso("`mudar` precisa de `--texto`"))?,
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
                return Err(Falha::uso("`--quantos` precisa ser 1 ou mais"));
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
            println!("Nenhuma proposta: o supervisor não está rodando.");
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
        println!("Nenhuma proposta aberta.");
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
    println!("{}", tabela(&["PROPOSTA", "AUTOR", "O QUÊ"], &linhas));
    Ok(())
}
