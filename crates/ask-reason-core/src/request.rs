//! What a window or a toast shows, and how it behaves: the facts of one call, gathered by the CLI or the hook and handed
//! to the window (the payload of `ask-reason.exe`'s window process, and of `ask-reason.exe show --payload-env` from WSL).

use serde::{Deserialize, Serialize};

/// The version of [`Request`]'s shape.
pub const VERSION: u32 = 1;

/// Seconds a window that waits gives the person to answer.
pub const WAIT_SECONDS: u64 = 60;
/// Seconds a window that does not wait stays at most.
pub const EXPIRE_SECONDS: u64 = 600;
/// Milliseconds a toast stays.
pub const TOAST_MS: u64 = 4000;

/// Who asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Claude,
    Codex,
    Agy,
    /// A person, or a program that is not one of the agents.
    Person,
}

impl Agent {
    /// The agent named on the command line (`claude`, `codex`, `agy`, `person`).
    pub fn named(word: &str) -> Option<Agent> {
        match word {
            "claude" => Some(Agent::Claude),
            "codex" => Some(Agent::Codex),
            "agy" => Some(Agent::Agy),
            "person" => Some(Agent::Person),
            _ => None,
        }
    }

    /// The process names of the agent (without `.exe`), to find it among the ancestors.
    pub fn process_names(self) -> &'static [&'static str] {
        match self {
            Agent::Claude => &["claude"],
            Agent::Codex => &["codex"],
            Agent::Agy => &["agy", "antigravity"],
            Agent::Person => &[],
        }
    }
}

/// What started the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    Hook,
    Run,
    Show,
}

/// Where the reason came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReasonSource {
    /// `--reason` of `run` or `show`.
    Option,
    /// `ASK_REASON` in the environment of `run` or `show`.
    Env,
    /// `ASK_REASON` written in the command that the hook saw.
    Command,
    /// The description of a call of Claude Code's Bash tool.
    BashDescription,
    /// The description of a call of Claude Code's PowerShell tool.
    PowershellDescription,
    /// Antigravity's summary of a command (`toolSummary`).
    AgySummary,
}

/// What the person will be asked: it picks the window's mark and where the screen usually comes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Administrator rights (User Account Control).
    Uac,
    /// A sign-in in the web browser.
    Login,
    /// An approval in another app (a password manager, …).
    Approval,
    /// A device: a security key, a phone.
    Device,
    #[default]
    Other,
}

impl Kind {
    pub fn named(word: &str) -> Option<Kind> {
        match word {
            "uac" => Some(Kind::Uac),
            "login" => Some(Kind::Login),
            "approval" => Some(Kind::Approval),
            "device" => Some(Kind::Device),
            "other" => Some(Kind::Other),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Uac => "uac",
            Kind::Login => "login",
            Kind::Approval => "approval",
            Kind::Device => "device",
            Kind::Other => "other",
        }
    }
}

/// A window, or a toast (a small card for a few seconds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Display {
    #[default]
    Window,
    Toast,
}

/// A text in both languages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Both {
    pub en: String,
    pub ja: String,
}

impl Both {
    pub fn same(text: &str) -> Both {
        Both {
            en: text.to_owned(),
            ja: text.to_owned(),
        }
    }

    pub fn get(&self, lang: crate::lang::Lang) -> &str {
        match lang {
            crate::lang::Lang::En => &self.en,
            crate::lang::Lang::Ja => &self.ja,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.en.is_empty() && self.ja.is_empty()
    }
}

/// Who asks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caller {
    pub agent: Agent,
    /// The agent's process (or the caller's), when known.
    pub pid: Option<u32>,
    /// The agent's session or conversation.
    pub session: Option<String>,
    /// The terminal of hc (`HC_TERMINAL_ID`), when the call runs in one.
    pub terminal: Option<String>,
}

/// Where the call runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Place {
    /// The directory, as shown (`~` for the home directory).
    pub cwd: String,
    /// `owner/name`.
    pub repo: Option<String>,
    pub branch: Option<String>,
    /// The WSL distribution.
    pub distro: Option<String>,
}

