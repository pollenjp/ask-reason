//! Adapted from op-reason (crates/op-reason-win/src/settings_ui.rs).
//!
//! Portable texts, control IDs, and view-model helpers for the Windows settings window so Linux tests cover them too.

use ask_reason_core::color::{ColorMode, ColorPreset, ColorRole, ColorSettings, ColorTheme, Rgb};
use ask_reason_core::lang::Lang;
use ask_reason_core::settings::{LangSetting, StartMenuState, StartMenuStatus};
use ask_reason_core::sound::{self, Preset, Setting as SoundSetting, Sound};

/// Control IDs of the settings window (Windows tests find controls by these).
pub mod ids {
    pub const LANG: u16 = 101;
    pub const SOUND: u16 = 102;
    pub const SOUND_TEST: u16 = 103;
    pub const SOUND_BROWSE: u16 = 104;
    pub const SOUND_PATH: u16 = 105;
    pub const WIN_NOTIFY: u16 = 106;

    pub const COLOR_MODE: u16 = 110;
    pub const COLOR_THEME: u16 = 111;
    pub const COLOR_PRESET: u16 = 112;
    pub const COLOR_PREVIEW: u16 = 113;
    pub const COLOR_RESET_MODE: u16 = 114;
    pub const COLOR_ROLE: u16 = 115;
    pub const COLOR_SWATCH: u16 = 116;
    pub const COLOR_HEX: u16 = 117;
    pub const COLOR_PICK: u16 = 118;
    pub const COLOR_RESET_ROLE: u16 = 119;

    pub const START_MENU: u16 = 130;
    pub const FOLDER_PATH: u16 = 131;
    pub const OPEN_FOLDER: u16 = 132;

    pub const STATUS: u16 = 140;
    pub const REFRESH: u16 = 141;
    /// `IDCANCEL`, so Esc closes the window too.
    pub const CLOSE: u16 = 2;
}

