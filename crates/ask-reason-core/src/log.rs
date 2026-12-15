//! The log: JSON Lines in the state directory (`log.jsonl`, renamed to `log.1.jsonl` at 1 MiB). A call writes `start`
//! when its window opens (or when the hook denies it, or no window can open, or it takes over the window of the call it
//! retries), `answer` when the person chose Continue, and `end` when it is over (the command ended, or the person chose
//! Stop, or nobody answered).
//!
//! Appending, the lock and the ids are adapted from op-reason (crates/op-reason-core/src/log.rs).

use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::request::{Agent, Both, Display, Kind, ReasonSource, Request, Trigger};
use crate::time::Now;

/// The log is renamed to `log.1.jsonl` when it reaches this size.
pub const LOG_MAX: u64 = 1_048_576;
/// Seconds to wait for `log.lock` before writing anyway.
pub const LOG_LOCK_WAIT: Duration = Duration::from_secs(5);
/// The version of the records' shape.
pub const VERSION: u32 = 1;

/// How a call's `start` came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Started {
    /// A window opened.
    Shown,
    /// A toast came.
    Toast,
    /// No window could open (`why`); the call went on, or was denied when it had to wait.
    NoWindow,
    /// The hook denied the command: it gave no reason.
    Denied,
    /// The hook took over the window of a call that the person continued, for a retry of its command with only
    /// `OPREASON_` variables set in front (`why`: that call's id).
    Retry,
}

/// How a call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Ended {
    /// The command ended (or the window was closed by `close`).
    Closed,
    /// The person chose Stop (or closed the window that waited).
    Stopped,
    /// Nobody answered in time.
    Timeout,
}

/// A `start` record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Start {
    pub v: u32,
    pub event: String,
    pub id: String,
    pub time: String,
    pub epoch: i64,
    pub trigger: Trigger,
    pub agent: Agent,
    pub pid: Option<u32>,
    pub session: Option<String>,
    pub terminal: Option<String>,
    pub cwd: String,
    pub repo: Option<String>,
    pub branch: Option<String>,
    pub distro: Option<String>,
    pub rule: Option<String>,
    pub kind: Kind,
    pub display: Display,
    pub wait: bool,
    pub reason: Option<String>,
    pub reason_source: Option<ReasonSource>,
    pub ask: Both,
    pub command: String,
    pub result: Started,
    /// Why no window opened, or why the hook denied the command, or the call whose window a retry took over.
    pub why: Option<String>,
}

impl Start {
    /// The record of `req`, its command `command` as recorded (masked).
    pub fn of(req: &Request, command: &str, result: Started, why: Option<&str>) -> Start {
        Start {
            v: VERSION,
            event: "start".to_owned(),
            id: req.id.clone(),
            time: crate::time::at(req.epoch).iso,
            epoch: req.epoch,
            trigger: req.trigger,
            agent: req.caller.agent,
            pid: req.caller.pid,
            session: req.caller.session.clone(),
            terminal: req.caller.terminal.clone(),
            cwd: req.place.cwd.clone(),
            repo: req.place.repo.clone(),
            branch: req.place.branch.clone(),
            distro: req.place.distro.clone(),
            rule: req.rule.clone(),
            kind: req.kind,
            display: req.display,
            wait: req.wait,
            reason: req.reason.clone(),
            reason_source: req.reason_source,
            ask: req.ask.clone(),
            command: crate::text::clip(command, crate::text::LOG_COMMAND_MAX, "…"),
            result,
            why: why.map(str::to_owned),
        }
    }
}

/// An `answer` record: the person chose Continue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub v: u32,
    pub event: String,
    pub id: String,
    pub time: String,
    pub epoch: i64,
    pub result: String,
    pub seconds: i64,
}

