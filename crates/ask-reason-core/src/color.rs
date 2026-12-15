//! Window color settings and test-mode switch: presets (`default`, `amber`, `blue`, `teal`, `purple`, `slate`, `test`),
//! 11 fine-grained color roles (`#RRGGBB`), `%LOCALAPPDATA%\ask-reason\settings.json` persistence (`"colors"`), and
//! `ASK_REASON_TEST_WINDOW`.

use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use crate::lang::Lang;

/// The environment variable that opens windows in test mode (collapsed initially, `[TEST]` badge, `colors.test`).
pub const ENV_TEST_WINDOW: &str = "ASK_REASON_TEST_WINDOW";

/// Whether `val` enables test-window mode (`1` or `true`, case-insensitive).
pub fn is_test_window_env(val: Option<&str>) -> bool {
    let Some(s) = val.map(str::trim) else {
        return false;
    };
    s == "1" || s.eq_ignore_ascii_case("true")
}

/// A color, eight bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const BLACK: Rgb = Rgb(0, 0, 0);
    pub const WHITE: Rgb = Rgb(255, 255, 255);

    /// `0xRRGGBB`.
    pub const fn hex(v: u32) -> Rgb {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// Parses `#RRGGBB` (case-insensitive).
    pub fn parse_hex(raw: &str) -> Result<Rgb, String> {
        let Some(digits) = raw.strip_prefix('#') else {
            return Err(format!("color must be #RRGGBB, not {raw:?}"));
        };
        if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("color must be #RRGGBB, not {raw:?}"));
        }
        let v = u32::from_str_radix(digits, 16)
            .map_err(|_| format!("color must be #RRGGBB, not {raw:?}"))?;
        Ok(Rgb::hex(v))
    }

    /// Formats as lowercase `#rrggbb`.
    pub fn to_hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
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

    /// Picks black or white for text on `self`, whichever has higher WCAG contrast (always >= 4.58:1).
    pub fn on_color(self) -> Rgb {
        if contrast(self, Rgb::BLACK) >= contrast(self, Rgb::WHITE) {
            Rgb::BLACK
        } else {
            Rgb::WHITE
        }
    }
}

/// The contrast ratio of two colors (WCAG 2.x): 1 to 21.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Whether colors apply to normal windows or test-mode windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    Normal,
    Test,
}

impl ColorMode {
    pub const ALL: [ColorMode; 2] = [ColorMode::Normal, ColorMode::Test];

    pub fn name(self) -> &'static str {
        match self {
            ColorMode::Normal => "normal",
            ColorMode::Test => "test",
        }
    }

    pub fn named(word: &str) -> Option<ColorMode> {
        match word {
            "normal" => Some(ColorMode::Normal),
            "test" => Some(ColorMode::Test),
            _ => None,
        }
    }
}

/// Dark or light appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorTheme {
    Dark,
    Light,
}

impl ColorTheme {
    pub const ALL: [ColorTheme; 2] = [ColorTheme::Dark, ColorTheme::Light];

    pub fn name(self) -> &'static str {
        match self {
            ColorTheme::Dark => "dark",
            ColorTheme::Light => "light",
        }
    }

    pub fn named(word: &str) -> Option<ColorTheme> {
        match word {
            "dark" => Some(ColorTheme::Dark),
            "light" => Some(ColorTheme::Light),
            _ => None,
        }
    }
}

/// A named palette preset (shared between ask-reason and op-reason).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorPreset {
    /// Application default (`amber` for normal, `test` for test mode).
    #[default]
    Default,
    /// Warm amber / gold (default for normal ask-reason windows).
    Amber,
    /// Blue (matches op-reason's default).
    Blue,
    /// Teal.
    Teal,
    /// Purple.
    Purple,
    /// Neutral Windows 11 slate.
    Slate,
    /// Magenta / purple (default for test-mode windows).
    Test,
}

impl ColorPreset {
    /// All 7 preset names accepted on the CLI and in `settings.json`.
    pub const ALL: [ColorPreset; 7] = [
        ColorPreset::Default,
        ColorPreset::Amber,
        ColorPreset::Blue,
        ColorPreset::Teal,
        ColorPreset::Purple,
        ColorPreset::Slate,
        ColorPreset::Test,
    ];

