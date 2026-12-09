//! `ask-reason run`'s command on Linux: started with this process's standard streams. While it runs, a Ctrl+C or a quit
//! from the terminal reaches it (it is in the same process group) and not this process, and a TERM or a HUP sent to this
//! process is passed on to it, so that this process lives on to close the window and write the end.

use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};

use ask_reason_core::app::Ran;

/// The command's process while it runs (0: none).
static CHILD: AtomicI32 = AtomicI32::new(0);

extern "C" fn pass_on(sig: libc::c_int) {
    let pid = CHILD.load(Ordering::SeqCst);
    if pid > 0 {
        // SAFETY: kill is async-signal-safe.
        unsafe {
            libc::kill(pid, sig);
        }
    }
}

/// Sets the handler of `sig` and returns the one before.
fn set(sig: libc::c_int, handler: libc::sighandler_t) -> libc::sighandler_t {
    // SAFETY: signal with a valid signal number and a handler that only calls async-signal-safe functions (or SIG_IGN).
    unsafe { libc::signal(sig, handler) }
}

/// Runs `argv` and waits for it: its exit code, or 128 and the signal that ended it.
pub fn run(argv: &[String]) -> Ran {
    let Some((program, args)) = argv.split_first() else {
        return Ran::NotFound;
    };
    // the command starts with the dispositions of this process as they are (the handlers below come after it started)
    let mut child = match Command::new(program).args(args).spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ran::NotFound,
        Err(e) => return Ran::Failed(e.to_string()),
    };
    CHILD.store(child.id() as i32, Ordering::SeqCst);
    let handler = pass_on as extern "C" fn(libc::c_int) as libc::sighandler_t;
    let int = set(libc::SIGINT, libc::SIG_IGN);
    let quit = set(libc::SIGQUIT, libc::SIG_IGN);
    let term = set(libc::SIGTERM, handler);
    let hup = set(libc::SIGHUP, handler);
    let status = child.wait();
    CHILD.store(0, Ordering::SeqCst);
    set(libc::SIGINT, int);
    set(libc::SIGQUIT, quit);
    set(libc::SIGTERM, term);
    set(libc::SIGHUP, hup);
    match status {
        Ok(s) => {
            use std::os::unix::process::ExitStatusExt;
            Ran::Exit(s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or(0)))
        }
        Err(e) => Ran::Failed(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn exit_codes_signals_and_missing_commands() {
        assert_eq!(run(&v(&["sh", "-c", "exit 7"])), Ran::Exit(7));
        assert_eq!(run(&v(&["true"])), Ran::Exit(0));
        assert_eq!(run(&v(&["sh", "-c", "kill -TERM $$"])), Ran::Exit(128 + 15));
        assert_eq!(run(&v(&["no-such-command-for-ask-reason"])), Ran::NotFound);
        assert_eq!(run(&[]), Ran::NotFound);
    }
}
