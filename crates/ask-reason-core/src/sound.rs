//! Notification sound configuration: the 8 built-in presets (shared with op-reason), silence (`off`), custom absolute
//! `.wav` file paths, `%LOCALAPPDATA%\ask-reason\settings.json` persistence, and the resolution priority order.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The environment variable that overrides the notification sound.
pub const ENV_SOUND: &str = "ASK_REASON_SOUND";
/// The settings file's name in `%LOCALAPPDATA%\ask-reason`.
pub const FILE: &str = "settings.json";
/// The schema version written to `settings.json`.
pub const SETTINGS_VERSION: u32 = 1;
/// The built-in default preset for ask-reason.
pub const DEFAULT_PRESET: Preset = Preset::CrystalAsk;

/// The 8 built-in notification sound presets (shared between ask-reason and op-reason).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    CrystalAsk,
    CrystalOp,
    MarimbaAsk,
    MarimbaOp,
    SynthAsk,
    SynthOp,
    MinimalAsk,
    MinimalOp,
}

impl Preset {
    /// All 8 built-in presets, in display order.
    pub const ALL: [Preset; 8] = [
        Preset::CrystalAsk,
        Preset::CrystalOp,
        Preset::MarimbaAsk,
        Preset::MarimbaOp,
        Preset::SynthAsk,
        Preset::SynthOp,
        Preset::MinimalAsk,
        Preset::MinimalOp,
    ];

    /// The canonical preset name.
    pub fn name(self) -> &'static str {
        match self {
            Preset::CrystalAsk => "crystal-ask",
            Preset::CrystalOp => "crystal-op",
            Preset::MarimbaAsk => "marimba-ask",
            Preset::MarimbaOp => "marimba-op",
            Preset::SynthAsk => "synth-ask",
            Preset::SynthOp => "synth-op",
            Preset::MinimalAsk => "minimal-ask",
            Preset::MinimalOp => "minimal-op",
        }
    }

    /// Parses a preset name.
    pub fn named(word: &str) -> Option<Preset> {
        match word {
            "crystal-ask" => Some(Preset::CrystalAsk),
            "crystal-op" => Some(Preset::CrystalOp),
            "marimba-ask" => Some(Preset::MarimbaAsk),
            "marimba-op" => Some(Preset::MarimbaOp),
            "synth-ask" => Some(Preset::SynthAsk),
            "synth-op" => Some(Preset::SynthOp),
            "minimal-ask" => Some(Preset::MinimalAsk),
            "minimal-op" => Some(Preset::MinimalOp),
            _ => None,
        }
    }
}

/// An effective notification sound to play when a window appears.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sound {
    /// One of the 8 built-in presets.
    Preset(Preset),
    /// Silent.
    Off,
    /// An absolute Windows path to a `.wav` file.
    File(String),
}

impl Default for Sound {
    fn default() -> Sound {
        Sound::Preset(DEFAULT_PRESET)
    }
}

impl Sound {
    /// The string representation of this sound (preset name, `"off"`, or file path).
    pub fn as_str(&self) -> &str {
        match self {
            Sound::Preset(p) => p.name(),
            Sound::Off => "off",
            Sound::File(path) => path.as_str(),
        }
    }
}

/// A configured sound value: `"default"`, `"off"`, one of the 8 preset names, or an absolute `.wav` path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    /// Use the application default (`crystal-ask`).
    Default,
    /// A specific sound (preset, `off`, or `.wav` path).
    Sound(Sound),
}

impl Setting {
    /// Parses a configured sound value.
    pub fn parse(raw: &str) -> Result<Setting, String> {
        if raw.is_empty() {
            return Err(invalid_sound_message(raw));
        }
        if raw.chars().any(char::is_control) {
            return Err(invalid_sound_message(raw));
        }
        if raw == "default" {
            return Ok(Setting::Default);
        }
        if raw == "off" {
            return Ok(Setting::Sound(Sound::Off));
        }
        if let Some(p) = Preset::named(raw) {
            return Ok(Setting::Sound(Sound::Preset(p)));
        }
        if is_abs_wav_path(raw) {
            return Ok(Setting::Sound(Sound::File(raw.to_owned())));
        }
        Err(invalid_sound_message(raw))
    }

    /// Resolves `"default"` to [`DEFAULT_PRESET`] (`crystal-ask`).
    pub fn resolve(self) -> Sound {
        match self {
            Setting::Default => Sound::default(),
            Setting::Sound(s) => s,
        }
    }

