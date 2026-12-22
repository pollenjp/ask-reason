//! The window, drawn with Direct2D and DirectWrite (the drawing, the fonts, the frame and the handling of the mouse are
//! adapted from op-reason, crates/op-reason-win/src/win/window.rs): at the top right of the work area of the screen
//! where the person works, under the windows of ask-reason already there, always on top, never takes the focus by
//! itself, not in the taskbar. It draws the [`View`] of a request: a header with a mark of what is asked, the reason as
//! the largest text, a band with what will be asked and where that screen usually comes, the caller, chips for the
//! repository and the directory, the command in a monospace box, the red line, and, while it waits, a bar with the
//! seconds left and the buttons Continue and Stop. Its colors follow Windows' app mode, dark or light, also when it
//! changes while the window is open.
//!
//! A press and a release on the same button is the answer; a button takes no press for a moment after it appears. The
//! window never activates itself (also not on a click), and has no default button: a key typed elsewhere never reaches
//! it. A window taller than its screen's work area draws its reason smaller, then cuts the command's box.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use ask_reason_core::lang::Lang;
use ask_reason_core::request::{Kind, Request};
use ask_reason_core::view::{self, ChipKind, View};
use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_IGNORE, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_DASH_STYLE_DASH, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE,
    D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_METRICS,
    DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteFontCollection, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, ScreenToClient, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, EndMenu, GWLP_USERDATA, GetClientRect, GetCursorPos, GetWindowLongPtrW,
    GetWindowRect, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND, KillTimer, LoadCursorW,
    MA_NOACTIVATE, MSG, PM_REMOVE, PeekMessageW, RegisterClassExW, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetCursor, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_NCCREATE, WM_NCDESTROY,
    WM_PAINT, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_SYSMENU,
};
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};
use windows_numerics::Vector2;

use super::{icon, screen, stack, wintheme};
use crate::placement::{self, Corner};
use crate::theme::{self, ColorMode, ColorSettings, Palette, Rgb, Theme};

// The frame and the margins (DIPs).
pub const OUTER_WIDTH: f32 = 500.0;
const PAD_LEFT: f32 = 16.0;
const PAD_RIGHT: f32 = 16.0;
const HEADER_PAD_Y: f32 = 12.0;
/// Below the buttons: the tests click `BUTTON_H / 2 + PAD_BOTTOM` DIPs above the client area's bottom.
pub const PAD_BOTTOM: f32 = 12.0;
const SCREEN_MARGIN: f32 = 16.0;
/// Between two windows of the column.
const STACK_GAP: f32 = 8.0;
const SECTION_GAP: f32 = 12.0;
// The header strip and accordion toggle.
const TILE: f32 = 28.0;
const TILE_RADIUS: f32 = 7.0;
const TILE_GAP: f32 = 10.0;
const BADGE_H: f32 = 20.0;
const BADGE_PAD_X: f32 = 7.0;
const BADGE_RADIUS: f32 = 5.0;
const BADGE_GAP: f32 = 6.0;
const CHEVRON_SIZE: f32 = 24.0;
const CHEVRON_RADIUS: f32 = 6.0;
const CHEVRON_GAP: f32 = 8.0;
const COLLAPSED_MIN_H: f32 = 64.0;
// Font sizes (DIPs).
const TITLE_SIZE: f32 = 14.0;
const REASON_SIZE: f32 = 17.0;
const REASON_SMALL_SIZE: f32 = 14.0;
const CODE_SIZE: f32 = 12.0;
// Chips.
const CHIP_H: f32 = 24.0;
const CHIP_PAD: f32 = 9.0;
const CHIP_MARK: f32 = 16.0;
const CHIP_GAP: f32 = 6.0;
// The command's box.
const CODE_PAD_X: f32 = 10.0;
const CODE_PAD_Y: f32 = 8.0;
const CODE_RADIUS: f32 = 6.0;
/// The most lines of the command shown before it is cut (more when the screen is tall enough is not needed).
const CODE_LINES: f32 = 8.0;
// The band.
const BAND_PAD_X: f32 = 10.0;
const BAND_PAD_Y: f32 = 8.0;
const BAND_RADIUS: f32 = 8.0;
const SKETCH: (f32, f32) = (64.0, 46.0);
// The buttons: a fixed width, from the right, so that their places do not depend on the language.
pub const BUTTON_W: f32 = 110.0;
pub const BUTTON_H: f32 = 30.0;
pub const BUTTON_GAP: f32 = 8.0;
const BUTTON_RADIUS: f32 = 6.0;
const BAR_H: f32 = 4.0;
/// A press on a button within this time after the buttons appeared does not count (a click meant for what was there).
const BUTTON_ARMING: Duration = Duration::from_millis(400);
const NO_WRAP: f32 = 10_000.0;

pub const CLASS_NAME: PCWSTR = w!("ask-reason-window");
/// Redraws the seconds left and breaks a modal loop (moving the window) when the window has to close.
const TICK_TIMER: usize = 1;
const TICK_MS: u32 = 250;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0);
const EX_STYLE: WINDOW_EX_STYLE =
    WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0);

/// A rectangle in DIPs of the client area.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rect {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Rect {
    fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

/// The answer of a window that waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Continue,
    Stop,
}

/// A color of Direct2D at `alpha`.
pub fn color(c: Rgb, alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from(c.0) / 255.0,
        g: f32::from(c.1) / 255.0,
        b: f32::from(c.2) / 255.0,
        a: alpha,
    }
}

/// A role of the palette, resolved at each draw: the theme may change while the window is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ink {
    HeaderBg,
    Text,
    Secondary,
    Tertiary,
    Surface,
    Line,
    CodeBg,
    CodeBorder,
    CodeText,
    Accent,
    OnAccent,
    Caution,
    OnCaution,
    Critical,
    Success,
    BandBg,
    BandBorder,
    BandTitle,
    BandText,
    PicScreen,
    PicFrame,
    PicWindow,
    TestPillBg,
    TestPillFg,
}

impl Ink {
    const ALL: [Ink; 24] = [
        Ink::HeaderBg,
        Ink::Text,
        Ink::Secondary,
        Ink::Tertiary,
        Ink::Surface,
        Ink::Line,
        Ink::CodeBg,
        Ink::CodeBorder,
        Ink::CodeText,
        Ink::Accent,
        Ink::OnAccent,
        Ink::Caution,
        Ink::OnCaution,
        Ink::Critical,
        Ink::Success,
        Ink::BandBg,
        Ink::BandBorder,
        Ink::BandTitle,
        Ink::BandText,
        Ink::PicScreen,
        Ink::PicFrame,
        Ink::PicWindow,
        Ink::TestPillBg,
        Ink::TestPillFg,
    ];

    fn rgb(self, p: &Palette) -> Rgb {
        match self {
            Ink::HeaderBg => p.header_bg,
            Ink::Text => p.text,
            Ink::Secondary => p.secondary,
            Ink::Tertiary => p.tertiary,
            Ink::Surface => p.surface,
            Ink::Line => p.line,
            Ink::CodeBg => p.code_bg,
            Ink::CodeBorder => p.code_border,
            Ink::CodeText => p.code_text,
            Ink::Accent => p.accent,
            Ink::OnAccent => p.on_accent,
            Ink::Caution => p.caution,
            Ink::OnCaution => p.on_caution,
            Ink::Critical => p.critical,
            Ink::Success => p.success,
            Ink::BandBg => p.band_bg,
            Ink::BandBorder => p.band_border,
            Ink::BandTitle => p.band_title,
            Ink::BandText => p.band_text,
            Ink::PicScreen => p.pic_screen,
            Ink::PicFrame => p.pic_frame,
            Ink::PicWindow => p.pic_window,
            Ink::TestPillBg => p.test_pill_bg,
            Ink::TestPillFg => p.test_pill_fg,
        }
    }
}

