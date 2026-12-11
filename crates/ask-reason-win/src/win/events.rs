//! The named events between `ask-reason.exe` and the process of a window: `Local\ask-reason.<id>.<what>`, manual-reset.
//! The process that opens a window creates them before it starts the window's process, which opens them: so they exist
//! from the start, and `close` (from `ask-reason close --id`, the hook after the command, `run`) always finds the close
//! event while the window is up. They live in the session's namespace (`Local\`), like the window.

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateEventW, EVENT_MODIFY_STATE, OpenEventW, ResetEvent, SYNCHRONIZATION_SYNCHRONIZE,
    SetEvent, WaitForSingleObject,
};
use windows::core::HSTRING;

/// What an event says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The window is up.
    Ready,
    /// The person chose Continue.
    Continue,
    /// The person chose Stop (or closed the window that waited).
    Stop,
    /// Nobody answered in time.
    Timeout,
    /// Close the window.
    Close,
}

impl What {
    fn name(self) -> &'static str {
        match self {
            What::Ready => "ready",
            What::Continue => "continue",
            What::Stop => "stop",
            What::Timeout => "timeout",
            What::Close => "close",
        }
    }
}

/// The name of an event of the window `id` (a valid id: only `[A-Za-z0-9._-]`).
pub fn name(id: &str, what: What) -> HSTRING {
    HSTRING::from(format!("Local\\ask-reason.{id}.{}", what.name()))
}

/// An event; closed when dropped.
pub struct Event(HANDLE);

impl Event {
    /// Creates the event (or opens it when it is there): the event, and whether it was there.
    pub fn create(id: &str, what: What) -> windows::core::Result<(Event, bool)> {
        // SAFETY: a named, manual-reset event, not signaled, with the default security of this process.
        let h = unsafe { CreateEventW(None, true, false, &name(id, what))? };
        // SAFETY: read right after the call that set it.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        Ok((Event(h), existed))
    }

    /// Opens the event when it is there.
    pub fn open(id: &str, what: What) -> Option<Event> {
        // SAFETY: opens a named event to set it and to wait on it.
        unsafe {
            OpenEventW(
                EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                false,
                &name(id, what),
            )
        }
        .ok()
        .map(Event)
    }

    pub fn set(&self) {
        // SAFETY: a valid event handle.
        unsafe {
            let _ = SetEvent(self.0);
        }
    }

    pub fn reset(&self) {
        // SAFETY: a valid event handle.
        unsafe {
            let _ = ResetEvent(self.0);
        }
    }

    pub fn is_set(&self) -> bool {
        // SAFETY: a valid event handle; no wait.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// The five events of a window, by what they say.
pub struct Events {
    pub ready: Event,
    pub cont: Event,
    pub stop: Event,
    pub timeout: Event,
    pub close: Event,
}

impl Events {
    /// Creates the events of the window `id`, all not signaled. When a window of the same id is up, it is closed first.
    pub fn create(id: &str) -> windows::core::Result<Events> {
        let (ready, _) = Event::create(id, What::Ready)?;
        let (cont, _) = Event::create(id, What::Continue)?;
        let (stop, _) = Event::create(id, What::Stop)?;
        let (timeout, _) = Event::create(id, What::Timeout)?;
        let (close, existed) = Event::create(id, What::Close)?;
        if existed {
            // another window of this id: close it, then start over (it may take a moment to read the event)
            close.set();
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
        for e in [&ready, &cont, &stop, &timeout, &close] {
            e.reset();
        }
        Ok(Events {
            ready,
            cont,
            stop,
            timeout,
            close,
        })
    }

    /// Opens the events of the window `id` (the window's process): `None` when one is missing.
    pub fn open(id: &str) -> Option<Events> {
        Some(Events {
            ready: Event::open(id, What::Ready)?,
            cont: Event::open(id, What::Continue)?,
            stop: Event::open(id, What::Stop)?,
            timeout: Event::open(id, What::Timeout)?,
            close: Event::open(id, What::Close)?,
        })
    }
}