/// The facts of one call and how its window behaves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub v: u32,
    /// The window's id: `close --id` and the hook after the command find it by this.
    pub id: String,
    pub trigger: Trigger,
    /// `en` or `ja`.
    pub lang: String,
    /// The local time of the call, `HH:MM:SS`.
    pub time: String,
    pub epoch: i64,
    pub kind: Kind,
    pub display: Display,
    /// Wait for Continue or Stop.
    pub wait: bool,
    /// Seconds to answer (a window that waits).
    pub timeout: u64,
    /// Seconds a window stays at most without an answer to wait for.
    pub expire: u64,
    /// The rule that matched.
    pub rule: Option<String>,
    /// What the person will be asked.
    pub ask: Both,
    /// Where that screen usually comes (empty: not said).
    #[serde(rename = "where")]
    pub where_: Both,
    /// The reason, normalized; `None`: no reason was given.
    pub reason: Option<String>,
    pub reason_source: Option<ReasonSource>,
    pub caller: Caller,
    pub place: Place,
    /// The command as shown: masked, its lines kept, cut to [`crate::text::COMMAND_MAX`] characters.
    pub command: String,
    /// How many characters the whole masked command has.
    pub command_chars: usize,
    /// Optional sound override carried with the request (from the rule's `"sound"` field or `ASK_REASON_SOUND`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    /// Whether the window opens in test mode (collapsed initially, `[TEST]` badge, `colors.test` palette).
    #[serde(default, skip_serializing_if = "is_false")]
    pub test_window: bool,
    /// Whether `lang` came explicitly from `ASK_REASON_LANG` (so Windows `settings.json` `"lang"` does not override it).
    #[serde(default, skip_serializing_if = "is_false")]
    pub lang_from_env: bool,
    /// Optional per-request override for Windows (WinRT Toast) notifications (e.g. `Some(false)` for color previews).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub win_notify: Option<bool>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Request {
    pub fn lang(&self) -> crate::lang::Lang {
        crate::lang::Lang::from_code(&self.lang)
    }

    /// As JSON in ASCII only (an environment variable carries it to Windows; see [`crate::json::to_ascii`]).
    pub fn to_json(&self) -> String {
        crate::json::to_ascii(&serde_json::to_string(self).expect("a request serializes"))
    }

    /// From JSON; `None` when it is not a request of this version.
    pub fn from_json(text: &str) -> Option<Request> {
        let r: Request = serde_json::from_str(text).ok()?;
        (r.v == VERSION && valid_id(&r.id)).then_some(r)
    }
}

/// An id that names Windows objects and files safely: 1 to 64 of `[A-Za-z0-9._-]`, not starting with `.`, and not a
/// name that Windows keeps for a device (`NUL`, `CON`, `COM1`, … also with an extension: `nul.json` is the device).
pub fn valid_id(id: &str) -> bool {
    let stem = id.split('.').next().unwrap_or(id).to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    (1..=64).contains(&id.len())
        && !id.starts_with('.')
        && !device
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample() -> Request {
        Request {
            v: VERSION,
            id: "h0123456789abcdef".into(),
            trigger: Trigger::Hook,
            lang: "ja".into(),
            time: "21:03:15".into(),
            epoch: 1_800_000_000,
            kind: Kind::Login,
            display: Display::Window,
            wait: false,
            timeout: WAIT_SECONDS,
            expire: EXPIRE_SECONDS,
            rule: Some("gh-auth-login".into()),
            ask: Both {
                en: "Sign in".into(),
                ja: "サインイン".into(),
            },
            where_: Both::default(),
            reason: Some("理由😀".into()),
            reason_source: Some(ReasonSource::BashDescription),
            caller: Caller {
                agent: Agent::Claude,
                pid: Some(42),
                session: Some("s".into()),
                terminal: None,
            },
            place: Place {
                cwd: "~/w".into(),
                repo: Some("o/r".into()),
                branch: Some("main".into()),
                distro: None,
            },
            command: "gh auth login".into(),
            command_chars: 13,
            sound: None,
            test_window: false,
            lang_from_env: false,
            win_notify: None,
        }
    }

    #[test]
    fn a_request_goes_through_json_in_ascii() {
        let r = sample();
        let json = r.to_json();
        assert!(json.is_ascii(), "{json}");
        assert!(
            json.contains(r#""reason_source":"bash-description""#),
            "{json}"
        );
        assert!(json.contains(r#""where":"#), "{json}");
        assert_eq!(Request::from_json(&json), Some(r));
    }

    #[test]
    fn a_request_of_another_version_or_with_a_bad_id_is_refused() {
        let mut r = sample();
        r.v = 2;
        assert_eq!(Request::from_json(&r.to_json()), None);
        let mut r = sample();
        r.id = "a\\b".into();
        assert_eq!(Request::from_json(&r.to_json()), None);
        assert_eq!(Request::from_json("not json"), None);
    }

    #[test]
    fn ids() {
        for ok in [
            "h0123",
            "20261209T210315-42-7",
            "a.b_c-d",
            &"x".repeat(64),
            "com0",
            "console",
            "nullish",
        ] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in [
            "",
            ".x",
            "a b",
            "a/b",
            "a\\b",
            "日本",
            &"x".repeat(65),
            "nul",
            "CON",
            "com1",
            "LPT9.x",
            "aux.json",
        ] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn names() {
        assert_eq!(Agent::named("agy"), Some(Agent::Agy));
        assert_eq!(Agent::named("gemini"), None);
        assert_eq!(Kind::named("uac"), Some(Kind::Uac));
        assert_eq!(Kind::Device.name(), "device");
        assert_eq!(Kind::named("x"), None);
    }
}
