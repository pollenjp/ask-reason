//! Adapted from op-reason (crates/op-reason-win/src/win/settings/controls.rs).
//!
//! Standard Win32 controls (comctl32 v6 via embedded manifest), system message font at the window's DPI, responsive
//! DPI-scaled layout, and Dark/Light theme styling.

use std::ffi::c_void;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontIndirectW, DeleteObject, GetDC, GetTextExtentPoint32W, HFONT, LOGFONTW, ReleaseDC,
    SelectObject,
};
use windows::Win32::System::SystemServices::{
    SS_CENTERIMAGE, SS_LEFT, SS_NOPREFIX, SS_NOTIFY, SS_OWNERDRAW, SS_PATHELLIPSIS,
};
use windows::Win32::UI::Controls::{
    SetWindowTheme, WC_BUTTONW, WC_COMBOBOXW, WC_EDITW, WC_STATICW,
};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_GROUPBOX, BS_PUSHBUTTON, CB_ADDSTRING,
    CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL, CB_SETDROPPEDWIDTH, CBS_DROPDOWNLIST,
    CreateWindowExW, ES_AUTOHSCROLL, GetWindowTextW, HMENU, NONCLIENTMETRICSW,
    SPI_GETNONCLIENTMETRICS, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowPos,
    SetWindowTextW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WS_CHILD, WS_EX_CLIENTEDGE,
    WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::settings_ui::{Texts, ids};
use crate::theme::Theme;

/// ID for static labels and group boxes.
const ID_STATIC: u16 = 0xFFFF;

/// Scales a 96-DPI pixel length to `dpi`.
pub fn scale(value: i32, dpi: u32) -> i32 {
    (i64::from(value) * i64::from(dpi) / 96) as i32
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

pub fn set_text(hwnd: HWND, text: &str) {
    // SAFETY: the HSTRING outlives the call.
    let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(text)) };
}

pub fn text_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: valid buffer with its length.
    let n = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0)])
}

pub fn enable(hwnd: HWND, on: bool) {
    // SAFETY: changes only the control's enabled state.
    let _ = unsafe { EnableWindow(hwnd, on) };
}

pub fn is_checked(hwnd: HWND) -> bool {
    // SAFETY: queries a checkbox button.
    unsafe { SendMessageW(hwnd, BM_GETCHECK, None, None) }.0 == 1
}

pub fn set_checked(hwnd: HWND, on: bool) {
    // SAFETY: sets a checkbox button's state.
    unsafe { SendMessageW(hwnd, BM_SETCHECK, Some(WPARAM(usize::from(on))), None) };
}

pub fn chosen(combo: HWND) -> usize {
    // SAFETY: queries a combo box's selected index.
    let i = unsafe { SendMessageW(combo, CB_GETCURSEL, None, None) }.0;
    usize::try_from(i).unwrap_or(0)
}

pub fn choose(combo: HWND, index: usize) {
    // SAFETY: selects a combo box item.
    unsafe { SendMessageW(combo, CB_SETCURSEL, Some(WPARAM(index)), None) };
}

pub fn fill(combo: HWND, items: &[&str]) {
    // SAFETY: populates a combo box; each UTF-16 string outlives its SendMessageW call.
    unsafe {
        SendMessageW(combo, CB_RESETCONTENT, None, None);
        for item in items {
            let text = wide(item);
            SendMessageW(
                combo,
                CB_ADDSTRING,
                None,
                Some(LPARAM(text.as_ptr() as isize)),
            );
        }
    }
}

fn place(hwnd: HWND, r: RECT) {
    // SAFETY: moves and sizes a child control.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            r.left,
            r.top,
            (r.right - r.left).max(0),
            (r.bottom - r.top).max(0),
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

fn child(
    parent: HWND,
    instance: HINSTANCE,
    class: PCWSTR,
    style: WINDOW_STYLE,
    ex_style: WINDOW_EX_STYLE,
    id: u16,
) -> windows::core::Result<HWND> {
    // SAFETY: creates a child window whose control ID is passed through HMENU.
    unsafe {
        CreateWindowExW(
            ex_style,
            class,
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(usize::from(id) as *mut c_void)),
            Some(instance),
            None,
        )
    }
}