impl Answer {
    pub fn continued(id: &str, now: &Now, started: i64) -> Answer {
        Answer {
            v: VERSION,
            event: "answer".to_owned(),
            id: id.to_owned(),
            time: now.iso.clone(),
            epoch: now.epoch,
            result: "continued".to_owned(),
            seconds: (now.epoch - started).max(0),
        }
    }
}

/// An `end` record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct End {
    pub v: u32,
    pub event: String,
    pub id: String,
    pub time: String,
    pub epoch: i64,
    pub result: Ended,
    pub seconds: i64,
    /// `run`: the command's exit code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit: Option<i32>,
}

impl End {
    pub fn of(id: &str, now: &Now, started: i64, result: Ended, exit: Option<i32>) -> End {
        End {
            v: VERSION,
            event: "end".to_owned(),
            id: id.to_owned(),
            time: now.iso.clone(),
            epoch: now.epoch,
            result,
            seconds: (now.epoch - started).max(0),
            exit,
        }
    }
}

/// Serializes a record as one line. The characters that a terminal or an editor would not show as themselves are
/// written as `\uXXXX` ([`crate::invisible::json`]).
pub fn line<T: Serialize>(record: &T) -> String {
    crate::invisible::json(&serde_json::to_string(record).expect("records serialize"))
}

/// The state directory: `%LOCALAPPDATA%\ask-reason` (Windows) or `${XDG_STATE_HOME:-~/.local/state}/ask-reason`.
pub fn state_dir(windows: bool, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty());
    if windows {
        return set("LOCALAPPDATA").map(|d| PathBuf::from(d).join("ask-reason"));
    }
    let base = set("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|h| PathBuf::from(h).join(".local").join("state")))?;
    Some(base.join("ask-reason"))
}

/// A call id: `YYYYmmddTHHMMSS-<pid>-<random>`.
pub fn new_id(now: &Now) -> String {
    format!(
        "{}-{}-{}",
        now.id_stamp,
        std::process::id(),
        random_u64() % 32768
    )
}

/// A random number from the standard library's per-process random hash keys (no dependency needed).
pub fn random_u64() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut h = RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.finish()
}

/// Creates the state directory (mode 0700 on Unix).
pub fn ensure_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
        let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
    }
}