    /// The 6 concrete palettes (everything except `Default`).
    pub const CONCRETE: [ColorPreset; 6] = [
        ColorPreset::Amber,
        ColorPreset::Blue,
        ColorPreset::Teal,
        ColorPreset::Purple,
        ColorPreset::Slate,
        ColorPreset::Test,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ColorPreset::Default => "default",
            ColorPreset::Amber => "amber",
            ColorPreset::Blue => "blue",
            ColorPreset::Teal => "teal",
            ColorPreset::Purple => "purple",
            ColorPreset::Slate => "slate",
            ColorPreset::Test => "test",
        }
    }

    pub fn named(word: &str) -> Option<ColorPreset> {
        match word {
            "default" => Some(ColorPreset::Default),
            "amber" => Some(ColorPreset::Amber),
            "blue" => Some(ColorPreset::Blue),
            "teal" => Some(ColorPreset::Teal),
            "purple" => Some(ColorPreset::Purple),
            "slate" => Some(ColorPreset::Slate),
            "test" => Some(ColorPreset::Test),
            _ => None,
        }
    }

    /// Resolves `Default` to `Amber` (normal) or `Test` (test mode).
    pub fn resolve(self, mode: ColorMode) -> ColorPreset {
        match (self, mode) {
            (ColorPreset::Default, ColorMode::Normal) => ColorPreset::Amber,
            (ColorPreset::Default, ColorMode::Test) => ColorPreset::Test,
            (other, _) => other,
        }
    }

    pub fn description(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ColorPreset::Default, Lang::En) => "application default (normal: amber, test: test)",
            (ColorPreset::Default, Lang::Ja) => "既定 (通常時: amber、テスト時: test)",
            (ColorPreset::Amber, Lang::En) => "warm amber / gold (default for ask-reason)",
            (ColorPreset::Amber, Lang::Ja) => "アンバー / ウォームゴールド (ask-reason の既定)",
            (ColorPreset::Blue, Lang::En) => "blue (op-reason style)",
            (ColorPreset::Blue, Lang::Ja) => "ブルー (op-reason の既定色)",
            (ColorPreset::Teal, Lang::En) => "teal",
            (ColorPreset::Teal, Lang::Ja) => "ティール",
            (ColorPreset::Purple, Lang::En) => "purple",
            (ColorPreset::Purple, Lang::Ja) => "パープル",
            (ColorPreset::Slate, Lang::En) => "neutral slate",
            (ColorPreset::Slate, Lang::Ja) => "ニュートラルなスレート",
            (ColorPreset::Test, Lang::En) => "magenta / purple (default for test mode)",
            (ColorPreset::Test, Lang::Ja) => "マゼンタ / パープル (テスト時の既定)",
        }
    }
}

/// The 11 configurable color roles in `settings.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorRole {
    Background,
    HeaderBg,
    Surface,
    Border,
    Accent,
    Text,
    Secondary,
    CodeBg,
    BandBg,
    Caution,
    Critical,
}

impl ColorRole {
    pub const ALL: [ColorRole; 11] = [
        ColorRole::Background,
        ColorRole::HeaderBg,
        ColorRole::Surface,
        ColorRole::Border,
        ColorRole::Accent,
        ColorRole::Text,
        ColorRole::Secondary,
        ColorRole::CodeBg,
        ColorRole::BandBg,
        ColorRole::Caution,
        ColorRole::Critical,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ColorRole::Background => "background",
            ColorRole::HeaderBg => "header_bg",
            ColorRole::Surface => "surface",
            ColorRole::Border => "border",
            ColorRole::Accent => "accent",
            ColorRole::Text => "text",
            ColorRole::Secondary => "secondary",
            ColorRole::CodeBg => "code_bg",
            ColorRole::BandBg => "band_bg",
            ColorRole::Caution => "caution",
            ColorRole::Critical => "critical",
        }
    }

    pub fn named(word: &str) -> Option<ColorRole> {
        match word {
            "background" => Some(ColorRole::Background),
            "header_bg" => Some(ColorRole::HeaderBg),
            "surface" => Some(ColorRole::Surface),
            "border" => Some(ColorRole::Border),
            "accent" => Some(ColorRole::Accent),
            "text" => Some(ColorRole::Text),
            "secondary" => Some(ColorRole::Secondary),
            "code_bg" => Some(ColorRole::CodeBg),
            "band_bg" => Some(ColorRole::BandBg),
            "caution" => Some(ColorRole::Caution),
            "critical" => Some(ColorRole::Critical),
            _ => None,
        }
    }

    pub fn description(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ColorRole::Background, Lang::En) => "window background",
            (ColorRole::Background, Lang::Ja) => "ウィンドウ背景",
            (ColorRole::HeaderBg, Lang::En) => "header strip and caption background",
            (ColorRole::HeaderBg, Lang::Ja) => "ヘッダー帯・タイトルバー背景",
            (ColorRole::Surface, Lang::En) => "chips, toasts, Stop button, toggle surface",
            (ColorRole::Surface, Lang::Ja) => "チップ・トースト・ボタン・開閉トグル面",
            (ColorRole::Border, Lang::En) => "borders, dividers, bar track",
            (ColorRole::Border, Lang::Ja) => "枠線・区切り線・バーの背景",
            (ColorRole::Accent, Lang::En) => "app badge, Continue button, command program",
            (ColorRole::Accent, Lang::Ja) => "アプリバッジ・続けるボタン・コマンド名",
            (ColorRole::Text, Lang::En) => "primary text",
            (ColorRole::Text, Lang::Ja) => "主テキスト",
            (ColorRole::Secondary, Lang::En) => "labels, subtitle, caller, collapsed summary",
            (ColorRole::Secondary, Lang::Ja) => "補助テキスト・ラベル・折りたたみ要約",
            (ColorRole::CodeBg, Lang::En) => "command box background",
            (ColorRole::CodeBg, Lang::Ja) => "コマンド枠の背景",
            (ColorRole::BandBg, Lang::En) => "guidance band background",
            (ColorRole::BandBg, Lang::Ja) => "案内帯の背景",
            (ColorRole::Caution, Lang::En) => "caution mark, countdown bar, missing reason",
            (ColorRole::Caution, Lang::Ja) => "注意マーク・残り時間バー・理由なし",
            (ColorRole::Critical, Lang::En) => "warning footer, Stop button label",
            (ColorRole::Critical, Lang::Ja) => "警告フッター・やめるボタン文字",
        }
    }
}

