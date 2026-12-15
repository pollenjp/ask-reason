//! Adapted from op-reason (crates/op-reason-win/src/theme.rs).
//!
//! The looks of ask-reason's windows and toasts: dark and light (as Windows' app mode says), built from the shared
//! color presets (`amber`, `blue`, `teal`, `purple`, `slate`, `test`) plus any 11-role overrides in
//! `%LOCALAPPDATA%\ask-reason\settings.json`.

pub use ask_reason_core::color::{
    ColorMode, ColorPreset, ColorRole, ColorSettings, ColorTheme, Rgb, contrast,
};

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

    pub fn to_color_theme(self) -> ColorTheme {
        match self {
            Theme::Dark => ColorTheme::Dark,
            Theme::Light => ColorTheme::Light,
        }
    }
}

/// The colors of one look, by role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// The window background.
    pub background: Rgb,
    /// The header strip and Windows 11 DWM caption color.
    pub header_bg: Rgb,
    /// The title, the reason, the chips.
    pub text: Rgb,
    /// Labels, the subtitle, the time, the caller, the collapsed summary.
    pub secondary: Rgb,
    /// The note under the command.
    pub tertiary: Rgb,
    /// Chips, the toasts, Stop, the header toggle box.
    pub surface: Rgb,
    /// The borders of chips, header divider and toasts; the bar's track.
    pub line: Rgb,
    pub code_bg: Rgb,
    pub code_border: Rgb,
    /// The command's words.
    pub code_text: Rgb,
    /// The program in the command, Continue, the app badge, the marks of sign-ins.
    pub accent: Rgb,
    /// On the accent: the label of Continue, the app badge text.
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
    /// The `[TEST]` badge fill and text.
    pub test_pill_bg: Rgb,
    pub test_pill_fg: Rgb,
}