/// Opens a file for appending, creating it with mode 0600 on Unix.
pub fn open_append(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

/// Opens (creating, never truncating) a file used only for locking, with read and write access (mode 0600 on Unix).
/// Windows refuses `LockFileEx` on a handle opened for appending only.
pub fn open_lock_file(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

/// Takes an exclusive lock on `file`, waiting up to `wait`. Returns whether the lock was taken.
pub fn lock_with_timeout(file: &File, wait: Duration) -> bool {
    let deadline = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => return true,
            Err(fs::TryLockError::WouldBlock) => {}
            Err(fs::TryLockError::Error(_)) => return false,
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Appends one line to `<state>/log.jsonl`, rotating to `log.1.jsonl` at [`LOG_MAX`]. Appending and rotating take
/// `<state>/log.lock` (waiting up to [`LOG_LOCK_WAIT`], then writing anyway). Errors are ignored: the log must never
/// stop a call.
pub fn append(state_dir: &Path, record_line: &str) {
    if ensure_dir(state_dir).is_err() {
        return;
    }
    let lock = open_lock_file(&state_dir.join("log.lock")).ok();
    let locked = lock
        .as_ref()
        .is_some_and(|f| lock_with_timeout(f, LOG_LOCK_WAIT));
    let log = state_dir.join("log.jsonl");
    if fs::metadata(&log).is_ok_and(|m| m.len() >= LOG_MAX) {
        let _ = fs::rename(&log, state_dir.join("log.1.jsonl"));
    }
    if let Ok(mut f) = open_append(&log) {
        let mut data = record_line.as_bytes().to_vec();
        data.push(b'\n');
        let _ = f.write_all(&data);
    }
    if let (true, Some(f)) = (locked, lock) {
        let _ = f.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::{Caller, Place, VERSION as REQ};

    fn req() -> Request {
        Request {
            v: REQ,
            id: "i1".into(),
            trigger: Trigger::Hook,
            lang: "en".into(),
            time: "09:00:00".into(),
            epoch: 1_800_000_000,
            kind: Kind::Login,
            display: Display::Window,
            wait: false,
            timeout: 60,
            expire: 600,
            rule: Some("gh-auth-login".into()),
            ask: Both::same("Sign in"),
            where_: Both::default(),
            reason: Some("push the fix\u{202E}".into()),
            reason_source: Some(ReasonSource::Command),
            caller: Caller {
                agent: Agent::Codex,
                pid: Some(7),
                session: None,
                terminal: Some("t7w".into()),
            },
            place: Place {
                cwd: "~/w".into(),
                repo: Some("o/r".into()),
                branch: None,
                distro: Some("Ubuntu".into()),
            },
            command: "gh auth login".into(),
            command_chars: 13,
            sound: None,
            test_window: false,
            lang_from_env: false,
            win_notify: None,
        }
    }

    #[test]
    fn records_have_their_shape() {
        let s = line(&Start::of(
            &req(),
            "gh auth login --token ***",
            Started::Shown,
            None,
        ));
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(v["event"], "start");
        assert_eq!(v["trigger"], "hook");
        assert_eq!(v["agent"], "codex");
        assert_eq!(v["reason_source"], "command");
        assert_eq!(v["result"], "shown");
        assert_eq!(v["terminal"], "t7w");
        assert_eq!(v["command"], "gh auth login --token ***");
        assert!(
            s.contains("push the fix\\u202e"),
            "an invisible character as an escape: {s}"
        );
        let now = crate::time::at(1_800_000_012);
        let e: serde_json::Value = serde_json::from_str(&line(&End::of(
            "i1",
            &now,
            1_800_000_000,
            Ended::Timeout,
            None,
        )))
        .unwrap();
        assert_eq!(e["result"], "timeout");
        assert_eq!(e["seconds"], 12);
        assert!(e.get("exit").is_none());
        let a: serde_json::Value =
            serde_json::from_str(&line(&Answer::continued("i1", &now, 1_800_000_010))).unwrap();
        assert_eq!(
            (a["event"].as_str(), a["seconds"].as_i64()),
            (Some("answer"), Some(2))
        );
    }

    #[test]
    fn appending_rotates_at_the_limit() {
        let dir = std::env::temp_dir().join(format!("ask-reason-log-{}", random_u64()));
        append(&dir, "{\"a\":1}");
        append(&dir, "{\"a\":2}");
        let log = dir.join("log.jsonl");
        assert_eq!(fs::read_to_string(&log).unwrap(), "{\"a\":1}\n{\"a\":2}\n");
        fs::write(&log, vec![b'x'; LOG_MAX as usize]).unwrap();
        append(&dir, "{\"a\":3}");
        assert_eq!(fs::read_to_string(&log).unwrap(), "{\"a\":3}\n");
        assert_eq!(
            fs::metadata(dir.join("log.1.jsonl")).unwrap().len(),
            LOG_MAX
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn where_the_state_is() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert_eq!(
            state_dir(false, &env(&[("XDG_STATE_HOME", "/s"), ("HOME", "/h")])),
            Some(PathBuf::from("/s/ask-reason"))
        );
        assert_eq!(
            state_dir(false, &env(&[("HOME", "/h")])),
            Some(PathBuf::from("/h/.local/state/ask-reason"))
        );
        assert_eq!(
            state_dir(true, &env(&[("LOCALAPPDATA", "L")])),
            Some(PathBuf::from("L").join("ask-reason"))
        );
        assert_eq!(state_dir(true, &env(&[("HOME", "/h")])), None);
    }

    #[test]
    fn ids() {
        let id = new_id(&crate::time::at(1_800_000_000));
        assert!(crate::request::valid_id(&id), "{id}");
    }
}