/// All child controls of the settings window, in tab order.
pub struct Controls {
    pub general_group: HWND,
    pub lang_label: HWND,
    pub lang: HWND,
    pub sound_label: HWND,
    pub sound: HWND,
    pub sound_test: HWND,
    pub sound_path_label: HWND,
    pub sound_path: HWND,
    pub sound_browse: HWND,
    pub win_notify: HWND,

    pub color_group: HWND,
    pub color_mode: HWND,
    pub color_theme: HWND,
    pub color_preset_label: HWND,
    pub color_preset: HWND,
    pub color_preview: HWND,
    pub color_reset_mode: HWND,
    pub color_role_label: HWND,
    pub color_role: HWND,
    pub color_swatch: HWND,
    pub color_hex: HWND,
    pub color_pick: HWND,
    pub color_reset_role: HWND,

    pub other_group: HWND,
    pub start_menu: HWND,
    pub folder_label: HWND,
    pub folder_path: HWND,
    pub open_folder: HWND,

    pub status: HWND,
    pub refresh: HWND,
    pub close: HWND,
}

/// Layout metrics at one DPI.
pub struct Metrics {
    pub dpi: u32,
    pub font: HFONT,
    pub char_height: i32,
}

impl Controls {
    pub fn create(parent: HWND, instance: HINSTANCE) -> windows::core::Result<Controls> {
        let make = |class, style, ex_style, id| child(parent, instance, class, style, ex_style, id);
        let none = WINDOW_EX_STYLE::default();
        let label = WINDOW_STYLE(SS_LEFT.0 | SS_NOPREFIX.0 | SS_CENTERIMAGE.0);
        let path_line =
            WINDOW_STYLE(SS_LEFT.0 | SS_NOPREFIX.0 | SS_PATHELLIPSIS.0 | SS_CENTERIMAGE.0);
        let lines = WINDOW_STYLE(SS_LEFT.0 | SS_NOPREFIX.0);
        let group = WINDOW_STYLE(BS_GROUPBOX as u32);
        let button = WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP;
        let check = WINDOW_STYLE(BS_AUTOCHECKBOX as u32) | WS_TABSTOP;
        let combo = WINDOW_STYLE(CBS_DROPDOWNLIST as u32) | WS_TABSTOP | WS_VSCROLL;
        let text_edit = WINDOW_STYLE(ES_AUTOHSCROLL as u32) | WS_TABSTOP;
        let swatch = WINDOW_STYLE(SS_OWNERDRAW.0 | SS_NOTIFY.0);

        Ok(Controls {
            general_group: make(WC_BUTTONW, group, none, ID_STATIC)?,
            lang_label: make(WC_STATICW, label, none, ID_STATIC)?,
            lang: make(WC_COMBOBOXW, combo, none, ids::LANG)?,
            sound_label: make(WC_STATICW, label, none, ID_STATIC)?,
            sound: make(WC_COMBOBOXW, combo, none, ids::SOUND)?,
            sound_test: make(WC_BUTTONW, button, none, ids::SOUND_TEST)?,
            sound_path_label: make(WC_STATICW, label, none, ID_STATIC)?,
            sound_path: make(WC_STATICW, path_line, none, ids::SOUND_PATH)?,
            sound_browse: make(WC_BUTTONW, button, none, ids::SOUND_BROWSE)?,
            win_notify: make(WC_BUTTONW, check, none, ids::WIN_NOTIFY)?,

            color_group: make(WC_BUTTONW, group, none, ID_STATIC)?,
            color_mode: make(WC_COMBOBOXW, combo, none, ids::COLOR_MODE)?,
            color_theme: make(WC_COMBOBOXW, combo, none, ids::COLOR_THEME)?,
            color_preset_label: make(WC_STATICW, label, none, ID_STATIC)?,
            color_preset: make(WC_COMBOBOXW, combo, none, ids::COLOR_PRESET)?,
            color_preview: make(WC_BUTTONW, button, none, ids::COLOR_PREVIEW)?,
            color_reset_mode: make(WC_BUTTONW, button, none, ids::COLOR_RESET_MODE)?,
            color_role_label: make(WC_STATICW, label, none, ID_STATIC)?,
            color_role: make(WC_COMBOBOXW, combo, none, ids::COLOR_ROLE)?,
            color_swatch: make(WC_STATICW, swatch, WS_EX_CLIENTEDGE, ids::COLOR_SWATCH)?,
            color_hex: make(WC_EDITW, text_edit, WS_EX_CLIENTEDGE, ids::COLOR_HEX)?,
            color_pick: make(WC_BUTTONW, button, none, ids::COLOR_PICK)?,
            color_reset_role: make(WC_BUTTONW, button, none, ids::COLOR_RESET_ROLE)?,

            other_group: make(WC_BUTTONW, group, none, ID_STATIC)?,
            start_menu: make(WC_BUTTONW, check, none, ids::START_MENU)?,
            folder_label: make(WC_STATICW, label, none, ID_STATIC)?,
            folder_path: make(WC_STATICW, path_line, none, ids::FOLDER_PATH)?,
            open_folder: make(WC_BUTTONW, button, none, ids::OPEN_FOLDER)?,

            status: make(WC_STATICW, lines, none, ids::STATUS)?,
            refresh: make(WC_BUTTONW, button, none, ids::REFRESH)?,
            close: make(WC_BUTTONW, button, none, ids::CLOSE)?,
        })
    }

