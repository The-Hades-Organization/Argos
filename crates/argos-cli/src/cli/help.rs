//! The help in Portuguese. The definition in `main.rs` and in the commands is in English.

use clap::Command;

/// Help by command (`squad save`) and by argument (`squad save pasta`, with the id of the argument). The empty key is
/// the CLI itself.
const PORTUGUESE: &[(&str, &str)] = &[
    (
        "",
        "Argos: canvas de agentes do Hades. Esta CLI fala com o supervisor de sessões, que é dono dos terminais.",
    ),
    (
        "serve",
        "Sobe o supervisor de sessões (desacoplado do terminal, a menos que --foreground).",
    ),
    (
        "serve primeiro_plano",
        "Roda neste terminal, com o log na saída de erro.",
    ),
    ("stop", "Para o supervisor (os agentes são encerrados)."),
    ("recruit", "Recruta um agente."),
    ("coordinator", "Recruta o coordenador (um só vivo por vez)."),
    (
        "prompt",
        "Manda um prompt a um agente (`-` lê da entrada padrão).",
    ),
    (
        "answer",
        "Responde a pendência de um agente: recommended, um número, allow, always, deny, approve, decline, change ou text (com --text).",
    ),
    (
        "answer texto",
        "Texto livre (pergunta) ou da mudança (plano); `-` lê da entrada padrão.",
    ),
    ("dismiss", "Dispensa um agente, com 5 s para desfazer."),
    ("undo", "Desfaz a última dispensa (ou a do token)."),
    ("list", "Os agentes do supervisor."),
    ("state", "Estado de um agente, com a pendência e as opções."),
    (
        "conversation",
        "A conversa de um agente lida do arquivo de sessão: o que chegou como prompt e o que ele respondeu.",
    ),
    ("screen", "As últimas linhas do terminal de um agente."),
    ("screen linhas", "Quantas linhas (padrão: a tela inteira)."),
    ("screen rolagem", "Linhas acima do fim."),
    (
        "switch-model",
        "Troca o modelo de um agente no meio do trabalho (quando o adaptador declara).",
    ),
    (
        "frame",
        "Enquadra o canvas num agente, projeto ou convocação.",
    ),
    ("adapters", "Adaptadores de agente."),
    ("squad", "Squads: times salvos e reutilizáveis."),
    (
        "proposal",
        "Propostas (o que um agente quer fazer e o dono decide).",
    ),
    (
        "recruit tipo",
        "Tipo de agente (id do adaptador: claude-code, codex, shell…).",
    ),
    (
        "proposal recruit tipo",
        "Tipo de agente (id do adaptador: claude-code, codex, shell…).",
    ),
    ("recruit dir", "Diretório de trabalho (padrão: o atual)."),
    (
        "proposal recruit dir",
        "Diretório de trabalho (padrão: o atual).",
    ),
    (
        "recruit prompt",
        "Prompt inicial; `-` lê da entrada padrão.",
    ),
    (
        "proposal recruit prompt",
        "Prompt inicial; `-` lê da entrada padrão.",
    ),
    ("recruit nome", "Nome do nó (padrão: tipo e número)."),
    (
        "proposal recruit nome",
        "Nome do nó (padrão: tipo e número).",
    ),
    (
        "recruit retomar",
        "Retoma esta sessão do agente (quando o adaptador sabe retomar).",
    ),
    (
        "proposal recruit retomar",
        "Retoma esta sessão do agente (quando o adaptador sabe retomar).",
    ),
    ("recruit projeto", "Projeto (agrupa no canvas)."),
    ("proposal recruit projeto", "Projeto (agrupa no canvas)."),
    ("recruit quieto", "Só imprime o id da sessão."),
    ("proposal recruit quieto", "Só imprime o id da sessão."),
    ("coordinator adaptador", "Tipo de agente do coordenador."),
    (
        "coordinator dir",
        "Diretório (padrão: `<estado do Argos>/coordenador`, a pasta própria dele).",
    ),
    (
        "coordinator pedido",
        "Primeiro pedido do dono, junto do brief.",
    ),
    (
        "coordinator sem_brief",
        "Não manda o brief de sistema (para testar com o shell).",
    ),
    (
        "coordinator mostrar_brief",
        "Imprime o brief de sistema e sai.",
    ),
    (
        "adapters list",
        "Os tipos de agente: de fábrica e seus, prontos ou com o motivo.",
    ),
    (
        "adapters test",
        "Sobe um agente de prova e confere cada parte do contrato.",
    ),
    (
        "adapters test dir",
        "Diretório do agente de prova (padrão: o atual).",
    ),
    (
        "squad list",
        "A biblioteca: squads globais e do projeto (o do projeto vence o global de mesmo id).",
    ),
    ("squad show", "Manifesto e membros de um squad."),
    (
        "squad save",
        "Grava um squad a partir de uma pasta (`squad.toml` e `membros/<papel>.md`).",
    ),
    ("squad retire", "Aposenta um squad (os arquivos ficam)."),
    (
        "squad summon",
        "Convoca um squad: um agente por membro, na ordem de `depende_de`.",
    ),
    ("squad list dir", "Diretório do projeto (padrão: o atual)."),
    (
        "squad save pasta",
        "Pasta com `squad.toml` e `membros/<papel>.md`.",
    ),
    (
        "squad save revisao_base",
        "Revisão sobre a qual a edição foi feita (omitida: squad novo).",
    ),
    (
        "squad save dir",
        "Diretório do projeto, para o escopo `project` (padrão: o atual).",
    ),
    (
        "proposal save-squad pasta",
        "Pasta com `squad.toml` e `membros/<papel>.md`.",
    ),
    (
        "proposal save-squad revisao_base",
        "Revisão sobre a qual a edição foi feita (omitida: squad novo).",
    ),
    (
        "proposal save-squad dir",
        "Diretório do projeto, para o escopo `project` (padrão: o atual).",
    ),
    ("squad summon tarefa", "A tarefa em texto."),
    ("squad summon dir", "Diretório (padrão: o atual)."),
    ("squad summon referencias", "Referência (pode repetir)."),
    ("proposal summon tarefa", "A tarefa em texto."),
    ("proposal summon dir", "Diretório (padrão: o atual)."),
    ("proposal summon referencias", "Referência (pode repetir)."),
    ("proposal list", "Propostas abertas."),
    (
        "proposal decide",
        "O dono decide: accept, change (com --text) ou cancel.",
    ),
    (
        "proposal recruit",
        "Propõe recrutar um ou mais agentes do mesmo tipo.",
    ),
    ("proposal dismiss", "Propõe dispensar agentes."),
    ("proposal frame", "Propõe enquadrar o canvas."),
    ("proposal summon", "Propõe convocar um squad."),
    (
        "proposal save-squad",
        "Propõe salvar um squad (pasta com `squad.toml` e `membros/<papel>.md`).",
    ),
    (
        "proposal decide texto",
        "O que mudar (com `change`); `-` lê da entrada padrão.",
    ),
    ("proposal recruit quantos", "Quantos agentes."),
    ("proposal recruit custo", "Custo estimado, em US$."),
];