/// The 11 base role colors of one preset and appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RolePalette {
    pub background: Rgb,
    pub header_bg: Rgb,
    pub surface: Rgb,
    pub border: Rgb,
    pub accent: Rgb,
    pub text: Rgb,
    pub secondary: Rgb,
    pub code_bg: Rgb,
    pub band_bg: Rgb,
    pub caution: Rgb,
    pub critical: Rgb,
}

impl RolePalette {
    pub fn get(&self, role: ColorRole) -> Rgb {
        match role {
            ColorRole::Background => self.background,
            ColorRole::HeaderBg => self.header_bg,
            ColorRole::Surface => self.surface,
            ColorRole::Border => self.border,
            ColorRole::Accent => self.accent,
            ColorRole::Text => self.text,
            ColorRole::Secondary => self.secondary,
            ColorRole::CodeBg => self.code_bg,
            ColorRole::BandBg => self.band_bg,
            ColorRole::Caution => self.caution,
            ColorRole::Critical => self.critical,
        }
    }

    pub fn set(&mut self, role: ColorRole, color: Rgb) {
        match role {
            ColorRole::Background => self.background = color,
            ColorRole::HeaderBg => self.header_bg = color,
            ColorRole::Surface => self.surface = color,
            ColorRole::Border => self.border = color,
            ColorRole::Accent => self.accent = color,
            ColorRole::Text => self.text = color,
            ColorRole::Secondary => self.secondary = color,
            ColorRole::CodeBg => self.code_bg = color,
            ColorRole::BandBg => self.band_bg = color,
            ColorRole::Caution => self.caution = color,
            ColorRole::Critical => self.critical = color,
        }
    }
}

