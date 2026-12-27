//! Who is on the other side of a connection: the owner, or something that runs inside an agent.
//!
//! The supervisor is a subreaper ([`adopt_orphans`]): a process whose parent ended goes to it instead of pid 1, so
//! what an agent starts stays below the supervisor for as long as the supervisor lives. Whoever is below it is not the
//! owner, and neither is whoever cannot be placed. What is left when the supervisor stops is ended with it
//! ([`end_descendants`]), because the next supervisor would not see it below itself.
//!
//! This is not isolation: every process here has the owner's user account. A program that asks something outside Argos
//! to run a command for it (the user's systemd, a tmux server that was already open) comes from outside.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, WaitOptions};

/// How often the orphans that ended are collected.
pub const REAP_EVERY: Duration = Duration::from_secs(2);
/// More ancestors than this and the process cannot be placed.
const MAX_DEPTH: usize = 1024;

/// What `/proc/<pid>/stat` says of a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process {
    pub pid: u32,
    pub state: char,
    pub parent: u32,
    pub session: u32,
    /// Ticks from the boot to its start: with the pid, tells a process from another that got the same number later.
    pub start: u64,
}

impl Process {
    pub fn ended(&self) -> bool {
        matches!(self.state, 'Z' | 'X')
    }
}

/// The name of the command may have spaces and parentheses, so the fields count from the last one.
fn parse(pid: u32, stat: &str) -> Option<Process> {
    let fields: Vec<&str> = stat[stat.rfind(')')? + 1..].split_whitespace().collect();
    Some(Process {
        pid,
        state: fields.first()?.chars().next()?,
        parent: fields.get(1)?.parse().ok()?,
        session: fields.get(3)?.parse().ok()?,
        start: fields.get(19)?.parse().ok()?,
    })
}

pub fn read(pid: u32) -> Option<Process> {
    // The name of a command does not have to be UTF-8.
    let stat = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    parse(pid, &String::from_utf8_lossy(&stat))
}

fn all() -> Vec<Process> {
    std::fs::read_dir("/proc")
        .map(|d| {
            d.flatten()
                .filter_map(|e| e.file_name().to_str()?.parse().ok())
                .filter_map(read)
                .collect()
        })
        .unwrap_or_default()
}

/// Where a client comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Owner,
    /// Inside an agent, or impossible to tell: the client and its ancestors, as far as they are known.
    Inside(Vec<u32>),
}

/// From `pid` up to `top`, or to the first process of the system. `None` when a link is missing.
fn lineage(pid: u32, top: u32) -> Option<Vec<(u32, u64)>> {
    let mut line = Vec::new();
    let mut now = pid;
    while line.len() < MAX_DEPTH {
        let p = read(now)?;
        line.push((p.pid, p.start));
        // The first process may be hidden from this account, and says nothing that its child does not.
        if p.pid == top || p.parent == 0 || (p.parent == 1 && top != 1) {
            return Some(line);
        }
        now = p.parent;
    }
    None
}

/// The process still carries what the supervisor of this state folder puts in the environment of its agents. It says
/// nothing when absent, but catches what an agent left behind a supervisor that was killed.
fn marked(pid: u32, state_dir: &Path) -> bool {
    let Ok(env) = std::fs::read(format!("/proc/{pid}/environ")) else {
        return false;
    };
    let value = |name: &str| {
        env.split(|b| *b == 0)
            .find_map(|v| v.strip_prefix(name.as_bytes())?.strip_prefix(b"="))
    };
    value(argos_sessao::ENV_SESSAO).is_some()
        && value(argos_core::caminhos::ENV_ESTADO) == Some(state_dir.as_os_str().as_bytes())
}

