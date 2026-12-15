//! General user settings stored in `%LOCALAPPDATA%\ask-reason\settings.json` alongside `"sound"` and `"colors"`:
//! language (`"lang"`), Windows notifications (`"win_notify"`), and portable types for the Start menu shortcut.

use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::lang::Lang;
use crate::sound;

/// Environment variable that overrides Windows notifications (`on`/`off`/`1`/`0`/`true`/`false`/`default`).
pub const ENV_WIN_NOTIFY: &str = "ASK_REASON_WIN_NOTIFY";

/// Configured language choice for `settings.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LangSetting {
    /// Follow `ASK_REASON_LANG` (or fall back to English). Omitted from `settings.json`.
    #[default]
    Auto,
    /// English.
    En,
    /// Japanese.
    Ja,
}

impl LangSetting {
    pub fn parse(raw: &str) -> Result<LangSetting, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" | "default" => Ok(LangSetting::Auto),
            "en" => Ok(LangSetting::En),
            "ja" => Ok(LangSetting::Ja),
            _ => Err(format!("lang must be auto, en or ja, not {raw:?}")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            LangSetting::Auto => "auto",
            LangSetting::En => "en",
            LangSetting::Ja => "ja",
        }
    }

    pub fn from_saved(saved: Option<Lang>) -> LangSetting {
        match saved {
            None => LangSetting::Auto,
            Some(Lang::En) => LangSetting::En,
            Some(Lang::Ja) => LangSetting::Ja,
        }
    }

    pub fn to_saved(self) -> Option<Lang> {
        match self {
            LangSetting::Auto => None,
            LangSetting::En => Some(Lang::En),
            LangSetting::Ja => Some(Lang::Ja),
        }
    }
}

/// Parses an `ASK_REASON_WIN_NOTIFY` value (`on`/`1`/`true`/`yes`/`default` -> `true`; `off`/`0`/`false`/`no` ->
/// `false`). Unknown or empty values return `None`.
pub fn parse_win_notify_env(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "on" | "true" | "yes" | "default" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// Parses a CLI value for `ask-reason settings set win-notify <value>`.
pub fn parse_win_notify_setting(raw: &str) -> Result<bool, String> {
    parse_win_notify_env(raw)
        .ok_or_else(|| format!("win-notify must be on, off or default, not {raw:?}"))
}

/// Resolves whether a window should emit a silent Windows (WinRT Toast) notification.
///
/// Priority order:
/// 1. Test mode (`test_window == true`) -> always suppressed (`false`).
/// 2. Per-request override (`request_override`, e.g. `Some(false)` for color previews).
/// 3. `ASK_REASON_WIN_NOTIFY` environment variable (when valid).
/// 4. `settings.json` `"win_notify"` boolean.
/// 5. Built-in default (`true`).
pub fn resolve_win_notify(
    test_window: bool,
    request_override: Option<bool>,
    env: Option<&str>,
    settings: Option<bool>,
) -> bool {
    if test_window {
        return false;
    }
    if let Some(v) = request_override {
        return v;
    }
    if let Some(v) = env.and_then(parse_win_notify_env) {
        return v;
    }
    settings.unwrap_or(true)
}

/// Where the effective `win_notify` value came from (for `ask-reason settings get`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinNotifySource {
    TestMode,
    Env,
    Settings,
    Default,
}

/// Resolves the effective `win_notify` value and its source.
pub fn resolve_win_notify_with_source(
    test_window: bool,
    env: Option<&str>,
    settings: Option<bool>,
) -> (bool, WinNotifySource) {
    if test_window {
        return (false, WinNotifySource::TestMode);
    }
    if let Some(v) = env.and_then(parse_win_notify_env) {
        return (v, WinNotifySource::Env);
    }
    match settings {
        Some(v) => (v, WinNotifySource::Settings),
        None => (true, WinNotifySource::Default),
    }
}

