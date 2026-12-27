//! The language of what Argos shows: English, or Brazilian Portuguese when the owner picks it.
//!
//! `ARGOS_LANG` (`en` or `pt-BR`) wins; then the `language` key of `preferencias.json`, which the Settings screen
//! writes; then English. In the supervisor, which is shared, the preferences win ([`load_shared`]). The language is
//! one per process. What goes to files and to the protocol does not depend on it: names, keys and states keep their
//! spelling.

use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::Env;
use crate::preferences::Preferences;

/// Variable that fixes the language.
pub const ENV_LANG: &str = "ARGOS_LANG";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    English,
    Portuguese,
}

/// The tests written before there was English check the texts in Portuguese.
const START: Lang = if cfg!(any(test, feature = "portuguese-by-default")) {
    Lang::Portuguese
} else {
    Lang::English
};

static CURRENT: AtomicU8 = AtomicU8::new(START as u8);

#[cfg(any(test, feature = "portuguese-by-default"))]
thread_local! {
    static OF_THIS_THREAD: std::cell::Cell<Option<Lang>> = const { std::cell::Cell::new(None) };
}

/// For tests: the language of this thread alone, since the tests of a crate share the process.
#[cfg(any(test, feature = "portuguese-by-default"))]
pub fn set_for_this_thread(l: Option<Lang>) {
    OF_THIS_THREAD.set(l);
}

impl Lang {
    /// `en`, `pt-BR` and close spellings (`pt`, `pt_BR.UTF-8`).
    pub fn from_code(code: &str) -> Option<Lang> {
        let code = code.trim().to_ascii_lowercase();
        match code.split(['-', '_', '.']).next() {
            Some("en") => Some(Lang::English),
            Some("pt") => Some(Lang::Portuguese),
            _ => None,
        }
    }

    /// What the preferences keep.
    pub fn code(self) -> &'static str {
        match self {
            Lang::English => "en",
            Lang::Portuguese => "pt-BR",
        }
    }
}

/// The language fixed by [`ENV_LANG`].
pub fn from_env(env: &Env) -> Option<Lang> {
    env.get(ENV_LANG).and_then(Lang::from_code)
}

/// Picks the language of this process from the environment and the preferences. Cheap enough to call again when the
/// file may have changed.
pub fn load(env: &Env, preferences: &Path) {
    let picked = from_env(env)
        .or_else(|| Preferences::load(preferences).language())
        .unwrap_or(START);
    set(picked);
}

/// The language of the supervisor. It serves the app and every command, and may have been started by a command that had
/// [`ENV_LANG`] only for itself, so here the choice made in Settings wins.
pub fn load_shared(env: &Env, preferences: &Path) {
    let picked = Preferences::load(preferences)
        .language()
        .or_else(|| from_env(env))
        .unwrap_or(START);
    set(picked);
}

pub fn set(l: Lang) {
    #[cfg(any(test, feature = "portuguese-by-default"))]
    if OF_THIS_THREAD.get().is_some() {
        return set_for_this_thread(Some(l));
    }
    CURRENT.store(l as u8, Ordering::Relaxed);
}

pub fn current() -> Lang {
    #[cfg(any(test, feature = "portuguese-by-default"))]
    if let Some(l) = OF_THIS_THREAD.get() {
        return l;
    }
    if CURRENT.load(Ordering::Relaxed) == Lang::Portuguese as u8 {
        Lang::Portuguese
    } else {
        Lang::English
    }
}

pub fn is_portuguese() -> bool {
    current() == Lang::Portuguese
}

/// The text in the current language.
pub fn tr(english: &'static str, portuguese: &'static str) -> &'static str {
    if is_portuguese() { portuguese } else { english }
}

/// `format!` in the current language. Both texts take the same arguments.
#[macro_export]
macro_rules! trf {
    ($english:tt, $portuguese:tt $(, $($arg:tt)*)?) => {
        if $crate::lang::is_portuguese() {
            format!($portuguese $(, $($arg)*)?)
        } else {
            format!($english $(, $($arg)*)?)
        }
    };
}

/// A number with `places` decimals: `1.5`, or `1,5` in Portuguese.
pub fn decimal(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    if is_portuguese() {
        s.replace('.', ",")
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_close_spellings() {
        for (code, l) in [
            ("en", Some(Lang::English)),
            ("en_US.UTF-8", Some(Lang::English)),
            ("pt-BR", Some(Lang::Portuguese)),
            ("PT", Some(Lang::Portuguese)),
            ("fr", None),
            ("", None),
        ] {
            assert_eq!(Lang::from_code(code), l, "{code}");
        }
        for l in [Lang::English, Lang::Portuguese] {
            assert_eq!(Lang::from_code(l.code()), Some(l));
        }
    }

    #[test]
    fn the_variable_wins_except_in_the_supervisor() {
        let dir = tempfile::tempdir().unwrap();
        let prefs = dir.path().join("preferencias.json");
        let env = Env::empty().with(ENV_LANG, "pt-BR");
        set_for_this_thread(Some(Lang::English));
        load_shared(&env, &prefs);
        assert_eq!(
            current(),
            Lang::Portuguese,
            "without a choice, the variable"
        );
        std::fs::write(&prefs, r#"{"language": "en"}"#).unwrap();
        load_shared(&env, &prefs);
        assert_eq!(current(), Lang::English);
        load(&env, &prefs);
        assert_eq!(current(), Lang::Portuguese);
        set_for_this_thread(None);
    }

    #[test]
    fn texts_and_numbers_follow_the_language() {
        let who = "ana";
        let all = || {
            (
                tr("yes", "sim"),
                trf!("hi {who}, {}", "oi {who}, {}", 1),
                decimal(1.25, 1),
            )
        };
        set_for_this_thread(Some(Lang::English));
        assert_eq!(all(), ("yes", "hi ana, 1".to_owned(), "1.2".to_owned()));
        set_for_this_thread(Some(Lang::Portuguese));
        assert_eq!(all(), ("sim", "oi ana, 1".to_owned(), "1,2".to_owned()));
    }
}
