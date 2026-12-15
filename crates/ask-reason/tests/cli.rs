//! The Linux executable as a black box: on WSL with a fake `ask-reason.exe` (a shell script that records what it was
//! given and answers as told), and on Linux without WSL.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const FAKE_EXE: &str = r#"#!/bin/sh
{
  printf 'args: %s\n' "$*"
  printf 'wslenv: %s\n' "$WSLENV"
  printf 'payload: %s\n' "$ASK_REASON_PAYLOAD"
} >>"$FAKE_LOG"
if [ "$1" = show ]; then
  id=$(printf '%s' "$ASK_REASON_PAYLOAD" | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
  echo "$id"
  case "$ASK_REASON_PAYLOAD" in
    *'"wait":true'*)
      answer=${FAKE_ANSWER:-continue}
      echo "$answer"
      [ "$answer" = continue ] || exit 3
      ;;
  esac
fi
if [ "$1" = sound ]; then
  printf 'win-sound:%s\n' "$*"
fi
if [ "$1" = color ]; then
  printf 'win-color:%s\n' "$*"
fi
if [ "$1" = settings ]; then
  printf 'win-settings:%s\n' "$*"
fi
exit 0
"#;

struct Box {
    dir: PathBuf,
}

impl Box {
    fn new(name: &str) -> Box {
        let dir = std::env::temp_dir().join(format!(
            "ask-reason-cli-{name}-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let exe = dir.join("bin").join("ask-reason.exe");
        std::fs::write(&exe, FAKE_EXE).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        Box { dir }
    }

    fn command(&self, wsl: bool, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_ask-reason"));
        c.args(args)
            .env_clear()
            .env(
                "PATH",
                std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_owned()),
            )
            .env("HOME", &self.dir)
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .env("XDG_CONFIG_HOME", self.dir.join("config"))
            .env("FAKE_LOG", self.dir.join("fake.log"))
            .current_dir(&self.dir);
        if wsl {
            c.env("WSL_DISTRO_NAME", "Test").env(
                "ASK_REASON_EXE",
                self.dir.join("bin").join("ask-reason.exe"),
            );
        }
        c
    }

    fn run(&self, wsl: bool, args: &[&str], stdin: &str, envs: &[(&str, &str)]) -> Output {
        let mut c = self.command(wsl, args);
        for (k, v) in envs {
            c.env(k, v);
        }
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c.spawn().unwrap();
        {
            use std::io::Write;
            let mut i = child.stdin.take().unwrap();
            i.write_all(stdin.as_bytes()).unwrap();
        }
        child.wait_with_output().unwrap()
    }

    fn fake_log(&self) -> String {
        std::fs::read_to_string(self.dir.join("fake.log")).unwrap_or_default()
    }

    fn records(&self) -> Vec<serde_json::Value> {
        std::fs::read_to_string(self.dir.join("state/ask-reason/log.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// Waits until the fake exe was called `n` times (the watcher calls it from the background).
    fn wait_calls(&self, n: usize) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(10) {
            if self.fake_log().matches("args: ").count() >= n {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    }
}

impl Drop for Box {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

fn on_wsl() -> bool {
    Path::new("/proc/sys/fs/binfmt_misc/WSLInterop").exists()
        || Path::new("/proc/sys/fs/binfmt_misc/WSLInterop-late").exists()
}

#[test]
fn run_on_wsl_opens_the_window_through_the_exe_and_closes_it() {
    let b = Box::new("run");
    let o = b.run(
        true,
        &["run", "--reason", "sign in", "--", "sh", "-c", "exit 4"],
        "",
        &[],
    );
    assert_eq!(o.status.code(), Some(4), "{}", text(&o.stderr));
    let log = b.fake_log();
    assert!(log.contains("args: show --payload-env"), "{log}");
    assert!(log.contains("wslenv: ASK_REASON_PAYLOAD/u"), "{log}");
    assert!(log.contains(r#""distro":"Test""#), "{log}");
    assert!(log.contains(r#""trigger":"run""#), "{log}");
    assert!(log.contains("args: close --id "), "{log}");
    let recs = b.records();
    assert_eq!(recs.len(), 2);
    assert_eq!(recs[0]["result"], "shown");
    assert_eq!(recs[0]["distro"], "Test");
    assert_eq!(recs[1]["exit"], 4);
    // the watcher of run's window closes it again once run is gone
    assert!(b.wait_calls(3), "{}", b.fake_log());
}

#[test]
fn show_on_wsl_waits_for_the_answer() {
    let b = Box::new("show");
    let o = b.run(
        true,
        &["show", "--wait", "--reason", "r"],
        "",
        &[("FAKE_ANSWER", "stop")],
    );
    assert_eq!(o.status.code(), Some(3));
    let out = text(&o.stdout);
    assert!(out.ends_with("\nstop\n"), "{out}");
    assert_eq!(b.records()[1]["result"], "stopped");
    let o = b.run(
        true,
        &["show", "--wait", "--reason", "r"],
        "",
        &[("FAKE_ANSWER", "timeout")],
    );
    assert_eq!(o.status.code(), Some(3));
    assert!(text(&o.stdout).ends_with("\ntimeout\n"));
    let o = b.run(true, &["show", "--wait", "--reason", "r"], "", &[]);
    assert_eq!(o.status.code(), Some(0));
    assert!(text(&o.stdout).ends_with("\ncontinue\n"));
}

#[test]
fn the_hook_on_wsl() {
    let b = Box::new("hook");
    let pre = serde_json::json!({
        "session_id": "s",
        "hook_event_name": "PreToolUse",
        "permission_mode": "default",
        "tool_name": "Bash",
        "tool_input": { "command": "gh auth login", "description": "Sign in to push" },
        "tool_use_id": "toolu_1",
    })
    .to_string();
    let o = b.run(true, &["hook", "claude"], &pre, &[]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(text(&o.stdout), "");
    assert!(b.fake_log().contains(r#""reason":"Sign in to push""#));
    let post = pre.replace("PreToolUse", "PostToolUse");
    let o = b.run(true, &["hook", "claude"], &post, &[]);
    assert_eq!(o.status.code(), Some(0));
    assert!(
        b.fake_log().contains("args: close --id h"),
        "{}",
        b.fake_log()
    );
    // Windows' sudo from WSL waits; without ask-reason.exe the hook denies it
    let sudo = pre.replace("gh auth login", "sudo.exe net stop spooler");
    let o = b.run(
        true,
        &["hook", "claude"],
        &sudo,
        &[("ASK_REASON_EXE", "/nonexistent/ask-reason.exe")],
    );
    assert_eq!(o.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_str(text(&o.stdout).trim()).unwrap();
    let why = v["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap();
    assert!(why.contains("ask-reason.exe was not found"), "{why}");
}

#[test]
fn wsl_without_the_exe() {
    let b = Box::new("noexe");
    let missing = [("ASK_REASON_EXE", "/nonexistent/ask-reason.exe")];
    let o = b.run(true, &["show", "--reason", "r"], "", &missing);
    assert_eq!(o.status.code(), Some(127));
    assert!(text(&o.stderr).contains("ask-reason.exe was not found"));
    let o = b.run(true, &["run", "--wait", "--", "true"], "", &missing);
    assert_eq!(o.status.code(), Some(127));
    let o = b.run(true, &["run", "--", "sh", "-c", "exit 5"], "", &missing);
    assert_eq!(o.status.code(), Some(5), "without waiting it runs");
}

#[test]
fn linux_without_wsl_records_only() {
    if on_wsl() {
        return;
    }
    let b = Box::new("linux");
    let o = b.run(
        false,
        &["run", "--reason", "r", "--", "sh", "-c", "exit 6"],
        "",
        &[],
    );
    assert_eq!(o.status.code(), Some(6));
    assert_eq!(b.fake_log(), "");
    let recs = b.records();
    assert_eq!(recs[0]["result"], "no-window");
    assert_eq!(recs[1]["exit"], 6);
    let o = b.run(false, &["show", "--reason", "r"], "", &[]);
    assert_eq!(o.status.code(), Some(0));
    let o = b.run(
        false,
        &["run", "--", "no-such-command-for-ask-reason"],
        "",
        &[],
    );
    assert_eq!(o.status.code(), Some(127));
    let o = b.run(false, &["log"], "", &[]);
    assert_eq!(o.status.code(), Some(0));
    assert!(text(&o.stdout).contains("no window"), "{}", text(&o.stdout));
}

#[test]
fn version_and_help() {
    let b = Box::new("version");
    let o = b.run(false, &["--version"], "", &[]);
    assert_eq!(
        text(&o.stdout),
        format!("ask-reason {}\n", env!("CARGO_PKG_VERSION"))
    );
    let o = b.run(false, &[], "", &[]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn sound_on_wsl_delegates_to_exe_and_list_runs_locally() {
    let b = Box::new("sound");
    // `sound list` runs locally without calling ask-reason.exe
    let o = b.run(true, &["sound", "list"], "", &[]);
    assert_eq!(o.status.code(), Some(0));
    assert!(text(&o.stdout).contains("crystal-ask  (default)"));
    assert_eq!(b.fake_log(), "");

    // `sound set` / `sound get` / `sound test` delegate to ask-reason.exe
    let o = b.run(
        true,
        &["sound", "set", "marimba-ask"],
        "",
        &[("ASK_REASON_SOUND", "synth-ask")],
    );
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(text(&o.stdout), "win-sound:sound set marimba-ask\n");
    let log = b.fake_log();
    assert!(log.contains("args: sound set marimba-ask"), "{log}");
    assert!(log.contains("wslenv: ASK_REASON_SOUND/u"), "{log}");

    // `show` on WSL forwards ASK_REASON_SOUND inside the JSON payload
    let o = b.run(
        true,
        &["show", "--reason", "r"],
        "",
        &[("ASK_REASON_SOUND", "minimal-op")],
    );
    assert_eq!(o.status.code(), Some(0));
    assert!(
        b.fake_log().contains(r#""sound":"minimal-op""#),
        "{}",
        b.fake_log()
    );

    // Missing ask-reason.exe on WSL exits 127
    let o = b.run(
        true,
        &["sound", "get"],
        "",
        &[("ASK_REASON_EXE", "/nonexistent/ask-reason.exe")],
    );
    assert_eq!(o.status.code(), Some(127));
    assert!(text(&o.stderr).contains("ask-reason.exe was not found"));
}

#[test]
fn color_and_test_window_on_wsl_delegate_to_exe() {
    let b = Box::new("color");
    // `color list` runs locally without calling ask-reason.exe
    let o = b.run(true, &["color", "list"], "", &[]);
    assert_eq!(o.status.code(), Some(0));
    let out = text(&o.stdout);
    assert!(out.contains("amber") && out.contains("header_bg"), "{out}");
    assert_eq!(b.fake_log(), "");

    // `color set` / `color get` / `color reset` / `color preview` delegate to ask-reason.exe
    let o = b.run(
        true,
        &["color", "set", "normal", "preset", "teal"],
        "",
        &[("ASK_REASON_TEST_WINDOW", "1")],
    );
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(text(&o.stdout), "win-color:color set normal preset teal\n");
    let log = b.fake_log();
    assert!(log.contains("args: color set normal preset teal"), "{log}");
    assert!(log.contains("wslenv: ASK_REASON_TEST_WINDOW/u"), "{log}");

    // `show` on WSL forwards ASK_REASON_TEST_WINDOW in both the payload and WSLENV
    let o = b.run(
        true,
        &["show", "--reason", "r"],
        "",
        &[("ASK_REASON_TEST_WINDOW", "1")],
    );
    assert_eq!(o.status.code(), Some(0));
    let log = b.fake_log();
    assert!(log.contains(r#""test_window":true"#), "{log}");
    assert!(
        log.contains("ASK_REASON_PAYLOAD/u:ASK_REASON_TEST_WINDOW/u"),
        "{log}"
    );

    // Missing ask-reason.exe on WSL exits 127
    let o = b.run(
        true,
        &["color", "get"],
        "",
        &[("ASK_REASON_EXE", "/nonexistent/ask-reason.exe")],
    );
    assert_eq!(o.status.code(), Some(127));
    assert!(text(&o.stderr).contains("ask-reason.exe was not found"));
}

#[test]
fn settings_and_win_notify_on_wsl_delegate_to_exe() {
    let b = Box::new("settings");
    // `settings --help` runs locally without calling ask-reason.exe
    let o = b.run(true, &["settings", "--help"], "", &[]);
    assert_eq!(o.status.code(), Some(0));
    assert!(text(&o.stdout).contains("ask-reason settings"));
    assert_eq!(b.fake_log(), "");

    // `settings` and `settings get` delegate to ask-reason.exe
    let o = b.run(
        true,
        &["settings"],
        "",
        &[("ASK_REASON_WIN_NOTIFY", "off"), ("ASK_REASON_LANG", "ja")],
    );
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(text(&o.stdout), "win-settings:settings\n");
    let log = b.fake_log();
    assert!(log.contains("args: settings\n"), "{log}");
    assert!(log.contains("ASK_REASON_WIN_NOTIFY/u"), "{log}");
    assert!(log.contains("ASK_REASON_LANG/u"), "{log}");

    // `show` forwards ASK_REASON_WIN_NOTIFY via WSLENV
    let o = b.run(
        true,
        &["show", "--reason", "r"],
        "",
        &[("ASK_REASON_WIN_NOTIFY", "off")],
    );
    assert_eq!(o.status.code(), Some(0));
    assert!(b.fake_log().contains("ASK_REASON_WIN_NOTIFY/u"));

    // Missing ask-reason.exe on WSL exits 127
    let o = b.run(
        true,
        &["settings"],
        "",
        &[("ASK_REASON_EXE", "/nonexistent/ask-reason.exe")],
    );
    assert_eq!(o.status.code(), Some(127));
    assert!(text(&o.stderr).contains("ask-reason.exe was not found"));
}
