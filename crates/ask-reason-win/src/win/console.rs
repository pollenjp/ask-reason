//! Adapted from op-reason (crates/op-reason-win/src/win/console.rs).
//!
//! Detects whether `ask-reason.exe` was started outside a terminal (double-click in Explorer, Start menu, or taskbar) so
//! running with no arguments opens the settings window instead of flashing usage text into a transient console.

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_TYPE_CHAR, FILE_TYPE_DISK, FILE_TYPE_PIPE, GetFileType,
};
use windows::Win32::System::Console::{
    CONSOLE_MODE, GetConsoleMode, GetConsoleProcessList, GetStdHandle, STD_HANDLE,
    STD_OUTPUT_HANDLE,
};

/// How many processes share this process's console; 0 when it has none.
fn processes() -> u32 {
    let mut list = [0u32; 4];
    // SAFETY: a valid stack buffer with its length.
    unsafe { GetConsoleProcessList(&mut list) }
}

/// Nobody reads this process's output, as after a double click in Explorer or a start from the Start menu:
/// - 0 console processes (Windows 11 24H2+ `consoleAllocationPolicy=detached` or `DETACHED_PROCESS`) and stdout is not
///   redirected to a pipe, file, or character device; or
/// - 1 console process (Windows made a transient console for this process alone) and stdout goes to that console.
pub fn started_alone() -> bool {
    match processes() {
        0 => !output_goes_somewhere(),
        1 => is_console(STD_OUTPUT_HANDLE),
        _ => false,
    }
}

fn has_handle(which: STD_HANDLE) -> bool {
    // SAFETY: GetStdHandle only reads process state.
    unsafe { GetStdHandle(which) }.is_ok_and(|h| h != HANDLE::default() && !h.is_invalid())
}

fn output_goes_somewhere() -> bool {
    if !has_handle(STD_OUTPUT_HANDLE) {
        return false;
    }
    // SAFETY: GetStdHandle and GetFileType only read process state.
    unsafe {
        let Ok(h) = GetStdHandle(STD_OUTPUT_HANDLE) else {
            return false;
        };
        matches!(
            GetFileType(h),
            FILE_TYPE_DISK | FILE_TYPE_PIPE | FILE_TYPE_CHAR
        )
    }
}

fn is_console(which: STD_HANDLE) -> bool {
    // SAFETY: GetStdHandle and GetConsoleMode only read process state.
    unsafe {
        let Ok(h) = GetStdHandle(which) else {
            return false;
        };
        if h == HANDLE::default() || h.is_invalid() {
            return false;
        }
        let mut mode = CONSOLE_MODE::default();
        GetConsoleMode(h, &mut mode).is_ok()
    }
}
