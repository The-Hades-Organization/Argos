//! What Argos remembers for the owner: `<state>/preferencias.json`.
//!
//! The file is shared by the app and the supervisor, and each part of the app writes only its own keys. A write keeps
//! every key it does not know, and a file that cannot be read is never written over.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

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

/// Key of the coordinator's column collapsed into a narrow strip (`true`).
pub const COLUMN_COLLAPSED: &str = "column_collapsed";

/// The choices of the Settings screen. `None` is "not chosen": the default holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preferences {
    pub theme: Option<String>,
    pub motion: Option<bool>,
    pub coordinator: Option<String>,
    pub daily_limit_usd: Option<f64>,
    pub language: Option<String>,
    pub column_collapsed: Option<bool>,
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
            column_collapsed: v.get(COLUMN_COLLAPSED).and_then(Value::as_bool),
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

/// How long a writer waits for another one.
const LOCK_TIMEOUT: Duration = Duration::from_secs(5);

/// Takes `<file>.lock`, which every Argos process that changes the file holds from the read to the write.
fn lock(path: &Path) -> io::Result<hades_core::lock::FlockGuard> {
    let mut lock = path.as_os_str().to_owned();
    lock.push(".lock");
    let end = Instant::now() + LOCK_TIMEOUT;
    loop {
        if let Some(held) = hades_core::lock::try_lock(Path::new(&lock))? {
            return Ok(held);
        }
        if Instant::now() >= end {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "another Argos is writing it",
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Changes the file in place, one writer at a time: two windows, or the app and another process, do not erase each
/// other's keys. A missing file starts empty.
///
/// # Errors
/// The file cannot be read as a JSON object (nothing is written), another process holds it for too long, or the write
/// failed.
pub fn update(path: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let _held = lock(path)?;
    let mut keys = match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Map::new(),
        Ok(t) => serde_json::from_str::<Map<String, Value>>(&t)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(e) => return Err(e),
    };
    change(&mut keys);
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

    /// Another process that already read the file, and only now writes it.
    #[test]
    fn a_write_waits_for_the_one_in_course_and_keeps_both_choices() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("preferencias.json");
        let other = lock(&file).unwrap();
        std::thread::scope(|s| {
            let mine = s.spawn(|| {
                update(&file, |k| {
                    k.insert(THEME.into(), "light".into());
                })
            });
            std::thread::sleep(Duration::from_millis(200));
            assert!(!mine.is_finished(), "it has to wait for its turn");
            std::fs::write(&file, r#"{"motion": false}"#).unwrap();
            drop(other);
            mine.join().unwrap().unwrap();
        });
        let p = Preferences::load(&file);
        assert_eq!((p.theme.as_deref(), p.motion), (Some("light"), Some(false)));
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

    #[test]
    fn the_collapsed_column_is_optional_and_read_when_present() {
        assert_eq!(Preferences::from_json(&json!({})).column_collapsed, None);
        assert_eq!(
            Preferences::from_json(&json!({ (COLUMN_COLLAPSED): true })).column_collapsed,
            Some(true)
        );
        assert_eq!(
            Preferences::from_json(&json!({ (COLUMN_COLLAPSED): "yes" })).column_collapsed,
            None
        );
    }
}
