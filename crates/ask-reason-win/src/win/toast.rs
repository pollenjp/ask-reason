//! The toast: a small card at the top left of the screen where the person works, for four seconds, under the toasts
//! already there (the cards of op-reason's toasts are the model). It says what will be asked, the reason, and who asks
//! where, in the colors and fonts of the window. It never takes the focus, lets clicks and the pointer through, is
//! always on top and stays out of the taskbar; a bar at its bottom shows the time it has left.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use ask_reason_core::request::{Kind, Request, TOAST_MS};
use ask_reason_core::view;
use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1CreateFactory, ID2D1DCRenderTarget,
    ID2D1Factory,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetWindowLongPtrW, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA, MA_NOACTIVATE, RegisterClassExW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes,
    SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WM_ERASEBKGND,
    WM_MOUSEACTIVATE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, Result, w};
use windows_numerics::Vector2;

use super::events::Events;
use super::window::{color, format, locale, pump};
use super::{icon, screen, stack, wintheme};
use crate::placement::{self, Corner};
use crate::theme::{self, ColorMode, ColorSettings, Theme};

pub const CLASS_NAME: PCWSTR = w!("ask-reason-toast");
const EX_STYLE: WINDOW_EX_STYLE = WINDOW_EX_STYLE(
    WS_EX_LAYERED.0
        | WS_EX_TRANSPARENT.0
        | WS_EX_NOACTIVATE.0
        | WS_EX_TOOLWINDOW.0
        | WS_EX_TOPMOST.0,
);
// A card (DIPs).
const CARD_W: f32 = 320.0;
const CARD_H: f32 = 76.0;
const EDGE: f32 = 12.0;
const GAP: f32 = 8.0;
const RADIUS: f32 = 6.0;
const TEXT_X: f32 = 38.0;
const TEXT_W: f32 = CARD_W - TEXT_X - 12.0;
const LINE_TOPS: [f32; 3] = [9.0, 28.0, 45.0];
const BAR_H: f32 = 3.0;
/// Seen through a little: 235 of 255.
const ALPHA: u8 = 235;
const FRAME_TIMER: usize = 1;

struct State {
    d2d: ID2D1Factory,
    target: Option<ID2D1DCRenderTarget>,
    lines: [IDWriteTextLayout; 3],
    kind: Kind,
    theme: Theme,
    colors: ColorSettings,
    test_mode: bool,
    dpi: u32,
    since: Instant,
}

/// One line of text, cut with `…` at the card's width.
fn one_line(dw: &IDWriteFactory, fmt: &IDWriteTextFormat, s: &str) -> Result<IDWriteTextLayout> {
    let wide: Vec<u16> = s.encode_utf16().collect();
    // SAFETY: DirectWrite copies the text; the trimming sign is made for this format.
    unsafe {
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let layout = dw.CreateTextLayout(&wide, fmt, TEXT_W, 20.0)?;
        let sign = dw.CreateEllipsisTrimmingSign(fmt)?;
        layout.SetTrimming(
            &DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            },
            &sign,
        )?;
        Ok(layout)
    }
}

fn rounded(left: f32, top: f32, right: f32, bottom: f32, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left,
            top,
            right,
            bottom,
        },
        radiusX: r,
        radiusY: r,
    }
}

impl State {
    fn render(&mut self, hwnd: HWND, hdc: windows::Win32::Graphics::Gdi::HDC) -> Result<()> {
        if self.target.is_none() {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: self.dpi as f32,
                dpiY: self.dpi as f32,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            // SAFETY: the properties live across the call.
            self.target = Some(unsafe { self.d2d.CreateDCRenderTarget(&props)? });
        }
        let Some(t) = self.target.clone() else {
            return Ok(());
        };
        let mut rc = RECT::default();
        // SAFETY: valid window handle, its paint DC and out parameters.
        if unsafe { GetClientRect(hwnd, &mut rc).and_then(|()| t.BindDC(hdc, &rc)) }.is_err() {
            self.target = None;
            return Ok(());
        }
        let mode = if self.test_mode {
            ColorMode::Test
        } else {
            ColorMode::Normal
        };
        let p = theme::resolve_palette(&self.colors, mode, self.theme);
        let mark = match self.kind {
            Kind::Uac => p.caution,
            Kind::Other => p.secondary,
            _ => p.accent,
        };
        let left =
            1.0 - (self.since.elapsed().as_millis() as f32 / TOAST_MS as f32).clamp(0.0, 1.0);
        // SAFETY: brushes of this target, then drawing between BeginDraw and EndDraw.
        unsafe {
            let bg = t.CreateSolidColorBrush(&color(p.surface, 1.0), None)?;
            let line = t.CreateSolidColorBrush(&color(p.line, 1.0), None)?;
            let text = t.CreateSolidColorBrush(&color(p.text, 1.0), None)?;
            let second = t.CreateSolidColorBrush(&color(p.secondary, 1.0), None)?;
            let accent = t.CreateSolidColorBrush(&color(mark, 1.0), None)?;
            t.BeginDraw();
            t.Clear(Some(&color(p.surface, 1.0)));
            t.FillRoundedRectangle(&rounded(0.0, 0.0, CARD_W, CARD_H, RADIUS), &bg);
            t.DrawRoundedRectangle(
                &rounded(0.5, 0.5, CARD_W - 0.5, CARD_H - 0.5, RADIUS),
                &line,
                1.0,
                None,
            );
            t.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: 19.0, Y: 19.0 },
                    radiusX: 8.0,
                    radiusY: 8.0,
                },
                &accent,
            );
            for (i, l) in self.lines.iter().enumerate() {
                let brush = if i == 2 { &second } else { &text };
                t.DrawTextLayout(
                    Vector2 {
                        X: TEXT_X,
                        Y: LINE_TOPS[i],
                    },
                    l,
                    brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            t.FillRectangle(
                &D2D_RECT_F {
                    left: 0.0,
                    top: CARD_H - BAR_H,
                    right: CARD_W * left,
                    bottom: CARD_H,
                },
                &accent,
            );
            if t.EndDraw(None, None).is_err() {
                self.target = None;
            }
        }
        Ok(())
    }
}

