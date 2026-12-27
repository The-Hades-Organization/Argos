//! History of the ended agents that left the canvas: JSONL in `<state>/historico.jsonl`, append only.

use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// An ended agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EntradaHistorico {
    pub sessao: String,
    pub nome: String,
    pub adaptador: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projeto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convocacao: Option<String>,
    /// Session of the agent, to recruit it again and resume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sessao_agente: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inicio_ms: Option<i64>,
    pub encerrado_em_ms: i64,
    pub motivo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custo_usd: Option<f64>,
    /// The last text the agent wrote, in one line, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resumo: Option<String>,
}

/// Adds an entry, with the lock of Hades-Core.
pub fn registrar_historico(caminho: &Path, e: &EntradaHistorico) -> io::Result<()> {
    if let Some(d) = caminho.parent() {
        std::fs::create_dir_all(d)?;
    }
    let mut lock = caminho.as_os_str().to_owned();
    lock.push(".lock");
    let linha = format!("{}\n", serde_json::to_string(e).map_err(io::Error::other)?);
    hades_core::lock::with_flock(Path::new(&lock), || {
        // Only for the owner: it has what the agents wrote. The mode is for a new file; 1.0.0 left one that others can read.
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(0o600)
            .open(caminho)?;
        // A file system without permissions is no reason to lose the entry.
        let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
        f.write_all(linha.as_bytes())
    })?
}

/// Reads the history, from the oldest to the newest; a line that cannot be read is skipped.
pub fn ler_historico(caminho: &Path) -> Vec<EntradaHistorico> {
    std::fs::read_to_string(caminho)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines as 0.2.0 writes them: with everything, and with only what is always there.
    #[test]
    fn reads_what_0_2_0_wrote() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("historico.jsonl");
        std::fs::write(
            &p,
            concat!(
                r#"{"sessao":"s1","nome":"rev","adaptador":"codex","projeto":"p","convocacao":"c","sessao_agente":"abc","inicio_ms":1,"encerrado_em_ms":5,"motivo":"Dispensado","custo_usd":0.5}"#,
                "\n",
                r#"{"sessao":"s2","nome":"shell","adaptador":"shell","encerrado_em_ms":6,"motivo":"Terminou"}"#,
                "\n"
            ),
        )
        .unwrap();
        let read = ler_historico(&p);
        assert_eq!(read.len(), 2);
        assert_eq!(read[0].sessao_agente.as_deref(), Some("abc"));
        assert_eq!(read[0].custo_usd, Some(0.5));
        assert_eq!(
            (read[1].encerrado_em_ms, read[1].motivo.as_str()),
            (6, "Terminou")
        );
    }

    #[test]
    fn acrescenta_e_le_pulando_linha_ruim() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("h/historico.jsonl");
        let e = EntradaHistorico {
            sessao: "s".into(),
            nome: "rev".into(),
            adaptador: "codex".into(),
            projeto: None,
            convocacao: None,
            sessao_agente: Some("abc".into()),
            inicio_ms: None,
            encerrado_em_ms: 5,
            motivo: "Dispensado".into(),
            custo_usd: Some(0.5),
            resumo: None,
        };
        let mode = || std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        registrar_historico(&p, &e).unwrap();
        assert_eq!(mode(), 0o600);
        // As 1.0.0 left it.
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::OpenOptions::new()
            .append(true)
            .open(&p)
            .unwrap()
            .write_all(b"lixo\n")
            .unwrap();
        registrar_historico(&p, &e).unwrap();
        assert_eq!(mode(), 0o600);
        assert_eq!(ler_historico(&p), vec![e.clone(), e]);
    }
}
