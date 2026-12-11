//! `ask-reason run`'s command on Windows: found in `PATH` with the extensions of `PATHEXT` (the standard library only
//! tries `.exe`), started with this process's standard streams. While it runs, Ctrl+C and Ctrl+Break reach it (it
//! shares the console) and this process lets them pass, so that it lives on to close the window and write the end.

use std::path::{Path, PathBuf};
use std::process::Command;

use ask_reason_core::app::Ran;
use windows::Win32::Foundation::{FALSE, TRUE};
use windows::Win32::System::Console::{CTRL_BREAK_EVENT, CTRL_C_EVENT, SetConsoleCtrlHandler};
use windows::core::BOOL;

/// Lets Ctrl+C and Ctrl+Break pass this process by (a handler routine is not inherited, unlike ignoring them).
unsafe extern "system" fn let_pass(ctrl: u32) -> BOOL {
    if ctrl == CTRL_C_EVENT || ctrl == CTRL_BREAK_EVENT {
        TRUE
    } else {
        FALSE
    }
}

/// The extensions that `PATHEXT` names (`.COM;.EXE;.BAT;.CMD` when it is not set), in lowercase.
fn extensions(pathext: Option<&str>) -> Vec<String> {
    pathext
        .unwrap_or(".COM;.EXE;.BAT;.CMD")
        .split(';')
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| e.starts_with('.') && e.len() > 1)
        .collect()
}

/// The file that `program` names: a path as it is (with an extension of `PATHEXT` added when it has none), a bare name
/// looked up in the directories of `PATH` with each extension.
pub fn find(program: &str, path: Option<&str>, pathext: Option<&str>) -> Option<PathBuf> {
    let exts = extensions(pathext);
    let candidates = |base: &Path| -> Vec<PathBuf> {
        let mut out = Vec::new();
        let has_ext = base
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| exts.contains(&format!(".{}", e.to_ascii_lowercase())));
        if has_ext {
            out.push(base.to_path_buf());
        } else {
            for e in &exts {
                let mut s = base.as_os_str().to_owned();
                s.push(e);
                out.push(PathBuf::from(s));
            }
        }
        out
    };
    if program.contains(['/', '\\', ':']) {
        return candidates(Path::new(program))
            .into_iter()
            .find(|p| p.is_file());
    }
    // not the current directory (as the standard library and PowerShell): a program of the same name there must not run
    let dirs: Vec<PathBuf> = path
        .map(|p| std::env::split_paths(p).collect())
        .unwrap_or_default();
    dirs.iter()
        .flat_map(|d| candidates(&d.join(program)))
        .find(|p| p.is_file())
}

/// Runs `argv` and waits for it: its exit code.
pub fn run(argv: &[String]) -> Ran {
    let Some((program, args)) = argv.split_first() else {
        return Ran::NotFound;
    };
    let path = std::env::var("PATH").ok();
    let pathext = std::env::var("PATHEXT").ok();
    let Some(file) = find(program, path.as_deref(), pathext.as_deref()) else {
        return Ran::NotFound;
    };
    // SAFETY: a handler routine that only compares its argument; removed below.
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(let_pass), true);
    }
    let status = Command::new(&file).args(args).status();
    // SAFETY: as above.
    unsafe {
        let _ = SetConsoleCtrlHandler(Some(let_pass), false);
    }
    match status {
        Ok(s) => Ran::Exit(s.code().unwrap_or(1)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ran::NotFound,
        Err(e) => Ran::Failed(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_by_path_and_pathext() {
        let dir = std::env::temp_dir().join(format!("ask-reason-find-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("tool.cmd"), "@echo off\r\n").unwrap();
        std::fs::write(dir.join("other.exe"), "").unwrap();
        let path = dir.display().to_string();
        assert_eq!(
            find("tool", Some(&path), Some(".EXE;.CMD")),
            Some(dir.join("tool.cmd"))
        );
        assert_eq!(
            find("other", Some(&path), None),
            Some(dir.join("other.exe"))
        );
        assert_eq!(find("tool", Some(&path), Some(".EXE")), None);
        let full = dir.join("tool.cmd").display().to_string();
        assert_eq!(find(&full, None, None), Some(dir.join("tool.cmd")));
        assert_eq!(find("no-such-tool-x", Some(&path), None), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn exit_codes() {
        let v = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(run(&v(&["cmd", "/d", "/c", "exit 7"])), Ran::Exit(7));
        assert_eq!(run(&v(&["no-such-tool-for-ask-reason"])), Ran::NotFound);
    }
}