/// Parsed general settings from `settings.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GeneralSettings {
    /// Saved `"lang"` (`None` when omitted / `"auto"`).
    pub lang: Option<Lang>,
    /// Saved `"win_notify"` (`None` when omitted / default `true`).
    pub win_notify: Option<bool>,
}

/// What reading general settings from `settings.json` yielded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadedGeneral {
    pub found: bool,
    pub settings: GeneralSettings,
    pub error: Option<String>,
}

/// Loads `"lang"` and `"win_notify"` from `settings.json` at `path`. Missing files return defaults with no error.
pub fn load_general(path: &Path) -> LoadedGeneral {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LoadedGeneral::default(),
        Err(e) => {
            return LoadedGeneral {
                found: false,
                error: Some(format!("cannot read settings file: {e}")),
                ..LoadedGeneral::default()
            };
        }
    };
    parse_general(&text)
}

/// Parses `"lang"` and `"win_notify"` from a `settings.json` document.
pub fn parse_general(text: &str) -> LoadedGeneral {
    let top: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return LoadedGeneral {
                found: true,
                error: Some(format!("settings file is not valid JSON: {e}")),
                ..LoadedGeneral::default()
            };
        }
    };
    let Some(obj) = top.as_object() else {
        return LoadedGeneral {
            found: true,
            error: Some("settings file must hold a JSON object".to_owned()),
            ..LoadedGeneral::default()
        };
    };
    let mut settings = GeneralSettings::default();
    let mut errors: Vec<String> = Vec::new();
    if let Some(v) = obj.get("lang")
        && !v.is_null()
    {
        match v.as_str() {
            Some(s) => match LangSetting::parse(s) {
                Ok(ls) => settings.lang = ls.to_saved(),
                Err(e) => errors.push(format!("\"lang\": {e}")),
            },
            None => errors.push("\"lang\" must be a string".to_owned()),
        }
    }
    if let Some(v) = obj.get("win_notify")
        && !v.is_null()
    {
        match v.as_bool() {
            Some(b) => settings.win_notify = Some(b),
            None => errors.push("\"win_notify\" must be a boolean".to_owned()),
        }
    }
    LoadedGeneral {
        found: true,
        settings,
        error: (!errors.is_empty()).then(|| errors.join("; ")),
    }
}

/// Saves `"lang"` to `settings.json` at `path` (removes the key for [`LangSetting::Auto`]), preserving all other
/// fields.
pub fn save_lang(path: &Path, lang: LangSetting) -> Result<(), String> {
    sound::update_settings_file(path, |obj| match lang {
        LangSetting::Auto => {
            obj.remove("lang");
        }
        LangSetting::En => {
            obj.insert("lang".to_owned(), Value::String("en".to_owned()));
        }
        LangSetting::Ja => {
            obj.insert("lang".to_owned(), Value::String("ja".to_owned()));
        }
    })
}

/// Saves `"win_notify"` to `settings.json` at `path` (removes the key when `true`, the default), preserving all other
/// fields.
pub fn save_win_notify(path: &Path, enabled: bool) -> Result<(), String> {
    sound::update_settings_file(path, |obj| {
        if enabled {
            obj.remove("win_notify");
        } else {
            obj.insert("win_notify".to_owned(), Value::Bool(false));
        }
    })
}

/// Action on the Start menu shortcut (`ask-reason.lnk`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartMenuAct {
    Look,
    Place,
    Remove,
}

/// Current state of the Start menu shortcut (`ask-reason.lnk`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartMenuState {
    /// The shortcut does not exist.
    Missing,
    /// The shortcut exists and points to this `ask-reason.exe` with `settings`.
    Ok,
    /// The shortcut exists and runs another `ask-reason.exe` path.
    Differs(String),
    /// A file or shortcut exists at the path, but it does not belong to ask-reason.
    Foreign(String),
}

