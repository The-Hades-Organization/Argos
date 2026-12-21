//! O que o supervisor grava no Hades-Core, numa thread própria (git e disco fora do lock do supervisor): o diário
//! (`argos.*`, fonte `orch`) e o registro de agentes (`<orch>/agents/argos-<sessão>.json`).
//!
//! Registro: só com work root e com o diretório do agente num clone com `origin` (é o que o Hades-Core exige para
//! achar o projeto). O registro leva `"origem": "argos"` e **não** leva `worktree`: com `worktree`, o hook do Hades
//! mandaria para este agente os eventos de qualquer sessão aberta no mesmo diretório. Sem `worktree`, o hook grava no
//! diário da sessão, que é o que o supervisor lê.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

use argos_core::Env;
use argos_core::caminhos::WorkRoot;
use argos_core::diario;
use hades_core::journal::JournalEvent;
use serde_json::{Map, Value, json};

/// Uma tarefa para o Hades-Core.
pub enum Tarefa {
    /// Registra o agente (estado `running`).
    Registrar {
        sessao: String,
        dir: PathBuf,
        campos: Map<String, Value>,
    },
    /// Evento do Argos no diário, em nome da sessão.
    Evento {
        sessao: String,
        cwd: PathBuf,
        evento: Box<JournalEvent>,
        agora_ms: i64,
    },
    /// O agente acabou: estado `done`.
    Fim { sessao: String, motivo: String },
    /// Novo work root (apareceu ou sumiu).
    WorkRoot(WorkRoot),
}

/// Sobe a thread; devolve o canal.
pub fn iniciar(env: Env, work_root: WorkRoot) -> Sender<Tarefa> {
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("argos-hades".into())
        .spawn(move || rodar(env, work_root, rx))
        .expect("thread do Hades-Core");
    tx
}

/// Nome do agente no registro do Hades-Core.
pub fn nome_no_registro(sessao: &str) -> String {
    format!("argos-{sessao}")
}

fn rodar(env: Env, mut work_root: WorkRoot, rx: Receiver<Tarefa>) {
    let mut registrados: HashMap<String, hades_core::work::WorkEnv> = HashMap::new();
    for t in rx {
        match t {
            Tarefa::WorkRoot(w) => work_root = w,
            Tarefa::Registrar {
                sessao,
                dir,
                campos,
            } => {
                if work_root.caminho().is_none() {
                    continue;
                }
                let opcoes = hades_core::work::WorkOptions {
                    cwd: Some(dir),
                    ..Default::default()
                };
                let Ok(work) = hades_core::work::load_work_env(&opcoes, &env) else {
                    continue;
                };
                let nome = nome_no_registro(&sessao);
                if hades_core::registry::reg_set(&work, &nome, campos).is_ok() {
                    registrados.insert(sessao, work);
                }
            }
            Tarefa::Evento {
                sessao,
                cwd,
                mut evento,
                agora_ms,
            } => {
                if registrados.contains_key(&sessao) {
                    evento.agent = nome_no_registro(&sessao);
                }
                diario::registrar(&work_root, &env, &cwd, &evento, agora_ms);
            }
            Tarefa::Fim { sessao, motivo } => {
                if let Some(work) = registrados.remove(&sessao) {
                    let mut campos = Map::new();
                    campos.insert("state".into(), json!("done"));
                    campos.insert("motivo".into(), json!(motivo));
                    if let Ok(agora) = hades_core::registry::iso_now_env(&env) {
                        campos.insert("ended".into(), json!(agora));
                    }
                    let _ =
                        hades_core::registry::reg_set(&work, &nome_no_registro(&sessao), campos);
                }
            }
        }
    }
}
