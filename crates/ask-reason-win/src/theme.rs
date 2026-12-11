//! Adapted from op-reason (crates/op-reason-win/src/theme.rs).
//!
//! The two looks of ask-reason's windows and toasts: dark and light, as Windows' app mode says. The colors are the roles
//! of the window (background, text, the accent, the caution and critical colors, the band …); the window and the toasts
//! take every color from here.

/// Windows' app mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    /// From `AppsUseLightTheme` (`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`): 0 is dark;
    /// anything else, a missing value or one that cannot be read is light, Windows' default.
    pub fn from_apps_use_light_theme(value: Option<u32>) -> Theme {
        match value {
            Some(0) => Theme::Dark,
            _ => Theme::Light,
        }
    }
}

/// A color, eight bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// `0xRRGGBB`.
    pub const fn hex(v: u32) -> Rgb {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// The relative luminance of WCAG 2.x.
    pub fn luminance(self) -> f64 {
        let lin = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
    }
}

/// The contrast ratio of two colors (WCAG 2.x): 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The colors of one look, by role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// The window and its caption.
    pub background: Rgb,
    /// The title, the reason, the chips.
    pub text: Rgb,
    /// Labels, the subtitle, the time, the caller.
    pub secondary: Rgb,
    /// The note under the command.
    pub tertiary: Rgb,
    /// Chips, the toasts, Stop.
    pub surface: Rgb,
    /// The borders of chips and toasts; the bar's track.
    pub line: Rgb,
    pub code_bg: Rgb,
    pub code_border: Rgb,
    /// The command's words.
    pub code_text: Rgb,
    /// The program in the command, Continue, the marks of sign-ins.
    pub accent: Rgb,
    /// On the accent: the label of Continue.
    pub on_accent: Rgb,
    /// No reason given, the bar, the mark of administrator rights.
    pub caution: Rgb,
    /// On the caution color: the mark in the tile.
    pub on_caution: Rgb,
    /// The footer, Stop's label.
    pub critical: Rgb,
    /// The line after Continue.
    pub success: Rgb,
    /// Claude Code's dot.
    pub claude: Rgb,
    pub band_bg: Rgb,
    pub band_border: Rgb,
    pub band_title: Rgb,
    pub band_text: Rgb,
    /// The picture in the band: the screen, its frame, what comes on it.
    pub pic_screen: Rgb,
    pub pic_frame: Rgb,
    pub pic_window: Rgb,
}

/// The dark look, close to Windows 11's dark colors.
pub const DARK: Palette = Palette {
    background: Rgb::hex(0x202020),
    text: Rgb::hex(0xffffff),
    secondary: Rgb::hex(0xa0a0a0),
    tertiary: Rgb::hex(0x8a8a8a),
    surface: Rgb::hex(0x2b2b2b),
    line: Rgb::hex(0x3c3c3c),
    code_bg: Rgb::hex(0x141414),
    code_border: Rgb::hex(0x333333),
    code_text: Rgb::hex(0xd4d4d4),
    accent: Rgb::hex(0x60cdff),
    on_accent: Rgb::hex(0x000000),
    caution: Rgb::hex(0xfce100),
    on_caution: Rgb::hex(0x202020),
    critical: Rgb::hex(0xff99a4),
    success: Rgb::hex(0x6ccb5f),
    claude: Rgb::hex(0xc3a6ff),
    band_bg: Rgb::hex(0x1b2a36),
    band_border: Rgb::hex(0x2d4b63),
    band_title: Rgb::hex(0xe6f3fb),
    band_text: Rgb::hex(0x9cc9e8),
    pic_screen: Rgb::hex(0x15202a),
    pic_frame: Rgb::hex(0x9cc9e8),
    pic_window: Rgb::hex(0x3c3c3c),
};

/// The light look: the same roles in Windows 11's light colors.
pub const LIGHT: Palette = Palette {
    background: Rgb::hex(0xf9f9f9),
    text: Rgb::hex(0x1a1a1a),
    secondary: Rgb::hex(0x5d5d5d),
    tertiary: Rgb::hex(0x707070),
    surface: Rgb::hex(0xffffff),
    line: Rgb::hex(0xe0e0e0),
    code_bg: Rgb::hex(0xf0f0f0),
    code_border: Rgb::hex(0xdcdcdc),
    code_text: Rgb::hex(0x24292f),
    accent: Rgb::hex(0x005fb8),
    on_accent: Rgb::hex(0xffffff),
    caution: Rgb::hex(0x9d5d00),
    on_caution: Rgb::hex(0xffffff),
    critical: Rgb::hex(0xc42b1c),
    success: Rgb::hex(0x0f7b0f),
    claude: Rgb::hex(0x7e57c2),
    band_bg: Rgb::hex(0xeaf3fb),
    band_border: Rgb::hex(0xb3d3ee),
    band_title: Rgb::hex(0x0b3550),
    band_text: Rgb::hex(0x2d5f86),
    pic_screen: Rgb::hex(0xffffff),
    pic_frame: Rgb::hex(0x2d5f86),
    pic_window: Rgb::hex(0xd0d0d0),
};

/// The palette of a look.
pub fn palette(theme: Theme) -> &'static Palette {
    match theme {
        Theme::Dark => &DARK,
        Theme::Light => &LIGHT,
    }
}

/// A text color and the background it is drawn on.
type Pair = fn(&Palette) -> (Rgb, Rgb);

/// Every text color of the windows and the toasts on its background: each must meet 4.5:1 (WCAG AA) in both looks.
pub const TEXT_PAIRS: &[(&str, Pair)] = &[
    ("text on the background", |p| (p.text, p.background)),
    ("secondary on the background", |p| {
        (p.secondary, p.background)
    }),
    ("tertiary on the background", |p| (p.tertiary, p.background)),
    ("text on the surface (chips, toasts)", |p| {
        (p.text, p.surface)
    }),
    ("secondary on the surface (toasts)", |p| {
        (p.secondary, p.surface)
    }),
    ("the command's words", |p| (p.code_text, p.code_bg)),
    ("the command's program", |p| (p.accent, p.code_bg)),
    ("no reason given on the background", |p| {
        (p.caution, p.background)
    }),
    ("the footer on the background", |p| {
        (p.critical, p.background)
    }),
    ("the line after Continue", |p| (p.success, p.background)),
    ("Continue's label", |p| (p.on_accent, p.accent)),
    ("Stop's label", |p| (p.critical, p.surface)),
    ("the band's title", |p| (p.band_title, p.band_bg)),
    ("the band's line", |p| (p.band_text, p.band_bg)),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_from_the_registry_value() {
        assert_eq!(Theme::from_apps_use_light_theme(Some(0)), Theme::Dark);
        assert_eq!(Theme::from_apps_use_light_theme(Some(1)), Theme::Light);
        assert_eq!(Theme::from_apps_use_light_theme(Some(2)), Theme::Light);
        assert_eq!(Theme::from_apps_use_light_theme(None), Theme::Light);
    }

    #[test]
    fn every_text_color_meets_aa_on_its_background() {
        for theme in [Theme::Dark, Theme::Light] {
            let p = palette(theme);
            for (name, pair) in TEXT_PAIRS {
                let (fg, bg) = pair(p);
                let c = contrast(fg, bg);
                assert!(c >= 4.5, "{theme:?}: {name} is {c:.2}:1 ({fg:?} on {bg:?})");
            }
        }
    }

    #[test]
    fn contrast_of_black_and_white() {
        let c = contrast(Rgb::hex(0x000000), Rgb::hex(0xffffff));
        assert!((c - 21.0).abs() < 1e-9, "{c}");
    }
}
