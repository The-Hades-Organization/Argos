//! What Argos remembers for the owner: `<state>/preferencias.json`.
//!
//! The file is shared by the app and the supervisor, and each part of the app writes only its own keys. A write keeps
//! every key it does not know, and a file that cannot be read is never written over.

use std::io;
use std::path::Path;
use std::sync::Mutex;

use serde_json::{Map, Value};

use crate::lang::Lang;

/// Key of the theme: `dark`, `light` or `system`.
pub const THEME: &str = "theme";
/// Key of the animations: `false` turns them off.
pub const MOTION: &str = "motion";
/// Key of the adapter of the coordinator.
pub const COORDINATOR: &str = "coordinator";
/// Key of the cost of a day, in US$, from which the status bar warns.
pub const DAILY_LIMIT_USD: &str = "daily_limit_usd";

/// Key of the language: `en` or `pt-BR`.
pub const LANGUAGE: &str = "language";

/// The choices of the Settings screen. `None` is "not chosen": the default holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preferences {
    pub theme: Option<String>,
    pub motion: Option<bool>,
    pub coordinator: Option<String>,
    pub daily_limit_usd: Option<f64>,
    pub language: Option<String>,
}

impl Preferences {
    /// Reads the known keys. A key with the wrong type counts as not chosen.
    pub fn from_json(v: &Value) -> Self {
        let text = |k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Self {
            theme: text(THEME),
            motion: v.get(MOTION).and_then(Value::as_bool),
            coordinator: text(COORDINATOR),
            daily_limit_usd: v
                .get(DAILY_LIMIT_USD)
                .and_then(Value::as_f64)
                .filter(|l| l.is_finite() && *l > 0.0),
            language: text(LANGUAGE),
        }
    }

    /// The language picked, when Argos knows it.
    pub fn language(&self) -> Option<Lang> {
        self.language.as_deref().and_then(Lang::from_code)
    }

    /// Reads the file. A missing or unreadable one gives the defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .map(|v| Self::from_json(&v))
            .unwrap_or_default()
    }
}

/// Changes the file in place, one writer at a time in this process. A missing file starts empty.
///
/// # Errors
/// The file cannot be read as a JSON object (nothing is written), or the write failed.
pub fn update(path: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> io::Result<()> {
    static WRITER: Mutex<()> = Mutex::new(());
    let _one = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    let mut keys = match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Map::new(),
        Ok(t) => serde_json::from_str::<Map<String, Value>>(&t)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e),
    };
    change(&mut keys);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(&Value::Object(keys))?;
    hades_core::atomic::write_file_atomic(path, text.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_write_keeps_the_keys_of_0_2_0_and_the_unknown_ones() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferencias.json");
        std::fs::write(
            &file,
            r#"{"foco_sessao_recolhida": true, "foco_pendencia_recolhida": false, "later": [1]}"#,
        )
        .unwrap();
        assert_eq!(Preferences::load(&file), Preferences::default());
        update(&file, |k| {
            k.insert(THEME.into(), "light".into());
        })
        .unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            v,
            json!({
                "foco_sessao_recolhida": true,
                "foco_pendencia_recolhida": false,
                "later": [1],
                "theme": "light"
            })
        );
        assert_eq!(Preferences::load(&file).theme.as_deref(), Some("light"));
    }

    #[test]
    fn an_unreadable_file_is_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferencias.json");
        std::fs::write(&file, "{ \"theme\": ").unwrap();
        let e = update(&file, |k| {
            k.insert(THEME.into(), "light".into());
        })
        .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ \"theme\": ");
        assert_eq!(Preferences::load(&file), Preferences::default());
    }

    #[test]
    fn a_missing_file_is_created_with_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("state/preferencias.json");
        update(&file, |k| {
            k.insert(MOTION.into(), false.into());
        })
        .unwrap();
        assert_eq!(Preferences::load(&file).motion, Some(false));
    }

    #[test]
    fn a_wrong_value_counts_as_not_chosen() {
        let p = Preferences::from_json(&json!({
            "theme": 3, "motion": "no", "coordinator": "  ", "daily_limit_usd": -1
        }));
        assert_eq!(p, Preferences::default());
        let p = Preferences::from_json(&json!({
            "theme": "dark", "motion": false, "coordinator": "codex", "daily_limit_usd": 10
        }));
        assert_eq!(p.theme.as_deref(), Some("dark"));
        assert_eq!(p.motion, Some(false));
        assert_eq!(p.coordinator.as_deref(), Some("codex"));
        assert_eq!(p.daily_limit_usd, Some(10.0));
    }
}