/// Builds the full [`Palette`] for `preset` (resolving `Default` via `mode`) in `theme`.
pub fn preset_palette(preset: ColorPreset, mode: ColorMode, theme: Theme) -> Palette {
    let resolved = preset.resolve(mode);
    let ct = theme.to_color_theme();
    let roles = ask_reason_core::color::base_roles(resolved, mode, ct);
    let on_accent = roles.accent.on_color();
    let on_caution = roles.caution.on_color();
    let (test_pill_bg, test_pill_fg) = match theme {
        Theme::Dark => (Rgb::hex(0x4a1259), Rgb::hex(0xf5d0fe)),
        Theme::Light => (Rgb::hex(0xf5d0fe), Rgb::hex(0x701a75)),
    };
    let (success, claude) = match theme {
        Theme::Dark => (Rgb::hex(0x6ccb5f), Rgb::hex(0xc3a6ff)),
        Theme::Light => (Rgb::hex(0x0f7b0f), Rgb::hex(0x7e57c2)),
    };
    let (
        tertiary,
        code_text,
        band_border,
        band_title,
        band_text,
        pic_screen,
        pic_frame,
        pic_window,
    ) = match (resolved, theme) {
        (ColorPreset::Amber | ColorPreset::Default, Theme::Dark) => (
            Rgb::hex(0xb8a07a),
            Rgb::hex(0xf7efe0),
            Rgb::hex(0x785626),
            Rgb::hex(0xfef3c7),
            Rgb::hex(0xfcd34d),
            Rgb::hex(0x1b140c),
            Rgb::hex(0xfcd34d),
            Rgb::hex(0x4a3922),
        ),
        (ColorPreset::Amber | ColorPreset::Default, Theme::Light) => (
            Rgb::hex(0x6b563c),
            Rgb::hex(0x291c0d),
            Rgb::hex(0xf59e0b),
            Rgb::hex(0x78350f),
            Rgb::hex(0x8a3c0c),
            Rgb::hex(0xffffff),
            Rgb::hex(0x92400e),
            Rgb::hex(0xe2cda8),
        ),
        (ColorPreset::Blue, Theme::Dark) => (
            Rgb::hex(0x88a5cc),
            Rgb::hex(0xe2edff),
            Rgb::hex(0x2b558c),
            Rgb::hex(0xdbeafe),
            Rgb::hex(0x93c5fd),
            Rgb::hex(0x0c192d),
            Rgb::hex(0x93c5fd),
            Rgb::hex(0x2c4b75),
        ),
        (ColorPreset::Blue, Theme::Light) => (
            Rgb::hex(0x526b8f),
            Rgb::hex(0x0f1e36),
            Rgb::hex(0x9ec5f8),
            Rgb::hex(0x0b3566),
            Rgb::hex(0x1f5596),
            Rgb::hex(0xffffff),
            Rgb::hex(0x1f5596),
            Rgb::hex(0xc8dcf7),
        ),
        (ColorPreset::Teal, Theme::Dark) => (
            Rgb::hex(0x86bdb1),
            Rgb::hex(0xdcfce7),
            Rgb::hex(0x236b5d),
            Rgb::hex(0xccfbf1),
            Rgb::hex(0x5eead4),
            Rgb::hex(0x0b1d1a),
            Rgb::hex(0x5eead4),
            Rgb::hex(0x25544b),
        ),
        (ColorPreset::Teal, Theme::Light) => (
            Rgb::hex(0x467269),
            Rgb::hex(0x0d2924),
            Rgb::hex(0x5eead4),
            Rgb::hex(0x134e4a),
            Rgb::hex(0x115e59),
            Rgb::hex(0xffffff),
            Rgb::hex(0x115e59),
            Rgb::hex(0xbce3da),
        ),
        (ColorPreset::Purple, Theme::Dark) => (
            Rgb::hex(0xa89cd0),
            Rgb::hex(0xede9fe),
            Rgb::hex(0x6d54b5),
            Rgb::hex(0xede9fe),
            Rgb::hex(0xc4b5fd),
            Rgb::hex(0x171226),
            Rgb::hex(0xc4b5fd),
            Rgb::hex(0x433666),
        ),
        (ColorPreset::Purple, Theme::Light) => (
            Rgb::hex(0x63548c),
            Rgb::hex(0x1e1438),
            Rgb::hex(0xa78bfa),
            Rgb::hex(0x4c1d95),
            Rgb::hex(0x5b21b6),
            Rgb::hex(0xffffff),
            Rgb::hex(0x5b21b6),
            Rgb::hex(0xd6cbf7),
        ),
        (ColorPreset::Slate, Theme::Dark) => (
            Rgb::hex(0x8a8a8a),
            Rgb::hex(0xd4d4d4),
            Rgb::hex(0x2d4b63),
            Rgb::hex(0xe6f3fb),
            Rgb::hex(0x9cc9e8),
            Rgb::hex(0x15202a),
            Rgb::hex(0x9cc9e8),
            Rgb::hex(0x3c3c3c),
        ),
        (ColorPreset::Slate, Theme::Light) => (
            Rgb::hex(0x6e6e6e),
            Rgb::hex(0x24292f),
            Rgb::hex(0xb3d3ee),
            Rgb::hex(0x0b3550),
            Rgb::hex(0x2d5f86),
            Rgb::hex(0xffffff),
            Rgb::hex(0x2d5f86),
            Rgb::hex(0xd0d0d0),
        ),
        (ColorPreset::Test, Theme::Dark) => (
            Rgb::hex(0xc39ee8),
            Rgb::hex(0xfaf5ff),
            Rgb::hex(0x9333ea),
            Rgb::hex(0xf5d0fe),
            Rgb::hex(0xe9d5ff),
            Rgb::hex(0x1f0f29),
            Rgb::hex(0xe9d5ff),
            Rgb::hex(0x582c73),
        ),
        (ColorPreset::Test, Theme::Light) => (
            Rgb::hex(0x6e4280),
            Rgb::hex(0x2e1038),
            Rgb::hex(0xe879f9),
            Rgb::hex(0x581c87),
            Rgb::hex(0x7e22ce),
            Rgb::hex(0xffffff),
            Rgb::hex(0x7e22ce),
            Rgb::hex(0xe2c7f7),
        ),
    };

    Palette {
        background: roles.background,
        header_bg: roles.header_bg,
        text: roles.text,
        secondary: roles.secondary,
        tertiary,
        surface: roles.surface,
        line: roles.border,
        code_bg: roles.code_bg,
        code_border: roles.border,
        code_text,
        accent: roles.accent,
        on_accent,
        caution: roles.caution,
        on_caution,
        critical: roles.critical,
        success,
        claude,
        band_bg: roles.band_bg,
        band_border,
        band_title,
        band_text,
        pic_screen,
        pic_frame,
        pic_window,
        test_pill_bg,
        test_pill_fg,
    }
}

/// Resolves the effective [`Palette`] from `settings`, `mode`, and `theme`, recomputing `on_accent` and `on_caution`
/// from relative luminance whenever `accent` or `caution` is overridden.
pub fn resolve_palette(settings: &ColorSettings, mode: ColorMode, theme: Theme) -> Palette {
    let cfg = settings.mode(mode);
    let mut p = preset_palette(cfg.preset, mode, theme);
    let ov = cfg.overrides(theme.to_color_theme());
    if let Some(c) = ov.background {
        p.background = c;
    }
    if let Some(c) = ov.header_bg {
        p.header_bg = c;
    }
    if let Some(c) = ov.surface {
        p.surface = c;
    }
    if let Some(c) = ov.border {
        p.line = c;
        p.code_border = c;
        p.band_border = c;
    }
    if let Some(c) = ov.accent {
        p.accent = c;
        p.on_accent = c.on_color();
    }
    if let Some(c) = ov.text {
        p.text = c;
        p.code_text = c;
    }
    if let Some(c) = ov.secondary {
        p.secondary = c;
        p.tertiary = c;
    }
    if let Some(c) = ov.code_bg {
        p.code_bg = c;
    }
    if let Some(c) = ov.band_bg {
        p.band_bg = c;
    }
    if let Some(c) = ov.caution {
        p.caution = c;
        p.on_caution = c.on_color();
    }
    if let Some(c) = ov.critical {
        p.critical = c;
    }
    p
}