/// The 11 base role colors of `preset` (resolving `Default` via `mode`) in `theme`.
pub fn base_roles(preset: ColorPreset, mode: ColorMode, theme: ColorTheme) -> RolePalette {
    match (preset.resolve(mode), theme) {
        (ColorPreset::Amber | ColorPreset::Default, ColorTheme::Dark) => RolePalette {
            background: Rgb::hex(0x211a12),
            header_bg: Rgb::hex(0x302517),
            surface: Rgb::hex(0x362b1d),
            border: Rgb::hex(0x6b5230),
            accent: Rgb::hex(0xf0a732),
            text: Rgb::hex(0xfff8ec),
            secondary: Rgb::hex(0xd4bc96),
            code_bg: Rgb::hex(0x16110b),
            band_bg: Rgb::hex(0x2e2213),
            caution: Rgb::hex(0xfde047),
            critical: Rgb::hex(0xff99a4),
        },
        (ColorPreset::Amber | ColorPreset::Default, ColorTheme::Light) => RolePalette {
            background: Rgb::hex(0xfdf9f2),
            header_bg: Rgb::hex(0xf9eed9),
            surface: Rgb::hex(0xffffff),
            border: Rgb::hex(0xe6cfa8),
            // Adjusted slightly darker than #b45309 so accent on code_bg (#f5ebd8) meets WCAG AA 4.5:1.
            accent: Rgb::hex(0xa84b06),
            text: Rgb::hex(0x291c0d),
            secondary: Rgb::hex(0x6e5538),
            code_bg: Rgb::hex(0xf5ebd8),
            band_bg: Rgb::hex(0xfef3c7),
            caution: Rgb::hex(0x9d5d00),
            critical: Rgb::hex(0xc42b1c),
        },
        (ColorPreset::Blue, ColorTheme::Dark) => RolePalette {
            background: Rgb::hex(0x0f1a2b),
            header_bg: Rgb::hex(0x162742),
            surface: Rgb::hex(0x1b2d47),
            border: Rgb::hex(0x2c4b75),
            accent: Rgb::hex(0x2e8cff),
            text: Rgb::hex(0xf1f6ff),
            secondary: Rgb::hex(0x9db7db),
            code_bg: Rgb::hex(0x0a121f),
            band_bg: Rgb::hex(0x142947),
            caution: Rgb::hex(0xfbbf24),
            critical: Rgb::hex(0xff99a4),
        },
        (ColorPreset::Blue, ColorTheme::Light) => RolePalette {
            background: Rgb::hex(0xf4f8ff),
            header_bg: Rgb::hex(0xe3effe),
            surface: Rgb::hex(0xffffff),
            border: Rgb::hex(0xbfd7f7),
            accent: Rgb::hex(0x0a66e0),
            text: Rgb::hex(0x0f1e36),
            secondary: Rgb::hex(0x456085),
            code_bg: Rgb::hex(0xeaf1fb),
            band_bg: Rgb::hex(0xe0eefe),
            caution: Rgb::hex(0x9d5d00),
            critical: Rgb::hex(0xc42b1c),
        },
        (ColorPreset::Teal, ColorTheme::Dark) => RolePalette {
            background: Rgb::hex(0x0f211e),
            header_bg: Rgb::hex(0x15302b),
            surface: Rgb::hex(0x1a3832),
            border: Rgb::hex(0x2b6156),
            accent: Rgb::hex(0x2dd4bf),
            text: Rgb::hex(0xecfdf5),
            secondary: Rgb::hex(0x99cfc3),
            code_bg: Rgb::hex(0x0a1614),
            band_bg: Rgb::hex(0x132f2a),
            caution: Rgb::hex(0xfde047),
            critical: Rgb::hex(0xff99a4),
        },
        (ColorPreset::Teal, ColorTheme::Light) => RolePalette {
            background: Rgb::hex(0xf2fbf9),
            header_bg: Rgb::hex(0xdff5f0),
            surface: Rgb::hex(0xffffff),
            border: Rgb::hex(0xb2e0d6),
            accent: Rgb::hex(0x0f766e),
            text: Rgb::hex(0x0d2924),
            secondary: Rgb::hex(0x3a675e),
            code_bg: Rgb::hex(0xe6f4f0),
            band_bg: Rgb::hex(0xccfbf1),
            caution: Rgb::hex(0x9d5d00),
            critical: Rgb::hex(0xc42b1c),
        },
        (ColorPreset::Purple, ColorTheme::Dark) => RolePalette {
            background: Rgb::hex(0x1b1629),
            header_bg: Rgb::hex(0x271f3d),
            surface: Rgb::hex(0x2d2445),
            border: Rgb::hex(0x51427a),
            accent: Rgb::hex(0xa78bfa),
            text: Rgb::hex(0xf5f3ff),
            secondary: Rgb::hex(0xbfb4e3),
            code_bg: Rgb::hex(0x120e1c),
            band_bg: Rgb::hex(0x231c38),
            caution: Rgb::hex(0xfde047),
            critical: Rgb::hex(0xff99a4),
        },
        (ColorPreset::Purple, ColorTheme::Light) => RolePalette {
            background: Rgb::hex(0xf8f6ff),
            header_bg: Rgb::hex(0xede8fe),
            surface: Rgb::hex(0xffffff),
            border: Rgb::hex(0xcfc4f7),
            accent: Rgb::hex(0x6d28d9),
            text: Rgb::hex(0x1e1438),
            secondary: Rgb::hex(0x574780),
            code_bg: Rgb::hex(0xefeafd),
            band_bg: Rgb::hex(0xede9fe),
            caution: Rgb::hex(0x9d5d00),
            critical: Rgb::hex(0xc42b1c),
        },
        (ColorPreset::Slate, ColorTheme::Dark) => RolePalette {
            background: Rgb::hex(0x202020),
            header_bg: Rgb::hex(0x282828),
            surface: Rgb::hex(0x2b2b2b),
            border: Rgb::hex(0x3c3c3c),
            accent: Rgb::hex(0x60cdff),
            text: Rgb::hex(0xffffff),
            secondary: Rgb::hex(0xa0a0a0),
            code_bg: Rgb::hex(0x141414),
            band_bg: Rgb::hex(0x1b2a36),
            caution: Rgb::hex(0xfce100),
            critical: Rgb::hex(0xff99a4),
        },
        (ColorPreset::Slate, ColorTheme::Light) => RolePalette {
            background: Rgb::hex(0xf9f9f9),
            header_bg: Rgb::hex(0xefefef),
            surface: Rgb::hex(0xffffff),
            border: Rgb::hex(0xe0e0e0),
            accent: Rgb::hex(0x005fb8),
            text: Rgb::hex(0x1a1a1a),
            secondary: Rgb::hex(0x595959),
            code_bg: Rgb::hex(0xf0f0f0),
            band_bg: Rgb::hex(0xeaf3fb),
            caution: Rgb::hex(0x9d5d00),
            critical: Rgb::hex(0xc42b1c),
        },
        (ColorPreset::Test, ColorTheme::Dark) => RolePalette {
            background: Rgb::hex(0x24142b),
            header_bg: Rgb::hex(0x351c40),
            surface: Rgb::hex(0x3a2245),
            border: Rgb::hex(0xa855f7),
            accent: Rgb::hex(0xe879f9),
            text: Rgb::hex(0xfdf4ff),
            secondary: Rgb::hex(0xd8b4fe),
            code_bg: Rgb::hex(0x180d1f),
            band_bg: Rgb::hex(0x32173d),
            caution: Rgb::hex(0xfde047),
            critical: Rgb::hex(0xfda4af),
        },
        (ColorPreset::Test, ColorTheme::Light) => RolePalette {
            background: Rgb::hex(0xfcf5ff),
            header_bg: Rgb::hex(0xf5e3fe),
            surface: Rgb::hex(0xffffff),
            border: Rgb::hex(0xd8b4fe),
            accent: Rgb::hex(0xa21caf),
            text: Rgb::hex(0x2e1038),
            secondary: Rgb::hex(0x6b3b7c),
            code_bg: Rgb::hex(0xf3e8ff),
            band_bg: Rgb::hex(0xfae8ff),
            caution: Rgb::hex(0x9d5d00),
            critical: Rgb::hex(0xbe123c),
        },
    }
}

