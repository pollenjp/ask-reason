//! WSL: the windows are `ask-reason.exe`'s. The Linux side builds the request and hands it over in
//! `ASK_REASON_PAYLOAD` (passed to Windows through `WSLENV`, as ASCII JSON, so that no argument needs quoting on the
//! way), then reads the window's id and answer from its output.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use ask_reason_core::app::{Asked, ENV_PAYLOAD, NoWindow, Shown};
use ask_reason_core::request::{Display, Request};

/// The variable that names `ask-reason.exe`.
pub const ENV_EXE: &str = "ASK_REASON_EXE";

/// Whether this is WSL, and its distribution: `WSL_DISTRO_NAME`, else the interop entry of binfmt_misc.
pub fn detect(env: &dyn Fn(&str) -> Option<String>) -> Option<Option<String>> {
    if let Some(d) = env("WSL_DISTRO_NAME").filter(|d| !d.is_empty()) {
        return Some(Some(d));
    }
    let interop = ["WSLInterop", "WSLInterop-late"]
        .iter()
        .any(|f| Path::new("/proc/sys/fs/binfmt_misc").join(f).exists());
    interop.then_some(None)
}

fn executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `ask-reason.exe`: the path in `ASK_REASON_EXE` (when a file is there), else the first in `PATH`.
pub fn find_exe(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if let Some(p) = env(ENV_EXE).filter(|p| !p.is_empty()) {
        let p = PathBuf::from(p);
        return executable(&p).then_some(p);
    }
    let path = env("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("ask-reason.exe"))
        .find(|p| executable(p))
}

/// The caller's `WSLENV` with `item` added.
fn wslenv_plus(current: Option<String>, item: &str) -> String {
    let current = current.unwrap_or_default();
    let mut value = current.strip_suffix(':').unwrap_or(&current).to_owned();
    if !value.is_empty() {
        value.push(':');
    }
    value.push_str(item);
    value
}

/// How `ask-reason.exe show --payload-env` ended: its exit code (`None`: killed after the time ran out, or not started),
/// its output and its error output.
struct Output {
    code: Option<i32>,
    out: String,
    err: String,
}

fn run_exe(
    exe: &Path,
    args: &[&str],
    payload: Option<&str>,
    wslenv: &[&str],
    limit: Duration,
) -> Result<Output, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut env_list = std::env::var("WSLENV").ok();
    if let Some(json) = payload {
        cmd.env(ENV_PAYLOAD, json);
        env_list = Some(wslenv_plus(env_list, &format!("{ENV_PAYLOAD}/u")));
    }
    for item in wslenv {
        env_list = Some(wslenv_plus(env_list, item));
    }
    if (payload.is_some() || !wslenv.is_empty())
        && let Some(val) = env_list
    {
        cmd.env("WSLENV", val);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", exe.display()))?;
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let reader = thread::spawn(move || {
        let mut s = String::new();
        if let Some(o) = stdout.as_mut() {
            let _ = o.read_to_string(&mut s);
        }
        s
    });
    let reader_err = thread::spawn(move || {
        let mut s = String::new();
        if let Some(e) = stderr.as_mut() {
            let _ = e.read_to_string(&mut s);
        }
        s
    });
    let deadline = Instant::now() + limit;
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {}
            Err(_) => break None,
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        thread::sleep(Duration::from_millis(20));
    };
    Ok(Output {
        code,
        out: reader.join().unwrap_or_default(),
        err: reader_err.join().unwrap_or_default(),
    })
}

/// What went wrong, from the exe's error output.
fn failure(o: &Output) -> String {
    let err = o.err.trim();
    match (o.code, err.is_empty()) {
        (None, _) => "ask-reason.exe did not answer in time".to_owned(),
        (Some(c), true) => format!("ask-reason.exe exited with {c}"),
        (Some(_), false) => err.lines().last().unwrap_or(err).to_owned(),
    }
}