/// A text laid out at its place.
struct Label {
    layout: IDWriteTextLayout,
    x: f32,
    y: f32,
    ink: Ink,
    /// Ranges in other inks (UTF-16 units), set at each draw with that draw's brushes.
    tints: Vec<(u32, u32, Ink)>,
    /// Drawn inside this rectangle only (the command's box when it is cut).
    clip: Option<Rect>,
}

/// A shape, drawn before the texts.
enum Part {
    Box {
        r: Rect,
        radius: f32,
        fill: Option<(Ink, f32)>,
        stroke: Option<(Ink, f32)>,
    },
    Dot {
        cx: f32,
        cy: f32,
        r: f32,
        fill: Option<Ink>,
        stroke: Option<(Ink, f32)>,
    },
    Line {
        a: (f32, f32),
        b: (f32, f32),
        ink: Ink,
        width: f32,
    },
}

/// A button: what it answers, where it is, its label.
struct ButtonAt {
    answer: Answer,
    rect: Rect,
    label: Label,
}

/// The countdown text (omitted while collapsed).
struct CountdownText {
    x: f32,
    y: f32,
    w: f32,
    /// The line with `{0}` for the seconds.
    template: String,
}

/// The countdown: its bar, and where the line of the seconds left goes (laid out again each second).
struct CountdownAt {
    bar: Rect,
    rounded: bool,
    text: Option<CountdownText>,
}

/// What a mouse click hits inside the client area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hit {
    Header,
    Button(usize),
}

/// Everything the window draws.
struct Layout {
    parts: Vec<Part>,
    labels: Vec<Label>,
    buttons: Vec<ButtonAt>,
    countdown: Option<CountdownAt>,
    /// The clickable accordion header strip.
    header_rect: Rect,
    /// The toggle chevron box inside the header strip (for press feedback).
    chevron_rect: Rect,
    /// The client area's height (DIPs).
    height: f32,
    /// The height of the command's text.
    code_h: f32,
}

/// What a window that would be taller than the work area gives up.
#[derive(Clone, Copy, PartialEq)]
enum Fit {
    Full,
    SmallReason,
    /// The reason smaller and the command cut to this height.
    CutCode(f32),
}

/// The text formats.
struct Fonts {
    dw: IDWriteFactory,
    title: IDWriteTextFormat,
    reason: IDWriteTextFormat,
    reason_small: IDWriteTextFormat,
    f12: IDWriteTextFormat,
    f12b: IDWriteTextFormat,
    f11: IDWriteTextFormat,
    f10: IDWriteTextFormat,
    f10b: IDWriteTextFormat,
    m12: IDWriteTextFormat,
}

impl Fonts {
    fn new(dw: IDWriteFactory, lang: Lang) -> Result<Fonts> {
        let loc = locale(lang);
        let mono = mono_family(&dw);
        let normal = DWRITE_FONT_WEIGHT_NORMAL;
        let bold = DWRITE_FONT_WEIGHT_BOLD;
        Ok(Fonts {
            title: format(&dw, bold, TITLE_SIZE, &loc)?,
            reason: format(&dw, bold, REASON_SIZE, &loc)?,
            reason_small: format(&dw, bold, REASON_SMALL_SIZE, &loc)?,
            f12: format(&dw, normal, 12.0, &loc)?,
            f12b: format(&dw, bold, 12.0, &loc)?,
            f11: format(&dw, normal, 11.0, &loc)?,
            f10: format(&dw, normal, 10.0, &loc)?,
            f10b: format(&dw, bold, 10.5, &loc)?,
            m12: format_in(&dw, mono, normal, CODE_SIZE, &loc)?,
            dw,
        })
    }

    /// One single line of text in `fmt`, cut with `…` at `max_w`.
    fn one_line(
        &self,
        fmt: &IDWriteTextFormat,
        s: &str,
        max_w: f32,
    ) -> Result<(IDWriteTextLayout, f32, f32)> {
        let wide: Vec<u16> = s.encode_utf16().collect();
        // SAFETY: DirectWrite copies the text; the trimming sign is made for this format; out parameters on the stack.
        unsafe {
            let layout = self.dw.CreateTextLayout(&wide, fmt, max_w.max(1.0), 40.0)?;
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let sign = self.dw.CreateEllipsisTrimmingSign(fmt)?;
            layout.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                },
                &sign,
            )?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((
                layout,
                m.widthIncludingTrailingWhitespace.min(max_w.max(1.0)),
                m.height,
            ))
        }
    }

    /// A text laid out in `fmt`, wrapped at `max_w`: the layout, its width and height.
    fn text(
        &self,
        fmt: &IDWriteTextFormat,
        s: &str,
        max_w: f32,
    ) -> Result<(IDWriteTextLayout, f32, f32)> {
        let wide: Vec<u16> = s.encode_utf16().collect();
        // SAFETY: DirectWrite copies the text; the out parameter lives on the stack.
        unsafe {
            let layout = self
                .dw
                .CreateTextLayout(&wide, fmt, max_w.max(1.0), f32::MAX)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((layout, m.widthIncludingTrailingWhitespace, m.height))
        }
    }

    /// [`Fonts::text`] no taller than `max_h`, its last line ending with `…` when it is cut.
    fn cut_text(
        &self,
        fmt: &IDWriteTextFormat,
        s: &str,
        max_w: f32,
        max_h: f32,
    ) -> Result<(IDWriteTextLayout, f32, f32)> {
        let wide: Vec<u16> = s.encode_utf16().collect();
        // SAFETY: DirectWrite copies the text; the trimming sign is made for this format; out parameters on the stack.
        unsafe {
            let layout = self
                .dw
                .CreateTextLayout(&wide, fmt, max_w.max(1.0), max_h.max(1.0))?;
            let sign = self.dw.CreateEllipsisTrimmingSign(fmt)?;
            layout.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                },
                &sign,
            )?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok((
                layout,
                m.widthIncludingTrailingWhitespace,
                m.height.min(max_h),
            ))
        }
    }
}

/// Lays a view out.
struct Builder<'a> {
    f: &'a Fonts,
    parts: Vec<Part>,
    labels: Vec<Label>,
    /// The text area: from `PAD_LEFT`, this wide.
    width: f32,
}