    /// The string representation of this setting.
    pub fn as_str(&self) -> &str {
        match self {
            Setting::Default => "default",
            Setting::Sound(s) => s.as_str(),
        }
    }
}

fn invalid_sound_message(raw: &str) -> String {
    let presets = Preset::ALL
        .iter()
        .map(|p| p.name())
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "must be \"default\", \"off\", one of ({presets}), or an absolute Windows .wav path, not {raw:?}"
    )
}

/// Whether `s` is a Windows absolute path (`C:\...`, `C:/...`, or `\\server\share\...`) ending in `.wav`
/// (case-insensitive) with a non-empty stem and no control characters.
pub fn is_abs_wav_path(s: &str) -> bool {
    if s.is_empty() || s.chars().any(char::is_control) {
        return false;
    }
    let bytes = s.as_bytes();
    let is_drive = bytes.len() >= 4
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    let is_unc = if let Some(rest) = s.strip_prefix("\\\\") {
        let mut parts = rest.split('\\');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        let tail = parts.next().unwrap_or("");
        !server.is_empty() && !share.is_empty() && !tail.is_empty()
    } else {
        false
    };
    if !is_drive && !is_unc {
        return false;
    }
    let Some(last_sep) = s.rfind(['\\', '/']) else {
        return false;
    };
    let file_name = &s[last_sep + 1..];
    file_name.len() > 4 && file_name[file_name.len() - 4..].eq_ignore_ascii_case(".wav")
}

/// Where the effective sound came from (outside of a per-rule override).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoundSource {
    Env,
    Settings,
    Default,
}

/// Resolves the effective sound for a window according to the priority order:
/// 1. `request` (per-rule `"sound"` or caller's `ASK_REASON_SOUND` carried in the request)
/// 2. `env` (`ASK_REASON_SOUND` in the window process's environment)
/// 3. `settings` (`"sound"` in `%LOCALAPPDATA%\ask-reason\settings.json`)
/// 4. Built-in default (`crystal-ask`)
///
/// Empty or invalid values in a layer are skipped safely so a window always opens without failing.
pub fn resolve_effective(
    request: Option<&str>,
    env: Option<&str>,
    settings: Option<&str>,
) -> Sound {
    for raw in [request, env, settings].into_iter().flatten() {
        if !raw.is_empty()
            && let Ok(setting) = Setting::parse(raw)
        {
            return setting.resolve();
        }
    }
    Sound::default()
}

/// Resolves the effective sound and its source for `ask-reason sound get` / `ask-reason sound test`.
pub fn resolve_with_source(env: Option<&str>, settings: Option<&Setting>) -> (Sound, SoundSource) {
    if let Some(raw) = env.filter(|v| !v.is_empty())
        && let Ok(setting) = Setting::parse(raw)
    {
        return (setting.resolve(), SoundSource::Env);
    }
    match settings {
        Some(Setting::Sound(s)) => (s.clone(), SoundSource::Settings),
        Some(Setting::Default) | None => (Sound::default(), SoundSource::Default),
    }
}

/// The settings file path on Windows: `%LOCALAPPDATA%\ask-reason\settings.json`.
/// On non-Windows systems returns `None` (WSL delegates to `ask-reason.exe`).
pub fn settings_path(windows: bool, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    if !windows {
        return None;
    }
    env("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(|d| PathBuf::from(d).join("ask-reason").join(FILE))
}

/// What reading `settings.json` yielded.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoadedSettings {
    /// Whether the file existed on disk.
    pub found: bool,
    /// The raw `"sound"` string in the file, when present.
    pub raw_sound: Option<String>,
    /// The parsed `"sound"` setting, when present and valid.
    pub setting: Option<Setting>,
    /// A read or parse error, if any.
    pub error: Option<String>,
}

/// Loads `settings.json` at `path`. Missing files return `found: false` with no error.
pub fn load_settings(path: &Path) -> LoadedSettings {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return LoadedSettings::default(),
        Err(e) => {
            return LoadedSettings {
                found: false,
                error: Some(format!("cannot read settings file: {e}")),
                ..LoadedSettings::default()
            };
        }
    };
    parse_settings(&text)
}

