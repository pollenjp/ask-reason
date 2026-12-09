//! The watcher of a window opened from WSL: Windows cannot see a Linux process, so a small process of ours waits for
//! the caller (the agent, or `ask-reason run`) to end and then closes the window. It runs on its own (its own session,
//! no standard streams, no inherited descriptors), so that nothing waits for it, and it ends when the window's time is
//! up at the latest.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use ask_reason_core::app::Proc;

use crate::procfs;

/// The hidden command of the watcher.
pub const COMMAND: &str = "__watch";

/// Starts the watcher of the window `id`: it closes the window when `watch` ends, before `deadline` (UNIX seconds).
pub fn start(id: &str, watch: &Proc, deadline: i64) {
    let Ok(me) = std::env::current_exe() else {
        return;
    };
    let mut cmd = Command::new(me);
    cmd.args([
        COMMAND,
        &watch.pid.to_string(),
        &watch.started.to_string(),
        id,
        &deadline.to_string(),
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    // not the caller's directory, which it would keep busy for minutes
    .current_dir("/");
    // SAFETY: between fork and exec only async-signal-safe calls: setsid and the close_range system call (an error of
    // either is ignored: an older kernel without close_range, or a process that already leads its session).
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32);
            Ok(())
        });
    }
    let _ = cmd.spawn();
}

/// Runs the watcher: `args` after `__watch` (pid, start time, id, deadline). `close` closes the window.
pub fn run(args: &[String], close: &dyn Fn(&str), now: &dyn Fn() -> i64) -> i32 {
    let [pid, started, id, deadline] = args else {
        return 2;
    };
    let (Ok(pid), Ok(started), Ok(deadline)) = (
        pid.parse::<u32>(),
        started.parse::<u64>(),
        deadline.parse::<i64>(),
    ) else {
        return 2;
    };
    if !ask_reason_core::request::valid_id(id) {
        return 2;
    }
    let root = Path::new("/proc");
    while now() < deadline {
        if !procfs::alive(root, pid, started) {
            close(id);
            return 0;
        }
        thread::sleep(Duration::from_secs(1));
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn closes_when_the_process_is_gone_and_gives_up_at_the_deadline() {
        let closed = RefCell::new(Vec::new());
        let close = |id: &str| closed.borrow_mut().push(id.to_owned());
        let args = |pid: u32, started: u64, deadline: i64| {
            vec![
                pid.to_string(),
                started.to_string(),
                "w1".to_owned(),
                deadline.to_string(),
            ]
        };
        // a pid that does not exist (beyond pid_max)
        assert_eq!(run(&args(u32::MAX - 1, 0, i64::MAX), &close, &|| 0), 0);
        assert_eq!(closed.borrow().as_slice(), ["w1"]);
        // this process, alive: the deadline ends the watch without closing
        let me = std::process::id();
        let t = std::cell::Cell::new(0);
        let now = || {
            t.set(t.get() + 1);
            t.get()
        };
        assert_eq!(run(&args(me, 0, 2), &close, &now), 0);
        assert_eq!(closed.borrow().len(), 1);
        assert_eq!(run(&["x".to_owned()], &close, &|| 0), 2);
        assert_eq!(
            run(
                &args(1, 0, 0)
                    .into_iter()
                    .map(|a| if a == "w1" { "../x".to_owned() } else { a })
                    .collect::<Vec<_>>(),
                &close,
                &|| 0
            ),
            2
        );
    }
}