impl Builder<'_> {
    fn right(&self) -> f32 {
        PAD_LEFT + self.width
    }

    /// Lays a text out and puts it at (`x`, `y`): its index, width and height.
    fn label(
        &mut self,
        fmt: &IDWriteTextFormat,
        s: &str,
        (x, y): (f32, f32),
        max_w: f32,
        ink: Ink,
    ) -> Result<(usize, f32, f32)> {
        let (layout, w, h) = self.f.text(fmt, s, max_w)?;
        self.labels.push(Label {
            layout,
            x,
            y,
            ink,
            tints: Vec::new(),
            clip: None,
        });
        Ok((self.labels.len() - 1, w, h))
    }

    fn rect(&mut self, r: Rect, radius: f32, fill: Option<(Ink, f32)>, stroke: Option<(Ink, f32)>) {
        self.parts.push(Part::Box {
            r,
            radius,
            fill,
            stroke,
        });
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32), ink: Ink, width: f32) {
        self.parts.push(Part::Line { a, b, ink, width });
    }

    fn dot(&mut self, cx: f32, cy: f32, r: f32, fill: Option<Ink>, stroke: Option<(Ink, f32)>) {
        self.parts.push(Part::Dot {
            cx,
            cy,
            r,
            fill,
            stroke,
        });
    }

    /// The header's tile: the mark of what is asked.
    fn tile(&mut self, kind: Kind, x: f32, y: f32) -> Result<()> {
        let (bg, fg) = match kind {
            Kind::Uac => (Ink::Caution, Ink::OnCaution),
            Kind::Other => (Ink::Secondary, Ink::Surface),
            _ => (Ink::Accent, Ink::OnAccent),
        };
        self.rect(rect(x, y, TILE, TILE), TILE_RADIUS, Some((bg, 1.0)), None);
        let (cx, cy) = (x + TILE / 2.0, y + TILE / 2.0);
        match kind {
            Kind::Uac => {
                // a shield
                let pts = [
                    (cx - 6.5, cy - 7.0),
                    (cx + 6.5, cy - 7.0),
                    (cx + 6.5, cy + 1.0),
                    (cx, cy + 7.5),
                    (cx - 6.5, cy + 1.0),
                    (cx - 6.5, cy - 7.0),
                ];
                for p in pts.windows(2) {
                    self.line(p[0], p[1], fg, 2.0);
                }
                self.line((cx, cy - 4.0), (cx, cy + 0.5), fg, 2.0);
                self.dot(cx, cy + 3.2, 1.2, Some(fg), None);
            }
            Kind::Login => {
                // a globe
                self.dot(cx, cy, 7.5, None, Some((fg, 1.8)));
                self.line((cx - 7.5, cy), (cx + 7.5, cy), fg, 1.5);
                self.line((cx, cy - 7.5), (cx, cy + 7.5), fg, 1.5);
                self.dot(cx, cy, 3.5, None, Some((fg, 1.3)));
            }
            Kind::Approval => {
                // a check
                self.line((cx - 6.0, cy + 0.5), (cx - 1.5, cy + 5.0), fg, 2.4);
                self.line((cx - 1.5, cy + 5.0), (cx + 6.5, cy - 4.5), fg, 2.4);
            }
            Kind::Device => {
                // a key
                self.dot(cx - 4.0, cy, 4.0, None, Some((fg, 2.0)));
                self.line((cx, cy), (cx + 8.0, cy), fg, 2.0);
                self.line((cx + 5.0, cy), (cx + 5.0, cy + 3.5), fg, 2.0);
                self.line((cx + 8.0, cy), (cx + 8.0, cy + 3.5), fg, 2.0);
            }
            Kind::Other => {
                let f = self.f;
                let (i, w, h) = self.label(&f.title, "?", (0.0, 0.0), NO_WRAP, fg)?;
                self.labels[i].x = cx - w / 2.0;
                self.labels[i].y = cy - h / 2.0;
            }
        }
        Ok(())
    }

    /// The picture of the screen in the band: where the screen of `kind` usually comes.
    fn sketch(&mut self, kind: Kind, x: f32, y: f32) {
        let (w, h) = SKETCH;
        let screen_h = h - 8.0;
        let frame = rect(x, y, w, screen_h);
        self.rect(
            frame,
            3.0,
            Some((Ink::PicScreen, 1.0)),
            Some((Ink::PicFrame, 1.5)),
        );
        self.line(
            (x + w / 2.0, y + screen_h),
            (x + w / 2.0, y + h - 2.0),
            Ink::PicFrame,
            1.5,
        );
        self.line(
            (x + w / 2.0 - 10.0, y + h - 1.5),
            (x + w / 2.0 + 10.0, y + h - 1.5),
            Ink::PicFrame,
            1.5,
        );
        match kind {
            Kind::Uac => {
                self.rect(
                    rect(x + 1.5, y + 1.5, w - 3.0, screen_h - 3.0),
                    2.0,
                    Some((Ink::PicWindow, 0.85)),
                    None,
                );
                self.rect(
                    rect(x + w / 2.0 - 12.0, y + screen_h / 2.0 - 8.0, 24.0, 16.0),
                    2.0,
                    Some((Ink::Caution, 1.0)),
                    None,
                );
            }
            Kind::Login => {
                let b = rect(x + 8.0, y + 6.0, w - 16.0, screen_h - 12.0);
                self.rect(b, 2.0, Some((Ink::Surface, 1.0)), Some((Ink::Accent, 1.5)));
                self.line(
                    (b.left, b.top + 5.0),
                    (b.right, b.top + 5.0),
                    Ink::Accent,
                    1.5,
                );
            }
            Kind::Approval => {
                self.rect(
                    rect(x + w - 26.0, y + screen_h - 14.0, 22.0, 10.0),
                    2.0,
                    Some((Ink::Accent, 1.0)),
                    None,
                );
            }
            Kind::Device => {
                self.rect(
                    rect(x + w - 16.0, y + screen_h - 22.0, 12.0, 20.0),
                    2.5,
                    Some((Ink::Surface, 1.0)),
                    Some((Ink::Accent, 1.5)),
                );
            }
            Kind::Other => {}
        }
    }

    /// The command in its box, cut to `keep` height when given: the box's height and the command's.
    fn code_box(
        &mut self,
        code: &str,
        (x, y): (f32, f32),
        w: f32,
        keep: Option<f32>,
    ) -> Result<(f32, f32)> {
        let fonts = self.f;
        let inner_w = w - 2.0 * CODE_PAD_X;
        let (layout, _, code_h) = match keep {
            Some(k) => fonts.cut_text(&fonts.m12, code, inner_w, k)?,
            None => fonts.text(&fonts.m12, code, inner_w)?,
        };
        // the program in bold and the accent color: the first word of the first line
        let first: Vec<u16> = code
            .split(char::is_whitespace)
            .next()
            .unwrap_or("")
            .encode_utf16()
            .collect();
        let mut tints = Vec::new();
        if !first.is_empty() {
            let range = DWRITE_TEXT_RANGE {
                startPosition: 0,
                length: first.len() as u32,
            };
            // SAFETY: a valid layout; the range is inside its text.
            unsafe { layout.SetFontWeight(DWRITE_FONT_WEIGHT_BOLD, range)? };
            tints.push((0, first.len() as u32, Ink::Accent));
        }
        let box_h = code_h + 2.0 * CODE_PAD_Y;
        let r = rect(x, y, w, box_h);
        self.rect(
            r,
            CODE_RADIUS,
            Some((Ink::CodeBg, 1.0)),
            Some((Ink::CodeBorder, 1.0)),
        );
        self.labels.push(Label {
            layout,
            x: x + CODE_PAD_X,
            y: y + CODE_PAD_Y,
            ink: Ink::CodeText,
            tints,
            clip: keep.map(|_| r),
        });
        Ok((box_h, code_h))
    }
    /// A small pill badge with centered text; returns its width.
    fn badge(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        fill: Ink,
        fg: Ink,
        stroke: Option<Ink>,
    ) -> Result<f32> {
        let (layout, tw, th) = self.f.one_line(&self.f.f10b, text, NO_WRAP)?;
        let w = tw + 2.0 * BADGE_PAD_X;
        self.rect(
            rect(x, y, w, BADGE_H),
            BADGE_RADIUS,
            Some((fill, 1.0)),
            stroke.map(|s| (s, 1.0)),
        );
        self.labels.push(Label {
            layout,
            x: x + BADGE_PAD_X,
            y: y + (BADGE_H - th) / 2.0,
            ink: fg,
            tints: Vec::new(),
            clip: None,
        });
        Ok(w)
    }

    /// The clickable accordion header strip: tile, `ask-reason` badge (and `TEST` badge in test mode), heading,
    /// subtitle or 1-line collapsed reason summary, time (when expanded), and the right-hand collapse/expand toggle.
    fn header(&mut self, v: &View, collapsed: bool) -> Result<(Rect, Rect, f32)> {
        let client_w = PAD_LEFT + self.width + PAD_RIGHT;
        let x0 = PAD_LEFT;
        let right = self.right();
        let chevron_x = right - CHEVRON_SIZE;
        let hdr_right = chevron_x - CHEVRON_GAP;
        let tx = x0 + TILE + TILE_GAP;
        let mid_w = (hdr_right - tx).max(40.0);

        let (row2_text, row2_ink) = if collapsed {
            match &v.reason {
                Some(r) => (r.as_str(), Ink::Secondary),
                None => (v.no_reason.as_str(), Ink::Caution),
            }
        } else {
            (v.subtitle.as_str(), Ink::Secondary)
        };
        let (row2_layout, _, row2_h) = self.f.one_line(&self.f.f11, row2_text, mid_w)?;
        let row_gap = 4.0;
        let text_block_h = BADGE_H + row_gap + row2_h;
        let content_h = text_block_h.max(TILE);
        let header_h = (HEADER_PAD_Y * 2.0 + content_h).max(COLLAPSED_MIN_H);

        let header_rect = rect(0.0, 0.0, client_w, header_h);
        self.rect(header_rect, 0.0, Some((Ink::HeaderBg, 1.0)), None);
        if !collapsed {
            self.line(
                (0.0, header_h - 0.5),
                (client_w, header_h - 0.5),
                Ink::Line,
                1.0,
            );
        }

        // Left: kind icon tile
        let tile_y = (header_h - TILE) / 2.0;
        self.tile(v.kind, x0, tile_y)?;

        // Right: accordion toggle box with crisp chevron (`▾` expanded / `▸` collapsed)
        let chev_y = (header_h - CHEVRON_SIZE) / 2.0;
        let chevron_rect = rect(chevron_x, chev_y, CHEVRON_SIZE, CHEVRON_SIZE);
        self.rect(
            chevron_rect,
            CHEVRON_RADIUS,
            Some((Ink::Surface, 1.0)),
            Some((Ink::Line, 1.0)),
        );
        let (ccx, ccy) = (chevron_x + CHEVRON_SIZE / 2.0, chev_y + CHEVRON_SIZE / 2.0);
        if collapsed {
            self.line(
                (ccx - 2.0, ccy - 4.0),
                (ccx + 2.5, ccy),
                Ink::Secondary,
                1.8,
            );
            self.line(
                (ccx + 2.5, ccy),
                (ccx - 2.0, ccy + 4.0),
                Ink::Secondary,
                1.8,
            );
        } else {
            self.line(
                (ccx - 4.0, ccy - 2.0),
                (ccx, ccy + 2.5),
                Ink::Secondary,
                1.8,
            );
            self.line(
                (ccx, ccy + 2.5),
                (ccx + 4.0, ccy - 2.0),
                Ink::Secondary,
                1.8,
            );
        }

        // Row 1: app badge + optional TEST badge + heading (+ time at right when expanded)
        let row1_y = (header_h - text_block_h) / 2.0;
        let mut cx = tx;
        let app_w = self.badge(&v.title, cx, row1_y, Ink::Accent, Ink::OnAccent, None)?;
        cx += app_w + BADGE_GAP;
        if v.test_mode {
            let test_w = self.badge(
                "TEST",
                cx,
                row1_y,
                Ink::TestPillBg,
                Ink::TestPillFg,
                Some(Ink::Accent),
            )?;
            cx += test_w + BADGE_GAP;
        }
        let heading_right = if !collapsed && !v.time.is_empty() {
            let (time_layout, time_w, time_h) = self.f.one_line(&self.f.f11, &v.time, NO_WRAP)?;
            self.labels.push(Label {
                layout: time_layout,
                x: hdr_right - time_w,
                y: row1_y + (BADGE_H - time_h) / 2.0,
                ink: Ink::Secondary,
                tints: Vec::new(),
                clip: None,
            });
            hdr_right - time_w - 8.0
        } else {
            hdr_right
        };
        let heading_w = (heading_right - cx).max(24.0);
        let (hdr_layout, _, hdr_h) = self.f.one_line(&self.f.f12b, &v.header_title, heading_w)?;
        self.labels.push(Label {
            layout: hdr_layout,
            x: cx,
            y: row1_y + (BADGE_H - hdr_h) / 2.0,
            ink: Ink::Text,
            tints: Vec::new(),
            clip: None,
        });

        // Row 2: subtitle (expanded) or 1-line reason summary (collapsed)
        let row2_y = row1_y + BADGE_H + row_gap;
        self.labels.push(Label {
            layout: row2_layout,
            x: tx,
            y: row2_y,
            ink: row2_ink,
            tints: Vec::new(),
            clip: None,
        });

        Ok((header_rect, chevron_rect, header_h))
    }
}