/// Optional per-role `#RRGGBB` overrides for one appearance (dark or light).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoleOverrides {
    pub background: Option<Rgb>,
    pub header_bg: Option<Rgb>,
    pub surface: Option<Rgb>,
    pub border: Option<Rgb>,
    pub accent: Option<Rgb>,
    pub text: Option<Rgb>,
    pub secondary: Option<Rgb>,
    pub code_bg: Option<Rgb>,
    pub band_bg: Option<Rgb>,
    pub caution: Option<Rgb>,
    pub critical: Option<Rgb>,
}

impl RoleOverrides {
    pub fn get(&self, role: ColorRole) -> Option<Rgb> {
        match role {
            ColorRole::Background => self.background,
            ColorRole::HeaderBg => self.header_bg,
            ColorRole::Surface => self.surface,
            ColorRole::Border => self.border,
            ColorRole::Accent => self.accent,
            ColorRole::Text => self.text,
            ColorRole::Secondary => self.secondary,
            ColorRole::CodeBg => self.code_bg,
            ColorRole::BandBg => self.band_bg,
            ColorRole::Caution => self.caution,
            ColorRole::Critical => self.critical,
        }
    }

    pub fn set(&mut self, role: ColorRole, color: Option<Rgb>) {
        match role {
            ColorRole::Background => self.background = color,
            ColorRole::HeaderBg => self.header_bg = color,
            ColorRole::Surface => self.surface = color,
            ColorRole::Border => self.border = color,
            ColorRole::Accent => self.accent = color,
            ColorRole::Text => self.text = color,
            ColorRole::Secondary => self.secondary = color,
            ColorRole::CodeBg => self.code_bg = color,
            ColorRole::BandBg => self.band_bg = color,
            ColorRole::Caution => self.caution = color,
            ColorRole::Critical => self.critical = color,
        }
    }

