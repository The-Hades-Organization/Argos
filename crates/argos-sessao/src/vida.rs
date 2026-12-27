//! Vida do supervisor: o pidfile (`<estado>/argos-serve.pid`) fica com lock enquanto o supervisor vive. Lock solto é
//! supervisor morto, mesmo que o pid tenha sido reaproveitado por outro processo.

use argos_core::trf;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use argos_core::caminhos::Caminhos;

/// Variável que aponta o binário `argos` (o app usa quando o binário não está ao lado dele nem no PATH).
pub const ENV_BIN: &str = "ARGOS_BIN";

/// O supervisor está vivo?
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vida {
    /// Há um processo com o lock do pidfile (pode não estar respondendo).
    Vivo { pid: Option<u32> },
    /// Ninguém segura o lock: não há supervisor (nunca subiu, parou ou morreu).
    Morto,
}

/// Pid gravado no pidfile.
pub fn ler_pid(c: &Caminhos) -> Option<u32> {
    std::fs::read_to_string(c.pidfile())
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// Confere o lock do pidfile sem segurá-lo.
pub fn vida(c: &Caminhos) -> Vida {
    let p = c.pidfile();
    if !p.is_file() {
        return Vida::Morto;
    }
    match hades_core::lock::try_lock(&p) {
        Ok(Some(_guarda)) => Vida::Morto,
        Ok(None) => Vida::Vivo { pid: ler_pid(c) },
        Err(_) => match ler_pid(c) {
            Some(pid) if Path::new(&format!("/proc/{pid}")).exists() => {
                Vida::Vivo { pid: Some(pid) }
            }
            _ => Vida::Morto,
        },
    }
}

/// O binário `argos`: `ARGOS_BIN` > o próprio executável quando ele é o `argos` > `argos` ao lado do executável >
/// `argos` no PATH.
pub fn programa_argos() -> PathBuf {
    if let Some(b) = std::env::var_os(ENV_BIN).filter(|b| !b.is_empty()) {
        return PathBuf::from(b);
    }
    if let Ok(exe) = std::env::current_exe() {
        if exe.file_name().is_some_and(|n| n == "argos") {
            return exe;
        }
        if let Some(d) = exe.parent() {
            let c = d.join("argos");
            if c.is_file() {
                return c;
            }
        }
    }
    PathBuf::from("argos")
}

/// Sobe o supervisor (`<programa> serve`, que se desacopla e só volta quando o socket atende). Erro em pt-BR, com
/// o fim do log quando ele não sobe.
pub fn subir(c: &Caminhos, programa: &Path) -> Result<(), String> {
    let saida = Command::new(programa)
        .arg("serve")
        .env(argos_core::caminhos::ENV_CONFIG, &c.config)
        .env(argos_core::caminhos::ENV_ESTADO, &c.estado)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| {
            trf!(
                "could not run `{} serve`: {e}",
                "não deu para rodar `{} serve`: {e}",
                programa.display()
            )
        })?;
    if saida.status.success() {
        return Ok(());
    }
    let erro = String::from_utf8_lossy(&saida.stderr).trim().to_owned();
    Err(if erro.is_empty() {
        trf!(
            "`{} serve` exited with {}",
            "`{} serve` saiu com {}",
            programa.display(),
            saida.status
        )
    } else {
        erro
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_pidfile_e_morto_e_com_lock_e_vivo() {
        let d = tempfile::tempdir().unwrap();
        let c = Caminhos::em(d.path().join("c"), d.path().join("e"));
        assert_eq!(vida(&c), Vida::Morto);
        c.garantir().unwrap();
        std::fs::write(c.pidfile(), "4242\n").unwrap();
        assert_eq!(vida(&c), Vida::Morto, "pidfile sem lock é supervisor morto");
        let _g = hades_core::lock::try_lock(&c.pidfile()).unwrap().unwrap();
        // o lock é por descritor: um segundo `open` no mesmo processo não consegue
        assert_eq!(vida(&c), Vida::Vivo { pid: Some(4242) });
    }
}
