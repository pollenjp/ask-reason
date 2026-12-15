//! The platform of `ask-reason.exe`: a window (or toast) is a process of its own ([`crate::win::windowproc`]), started
//! with its payload and answered through named events ([`crate::win::events`]); the process list finds the agent; `run`
//! starts its command with this process's streams.

use std::path::PathBuf;
use std::time::Duration;

use ask_reason_core::app::{Asked, NoWindow, Platform, Proc, Ran, Shown};
use ask_reason_core::lang::Lang;
use ask_reason_core::request::{Display, Request};
use ask_reason_core::rules::Os;
use ask_reason_core::settings::{StartMenuAct, StartMenuStatus};
use ask_reason_core::sound::Sound;
use windows::Win32::Foundation::{WAIT_EVENT, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForMultipleObjects};

use crate::payload::{Payload, Pid};
use crate::win::events::{Event, Events, What};
use crate::win::{child, procs, spawn};

/// How long the process of a window may take to show it.
const OPENING: Duration = Duration::from_secs(10);
/// How long past the time to answer a window that waits is waited for, before it counts as no answer.
const ANSWER_GRACE: Duration = Duration::from_secs(10);

pub struct Win;

fn proc_of(pid: u32, name: &str) -> Proc {
    Proc {
        pid,
        started: procs::created(pid).unwrap_or(0),
        name: name.to_owned(),
    }
}

/// Waits for one of `handles` up to `limit`: the index of the first that is signaled, `None` when the time ran out.
fn wait_any(handles: &[windows::Win32::Foundation::HANDLE], limit: Duration) -> Option<usize> {
    let ms = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX - 1);
    // SAFETY: valid handles that live across the call.
    let r: WAIT_EVENT = unsafe { WaitForMultipleObjects(handles, false, ms) };
    if r == WAIT_TIMEOUT {
        return None;
    }
    let i = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
    (i < handles.len()).then_some(i)
}

/// The exit code of a process that ended.
fn exit_code(p: &spawn::Process) -> u32 {
    let mut code = 0u32;
    // SAFETY: a valid process handle and an out parameter on the stack.
    unsafe {
        let _ = GetExitCodeProcess(p.0, &mut code);
    }
    code
}

/// Starts the process of the window of `req` and waits until the window is up: its events and its process.
fn open(
    req: &Request,
    watch: Option<&Proc>,
    wait: bool,
) -> Result<(Events, spawn::Process), String> {
    let events =
        Events::create(&req.id).map_err(|e| format!("cannot make the window's events: {e}"))?;
    let me = std::process::id();
    let payload = Payload {
        request: req.clone(),
        watch: watch.map(|p| Pid {
            pid: p.pid,
            created: p.started,
        }),
        waiter: wait.then(|| Pid {
            pid: me,
            created: procs::created(me).unwrap_or(0),
        }),
    };
    let process = spawn::window_process(&payload.to_json())?;
    match wait_any(&[events.ready.handle(), process.0], OPENING) {
        Some(0) => Ok((events, process)),
        Some(_) => Err(format!(
            "the window's process ended before the window opened (exit code {})",
            exit_code(&process)
        )),
        None => {
            events.close.set();
            Err("the window did not open in time".to_owned())
        }
    }
}

impl Platform for Win {
    fn os(&self) -> Os {
        Os::Windows
    }

    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok()
    }

    fn cwd(&self) -> Option<PathBuf> {
        std::env::current_dir().ok()
    }

    fn epoch(&self) -> i64 {
        ask_reason_core::time::epoch_now()
    }

    fn this(&self) -> Option<Proc> {
        Some(proc_of(std::process::id(), "ask-reason.exe"))
    }

    fn parent(&self) -> Option<Proc> {
        procs::lineage(&procs::snapshot())
            .get(1)
            .map(|(pid, name)| proc_of(*pid, name))
    }

    fn ancestor(&self, names: &[&str], fallback: bool) -> Option<Proc> {
        let chain = procs::lineage(&procs::snapshot());
        procs::pick(chain.get(1..).unwrap_or(&[]), names, fallback)
            .map(|(pid, name)| proc_of(pid, &name))
    }

    fn show(&self, req: &Request, watch: Option<&Proc>) -> Shown {
        match open(req, watch, false) {
            Ok(_) if req.display == Display::Toast => Shown::Toast,
            Ok(_) => Shown::Window,
            Err(e) => Shown::No(NoWindow::Failed(e)),
        }
    }

    fn ask(&self, req: &Request, watch: Option<&Proc>) -> Asked {
        let (events, process) = match open(req, watch, true) {
            Ok(x) => x,
            Err(e) => return Asked::No(NoWindow::Failed(e)),
        };
        let limit = Duration::from_secs(req.timeout) + ANSWER_GRACE;
        let handles = [
            events.cont.handle(),
            events.stop.handle(),
            events.timeout.handle(),
            process.0,
        ];
        match wait_any(&handles, limit) {
            Some(0) => Asked::Continue,
            Some(1) => Asked::Stop,
            Some(2) => Asked::Timeout,
            Some(_) => Asked::No(NoWindow::Failed(format!(
                "the window closed without an answer (exit code {})",
                exit_code(&process)
            ))),
            None => {
                events.close.set();
                Asked::Timeout
            }
        }
    }

    fn close(&self, id: &str) {
        if let Some(e) = Event::open(id, What::Close) {
            e.set();
        }
    }

    fn run(&self, argv: &[String]) -> Ran {
        child::run(argv)
    }

    fn play_sound(&self, sound: &Sound) -> Result<(), String> {
        crate::win::sound::play_sync(sound)
    }

    fn open_settings(&self, _lang: Lang) -> Result<(), String> {
        crate::win::settings::launch()
    }

    fn start_menu(&self, act: StartMenuAct) -> Result<StartMenuStatus, String> {
        crate::win::settings::start_menu(act)
    }
}
