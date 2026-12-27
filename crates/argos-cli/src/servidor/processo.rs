//! O processo de um agente: PTY aberto com `portable-pty`, ambiente do agente e sinais ao grupo do processo.

use argos_core::trf;
use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use argos_core::adaptador::ProcessoAgente;
use argos_core::responder::COLAGEM_FIM;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Variáveis que fariam um agente se recusar a abrir dentro de outro (o supervisor pode ter subido de dentro de um
/// Claude Code).
const SEM_HERANCA: &[&str] = &["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"];

/// Um PTY aberto, com o filho rodando.
pub struct Pty {
    pub mestre: Box<dyn MasterPty + Send>,
    pub leitor: Box<dyn Read + Send>,
    pub escritor: Box<dyn Write + Send>,
    pub filho: Box<dyn Child + Send + Sync>,
    pub pid: Option<u32>,
}

/// Abre o PTY no tamanho dado e sobe o processo, com `extra` acrescentado ao ambiente.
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

/// Sinal ao grupo do processo do agente (o filho do PTY lidera a própria sessão, então o grupo é o pid dele).
pub fn sinalizar(pid: u32, sinal: rustix::process::Signal) {
    if let Some(p) = rustix::process::Pid::from_raw(pid as i32)
        && rustix::process::kill_process_group(p, sinal).is_err()
    {
        let _ = rustix::process::kill_process(p, sinal);
    }
}

/// Encerra o agente: `SIGHUP` ao grupo (como fechar o terminal) e, se em `prazo` ele não sair, `SIGKILL`.
pub fn encerrar(pid: u32, prazo: Duration) {
    sinalizar(pid, rustix::process::Signal::HUP);
    std::thread::spawn(move || {
        let fim = std::time::Instant::now() + prazo;
        while std::time::Instant::now() < fim {
            if !vivo(pid) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        sinalizar(pid, rustix::process::Signal::KILL);
    });
}

/// O processo existe (e não é zumbi)?
pub fn vivo(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(s) => !matches!(estado_e_pai(&s), Some(('Z', _))),
        Err(_) => false,
    }
}

/// Estado e pai, do `/proc/<pid>/stat` (o nome do comando pode ter espaços e parênteses).
fn estado_e_pai(stat: &str) -> Option<(char, u32)> {
    let resto = &stat[stat.rfind(')')? + 1..];
    let mut it = resto.split_whitespace();
    let estado = it.next()?.chars().next()?;
    let pai = it.next()?.parse().ok()?;
    Some((estado, pai))
}

/// `pid` descende de `ancestral` (ou é ele)?
pub fn descende_de(pid: u32, ancestral: u32) -> bool {
    let mut atual = pid;
    for _ in 0..64 {
        if atual == ancestral {
            return true;
        }
        if atual <= 1 {
            return false;
        }
        let Ok(s) = std::fs::read_to_string(format!("/proc/{atual}/stat")) else {
            return false;
        };
        match estado_e_pai(&s) {
            Some((_, pai)) => atual = pai,
            None => return false,
        }
    }
    false
}

/// Escreve no PTY o que chega pelo canal. Depois do fim de uma colagem, espera um pouco antes da tecla de envio:
/// algumas interfaces de agente tratam a tecla colada junto como parte da colagem.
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

/// Raiz do projeto de um diretório: o topo do git, ou o próprio diretório.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_com_parenteses_no_nome() {
        assert_eq!(
            estado_e_pai("123 (meu (prog) x) S 77 123 123 0"),
            Some(('S', 77))
        );
        assert_eq!(estado_e_pai("lixo"), None);
    }

    #[test]
    fn o_proprio_processo_descende_do_pai() {
        let eu = std::process::id();
        let pai = std::os::unix::process::parent_id();
        assert!(descende_de(eu, eu));
        assert!(descende_de(eu, pai));
        assert!(!descende_de(pai, eu));
        assert!(vivo(eu));
    }
}
