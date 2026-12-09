//! What `/proc` tells about processes: a process's name, parent and start time, and the chain of its ancestors.
//!
//! [`stat`] and the chain are adapted from op-reason (crates/op-reason/src/procfs.rs).

use std::fs;
use std::path::Path;

use ask_reason_core::app::Proc;
use ask_reason_core::shell::program_name;

/// The `comm`, the parent and the start time (clock ticks after boot) of `<root>/<pid>/stat` (fields 2, 4 and 22).
pub fn stat(root: &Path, pid: u32) -> Option<(String, u32, u64)> {
    let text = fs::read_to_string(root.join(pid.to_string()).join("stat")).ok()?;
    // comm is in parentheses and may contain spaces and parentheses: it ends at the last ") "
    let open = text.find('(')?;
    let close = text.rfind(") ")?;
    let comm = text.get(open + 1..close)?.to_owned();
    let mut fields = text.get(close + 2..)?.split_whitespace();
    let ppid = fields.nth(1)?.parse().ok()?;
    let started = fields.nth(17)?.parse().ok()?;
    Some((comm, ppid, started))
}

/// The process `pid`, when it exists.
pub fn proc_of(root: &Path, pid: u32) -> Option<Proc> {
    let (name, _, started) = stat(root, pid)?;
    Some(Proc { pid, started, name })
}

/// Whether the process `pid` is there and is the one that started at `started` (0: any).
pub fn alive(root: &Path, pid: u32, started: u64) -> bool {
    stat(root, pid).is_some_and(|(_, _, s)| started == 0 || s == started)
}

/// `start`'s ancestors, nearest first (at most 64). A parent that started after its child ends the chain: that PID was
/// reused.
pub fn ancestors(root: &Path, start: u32) -> Vec<Proc> {
    let mut out: Vec<Proc> = Vec::new();
    let Some((_, mut ppid, mut child_started)) = stat(root, start) else {
        return out;
    };
    for _ in 0..64 {
        if ppid <= 1 {
            break;
        }
        let Some((name, next, started)) = stat(root, ppid) else {
            break;
        };
        if started > child_started {
            break;
        }
        out.push(Proc {
            pid: ppid,
            started,
            name,
        });
        child_started = started;
        if next == ppid {
            break;
        }
        ppid = next;
    }
    out
}

/// Shells and wrappers that stand between an agent and the hook (or the command it runs): the fallback looks past them.
const PASS_THROUGH: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "ksh",
    "mksh",
    "ash",
    "busybox",
    "env",
    "timeout",
    "nice",
    "nohup",
    "setsid",
    "sudo",
    "doas",
    "script",
    "stdbuf",
    "xargs",
    "nix",
    "direnv",
    "mise",
    "uv",
    "ask-reason",
];

/// The processes that are no agent: the system's roots.
const ROOTS: &[&str] = &["init", "systemd", "sshd"];

/// The nearest of `chain` whose name is one of `names`; when none is, and `fallback`, the nearest that is not a shell or
/// a wrapper (and not a root of the system).
pub fn pick(chain: &[Proc], names: &[&str], fallback: bool) -> Option<Proc> {
    if let Some(p) = chain
        .iter()
        .find(|p| names.contains(&program_name(&p.name).as_str()))
    {
        return Some(p.clone());
    }
    if !fallback {
        return None;
    }
    chain
        .iter()
        .find(|p| !PASS_THROUGH.contains(&program_name(&p.name).as_str()))
        .filter(|p| {
            let n = program_name(&p.name);
            !ROOTS.contains(&n.as_str()) && !n.starts_with("relay(")
        })
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, name: &str) -> Proc {
        Proc {
            pid,
            started: 1,
            name: name.into(),
        }
    }

    #[test]
    fn the_agent_by_name_else_past_the_shells() {
        let chain = vec![p(3, "sh"), p(2, "claude"), p(1, "bash")];
        assert_eq!(pick(&chain, &["claude"], true).unwrap().pid, 2);
        assert_eq!(pick(&chain, &["codex"], false), None);
        let npm = vec![p(5, "bash"), p(4, "node"), p(3, "zsh")];
        assert_eq!(pick(&npm, &["claude"], true).unwrap().name, "node");
        let none = vec![p(5, "bash"), p(4, "init")];
        assert_eq!(pick(&none, &["claude"], true), None);
        let wsl = vec![p(9, "sh"), p(8, "Relay(7)")];
        assert_eq!(pick(&wsl, &[], true), None);
    }

    #[test]
    fn this_process_and_its_parents() {
        let root = Path::new("/proc");
        let me = std::process::id();
        let mine = proc_of(root, me).unwrap();
        assert!(alive(root, me, mine.started));
        assert!(!alive(root, me, mine.started + 1));
        let chain = ancestors(root, me);
        assert!(!chain.is_empty(), "the test runner has a parent");
        assert!(chain.iter().all(|a| a.pid != me));
    }

    #[test]
    fn stat_with_a_name_that_holds_parentheses() {
        let dir = std::env::temp_dir().join(format!("ask-reason-procfs-{}", std::process::id()));
        let pdir = dir.join("42");
        std::fs::create_dir_all(&pdir).unwrap();
        let mut fields = vec!["S".to_owned(), "7".to_owned()];
        fields.extend((0..17).map(|i| i.to_string()));
        fields.push("12345".to_owned());
        std::fs::write(
            pdir.join("stat"),
            format!("42 (a (b) c) {}", fields.join(" ")),
        )
        .unwrap();
        assert_eq!(stat(&dir, 42), Some(("a (b) c".to_owned(), 7, 12345)));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