/// Opens the window of `req` (which does not wait) through `exe`.
pub fn show(exe: &Path, req: &Request) -> Shown {
    let json = req.to_json();
    let mut wslenv: Vec<&str> = Vec::new();
    if std::env::var(ask_reason_core::color::ENV_TEST_WINDOW)
        .ok()
        .is_some_and(|v| !v.is_empty())
    {
        wslenv.push("ASK_REASON_TEST_WINDOW/u");
    }
    if std::env::var(ask_reason_core::settings::ENV_WIN_NOTIFY)
        .ok()
        .is_some_and(|v| !v.is_empty())
    {
        wslenv.push("ASK_REASON_WIN_NOTIFY/u");
    }
    match run_exe(
        exe,
        &["show", "--payload-env"],
        Some(&json),
        &wslenv,
        Duration::from_secs(30),
    ) {
        Err(e) => Shown::No(NoWindow::Failed(e)),
        Ok(o) if o.code == Some(0) => {
            if req.display == Display::Toast {
                Shown::Toast
            } else {
                Shown::Window
            }
        }
        Ok(o) => Shown::No(NoWindow::Failed(failure(&o))),
    }
}

/// Opens the window of `req` (which waits) through `exe` and returns its answer.
pub fn ask(exe: &Path, req: &Request) -> Asked {
    let json = req.to_json();
    let mut wslenv: Vec<&str> = Vec::new();
    if std::env::var(ask_reason_core::color::ENV_TEST_WINDOW)
        .ok()
        .is_some_and(|v| !v.is_empty())
    {
        wslenv.push("ASK_REASON_TEST_WINDOW/u");
    }
    if std::env::var(ask_reason_core::settings::ENV_WIN_NOTIFY)
        .ok()
        .is_some_and(|v| !v.is_empty())
    {
        wslenv.push("ASK_REASON_WIN_NOTIFY/u");
    }
    // past the time to answer, a little: a hook's timeout (90 s in the README) must not run out first
    let limit = Duration::from_secs(req.timeout + 15);
    match run_exe(exe, &["show", "--payload-env"], Some(&json), &wslenv, limit) {
        Err(e) => Asked::No(NoWindow::Failed(e)),
        Ok(o) => {
            let answer = o.out.lines().nth(1).map(str::trim).unwrap_or("");
            match (o.code, answer) {
                (Some(0), "continue") => Asked::Continue,
                (Some(3), "stop") => Asked::Stop,
                (Some(3), "timeout") => Asked::Timeout,
                _ => Asked::No(NoWindow::Failed(failure(&o))),
            }
        }
    }
}

/// Closes the window `id` through `exe`.
pub fn close(exe: &Path, id: &str) {
    let _ = run_exe(
        exe,
        &["close", "--id", id],
        None,
        &[],
        Duration::from_secs(15),
    );
}

/// Delegates `ask-reason sound <args>` to `exe` on Windows, forwarding `ASK_REASON_LANG` and `ASK_REASON_SOUND` when
/// set in WSL.
pub fn sound(exe: &Path, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut argv: Vec<&str> = Vec::with_capacity(1 + args.len());
    argv.push("sound");
    argv.extend(args.iter().map(String::as_str));
    let mut wslenv: Vec<&str> = Vec::new();
    if std::env::var("ASK_REASON_LANG")
        .ok()
        .is_some_and(|v| !v.is_empty())
    {
        wslenv.push("ASK_REASON_LANG/u");
    }
    if std::env::var(ask_reason_core::sound::ENV_SOUND)
        .ok()
        .is_some_and(|v| !v.is_empty())
    {
        wslenv.push("ASK_REASON_SOUND/u");
    }
    match run_exe(exe, &argv, None, &wslenv, Duration::from_secs(30)) {
        Err(e) => {
            let _ = writeln!(err, "{}{e}", ask_reason_core::messages::PREFIX);
            1
        }
        Ok(o) => {
            let _ = out.write_all(o.out.as_bytes());
            let _ = err.write_all(o.err.as_bytes());
            match o.code {
                Some(c) => c,
                None => {
                    let _ = writeln!(err, "{}{}", ask_reason_core::messages::PREFIX, failure(&o));
                    1
                }
            }
        }
    }
}

