//! Adapted from op-reason (crates/op-reason-win/src/win/settings/shortcut.rs).
//!
//! The Start menu shortcut to the settings window:
//! `%APPDATA%\Microsoft\Windows\Start Menu\Programs\ask-reason.lnk`, which launches `ask-reason.exe settings`.

use std::path::{Path, PathBuf};

use ask_reason_core::settings::{StartMenuAct, StartMenuState, StartMenuStatus};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ,
};
use windows::Win32::UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE;
use windows::core::{HSTRING, Interface};

/// The shortcut's arguments: open the settings window.
const ARGS: &str = "settings";

/// `%APPDATA%\Microsoft\Windows\Start Menu\Programs\ask-reason.lnk`.
pub fn shortcut_path() -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "APPDATA is not set".to_owned())?;
    Ok(PathBuf::from(appdata)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("ask-reason.lnk"))
}

fn exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| format!("ask-reason.exe: {e}"))
}

fn text(buf: &[u16]) -> String {
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// Reads the target path and arguments of the shortcut at `path` (COM must be initialized).
fn read(path: &Path) -> Result<(String, String), String> {
    // SAFETY: COM calls with buffers that live across them.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("ShellLink: {}", e.message()))?;
        let file: IPersistFile = link.cast().map_err(|e| e.message())?;
        file.Load(&HSTRING::from(path.as_os_str()), STGM_READ)
            .map_err(|e| format!("{}: {}", path.display(), e.message()))?;
        let mut target = vec![0u16; 1024];
        link.GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
            .map_err(|e| e.message())?;
        let mut args = vec![0u16; 1024];
        link.GetArguments(&mut args).map_err(|e| e.message())?;
        Ok((text(&target), text(&args)))
    }
}

/// Inspects what is currently at `path`.
fn look(path: &Path) -> Result<StartMenuState, String> {
    if !path.exists() {
        return Ok(StartMenuState::Missing);
    }
    let Ok((target, args)) = read(path) else {
        return Ok(StartMenuState::Foreign(
            "(not a shortcut that can be read)".to_owned(),
        ));
    };
    let file = Path::new(&target)
        .file_name()
        .map(|f| f.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let trimmed_args = args.trim();
    if file != "ask-reason.exe" || !(trimmed_args == ARGS || trimmed_args.is_empty()) {
        return Ok(StartMenuState::Foreign(
            format!("{target} {args}").trim().to_owned(),
        ));
    }
    let me = exe()?;
    if target.eq_ignore_ascii_case(&me.display().to_string()) && trimmed_args == ARGS {
        Ok(StartMenuState::Ok)
    } else {
        Ok(StartMenuState::Differs(target))
    }
}

/// Creates or updates the shortcut for this exe (minimized so on Windows < 11 24H2 its transient launcher console does
/// not flash).
fn place(path: &Path) -> Result<(), String> {
    let me = exe()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    // SAFETY: COM calls with strings that live across them.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("ShellLink: {}", e.message()))?;
        link.SetPath(&HSTRING::from(me.as_os_str()))
            .map_err(|e| e.message())?;
        link.SetArguments(&HSTRING::from(ARGS))
            .map_err(|e| e.message())?;
        if let Some(dir) = me.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))
                .map_err(|e| e.message())?;
        }
        link.SetDescription(&HSTRING::from("ask-reason settings"))
            .map_err(|e| e.message())?;
        link.SetShowCmd(SW_SHOWMINNOACTIVE)
            .map_err(|e| e.message())?;
        let file: IPersistFile = link.cast().map_err(|e| e.message())?;
        file.Save(&HSTRING::from(path.as_os_str()), true)
            .map_err(|e| format!("{}: {}", path.display(), e.message()))
    }
}

/// Inspects, creates, or removes the Start menu shortcut. Refuses to overwrite or delete a foreign shortcut.
pub fn act(act: StartMenuAct) -> Result<StartMenuStatus, String> {
    let path = shortcut_path()?;
    act_at(&path, act)
}

pub(crate) fn act_at(path: &Path, act: StartMenuAct) -> Result<StartMenuStatus, String> {
    let state = look(path)?;
    match (act, &state) {
        (StartMenuAct::Look, _) => {}
        (_, StartMenuState::Foreign(_)) => {
            return Err(format!("{} is not ask-reason's", path.display()));
        }
        (StartMenuAct::Place, _) => place(path)?,
        (StartMenuAct::Remove, StartMenuState::Missing) => {}
        (StartMenuAct::Remove, _) => {
            std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?
        }
    }
    let state = if act == StartMenuAct::Look {
        state
    } else {
        look(path)?
    };
    Ok(StartMenuStatus {
        state,
        path: path.display().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

    #[test]
    fn place_look_and_remove_shortcut_and_protect_foreign() {
        // SAFETY: initialize COM for this test thread and uninitialize on exit if it succeeded.
        let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let dir = std::env::temp_dir().join(format!(
            "ask-reason-shortcut-{}",
            ask_reason_core::log::random_u64()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let lnk = dir.join("ask-reason.lnk");

        // Missing initially
        let st = act_at(&lnk, StartMenuAct::Look).unwrap();
        assert_eq!(st.state, StartMenuState::Missing);

        // Place creates a valid shortcut pointing to this test executable
        let st = act_at(&lnk, StartMenuAct::Place).unwrap();
        assert!(lnk.exists());
        // Note: during `cargo test`, current_exe() is `ask_reason_win-<hash>.exe`, not `ask-reason.exe`,
        // so `look` classifies it as Foreign unless named `ask-reason.exe`; verify `read` directly!
        let (target, args) = read(&lnk).unwrap();
        assert_eq!(args.trim(), "settings");
        assert!(
            target.eq_ignore_ascii_case(&std::env::current_exe().unwrap().display().to_string()),
            "target={target}"
        );
        // Removing a foreign file fails safely
        let foreign = dir.join("foreign.lnk");
        std::fs::write(&foreign, b"not a link").unwrap();
        assert!(act_at(&foreign, StartMenuAct::Place).is_err());
        assert!(act_at(&foreign, StartMenuAct::Remove).is_err());
        assert!(foreign.exists());
        let _ = st;

        std::fs::remove_dir_all(&dir).unwrap();
        if com.is_ok() {
            // SAFETY: pairs the initialization above.
            unsafe { CoUninitialize() };
        }
    }
}