fn register_class() -> Result<()> {
    static DONE: OnceLock<bool> = OnceLock::new();
    if DONE.get().is_some() {
        return Ok(());
    }
    // SAFETY: registering a window class with a static name and a valid window procedure.
    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let (h_icon, h_icon_sm) = icon::load_app_icons(hinstance.into());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            hIcon: h_icon,
            hIconSm: h_icon_sm,
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            let e = windows::core::Error::from_thread();
            if e.code() != ERROR_CLASS_ALREADY_EXISTS.to_hresult() {
                return Err(e);
            }
        }
    }
    let _ = DONE.set(true);
    Ok(())
}

fn px(dip: f32, dpi: u32) -> i32 {
    (dip * dpi as f32 / 96.0).round() as i32
}

/// Shows the toast of `req` for four seconds (less when its close event comes). Sets the ready event once it is up.
pub fn run(req: &Request, ev: &Events) -> Result<()> {
    register_class()?;
    let lang = req.lang();
    let t = view::toast(req, lang);
    // SAFETY: factories and text layouts with valid arguments; the state pointer is handed to the window and freed after
    // it is destroyed.
    unsafe {
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let loc = locale(lang);
        let bold = format(&dw, DWRITE_FONT_WEIGHT_BOLD, 12.0, &loc)?;
        let body = format(&dw, DWRITE_FONT_WEIGHT_NORMAL, 12.0, &loc)?;
        let small = format(&dw, DWRITE_FONT_WEIGHT_NORMAL, 11.0, &loc)?;
        let lines = [
            one_line(&dw, &bold, &t.line1)?,
            one_line(&dw, &body, &t.line2)?,
            one_line(&dw, &small, &t.line3)?,
        ];
        let screen = screen::of_foreground();
        let dpi = screen.dpi;
        let theme = wintheme::current();
        let colors = theme::load_settings();
        let test_mode = req.test_window;
        let mode = if test_mode {
            ColorMode::Test
        } else {
            ColorMode::Normal
        };
        let caption_bg = theme::resolve_palette(&colors, mode, theme).surface;
        let state = Box::into_raw(Box::new(State {
            d2d,
            target: None,
            lines,
            kind: req.kind,
            theme,
            colors,
            test_mode,
            dpi,
            since: Instant::now(),
        }));
        let (w, h) = (px(CARD_W, dpi), px(CARD_H, dpi));
        let lock = stack::lock();
        let others = stack::others(CLASS_NAME, screen.work);
        let work = placement::Rect {
            left: screen.work.left,
            top: screen.work.top,
            right: screen.work.right,
            bottom: screen.work.bottom,
        };
        let (x, y) = placement::spot(
            work,
            (w, h),
            &others,
            Corner::TopLeft,
            px(EDGE, dpi),
            px(GAP, dpi),
        );
        let hinstance = GetModuleHandleW(None)?;
        let title = HSTRING::from(t.window_title.as_str());
        let hwnd = match CreateWindowExW(
            EX_STYLE,
            CLASS_NAME,
            &title,
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinstance.into()),
            Some(state as *const c_void),
        ) {
            Ok(h) => h,
            Err(e) => {
                drop(Box::from_raw(state));
                return Err(e);
            }
        };
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), ALPHA, LWA_ALPHA);
        wintheme::caption(hwnd, theme, caption_bg);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        // the first frame now: the toast shows its texts before the ready event is set
        let _ = UpdateWindow(hwnd);
        drop(lock);
        let _ = SetTimer(Some(hwnd), FRAME_TIMER, 100, None);
        ev.ready.set();
        let end = Instant::now() + Duration::from_millis(TOAST_MS);
        while Instant::now() < end && !ev.close.is_set() {
            pump();
            std::thread::sleep(Duration::from_millis(30));
        }
        let _ = DestroyWindow(hwnd);
        drop(Box::from_raw(state));
    }
    Ok(())
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: GWLP_USERDATA holds the State pointer from WM_NCCREATE until WM_NCDESTROY.
    unsafe {
        if msg == WM_NCCREATE {
            let cs = &*(lparam.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        match msg {
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let _ = (*ptr).render(hwnd, hdc);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == FRAME_TIMER => {
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
