//! The summons in course, on disk (`<state>/convocacoes.json`), so that whoever waits for a deliverable
//! (`depende_de`) outlives the supervisor.
//!
//! The agents do not outlive it: a role that was working when the supervisor went down is *interrupted*. Those who
//! depend on it keep waiting, for up to [`INTERRUPTED_FOR_MS`], until the deliverable shows up or the role is
//! recruited again (same summons, same name), which puts the new agent in its place. Nobody recruits it again on
//! their own: that is the owner's choice, because it costs money. `argos parar` drops the waits.

use std::collections::BTreeMap;
use std::path::Path;

use argos_core::protocolo::CorpoServidor;
use serde::{Deserialize, Serialize};

use super::Nucleo;
use super::convocar::{EmCurso, entregou};

/// Format of the file. A newer one is put aside, never guessed at.
const VERSION: u32 = 1;
/// How long the dependents of an interrupted role keep waiting for it.
pub const INTERRUPTED_FOR_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Serialize, Deserialize)]
struct WaitsFile {
    versao: u32,
    convocacoes: Vec<EmCurso>,
}

/// The text of the file; `None` when there is nothing in course, and then there is no file.
pub fn to_text(summons: &BTreeMap<String, EmCurso>) -> Option<String> {
    if summons.is_empty() {
        return None;
    }
    #[derive(Serialize)]
    struct Borrowed<'a> {
        versao: u32,
        convocacoes: Vec<&'a EmCurso>,
    }
    serde_json::to_string_pretty(&Borrowed {
        versao: VERSION,
        convocacoes: summons.values().collect(),
    })
    .map(|t| t + "\n")
    .ok()
}

fn parse(text: &str) -> Result<Vec<EmCurso>, String> {
    let f: WaitsFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if f.versao > VERSION {
        return Err(format!("format {} is newer than {VERSION}", f.versao));
    }
    Ok(f.convocacoes)
}

/// The summons a previous supervisor left, with the roles that went down with it marked as interrupted. A file that
/// cannot be read is renamed to `<file>.unreadable`, so that the next save does not erase it.
pub fn load(file: &Path, now_ms: i64) -> BTreeMap<String, EmCurso> {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("argos serve: could not read {}: {e}", file.display());
            }
            return BTreeMap::new();
        }
    };
    let list = match parse(&text) {
        Ok(l) => l,
        Err(e) => {
            let mut aside = file.as_os_str().to_owned();
            aside.push(".unreadable");
            let _ = std::fs::rename(file, &aside);
            eprintln!(
                "argos serve: {} is unreadable ({e}); kept as {}",
                file.display(),
                Path::new(&aside).display()
            );
            return BTreeMap::new();
        }
    };
    list.into_iter()
        .map(|mut s| {
            s.interrupt(now_ms);
            (s.c.id.clone(), s)
        })
        .collect()
}

impl EmCurso {
    /// The supervisor that ran these agents is gone: every role that was born and did not deliver is interrupted.
    fn interrupt(&mut self, now_ms: i64) {
        for m in &self.c.membros {
            if self.sessoes.contains_key(&m.papel) && !entregou(&m.entrega) {
                self.interrupted.entry(m.papel.clone()).or_insert(now_ms);
            }
        }
    }

    /// Went down with the supervisor and may still be recruited again.
    pub fn is_interrupted(&self, role: &str, now_ms: i64) -> bool {
        self.interrupted
            .get(role)
            .is_some_and(|since| now_ms - since < INTERRUPTED_FOR_MS)
    }

    /// The interrupted role that an agent called `name` takes over.
    fn role_to_resume(&self, name: &str) -> Option<String> {
        self.c
            .membros
            .iter()
            .find(|m| {
                self.interrupted.contains_key(&m.papel) && m.recrutar.nome.as_deref() == Some(name)
            })
            .map(|m| m.papel.clone())
    }
}

impl Nucleo {
    /// An agent was recruited into a summons: if it is an interrupted role coming back, it takes its place.
    pub(super) fn resume_role(&mut self, summons: &str, name: &str, session: &str) {
        let now = self.agora();
        let Some(s) = self.convocacoes.get_mut(summons) else {
            return;
        };
        let Some(role) = s.role_to_resume(name) else {
            return;
        };
        s.interrupted.remove(&role);
        s.sessoes.insert(role, session.to_owned());
        let changed = s.summary_at(now);
        self.gerais(CorpoServidor::ConvocacaoMudou {
            convocacao: changed,
        });
        self.save_waits();
    }

    /// Writes the summons if they changed since the last save. A failure goes to the log once and is tried again.
    pub(super) fn save_waits(&mut self) {
        let text = to_text(&self.convocacoes);
        if text == self.waits_saved {
            return;
        }
        let file = self.caminhos.waits();
        let r = match &text {
            Some(t) => hades_core::atomic::write_file_atomic(&file, t.as_bytes()),
            None => match std::fs::remove_file(&file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        };
        match r {
            Ok(()) => {
                self.waits_saved = text;
                self.waits_failed = false;
            }
            Err(e) if !self.waits_failed => {
                self.waits_failed = true;
                eprintln!("argos serve: could not save {}: {e}", file.display());
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::convocar::tests::summons;
    use super::*;

    #[test]
    fn a_wait_survives_the_supervisor_and_ends_a_day_later() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("convocacoes.json");
        let mut s = summons(d.path());
        s.sessoes.insert("autor".into(), "old".into());
        std::fs::write(&file, to_text(&BTreeMap::from([("c".into(), s)])).unwrap()).unwrap();

        let s = load(&file, 1_000).remove("c").unwrap();
        assert!(s.is_interrupted("autor", 1_000));
        assert!(!s.is_interrupted("revisor", 1_000), "it was never born");
        assert!(!s.is_interrupted("autor", 1_000 + INTERRUPTED_FOR_MS));
        assert!(s.liberados().is_empty());
        assert_eq!(s.role_to_resume("s · autor").as_deref(), Some("autor"));
        assert_eq!(s.role_to_resume("s · revisor"), None);

        // Down a second time: the first interruption still counts.
        std::fs::write(&file, to_text(&BTreeMap::from([("c".into(), s)])).unwrap()).unwrap();
        let s = load(&file, 9_000).remove("c").unwrap();
        assert_eq!(s.interrupted["autor"], 1_000);
    }

    #[test]
    fn who_delivered_before_the_fall_is_not_interrupted() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("convocacoes.json");
        let mut s = summons(d.path());
        s.sessoes.insert("autor".into(), "old".into());
        std::fs::write(d.path().join("a.md"), "done").unwrap();
        std::fs::write(&file, to_text(&BTreeMap::from([("c".into(), s)])).unwrap()).unwrap();
        assert!(load(&file, 0)["c"].interrupted.is_empty());
    }

    #[test]
    fn an_unreadable_or_newer_file_is_put_aside() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("convocacoes.json");
        for text in ["{broken", r#"{"versao": 2, "convocacoes": []}"#] {
            std::fs::write(&file, text).unwrap();
            assert!(load(&file, 0).is_empty());
            assert!(!file.exists());
            let aside = d.path().join("convocacoes.json.unreadable");
            assert_eq!(std::fs::read_to_string(aside).unwrap(), text);
        }
        assert!(load(&file, 0).is_empty(), "no file, no summons");
    }

    #[test]
    fn nothing_in_course_leaves_no_file() {
        assert_eq!(to_text(&BTreeMap::new()), None);
    }
}
