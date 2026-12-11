//! Starting the process of a window (`ask-reason.exe __window`), apart from its caller: no console, its own process
//! group, out of the caller's job when the job lets it go, and **no inherited handles**. The standard library's
//! `Command` hands every inheritable handle to the child; the hook's stdout is such a handle (its agent made the pipe
//! inheritable to pass it), and a window that held it would make the agent wait for the hook until the window closed.

use std::ffi::OsString;
use std::os::windows::ffi::OsStrExt;

use windows::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, HANDLE};
use windows::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, CREATE_UNICODE_ENVIRONMENT,
    CreateProcessW, DETACHED_PROCESS, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
};
use windows::core::{PCWSTR, PWSTR};

use crate::payload::{COMMAND, ENV_WINDOW};

/// A process handle; closed when dropped.
pub struct Process(pub HANDLE);

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle is ours and closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// This process's environment with `ASK_REASON_WINDOW` set to `payload`, as a block for `CreateProcessW`: `NAME=value`
/// strings in UTF-16, each ended by a NUL, the block by another.
fn environment(payload: &str) -> Vec<u16> {
    let mut vars: Vec<(OsString, OsString)> = std::env::vars_os()
        .filter(|(k, _)| !k.to_string_lossy().eq_ignore_ascii_case(ENV_WINDOW))
        .collect();
    vars.push((OsString::from(ENV_WINDOW), OsString::from(payload)));
    vars.sort_by_key(|(k, _)| k.to_string_lossy().to_uppercase());
    let mut block = Vec::new();
    for (k, v) in vars {
        block.extend(k.encode_wide());
        block.push(u16::from(b'='));
        block.extend(v.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

/// Starts this exe as the process of a window, with `payload` in `ASK_REASON_WINDOW`.
pub fn window_process(payload: &str) -> Result<Process, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find ask-reason.exe: {e}"))?;
    // a Windows path holds no `"`: in quotes it is one argument for the C runtime
    let line = format!("\"{}\" {COMMAND}", exe.display());
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let exe_w: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let env = environment(payload);
    // not the caller's directory: Windows keeps a process's current directory from being removed or renamed, and a
    // window may stay for minutes (a worktree could not be removed meanwhile)
    let dir = std::env::var("SystemRoot")
        .map(|r| format!("{r}\\System32"))
        .unwrap_or_else(|_| "C:\\Windows\\System32".to_owned());
    let dir_w: Vec<u16> = dir.encode_utf16().chain([0]).collect();
    let start = |flags: PROCESS_CREATION_FLAGS,
                 line: &mut Vec<u16>|
     -> windows::core::Result<PROCESS_INFORMATION> {
        let si = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut pi = PROCESS_INFORMATION::default();
        // SAFETY: the strings, the directory and the environment block are NUL-terminated and live across the call; no handle is
        // inherited (bInheritHandles false).
        unsafe {
            CreateProcessW(
                PCWSTR(exe_w.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                flags,
                Some(env.as_ptr() as *const std::ffi::c_void),
                PCWSTR(dir_w.as_ptr()),
                &si,
                &mut pi,
            )?;
        }
        Ok(pi)
    };
    let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_UNICODE_ENVIRONMENT;
    let pi = match start(base | CREATE_BREAKAWAY_FROM_JOB, &mut line) {
        Ok(pi) => pi,
        // the caller's job does not let its processes go: start it inside the job
        Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() => {
            start(base, &mut line).map_err(|e| format!("cannot start the window: {e}"))?
        }
        Err(e) => return Err(format!("cannot start the window: {e}")),
    };
    // SAFETY: the thread handle is ours and not used.
    unsafe {
        let _ = CloseHandle(pi.hThread);
    }
    Ok(Process(pi.hProcess))
}
