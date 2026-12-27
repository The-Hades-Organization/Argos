//! The Portuguese of the texts in the built-in adapters, which are in English. A text of the owner's own adapter has no
//! entry here and is shown as it is.

const PORTUGUESE: &[(&str, &str)] = &[
    (
        "Gives access to one more directory",
        "Dá acesso a mais um diretório",
    ),
    ("Manages the subagents", "Gerencia os subagentes"),
    ("Clears the conversation", "Limpa a conversa"),
    (
        "Summarizes the conversation to free context",
        "Resume a conversa para liberar contexto",
    ),
    ("Opens the settings", "Abre as configurações"),
    ("Shows the context in use", "Mostra o uso de contexto"),
    ("Shows the cost of the session", "Mostra o custo da sessão"),
    ("Checks the installation", "Confere a instalação"),
    ("Help", "Ajuda"),
    ("Manages the hooks", "Gerencia os hooks"),
    (
        "Creates the project's CLAUDE.md",
        "Cria o CLAUDE.md do projeto",
    ),
    ("Manages the MCP servers", "Gerencia os servidores MCP"),
    (
        "Edits the memory (CLAUDE.md)",
        "Edita a memória (CLAUDE.md)",
    ),
    ("Switches the model", "Troca o modelo"),
    ("Manages the permissions", "Gerencia as permissões"),
    ("Resumes another conversation", "Retoma outra conversa"),
    ("Reviews a PR", "Revisa uma PR"),
    (
        "Shows version, model and account",
        "Mostra versão, modelo e conta",
    ),
    ("Picks the model and the effort", "Escolhe modelo e esforço"),
    (
        "Clears the screen and starts another conversation",
        "Limpa a tela e começa outra conversa",
    ),
    ("Starts another conversation", "Começa outra conversa"),
    ("Resumes a conversation", "Retoma uma conversa"),
    (
        "Shows model, approval and tokens",
        "Mostra modelo, aprovação e tokens",
    ),
    (
        "Changes what asks for approval",
        "Muda o que pede aprovação",
    ),
    ("Reviews the changes", "Revisa as mudanças"),
    ("Shows the diff", "Mostra o diff"),
    ("Creates AGENTS.md", "Cria o AGENTS.md"),
    ("Lists the MCP tools", "Lista as ferramentas MCP"),
    ("Leaves Codex", "Sai do Codex"),
    (
        "Picks the model (`set <model>` directly)",
        "Escolhe o modelo (`set <modelo>` direto)",
    ),
    (
        "Replaces the context with a summary",
        "Troca o contexto por um resumo",
    ),
    (
        "Starts another session and clears the screen",
        "Começa outra sessão e limpa a tela",
    ),
    (
        "Lists, saves and resumes conversations",
        "Lista, salva e retoma conversas",
    ),
    (
        "Shows the use of the session, the model and the tools",
        "Mostra uso da sessão, do modelo e das ferramentas",
    ),
    (
        "Manages the memory (GEMINI.md)",
        "Gerencia a memória (GEMINI.md)",
    ),
    ("Lists the MCP servers", "Lista os servidores MCP"),
    ("Lists the tools", "Lista as ferramentas"),
    ("Leaves Gemini CLI", "Sai do Gemini CLI"),
    ("Picks the model", "Escolhe o modelo"),
    ("Picks the agent", "Escolhe o agente"),
    ("Summarizes the conversation", "Resume a conversa"),
    ("Starts another session", "Começa outra sessão"),
    ("Lists and resumes sessions", "Lista e retoma sessões"),
    ("Undoes the last message", "Desfaz a última mensagem"),
    ("Redoes", "Refaz"),
    ("Exports the conversation", "Exporta a conversa"),
    ("Leaves OpenCode", "Sai do OpenCode"),
    ("Anthropic's coding agent", "Agente de código da Anthropic"),
    ("OpenAI's coding agent", "Agente de código da OpenAI"),
    ("Google's coding agent", "Agente de código do Google"),
    (
        "Open source coding agent",
        "Agente de código de código aberto",
    ),
    ("The owner's shell", "O shell do dono"),
    ("directory", "diretório"),
    ("instructions", "instruções"),
    ("model", "modelo"),
    ("set <model>", "set <modelo>"),
    ("subcommand", "subcomando"),
    ("what", "o quê"),
];

/// A description or an argument name of an adapter, in the current language.
pub fn description(text: &str) -> &str {
    if !crate::lang::is_portuguese() {
        return text;
    }
    PORTUGUESE
        .iter()
        .find(|(english, _)| *english == text)
        .map_or(text, |(_, portuguese)| *portuguese)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adaptador::{FABRICA, carregar};

    /// The texts of every built-in adapter have a translation, and no entry is left over.
    #[test]
    fn the_built_in_adapters_are_translated() {
        let mut texts = Vec::new();
        for (id, toml) in FABRICA {
            let a = carregar(toml).unwrap_or_else(|e| panic!("{id}: {e}"));
            texts.extend(a.identidade.descricao.clone());
            for c in a.comandos.iter().flat_map(|c| &c.nativos) {
                texts.push(c.descricao.clone());
                texts.extend(c.argumento.as_ref().map(|x| x.nome.clone()));
            }
        }
        for (english, portuguese) in PORTUGUESE {
            assert!(texts.iter().any(|t| t == english), "left over: {english}");
            assert_eq!(description(english), *portuguese);
        }
        for t in texts.iter().filter(|t| *t != "Antigravity CLI") {
            assert!(PORTUGUESE.iter().any(|(e, _)| e == t), "no Portuguese: {t}");
        }
    }
}