    pub fn is_empty(&self) -> bool {
        ColorRole::ALL.iter().all(|r| self.get(*r).is_none())
    }

    fn to_json_object(&self) -> Map<String, Value> {
        let mut m = Map::new();
        for role in ColorRole::ALL {
            if let Some(c) = self.get(role) {
                m.insert(role.name().to_owned(), Value::String(c.to_hex()));
            }
        }
        m
    }
}

/// Color configuration for one mode (`normal` or `test`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModeColorConfig {
    pub preset: ColorPreset,
    pub dark: RoleOverrides,
    pub light: RoleOverrides,
}

impl ModeColorConfig {
    pub fn overrides(&self, theme: ColorTheme) -> &RoleOverrides {
        match theme {
            ColorTheme::Dark => &self.dark,
            ColorTheme::Light => &self.light,
        }
    }

    pub fn overrides_mut(&mut self, theme: ColorTheme) -> &mut RoleOverrides {
        match theme {
            ColorTheme::Dark => &mut self.dark,
            ColorTheme::Light => &mut self.light,
        }
    }

    pub fn is_default(&self) -> bool {
        self.preset == ColorPreset::Default && self.dark.is_empty() && self.light.is_empty()
    }

    fn to_json_object(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert(
            "preset".to_owned(),
            Value::String(self.preset.name().to_owned()),
        );
        if !self.dark.is_empty() {
            m.insert("dark".to_owned(), Value::Object(self.dark.to_json_object()));
        }
        if !self.light.is_empty() {
            m.insert(
                "light".to_owned(),
                Value::Object(self.light.to_json_object()),
            );
        }
        m
    }
}

/// Full `"colors"` section of `settings.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColorSettings {
    pub normal: ModeColorConfig,
    pub test: ModeColorConfig,
}

impl ColorSettings {
    pub fn mode(&self, mode: ColorMode) -> &ModeColorConfig {
        match mode {
            ColorMode::Normal => &self.normal,
            ColorMode::Test => &self.test,
        }
    }

    pub fn mode_mut(&mut self, mode: ColorMode) -> &mut ModeColorConfig {
        match mode {
            ColorMode::Normal => &mut self.normal,
            ColorMode::Test => &mut self.test,
        }
    }

    pub fn is_default(&self) -> bool {
        self.normal.is_default() && self.test.is_default()
    }

    /// Resolves the effective 11-role palette for `(mode, theme)`.
    pub fn resolve_roles(&self, mode: ColorMode, theme: ColorTheme) -> RolePalette {
        let cfg = self.mode(mode);
        let mut roles = base_roles(cfg.preset, mode, theme);
        let ov = cfg.overrides(theme);
        for role in ColorRole::ALL {
            if let Some(c) = ov.get(role) {
                roles.set(role, c);
            }
        }
        roles
    }
}

/// What reading the `"colors"` section of `settings.json` yielded.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoadedColors {
    /// Whether the file existed on disk.
    pub found: bool,
    /// Parsed color settings (valid entries kept even if another entry had an error).
    pub colors: ColorSettings,
    /// First read or parse error, if any.
    pub error: Option<String>,
}

/// Loads color settings from `settings.json` at `path`. Missing files return defaults with no error.
pub fn load_colors(path: &Path) -> LoadedColors {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LoadedColors::default(),
        Err(e) => {
            return LoadedColors {
                found: false,
                error: Some(format!("cannot read settings file: {e}")),
                ..LoadedColors::default()
            };
        }
    };
    parse_colors(&text)
}

