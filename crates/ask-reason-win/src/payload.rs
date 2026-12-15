//! What `ask-reason.exe` hands to the process of a window (`ask-reason.exe __window`) in `ASK_REASON_WINDOW`: the
//! request, the process whose end closes the window, and the process that waits for the answer.

use ask_reason_core::request::Request;
use serde::{Deserialize, Serialize};

/// The hidden command of the window's process.
pub const COMMAND: &str = "__window";
/// The variable that carries the payload.
pub const ENV_WINDOW: &str = "ASK_REASON_WINDOW";

/// A process: its id and creation time (100-nanosecond units since 1601; 0: not checked).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pid {
    pub pid: u32,
    pub created: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Payload {
    pub request: Request,
    /// Its end closes the window (the agent, `ask-reason run`, the caller of `show`).
    pub watch: Option<Pid>,
    /// It waits for the answer; when it ends before the answer comes, the window closes (nobody reads the answer).
    pub waiter: Option<Pid>,
}

impl Payload {
    pub fn to_json(&self) -> String {
        ask_reason_core::json::to_ascii(&serde_json::to_string(self).expect("a payload serializes"))
    }

    pub fn from_json(text: &str) -> Option<Payload> {
        let p: Payload = serde_json::from_str(text).ok()?;
        (p.request.v == ask_reason_core::request::VERSION
            && ask_reason_core::request::valid_id(&p.request.id))
        .then_some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ask_reason_core::request::{Agent, Both, Caller, Display, Kind, Place, Trigger, VERSION};

    #[test]
    fn a_payload_goes_through_json_in_ascii() {
        let p = Payload {
            request: Request {
                v: VERSION,
                id: "abc".into(),
                trigger: Trigger::Run,
                lang: "ja".into(),
                time: "10:00:00".into(),
                epoch: 1,
                kind: Kind::Uac,
                display: Display::Window,
                wait: true,
                timeout: 60,
                expire: 600,
                rule: None,
                ask: Both::same("管理者"),
                where_: Both::default(),
                reason: Some("理由".into()),
                reason_source: None,
                caller: Caller {
                    agent: Agent::Person,
                    pid: None,
                    session: None,
                    terminal: None,
                },
                place: Place::default(),
                command: "gsudo x".into(),
                command_chars: 7,
                sound: None,
                test_window: false,
                lang_from_env: false,
                win_notify: None,
            },
            watch: Some(Pid {
                pid: 42,
                created: 133_000_000_000_000_000,
            }),
            waiter: None,
        };
        let json = p.to_json();
        assert!(json.is_ascii());
        assert_eq!(Payload::from_json(&json), Some(p));
        assert_eq!(Payload::from_json("{}"), None);
    }
}