/// Fixed UI strings of the settings window in one language.
pub struct Texts {
    pub title: &'static str,
    pub general_group: &'static str,
    pub language: &'static str,
    /// `auto`, `en`, `ja` (in combo box order).
    pub lang_choices: [&'static str; 3],
    pub sound_label: &'static str,
    /// Default, 8 built-in presets, Custom WAV file…, Off (in combo box order).
    pub sound_choices: [&'static str; 11],
    pub sound_test: &'static str,
    pub sound_browse: &'static str,
    pub sound_path_label: &'static str,
    pub sound_wav_filter: &'static str,
    pub sound_test_failed: &'static str,
    pub win_notify: &'static str,
    pub colors_group: &'static str,
    pub color_mode_choices: [&'static str; 2],
    pub color_theme_choices: [&'static str; 2],
    pub color_preset_label: &'static str,
    pub color_preview: &'static str,
    pub color_reset_mode: &'static str,
    pub color_role_label: &'static str,
    pub color_role_choices: [&'static str; 11],
    pub color_pick: &'static str,
    pub color_reset_role: &'static str,
    pub color_invalid_hex: &'static str,
    pub start_menu_group: &'static str,
    pub start_menu: &'static str,
    pub folder_label: &'static str,
    pub open_folder: &'static str,
    pub refresh: &'static str,
    pub close: &'static str,
    pub working: &'static str,
    pub saved: &'static str,
    pub preview_opened: &'static str,
    pub folder_opened: &'static str,
}

pub fn texts(lang: Lang) -> Texts {
    match lang {
        Lang::En => Texts {
            title: "ask-reason settings",
            general_group: "General, sound, and notifications",
            language: "Language",
            lang_choices: ["Auto (ASK_REASON_LANG / English)", "English", "日本語"],
            sound_label: "Notification sound",
            sound_choices: [
                "Default (crystal-ask)",
                "Crystal Chime — ask (crystal-ask)",
                "Crystal Chime — op (crystal-op)",
                "Soft Marimba — ask (marimba-ask)",
                "Soft Marimba — op (marimba-op)",
                "Crisp Synth — ask (synth-ask)",
                "Crisp Synth — op (synth-op)",
                "Minimal Pip — ask (minimal-ask)",
                "Minimal Pip — op (minimal-op)",
                "Custom WAV file…",
                "Off (silent)",
            ],
            sound_test: "Test",
            sound_browse: "Browse…",
            sound_path_label: "Custom WAV",
            sound_wav_filter: "WAV audio files (*.wav)",
            sound_test_failed: "Could not play the selected WAV file.",
            win_notify: "Show Windows notification (silent; cleared when window closes, kept on timeout)",
            colors_group: "Window colors",
            color_mode_choices: ["Normal", "Test"],
            color_theme_choices: ["Dark", "Light"],
            color_preset_label: "Preset",
            color_preview: "Preview",
            color_reset_mode: "Reset all",
            color_role_label: "Role",
            color_role_choices: [
                "Background (background)",
                "Header bar (header_bg)",
                "Card surface (surface)",
                "Border (border)",
                "Accent (accent)",
                "Primary text (text)",
                "Secondary text (secondary)",
                "Command box (code_bg)",
                "Guidance band (band_bg)",
                "Caution (caution)",
                "Critical (critical)",
            ],
            color_pick: "Pick…",
            color_reset_role: "Reset",
            color_invalid_hex: "Color must be #RRGGBB (6 hex digits).",
            start_menu_group: "Start menu and files",
            start_menu: "Add ask-reason settings to the Start menu",
            folder_label: "Config & logs",
            open_folder: "Open folder",
            refresh: "Refresh",
            close: "Close",
            working: "Working…",
            saved: "Saved.",
            preview_opened: "Opened color preview window (auto-closes in 15s).",
            folder_opened: "Opened folder in Explorer.",
        },
        Lang::Ja => Texts {
            title: "ask-reason の設定",
            general_group: "一般・通知音・Windows 通知",
            language: "言語",
            lang_choices: ["自動 (ASK_REASON_LANG / 英語)", "English", "日本語"],
            sound_label: "通知音",
            sound_choices: [
                "既定 (crystal-ask)",
                "クリスタル・チャイム — ask (crystal-ask)",
                "クリスタル・チャイム — op (crystal-op)",
                "ソフト・マリンバ — ask (marimba-ask)",
                "ソフト・マリンバ — op (marimba-op)",
                "クリスプ・シンセ — ask (synth-ask)",
                "クリスプ・シンセ — op (synth-op)",
                "ミニマル・ピップ — ask (minimal-ask)",
                "ミニマル・ピップ — op (minimal-op)",
                "カスタム WAV ファイル…",
                "オフ (無音)",
            ],
            sound_test: "試聴",
            sound_browse: "参照…",
            sound_path_label: "カスタム WAV",
            sound_wav_filter: "WAV 音声ファイル (*.wav)",
            sound_test_failed: "選択中の WAV ファイルを再生できませんでした。",
            win_notify: "Windows 通知を出す (サイレント・ウィンドウを閉じると消去、タイムアウト時は履歴を残す)",
            colors_group: "ウィンドウ配色",
            color_mode_choices: ["通常", "テスト"],
            color_theme_choices: ["ダーク", "ライト"],
            color_preset_label: "プリセット",
            color_preview: "プレビュー",
            color_reset_mode: "すべて戻す",
            color_role_label: "ロール",
            color_role_choices: [
                "背景 (background)",
                "ヘッダー帯 (header_bg)",
                "カード面 (surface)",
                "枠線 (border)",
                "アクセント (accent)",
                "主テキスト (text)",
                "補助文字 (secondary)",
                "コマンド枠 (code_bg)",
                "案内帯 (band_bg)",
                "注意色 (caution)",
                "警告色 (critical)",
            ],
            color_pick: "色を選択…",
            color_reset_role: "戻す",
            color_invalid_hex: "色は #RRGGBB (16進6桁) で入力してください。",
            start_menu_group: "スタートメニューとフォルダ",
            start_menu: "スタートメニューに ask-reason の設定を登録する",
            folder_label: "設定・ログ",
            open_folder: "フォルダを開く",
            refresh: "読み直す",
            close: "閉じる",
            working: "処理しています…",
            saved: "保存しました。",
            preview_opened: "カラープレビューウィンドウを開きました (15秒で自動終了)。",
            folder_opened: "エクスプローラーでフォルダを開きました。",
        },
    }
}

pub fn not_started(lang: Lang, why: &str) -> String {
    match lang {
        Lang::En => format!("the settings window could not be started: {why}"),
        Lang::Ja => format!("設定画面を起動できませんでした: {why}"),
    }
}

pub fn lang_index(saved: Option<Lang>) -> usize {
    match saved {
        None => 0,
        Some(Lang::En) => 1,
        Some(Lang::Ja) => 2,
    }
}

pub fn lang_from_index(index: usize) -> LangSetting {
    match index {
        1 => LangSetting::En,
        2 => LangSetting::Ja,
        _ => LangSetting::Auto,
    }
}

pub const SOUND_CUSTOM_INDEX: usize = 9;
pub const SOUND_OFF_INDEX: usize = 10;

pub fn sound_index(setting: Option<&SoundSetting>) -> usize {
    match setting {
        None | Some(SoundSetting::Default) => 0,
        Some(SoundSetting::Sound(Sound::Preset(p))) => {
            1 + Preset::ALL.iter().position(|&x| x == *p).unwrap_or(0)
        }
        Some(SoundSetting::Sound(Sound::File(_))) => SOUND_CUSTOM_INDEX,
        Some(SoundSetting::Sound(Sound::Off)) => SOUND_OFF_INDEX,
    }
}

/// Returns `None` for "Custom WAV file…", which opens the file picker.
pub fn sound_from_index(index: usize) -> Option<SoundSetting> {
    match index {
        0 => Some(SoundSetting::Default),
        1..=8 => Some(SoundSetting::Sound(Sound::Preset(Preset::ALL[index - 1]))),
        SOUND_CUSTOM_INDEX => None,
        SOUND_OFF_INDEX => Some(SoundSetting::Sound(Sound::Off)),
        _ => Some(SoundSetting::Default),
    }
}

pub fn sound_effective(env: Option<&str>, setting: Option<&SoundSetting>) -> Sound {
    sound::resolve_with_source(env, setting).0
}

pub fn sound_can_test(env: Option<&str>, setting: Option<&SoundSetting>) -> bool {
    sound_effective(env, setting) != Sound::Off
}

pub fn sound_path_text(
    lang: Lang,
    env: Option<&str>,
    setting: Option<&SoundSetting>,
    file_exists: impl Fn(&str) -> bool,
) -> String {
    if let Some(SoundSetting::Sound(Sound::File(path))) = setting {
        if !file_exists(path) {
            return match lang {
                Lang::En => format!("{path} (file not found)"),
                Lang::Ja => format!("{path} (ファイルが見つかりません)"),
            };
        }
        return path.clone();
    }
    if let Some(v) = env.map(str::trim).filter(|v| !v.is_empty()) {
        return match lang {
            Lang::En => format!("Overridden by ASK_REASON_SOUND={v}"),
            Lang::Ja => format!("環境変数 ASK_REASON_SOUND={v} が優先中"),
        };
    }
    "-".to_owned()
}

pub fn color_preset_choices(lang: Lang, mode: ColorMode) -> [&'static str; 7] {
    match (lang, mode) {
        (Lang::En, ColorMode::Normal) => [
            "Default (Amber)",
            "Amber (ask-reason)",
            "Blue (op-reason)",
            "Teal",
            "Purple",
            "Slate (Neutral)",
            "Test (Magenta)",
        ],
        (Lang::En, ColorMode::Test) => [
            "Default (Test)",
            "Amber (ask-reason)",
            "Blue (op-reason)",
            "Teal",
            "Purple",
            "Slate (Neutral)",
            "Test (Magenta)",
        ],
        (Lang::Ja, ColorMode::Normal) => [
            "既定 (アンバー)",
            "アンバー (ask-reason)",
            "ブルー (op-reason)",
            "ティール",
            "パープル",
            "スレート (中立)",
            "テスト (マゼンタ)",
        ],
        (Lang::Ja, ColorMode::Test) => [
            "既定 (テスト)",
            "アンバー (ask-reason)",
            "ブルー (op-reason)",
            "ティール",
            "パープル",
            "スレート (中立)",
            "テスト (マゼンタ)",
        ],
    }
}

pub fn color_mode_from_index(index: usize) -> ColorMode {
    match index {
        1 => ColorMode::Test,
        _ => ColorMode::Normal,
    }
}

pub fn color_theme_from_index(index: usize) -> ColorTheme {
    match index {
        1 => ColorTheme::Light,
        _ => ColorTheme::Dark,
    }
}

pub fn color_role_from_index(index: usize) -> ColorRole {
    ColorRole::ALL
        .get(index)
        .copied()
        .unwrap_or(ColorRole::Background)
}

pub fn color_preset_index(colors: &ColorSettings, mode: ColorMode) -> usize {
    let preset = colors.mode(mode).preset;
    ColorPreset::ALL
        .iter()
        .position(|&p| p == preset)
        .unwrap_or(0)
}

pub fn color_preset_from_index(index: usize) -> ColorPreset {
    ColorPreset::ALL
        .get(index)
        .copied()
        .unwrap_or(ColorPreset::Default)
}

/// Returns `(effective_rgb, "#rrggbb", is_overridden)` for the selected mode, theme, and role.
pub fn color_effective(
    colors: &ColorSettings,
    mode: ColorMode,
    theme: ColorTheme,
    role: ColorRole,
) -> (Rgb, String, bool) {
    let overridden = colors.mode(mode).overrides(theme).get(role).is_some();
    let rgb = colors.resolve_roles(mode, theme).get(role);
    (rgb, rgb.to_hex(), overridden)
}

pub fn color_mode_has_custom(colors: &ColorSettings, mode: ColorMode) -> bool {
    !colors.mode(mode).is_default()
}

pub fn start_menu_status_note(lang: Lang, status: &StartMenuStatus) -> Option<String> {
    match &status.state {
        StartMenuState::Differs(target) => Some(match lang {
            Lang::En => format!("Start menu shortcut points to another exe: {target}"),
            Lang::Ja => {
                format!("スタートメニューのショートカットが別の exe を指しています: {target}")
            }
        }),
        StartMenuState::Foreign(what) => Some(match lang {
            Lang::En => format!("Start menu entry is not ask-reason's: {what}"),
            Lang::Ja => format!("スタートメニューの項目は ask-reason のものではありません: {what}"),
        }),
        StartMenuState::Ok | StartMenuState::Missing => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_and_sound_indices_round_trip() {
        assert_eq!(lang_index(None), 0);
        assert_eq!(lang_index(Some(Lang::En)), 1);
        assert_eq!(lang_index(Some(Lang::Ja)), 2);
        assert_eq!(lang_from_index(0), LangSetting::Auto);
        assert_eq!(lang_from_index(1), LangSetting::En);
        assert_eq!(lang_from_index(2), LangSetting::Ja);

        assert_eq!(sound_index(None), 0);
        assert_eq!(sound_from_index(0), Some(SoundSetting::Default));
        for (i, p) in Preset::ALL.iter().enumerate() {
            let s = SoundSetting::Sound(Sound::Preset(*p));
            assert_eq!(sound_index(Some(&s)), i + 1);
            assert_eq!(sound_from_index(i + 1), Some(s));
        }
        assert_eq!(sound_from_index(SOUND_CUSTOM_INDEX), None);
        assert_eq!(
            sound_index(Some(&SoundSetting::Sound(Sound::File(r"C:\a.wav".into())))),
            SOUND_CUSTOM_INDEX
        );
        assert_eq!(
            sound_from_index(SOUND_OFF_INDEX),
            Some(SoundSetting::Sound(Sound::Off))
        );
        assert_eq!(
            sound_index(Some(&SoundSetting::Sound(Sound::Off))),
            SOUND_OFF_INDEX
        );
    }

    #[test]
    fn color_helpers_resolve_defaults_and_overrides() {
        let mut colors = ColorSettings::default();
        assert!(!color_mode_has_custom(&colors, ColorMode::Normal));
        let (rgb, hex, overridden) = color_effective(
            &colors,
            ColorMode::Normal,
            ColorTheme::Dark,
            ColorRole::Accent,
        );
        assert!(!overridden);
        assert_eq!(rgb.to_hex(), hex);
        assert_eq!(hex, "#f0a732");

        colors.normal.dark.accent = Some(Rgb::hex(0x112233));
        assert!(color_mode_has_custom(&colors, ColorMode::Normal));
        let (_, hex2, overridden2) = color_effective(
            &colors,
            ColorMode::Normal,
            ColorTheme::Dark,
            ColorRole::Accent,
        );
        assert!(overridden2);
        assert_eq!(hex2, "#112233");
    }

    #[test]
    fn texts_exist_in_both_languages() {
        for lang in [Lang::En, Lang::Ja] {
            let t = texts(lang);
            assert!(!t.title.is_empty());
            assert_eq!(t.sound_choices.len(), 11);
            assert_eq!(t.color_role_choices.len(), 11);
            assert_eq!(color_preset_choices(lang, ColorMode::Normal).len(), 7);
            assert_eq!(color_preset_choices(lang, ColorMode::Test).len(), 7);
        }
    }
}
