//! `argos`: a CLI do Argos e o supervisor de sessões (`argos serve`).

mod cli;
mod servidor;

use clap::{Parser, Subcommand};

use cli::adaptadores::ComandoAdaptadores;
use cli::agentes::{Coordenador, OpcoesRecrutar, TipoAlvo};
use cli::propostas::ComandoProposta;
use cli::squads::ComandoSquad;
pub(crate) use servidor::agora;

/// Argos: canvas de agentes do Hades. Esta CLI fala com o supervisor de sessões, que é dono dos terminais.
///
/// Códigos de saída: 0 ok; 1 falha; 2 uso inválido; 3 supervisor fora (não roda, não responde ou não subiu);
/// 4 não achou (agente, pendência, proposta, adaptador, squad); 5 recusado (não declarado, janela vencida, só o
/// dono pode).
#[derive(Parser)]
#[command(name = "argos", version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Sobe o supervisor de sessões (desacoplado do terminal, a menos que --primeiro-plano).
    Serve {
        /// Roda neste terminal, com o log na saída de erro.
        #[arg(long)]
        primeiro_plano: bool,
        #[arg(long, hide = true)]
        desacoplar: bool,
    },
    /// Para o supervisor (os agentes são encerrados).
    Parar,
    /// Recruta um agente.
    Recrutar(OpcoesRecrutar),
    /// Recruta o coordenador (um só vivo por vez).
    Coordenador(Coordenador),
    /// Manda um prompt a um agente (`-` lê da entrada padrão).
    Prompt { agente: String, texto: String },
    /// Responde a pendência de um agente: recomendada, um número, permitir, sempre, negar, aprovar, recusar,
    /// mudar ou texto (com --texto).
    Responder {
        agente: String,
        escolha: Option<String>,
        /// Texto livre (pergunta) ou da mudança (plano); `-` lê da entrada padrão.
        #[arg(long)]
        texto: Option<String>,
    },
    /// Dispensa um agente, com 5 s para desfazer.
    Dispensar { agente: String },
    /// Desfaz a última dispensa (ou a do token).
    Desfazer { token: Option<String> },
    /// Os agentes do supervisor.
    Listar {
        #[arg(long)]
        json: bool,
    },
    /// Estado de um agente, com a pendência e as opções.
    Estado {
        agente: String,
        #[arg(long)]
        json: bool,
    },
    /// As últimas linhas do terminal de um agente.
    Tela {
        agente: String,
        /// Quantas linhas (padrão: a tela inteira).
        #[arg(long)]
        linhas: Option<usize>,
        /// Linhas acima do fim.
        #[arg(long, default_value_t = 0)]
        rolagem: u32,
    },
    /// Troca o modelo de um agente no meio do trabalho (quando o adaptador declara).
    TrocarModelo { agente: String, modelo: String },
    /// Enquadra o canvas num agente, projeto ou convocação.
    Enquadrar { tipo: TipoAlvo, id: String },
    /// Adaptadores de agente.
    Adaptadores {
        #[command(subcommand)]
        comando: ComandoAdaptadores,
    },
    /// Squads: times salvos e reutilizáveis.
    Squad {
        #[command(subcommand)]
        comando: ComandoSquad,
    },
    /// Propostas (o que o coordenador quer fazer e o dono decide).
    Proposta {
        #[command(subcommand)]
        comando: ComandoProposta,
    },
}

fn rodar(c: Comando) -> cli::Resultado {
    match c {
        Comando::Serve {
            primeiro_plano,
            desacoplar,
        } => servidor::serve(servidor::OpcoesServe {
            primeiro_plano,
            desacoplar,
        })
        .map_err(|m| cli::Falha::nova(cli::codigo::SUPERVISOR, m)),
        Comando::Parar => cli::agentes::parar(),
        Comando::Recrutar(a) => cli::agentes::recrutar(a),
        Comando::Coordenador(a) => cli::agentes::coordenador(a),
        Comando::Prompt { agente, texto } => cli::agentes::prompt(&agente, &texto),
        Comando::Responder {
            agente,
            escolha,
            texto,
        } => cli::agentes::responder(&agente, escolha.as_deref(), texto.as_deref()),
        Comando::Dispensar { agente } => cli::agentes::dispensar(&agente),
        Comando::Desfazer { token } => cli::agentes::desfazer(token),
        Comando::Listar { json } => cli::agentes::listar(json),
        Comando::Estado { agente, json } => cli::agentes::estado(&agente, json),
        Comando::Tela {
            agente,
            linhas,
            rolagem,
        } => cli::agentes::tela(&agente, linhas, rolagem),
        Comando::TrocarModelo { agente, modelo } => cli::agentes::trocar_modelo(&agente, &modelo),
        Comando::Enquadrar { tipo, id } => cli::agentes::enquadrar(tipo, &id),
        Comando::Adaptadores { comando } => cli::adaptadores::rodar(comando),
        Comando::Squad { comando } => cli::squads::rodar(comando),
        Comando::Proposta { comando } => cli::propostas::rodar(comando),
    }
}

fn main() {
    let c = Cli::parse();
    if let Err(f) = rodar(c.comando) {
        eprintln!("argos: {}", f.mensagem);
        std::process::exit(f.codigo);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn definicao_da_cli_e_valida() {
        use clap::CommandFactory;
        super::Cli::command().debug_assert();
    }
}
