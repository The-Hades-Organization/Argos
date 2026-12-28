//! Pastas do Argos e work root do Hades-Core.
//!
//! - Config (`ARGOS_CONFIG_DIR` > `$XDG_CONFIG_HOME/argos` > `~/.config/argos`): adaptadores e squads globais do dono.
//! - Estado (`ARGOS_STATE_DIR` > `$XDG_STATE_HOME/argos` > `~/.local/state/argos`): canvas, histórico, socket e pidfile
//!   do supervisor.
//!
//! O work root do Hades-Core é opcional: sem ele o Argos funciona para agentes avulsos e oferece criá-lo.

use std::io;
use std::path::{Path, PathBuf};

use hades_core::Env;

/// Variável que sobrepõe a pasta de config (testes e instalações fora do padrão).
pub const ENV_CONFIG: &str = "ARGOS_CONFIG_DIR";
/// Variável que sobrepõe a pasta de estado.
pub const ENV_ESTADO: &str = "ARGOS_STATE_DIR";

/// As duas pastas do Argos e os arquivos que moram nelas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caminhos {
    /// `<config do Argos>`.
    pub config: PathBuf,
    /// `<estado do Argos>`.
    pub estado: PathBuf,
}

impl Caminhos {
    /// Resolve as pastas pelo ambiente (nunca toca o disco).
    pub fn do_ambiente(env: &Env) -> Caminhos {
        let config = match env.get(ENV_CONFIG) {
            Some(d) => PathBuf::from(d),
            None => match env.get("XDG_CONFIG_HOME") {
                Some(x) => PathBuf::from(x).join("argos"),
                None => env.home().join(".config").join("argos"),
            },
        };
        let estado = match env.get(ENV_ESTADO) {
            Some(d) => PathBuf::from(d),
            None => match env.get("XDG_STATE_HOME") {
                Some(x) => PathBuf::from(x).join("argos"),
                None => env.home().join(".local").join("state").join("argos"),
            },
        };
        Caminhos { config, estado }
    }

    /// Pastas fixas, para testes.
    pub fn em(config: impl Into<PathBuf>, estado: impl Into<PathBuf>) -> Caminhos {
        Caminhos {
            config: config.into(),
            estado: estado.into(),
        }
    }

    /// `<config>/adapters`: adaptadores do dono (`<id>.toml`), que vencem os de fábrica de mesmo id.
    pub fn adaptadores(&self) -> PathBuf {
        self.config.join("adapters")
    }

    /// `<config>/squads`: squads globais.
    pub fn squads_globais(&self) -> PathBuf {
        self.config.join("squads")
    }

    /// `<estado>/argos.sock`: socket Unix do supervisor.
    pub fn socket(&self) -> PathBuf {
        self.estado.join("argos.sock")
    }

    /// `<estado>/argos-serve.pid`: pidfile do supervisor (com lock enquanto ele vive).
    pub fn pidfile(&self) -> PathBuf {
        self.estado.join("argos-serve.pid")
    }

    /// `<estado>/canvas.json`.
    pub fn canvas(&self) -> PathBuf {
        self.estado.join("canvas.json")
    }

    /// `<estado>/historico.jsonl`: agentes encerrados que saíram do canvas.
    pub fn historico(&self) -> PathBuf {
        self.estado.join("historico.jsonl")
    }

    /// `<state>/convocacoes.json`: the summons in course, with who waits for whom.
    pub fn waits(&self) -> PathBuf {
        self.estado.join("convocacoes.json")
    }

    /// `<state>/convocacoes.cancelled`: the owner stopped the supervisor, so [`Caminhos::waits`] no longer counts.
    /// Whoever finds it removes both.
    pub fn waits_cancelled(&self) -> PathBuf {
        self.estado.join("convocacoes.cancelled")
    }

    /// `<state>/preferencias.json`: what Argos remembers for the owner ([`crate::preferences`]).
    pub fn preferencias(&self) -> PathBuf {
        self.estado.join("preferencias.json")
    }