/// The default normal palette of a look (`amber`).
pub fn palette(theme: Theme) -> Palette {
    preset_palette(ColorPreset::Default, ColorMode::Normal, theme)
}

/// Loads color settings from `%LOCALAPPDATA%\ask-reason\settings.json`, falling back safely to defaults on any error.
pub fn load_settings() -> ColorSettings {
    ask_reason_core::sound::settings_path(true, &|k| std::env::var(k).ok())
        .map(|p| ask_reason_core::color::load_colors(&p).colors)
        .unwrap_or_default()
}

/// A text color and the background it is drawn on.
type Pair = fn(&Palette) -> (Rgb, Rgb);

/// Every text color of the windows and the toasts on its background: each must meet 4.5:1 (WCAG AA) in every preset
/// and both looks.
pub const TEXT_PAIRS: &[(&str, Pair)] = &[
    ("text on the background", |p| (p.text, p.background)),
    ("secondary on the background", |p| {
        (p.secondary, p.background)
    }),
    ("tertiary on the background", |p| (p.tertiary, p.background)),
    ("text on the header", |p| (p.text, p.header_bg)),
    ("secondary on the header", |p| (p.secondary, p.header_bg)),
    ("text on the surface (chips, toasts)", |p| {
        (p.text, p.surface)
    }),
    ("secondary on the surface (toasts, toggle)", |p| {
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
    ("Continue's label and app badge", |p| {
        (p.on_accent, p.accent)
    }),
    ("UAC tile mark", |p| (p.on_caution, p.caution)),
    ("Stop's label", |p| (p.critical, p.surface)),
    ("the band's title", |p| (p.band_title, p.band_bg)),
    ("the band's line", |p| (p.band_text, p.band_bg)),
    ("the TEST badge", |p| (p.test_pill_fg, p.test_pill_bg)),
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
    fn every_preset_and_look_meets_wcag_aa() {
        for preset in ColorPreset::CONCRETE {
            for theme in [Theme::Dark, Theme::Light] {
                let p = preset_palette(preset, ColorMode::Normal, theme);
                for (name, pair) in TEXT_PAIRS {
                    let (fg, bg) = pair(&p);
                    let c = contrast(fg, bg);
                    assert!(
                        c >= 4.5,
                        "{preset:?}/{theme:?}: {name} is {c:.2}:1 ({fg:?} on {bg:?})"
                    );
                }
            }
        }
    }

    #[test]
    fn default_normal_is_amber_and_default_test_is_test() {
        for theme in [Theme::Dark, Theme::Light] {
            assert_eq!(
                preset_palette(ColorPreset::Default, ColorMode::Normal, theme),
                preset_palette(ColorPreset::Amber, ColorMode::Normal, theme)
            );
            assert_eq!(
                preset_palette(ColorPreset::Default, ColorMode::Test, theme),
                preset_palette(ColorPreset::Test, ColorMode::Test, theme)
            );
        }
    }

    #[test]
    fn overrides_apply_and_recompute_on_colors() {
        let mut settings = ColorSettings::default();
        settings.normal.preset = ColorPreset::Slate;
        settings.normal.dark.background = Some(Rgb::hex(0x101010));
        settings.normal.dark.header_bg = Some(Rgb::hex(0x181818));
        settings.normal.dark.accent = Some(Rgb::hex(0x112233)); // dark accent -> white on_accent
        settings.normal.dark.caution = Some(Rgb::hex(0xffee00)); // bright caution -> black on_caution

        let p = resolve_palette(&settings, ColorMode::Normal, Theme::Dark);
        assert_eq!(p.background, Rgb::hex(0x101010));
        assert_eq!(p.header_bg, Rgb::hex(0x181818));
        assert_eq!(p.accent, Rgb::hex(0x112233));
        assert_eq!(p.on_accent, Rgb::WHITE);
        assert_eq!(p.caution, Rgb::hex(0xffee00));
        assert_eq!(p.on_caution, Rgb::BLACK);
        assert!(contrast(p.on_accent, p.accent) >= 4.5);
        assert!(contrast(p.on_caution, p.caution) >= 4.5);
    }

    #[test]
    fn contrast_of_black_and_white() {
        let c = contrast(Rgb::hex(0x000000), Rgb::hex(0xffffff));
        assert!((c - 21.0).abs() < 1e-9, "{c}");
    }
}
