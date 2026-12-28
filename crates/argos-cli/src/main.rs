//! `argos`: the CLI of Argos and the session supervisor (`argos serve`).

mod cli;
mod servidor;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};

use cli::adaptadores::ComandoAdaptadores;
use cli::agentes::{Coordenador, OpcoesRecrutar, TipoAlvo};
use cli::propostas::ComandoProposta;
use cli::squads::ComandoSquad;
pub(crate) use servidor::agora;

/// Argos: the agent canvas of Hades. This CLI talks to the session supervisor, which owns the terminals.
///
/// Exit codes: 0 ok; 1 failure; 2 invalid use; 3 supervisor down (not running, not answering or did not start);
/// 4 not found (agent, request, proposal, adapter, squad); 5 refused (not declared, too late, only the owner can).
///
/// Every command and option has its Portuguese name of before 0.3.0 as an alias, so scripts keep working.
#[derive(Parser)]
#[command(name = "argos", version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    comando: Comando,
}

#[derive(Subcommand)]
enum Comando {
    /// Starts the session supervisor (detached from the terminal, unless --foreground).
    Serve {
        /// Runs in this terminal, with the log on the standard error.
        #[arg(long = "foreground", alias = "primeiro-plano")]
        primeiro_plano: bool,
        #[arg(long = "detach", alias = "desacoplar", hide = true)]
        desacoplar: bool,
    },
    /// Stops the supervisor (the agents are ended).
    #[command(name = "stop", alias = "parar")]
    Parar,
    /// Recruits an agent.
    #[command(name = "recruit", alias = "recrutar")]
    Recrutar(OpcoesRecrutar),
    /// Recruits the coordinator (only one alive at a time).
    #[command(name = "coordinator", alias = "coordenador")]
    Coordenador(Coordenador),
    /// Sends a prompt to an agent (`-` reads it from the standard input).
    Prompt {
        #[arg(value_name = "AGENT")]
        agente: String,
        #[arg(value_name = "TEXT")]
        texto: String,
    },
    /// Answers the request of an agent: recommended, a number, allow, always, deny, approve, decline, change or text
    /// (with --text).
    #[command(name = "answer", alias = "responder")]
    Responder {
        #[arg(value_name = "AGENT")]
        agente: String,
        #[arg(value_name = "CHOICE")]
        escolha: Option<String>,
        /// Free text (question) or what to change (plan); `-` reads it from the standard input.
        #[arg(long = "text", alias = "texto", value_name = "TEXT")]
        texto: Option<String>,
    },
    /// Dismisses an agent, with 5 s to undo.
    #[command(name = "dismiss", alias = "dispensar")]
    Dispensar {
        #[arg(value_name = "AGENT")]
        agente: String,
    },
    /// Undoes the last dismissal (or the one of the token).
    #[command(name = "undo", alias = "desfazer")]
    Desfazer { token: Option<String> },
    /// The supervisor's agents.
    #[command(name = "list", alias = "listar")]
    Listar {
        #[arg(long)]
        json: bool,
    },
    /// State of an agent, with its request and the options.
    #[command(name = "state", alias = "estado")]
    Estado {
        #[arg(value_name = "AGENT")]
        agente: String,
        #[arg(long)]
        json: bool,
    },
    /// An agent's conversation read from its session file: what reached it as a prompt and what it answered.
    #[command(name = "conversation", alias = "conversa")]
    Conversa {
        #[arg(value_name = "AGENT")]
        agente: String,
        #[arg(long)]
        json: bool,
    },
    /// The last lines of an agent's terminal.
    #[command(name = "screen", alias = "tela")]
    Tela {
        #[arg(value_name = "AGENT")]
        agente: String,
        /// How many lines (default: the whole screen).
        #[arg(long = "lines", alias = "linhas", value_name = "LINES")]
        linhas: Option<usize>,
        /// Lines above the end.
        #[arg(
            long = "scroll",
            alias = "rolagem",
            value_name = "LINES",
            default_value_t = 0
        )]
        rolagem: u32,
    },
    /// Switches the model of an agent in the middle of the work (when the adapter declares it).
    #[command(name = "switch-model", alias = "trocar-modelo")]
    TrocarModelo {
        #[arg(value_name = "AGENT")]
        agente: String,
        #[arg(value_name = "MODEL")]
        modelo: String,
    },
    /// Frames the canvas on an agent, a project or a summons.
    #[command(name = "frame", alias = "enquadrar")]
    Enquadrar {
        #[arg(value_name = "KIND")]
        tipo: TipoAlvo,
        id: String,
    },
    /// Agent adapters.
    #[command(name = "adapters", alias = "adaptadores")]
    Adaptadores {
        #[command(subcommand)]
        comando: ComandoAdaptadores,
    },
    /// Squads: saved teams to use again.
    Squad {
        #[command(subcommand)]
        comando: ComandoSquad,
    },
    /// Proposals (what an agent wants to do and the owner decides).
    #[command(name = "proposal", alias = "proposta")]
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
        Comando::Conversa { agente, json } => cli::agentes::conversa(&agente, json),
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

