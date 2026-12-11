//! The column of windows (or toasts) on a screen: the rectangles of those already there, and the lock that lets one
//! process at a time find its place and show its window ([`crate::placement`] computes the place).

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowRect, IsWindowVisible};
use windows::core::{PCWSTR, w};

use crate::placement;

/// The lock of the placing; released when dropped.
pub struct Lock(HANDLE);

impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: the mutex is ours (taken in `lock`) and its handle closed once.
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

/// Takes the lock of the placing (`Local\ask-reason.place`), waiting up to two seconds; `None` when it cannot be taken
/// (the window is placed anyway).
pub fn lock() -> Option<Lock> {
    // SAFETY: a named mutex of this session, not owned at creation; waited on below.
    let h = unsafe { CreateMutexW(None, false, w!("Local\\ask-reason.place")) }.ok()?;
    // SAFETY: a valid mutex handle.
    let r = unsafe { WaitForSingleObject(h, 2000) };
    if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
        Some(Lock(h))
    } else {
        // SAFETY: the handle is ours and closed once.
        unsafe {
            let _ = CloseHandle(h);
        }
        None
    }
}

/// The rectangles of the visible top-level windows of `class` that touch `work`.
pub fn others(class: PCWSTR, work: RECT) -> Vec<placement::Rect> {
    let mut out = Vec::new();
    let mut after: Option<HWND> = None;
    for _ in 0..256 {
        // SAFETY: a search among the top-level windows by class name; `after` is a window found before or none.
        let Ok(h) = (unsafe { FindWindowExW(None, after, class, PCWSTR::null()) }) else {
            break;
        };
        if h.is_invalid() {
            break;
        }
        after = Some(h);
        let mut r = RECT::default();
        // SAFETY: plain queries of a window handle (it may be gone, which they answer).
        let visible = unsafe { IsWindowVisible(h).as_bool() && GetWindowRect(h, &mut r).is_ok() };
        if visible
            && r.right > work.left
            && r.left < work.right
            && r.bottom > work.top
            && r.top < work.bottom
        {
            out.push(placement::Rect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            });
        }
    }
    out
}