/// Lays `v` out, `width` wide; when `collapsed` is true, builds only the compact header card (plus a thin bottom bar
/// while waiting); otherwise a layout taller than `max_h` draws its reason smaller, then cuts the command.
fn lay_out(fonts: &Fonts, v: &View, width: f32, max_h: f32, collapsed: bool) -> Result<Layout> {
    if collapsed {
        return build_collapsed(fonts, v, width);
    }
    let full = build(fonts, v, width, Fit::Full)?;
    let line = CODE_SIZE * 1.4;
    let longest = CODE_LINES * line;
    if full.height <= max_h && full.code_h <= longest {
        return Ok(full);
    }
    let small = build(fonts, v, width, Fit::SmallReason)?;
    if small.height <= max_h && small.code_h <= longest {
        return Ok(small);
    }
    let over = (small.height - max_h).max(0.0);
    let keep = (small.code_h - over).clamp(line, longest);
    build(fonts, v, width, Fit::CutCode(keep))
}

/// Compact accordion card: header strip with 1-line reason summary, plus a 4 DIP bottom countdown bar when waiting.
fn build_collapsed(fonts: &Fonts, v: &View, width: f32) -> Result<Layout> {
    let mut b = Builder {
        f: fonts,
        parts: Vec::new(),
        labels: Vec::new(),
        width,
    };
    let (header_rect, chevron_rect, header_h) = b.header(v, true)?;
    let client_w = PAD_LEFT + width + PAD_RIGHT;
    let (countdown, height) = if v.buttons.is_some() && v.countdown.is_some() {
        (
            Some(CountdownAt {
                bar: rect(0.0, header_h, client_w, BAR_H),
                rounded: false,
                text: None,
            }),
            header_h + BAR_H,
        )
    } else {
        (None, header_h)
    };
    Ok(Layout {
        parts: b.parts,
        labels: b.labels,
        buttons: Vec::new(),
        countdown,
        header_rect,
        chevron_rect,
        height,
        code_h: 0.0,
    })
}

