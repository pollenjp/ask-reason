//! Loads the application icon embedded in `ask-reason.exe` as resource ID 1 (by `build.rs` via `winresource`) for
//! `WNDCLASSEXW::hIcon` and `WNDCLASSEXW::hIconSm`.

use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, HICON, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, LoadImageW, SM_CXSMICON,
    SM_CYSMICON,
};
use windows::core::PCWSTR;

/// Numeric resource ID assigned by `winresource::WindowsResource::set_icon`.
const APP_ICON_ID: u16 = 1;

/// Loads the large (`hIcon`) and small (`hIconSm`) shared handles for the embedded application icon. Returns
/// `HICON::default()` if the resource is absent (for example in unit-test binaries).
pub fn load_app_icons(instance: HINSTANCE) -> (HICON, HICON) {
    let resource = PCWSTR(usize::from(APP_ICON_ID) as *const u16);
    // SAFETY: `resource` is an integer resource identifier (`MAKEINTRESOURCEW(1)`); `LR_SHARED` returns a shared handle
    // managed by the system that does not need to be destroyed.
    unsafe {
        let icon = LoadImageW(
            Some(instance),
            resource,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        )
        .map(|h| HICON(h.0))
        .unwrap_or_default();
        let cx_sm = GetSystemMetrics(SM_CXSMICON);
        let cy_sm = GetSystemMetrics(SM_CYSMICON);
        let icon_sm = LoadImageW(
            Some(instance),
            resource,
            IMAGE_ICON,
            cx_sm,
            cy_sm,
            LR_SHARED,
        )
        .map(|h| HICON(h.0))
        .unwrap_or(icon);
        (icon, icon_sm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;

    #[test]
    fn load_app_icons_handles_current_module_safely() {
        // SAFETY: queries the current executable module handle.
        let instance: HINSTANCE = unsafe { GetModuleHandleW(None) }.unwrap().into();
        let _ = load_app_icons(instance);
    }
}