impl StartMenuState {
    pub fn is_on(&self) -> bool {
        matches!(self, StartMenuState::Ok | StartMenuState::Differs(_))
    }
}

/// Result of inspecting or updating the Start menu shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartMenuStatus {
    pub state: StartMenuState,
    pub path: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_setting_round_trip() {
        assert_eq!(LangSetting::parse("auto").unwrap(), LangSetting::Auto);
        assert_eq!(LangSetting::parse("default").unwrap(), LangSetting::Auto);
        assert_eq!(LangSetting::parse("en").unwrap(), LangSetting::En);
        assert_eq!(LangSetting::parse("JA").unwrap(), LangSetting::Ja);
        assert!(LangSetting::parse("fr").is_err());
        assert_eq!(LangSetting::Auto.as_str(), "auto");
        assert_eq!(LangSetting::En.as_str(), "en");
        assert_eq!(LangSetting::Ja.as_str(), "ja");
    }

    #[test]
    fn win_notify_resolution_and_test_mode_suppression() {
        // Test mode ALWAYS suppresses Windows notifications regardless of env/request/settings
        assert!(!resolve_win_notify(
            true,
            Some(true),
            Some("on"),
            Some(true)
        ));
        assert!(!resolve_win_notify(true, None, None, None));

        // Request override beats env and settings
        assert!(!resolve_win_notify(
            false,
            Some(false),
            Some("on"),
            Some(true)
        ));
        assert!(resolve_win_notify(
            false,
            Some(true),
            Some("off"),
            Some(false)
        ));

        // Env beats settings
        assert!(!resolve_win_notify(false, None, Some("off"), Some(true)));
        assert!(resolve_win_notify(false, None, Some("1"), Some(false)));
        assert!(!resolve_win_notify(false, None, Some("0"), None));

        // Invalid env falls through to settings
        assert!(!resolve_win_notify(false, None, Some("bogus"), Some(false)));
        assert!(resolve_win_notify(false, None, Some(""), None));

        // Settings beats default
        assert!(!resolve_win_notify(false, None, None, Some(false)));
        assert!(resolve_win_notify(false, None, None, Some(true)));

        // Default is true
        assert!(resolve_win_notify(false, None, None, None));
    }

    #[test]
    fn save_and_load_preserve_unknown_and_sibling_fields() {
        let dir =
            std::env::temp_dir().join(format!("ask-reason-settings-{}", crate::log::random_u64()));
        let path = dir.join("settings.json");

        // Missing file loads cleanly
        let loaded = load_general(&path);
        assert!(!loaded.found);
        assert_eq!(loaded.settings, GeneralSettings::default());
        assert_eq!(loaded.error, None);

        // Pre-populate with sound, colors, and an unknown field
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            &path,
            r#"{"v":1,"sound":"marimba-ask","colors":{"normal":{"preset":"teal"}},"future":42}"#,
        )
        .unwrap();

        save_lang(&path, LangSetting::Ja).unwrap();
        save_win_notify(&path, false).unwrap();

        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(v["lang"], "ja");
        assert_eq!(v["win_notify"], false);
        assert_eq!(v["sound"], "marimba-ask");
        assert_eq!(v["colors"]["normal"]["preset"], "teal");
        assert_eq!(v["future"], 42);

        let loaded = load_general(&path);
        assert!(loaded.found);
        assert_eq!(loaded.settings.lang, Some(Lang::Ja));
        assert_eq!(loaded.settings.win_notify, Some(false));
        assert_eq!(loaded.error, None);

        // Resetting back to auto / true removes the keys while preserving siblings
        save_lang(&path, LangSetting::Auto).unwrap();
        save_win_notify(&path, true).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v.get("lang").is_none());
        assert!(v.get("win_notify").is_none());
        assert_eq!(v["sound"], "marimba-ask");
        assert_eq!(v["future"], 42);

        fs::remove_dir_all(&dir).unwrap();
    }
}