    /// `<state>/coordenador`: the coordinator's own working folder.
    pub fn coordenador(&self) -> PathBuf {
        self.estado.join("coordenador")
    }

    /// Cria as duas pastas, se faltarem.
    pub fn garantir(&self) -> io::Result<()> {
        std::fs::create_dir_all(&self.config)?;
        std::fs::create_dir_all(&self.estado)
    }
}

/// O work root do Hades-Core, presente ou não.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkRoot {
    /// A pasta existe: diário e registro de agentes valem.
    Presente(PathBuf),
    /// A pasta não existe: só agentes avulsos. `sugerido` é onde "Criar" a cria.
    Ausente { sugerido: PathBuf },
}

impl WorkRoot {
    /// Caminho, quando presente.
    pub fn caminho(&self) -> Option<&Path> {
        match self {
            WorkRoot::Presente(p) => Some(p),
            WorkRoot::Ausente { .. } => None,
        }
    }
}

/// Resolve o work root pela regra do Hades-Core (`HADES_WORK_ROOT` > `work-root` > `~/.claude/hades/work`) e confere
/// se existe.
pub fn work_root(env: &Env) -> WorkRoot {
    let root = hades_core::paths::work_root(env);
    if root.is_dir() {
        WorkRoot::Presente(root)
    } else {
        WorkRoot::Ausente { sugerido: root }
    }
}

/// Ação "Criar" da faixa sem work root: cria a pasta na regra do Hades-Core e a devolve.
pub fn criar_work_root(env: &Env) -> io::Result<PathBuf> {
    let root = hades_core::paths::work_root(env);
    std::fs::create_dir_all(&root)?;
    Ok(root)
}

/// `~` no começo vira a casa do dono; o resto fica igual.
pub fn expandir_casa(texto: &str, env: &Env) -> PathBuf {
    if texto == "~" {
        return env.home();
    }
    match texto.strip_prefix("~/") {
        Some(resto) => env.home().join(resto),
        None => PathBuf::from(texto),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_proprio_vence_xdg_e_casa() {
        let env = Env::empty()
            .with("HOME", "/h")
            .with("XDG_CONFIG_HOME", "/x/c")
            .with(ENV_CONFIG, "/a/c")
            .with(ENV_ESTADO, "/a/e");
        let c = Caminhos::do_ambiente(&env);
        assert_eq!(c.config, PathBuf::from("/a/c"));
        assert_eq!(c.estado, PathBuf::from("/a/e"));
    }

    #[test]
    fn xdg_e_depois_casa() {
        let env = Env::empty()
            .with("HOME", "/h")
            .with("XDG_STATE_HOME", "/x/s");
        let c = Caminhos::do_ambiente(&env);
        assert_eq!(c.config, PathBuf::from("/h/.config/argos"));
        assert_eq!(c.estado, PathBuf::from("/x/s/argos"));
        assert_eq!(c.socket(), PathBuf::from("/x/s/argos/argos.sock"));
        assert_eq!(c.pidfile(), PathBuf::from("/x/s/argos/argos-serve.pid"));
        assert_eq!(c.adaptadores(), PathBuf::from("/h/.config/argos/adapters"));
    }

    #[test]
    fn work_root_ausente_sugere_e_cria() {
        let dir = tempfile::tempdir().unwrap();
        let alvo = dir.path().join("work");
        let env = Env::empty()
            .with("HOME", dir.path().to_string_lossy())
            .with("HADES_WORK_ROOT", alvo.to_string_lossy());
        assert_eq!(
            work_root(&env),
            WorkRoot::Ausente {
                sugerido: alvo.clone()
            }
        );
        assert_eq!(criar_work_root(&env).unwrap(), alvo);
        assert_eq!(work_root(&env), WorkRoot::Presente(alvo));
    }

    #[test]
    fn casa_expande_so_no_comeco() {
        let env = Env::empty().with("HOME", "/h");
        assert_eq!(expandir_casa("~/a", &env), PathBuf::from("/h/a"));
        assert_eq!(expandir_casa("/a/~/b", &env), PathBuf::from("/a/~/b"));
    }
}
