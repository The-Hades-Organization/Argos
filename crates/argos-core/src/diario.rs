//! Eventos do Argos no diário do Hades-Core (fonte `orch`, `kind` `argos.*`), para o loop e o painel enxergarem o
//! que o Argos fez. Sem work root, nada é gravado (agentes avulsos).

use std::path::Path;

use hades_core::Env;
use hades_core::journal::{JournalEvent, Source, SourceFields, event_of_source};

use crate::caminhos::WorkRoot;

pub use crate::responder::KIND_RESPONDIDO;
pub use crate::squad::KIND_CONVOCACAO;

/// Agente recrutado.
pub const KIND_RECRUTADO: &str = "argos.recrutado";
/// Agente dispensado (passada a janela de desfazer).
pub const KIND_DISPENSADO: &str = "argos.dispensado";
/// Troca de modelo pedida.
pub const KIND_TROCAR_MODELO: &str = "argos.trocar_modelo";
/// Proposta do coordenador aceita, mudada ou cancelada.
pub const KIND_PROPOSTA: &str = "argos.proposta";

/// Evento do Argos; o resumo passa pelo mascaramento de segredos do Hades-Core.
pub fn evento(
    kind: &str,
    resumo: &str,
    agente: &str,
    sessao: &str,
    cwd: &str,
    agora_ms: i64,
) -> JournalEvent {
    event_of_source(
        Source::Orch,
        kind,
        resumo,
        SourceFields {
            agent: Some(agente.to_owned()).filter(|a| !a.is_empty()),
            session: Some(sessao.to_owned()).filter(|s| !s.is_empty()),
            cwd: Some(cwd.to_owned()),
            decision: None,
        },
        agora_ms,
    )
}

/// Grava o evento no arquivo do agente (registrado no Hades-Core) ou no da sessão. `false` quando não há work root
/// ou o diário está desligado; nunca falha.
pub fn registrar(
    work_root: &WorkRoot,
    env: &Env,
    cwd: &Path,
    ev: &JournalEvent,
    agora_ms: i64,
) -> bool {
    let Some(raiz) = work_root.caminho() else {
        return false;
    };
    let home = Some(ev.agent.as_str())
        .filter(|a| hades_core::journal::is_agent_name(a))
        .and_then(|a| hades_core::journal::agent_home_by_name(a, raiz));
    let alvo = hades_core::journal::journal_target(ev, home.as_ref(), raiz);
    let settings = hades_core::journal::settings_for(env, cwd);
    hades_core::journal::append(ev, &alvo, &settings, agora_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_work_root_nao_grava_e_com_work_root_vai_para_a_sessao() {
        let d = tempfile::tempdir().unwrap();
        let env = Env::empty().with("HOME", d.path().to_string_lossy());
        let ev = evento(
            KIND_RECRUTADO,
            "recrutou codex em /x",
            "",
            "abc",
            "/x",
            1_000,
        );
        assert!(!registrar(
            &WorkRoot::Ausente {
                sugerido: d.path().join("w")
            },
            &env,
            d.path(),
            &ev,
            1_000
        ));
        let raiz = d.path().join("w");
        std::fs::create_dir_all(&raiz).unwrap();
        assert!(registrar(
            &WorkRoot::Presente(raiz.clone()),
            &env,
            d.path(),
            &ev,
            1_000
        ));
        let arq = raiz.join("_maquina/journal/_sessions/abc.jsonl");
        let linha = std::fs::read_to_string(arq).unwrap();
        let lido = hades_core::journal::parse(linha.trim()).unwrap();
        assert_eq!(lido.kind, KIND_RECRUTADO);
        assert_eq!(lido.source, Source::Orch);
    }
}
