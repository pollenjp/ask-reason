//! Adapted from op-reason (crates/op-reason-win/src/win/settings/window.rs).
//!
//! Native Win32 settings window (`ask-reason.exe __settings`):
//! - Single instance per logon session (`Local\ask-reason-settings-window`); a second launch brings the existing window
//!   to the front.
//! - Follows Windows Dark / Light app mode dynamically (`WM_SETTINGCHANGE` / `ImmersiveColorSet`).
//! - Per-monitor DPI aware (`WM_DPICHANGED`).
//! - Live EN / JA UI switching.
//! - Worker thread handles `settings.json` persistence, Start menu shortcut COM calls, color preview launch, and
//!   Explorer folder launch so the UI stays responsive.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ask_reason_core::app::{Platform, Shown};
use ask_reason_core::color::{
    self, ColorMode, ColorPreset, ColorRole, ColorSettings, ColorTheme, ModeColorConfig, Rgb,
};
use ask_reason_core::lang::{self, Lang};
use ask_reason_core::request::{
    Agent, Both, Caller, Display, Kind, Place, ReasonSource, Request, Trigger,
};
use ask_reason_core::settings::{
    self, GeneralSettings, LangSetting, StartMenuAct, StartMenuState, StartMenuStatus,
};
use ask_reason_core::sound::{self, Setting as SoundSetting, Sound};
use ask_reason_core::{log, time};
use windows::Win32::Foundation::{
    COLORREF, CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_ABANDONED,
    WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    COLOR_BTNFACE, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateSolidBrush, DeleteObject, FillRect,
    GetMonitorInfoW, GetSysColor, HBRUSH, HDC, InvalidateRect, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE,
    RedrawWindow, SetBkColor, SetTextColor,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED,
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, CreateMutexW, CreateProcessW, PROCESS_INFORMATION,
    STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::UI::Controls::Dialogs::{CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW};
use windows::Win32::UI::Controls::{
    DRAWITEMSTRUCT, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, IsWindowEnabled, SetFocus};
use windows::Win32::UI::Shell::{
    Common::COMDLG_FILTERSPEC, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
    FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, BN_CLICKED, CBN_SELCHANGE, CS_HREDRAW, CS_VREDRAW,
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EN_CHANGE,
    EN_KILLFOCUS, FindWindowW, GWLP_USERDATA, GetClientRect, GetCursorPos, GetMessageW,
    GetWindowLongPtrW, IDC_ARROW, IDOK, IsDialogMessageW, IsIconic, IsWindow, LoadCursorW,
    MB_ICONERROR, MB_OK, MINMAXINFO, MSG, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassExW, STN_CLICKED, SW_RESTORE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOZORDER,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow,
    TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED, WM_DRAWITEM,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_NCDESTROY, WM_SETTINGCHANGE, WM_SIZE, WNDCLASSEXW,
    WS_EX_CONTROLPARENT, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use super::controls::{self, Controls, Fonts, Metrics};
use super::{SETTINGS_COMMAND, shortcut, with_lock};
use crate::platform::Win;
use crate::settings_ui::{self, ids};
use crate::theme::Theme;
use crate::win::{icon, window as ask_window, wintheme};

/// Window class name used to find and foreground an already open settings window.
pub const CLASS_NAME: PCWSTR = w!("ask-reason-settings");
/// Named mutex held while the settings window process runs (one per logon session).
const ONE_WINDOW: &str = r"Local\ask-reason-settings-window";
const STYLE: WINDOW_STYLE = WS_OVERLAPPEDWINDOW;
const EX_STYLE: WINDOW_EX_STYLE = WS_EX_CONTROLPARENT;
const WIDTH: i32 = 740;
const MIN_WIDTH: i32 = 540;
const WM_APP_DONE: u32 = WM_APP + 1;

// Theme colors for the settings window.
const DARK_BG: Rgb = Rgb::hex(0x202020);
const DARK_SURFACE: Rgb = Rgb::hex(0x2b2b2b);
const DARK_TEXT: Rgb = Rgb::hex(0xf3f3f3);
const LIGHT_BG: Rgb = Rgb::hex(0xf3f3f3);

/// Brings an open settings window to the front, or spawns `ask-reason.exe __settings` detached without a console and
/// returns immediately.
pub fn launch() -> Result<(), String> {
    if let Some(hwnd) = find() {
        front(hwnd);
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| format!("ask-reason.exe: {e}"))?;
    let pid = start_detached(&exe)?;
    // SAFETY: allows the newly launched settings window to take foreground focus.
    unsafe {
        let _ = AllowSetForegroundWindow(pid);
    }
    Ok(())
}

fn start_detached(exe: &Path) -> Result<u32, String> {
    let app = HSTRING::from(exe.as_os_str());
    let dir = std::env::var("SystemRoot")
        .map(|r| format!("{r}\\System32"))
        .unwrap_or_else(|_| "C:\\Windows\\System32".to_owned());
    let dir_h = HSTRING::from(dir);
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut why = String::new();
    for flags in [
        CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB,
        CREATE_NO_WINDOW,
    ] {
        let mut line: Vec<u16> = format!("\"{}\" {SETTINGS_COMMAND}", exe.display())
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut info = PROCESS_INFORMATION::default();
        // SAFETY: strings and structs outlive CreateProcessW; no handles are inherited; returned handles are closed.
        let made = unsafe {
            CreateProcessW(
                &app,
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                flags,
                None,
                PCWSTR(dir_h.as_ptr()),
                &startup,
                &mut info,
            )
        };
        match made {
            Ok(()) => {
                // SAFETY: handles returned by CreateProcessW.
                unsafe {
                    let _ = CloseHandle(info.hThread);
                    let _ = CloseHandle(info.hProcess);
                }
                return Ok(info.dwProcessId);
            }
            Err(e) => why = e.message(),
        }
    }
    Err(format!("{}: {why}", exe.display()))
}

fn find() -> Option<HWND> {
    // SAFETY: static class name.
    unsafe { FindWindowW(CLASS_NAME, PCWSTR::null()) }
        .ok()
        .filter(|h| !h.is_invalid())
}

fn front(hwnd: HWND) {
    // SAFETY: window operations fail harmlessly if the window just closed.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

fn take_one_window() -> bool {
    // SAFETY: valid mutex name; handle stays open for the process lifetime when acquired, otherwise closed.
    unsafe {
        let Ok(h) = CreateMutexW(None, false, &HSTRING::from(ONE_WINDOW)) else {
            return true;
        };
        let r = WaitForSingleObject(h, 0);
        if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
            return true;
        }
        let _ = CloseHandle(h);
        false
    }
}

fn resolve_initial_lang() -> Lang {
    if let Some(v) = std::env::var(lang::ENV_LANG).ok().filter(|v| !v.is_empty()) {
        return Lang::from_code(&v);
    }
    sound::settings_path(true, &|k| std::env::var(k).ok())
        .and_then(|p| settings::load_general(&p).settings.lang)
        .unwrap_or(Lang::En)
}

/// Runs the settings window process until closed. Returns the exit code.
pub fn run() -> i32 {
    ask_window::set_dpi_awareness();
    let t0 = Instant::now();
    while !take_one_window() {
        if let Some(hwnd) = find() {
            front(hwnd);
            return 0;
        }
        if t0.elapsed() >= Duration::from_secs(10) {
            return 0;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let lang = resolve_initial_lang();
    match open(lang) {
        Ok(()) => 0,
        Err(e) => {
            let text = HSTRING::from(settings_ui::not_started(lang, &e.message()));
            // SAFETY: standalone error message box; strings outlive the call.
            unsafe {
                MessageBoxW(None, &text, w!("ask-reason"), MB_OK | MB_ICONERROR);
            }
            1
        }
    }
}

fn register_class(instance: HINSTANCE) -> windows::core::Result<()> {
    let (h_icon, h_icon_sm) = icon::load_app_icons(instance);
    // SAFETY: registers a window class with a static name and valid window procedure.
    unsafe {
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: h_icon,
            hIconSm: h_icon_sm,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as usize as *mut c_void),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
    }
    Ok(())
}

fn open(lang: Lang) -> windows::core::Result<()> {
    // SAFETY: apartment-threaded COM for shell file picker dialogs; window created and message loop run on this thread.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let classes = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        };
        let _ = InitCommonControlsEx(&classes);
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        register_class(instance)?;
        let dpi = GetDpiForSystem();
        let hwnd = CreateWindowExW(
            EX_STYLE,
            CLASS_NAME,
            &HSTRING::from(settings_ui::texts(lang).title),
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            controls::scale(WIDTH, dpi),
            controls::scale(480, dpi),
            None,
            None,
            Some(instance),
            None,
        )?;
        let app = Box::new(App::new(hwnd, instance, lang)?);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &*app as *const App as isize);
        app.start();
        let mut msg = MSG::default();
        loop {
            let got = GetMessageW(&mut msg, None, 0, 0).0;
            if got == 0 || got == -1 {
                break;
            }
            if IsDialogMessageW(hwnd, &msg).as_bool() {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop(app);
        if com.is_ok() {
            CoUninitialize();
        }
    }
    Ok(())
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: GWLP_USERDATA holds the boxed `App` from `open` until WM_NCDESTROY, and `App` outlives the window.
    unsafe {
        let app = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const App;
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        } else if let Some(app) = app.as_ref()
            && let Some(result) = app.handle(msg, wparam, lparam)
        {
            return result;
        }
        if msg == WM_DESTROY {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

/// Snapshot of every setting shown in the window.
#[derive(Clone, Default)]
struct Snapshot {
    general: GeneralSettings,
    sound: Option<SoundSetting>,
    colors: ColorSettings,
    start_menu: Option<StartMenuStatus>,
    folder: String,
    read_error: Option<String>,
}

/// Work items handled sequentially on the background worker thread.
enum Job {
    Load,
    SetLang(LangSetting),
    SetSound(SoundSetting),
    SetWinNotify(bool),
    SetColorPreset(ColorMode, ColorPreset),
    SetColorRole(ColorMode, ColorTheme, ColorRole, Option<Rgb>),
    ResetColorMode(ColorMode),
    PreviewColor {
        mode: ColorMode,
        lang: Lang,
        previous_id: Option<String>,
    },
    SetStartMenu(bool),
    OpenFolder,
}

struct Outcome {
    snapshot: Snapshot,
    message: Option<String>,
    error: Option<String>,
    preview_id: Option<String>,
}

fn read_snapshot() -> Snapshot {
    let path = sound::settings_path(true, &|k| std::env::var(k).ok());
    let folder = path
        .as_deref()
        .and_then(Path::parent)
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let (general, sound_loaded, colors_loaded) = match &path {
        Some(p) => (
            settings::load_general(p),
            sound::load_settings(p),
            color::load_colors(p),
        ),
        None => (Default::default(), Default::default(), Default::default()),
    };
    let start_menu = shortcut::act(StartMenuAct::Look).ok();
    let read_error = general.error.or(sound_loaded.error).or(colors_loaded.error);
    Snapshot {
        general: general.settings,
        sound: sound_loaded.setting,
        colors: colors_loaded.colors,
        start_menu,
        folder,
        read_error,
    }
}

fn settings_file() -> Result<PathBuf, String> {
    sound::settings_path(true, &|k| std::env::var(k).ok())
        .ok_or_else(|| "LOCALAPPDATA is not set".to_owned())
}

fn launch_preview(
    mode: ColorMode,
    lang: Lang,
    previous_id: Option<String>,
) -> Result<String, String> {
    if let Some(prev) = previous_id {
        Win.close(&prev);
    }
    let test_mode = mode == ColorMode::Test;
    let epoch = time::epoch_now();
    let id = log::new_id(&time::at(epoch));
    let reason = if test_mode {
        match lang {
            Lang::En => "Preview of ask-reason test-mode window colors (click header to expand)",
            Lang::Ja => "ask-reason テストモードのカラープレビュー (ヘッダーをクリックして展開)",
        }
    } else {
        match lang {
            Lang::En => "Preview of ask-reason window colors (click header to collapse)",
            Lang::Ja => {
                "ask-reason ウィンドウのカラープレビュー (ヘッダーをクリックして折りたたみ)"
            }
        }
    };
    let req = Request {
        v: ask_reason_core::request::VERSION,
        id: id.clone(),
        trigger: Trigger::Show,
        lang: lang.code().to_owned(),
        time: time::at(epoch).hms,
        epoch,
        kind: Kind::Uac,
        display: Display::Window,
        wait: false,
        timeout: ask_reason_core::request::WAIT_SECONDS,
        expire: 15,
        rule: Some("preview".to_owned()),
        ask: Both {
            en: "Administrator rights (UAC) — color preview".to_owned(),
            ja: "管理者の権限 (UAC) — カラープレビュー".to_owned(),
        },
        where_: Both {
            en: "In the middle of the screen (click the header bar to collapse or expand)."
                .to_owned(),
            ja: "画面の中央 (ヘッダー帯をクリックすると折りたたみ / 展開できます)。".to_owned(),
        },
        reason: Some(reason.to_owned()),
        reason_source: Some(ReasonSource::Option),
        caller: Caller {
            agent: Agent::Person,
            pid: None,
            session: None,
            terminal: None,
        },
        place: Place {
            cwd: super::data_dir()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
            repo: None,
            branch: None,
            distro: None,
        },
        command: "gsudo Restart-Service -Name Spooler".to_owned(),
        command_chars: 35,
        sound: Some("off".to_owned()),
        test_window: test_mode,
        lang_from_env: false,
        win_notify: Some(false),
    };
    match Win.show(&req, None) {
        Shown::Window | Shown::Toast => Ok(id),
        Shown::No(nw) => Err(nw.why(lang)),
    }
}

fn work(jobs: Receiver<Job>, done: Sender<Outcome>, hwnd: usize) {
    // SAFETY: multithreaded COM for IShellLinkW on the worker thread; uninitialized when the worker ends.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    for job in jobs {
        let mut message: Option<String> = None;
        let mut error: Option<String> = None;
        let mut preview_id: Option<String> = None;
        match job {
            Job::Load => {}
            Job::SetLang(setting) => {
                match settings_file().and_then(|p| with_lock(|| settings::save_lang(&p, setting))) {
                    Ok(()) => message = Some("saved".to_owned()),
                    Err(e) => error = Some(e),
                }
            }
            Job::SetSound(setting) => {
                match settings_file().and_then(|p| with_lock(|| sound::save_sound(&p, &setting))) {
                    Ok(()) => message = Some("saved".to_owned()),
                    Err(e) => error = Some(e),
                }
            }
            Job::SetWinNotify(on) => match settings_file()
                .and_then(|p| with_lock(|| settings::save_win_notify(&p, on)))
            {
                Ok(()) => message = Some("saved".to_owned()),
                Err(e) => error = Some(e),
            },
            Job::SetColorPreset(mode, preset) => {
                let res = settings_file().and_then(|p| {
                    with_lock(|| {
                        let loaded = color::load_colors(&p);
                        if let Some(e) = loaded.error {
                            return Err(e);
                        }
                        let mut cfg = loaded.colors;
                        cfg.mode_mut(mode).preset = preset;
                        color::save_colors(&p, &cfg)
                    })
                });
                match res {
                    Ok(()) => message = Some("saved".to_owned()),
                    Err(e) => error = Some(e),
                }
            }
            Job::SetColorRole(mode, theme, role, val) => {
                let res = settings_file().and_then(|p| {
                    with_lock(|| {
                        let loaded = color::load_colors(&p);
                        if let Some(e) = loaded.error {
                            return Err(e);
                        }
                        let mut cfg = loaded.colors;
                        cfg.mode_mut(mode).overrides_mut(theme).set(role, val);
                        color::save_colors(&p, &cfg)
                    })
                });
                match res {
                    Ok(()) => message = Some("saved".to_owned()),
                    Err(e) => error = Some(e),
                }
            }
            Job::ResetColorMode(mode) => {
                let res = settings_file().and_then(|p| {
                    with_lock(|| {
                        let loaded = color::load_colors(&p);
                        if let Some(e) = loaded.error {
                            return Err(e);
                        }
                        let mut cfg = loaded.colors;
                        *cfg.mode_mut(mode) = ModeColorConfig::default();
                        color::save_colors(&p, &cfg)
                    })
                });
                match res {
                    Ok(()) => message = Some("saved".to_owned()),
                    Err(e) => error = Some(e),
                }
            }
            Job::PreviewColor {
                mode,
                lang,
                previous_id,
            } => match launch_preview(mode, lang, previous_id) {
                Ok(id) => {
                    preview_id = Some(id);
                    message = Some("preview".to_owned());
                }
                Err(e) => error = Some(e),
            },
            Job::SetStartMenu(on) => {
                let act = if on {
                    StartMenuAct::Place
                } else {
                    StartMenuAct::Remove
                };
                match shortcut::act(act) {
                    Ok(_) => message = Some("saved".to_owned()),
                    Err(e) => error = Some(e),
                }
            }
            Job::OpenFolder => match super::open_folder() {
                Ok(_) => message = Some("folder".to_owned()),
                Err(e) => error = Some(e),
            },
        }
        // SAFETY: checks whether the settings window still exists.
        if !unsafe { IsWindow(Some(HWND(hwnd as *mut c_void))) }.as_bool() {
            continue;
        }
        let outcome = Outcome {
            snapshot: read_snapshot(),
            message,
            error,
            preview_id,
        };
        if done.send(outcome).is_err() {
            break;
        }
        // SAFETY: notifies the settings window on the UI thread; fails harmlessly if closed.
        unsafe {
            let _ = PostMessageW(
                Some(HWND(hwnd as *mut c_void)),
                WM_APP_DONE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
    if com.is_ok() {
        // SAFETY: pairs CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
}

/// Owned GDI brushes matching the current Dark/Light theme.
struct ThemeBrushes {
    theme: Theme,
    bg_rgb: Rgb,
    bg_color: COLORREF,
    surface_color: COLORREF,
    text_color: COLORREF,
    bg_brush: HBRUSH,
    surface_brush: HBRUSH,
}

impl ThemeBrushes {
    fn new(theme: Theme) -> ThemeBrushes {
        // SAFETY: creates solid GDI brushes deleted in Drop.
        unsafe {
            match theme {
                Theme::Dark => {
                    let bg_color = wintheme::colorref(DARK_BG);
                    let surface_color = wintheme::colorref(DARK_SURFACE);
                    let text_color = wintheme::colorref(DARK_TEXT);
                    ThemeBrushes {
                        theme,
                        bg_rgb: DARK_BG,
                        bg_color,
                        surface_color,
                        text_color,
                        bg_brush: CreateSolidBrush(bg_color),
                        surface_brush: CreateSolidBrush(surface_color),
                    }
                }
                Theme::Light => {
                    let bg_color = COLORREF(GetSysColor(COLOR_BTNFACE));
                    let surface_color = COLORREF(GetSysColor(COLOR_WINDOW));
                    let text_color = COLORREF(GetSysColor(COLOR_WINDOWTEXT));
                    ThemeBrushes {
                        theme,
                        bg_rgb: LIGHT_BG,
                        bg_color,
                        surface_color,
                        text_color,
                        bg_brush: CreateSolidBrush(bg_color),
                        surface_brush: CreateSolidBrush(surface_color),
                    }
                }
            }
        }
    }
}

impl Drop for ThemeBrushes {
    fn drop(&mut self) {
        // SAFETY: deletes brushes created in `ThemeBrushes::new`.
        unsafe {
            let _ = DeleteObject(self.bg_brush.into());
            let _ = DeleteObject(self.surface_brush.into());
        }
    }
}

struct App {
    hwnd: HWND,
    ui: Controls,
    fonts: RefCell<Fonts>,
    brushes: RefCell<ThemeBrushes>,
    dpi: Cell<u32>,
    lang: Cell<Lang>,
    snapshot: RefCell<Snapshot>,
    pending: Cell<usize>,
    color_mode: Cell<ColorMode>,
    color_theme: Cell<ColorTheme>,
    color_role: Cell<ColorRole>,
    color_hex_dirty: Cell<bool>,
    custom_colors: RefCell<[COLORREF; 16]>,
    preview_id: RefCell<Option<String>>,
    note: RefCell<Option<String>>,
    updating: Cell<bool>,
    focus: Cell<Option<HWND>>,
    jobs: RefCell<Option<Sender<Job>>>,
    done: Receiver<Outcome>,
    worker: RefCell<Option<JoinHandle<()>>>,
}

impl Drop for App {
    fn drop(&mut self) {
        self.jobs.borrow_mut().take();
        if let Some(worker) = self.worker.borrow_mut().take() {
            let _ = worker.join();
        }
    }
}

fn loword(value: usize) -> u16 {
    (value & 0xFFFF) as u16
}

fn hiword(value: usize) -> u16 {
    ((value >> 16) & 0xFFFF) as u16
}

impl App {
    fn new(hwnd: HWND, instance: HINSTANCE, lang: Lang) -> windows::core::Result<App> {
        // SAFETY: reads the window's DPI.
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        let ui = Controls::create(hwnd, instance)?;
        let fonts = Fonts::new(dpi);
        ui.set_font(fonts.normal);
        ui.set_texts(&settings_ui::texts(lang));
        ui.set_color_presets(&settings_ui::color_preset_choices(lang, ColorMode::Normal));

        let theme = wintheme::current();
        let brushes = ThemeBrushes::new(theme);
        wintheme::caption(hwnd, theme, brushes.bg_rgb);
        ui.apply_theme(theme);

        let initial_color_theme = theme.to_color_theme();
        controls::choose(ui.color_mode, 0);
        controls::choose(
            ui.color_theme,
            usize::from(initial_color_theme == ColorTheme::Light),
        );
        controls::choose(ui.color_role, 0);

        let (jobs, job_rx) = mpsc::channel();
        let (done_tx, done) = mpsc::channel();
        let target = hwnd.0 as usize;
        let worker = std::thread::Builder::new()
            .name("ask-reason-settings-worker".into())
            .spawn(move || work(job_rx, done_tx, target))
            .map_err(|_| windows::core::Error::from_thread())?;

        Ok(App {
            hwnd,
            ui,
            fonts: RefCell::new(fonts),
            brushes: RefCell::new(brushes),
            dpi: Cell::new(dpi),
            lang: Cell::new(lang),
            snapshot: RefCell::new(Snapshot::default()),
            pending: Cell::new(0),
            color_mode: Cell::new(ColorMode::Normal),
            color_theme: Cell::new(initial_color_theme),
            color_role: Cell::new(ColorRole::Background),
            color_hex_dirty: Cell::new(false),
            custom_colors: RefCell::new([COLORREF(0x00FF_FFFF); 16]),
            preview_id: RefCell::new(None),
            note: RefCell::new(None),
            updating: Cell::new(false),
            focus: Cell::new(None),
            jobs: RefCell::new(Some(jobs)),
            done,
            worker: RefCell::new(Some(worker)),
        })
    }

    fn start(&self) {
        self.send(Job::Load);
        let dpi = self.dpi.get();
        let width = controls::scale(WIDTH, dpi);
        let (w, h) = self.outer(width, self.ui.preferred_height(width, &self.metrics()));
        let area = work_area();
        let h = h.min(area.bottom - area.top);
        let x = area.left + ((area.right - area.left) - w).max(0) / 2;
        let y = area.top + ((area.bottom - area.top) - h).max(0) / 2;
        // SAFETY: positions and displays this window.
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(self.hwnd, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.hwnd);
        }
        self.arrange();
    }

    fn metrics(&self) -> Metrics {
        let fonts = self.fonts.borrow();
        Metrics {
            dpi: self.dpi.get(),
            font: fonts.normal,
            char_height: fonts.char_height,
        }
    }

    fn outer(&self, w: i32, h: i32) -> (i32, i32) {
        let mut r = RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        // SAFETY: `r` outlives the call.
        let _ = unsafe { AdjustWindowRectExForDpi(&mut r, STYLE, false, EX_STYLE, self.dpi.get()) };
        (r.right - r.left, r.bottom - r.top)
    }

    fn arrange(&self) {
        let mut client = RECT::default();
        // SAFETY: `client` outlives the call.
        let _ = unsafe { GetClientRect(self.hwnd, &mut client) };
        self.ui.arrange(
            client.right - client.left,
            client.bottom - client.top,
            &self.metrics(),
        );
    }

    fn handle(&self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_SIZE => {
                self.arrange();
                Some(LRESULT(0))
            }
            WM_GETMINMAXINFO => {
                let dpi = self.dpi.get();
                let narrowest = controls::scale(MIN_WIDTH, dpi);
                let need = self
                    .ui
                    .preferred_height(controls::scale(WIDTH, dpi), &self.metrics());
                let (w, h) = self.outer(narrowest, need);
                let area = work_area();
                let max_h = (area.bottom - area.top).max(controls::scale(320, dpi));
                // SAFETY: lparam points to the MINMAXINFO of this message.
                let info = unsafe { &mut *(lparam.0 as *mut MINMAXINFO) };
                info.ptMinTrackSize = POINT {
                    x: w,
                    y: h.min(max_h),
                };
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                self.on_dpi_changed(u32::from(hiword(wparam.0)), lparam);
                Some(LRESULT(0))
            }
            WM_SETTINGCHANGE if wintheme::changed(lparam) => {
                self.on_theme_changed();
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => {
                let dc = HDC(wparam.0 as *mut c_void);
                let mut rc = RECT::default();
                let brushes = self.brushes.borrow();
                // SAFETY: valid paint DC and owned brush.
                unsafe {
                    let _ = GetClientRect(self.hwnd, &mut rc);
                    FillRect(dc, &rc, brushes.bg_brush);
                }
                Some(LRESULT(1))
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let dc = HDC(wparam.0 as *mut c_void);
                let brushes = self.brushes.borrow();
                // SAFETY: valid DC of this message and owned brush.
                unsafe {
                    SetBkColor(dc, brushes.bg_color);
                    SetTextColor(dc, brushes.text_color);
                }
                Some(LRESULT(brushes.bg_brush.0 as isize))
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = HDC(wparam.0 as *mut c_void);
                let brushes = self.brushes.borrow();
                // SAFETY: valid DC of this message and owned brush.
                unsafe {
                    SetBkColor(dc, brushes.surface_color);
                    SetTextColor(dc, brushes.text_color);
                }
                Some(LRESULT(brushes.surface_brush.0 as isize))
            }
            WM_COMMAND => {
                self.on_command(loword(wparam.0), u32::from(hiword(wparam.0)));
                Some(LRESULT(0))
            }
            WM_DRAWITEM => {
                // SAFETY: lparam points to the DRAWITEMSTRUCT of this message.
                let item = unsafe { &*(lparam.0 as *const DRAWITEMSTRUCT) };
                if item.CtlID == u32::from(ids::COLOR_SWATCH) {
                    self.draw_color_swatch(item);
                    return Some(LRESULT(1));
                }
                None
            }
            WM_CLOSE => {
                self.flush_color_hex();
                None
            }
            WM_APP_DONE => {
                self.on_done();
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn on_theme_changed(&self) {
        let theme = wintheme::current();
        if theme == self.brushes.borrow().theme {
            return;
        }
        let brushes = ThemeBrushes::new(theme);
        wintheme::caption(self.hwnd, theme, brushes.bg_rgb);
        *self.brushes.borrow_mut() = brushes;
        self.ui.apply_theme(theme);
        // SAFETY: forces a full redraw of the window and all child controls with the new theme brushes.
        unsafe {
            let _ = RedrawWindow(
                Some(self.hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME,
            );
        }
    }

    fn on_dpi_changed(&self, dpi: u32, lparam: LPARAM) {
        self.dpi.set(dpi);
        let fonts = Fonts::new(dpi);
        self.ui.set_font(fonts.normal);
        *self.fonts.borrow_mut() = fonts;
        // SAFETY: lparam points to Windows' suggested rectangle.
        let r = unsafe { &*(lparam.0 as *const RECT) };
        // SAFETY: moves window to the suggested rectangle.
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        self.arrange();
    }

    fn texts(&self) -> settings_ui::Texts {
        settings_ui::texts(self.lang.get())
    }

    fn busy(&self) -> bool {
        self.pending.get() > 0
    }

    fn send(&self, job: Job) {
        let sent = self
            .jobs
            .borrow()
            .as_ref()
            .is_some_and(|jobs| jobs.send(job).is_ok());
        if !sent {
            return;
        }
        let first = !self.busy();
        self.pending.set(self.pending.get() + 1);
        if first {
            // SAFETY: queries focus on this thread.
            let focus = unsafe { GetFocus() };
            self.focus.set(Some(if focus.is_invalid() {
                self.ui.lang
            } else {
                focus
            }));
            for hwnd in self.ui.inputs() {
                controls::enable(hwnd, false);
            }
            controls::set_text(self.ui.status, self.texts().working);
        }
    }

    fn on_command(&self, id: u16, code: u32) {
        if self.updating.get() {
            return;
        }
        if id == ids::COLOR_HEX {
            match code {
                EN_CHANGE => self.color_hex_dirty.set(true),
                EN_KILLFOCUS => self.flush_color_hex(),
                _ => {}
            }
            return;
        }
        // Enter key in dialog mode sends IDOK; apply pending hex edits when typed.
        if id == IDOK.0 as u16 && code == BN_CLICKED {
            self.flush_color_hex();
            return;
        }
        if (code == BN_CLICKED || code == CBN_SELCHANGE)
            && !matches!(
                id,
                ids::COLOR_RESET_ROLE | ids::COLOR_RESET_MODE | ids::COLOR_PICK
            )
        {
            self.flush_color_hex();
        }
        match (id, code) {
            (ids::LANG, CBN_SELCHANGE) => {
                let setting = settings_ui::lang_from_index(controls::chosen(self.ui.lang));
                self.send(Job::SetLang(setting));
            }
            (ids::SOUND, CBN_SELCHANGE) => self.on_sound_choice(),
            (ids::SOUND_TEST, BN_CLICKED) => self.test_sound(),
            (ids::SOUND_BROWSE, BN_CLICKED) => self.browse_sound(),
            (ids::WIN_NOTIFY, BN_CLICKED) => {
                let on = controls::is_checked(self.ui.win_notify);
                self.send(Job::SetWinNotify(on));
            }
            (ids::COLOR_MODE, CBN_SELCHANGE) => {
                let mode = settings_ui::color_mode_from_index(controls::chosen(self.ui.color_mode));
                self.color_mode.set(mode);
                self.updating.set(true);
                self.ui
                    .set_color_presets(&settings_ui::color_preset_choices(self.lang.get(), mode));
                self.updating.set(false);
                self.sync_color_controls(&self.snapshot.borrow().colors);
            }
            (ids::COLOR_THEME, CBN_SELCHANGE) => {
                let theme =
                    settings_ui::color_theme_from_index(controls::chosen(self.ui.color_theme));
                self.color_theme.set(theme);
                self.sync_color_controls(&self.snapshot.borrow().colors);
            }
            (ids::COLOR_ROLE, CBN_SELCHANGE) => {
                let role = settings_ui::color_role_from_index(controls::chosen(self.ui.color_role));
                self.color_role.set(role);
                self.sync_color_controls(&self.snapshot.borrow().colors);
            }
            (ids::COLOR_PRESET, CBN_SELCHANGE) => {
                let mode = self.color_mode.get();
                let preset =
                    settings_ui::color_preset_from_index(controls::chosen(self.ui.color_preset));
                self.send(Job::SetColorPreset(mode, preset));
            }
            (ids::COLOR_PREVIEW, BN_CLICKED) => {
                let previous_id = self.preview_id.borrow_mut().take();
                self.send(Job::PreviewColor {
                    mode: self.color_mode.get(),
                    lang: self.lang.get(),
                    previous_id,
                });
            }
            (ids::COLOR_PICK, BN_CLICKED) | (ids::COLOR_SWATCH, STN_CLICKED) => self.pick_color(),
            (ids::COLOR_RESET_ROLE, BN_CLICKED) => {
                self.color_hex_dirty.set(false);
                self.send(Job::SetColorRole(
                    self.color_mode.get(),
                    self.color_theme.get(),
                    self.color_role.get(),
                    None,
                ));
            }
            (ids::COLOR_RESET_MODE, BN_CLICKED) => {
                self.color_hex_dirty.set(false);
                self.send(Job::ResetColorMode(self.color_mode.get()));
            }
            (ids::START_MENU, BN_CLICKED) => {
                let on = controls::is_checked(self.ui.start_menu);
                self.send(Job::SetStartMenu(on));
            }
            (ids::OPEN_FOLDER, BN_CLICKED) => {
                // SAFETY: user click grants foreground activation to Explorer.
                unsafe {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                }
                self.send(Job::OpenFolder);
            }
            (ids::REFRESH, BN_CLICKED) => self.send(Job::Load),
            (ids::CLOSE, BN_CLICKED) => {
                self.flush_color_hex();
                // SAFETY: destroys this window (Esc arrives here via IDCANCEL).
                let _ = unsafe { DestroyWindow(self.hwnd) };
            }
            _ => {}
        }
    }

    fn on_sound_choice(&self) {
        let index = controls::chosen(self.ui.sound);
        match settings_ui::sound_from_index(index) {
            Some(setting) => self.send(Job::SetSound(setting)),
            None => self.browse_sound(),
        }
    }

    fn browse_sound(&self) {
        let Some(path) = pick_wav_file(self.hwnd, self.texts().sound_wav_filter) else {
            self.updating.set(true);
            controls::choose(
                self.ui.sound,
                settings_ui::sound_index(self.snapshot.borrow().sound.as_ref()),
            );
            self.updating.set(false);
            return;
        };
        match SoundSetting::parse(&path) {
            Ok(setting) => self.send(Job::SetSound(setting)),
            Err(e) => {
                self.updating.set(true);
                controls::choose(
                    self.ui.sound,
                    settings_ui::sound_index(self.snapshot.borrow().sound.as_ref()),
                );
                self.updating.set(false);
                controls::set_text(self.ui.status, &e);
            }
        }
    }

    fn test_sound(&self) {
        let env_val = std::env::var(sound::ENV_SOUND).ok();
        let effective =
            settings_ui::sound_effective(env_val.as_deref(), self.snapshot.borrow().sound.as_ref());
        if effective == Sound::Off {
            return;
        }
        if let Sound::File(ref path) = effective
            && !Path::new(path).is_file()
        {
            controls::set_text(self.ui.status, self.texts().sound_test_failed);
            return;
        }
        crate::win::sound::play_async(&effective);
    }

    fn flush_color_hex(&self) {
        if !self.color_hex_dirty.replace(false) {
            return;
        }
        let raw = controls::text_of(self.ui.color_hex);
        let trimmed = raw.trim();
        let (mode, theme, role) = (
            self.color_mode.get(),
            self.color_theme.get(),
            self.color_role.get(),
        );
        let (_, current_hex, overridden) =
            settings_ui::color_effective(&self.snapshot.borrow().colors, mode, theme, role);
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
            if overridden {
                self.send(Job::SetColorRole(mode, theme, role, None));
            } else {
                self.sync_color_controls(&self.snapshot.borrow().colors);
            }
            return;
        }
        match Rgb::parse_hex(trimmed) {
            Ok(rgb) => {
                if rgb.to_hex() == current_hex && overridden {
                    return;
                }
                self.send(Job::SetColorRole(mode, theme, role, Some(rgb)));
            }
            Err(_) => {
                let line = self.texts().color_invalid_hex.to_owned();
                controls::set_text(self.ui.status, &line);
                *self.note.borrow_mut() = Some(line);
                self.sync_color_controls(&self.snapshot.borrow().colors);
            }
        }
    }

    fn pick_color(&self) {
        self.color_hex_dirty.set(false);
        let (mode, theme, role) = (
            self.color_mode.get(),
            self.color_theme.get(),
            self.color_role.get(),
        );
        let (rgb, _, _) =
            settings_ui::color_effective(&self.snapshot.borrow().colors, mode, theme, role);
        let initial = wintheme::colorref(rgb);
        let mut custom = *self.custom_colors.borrow();
        let mut cc = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: self.hwnd,
            rgbResult: initial,
            lpCustColors: custom.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN,
            ..Default::default()
        };
        // SAFETY: `cc` and `custom` remain valid across the modal dialog call.
        let picked = unsafe { ChooseColorW(&mut cc).as_bool() };
        *self.custom_colors.borrow_mut() = custom;
        if !picked {
            return;
        }
        let r = (cc.rgbResult.0 & 0xFF) as u8;
        let g = ((cc.rgbResult.0 >> 8) & 0xFF) as u8;
        let b = ((cc.rgbResult.0 >> 16) & 0xFF) as u8;
        self.send(Job::SetColorRole(mode, theme, role, Some(Rgb(r, g, b))));
    }

    fn sync_color_controls(&self, colors: &ColorSettings) {
        let (mode, theme, role) = (
            self.color_mode.get(),
            self.color_theme.get(),
            self.color_role.get(),
        );
        let (_, hex, overridden) = settings_ui::color_effective(colors, mode, theme, role);
        self.updating.set(true);
        controls::choose(
            self.ui.color_preset,
            settings_ui::color_preset_index(colors, mode),
        );
        controls::set_text(self.ui.color_hex, &hex);
        self.color_hex_dirty.set(false);
        self.updating.set(false);
        if !self.busy() {
            controls::enable(self.ui.color_reset_role, overridden);
            controls::enable(
                self.ui.color_reset_mode,
                settings_ui::color_mode_has_custom(colors, mode),
            );
        }
        // SAFETY: invalidates the swatch control so WM_DRAWITEM repaints it.
        unsafe {
            let _ = InvalidateRect(Some(self.ui.color_swatch), None, false);
        }
    }

    fn draw_color_swatch(&self, item: &DRAWITEMSTRUCT) {
        let (rgb, _, _) = settings_ui::color_effective(
            &self.snapshot.borrow().colors,
            self.color_mode.get(),
            self.color_theme.get(),
            self.color_role.get(),
        );
        let color = wintheme::colorref(rgb);
        // SAFETY: DC and rectangle belong to WM_DRAWITEM; brush is deleted immediately.
        unsafe {
            let brush = CreateSolidBrush(color);
            FillRect(item.hDC, &item.rcItem, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    fn on_done(&self) {
        let mut last: Option<Outcome> = None;
        while let Ok(outcome) = self.done.try_recv() {
            self.pending.set(self.pending.get().saturating_sub(1));
            if let Some(id) = outcome.preview_id.clone() {
                *self.preview_id.borrow_mut() = Some(id);
            }
            last = Some(outcome);
        }
        if !self.busy()
            && let Some(outcome) = last
        {
            self.apply_outcome(outcome);
        }
    }

    fn apply_outcome(&self, outcome: Outcome) {
        let env_lang = std::env::var(lang::ENV_LANG).ok().filter(|v| !v.is_empty());
        let effective_lang = lang::resolve_with_saved(outcome.snapshot.general.lang, &|k| {
            (k == lang::ENV_LANG).then(|| env_lang.clone()).flatten()
        });
        if effective_lang != self.lang.get() {
            self.lang.set(effective_lang);
            let t = settings_ui::texts(effective_lang);
            self.ui.set_texts(&t);
            self.ui
                .set_color_presets(&settings_ui::color_preset_choices(
                    effective_lang,
                    self.color_mode.get(),
                ));
            // SAFETY: updates the window title.
            let _ = unsafe { SetWindowTextW(self.hwnd, &HSTRING::from(t.title)) };
            self.arrange();
        }
        let t = settings_ui::texts(effective_lang);
        let env_sound = std::env::var(sound::ENV_SOUND).ok();

        self.updating.set(true);
        controls::choose(
            self.ui.lang,
            settings_ui::lang_index(outcome.snapshot.general.lang),
        );
        controls::choose(
            self.ui.sound,
            settings_ui::sound_index(outcome.snapshot.sound.as_ref()),
        );
        controls::set_text(
            self.ui.sound_path,
            &settings_ui::sound_path_text(
                effective_lang,
                env_sound.as_deref(),
                outcome.snapshot.sound.as_ref(),
                |p| Path::new(p).is_file(),
            ),
        );
        controls::set_checked(
            self.ui.win_notify,
            outcome.snapshot.general.win_notify.unwrap_or(true),
        );
        controls::set_checked(
            self.ui.start_menu,
            outcome
                .snapshot
                .start_menu
                .as_ref()
                .is_some_and(|s| s.state.is_on()),
        );
        controls::set_text(self.ui.folder_path, &outcome.snapshot.folder);

        let mut status_parts: Vec<String> = Vec::new();
        if let Some(n) = self.note.take() {
            status_parts.push(n);
        }
        if let Some(err) = outcome.error.or(outcome.snapshot.read_error.clone()) {
            status_parts.push(err);
        } else if let Some(msg) = outcome.message.as_deref() {
            match msg {
                "saved" => status_parts.push(t.saved.to_owned()),
                "preview" => status_parts.push(t.preview_opened.to_owned()),
                "folder" => status_parts.push(t.folder_opened.to_owned()),
                other => status_parts.push(other.to_owned()),
            }
        }
        if let Some(env_l) = env_lang
            && outcome.snapshot.general.lang.is_some()
        {
            status_parts.push(match effective_lang {
                Lang::En => format!("ASK_REASON_LANG={env_l} overrides the saved language."),
                Lang::Ja => {
                    format!("環境変数 ASK_REASON_LANG={env_l} が保存済み言語より優先されています。")
                }
            });
        }
        if let Some(st) = outcome.snapshot.start_menu.as_ref()
            && let Some(note) = settings_ui::start_menu_status_note(effective_lang, st)
        {
            status_parts.push(note);
        }
        controls::set_text(self.ui.status, &status_parts.join(" "));
        self.updating.set(false);

        *self.snapshot.borrow_mut() = outcome.snapshot;
        self.enable_all(env_sound.as_deref());
        self.sync_color_controls(&self.snapshot.borrow().colors);
    }

    fn enable_all(&self, env_sound: Option<&str>) {
        for hwnd in self.ui.inputs() {
            controls::enable(hwnd, true);
        }
        let snap = self.snapshot.borrow();
        controls::enable(
            self.ui.sound_test,
            settings_ui::sound_can_test(env_sound, snap.sound.as_ref()),
        );
        if let Some(st) = snap.start_menu.as_ref()
            && matches!(st.state, StartMenuState::Foreign(_))
        {
            controls::enable(self.ui.start_menu, false);
        }
        drop(snap);
        if let Some(focus) = self.focus.take() {
            // SAFETY: restores focus to the control that had it before the job began.
            unsafe {
                let to = if IsWindowEnabled(focus).as_bool() {
                    focus
                } else {
                    self.ui.refresh
                };
                let _ = SetFocus(Some(to));
            }
        }
    }
}

fn pick_wav_file(owner: HWND, filter_name: &str) -> Option<String> {
    let name = HSTRING::from(filter_name);
    let spec = HSTRING::from("*.wav");
    let filters = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(name.as_ptr()),
        pszSpec: PCWSTR(spec.as_ptr()),
    }];
    // SAFETY: apartment-threaded COM initialized in `open`; strings outlive SetFileTypes; returned path is freed.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog
            .SetOptions(options | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST)
            .ok()?;
        dialog.SetFileTypes(&filters).ok()?;
        dialog.Show(Some(owner)).ok()?;
        let item = dialog.GetResult().ok()?;
        let path = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const c_void));
        text
    }
}

fn work_area() -> RECT {
    let mut point = POINT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: stack structures outlive the calls.
    unsafe {
        let _ = GetCursorPos(&mut point);
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTOPRIMARY);
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            return info.rcWork;
        }
    }
    RECT {
        left: 0,
        top: 0,
        right: 1024,
        bottom: 768,
    }
}
