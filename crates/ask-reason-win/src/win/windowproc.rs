//! The process of one window or toast (`ask-reason.exe __window`): it reads its payload, opens the events that its
//! starter made, shows the window, says it is up (the ready event), and then lives as long as the window: until the
//! close event, the end of the watched process (the agent, `run`, the caller of `show`), the time, or the person
//! closes it. A window that waits passes the answer on through the continue, stop and timeout events; after Continue it
//! stays, without its buttons, until it is closed.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_INVALID_PARAMETER, FILETIME, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjects, QS_ALLINPUT};

use super::events::Events;
use super::window::{self, Answer, Window};
use crate::payload::{ENV_WINDOW, Payload, Pid};
use ask_reason_core::request::Display;

/// A process to watch, or why there is none.
enum Watched {
    Process(HANDLE),
    /// It ended already (or its id was reused).
    Gone,
    /// Nothing to watch (none given, or it cannot be opened).
    Nothing,
}

impl Watched {
    fn open(p: Option<Pid>) -> Watched {
        let Some(p) = p else {
            return Watched::Nothing;
        };
        // SAFETY: opens a process to wait on it and read its times; the handle is closed in Drop.
        let h = match unsafe {
            OpenProcess(
                PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
                false,
                p.pid,
            )
        } {
            Ok(h) => h,
            Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => return Watched::Gone,
            Err(_) => return Watched::Nothing,
        };
        if p.created != 0 {
            let (mut c, mut x, mut k, mut u) = (
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
            );
            // SAFETY: a valid process handle and out parameters on the stack.
            let read = unsafe { GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u) }.is_ok();
            let created = (u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime);
            if read && created != p.created {
                // SAFETY: our handle, closed once.
                unsafe {
                    let _ = CloseHandle(h);
                }
                return Watched::Gone;
            }
        }
        Watched::Process(h)
    }

    fn ended(&self) -> bool {
        match self {
            // SAFETY: a valid process handle; no wait.
            Watched::Process(h) => unsafe { WaitForSingleObject(*h, 0) == WAIT_OBJECT_0 },
            Watched::Gone => true,
            Watched::Nothing => false,
        }
    }

    fn handle(&self) -> Option<HANDLE> {
        match self {
            Watched::Process(h) => Some(*h),
            _ => None,
        }
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        if let Watched::Process(h) = self {
            // SAFETY: our handle, closed once.
            unsafe {
                let _ = CloseHandle(*h);
            }
        }
    }
}

/// Runs the window's process. Returns its exit code: 0 (the window came and went), 2 (no payload), 3 (no events), 4
/// (the window could not open).
pub fn main() -> i32 {
    window::set_dpi_awareness();
    let Some(payload) = std::env::var(ENV_WINDOW)
        .ok()
        .and_then(|t| Payload::from_json(&t))
    else {
        return 2;
    };
    let req = payload.request;
    let Some(ev) = Events::open(&req.id) else {
        return 3;
    };
    if ev.close.is_set() {
        return 0;
    }
    let watch = Watched::open(payload.watch);
    if watch.ended() {
        return 0;
    }
    if req.display == Display::Toast {
        return match super::toast::run(&req, &ev) {
            Ok(()) => 0,
            Err(_) => 4,
        };
    }
    let waiter = if req.wait {
        Watched::open(payload.waiter)
    } else {
        Watched::Nothing
    };
    let w = match Window::open(&req) {
        Ok(w) => w,
        Err(_) => return 4,
    };
    let deadline = req.wait.then(|| {
        let total = Duration::from_secs(req.timeout);
        let end = Instant::now() + total;
        w.set_deadline(end, total);
        end
    });
    super::sound::play_for_window(&req);
    let mut notify = super::win_notify::start_for_window(&req);
    ev.ready.set();
    let mut waiting = req.wait;
    let mut expire = (!req.wait).then(|| Instant::now() + Duration::from_secs(req.expire));
    let mut keep_notify = false;
    loop {
        let mut handles = vec![ev.close.handle()];
        handles.extend(watch.handle());
        if waiting {
            handles.extend(waiter.handle());
        }
        // SAFETY: valid handles that live across the call; returns on one of them, a message, or after 100 ms.
        unsafe {
            let _ = MsgWaitForMultipleObjects(Some(&handles), false, 100, QS_ALLINPUT);
        }
        window::pump();
        if ev.close.is_set() || watch.ended() {
            break;
        }
        if waiting {
            match w.answer() {
                Some(Answer::Continue) => {
                    notify.hide();
                    ev.cont.set();
                    waiting = false;
                    w.set_answered();
                    expire = Some(Instant::now() + Duration::from_secs(req.expire));
                }
                Some(Answer::Stop) => {
                    ev.stop.set();
                    break;
                }
                None if deadline.is_some_and(|d| Instant::now() >= d) => {
                    // Timed out (missed by the user): keep the notification in the Notification Center.
                    keep_notify = true;
                    ev.timeout.set();
                    break;
                }
                None if waiter.ended() => break,
                None if !w.is_open() => {
                    ev.stop.set();
                    break;
                }
                None => {}
            }
            continue;
        }
        if !w.is_open() {
            break;
        }
        if expire.is_some_and(|t| Instant::now() >= t) {
            if !req.wait {
                // Non-waiting window expired without being closed by the caller: keep as missed history.
                keep_notify = true;
            }
            break;
        }
    }
    if !keep_notify {
        notify.hide();
    }
    w.leave();
    drop(w);
    notify.finish();
    0
}