    pub fn set_texts(&self, t: &Texts) {
        for (hwnd, text) in [
            (self.general_group, t.general_group),
            (self.lang_label, t.language),
            (self.sound_label, t.sound_label),
            (self.sound_test, t.sound_test),
            (self.sound_path_label, t.sound_path_label),
            (self.sound_browse, t.sound_browse),
            (self.win_notify, t.win_notify),
            (self.color_group, t.colors_group),
            (self.color_preset_label, t.color_preset_label),
            (self.color_preview, t.color_preview),
            (self.color_reset_mode, t.color_reset_mode),
            (self.color_role_label, t.color_role_label),
            (self.color_pick, t.color_pick),
            (self.color_reset_role, t.color_reset_role),
            (self.other_group, t.start_menu_group),
            (self.start_menu, t.start_menu),
            (self.folder_label, t.folder_label),
            (self.open_folder, t.open_folder),
            (self.refresh, t.refresh),
            (self.close, t.close),
        ] {
            set_text(hwnd, text);
        }
        let lang_idx = chosen(self.lang);
        fill(self.lang, &t.lang_choices);
        choose(self.lang, lang_idx);

        let sound_idx = chosen(self.sound);
        fill(self.sound, &t.sound_choices);
        choose(self.sound, sound_idx);

        let mode_idx = chosen(self.color_mode);
        fill(self.color_mode, &t.color_mode_choices);
        choose(self.color_mode, mode_idx);

        let theme_idx = chosen(self.color_theme);
        fill(self.color_theme, &t.color_theme_choices);
        choose(self.color_theme, theme_idx);

        let role_idx = chosen(self.color_role);
        fill(self.color_role, &t.color_role_choices);
        choose(self.color_role, role_idx);
    }

    pub fn set_color_presets(&self, choices: &[&str]) {
        let idx = chosen(self.color_preset);
        fill(self.color_preset, choices);
        choose(self.color_preset, idx);
    }

    /// Applies Windows Dark or Light visual theme attributes to the child controls.
    pub fn apply_theme(&self, theme: Theme) {
        let btn_theme = match theme {
            Theme::Dark => w!("DarkMode_Explorer"),
            Theme::Light => w!("Explorer"),
        };
        let combo_theme = match theme {
            Theme::Dark => w!("DarkMode_CFD"),
            Theme::Light => w!("Explorer"),
        };
        // SAFETY: SetWindowTheme accepts valid child HWNDs and static wide strings; failures on older Windows are
        // harmlessly ignored.
        unsafe {
            for hwnd in [
                self.sound_test,
                self.sound_browse,
                self.color_preview,
                self.color_reset_mode,
                self.color_pick,
                self.color_reset_role,
                self.open_folder,
                self.refresh,
                self.close,
            ] {
                let _ = SetWindowTheme(hwnd, btn_theme, PCWSTR::null());
            }
            for hwnd in [
                self.lang,
                self.sound,
                self.color_mode,
                self.color_theme,
                self.color_preset,
                self.color_role,
                self.color_hex,
            ] {
                let _ = SetWindowTheme(hwnd, combo_theme, PCWSTR::null());
            }
            // Group boxes and checkboxes ignore WM_CTLCOLORSTATIC text color when UxTheme is active; clearing their
            // visual style in Dark mode makes them render crisp light text on the dark background, while Light mode
            // restores the default visual style.
            for hwnd in [
                self.general_group,
                self.color_group,
                self.other_group,
                self.win_notify,
                self.start_menu,
            ] {
                match theme {
                    Theme::Dark => {
                        let _ = SetWindowTheme(hwnd, w!(""), w!(""));
                    }
                    Theme::Light => {
                        let _ = SetWindowTheme(hwnd, PCWSTR::null(), PCWSTR::null());
                    }
                }
            }
        }
    }