/// Parses the contents of a `settings.json` file.
pub fn parse_settings(text: &str) -> LoadedSettings {
    let top: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            return LoadedSettings {
                found: true,
                error: Some(format!("settings file is not valid JSON: {e}")),
                ..LoadedSettings::default()
            };
        }
    };
    let Some(obj) = top.as_object() else {
        return LoadedSettings {
            found: true,
            error: Some("settings file must hold a JSON object".to_owned()),
            ..LoadedSettings::default()
        };
    };
    match obj.get("sound") {
        None | Some(Value::Null) => LoadedSettings {
            found: true,
            ..LoadedSettings::default()
        },
        Some(Value::String(s)) => match Setting::parse(s) {
            Ok(setting) => LoadedSettings {
                found: true,
                raw_sound: Some(s.clone()),
                setting: Some(setting),
                error: None,
            },
            Err(e) => LoadedSettings {
                found: true,
                raw_sound: Some(s.clone()),
                setting: None,
                error: Some(format!("\"sound\": {e}")),
            },
        },
        Some(_) => LoadedSettings {
            found: true,
            error: Some("\"sound\" must be a string".to_owned()),
            ..LoadedSettings::default()
        },
    }
}

/// Updates `"sound"` in `settings.json` at `path`:
/// - Creates the parent directory if needed.
/// - Preserves unknown fields in an existing `settings.json`.
/// - Sets `"v": 1`.
/// - Removes `"sound"` when `setting` is [`Setting::Default`].
/// - Writes atomically via a temporary file in the same directory and `fs::rename`.
pub fn save_sound(path: &Path, setting: &Setting) -> Result<(), String> {
    update_settings_file(path, |obj| match setting {
        Setting::Default => {
            obj.remove("sound");
        }
        Setting::Sound(s) => {
            obj.insert("sound".to_owned(), Value::String(s.as_str().to_owned()));
        }
    })
}