/// The definition of the CLI, with the help in the current language.
fn command() -> clap::Command {
    cli::help::localized(Cli::command())
}

fn main() {
    let (env, paths) = cli::caminhos();
    argos_core::lang::load(&env, &paths.preferencias());
    let matches = command().get_matches();
    let c = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    if let Err(f) = rodar(c.comando) {
        eprintln!("argos: {}", f.mensagem);
        std::process::exit(f.codigo);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_definition_is_valid_in_both_languages() {
        use argos_core::lang::{Lang, set_for_this_thread};
        for l in [Lang::English, Lang::Portuguese] {
            set_for_this_thread(Some(l));
            command().debug_assert();
        }
        assert!(
            command()
                .render_help()
                .to_string()
                .contains("Recruta um agente")
        );
        set_for_this_thread(Some(Lang::English));
        let help = command().render_help().to_string();
        assert!(help.contains("Recruits an agent"), "{help}");
        assert!(!help.contains("recrutar"), "{help}");
    }

    /// Scripts written for 0.2.0: each Portuguese name is read as the English one.
    #[test]
    fn the_names_of_0_2_0_still_work() {
        for (old, new) in [
            (
                "serve --primeiro-plano --desacoplar",
                "serve --foreground --detach",
            ),
            ("parar", "stop"),
            (
                "recrutar shell --dir /x --modelo m --esforco e --prompt p --nome n --retomar r --projeto j --quieto",
                "recruit shell --dir /x --model m --effort e --prompt p --name n --resume r --project j --quiet",
            ),
            (
                "coordenador --adaptador shell --modelo m --esforco e --pedido p --sem-brief --mostrar-brief",
                "coordinator --adapter shell --model m --effort e --request p --no-brief --show-brief",
            ),
            ("responder a texto --texto t", "answer a texto --text t"),
            ("dispensar a", "dismiss a"),
            ("desfazer t", "undo t"),
            ("listar --json", "list --json"),
            ("estado a --json", "state a --json"),
            (
                "tela a --linhas 5 --rolagem 2",
                "screen a --lines 5 --scroll 2",
            ),
            ("trocar-modelo a m", "switch-model a m"),
            ("enquadrar agente a", "frame agent a"),
            ("enquadrar projeto a", "frame project a"),
            ("enquadrar convocacao a", "frame summons a"),
            ("adaptadores listar --json", "adapters list --json"),
            (
                "adaptadores testar shell --dir /x",
                "adapters test shell --dir /x",
            ),
            ("squad listar --json", "squad list --json"),
            ("squad mostrar s", "squad show s"),
            (
                "squad salvar p --escopo projeto --revisao-base 2",
                "squad save p --scope project --base-revision 2",
            ),
            ("squad aposentar s", "squad retire s"),
            (
                "squad convocar s --tarefa t --branch b --ref r",
                "squad summon s --task t --branch b --ref r",
            ),
            ("proposta listar", "proposal list"),
            ("proposta decidir p aceitar", "proposal decide p accept"),
            (
                "proposta decidir p mudar --texto t",
                "proposal decide p change --text t",
            ),
            ("proposta decidir p cancelar", "proposal decide p cancel"),
            (
                "proposta recrutar shell --quantos 2 --custo 1.5",
                "proposal recruit shell --count 2 --cost 1.5",
            ),
            ("proposta dispensar a b", "proposal dismiss a b"),
            ("proposta enquadrar agente a", "proposal frame agent a"),
            (
                "proposta convocar s --tarefa t",
                "proposal summon s --task t",
            ),
            ("proposta salvar-squad p", "proposal save-squad p"),
        ] {
            // The matches keep the text as it was typed, so only the structure and the values that are not enums are
            // compared.
            let read = |line: &str| {
                let args = std::iter::once("argos").chain(line.split(' '));
                let m = Cli::command()
                    .try_get_matches_from(args)
                    .unwrap_or_else(|e| panic!("{line}: {e}"));
                Cli::from_arg_matches(&m).unwrap_or_else(|e| panic!("{line}: {e}"));
                path_and_ids(&m)
            };
            assert_eq!(read(old), read(new), "{old}");
        }
    }

    /// The subcommands taken, and the ids of the arguments given.
    fn path_and_ids(m: &clap::ArgMatches) -> Vec<String> {
        let mut v: Vec<String> = m
            .ids()
            .filter(|id| {
                m.value_source(id.as_str()) == Some(clap::parser::ValueSource::CommandLine)
            })
            .map(ToString::to_string)
            .collect();
        if let Some((name, sub)) = m.subcommand() {
            v.push(format!("> {name}"));
            v.extend(path_and_ids(sub));
        }
        v
    }
}