    fn all(&self) -> [HWND; 31] {
        [
            self.general_group,
            self.lang_label,
            self.lang,
            self.sound_label,
            self.sound,
            self.sound_test,
            self.sound_path_label,
            self.sound_path,
            self.sound_browse,
            self.win_notify,
            self.color_group,
            self.color_mode,
            self.color_theme,
            self.color_preset_label,
            self.color_preset,
            self.color_preview,
            self.color_reset_mode,
            self.color_role_label,
            self.color_role,
            self.color_swatch,
            self.color_hex,
            self.color_pick,
            self.color_reset_role,
            self.other_group,
            self.start_menu,
            self.folder_label,
            self.folder_path,
            self.open_folder,
            self.status,
            self.refresh,
            self.close,
        ]
    }

    /// Interactive controls disabled while a background worker job runs (Close always remains enabled).
    pub fn inputs(&self) -> [HWND; 18] {
        [
            self.lang,
            self.sound,
            self.sound_test,
            self.sound_browse,
            self.win_notify,
            self.color_mode,
            self.color_theme,
            self.color_preset,
            self.color_preview,
            self.color_reset_mode,
            self.color_role,
            self.color_hex,
            self.color_pick,
            self.color_reset_role,
            self.start_menu,
            self.open_folder,
            self.refresh,
            self.color_swatch,
        ]
    }

