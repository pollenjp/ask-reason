//! Adapted from op-reason (crates/op-reason-win/src/win/procs.rs).
//!
//! The process list: who our ancestors are (to find the agent), and when a process was created (to tell a reused
//! process id).

use std::collections::HashMap;

use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

/// One process of the snapshot.
#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub exe: String,
}

/// All processes right now (empty when the snapshot fails).
pub fn snapshot() -> Vec<Proc> {
    let mut out = Vec::new();
    // SAFETY: Toolhelp calls with a properly sized entry; the snapshot handle is closed at the end.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(e.szExeFile.len());
            out.push(Proc {
                pid: e.th32ProcessID,
                ppid: e.th32ParentProcessID,
                exe: String::from_utf16_lossy(&e.szExeFile[..len]),
            });
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// The creation time of a process (100-ns units), when we may open it.
pub fn created(pid: u32) -> Option<u64> {
    // SAFETY: the handle is closed before returning; out parameters are on the stack.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut c, mut x, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let r = GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u);
        let _ = CloseHandle(h);
        r.ok()?;
        Some((u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
    }
}

/// This process and its ancestors, nearest first: `(pid, image name)`, at most 64. Stops at a parent created after its
/// child: that PID was reused by an unrelated process.
pub fn lineage(procs: &[Proc]) -> Vec<(u32, String)> {
    let by_pid: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();
    let mut cur = std::process::id();
    let mut out = Vec::new();
    let Some(me) = by_pid.get(&cur) else {
        return out;
    };
    out.push((cur, me.exe.clone()));
    let mut cur_created = created(cur);
    for _ in 0..64 {
        let Some(ppid) = by_pid.get(&cur).map(|p| p.ppid) else {
            break;
        };
        if ppid == 0 || ppid == cur {
            break;
        }
        let Some(parent) = by_pid.get(&ppid) else {
            break;
        };
        let parent_created = created(ppid);
        if let (Some(p), Some(c)) = (parent_created, cur_created)
            && p > c
        {
            break;
        }
        out.push((ppid, parent.exe.clone()));
        cur = ppid;
        cur_created = parent_created;
    }
    out
}

/// Shells and wrappers that stand between an agent and the hook: the fallback looks past them.
const PASS_THROUGH: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "fish",
    "pwsh",
    "powershell",
    "cmd",
    "conhost",
    "openconsole",
    "env",
    "timeout",
    "ask-reason",
];

/// The processes that are no agent: the desktop and the system.
const ROOTS: &[&str] = &[
    "explorer",
    "services",
    "svchost",
    "wininit",
    "winlogon",
    "windowsterminal",
    "wsl",
    "wslhost",
    "wslservice",
    "runner.worker",
    "runner.listener",
];

/// The nearest of `chain` whose name is one of `names` (without `.exe`, any case); when none is, and `fallback`, the
/// nearest that is not a shell or a wrapper (and not the desktop or the system).
pub fn pick(chain: &[(u32, String)], names: &[&str], fallback: bool) -> Option<(u32, String)> {
    let name = |s: &str| ask_reason_core::shell::program_name(s);
    if let Some(p) = chain
        .iter()
        .find(|(_, n)| names.contains(&name(n).as_str()))
    {
        return Some(p.clone());
    }
    if !fallback {
        return None;
    }
    chain
        .iter()
        .find(|(_, n)| !PASS_THROUGH.contains(&name(n).as_str()))
        .filter(|(_, n)| !ROOTS.contains(&name(n).as_str()))
        .cloned()
}
