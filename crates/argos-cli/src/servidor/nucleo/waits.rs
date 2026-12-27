//! The summons in course, on disk (`<state>/convocacoes.json`), so that whoever waits for a deliverable
//! (`depende_de`) outlives the supervisor.
//!
//! The agents do not outlive it: a role that was working when the supervisor went down is *interrupted*. Those who
//! depend on it keep waiting, for up to [`INTERRUPTED_FOR_MS`], until the deliverable shows up or the role is
//! recruited again (same summons, same name), which puts the new agent in its place. Nobody recruits it again on
//! their own: that is the owner's choice, because it costs money. `argos stop` drops the waits.

use std::collections::BTreeMap;
use std::path::Path;

use argos_core::caminhos::Caminhos;
use argos_core::proposta::PedidoRecrutar;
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

/// `true` when `argos stop` left its mark: the waits on disk are cancelled, and go away. If they cannot be removed, the
/// mark stays.
pub fn drop_cancelled(c: &Caminhos) -> bool {
    let mark = c.waits_cancelled();
    if !mark.exists() {
        return false;
    }
    match std::fs::remove_file(c.waits()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            eprintln!("argos serve: could not remove {}: {e}", c.waits().display());
        }
        _ => {
            let _ = std::fs::remove_file(mark);
        }
    }
    true
}