    pub fn set_font(&self, font: HFONT) {
        for hwnd in self.all() {
            // SAFETY: the font lives in `Fonts` until replaced.
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(1)),
                )
            };
        }
    }

    pub fn arrange(&self, width: i32, _height: i32, m: &Metrics) {
        let _ = self.layout(width, m, true);
    }

    pub fn preferred_height(&self, width: i32, m: &Metrics) -> i32 {
        self.layout(width, m, false)
    }

    fn button_width(&self, hwnd: HWND, m: &Metrics) -> i32 {
        (text_width(m.font, &text_of(hwnd)) + scale(24, m.dpi)).max(scale(82, m.dpi))
    }

    fn label_width(&self, hwnd: HWND, m: &Metrics) -> i32 {
        text_width(m.font, &text_of(hwnd)) + scale(6, m.dpi)
    }

    fn layout(&self, width: i32, m: &Metrics, apply: bool) -> i32 {
        let s = |v| scale(v, m.dpi);
        let put = |hwnd: HWND, r: RECT| {
            if apply {
                place(hwnd, r);
            }
        };
        let margin = s(10);
        let gap = s(6);
        let pad = s(8);
        let line = (m.char_height + s(6)).max(s(20));
        let button = (m.char_height + s(10)).max(s(26));
        let caption = m.char_height + s(6);
        let x = margin;
        let w = (width - margin * 2).max(s(460));
        let ix = x + pad;
        let iw = w - pad * 2;
        let mut y = margin;

        // 1. General, sound, and Windows notification
        let top = y;
        y += caption;
        let lw = self.label_width(self.lang_label, m);
        let sl = self.label_width(self.sound_label, m);
        let pl = self.label_width(self.sound_path_label, m);
        let label_col = lw.max(sl).max(pl);

        let lang_w = (iw - label_col - gap).min(s(320)).max(s(180));
        put(self.lang_label, rect(ix, y, label_col, button));
        put(
            self.lang,
            rect(ix + label_col + gap, y, lang_w, button + s(160)),
        );
        y += button + gap;

        let tw = self.button_width(self.sound_test, m);
        let sw = (iw - label_col - gap - gap - tw).max(s(140));
        put(self.sound_label, rect(ix, y, label_col, button));
        put(
            self.sound,
            rect(ix + label_col + gap, y, sw, button + s(280)),
        );
        put(self.sound_test, rect(ix + iw - tw, y, tw, button));
        y += button + gap;

        let bw = self.button_width(self.sound_browse, m);
        put(self.sound_path_label, rect(ix, y, label_col, button));
        put(
            self.sound_path,
            rect(
                ix + label_col + gap,
                y,
                (iw - label_col - bw - gap * 2).max(s(80)),
                button,
            ),
        );
        put(self.sound_browse, rect(ix + iw - bw, y, bw, button));
        y += button + gap;

        put(self.win_notify, rect(ix, y, iw, line));
        y += line + pad;
        put(self.general_group, rect(x, top, w, y - top));
        y += gap + s(2);

        // 2. Window colors
        let top = y;
        y += caption;
        let cm_w = s(88);
        let ct_w = s(86);
        let cpl = self.label_width(self.color_preset_label, m);
        let cpv = self.button_width(self.color_preview, m);
        let crm = self.button_width(self.color_reset_mode, m);
        let right_row1 = cpv + gap + crm;
        let cp_x = ix + cm_w + gap + ct_w + gap + cpl + gap;
        let cp_w = (ix + iw - right_row1 - gap - cp_x).max(s(120));
        put(self.color_mode, rect(ix, y, cm_w, button + s(120)));
        put(
            self.color_theme,
            rect(ix + cm_w + gap, y, ct_w, button + s(120)),
        );
        put(
            self.color_preset_label,
            rect(ix + cm_w + gap + ct_w + gap, y, cpl, button),
        );
        put(self.color_preset, rect(cp_x, y, cp_w, button + s(220)));
        put(
            self.color_preview,
            rect(ix + iw - right_row1, y, cpv, button),
        );
        put(self.color_reset_mode, rect(ix + iw - crm, y, crm, button));
        y += button + gap;

        let crl = self.label_width(self.color_role_label, m);
        let sw_w = s(32);
        let hex_w = s(82);
        let pick_w = self.button_width(self.color_pick, m);
        let crr = self.button_width(self.color_reset_role, m);
        let right_row2 = sw_w + gap + hex_w + gap + pick_w + gap + crr;
        let role_w = (iw - crl - gap - gap - right_row2).max(s(130));
        let sw_x = ix + crl + gap + role_w + gap;
        let hex_x = sw_x + sw_w + gap;
        let pick_x = hex_x + hex_w + gap;
        let crr_x = pick_x + pick_w + gap;
        put(self.color_role_label, rect(ix, y, crl, button));
        put(
            self.color_role,
            rect(ix + crl + gap, y, role_w, button + s(280)),
        );
        put(self.color_swatch, rect(sw_x, y, sw_w, button));
        put(self.color_hex, rect(hex_x, y, hex_w, button));
        put(self.color_pick, rect(pick_x, y, pick_w, button));
        put(self.color_reset_role, rect(crr_x, y, crr, button));
        if apply {
            // SAFETY: widen combo drop-downs so long localized names stay readable.
            unsafe {
                SendMessageW(
                    self.lang,
                    CB_SETDROPPEDWIDTH,
                    Some(WPARAM(s(320) as usize)),
                    None,
                );
                SendMessageW(
                    self.sound,
                    CB_SETDROPPEDWIDTH,
                    Some(WPARAM(s(320) as usize)),
                    None,
                );
                SendMessageW(
                    self.color_preset,
                    CB_SETDROPPEDWIDTH,
                    Some(WPARAM(s(220) as usize)),
                    None,
                );
                SendMessageW(
                    self.color_role,
                    CB_SETDROPPEDWIDTH,
                    Some(WPARAM(s(260) as usize)),
                    None,
                );
            }
        }
        y += button + pad;
        put(self.color_group, rect(x, top, w, y - top));
        y += gap + s(2);

        // 3. Start menu and folder
        let top = y;
        y += caption;
        put(self.start_menu, rect(ix, y, iw, line));
        y += line + gap;
        let fl = self.label_width(self.folder_label, m);
        let ow = self.button_width(self.open_folder, m);
        put(self.folder_label, rect(ix, y, fl, button));
        put(
            self.folder_path,
            rect(
                ix + fl + gap,
                y,
                (iw - fl - ow - gap * 2).max(s(80)),
                button,
            ),
        );
        put(self.open_folder, rect(ix + iw - ow, y, ow, button));
        y += button + pad;
        put(self.other_group, rect(x, top, w, y - top));
        y += gap + s(2);

        // 4. Bottom status line + Refresh + Close
        let cw = self.button_width(self.close, m);
        let rw = self.button_width(self.refresh, m);
        let row = (line * 2).max(button);
        put(
            self.status,
            rect(x, y, (w - cw - rw - gap * 2).max(s(120)), row),
        );
        put(
            self.refresh,
            rect(x + w - cw - gap - rw, y + row - button, rw, button),
        );
        put(self.close, rect(x + w - cw, y + row - button, cw, button));
        y += row + margin;
        y
    }
}