/// Places the process that opened a connection to the supervisor `me`.
pub fn of(pid: Option<u32>, me: u32, state_dir: &Path) -> Origin {
    let Some(pid) = pid else {
        return Origin::Inside(Vec::new());
    };
    for _ in 0..20 {
        // A parent may end between two readings, and its child changes place: only two equal ones in a row count.
        if let Some(line) = lineage(pid, me)
            && lineage(pid, me).as_ref() == Some(&line)
        {
            let pids: Vec<u32> = line.iter().map(|(p, _)| *p).collect();
            let inside = pids.contains(&me) || pids.iter().any(|p| marked(*p, state_dir));
            return if inside {
                Origin::Inside(pids)
            } else {
                Origin::Owner
            };
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Origin::Inside(Vec::new())
}

/// From now on the orphans of the agents come to this process.
///
/// # Errors
/// The system refused. The supervisor must not go on: it would not know who is inside.
pub fn adopt_orphans() -> std::io::Result<()> {
    rustix::process::set_child_subreaper(Some(rustix::process::getpid()))?;
    Ok(())
}

/// `false`: this account may not signal it (`sudo` in a terminal).
fn signal(pid: u32, s: Signal) -> bool {
    i32::try_from(pid)
        .ok()
        .and_then(Pid::from_raw)
        .is_some_and(|p| rustix::process::kill_process(p, s) != Err(rustix::io::Errno::PERM))
}

/// Collects the orphans that ended. What the supervisor starts has who waits for it: the short commands stay in its
/// own session and are never touched here, and the thread of an agent is given a whole interval.
pub fn reap(seen: &mut BTreeSet<(u32, u64)>) {
    let me = std::process::id();
    let Some(mine) = read(me) else { return };
    let ended: BTreeSet<(u32, u64)> = all()
        .iter()
        .filter(|p| p.parent == me && p.ended() && p.session != mine.session)
        .map(|p| (p.pid, p.start))
        .collect();
    for (pid, _) in ended.intersection(seen) {
        if let Some(p) = i32::try_from(*pid).ok().and_then(Pid::from_raw) {
            let _ = rustix::process::waitpid(Some(p), WaitOptions::NOHANG);
        }
    }
    *seen = ended;
}

/// Alive and below `me`, but for the commands of `me` itself (same session).
fn below(me: u32) -> Vec<Process> {
    let Some(mine) = read(me) else {
        return Vec::new();
    };
    let mut children: BTreeMap<u32, Vec<Process>> = BTreeMap::new();
    for p in all() {
        children.entry(p.parent).or_default().push(p);
    }
    let mut found = Vec::new();
    let mut next = vec![me];
    while let Some(pid) = next.pop() {
        for p in children.remove(&pid).unwrap_or_default() {
            next.push(p.pid);
            if !p.ended() && p.session != mine.session {
                found.push(p);
            }
        }
    }
    found
}

/// Ends everything the agents left running: asks, waits up to `grace`, and then kills until nobody is left.
pub fn end_descendants(grace: Duration) {
    let me = std::process::id();
    for p in below(me) {
        signal(p.pid, Signal::HUP);
        signal(p.pid, Signal::TERM);
    }
    let end = Instant::now() + grace;
    while Instant::now() < end && !below(me).is_empty() {
        std::thread::sleep(Duration::from_millis(50));
    }
    for _ in 0..100 {
        let left = below(me);
        if left.is_empty() {
            return;
        }
        let mut reached = false;
        for p in &left {
            reached |= signal(p.pid, Signal::KILL);
        }
        if !reached {
            let pids: Vec<u32> = left.iter().map(|p| p.pid).collect();
            eprintln!("argos serve: could not end {pids:?}: they belong to another account");
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn a_name_with_parentheses_does_not_move_the_fields() {
        let stat = "123 (my (prog) x) S 77 120 119 0 -1 4 1 2 3 4 5 6 7 8 20 0 1 0 9876 1 2";
        assert_eq!(
            parse(123, stat),
            Some(Process {
                pid: 123,
                state: 'S',
                parent: 77,
                session: 119,
                start: 9876
            })
        );
        assert_eq!(parse(1, "garbage"), None);
        assert_eq!(parse(1, "1 (x) S 0"), None);
    }

    #[test]
    fn who_is_above_is_the_owner_and_who_is_below_is_inside() {
        let me = std::process::id();
        let nowhere = Path::new("/nowhere");
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let inside = of(Some(child.id()), me, nowhere);
        // Seen from the child, this process is above.
        let outside = of(Some(me), child.id(), nowhere);
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(inside, Origin::Inside(vec![child.id(), me]));
        assert_eq!(outside, Origin::Owner);
    }

    #[test]
    fn who_cannot_be_placed_is_not_the_owner() {
        let me = std::process::id();
        let mut gone = Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        for pid in [None, Some(gone.id())] {
            assert_eq!(
                of(pid, me, Path::new("/nowhere")),
                Origin::Inside(Vec::new())
            );
        }
    }

    #[test]
    fn the_environment_of_an_agent_marks_what_it_left() {
        let run = |state: &str| {
            let mut child = Command::new("sleep")
                .arg("30")
                .env(argos_sessao::ENV_SESSAO, "abc")
                .env(argos_core::caminhos::ENV_ESTADO, state)
                .spawn()
                .unwrap();
            // Until the `exec`, the child still shows the environment of the test.
            let end = Instant::now() + Duration::from_secs(5);
            while !marked(child.id(), Path::new(state)) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(5));
            }
            // The supervisor here is a process that is not above it.
            let origin = of(Some(child.id()), u32::MAX, Path::new("/mine"));
            child.kill().unwrap();
            child.wait().unwrap();
            origin
        };
        assert!(matches!(run("/mine"), Origin::Inside(_)));
        assert_eq!(
            run("/other"),
            Origin::Owner,
            "an agent of another supervisor"
        );
    }
}
