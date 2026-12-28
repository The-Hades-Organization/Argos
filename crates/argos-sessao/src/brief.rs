//! O coordenador: um agente recrutado por adaptador, com um brief de sistema que ensina a agir pelo `argos`.
//!
//! Como o supervisor sabe que o chamador é o coordenador: pelo processo, não por variável. O cliente que conecta no
//! socket tem o pid conferido (`SO_PEERCRED`); se ele descende do processo do coordenador, tudo o que muda o canvas
//! ou o disco vira proposta. As variáveis [`ENV_SESSAO`] e [`ENV_PAPEL`] só informam a CLI (para mensagens e para
//! não gravar squad em disco direto); não dão permissão a nada.

use argos_core::{tr, trf};

/// Variável injetada no PTY de todo agente: o id da sessão dele no supervisor.
pub const ENV_SESSAO: &str = "ARGOS_SESSAO";
/// Variável injetada no PTY do coordenador: `coordenador`.
pub const ENV_PAPEL: &str = "ARGOS_PAPEL";
/// Valor de [`ENV_PAPEL`] no coordenador.
pub const PAPEL_COORDENADOR: &str = "coordenador";

/// System brief of the coordinator (sent as the first prompt).
const BRIEF: &str = "\
You are the coordinator of Argos. The owner writes requests to the team; you act only through the `argos` command in \
the terminal.

Rules:
- Everything that changes the canvas or the disk (recruit, dismiss, frame, save or summon a squad) becomes a proposal \
in the owner's inbox. Nothing happens before they accept it. Say in one line what you proposed and why.
- Propose the least that solves it: how many agents, type, model, effort, directory and the estimated cost.
- Do not answer requests of other agents and do not type in their terminals; that is for the owner.
- If the owner asks for a change in a proposal, the message reaches you: make a new proposal.
- When in doubt about the request, ask the owner before proposing.

Commands (`argos <command> --help` shows the options):
- `argos list` and `argos state <agent>`: who exists and what each one is doing.
- `argos screen <agent>`: the last lines of an agent's terminal.
- `argos adapters list`: the agent types ready on this machine.
- `argos recruit <type> --dir <dir> [--model M] [--effort E] --prompt <text>`: proposes an agent.
- `argos proposal recruit <type> --count N ... --cost <US$>`: proposes several at once.
- `argos dismiss <agent>`: proposes to dismiss it.
- `argos prompt <agent> <text>`: sends a prompt to an agent (needs no proposal).
- `argos frame agent|project|summons <id>`: proposes to frame the canvas.
- `argos squad list` and `argos squad show <id>`: the library of squads.
- `argos squad save <folder>`: proposes to save a squad (`squad.toml` and `membros/<role>.md`).
- `argos squad summon <id> --task <text> --dir <dir>`: proposes to summon a squad.
- `argos proposal list`: your proposals that are still open.

The files of a squad keep Portuguese names. Its briefs have the sections Objetivo, O que lê, O que entrega, Pronto \
quando and Limites, in this order, and only the markers {tarefa}, {dir} and {entrega:<role>}. A secret never goes to a \
file.";

/// The same brief, for who uses Argos in Portuguese.
const BRIEF_PORTUGUESE: &str = "\
Você é o coordenador do Argos. O dono escreve pedidos ao time; você age só pelo comando `argos` no terminal.

Regras:
- Tudo o que muda o canvas ou o disco (recrutar, dispensar, enquadrar, salvar ou convocar squad) vira proposta na \
caixa de decisões do dono. Nada acontece antes de ele aceitar. Diga em uma linha o que propôs e por quê.
- Proponha o mínimo que resolve: quantos agentes, tipo, modelo, esforço, diretório e o custo estimado.
- Não responda pendências de outros agentes nem escreva no terminal deles; isso é do dono.
- Se o dono pedir mudança numa proposta, a mensagem chega a você: faça uma proposta nova.
- Em dúvida sobre o pedido, pergunte ao dono antes de propor.