fn text_width(font: HFONT, text: &str) -> i32 {
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: borrows the screen DC, measures text, restores the previous font, and releases the DC.
    unsafe {
        let dc = GetDC(None);
        let old = SelectObject(dc, font.into());
        let mut size = windows::Win32::Foundation::SIZE::default();
        let _ = GetTextExtentPoint32W(dc, &units, &mut size);
        SelectObject(dc, old);
        ReleaseDC(None, dc);
        size.cx
    }
}

/// System message font at one DPI.
pub struct Fonts {
    pub normal: HFONT,
    pub char_height: i32,
}

impl Fonts {
    pub fn new(dpi: u32) -> Fonts {
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: passes the valid structure and its size.
        let ok = unsafe {
            SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS.0,
                metrics.cbSize,
                Some(&mut metrics as *mut NONCLIENTMETRICSW as *mut c_void),
                0,
                dpi,
            )
        }
        .is_ok();
        let font = if ok {
            metrics.lfMessageFont
        } else {
            let mut font = LOGFONTW {
                lfHeight: -scale(12, dpi),
                ..Default::default()
            };
            for (dst, src) in font.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) {
                *dst = src;
            }
            font
        };
        // SAFETY: valid LOGFONTW.
        let normal = unsafe { CreateFontIndirectW(&font) };
        Fonts {
            normal,
            char_height: font.lfHeight.abs().max(scale(12, dpi)),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: controls receive a new font before this one is dropped.
        unsafe {
            let _ = DeleteObject(self.normal.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_CONTROLPARENT, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;

    use super::*;
    use crate::settings_ui;
    use ask_reason_core::color::ColorMode;
    use ask_reason_core::lang::Lang;

    #[test]
    fn preferred_height_fits_within_768px_work_area_in_both_languages() {
        let dpi = 96u32;
        let width = scale(740, dpi);
        // SAFETY: creates a hidden top-level host window and child controls on this thread, then destroys them.
        unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            let host = CreateWindowExW(
                WS_EX_CONTROLPARENT,
                w!("STATIC"),
                PCWSTR::null(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                width,
                500,
                None,
                None,
                Some(instance),
                None,
            )
            .expect("host window");
            let controls = Controls::create(host, instance).expect("controls");
            let fonts = Fonts::new(dpi);
            controls.set_font(fonts.normal);
            let m = Metrics {
                dpi,
                font: fonts.normal,
                char_height: fonts.char_height,
            };
            let mut frame = RECT::default();
            let _ = AdjustWindowRectExForDpi(
                &mut frame,
                WS_OVERLAPPEDWINDOW,
                false,
                WS_EX_CONTROLPARENT,
                dpi,
            );
            let frame_h = frame.bottom - frame.top;
            for lang in [Lang::En, Lang::Ja] {
                controls.set_texts(&settings_ui::texts(lang));
                controls
                    .set_color_presets(&settings_ui::color_preset_choices(lang, ColorMode::Normal));
                let outer_h = controls.preferred_height(width, &m) + frame_h;
                assert!(
                    outer_h <= 600,
                    "{lang:?}: preferred outer height {outer_h} exceeds compact 600px target (frame {frame_h})"
                );
            }
            let _ = DestroyWindow(host);
        }
    }
}