/// Parses the `"colors"` section of a `settings.json` document.
pub fn parse_colors(text: &str) -> LoadedColors {
    let top: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return LoadedColors {
                found: true,
                error: Some(format!("settings file is not valid JSON: {e}")),
                ..LoadedColors::default()
            };
        }
    };
    let Some(obj) = top.as_object() else {
        return LoadedColors {
            found: true,
            error: Some("settings file must hold a JSON object".to_owned()),
            ..LoadedColors::default()
        };
    };
    let Some(colors_val) = obj.get("colors") else {
        return LoadedColors {
            found: true,
            ..LoadedColors::default()
        };
    };
    if colors_val.is_null() {
        return LoadedColors {
            found: true,
            ..LoadedColors::default()
        };
    }
    let Some(colors_obj) = colors_val.as_object() else {
        return LoadedColors {
            found: true,
            error: Some("\"colors\" must be a JSON object".to_owned()),
            ..LoadedColors::default()
        };
    };

    let mut out = ColorSettings::default();
    let mut errors: Vec<String> = Vec::new();
    for mode in ColorMode::ALL {
        let Some(mode_val) = colors_obj.get(mode.name()) else {
            continue;
        };
        if mode_val.is_null() {
            continue;
        }
        let Some(mode_obj) = mode_val.as_object() else {
            errors.push(format!("\"colors.{}\" must be a JSON object", mode.name()));
            continue;
        };
        let cfg = out.mode_mut(mode);
        if let Some(pv) = mode_obj.get("preset")
            && !pv.is_null()
        {
            match pv.as_str() {
                Some(s) => match ColorPreset::named(s) {
                    Some(p) => cfg.preset = p,
                    None => errors.push(format!(
                        "\"colors.{}.preset\": unknown preset {s:?}",
                        mode.name()
                    )),
                },
                None => errors.push(format!(
                    "\"colors.{}.preset\" must be a string",
                    mode.name()
                )),
            }
        }
        for theme in ColorTheme::ALL {
            let Some(tv) = mode_obj.get(theme.name()) else {
                continue;
            };
            if tv.is_null() {
                continue;
            }
            let Some(tobj) = tv.as_object() else {
                errors.push(format!(
                    "\"colors.{}.{}\" must be a JSON object",
                    mode.name(),
                    theme.name()
                ));
                continue;
            };
            let ov = cfg.overrides_mut(theme);
            for (k, v) in tobj {
                let Some(role) = ColorRole::named(k) else {
                    // Ignore unknown role names for forward compatibility.
                    continue;
                };
                if v.is_null() {
                    continue;
                }
                match v.as_str() {
                    Some(s) => match Rgb::parse_hex(s) {
                        Ok(rgb) => ov.set(role, Some(rgb)),
                        Err(e) => errors.push(format!(
                            "\"colors.{}.{}.{}\": {e}",
                            mode.name(),
                            theme.name(),
                            role.name()
                        )),
                    },
                    None => errors.push(format!(
                        "\"colors.{}.{}.{}\" must be a string",
                        mode.name(),
                        theme.name(),
                        role.name()
                    )),
                }
            }
        }
    }

    LoadedColors {
        found: true,
        colors: out,
        error: if errors.is_empty() {
            None
        } else {
            Some(errors.join("; "))
        },
    }
}