/// One expanded layout of the view, top to bottom.
fn build(fonts: &Fonts, v: &View, width: f32, fit: Fit) -> Result<Layout> {
    let mut b = Builder {
        f: fonts,
        parts: Vec::new(),
        labels: Vec::new(),
        width,
    };
    let x0 = PAD_LEFT;
    let right = b.right();
    let (header_rect, chevron_rect, header_h) = b.header(v, false)?;
    let mut y = header_h + SECTION_GAP;

    // the reason, the largest text (or the words in its place, in the caution color)
    let (_, _, h) = b.label(&fonts.f10, &v.reason_label, (x0, y), width, Ink::Secondary)?;
    y += h + 2.0;
    let (reason, ink) = match &v.reason {
        Some(r) => (r.as_str(), Ink::Text),
        None => (v.no_reason.as_str(), Ink::Caution),
    };
    let fmt = if fit == Fit::Full {
        &fonts.reason
    } else {
        &fonts.reason_small
    };
    let (_, _, h) = b.label(fmt, reason, (x0, y), width, ink)?;
    y += h + SECTION_GAP;

    // the band: what will be asked and where it usually comes, with the picture
    let pic = v.kind != Kind::Other;
    let text_w = width - 2.0 * BAND_PAD_X - if pic { SKETCH.0 + 10.0 } else { 0.0 };
    let band_top = y;
    let mut by = y + BAND_PAD_Y;
    let bx = x0 + BAND_PAD_X;
    let (_, _, h) = b.label(&fonts.f10, &v.ask_label, (bx, by), text_w, Ink::BandText)?;
    by += h + 2.0;
    let (_, _, h) = b.label(&fonts.f12b, &v.ask, (bx, by), text_w, Ink::BandTitle)?;
    by += h;
    if let Some(wh) = &v.where_ {
        by += 3.0;
        let (_, _, h) = b.label(&fonts.f11, wh, (bx, by), text_w, Ink::BandText)?;
        by += h;
    }
    let inner_h = (by - band_top - BAND_PAD_Y).max(if pic { SKETCH.1 } else { 0.0 });
    let band_h = inner_h + 2.0 * BAND_PAD_Y;
    // the band box goes behind its sketch
    b.rect(
        rect(x0, band_top, width, band_h),
        BAND_RADIUS,
        Some((Ink::BandBg, 1.0)),
        Some((Ink::BandBorder, 1.0)),
    );
    if pic {
        b.sketch(
            v.kind,
            right - BAND_PAD_X - SKETCH.0,
            band_top + (band_h - SKETCH.1) / 2.0,
        );
    }
    y = band_top + band_h + SECTION_GAP;

    // the caller
    let (_, _, h) = b.label(&fonts.f11, &v.caller, (x0, y), width, Ink::Secondary)?;
    y += h + 6.0;

    // the chips, in rows
    if !v.chips.is_empty() {
        let mut cx = x0;
        let mut row_h: f32 = 0.0;
        for c in &v.chips {
            let mark = match c.kind {
                ChipKind::Repo | ChipKind::Folder => CHIP_MARK,
                ChipKind::Wsl => 0.0,
            };
            let (layout, w, text_h) =
                fonts.text(&fonts.f11, &c.text, width - 2.0 * CHIP_PAD - mark)?;
            let chip_w = (2.0 * CHIP_PAD + mark + w).min(width);
            let chip_h = (text_h + 8.0).max(CHIP_H);
            if cx > x0 && cx + chip_w > right {
                cx = x0;
                y += row_h + CHIP_GAP;
                row_h = 0.0;
            }
            b.rect(
                rect(cx, y, chip_w, chip_h),
                CHIP_H / 2.0,
                Some((Ink::Surface, 1.0)),
                Some((Ink::Line, 1.0)),
            );
            let mid = y + CHIP_H / 2.0;
            match c.kind {
                ChipKind::Repo => {
                    b.rect(
                        rect(cx + CHIP_PAD, mid - 5.0, 10.0, 10.0),
                        2.0,
                        None,
                        Some((Ink::Secondary, 1.5)),
                    );
                }
                ChipKind::Folder => {
                    b.rect(
                        rect(cx + CHIP_PAD, mid - 3.5, 11.0, 8.0),
                        1.5,
                        None,
                        Some((Ink::Secondary, 1.5)),
                    );
                    b.line(
                        (cx + CHIP_PAD, mid - 3.5),
                        (cx + CHIP_PAD + 4.0, mid - 3.5),
                        Ink::Secondary,
                        2.5,
                    );
                }
                ChipKind::Wsl => {}
            }
            let ty = if text_h + 8.0 <= CHIP_H {
                y + (CHIP_H - text_h) / 2.0
            } else {
                y + 4.0
            };
            b.labels.push(Label {
                layout,
                x: cx + CHIP_PAD + mark,
                y: ty,
                ink: Ink::Text,
                tints: Vec::new(),
                clip: None,
            });
            cx += chip_w + CHIP_GAP;
            row_h = row_h.max(chip_h);
        }
        y += row_h + SECTION_GAP;
    }

    // the command in its box
    let (_, _, h) = b.label(&fonts.f10, &v.command_label, (x0, y), width, Ink::Secondary)?;
    y += h + 4.0;
    let keep = match fit {
        Fit::CutCode(k) => Some(k),
        _ => None,
    };
    let (box_h, code_h) = b.code_box(&v.command, (x0, y), width, keep)?;
    y += box_h;
    if let Some(note) = &v.command_note {
        y += 3.0;
        let (_, _, h) = b.label(&fonts.f10, note, (x0, y), width, Ink::Tertiary)?;
        y += h;
    }
    y += SECTION_GAP;

    // after Continue
    if let Some(s) = &v.status {
        let (_, _, h) = b.label(&fonts.f11, s, (x0, y), width, Ink::Success)?;
        y += h + 6.0;
    }

    // the red line
    let (_, _, h) = b.label(&fonts.f11, &v.footer, (x0, y), width, Ink::Critical)?;
    y += h;

    // the countdown and the buttons
    let mut buttons = Vec::new();
    let mut countdown = None;
    if let (Some(labels), Some(template)) = (&v.buttons, &v.countdown) {
        y += SECTION_GAP;
        let bar = rect(x0, y, width, BAR_H);
        y += BAR_H + 8.0;
        let stop_r = rect(right - BUTTON_W, y, BUTTON_W, BUTTON_H);
        let cont_r = rect(stop_r.left - BUTTON_GAP - BUTTON_W, y, BUTTON_W, BUTTON_H);
        for (answer, r, text, fmt, ink) in [
            (
                Answer::Continue,
                cont_r,
                &labels[0],
                &fonts.f12b,
                Ink::OnAccent,
            ),
            (Answer::Stop, stop_r, &labels[1], &fonts.f12, Ink::Critical),
        ] {
            let (layout, w, h) = fonts.text(fmt, text, BUTTON_W - 8.0)?;
            buttons.push(ButtonAt {
                answer,
                rect: r,
                label: Label {
                    layout,
                    x: r.left + (BUTTON_W - w) / 2.0,
                    y: r.top + (BUTTON_H - h) / 2.0,
                    ink,
                    tints: Vec::new(),
                    clip: None,
                },
            });
        }
        let cw = cont_r.left - 10.0 - x0;
        countdown = Some(CountdownAt {
            bar,
            rounded: true,
            text: Some(CountdownText {
                x: x0,
                y: y + (BUTTON_H - 10.0 * 1.35) / 2.0,
                w: cw,
                template: template.clone(),
            }),
        });
        y += BUTTON_H;
    }
    Ok(Layout {
        parts: b.parts,
        labels: b.labels,
        buttons,
        countdown,
        header_rect,
        chevron_rect,
        height: y + PAD_BOTTOM,
        code_h,
    })
}

struct State {
    d2d: ID2D1Factory,
    target: Option<ID2D1DCRenderTarget>,
    fonts: Fonts,
    width: f32,
    max_h: f32,
    req: Request,
    lang: Lang,
    answered: bool,
    /// Whether the window is currently folded into the compact header card.
    collapsed: bool,
    /// Whether the window is in test mode (`colors.test`, `[TEST]` badge, dashed border).
    test_mode: bool,
    colors: ColorSettings,
    layout: Layout,
    theme: Theme,
    dpi: u32,
    destroyed: bool,
    /// Draw emoji in color (turned off if drawing fails with it).
    color_fonts: bool,
    /// The interactive region the left button went down on.
    pressed: Option<Hit>,
    /// When the buttons appeared ([`BUTTON_ARMING`]).
    buttons_since: Instant,
    /// The button pressed and released, or the window closed while it waited (Stop).
    answer: Option<Answer>,
    /// The end of the answer wait and its length.
    deadline: Option<(Instant, Duration)>,
    /// The line of the seconds left as last laid out.
    countdown_text: Option<(u64, IDWriteTextLayout)>,
    /// Asked to close from outside (an event, the caller's end, the time): a modal loop is broken on the next tick.
    leave: bool,
}

impl State {
    fn palette(&self) -> Palette {
        let mode = if self.test_mode {
            ColorMode::Test
        } else {
            ColorMode::Normal
        };
        theme::resolve_palette(&self.colors, mode, self.theme)
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(i) = self
            .layout
            .buttons
            .iter()
            .position(|b| b.rect.contains(x, y))
        {
            return Some(Hit::Button(i));
        }
        if self.layout.header_rect.contains(x, y) {
            return Some(Hit::Header);
        }
        None
    }