/// Delegates `ask-reason color <args>` to `exe` on Windows, forwarding `ASK_REASON_LANG` and
/// `ASK_REASON_TEST_WINDOW` when set in WSL.
pub fn color(exe: &Path, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut argv: Vec<&str> = Vec::with_capacity(1 + args.len());
    argv.push("color");
    argv.extend(args.iter().map(String::as_str));
    let mut wslenv: Vec<&str> = Vec::new();
    if std::env::var("ASK_REASON_LANG")
        .ok()
        .is_some_and(|v| !v.is_empty())
    {
        wslenv.push("ASK_REASON_LANG/u");
    }
    if std::env::var(ask_reason_core::color::ENV_TEST_WINDOW)
        .ok()
        .is_some_and(|v| !v.is_empty())
    {
        wslenv.push("ASK_REASON_TEST_WINDOW/u");
    }
    match run_exe(exe, &argv, None, &wslenv, Duration::from_secs(30)) {
        Err(e) => {
            let _ = writeln!(err, "{}{e}", ask_reason_core::messages::PREFIX);
            1
        }
        Ok(o) => {
            let _ = out.write_all(o.out.as_bytes());
            let _ = err.write_all(o.err.as_bytes());
            match o.code {
                Some(c) => c,
                None => {
                    let _ = writeln!(err, "{}{}", ask_reason_core::messages::PREFIX, failure(&o));
                    1
                }
            }
        }
    }
}

/// Delegates `ask-reason settings <args>` to `exe` on Windows, forwarding relevant environment variables when set in
/// WSL.
pub fn settings(exe: &Path, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut argv: Vec<&str> = Vec::with_capacity(1 + args.len());
    argv.push("settings");
    argv.extend(args.iter().map(String::as_str));
    let mut wslenv: Vec<&str> = Vec::new();
    for (var, spec) in [
        ("ASK_REASON_LANG", "ASK_REASON_LANG/u"),
        (ask_reason_core::sound::ENV_SOUND, "ASK_REASON_SOUND/u"),
        (
            ask_reason_core::settings::ENV_WIN_NOTIFY,
            "ASK_REASON_WIN_NOTIFY/u",
        ),
        (
            ask_reason_core::color::ENV_TEST_WINDOW,
            "ASK_REASON_TEST_WINDOW/u",
        ),
    ] {
        if std::env::var(var).ok().is_some_and(|v| !v.is_empty()) {
            wslenv.push(spec);
        }
    }
    match run_exe(exe, &argv, None, &wslenv, Duration::from_secs(30)) {
        Err(e) => {
            let _ = writeln!(err, "{}{e}", ask_reason_core::messages::PREFIX);
            1
        }
        Ok(o) => {
            let _ = out.write_all(o.out.as_bytes());
            let _ = err.write_all(o.err.as_bytes());
            match o.code {
                Some(c) => c,
                None => {
                    let _ = writeln!(err, "{}{}", ask_reason_core::messages::PREFIX, failure(&o));
                    1
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wslenv_gets_the_payload() {
        assert_eq!(wslenv_plus(None, "A/u"), "A/u");
        assert_eq!(wslenv_plus(Some("X:Y/p:".into()), "A/u"), "X:Y/p:A/u");
        assert_eq!(wslenv_plus(Some("X".into()), "A/u"), "X:A/u");
    }

    #[test]
    fn wsl_by_its_distribution() {
        let env = |k: &str| (k == "WSL_DISTRO_NAME").then(|| "Ubuntu".to_owned());
        assert_eq!(detect(&env), Some(Some("Ubuntu".to_owned())));
    }

    #[test]
    fn the_exe_where_the_variable_says_or_in_path() {
        let dir = std::env::temp_dir().join(format!("ask-reason-wsl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("ask-reason.exe");
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("/nonexistent:{}", dir.display());
        let by_path = |k: &str| (k == "PATH").then(|| path.clone());
        assert_eq!(find_exe(&by_path), Some(exe.clone()));
        let named = exe.display().to_string();
        let by_var = |k: &str| (k == ENV_EXE).then(|| named.clone());
        assert_eq!(find_exe(&by_var), Some(exe.clone()));
        let missing = |k: &str| (k == ENV_EXE).then(|| "/nonexistent/ask-reason.exe".to_owned());
        assert_eq!(
            find_exe(&missing),
            None,
            "a wrong path is not looked up in PATH"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
