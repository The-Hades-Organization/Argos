//! The process of an agent: PTY opened with `portable-pty`, the environment of the agent and signals to its group.

use argos_core::trf;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use super::origin;
use argos_core::adaptador::ProcessoAgente;
use argos_core::responder::COLAGEM_FIM;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Variables that would make an agent refuse to open inside another one (the supervisor may have been started from
/// inside a Claude Code).
const SEM_HERANCA: &[&str] = &["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"];

/// An open PTY, with the child running.
pub struct Pty {
    pub mestre: Box<dyn MasterPty + Send>,
    pub leitor: Box<dyn Read + Send>,
    pub escritor: Box<dyn Write + Send>,
    pub filho: Box<dyn Child + Send + Sync>,
    pub pid: Option<u32>,
}

/// Opens the PTY in the given size and starts the process, with `extra` added to the environment.
pub fn abrir(
    p: &ProcessoAgente,
    extra: &[(String, String)],
    (colunas, linhas): (u16, u16),
) -> Result<Pty, String> {
    if !p.diretorio.is_dir() {
        return Err(trf!(
            "the directory {} does not exist",
            "o diretório {} não existe",
            p.diretorio.display()
        ));
    }
    let par = native_pty_system()
        .openpty(PtySize {
            rows: linhas,
            cols: colunas,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| trf!("the PTY did not open: {e}", "o PTY não abriu: {e}"))?;
    let mut cmd = CommandBuilder::new(&p.programa);
    cmd.args(&p.argumentos);
    cmd.cwd(&p.diretorio);
    for k in SEM_HERANCA {
        cmd.env_remove(k);
    }
    // The language of whoever started the supervisor is not a choice for the `argos` commands of every agent.
    cmd.env_remove(argos_core::lang::ENV_LANG);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    for (k, v) in p.env.iter().chain(extra) {
        cmd.env(k, v);
    }
    let filho = par
        .slave
        .spawn_command(cmd)
        .map_err(|e| trf!("`{}` did not start: {e}", "`{}` não subiu: {e}", p.programa))?;
    drop(par.slave);
    let leitor = par
        .master
        .try_clone_reader()
        .map_err(|e| trf!("the PTY did not open: {e}", "o PTY não abriu: {e}"))?;
    let escritor = par
        .master
        .take_writer()
        .map_err(|e| trf!("the PTY did not open: {e}", "o PTY não abriu: {e}"))?;
    let pid = filho.process_id();
    Ok(Pty {
        mestre: par.master,
        leitor,
        escritor,
        filho,
        pid,
    })
}

/// Redimensiona o PTY.
pub fn redimensionar(m: &dyn MasterPty, (colunas, linhas): (u16, u16)) {
    let _ = m.resize(PtySize {
        rows: linhas,
        cols: colunas,
        pixel_width: 0,
        pixel_height: 0,
    });
}

/// Signal to the process group of the agent (the child of the PTY leads its own session, so the group is its pid).
pub fn sinalizar(pid: u32, sinal: rustix::process::Signal) {
    if let Some(p) = rustix::process::Pid::from_raw(pid as i32)
        && rustix::process::kill_process_group(p, sinal).is_err()
    {
        let _ = rustix::process::kill_process(p, sinal);
    }
}

/// Ends the agent: `SIGHUP` to the group (like closing the terminal) and, if it is still there after `prazo`,
/// `SIGKILL`.
pub fn encerrar(pid: u32, prazo: Duration) {
    let born = origin::read(pid).map(|p| p.start);
    sinalizar(pid, rustix::process::Signal::HUP);
    std::thread::spawn(move || {
        let fim = std::time::Instant::now() + prazo;
        while std::time::Instant::now() < fim {
            // The same number with another start is somebody else.
            if origin::read(pid).is_none_or(|p| p.ended() || Some(p.start) != born) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        sinalizar(pid, rustix::process::Signal::KILL);
    });
}

/// Writes to the PTY what comes through the channel. After the end of a paste, waits a little before the key that
/// sends it: some agent interfaces take a key that comes together with the paste as part of it.
pub fn escrever(rx: std::sync::mpsc::Receiver<Vec<u8>>, mut w: Box<dyn Write + Send>) {
    for bytes in rx {
        let partes: Vec<&[u8]> = match bytes
            .windows(COLAGEM_FIM.len())
            .position(|j| j == COLAGEM_FIM)
        {
            Some(i) if i + COLAGEM_FIM.len() < bytes.len() => {
                let corte = i + COLAGEM_FIM.len();
                vec![&bytes[..corte], &bytes[corte..]]
            }
            _ => vec![&bytes[..]],
        };
        for (i, p) in partes.iter().enumerate() {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(80));
            }
            if w.write_all(p).and_then(|()| w.flush()).is_err() {
                return;
            }
        }
    }
}

/// Root of the project of a directory: the top of the git repository, or the directory itself.
pub fn raiz_projeto(dir: &Path) -> std::path::PathBuf {
    std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--show-toplevel"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| dir.to_path_buf())
}