    fn view(&self) -> View {
        view::window(&self.req, self.lang, self.answered)
    }

    fn relayout(&mut self) -> Result<()> {
        let v = self.view();
        self.layout = lay_out(&self.fonts, &v, self.width, self.max_h, self.collapsed)?;
        self.countdown_text = None;
        Ok(())
    }

    /// The share of the answer wait left and the seconds left (rounded up).
    fn left(&self) -> (f32, Option<u64>) {
        match self.deadline {
            Some((end, total)) => {
                let left = end.saturating_duration_since(Instant::now());
                let share = left.as_secs_f32() / total.as_secs_f32().max(0.001);
                (
                    share.clamp(0.0, 1.0),
                    Some(left.as_secs_f32().ceil() as u64),
                )
            }
            None => (1.0, None),
        }
    }

    fn countdown_line(&mut self, secs: Option<u64>) -> Result<()> {
        let Some(ct) = self.layout.countdown.as_ref().and_then(|c| c.text.as_ref()) else {
            return Ok(());
        };
        let key = secs.unwrap_or(u64::MAX);
        if self.countdown_text.as_ref().is_some_and(|(s, _)| *s == key) {
            return Ok(());
        }
        let n = secs.map_or_else(|| "…".to_owned(), |s| s.to_string());
        let s = ct.template.replace("{0}", &n);
        let (layout, _, _) = self.fonts.text(&self.fonts.f10, &s, ct.w)?;
        self.countdown_text = Some((key, layout));
        Ok(())
    }

    /// A DC render target on Direct2D's software renderer, bound to the window's device context at each paint: no GPU
    /// and no swap chain.
    fn make_target(&self) -> Result<ID2D1DCRenderTarget> {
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
        unsafe { self.d2d.CreateDCRenderTarget(&props) }
    }