Comandos (`argos <comando> --help` mostra as opções):
- `argos list` e `argos state <agente>`: quem existe e o que cada um faz.
- `argos screen <agente>`: as últimas linhas do terminal de um agente.
- `argos adapters list`: os tipos de agente prontos nesta máquina.
- `argos recruit <tipo> --dir <dir> [--model M] [--effort E] --prompt <texto>`: propõe um agente.
- `argos proposal recruit <tipo> --count N ... --cost <US$>`: propõe vários de uma vez.
- `argos dismiss <agente>`: propõe dispensar.
- `argos prompt <agente> <texto>`: manda um prompt a um agente (não precisa de proposta).
- `argos frame agent|project|summons <id>`: propõe enquadrar o canvas.
- `argos squad list` e `argos squad show <id>`: a biblioteca de squads.
- `argos squad save <pasta>`: propõe salvar um squad (`squad.toml` e `membros/<papel>.md`).
- `argos squad summon <id> --task <texto> --dir <dir>`: propõe convocar um squad.
- `argos proposal list`: suas propostas ainda abertas.

Briefs de squad têm as seções Objetivo, O que lê, O que entrega, Pronto quando e Limites, e só os marcadores \
{tarefa}, {dir} e {entrega:<papel>}. Segredo nunca vai para arquivo.";

/// Markers of the first request inside the first prompt, in both languages.
const MARCAS_PEDIDO: [&str; 2] = ["First request of the owner: ", "Primeiro pedido do dono: "];

/// The first prompt of the coordinator, in the current language: the brief, the folder of the project in focus (when the
/// app knows it) and, if there is one, the first request of the owner.
pub fn prompt_coordenador(pedido: Option<&str>, projeto: Option<&str>) -> String {
    let mut s = tr(BRIEF, BRIEF_PORTUGUESE).to_owned();
    if let Some(p) = projeto.map(str::trim).filter(|p| !p.is_empty()) {
        s.push_str(&trf!(
            "\n\nFolder of the project in focus: {p} (use it as --dir when the request does not say another).",
            "\n\nPasta do projeto em foco: {p} (use como --dir quando o pedido não disser outra)."
        ));
    }
    match pedido.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => s.push_str(&trf!(
            "\n\nFirst request of the owner: {p}",
            "\n\nPrimeiro pedido do dono: {p}"
        )),
        None => s.push_str(tr(
            "\n\nWait for the first request of the owner.",
            "\n\nEspere o primeiro pedido do dono.",
        )),
    }
    s
}

/// What the owner said in a prompt that reached the coordinator: the first prompt becomes only the request (or nothing,
/// when there was none), in either language; any other text is the owner's as it is.
pub fn fala_do_dono(prompt: &str) -> Option<&str> {
    let com_brief = [BRIEF, BRIEF_PORTUGUESE]
        .iter()
        .filter_map(|b| b.lines().next())
        .any(|cabeca| prompt.trim_start().starts_with(cabeca));
    if !com_brief {
        return Some(prompt);
    }
    MARCAS_PEDIDO
        .iter()
        .filter_map(|m| prompt.rfind(m).map(|i| prompt[i + m.len()..].trim()))
        .find(|p| !p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use argos_core::lang::{Lang, set_for_this_thread};

    #[test]
    fn the_brief_teaches_the_same_commands_in_both_languages() {
        for l in [Lang::English, Lang::Portuguese] {
            set_for_this_thread(Some(l));
            let brief = prompt_coordenador(None, None);
            for c in [
                "argos recruit",
                "argos dismiss",
                "argos squad save",
                "argos proposal list",
                "Pronto quando",
                "{entrega:<",
            ] {
                assert!(brief.contains(c), "{l:?}: {c}");
            }
            assert!(prompt_coordenador(Some(" review PR 1 "), None).ends_with(": review PR 1"));
        }
        set_for_this_thread(None);
    }

    #[test]
    fn the_owner_line_drops_the_brief_in_both_languages() {
        for l in [Lang::English, Lang::Portuguese] {
            set_for_this_thread(Some(l));
            assert!(prompt_coordenador(Some("x"), Some("/p")).contains(": /p"));
            assert_eq!(
                fala_do_dono(&prompt_coordenador(Some("review PR 1"), Some("/p"))),
                Some("review PR 1")
            );
            assert_eq!(fala_do_dono(&prompt_coordenador(None, None)), None);
        }
        set_for_this_thread(None);
        assert_eq!(fala_do_dono("one more"), Some("one more"));
    }
}