/// The summons a previous supervisor left, with the roles that went down with it marked as interrupted. A file that
/// cannot be read is renamed to `<file>.unreadable`, so that the next save does not erase it.
pub fn load(file: &Path, now_ms: i64) -> BTreeMap<String, EmCurso> {
    let bytes = match std::fs::read(file) {
        Ok(t) => t,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                eprintln!("argos serve: could not read {}: {e}", file.display());
            }
            return BTreeMap::new();
        }
    };
    let parsed = String::from_utf8(bytes)
        .map_err(|e| e.to_string())
        .and_then(|t| parse(&t));
    let list = match parsed {
        Ok(l) => l,
        Err(e) => {
            let mut aside = file.as_os_str().to_owned();
            aside.push(".unreadable");
            let kept = match std::fs::rename(file, &aside) {
                Ok(()) => format!("kept as {}", Path::new(&aside).display()),
                Err(r) => format!("and could not be put aside: {r}"),
            };
            eprintln!(
                "argos serve: {} is unreadable ({e}); {kept}",
                file.display()
            );
            return BTreeMap::new();
        }
    };
    list.into_iter()
        .map(|mut s| {
            s.try_unopened_again();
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

    /// The supervisor went down between writing that a member was being born and opening its terminal: nobody saw it, so
    /// it is born again. Only once, in case opening it is what brings the supervisor down; after that it is an
    /// interrupted role, and the owner decides.
    fn try_unopened_again(&mut self) {
        for m in &self.c.membros {
            if self.is_unopened(&m.papel)
                && !entregou(&m.entrega)
                && self.tried_again.insert(m.papel.clone())
            {
                self.sessoes.remove(&m.papel);
            }
        }
    }

    /// Written as being born, but its session was never known.
    pub(super) fn is_unopened(&self, role: &str) -> bool {
        self.sessoes.get(role).is_some_and(String::is_empty)
    }

    /// Went down with the supervisor and may still be recruited again.
    pub fn is_interrupted(&self, role: &str, now_ms: i64) -> bool {
        self.interrupted
            .get(role)
            .is_some_and(|since| now_ms - since < INTERRUPTED_FOR_MS)
    }

    /// The name of the agent of a role.
    pub(super) fn agent_name(&self, role: &str) -> String {
        self.c
            .membros
            .iter()
            .find(|m| m.papel == role)
            .and_then(|m| m.recrutar.nome.clone())
            .unwrap_or_else(|| role.to_owned())
    }

    /// The interrupted role that an agent called `name` takes over.
    fn role_to_resume(&self, name: &str) -> Option<String> {
        self.c
            .membros
            .iter()
            .find(|m| {
                self.interrupted.contains_key(&m.papel)
                    && !self.entregues.contains(&m.papel)
                    && m.recrutar.nome.as_deref() == Some(name)
            })
            .map(|m| m.papel.clone())
    }
}

/// Completes the request that brings an interrupted role back. Its terminal is long gone, so whoever asks may not
/// know the folder or the brief: without a session to resume, both come from the summons. A request without a summons
/// (`argos recruit --name`) finds it by the name and the adapter, in the latest summons of the squad.
fn complete(summons: &BTreeMap<String, EmCurso>, r: &mut PedidoRecrutar) {
    let Some(name) = r.nome.clone() else {
        return;
    };
    let found = summons
        .values()
        .filter(|s| r.convocacao.as_ref().is_none_or(|c| *c == s.c.id))
        .filter_map(|s| {
            let role = s.role_to_resume(&name)?;
            let m = s.c.membros.iter().find(|m| m.papel == role)?;
            Some((s, &m.recrutar))
        })
        .max_by_key(|(s, _)| s.inicio_ms)
        .map(|(s, stored)| (s.c.id.clone(), stored));
    let Some((id, stored)) = found else {
        return;
    };
    if r.convocacao.is_none() {
        if r.adaptador != stored.adaptador {
            return;
        }
        r.convocacao = Some(id);
    }
    if r.retomar_sessao.is_some() {
        return;
    }
    if !r.dir_chosen {
        r.dir.clone_from(&stored.dir);
    }
    if r.prompt_inicial.is_none() {
        r.prompt_inicial.clone_from(&stored.prompt_inicial);
    }
    if r.projeto.is_none() {
        r.projeto.clone_from(&stored.projeto);
    }
    if r.adaptador == stored.adaptador {
        if r.modelo.is_none() {
            r.modelo.clone_from(&stored.modelo);
        }
        if r.esforco.is_none() {
            r.esforco.clone_from(&stored.esforco);
        }
    }
}

impl Nucleo {
    /// See [`complete`].
    pub(super) fn fill_interrupted(&self, r: &mut PedidoRecrutar) {
        complete(&self.convocacoes, r);
    }

    /// Writes that `role` is being born. `false`: the disk still says it was not, so it cannot be born now (the next
    /// tick tries again). A summons the disk does not know has nothing to repeat after a crash.
    pub(super) fn save_birth(&mut self, summons: &str, role: &str) -> bool {
        if let Some(s) = self.convocacoes.get_mut(summons) {
            s.sessoes.insert(role.to_owned(), String::new());
        }
        self.save_waits();
        let id = format!("\"{summons}\"");
        if self.waits_failed && self.waits_saved.as_ref().is_some_and(|t| t.contains(&id)) {
            if let Some(s) = self.convocacoes.get_mut(summons) {
                s.sessoes.remove(role);
            }
            return false;
        }
        true
    }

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
    fn a_member_registered_but_not_opened_is_born_again_once() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("convocacoes.json");
        let mut s = summons(d.path());
        s.sessoes.insert("autor".into(), String::new());
        std::fs::write(&file, to_text(&BTreeMap::from([("c".into(), s)])).unwrap()).unwrap();
        let mut s = load(&file, 1_000).remove("c").unwrap();
        assert!(!s.is_interrupted("autor", 1_000));
        assert_eq!(s.liberados(), vec!["autor".to_owned()]);

        // It went down at the same point again: now it waits for the owner, in sight.
        s.sessoes.insert("autor".into(), String::new());
        std::fs::write(&file, to_text(&BTreeMap::from([("c".into(), s)])).unwrap()).unwrap();
        let s = load(&file, 2_000).remove("c").unwrap();
        assert!(s.is_interrupted("autor", 2_000));
        assert!(s.liberados().is_empty());
        let author = &s.summary_at(2_000).membros[0];
        assert_eq!(author.sessao, None);
        let reason = author.bloqueio.as_deref().unwrap();
        assert!(reason.contains("s · autor"), "{reason}");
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
    fn a_file_that_is_not_text_is_put_aside_too() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("convocacoes.json");
        std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert!(load(&file, 0).is_empty());
        assert!(!file.exists());
        assert!(d.path().join("convocacoes.json.unreadable").exists());
    }

    #[test]
    fn an_interrupted_role_comes_back_with_its_folder_and_brief() {
        let d = tempfile::tempdir().unwrap();
        let mut s = summons(d.path());
        s.sessoes.insert("autor".into(), "old".into());
        s.interrupted.insert("autor".into(), 0);
        s.c.membros[0].recrutar.dir = "/work".into();
        s.c.membros[0].recrutar.prompt_inicial = Some("the brief".into());
        let all = BTreeMap::from([("c".to_owned(), s)]);
        let ask = |adapter: &str, session: Option<&str>| {
            let mut r = PedidoRecrutar {
                adaptador: adapter.into(),
                dir: "/elsewhere".into(),
                nome: Some("s · autor".into()),
                retomar_sessao: session.map(Into::into),
                ..Default::default()
            };
            complete(&all, &mut r);
            r
        };
        let r = ask("shell", None);
        assert_eq!(r.convocacao.as_deref(), Some("c"));
        assert_eq!(r.dir, "/work");
        assert_eq!(r.prompt_inicial.as_deref(), Some("the brief"));

        // `--dir` is the owner's choice; the brief still comes along.
        let mut r = PedidoRecrutar {
            adaptador: "shell".into(),
            dir: "/elsewhere".into(),
            dir_chosen: true,
            nome: Some("s · autor".into()),
            ..Default::default()
        };
        complete(&all, &mut r);
        assert_eq!(r.dir, "/elsewhere");
        assert_eq!(r.prompt_inicial.as_deref(), Some("the brief"));

        // A resumed session already knows its brief.
        let r = ask("shell", Some("x"));
        assert_eq!(r.convocacao.as_deref(), Some("c"));
        assert_eq!((r.dir.as_str(), r.prompt_inicial), ("/elsewhere", None));

        // The same name with another adapter is somebody else.
        assert_eq!(ask("codex", None).convocacao, None);

        // A role that delivered after all has nothing to redo.
        let mut all = all;
        let s = all.get_mut("c").unwrap();
        s.entregues.insert("autor".into());
        assert_eq!(s.role_to_resume("s · autor"), None);
    }

    #[test]
    fn nothing_in_course_leaves_no_file() {
        assert_eq!(to_text(&BTreeMap::new()), None);
    }
}
