//! Adapted from op-reason (crates/op-reason-win/src/win/settings/mod.rs).
//!
//! The Windows settings GUI (`ask-reason settings`), Start menu shortcut management, config/log folder opening, and a
//! named mutex serializing writes to `%LOCALAPPDATA%\ask-reason\settings.json`.

mod controls;
pub mod shortcut;
pub mod window;

use std::path::PathBuf;
use std::process::Command;

use ask_reason_core::settings::{StartMenuAct, StartMenuStatus};
use ask_reason_core::sound;
use windows::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::HSTRING;

/// Internal subcommand that runs the settings window process itself (`ask-reason.exe __settings`).
pub const SETTINGS_COMMAND: &str = "__settings";

/// Named mutex serializing writers to `settings.json`.
const SETTINGS_LOCK: &str = r"Local\ask-reason-settings";

/// Runs `f` while holding the `settings.json` writer mutex (waiting up to 5 seconds so a wedged writer never blocks
/// forever).
pub fn with_lock<T>(f: impl FnOnce() -> T) -> T {
    // SAFETY: valid mutex name; handle is released and closed before returning.
    let guard = unsafe {
        match CreateMutexW(None, false, &HSTRING::from(SETTINGS_LOCK)) {
            Ok(h) => {
                let r = WaitForSingleObject(h, 5_000);
                if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                    Some(h)
                } else {
                    let _ = CloseHandle(h);
                    None
                }
            }
            Err(_) => None,
        }
    };
    let out = f();
    if let Some(h) = guard {
        // SAFETY: we acquired this mutex above; release and close once.
        unsafe {
            let _ = ReleaseMutex(h);
            let _ = CloseHandle(h);
        }
    }
    out
}

/// Launches the settings window detached (or brings an already open settings window to the front).
pub fn launch() -> Result<(), String> {
    window::launch()
}

/// Runs the settings window process (`ask-reason.exe __settings`).
pub fn run_window() -> i32 {
    window::run()
}

/// Inspects, creates, or removes the Start menu shortcut, initializing COM for the call if needed.
pub fn start_menu(act: StartMenuAct) -> Result<StartMenuStatus, String> {
    // SAFETY: COM initialization for IShellLinkW; uninitialized here only if this call initialized it.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let res = shortcut::act(act);
    if com.is_ok() {
        // SAFETY: pairs the initialization above.
        unsafe { CoUninitialize() };
    }
    res
}

/// Returns `%LOCALAPPDATA%\ask-reason`, the directory holding `settings.json`, `rules.json`, and `log.jsonl`.
pub fn data_dir() -> Option<PathBuf> {
    sound::settings_path(true, &|k| std::env::var(k).ok())
        .and_then(|p| p.parent().map(PathBuf::from))
}

/// Opens the ask-reason config/log folder in Windows Explorer. Creates it if missing; if creation fails, falls back to
/// its existing parent directory (`%LOCALAPPDATA%`).
pub fn open_folder() -> Result<PathBuf, String> {
    let dir = data_dir().ok_or_else(|| "LOCALAPPDATA is not set".to_owned())?;
    let target = if dir.is_dir() || std::fs::create_dir_all(&dir).is_ok() {
        dir
    } else if let Some(parent) = dir.parent().filter(|p| p.is_dir()) {
        parent.to_path_buf()
    } else {
        return Err(format!("cannot create or open {}", dir.display()));
    };
    Command::new("explorer.exe")
        .arg(&target)
        .spawn()
        .map_err(|e| format!("explorer.exe: {e}"))?;
    Ok(target)
}
