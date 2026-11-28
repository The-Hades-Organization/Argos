//! Eventos estruturados: o mapeamento dos hooks do Claude Code para os sinais da máquina de estados.
//!
//! Os hooks `Notification`, `PreToolUse`, `PostToolUse` e `Stop` caem no diário do Hades-Core como `permission`
//! (ou `notification`), `tool_pre`, `tool_post` e `stop` (Hades-Skill, `reference/journal.md`). Aqui se aceita os dois
//! nomes. O sinal mais recente vale: um `tool_post` depois de um `permission` já resolve a espera.

use super::contrato::{Adaptador, FonteDeEventos};
use crate::estado::Estado;
use crate::maquina::Sinal;
use crate::pendencia::TipoPendencia;

/// Um evento já lido do diário: o tipo, como o `hades-core` o grava, e o instante.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventoLido {
    pub tipo: String,
    pub em_ms: i64,
}

/// O texto do aviso do Claude Code que pede permissão ("Claude needs your permission to use Bash").
pub fn aviso_pede_permissao(mensagem: &str) -> bool {
    mensagem.to_ascii_lowercase().contains("permission")
}

fn estado_do_evento_claude_code(tipo: &str) -> Option<Estado> {
    match tipo {
        "tool_pre" | "tool_post" | "prompt" | "PreToolUse" | "PostToolUse" | "UserPromptSubmit" => Some(Estado::Trabalhando),
        "permission" => Some(Estado::EsperandoVoce(TipoPendencia::Permissao)),
        "stop" | "Stop" => Some(Estado::Ocioso),
        // `notification` que não pede permissão, `tool_blocked`, `agent.end` e os demais não dizem o estado.
        _ => None,
    }
}

impl Adaptador {
    /// O sinal de um evento, quando o adaptador lê eventos e o evento diz o estado.
    pub fn sinal_do_evento(&self, tipo: &str, em_ms: i64) -> Option<Sinal> {
        let fonte = self.estado.as_ref()?.eventos?;
        let estado = match fonte {
            FonteDeEventos::ClaudeCode => estado_do_evento_claude_code(tipo)?,
        };
        Some(Sinal::new(estado, em_ms))
    }

    /// O sinal do evento mais recente que diz o estado, a partir de uma lista em qualquer ordem.
    pub fn sinal_dos_eventos(&self, eventos: &[EventoLido]) -> Option<Sinal> {
        eventos
            .iter()
            .filter_map(|e| self.sinal_do_evento(&e.tipo, e.em_ms))
            .max_by_key(|s| s.em_ms)
    }
}