/// Updates `"colors"` in `settings.json` at `path`, preserving `"sound"` and unknown fields.
pub fn save_colors(path: &Path, colors: &ColorSettings) -> Result<(), String> {
    crate::sound::update_settings_file(path, |obj| {
        if colors.is_default() {
            // Preserve unknown keys inside "colors" if any existed; otherwise remove "colors".
            if let Some(Value::Object(existing)) = obj.get_mut("colors") {
                existing.remove("normal");
                existing.remove("test");
                if existing.is_empty() {
                    obj.remove("colors");
                }
            } else {
                obj.remove("colors");
            }
            return;
        }
        let mut colors_map = match obj.remove("colors") {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        for mode in ColorMode::ALL {
            let cfg = colors.mode(mode);
            if cfg.is_default() {
                colors_map.remove(mode.name());
            } else {
                colors_map.insert(mode.name().to_owned(), Value::Object(cfg.to_json_object()));
            }
        }
        if colors_map.is_empty() {
            obj.remove("colors");
        } else {
            obj.insert("colors".to_owned(), Value::Object(colors_map));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing_normalizes_and_rejects_bad_values() {
        assert_eq!(Rgb::parse_hex("#F0A732").unwrap(), Rgb::hex(0xf0a732));
        assert_eq!(Rgb::parse_hex("#f0a732").unwrap().to_hex(), "#f0a732");
        assert_eq!(Rgb::parse_hex("#000000").unwrap(), Rgb::BLACK);
        assert_eq!(Rgb::parse_hex("#FfFfFf").unwrap(), Rgb::WHITE);
        for bad in [
            "", "f0a732", "#fff", "#12345", "#1234567", "#zzzzzz", "#12345g",
        ] {
            assert!(Rgb::parse_hex(bad).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn on_color_always_achieves_wcag_aa() {
        for r in [0u8, 64, 128, 192, 255] {
            for g in [0u8, 64, 128, 192, 255] {
                for b in [0u8, 64, 128, 192, 255] {
                    let bg = Rgb(r, g, b);
                    let fg = bg.on_color();
                    let c = contrast(fg, bg);
                    assert!(c >= 4.5, "{bg:?}: on_color {fg:?} contrast {c:.2}");
                }
            }
        }
    }

    #[test]
    fn presets_and_roles_round_trip() {
        assert_eq!(ColorPreset::ALL.len(), 7);
        assert_eq!(ColorRole::ALL.len(), 11);
        for p in ColorPreset::ALL {
            assert_eq!(ColorPreset::named(p.name()), Some(p));
        }
        for r in ColorRole::ALL {
            assert_eq!(ColorRole::named(r.name()), Some(r));
        }
        assert_eq!(
            ColorPreset::Default.resolve(ColorMode::Normal),
            ColorPreset::Amber
        );
        assert_eq!(
            ColorPreset::Default.resolve(ColorMode::Test),
            ColorPreset::Test
        );
    }

    #[test]
    fn test_window_env_parsing() {
        assert!(is_test_window_env(Some("1")));
        assert!(is_test_window_env(Some("true")));
        assert!(is_test_window_env(Some("TRUE")));
        assert!(is_test_window_env(Some(" 1 ")));
        assert!(!is_test_window_env(None));
        assert!(!is_test_window_env(Some("")));
        assert!(!is_test_window_env(Some("0")));
        assert!(!is_test_window_env(Some("false")));
    }

    #[test]
    fn save_and_load_colors_preserves_sound_and_unknown_fields() {
        let dir =
            std::env::temp_dir().join(format!("ask-reason-color-{}", crate::log::random_u64()));
        let path = dir.join("settings.json");

        // Missing file loads cleanly as defaults
        let loaded = load_colors(&path);
        assert!(!loaded.found);
        assert_eq!(loaded.colors, ColorSettings::default());
        assert_eq!(loaded.error, None);

        // Existing sound + unknown field are preserved
        crate::log::ensure_dir(&dir).unwrap();
        fs::write(&path, r#"{"v":1,"sound":"marimba-ask","extra":123}"#).unwrap();

        let mut cfg = ColorSettings::default();
        cfg.normal.preset = ColorPreset::Teal;
        cfg.normal.dark.background = Some(Rgb::parse_hex("#112233").unwrap());
        cfg.test.light.accent = Some(Rgb::parse_hex("#AABBCC").unwrap());
        save_colors(&path, &cfg).unwrap();

        let raw: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["v"], 1);
        assert_eq!(raw["sound"], "marimba-ask");
        assert_eq!(raw["extra"], 123);
        assert_eq!(raw["colors"]["normal"]["preset"], "teal");
        assert_eq!(raw["colors"]["normal"]["dark"]["background"], "#112233");
        assert!(raw["colors"]["normal"].get("light").is_none());
        assert_eq!(raw["colors"]["test"]["preset"], "default");
        assert_eq!(raw["colors"]["test"]["light"]["accent"], "#aabbcc");

        let loaded = load_colors(&path);
        assert!(loaded.found);
        assert_eq!(loaded.error, None);
        assert_eq!(loaded.colors, cfg);

        // Effective resolution applies preset + overrides
        let dark_normal = loaded
            .colors
            .resolve_roles(ColorMode::Normal, ColorTheme::Dark);
        assert_eq!(dark_normal.background, Rgb::hex(0x112233));
        assert_eq!(
            dark_normal.accent,
            base_roles(ColorPreset::Teal, ColorMode::Normal, ColorTheme::Dark).accent
        );

        // Resetting everything to default removes "colors" while keeping "sound" and "extra"
        save_colors(&path, &ColorSettings::default()).unwrap();
        let raw: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(raw["sound"], "marimba-ask");
        assert_eq!(raw["extra"], 123);
        assert!(raw.get("colors").is_none());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn parse_colors_reports_errors_while_keeping_valid_entries() {
        let loaded = parse_colors(
            r##"{
                "v": 1,
                "colors": {
                    "normal": {
                        "preset": "blue",
                        "dark": { "background": "#123456", "accent": "not-a-hex", "future_role": "#000000" }
                    },
                    "test": {
                        "preset": "bogus"
                    }
                }
            }"##,
        );
        assert!(loaded.found);
        assert!(loaded.error.is_some());
        assert_eq!(loaded.colors.normal.preset, ColorPreset::Blue);
        assert_eq!(
            loaded.colors.normal.dark.background,
            Some(Rgb::hex(0x123456))
        );
        assert_eq!(loaded.colors.normal.dark.accent, None);
        assert_eq!(loaded.colors.test.preset, ColorPreset::Default);
    }
}