    /// Draws a frame into the window's device context `hdc` of WM_PAINT.
    fn render(&mut self, hwnd: HWND, hdc: HDC) -> Result<()> {
        if self.target.is_none() {
            self.target = Some(self.make_target()?);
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
        let (share, secs) = self.left();
        self.countdown_line(secs)?;
        let p = self.palette();
        // Brushes and drawing effects first, so that nothing can return between BeginDraw and EndDraw.
        let mut brushes: Vec<ID2D1SolidColorBrush> = Vec::with_capacity(Ink::ALL.len());
        for ink in Ink::ALL {
            // SAFETY: the color lives across the call.
            brushes.push(unsafe { t.CreateSolidColorBrush(&color(ink.rgb(&p), 1.0), None)? });
        }
        let brush = |i: Ink| &brushes[Ink::ALL.iter().position(|x| *x == i).unwrap_or(0)];
        let mut faint = Vec::new();
        for part in &self.layout.parts {
            faint.push(match part {
                Part::Box {
                    fill: Some((ink, alpha)),
                    ..
                } if *alpha < 1.0 => {
                    // SAFETY: the color lives across the call.
                    Some(unsafe { t.CreateSolidColorBrush(&color(ink.rgb(&p), *alpha), None)? })
                }
                _ => None,
            });
        }
        let dash_style = if self.test_mode {
            let props = D2D1_STROKE_STYLE_PROPERTIES {
                dashStyle: D2D1_DASH_STYLE_DASH,
                ..Default::default()
            };
            // SAFETY: properties live across the call on the factory we own.
            unsafe { self.d2d.CreateStrokeStyle(&props, None).ok() }
        } else {
            None
        };
        let all_labels = self
            .layout
            .labels
            .iter()
            .chain(self.layout.buttons.iter().map(|b| &b.label));
        for l in all_labels {
            for (start, len, ink) in &l.tints {
                // SAFETY: a valid layout and a brush of this target; the range is inside its text.
                unsafe {
                    l.layout.SetDrawingEffect(
                        brush(*ink),
                        DWRITE_TEXT_RANGE {
                            startPosition: *start,
                            length: *len,
                        },
                    )?;
                }
            }
        }
        let options = if self.color_fonts {
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT
        } else {
            D2D1_DRAW_TEXT_OPTIONS_NONE
        };
        let pressed = self.pressed;
        let text = |l: &Label| {
            // SAFETY: (caller) inside BeginDraw and EndDraw, with a brush of this target.
            unsafe {
                if let Some(c) = l.clip {
                    t.PushAxisAlignedClip(&d2d_rect(c), D2D1_ANTIALIAS_MODE_ALIASED);
                }
                t.DrawTextLayout(Vector2 { X: l.x, Y: l.y }, &l.layout, brush(l.ink), options);
                if l.clip.is_some() {
                    t.PopAxisAlignedClip();
                }
            }
        };
        // SAFETY: Direct2D drawing between BeginDraw and EndDraw on the target we own.
        let r = unsafe {
            t.BeginDraw();
            t.Clear(Some(&color(p.background, 1.0)));
            for (part, faint) in self.layout.parts.iter().zip(&faint) {
                match part {
                    Part::Box {
                        r,
                        radius,
                        fill,
                        stroke,
                    } => {
                        let rr = rounded(*r, *radius);
                        if let Some((ink, _)) = fill {
                            t.FillRoundedRectangle(&rr, faint.as_ref().unwrap_or(brush(*ink)));
                        }
                        if let Some((ink, width)) = stroke {
                            t.DrawRoundedRectangle(&rr, brush(*ink), *width, None);
                        }
                    }
                    Part::Dot {
                        cx,
                        cy,
                        r,
                        fill,
                        stroke,
                    } => {
                        let e = D2D1_ELLIPSE {
                            point: Vector2 { X: *cx, Y: *cy },
                            radiusX: *r,
                            radiusY: *r,
                        };
                        if let Some(ink) = fill {
                            t.FillEllipse(&e, brush(*ink));
                        }
                        if let Some((ink, width)) = stroke {
                            t.DrawEllipse(&e, brush(*ink), *width, None);
                        }
                    }
                    Part::Line { a, b, ink, width } => {
                        t.DrawLine(
                            Vector2 { X: a.0, Y: a.1 },
                            Vector2 { X: b.0, Y: b.1 },
                            brush(*ink),
                            *width,
                            None,
                        );
                    }
                }
            }
            for l in &self.layout.labels {
                text(l);
            }
            if let Some(c) = &self.layout.countdown {
                let rad = if c.rounded { BAR_H / 2.0 } else { 0.0 };
                t.FillRoundedRectangle(&rounded(c.bar, rad), brush(Ink::Line));
                if share > 0.0 {
                    let filled = Rect {
                        right: c.bar.left + (c.bar.right - c.bar.left) * share,
                        ..c.bar
                    };
                    t.FillRoundedRectangle(&rounded(filled, rad), brush(Ink::Caution));
                }
                if let (Some(ct), Some((_, layout))) = (&c.text, &self.countdown_text) {
                    t.DrawTextLayout(
                        Vector2 { X: ct.x, Y: ct.y },
                        layout,
                        brush(Ink::Secondary),
                        options,
                    );
                }
            }
            if pressed == Some(Hit::Header) {
                t.DrawRoundedRectangle(
                    &rounded(inset(self.layout.chevron_rect, 0.5), CHEVRON_RADIUS),
                    brush(Ink::Accent),
                    1.5,
                    None,
                );
            }
            for (i, b) in self.layout.buttons.iter().enumerate() {
                let rr = rounded(b.rect, BUTTON_RADIUS);
                let (fill, border) = match b.answer {
                    Answer::Continue => (Ink::Accent, None),
                    Answer::Stop => (Ink::Surface, Some(Ink::Critical)),
                };
                t.FillRoundedRectangle(&rr, brush(fill));
                if pressed == Some(Hit::Button(i)) {
                    t.DrawRoundedRectangle(
                        &rounded(inset(b.rect, 1.0), BUTTON_RADIUS - 1.0),
                        brush(if b.answer == Answer::Continue {
                            Ink::Text
                        } else {
                            Ink::Critical
                        }),
                        2.0,
                        None,
                    );
                } else if let Some(ink) = border {
                    t.DrawRoundedRectangle(
                        &rounded(inset(b.rect, 0.5), BUTTON_RADIUS),
                        brush(ink),
                        1.0,
                        None,
                    );
                }
                text(&b.label);
            }
            if let Some(style) = &dash_style {
                let client_w = PAD_LEFT + self.width + PAD_RIGHT;
                let border_r = inset(rect(0.0, 0.0, client_w, self.layout.height), 1.0);
                t.DrawRectangle(&d2d_rect(border_r), brush(Ink::Accent), 2.0, style);
            }
            t.EndDraw(None, None)
        };
        if r.is_err() {
            // rebuild the target; the first failure also turns color fonts off and paints again
            self.target = None;
            if self.color_fonts {
                self.color_fonts = false;
                // SAFETY: valid window handle.
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
        }
        Ok(())
    }
}

fn d2d_rect(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    }
}

fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

fn inset(r: Rect, by: f32) -> Rect {
    Rect {
        left: r.left + by,
        top: r.top + by,
        right: r.right - by,
        bottom: r.bottom - by,
    }
}

/// Makes the process per-monitor DPI aware (V2).
pub fn set_dpi_awareness() {
    // SAFETY: process-wide setting; failure (already set) is fine.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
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
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            hIcon: h_icon,
            hIconSm: h_icon_sm,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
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

/// The locale of the text formats, NUL-terminated: Japanese for a window in Japanese (so that the font fallback picks a
/// Japanese font for the Han characters), else the user's locale.
pub fn locale(lang: Lang) -> Vec<u16> {
    if lang == Lang::Ja {
        return "ja-JP\0".encode_utf16().collect();
    }
    let mut buf = [0u16; 85];
    // SAFETY: the buffer is LOCALE_NAME_MAX_LENGTH long.
    let n = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if n <= 0 {
        return "en-US\0".encode_utf16().collect();
    }
    buf[..n as usize].to_vec()
}

/// A Segoe UI text format that wraps words.
pub fn format(
    dw: &IDWriteFactory,
    weight: DWRITE_FONT_WEIGHT,
    size: f32,
    locale: &[u16],
) -> Result<IDWriteTextFormat> {
    format_in(dw, w!("Segoe UI"), weight, size, locale)
}

/// A text format of `family` that wraps words.
pub fn format_in(
    dw: &IDWriteFactory,
    family: PCWSTR,
    weight: DWRITE_FONT_WEIGHT,
    size: f32,
    locale: &[u16],
) -> Result<IDWriteTextFormat> {
    // SAFETY: the strings are NUL-terminated and outlive the call.
    unsafe {
        let f = dw.CreateTextFormat(
            family,
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            PCWSTR(locale.as_ptr()),
        )?;
        f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
        Ok(f)
    }
}

/// The monospace family of the command: Cascadia Mono when the system has it (Windows 11), else Consolas.
pub fn mono_family(dw: &IDWriteFactory) -> PCWSTR {
    let mut fonts: Option<IDWriteFontCollection> = None;
    // SAFETY: an out parameter on the stack, and plain queries of the collection.
    let cascadia = unsafe {
        dw.GetSystemFontCollection(&mut fonts, false).is_ok()
            && fonts.is_some_and(|c| {
                let mut index = 0u32;
                let mut exists = BOOL(0);
                c.FindFamilyName(w!("Cascadia Mono"), &mut index, &mut exists)
                    .is_ok()
                    && exists.as_bool()
            })
    };
    if cascadia {
        w!("Cascadia Mono")
    } else {
        w!("Consolas")
    }
}

fn scale(dip: f32, dpi: u32) -> i32 {
    (dip * dpi as f32 / 96.0).round() as i32
}

/// The outer size in pixels for a client height in DIPs.
fn outer_size(client_h_dip: f32, dpi: u32) -> Result<(i32, i32)> {
    let mut frame = RECT::default();
    // SAFETY: valid out parameter.
    unsafe { AdjustWindowRectExForDpi(&mut frame, STYLE, false, EX_STYLE, dpi)? };
    let frame_h = frame.bottom - frame.top;
    Ok((scale(OUTER_WIDTH, dpi), scale(client_h_dip, dpi) + frame_h))
}

/// The window. Lives on the thread that created it.
pub struct Window {
    hwnd: HWND,
    state: *mut State,
}

impl Window {
    /// Lays the window of `req` out, places it under the windows of ask-reason already on the screen, and shows it
    /// without activating it.
    pub fn open(req: &Request) -> Result<Window> {
        register_class()?;
        let lang = req.lang();
        // SAFETY: factory creation and layout calls with valid arguments; the state pointer is handed to the window and
        // freed in Drop after the window is destroyed.
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let fonts = Fonts::new(dw, lang)?;
            let screen = screen::of_foreground();
            let dpi = screen.dpi;
            let theme = wintheme::current();
            let colors = theme::load_settings();
            let test_mode = req.test_window;
            let collapsed = test_mode;
            let mut frame = RECT::default();
            AdjustWindowRectExForDpi(&mut frame, STYLE, false, EX_STYLE, dpi)?;
            let k = 96.0 / dpi.max(1) as f32;
            let width = OUTER_WIDTH - (frame.right - frame.left) as f32 * k - PAD_LEFT - PAD_RIGHT;
            let max_h = (screen.work.bottom - screen.work.top) as f32 * k
                - 2.0 * SCREEN_MARGIN
                - (frame.bottom - frame.top) as f32 * k;
            let v = view::window(req, lang, false);
            let layout = lay_out(&fonts, &v, width, max_h, collapsed)?;
            let title = HSTRING::from(v.window_title.as_str());
            let (w, h) = outer_size(layout.height, dpi)?;
            let hinstance = GetModuleHandleW(None)?;
            let mode = if test_mode {
                ColorMode::Test
            } else {
                ColorMode::Normal
            };
            let caption_bg = theme::resolve_palette(&colors, mode, theme).header_bg;
            let state = Box::into_raw(Box::new(State {
                d2d,
                target: None,
                fonts,
                width,
                max_h,
                req: req.clone(),
                lang,
                answered: false,
                collapsed,
                test_mode,
                colors,
                layout,
                theme,
                dpi,
                destroyed: false,
                color_fonts: true,
                pressed: None,
                buttons_since: Instant::now(),
                answer: None,
                deadline: None,
                countdown_text: None,
                leave: false,
            }));
            // the column at the top right: under the windows already there, one place at a time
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
                Corner::TopRight,
                scale(SCREEN_MARGIN, dpi),
                scale(STACK_GAP, dpi),
            );
            let hwnd = match CreateWindowExW(
                EX_STYLE,
                CLASS_NAME,
                &title,
                STYLE,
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
            wintheme::frame(hwnd, theme, caption_bg);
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
            // the first frame now: the caller learns the window is up only once it shows its texts
            let _ = UpdateWindow(hwnd);
            drop(lock);
            (*state).buttons_since = Instant::now();
            let _ = SetTimer(Some(hwnd), TICK_TIMER, TICK_MS, None);
            Ok(Window { hwnd, state })
        }
    }

    /// The window is still there (not closed by the person).
    pub fn is_open(&self) -> bool {
        // SAFETY: `state` stays valid until Drop.
        unsafe { !(*self.state).destroyed }
    }

    /// The answer, once a button was pressed and released (or the window that waited was closed: Stop).
    pub fn answer(&self) -> Option<Answer> {
        // SAFETY: `state` stays valid until Drop.
        unsafe { (*self.state).answer }
    }

    /// The end of the answer wait, `total` long: the bar and the seconds are drawn from it.
    pub fn set_deadline(&self, end: Instant, total: Duration) {
        // SAFETY: `state` stays valid until Drop.
        unsafe { (*self.state).deadline = Some((end, total)) };
    }

    /// Asks the window to go: a modal loop (the person moving it) ends at the next tick.
    pub fn leave(&self) {
        // SAFETY: `state` stays valid until Drop.
        unsafe { (*self.state).leave = true };
    }

    /// After Continue: the buttons and the countdown go, a line says the window stays until the command ends; the top
    /// right corner stays.
    pub fn set_answered(&self) {
        if !self.is_open() {
            return;
        }
        // SAFETY: `state` stays valid until Drop; the reference ends before the Win32 calls, which re-enter the window
        // procedure.
        let (client_h, dpi, title) = unsafe {
            let st = &mut *self.state;
            st.answered = true;
            st.deadline = None;
            st.pressed = None;
            if st.relayout().is_err() {
                return;
            }
            (
                st.layout.height,
                st.dpi,
                HSTRING::from(st.view().window_title.as_str()),
            )
        };
        // SAFETY: valid window handle on its own thread.
        unsafe {
            let _ = SetWindowTextW(self.hwnd, &title);
            if let Ok((w, h)) = outer_size(client_h, dpi) {
                let mut r = RECT::default();
                let keep_right = GetWindowRect(self.hwnd, &mut r).is_ok();
                let flags = if keep_right {
                    SWP_NOZORDER | SWP_NOACTIVATE
                } else {
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
                };
                let _ = SetWindowPos(self.hwnd, None, r.right - w, r.top, w, h, flags);
            }
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: destroy the window first (its procedure reads the state), then free the state.
        unsafe {
            if !(*self.state).destroyed {
                let _ = DestroyWindow(self.hwnd);
            }
            drop(Box::from_raw(self.state));
        }
    }
}

/// Handles every queued message of this thread.
pub fn pump() {
    let mut msg = MSG::default();
    // SAFETY: standard message loop on the calling thread.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// The point of a mouse message in DIPs of the client area.
fn dip_point(lparam: LPARAM, dpi: u32) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as u16 as i16;
    let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16;
    let k = 96.0 / dpi.max(1) as f32;
    (f32::from(x) * k, f32::from(y) * k)
}

/// Whether the mouse pointer is on an interactive region (header strip or button).
///
/// # Safety
///
/// `ptr` is the window's state.
unsafe fn pointer_on_interactive(hwnd: HWND, ptr: *mut State) -> bool {
    let mut pt = POINT::default();
    // SAFETY: valid window handle and out parameter.
    let found = unsafe { GetCursorPos(&mut pt).is_ok() && ScreenToClient(hwnd, &mut pt).as_bool() };
    if !found {
        return false;
    }
    // SAFETY: (caller) a valid state; the reference ends in this function.
    let st = unsafe { &*ptr };
    let k = 96.0 / st.dpi.max(1) as f32;
    st.hit_at(pt.x as f32 * k, pt.y as f32 * k).is_some()
}

/// Toggles accordion collapsed/expanded state and resizes the window height without changing its width or taking focus.
///
/// # Safety
///
/// `ptr` is the window's state on the window's thread.
unsafe fn toggle_collapsed(hwnd: HWND, ptr: *mut State) {
    // SAFETY: (caller) valid state; reference ends before Win32 calls that may re-enter wndproc.
    let (client_h, dpi) = unsafe {
        let st = &mut *ptr;
        st.collapsed = !st.collapsed;
        if !st.collapsed && st.req.wait && !st.answered {
            st.buttons_since = Instant::now();
        }
        if st.relayout().is_err() {
            return;
        }
        (st.layout.height, st.dpi)
    };
    // SAFETY: valid window handle on its own thread.
    unsafe {
        if let Ok((w, h)) = outer_size(client_h, dpi) {
            let mut r = RECT::default();
            let keep_right = GetWindowRect(hwnd, &mut r).is_ok();
            let flags = if keep_right {
                SWP_NOZORDER | SWP_NOACTIVATE
            } else {
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
            };
            let _ = SetWindowPos(hwnd, None, r.right - w, r.top, w, h, flags);
        }
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: GWLP_USERDATA holds the State pointer from WM_NCCREATE until WM_NCDESTROY; each handler takes a
    // short-lived reference that does not span calls which may re-enter this procedure.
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
            WM_DPICHANGED => {
                let dpi = u32::from((wparam.0 & 0xFFFF) as u16);
                {
                    let st = &mut *ptr;
                    st.dpi = dpi;
                    st.target = None;
                }
                let r = &*(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                LRESULT(0)
            }
            // Windows' app mode changed: the frame and the colors follow, the layout stays
            WM_SETTINGCHANGE if wintheme::changed(lparam) => {
                let now = wintheme::current();
                let changed = {
                    let st = &mut *ptr;
                    let changed = st.theme != now;
                    st.theme = now;
                    changed.then(|| st.palette().header_bg)
                };
                if let Some(caption_bg) = changed {
                    wintheme::frame(hwnd, now, caption_bg);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            // the hand over the header strip and buttons; elsewhere the class's arrow
            WM_SETCURSOR
                if (lparam.0 & 0xFFFF) as u32 == HTCLIENT && pointer_on_interactive(hwnd, ptr) =>
            {
                match LoadCursorW(None, IDC_HAND) {
                    Ok(hand) => {
                        SetCursor(Some(hand));
                        LRESULT(1)
                    }
                    Err(_) => DefWindowProcW(hwnd, msg, wparam, lparam),
                }
            }
            WM_LBUTTONDOWN => {
                let on_hit = {
                    let st = &mut *ptr;
                    let (x, y) = dip_point(lparam, st.dpi);
                    let early = st.buttons_since.elapsed() < BUTTON_ARMING;
                    st.pressed = match st.hit_at(x, y) {
                        Some(Hit::Button(_)) if early => None,
                        other => other,
                    };
                    st.pressed.is_some()
                };
                if on_hit {
                    // the release comes here even outside the window: only a press and a release on the same region
                    // acts
                    SetCapture(hwnd);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                let was = (*ptr).pressed.take().is_some();
                if was {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (chosen, was) = {
                    let st = &mut *ptr;
                    let (x, y) = dip_point(lparam, st.dpi);
                    let pressed = st.pressed.take();
                    (
                        st.hit_at(x, y).filter(|h| pressed == Some(*h)),
                        pressed.is_some(),
                    )
                };
                if was {
                    let _ = ReleaseCapture();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                match chosen {
                    Some(Hit::Header) => toggle_collapsed(hwnd, ptr),
                    Some(Hit::Button(i)) => {
                        let st = &mut *ptr;
                        if st.answer.is_none() {
                            st.answer = st.layout.buttons.get(i).map(|b| b.answer);
                        }
                    }
                    None => {}
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == TICK_TIMER => {
                let (redraw, leave) = {
                    let st = &*ptr;
                    let over = st.deadline.is_some_and(|(end, _)| Instant::now() >= end);
                    // an answer just given: the owner reads it (after Continue the window stays and may be moved)
                    let answered_now = st.answer.is_some() && !st.answered;
                    (st.deadline.is_some(), st.leave || over || answered_now)
                };
                if leave {
                    // end a menu loop and a move loop, so that the window's owner runs again
                    let _ = EndMenu();
                    let _ = SendMessageW(hwnd, WM_CANCELMODE, None, None);
                }
                if redraw {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                {
                    // closing a window that waits is Stop
                    let st = &mut *ptr;
                    if st.req.wait && !st.answered && st.answer.is_none() {
                        st.answer = Some(Answer::Stop);
                    }
                }
                let _ = KillTimer(Some(hwnd), TICK_TIMER);
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                (*ptr).destroyed = true;
                (*ptr).target = None;
                LRESULT(0)
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