/// Atomically loads, updates, and rewrites the JSON object in `settings.json` at `path`, ensuring `"v": 1` and
/// preserving unknown fields.
pub(crate) fn update_settings_file(
    path: &Path,
    edit: impl FnOnce(&mut Map<String, Value>),
) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| format!("settings path has no parent directory: {}", path.display()))?;
    crate::log::ensure_dir(parent)
        .map_err(|e| format!("cannot create directory {}: {e}", parent.display()))?;

    let mut obj: Map<String, Value> = match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => map,
            Ok(_) => {
                return Err(format!(
                    "{}: settings file must hold a JSON object",
                    path.display()
                ));
            }
            Err(e) => {
                return Err(format!(
                    "{}: settings file is not valid JSON: {e}",
                    path.display()
                ));
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(e) => {
            return Err(format!("cannot read {}: {e}", path.display()));
        }
    };

    obj.insert("v".to_owned(), Value::from(SETTINGS_VERSION));
    edit(&mut obj);

    let mut body = serde_json::to_string_pretty(&Value::Object(obj))
        .map_err(|e| format!("cannot serialize settings: {e}"))?;
    body.push('\n');

    let tmp = parent.join(format!(
        "{FILE}.tmp.{}.{}",
        std::process::id(),
        crate::log::random_u64()
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot write {}: {e}", tmp.display()));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("cannot replace {}: {e}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_eight_presets_round_trip() {
        assert_eq!(Preset::ALL.len(), 8);
        assert_eq!(DEFAULT_PRESET, Preset::CrystalAsk);
        assert_eq!(Sound::default(), Sound::Preset(Preset::CrystalAsk));
        for p in Preset::ALL {
            assert_eq!(Preset::named(p.name()), Some(p));
            let parsed = Setting::parse(p.name()).unwrap();
            assert_eq!(parsed, Setting::Sound(Sound::Preset(p)));
            assert_eq!(parsed.as_str(), p.name());
            assert_eq!(parsed.resolve(), Sound::Preset(p));
        }
    }

    #[test]
    fn parse_default_off_and_wav_paths() {
        assert_eq!(Setting::parse("default").unwrap(), Setting::Default);
        assert_eq!(
            Setting::parse("default").unwrap().resolve(),
            Sound::Preset(Preset::CrystalAsk)
        );
        assert_eq!(Setting::parse("off").unwrap(), Setting::Sound(Sound::Off));
        for ok in [
            r"C:\Users\me\chime.wav",
            r"D:\Audio\Alert.WAV",
            "C:/sounds/my alert.wav",
            r"\\fileserver\shared\notify.wav",
        ] {
            let parsed = Setting::parse(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
            assert_eq!(parsed, Setting::Sound(Sound::File(ok.to_owned())));
        }
        for bad in [
            "",
            "unknown-preset",
            "crystal",
            "chime.wav",
            r".\chime.wav",
            r"\chime.wav",
            "C:chime.wav",
            r"C:\Users\me\chime.mp3",
            r"C:\.wav",
            r"C:\sounds\.wav",
            "/mnt/c/Users/me/chime.wav",
            "/tmp/chime.wav",
            r"\\server\only.wav",
            "C:\\a.wav\n",
            "C:\\a.wav\0",
        ] {
            assert!(Setting::parse(bad).is_err(), "expected error for {bad:?}");
        }
    }

    #[test]
    fn priority_order_is_request_then_env_then_settings_then_default() {
        assert_eq!(
            resolve_effective(Some("marimba-ask"), Some("synth-ask"), Some("minimal-ask")),
            Sound::Preset(Preset::MarimbaAsk)
        );
        assert_eq!(
            resolve_effective(None, Some("synth-ask"), Some("minimal-ask")),
            Sound::Preset(Preset::SynthAsk)
        );
        assert_eq!(
            resolve_effective(None, None, Some("minimal-ask")),
            Sound::Preset(Preset::MinimalAsk)
        );
        assert_eq!(
            resolve_effective(None, None, None),
            Sound::Preset(Preset::CrystalAsk)
        );
        // Explicit "default" stops fallback to lower layers
        assert_eq!(
            resolve_effective(Some("default"), Some("off"), Some("marimba-op")),
            Sound::Preset(Preset::CrystalAsk)
        );
        assert_eq!(
            resolve_effective(None, Some("default"), Some("off")),
            Sound::Preset(Preset::CrystalAsk)
        );
        // Invalid values in a higher layer fall through safely
        assert_eq!(
            resolve_effective(Some("bogus"), Some("off"), Some("minimal-ask")),
            Sound::Off
        );
        assert_eq!(
            resolve_effective(None, Some(""), Some("crystal-op")),
            Sound::Preset(Preset::CrystalOp)
        );
    }

    #[test]
    fn save_sound_preserves_unknown_fields_and_removes_sound_on_default() {
        let dir =
            std::env::temp_dir().join(format!("ask-reason-sound-{}", crate::log::random_u64()));
        let path = dir.join("settings.json");

        // Missing file loads cleanly
        let loaded = load_settings(&path);
        assert!(!loaded.found);
        assert_eq!(loaded.setting, None);
        assert_eq!(loaded.error, None);

        // Create with a preset
        save_sound(&path, &Setting::Sound(Sound::Preset(Preset::MarimbaOp))).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(v["sound"], "marimba-op");

        // Add an unknown field and update to a custom wav path
        fs::write(
            &path,
            r#"{"v":1,"sound":"marimba-op","future_flag":true,"nested":{"k":42}}"#,
        )
        .unwrap();
        save_sound(
            &path,
            &Setting::Sound(Sound::File(r"C:\sounds\custom.wav".to_owned())),
        )
        .unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["v"], 1);
        assert_eq!(v["sound"], r"C:\sounds\custom.wav");
        assert_eq!(v["future_flag"], true);
        assert_eq!(v["nested"]["k"], 42);

        // Set to default: "sound" is removed, unknown fields remain
        save_sound(&path, &Setting::Default).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["v"], 1);
        assert!(v.get("sound").is_none());
        assert_eq!(v["future_flag"], true);

        let loaded = load_settings(&path);
        assert!(loaded.found);
        assert_eq!(loaded.setting, None);
        assert_eq!(loaded.error, None);

        // Corrupted settings file fails safely on save without overwriting
        fs::write(&path, "{broken").unwrap();
        assert!(save_sound(&path, &Setting::Sound(Sound::Off)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "{broken");
        let loaded = load_settings(&path);
        assert!(loaded.found);
        assert!(loaded.error.is_some());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn settings_path_only_on_windows() {
        let env = |k: &str| (k == "LOCALAPPDATA").then(|| "L".to_owned());
        assert_eq!(
            settings_path(true, &env),
            Some(PathBuf::from("L").join("ask-reason").join("settings.json"))
        );
        assert_eq!(settings_path(false, &env), None);
    }
}