fn portuguese(key: &str) -> Option<&'static str> {
    PORTUGUESE.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// The definition with the help in the current language.
pub fn localized(cmd: Command) -> Command {
    if argos_core::lang::is_portuguese() {
        in_portuguese(cmd, "")
    } else {
        cmd
    }
}

fn join(path: &str, name: &str) -> String {
    format!("{path} {name}").trim_start().to_owned()
}

fn in_portuguese(mut cmd: Command, path: &str) -> Command {
    if let Some(about) = portuguese(path) {
        cmd = cmd.about(about);
    }
    let args: Vec<String> = cmd
        .get_arguments()
        .map(|a| a.get_id().to_string())
        .collect();
    for id in args {
        if let Some(help) = portuguese(&join(path, &id)) {
            cmd = cmd.mut_arg(id, |a| a.help(help));
        }
    }
    let subs: Vec<String> = cmd
        .get_subcommands()
        .map(|c| c.get_name().to_owned())
        .collect();
    for name in subs {
        let below = join(path, &name);
        cmd = cmd.mut_subcommand(name, |c| in_portuguese(c, &below));
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(cmd: &Command, path: &str, out: &mut Vec<String>) {
        if cmd.get_about().is_some() {
            out.push(path.to_owned());
        }
        for a in cmd.get_arguments().filter(|a| a.get_help().is_some()) {
            out.push(join(path, a.get_id().as_str()));
        }
        for c in cmd.get_subcommands() {
            keys(c, &join(path, c.get_name()), out);
        }
    }

    #[test]
    fn every_help_has_its_portuguese_and_nothing_is_left_over() {
        use clap::CommandFactory;
        let mut all = Vec::new();
        keys(&crate::Cli::command(), "", &mut all);
        let missing: Vec<_> = all.iter().filter(|k| portuguese(k).is_none()).collect();
        assert!(missing.is_empty(), "no Portuguese for {missing:?}");
        for (k, _) in PORTUGUESE {
            assert!(all.iter().any(|a| a == k), "left over: `{k}`");
        }
    }
}
