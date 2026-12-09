//! The hooks' input and output for Claude Code, Codex CLI and Antigravity CLI (`agy`): which calls are shell commands
//! before or after they run, and how the hook answers. The hook never approves a call: Claude Code gets no
//! `permissionDecision: "allow"`, Codex no answer at all when the hook lets the call go on, and agy the `allow` that
//! hands the call on to its own rules and approves nothing. It never exits 2.
//!
//! The shapes of the calls and of the answers are adapted from op-reason (crates/op-reason-core/src/hook/mod.rs).

use serde_json::{Value, json};

use crate::json;
use crate::request::{Agent, ReasonSource};
use crate::shell::Dialect;

/// The longest call read from stdin; a longer one is let through as it is.
pub const INPUT_MAX: u64 = 4 * 1024 * 1024;

/// The permission modes in which the hook does nothing: Claude Code's `plan` (and Codex's, should it send it). In every
/// other mode (`default`, `acceptEdits`, `auto`, `dontAsk`, `bypassPermissions`) the hook does the same.
pub const QUIET_MODES: [&str; 1] = ["plan"];

/// The agent whose hook calls `ask-reason hook <agent>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookAgent {
    /// Claude Code: `PreToolUse` and `PostToolUse` for the Bash and PowerShell tools.
    Claude,
    /// Codex CLI: `PreToolUse` and `PostToolUse` for its shell tool (`tool_name` `Bash`).
    Codex,
    /// Antigravity CLI: `PreToolUse` and `PostToolUse` for `run_command`.
    Agy,
}

impl HookAgent {
    pub const ALL: [HookAgent; 3] = [HookAgent::Claude, HookAgent::Codex, HookAgent::Agy];

    pub fn name(self) -> &'static str {
        match self {
            HookAgent::Claude => "claude",
            HookAgent::Codex => "codex",
            HookAgent::Agy => "agy",
        }
    }

    pub fn named(word: &str) -> Option<HookAgent> {
        HookAgent::ALL.into_iter().find(|a| a.name() == word)
    }

    pub fn agent(self) -> Agent {
        match self {
            HookAgent::Claude => Agent::Claude,
            HookAgent::Codex => Agent::Codex,
            HookAgent::Agy => Agent::Agy,
        }
    }
}

/// Before or after the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Pre,
    Post,
}

/// A shell command that the hook sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub agent: HookAgent,
    pub event: Event,
    pub dialect: Dialect,
    pub command: String,
    /// The tool call's description (Claude Code) or summary (agy), and what it is.
    pub description: Option<(String, ReasonSource)>,
    pub session: Option<String>,
    /// The tool call's id: the hook after the command finds the window by it.
    pub tool_id: Option<String>,
    pub cwd: Option<String>,
}

fn text(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn event_of(name: Option<&Value>) -> Option<Event> {
    match name.and_then(Value::as_str) {
        None | Some("PreToolUse") => Some(Event::Pre),
        // Claude Code calls PostToolUseFailure after a command that failed (exited with an error)
        Some("PostToolUse" | "PostToolUseFailure") => Some(Event::Post),
        Some(_) => None,
    }
}

/// The command of a Codex call: a string, or a list of words (joined as a shell would read them).
fn codex_command(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(words) => {
            let words: Option<Vec<String>> = words
                .iter()
                .map(|w| w.as_str().map(str::to_owned))
                .collect();
            Some(crate::text::join_args(&words?))
        }
        _ => None,
    }
}

/// The shell command of `input` (the JSON the agent sends), `None` when the hook has nothing to do with it: another
/// tool, another event, the `plan` mode ([`QUIET_MODES`]), or not a call at all. agy's calls carry no mode. `windows`:
/// the agent runs on Windows, where Codex's and agy's shell tools run PowerShell.
pub fn parse(agent: HookAgent, input: &str, windows: bool) -> Option<Call> {
    let call: Value = serde_json::from_str(input).ok()?;
    match agent {
        HookAgent::Claude | HookAgent::Codex => {
            let event = event_of(call.get("hook_event_name"))?;
            if call
                .get("permission_mode")
                .and_then(Value::as_str)
                .is_some_and(|m| QUIET_MODES.contains(&m))
            {
                return None;
            }
            let tool = call.get("tool_name")?.as_str()?;
            let input = call.get("tool_input")?;
            let (dialect, command, description) = match agent {
                HookAgent::Claude => {
                    let (dialect, source) = match tool {
                        "Bash" => (Dialect::Sh, ReasonSource::BashDescription),
                        "PowerShell" => (Dialect::Ps, ReasonSource::PowershellDescription),
                        _ => return None,
                    };
                    let command = input.get("command")?.as_str()?.to_owned();
                    let description = text(input.get("description")).map(|d| (d, source));
                    (dialect, command, description)
                }
                _ => {
                    if tool != "Bash" {
                        return None;
                    }
                    let dialect = if windows { Dialect::Ps } else { Dialect::Sh };
                    (dialect, codex_command(input.get("command")?)?, None)
                }
            };
            Some(Call {
                agent,
                event,
                dialect,
                command,
                description,
                session: text(call.get("session_id")),
                tool_id: text(call.get("tool_use_id")),
                cwd: text(call.get("cwd")),
            })
        }
        HookAgent::Agy => {
            let event = event_of(call.get("hookEventName"))?;
            let tool = call.get("toolCall")?;
            if tool.get("name")?.as_str()? != "run_command" {
                return None;
            }
            let args = tool.get("args")?;
            let command = args.get("CommandLine")?.as_str()?.to_owned();
            let description = text(args.get("toolSummary")).map(|d| (d, ReasonSource::AgySummary));
            Some(Call {
                agent,
                event,
                dialect: if windows { Dialect::Ps } else { Dialect::Sh },
                command,
                description,
                session: text(call.get("conversationId")),
                tool_id: text(tool.get("id")),
                cwd: text(call.get("cwd")),
            })
        }
    }
}

/// The answer that leaves the call to the agent's own rules and modes: nothing for Claude Code and Codex, and agy's
/// required `decision` as `allow` (which hands the call on and approves nothing).
pub fn pass(agent: HookAgent) -> Option<String> {
    match agent {
        HookAgent::Agy => Some(json!({ "decision": "allow" }).to_string()),
        _ => None,
    }
}

/// The answer that denies the call, with `reason` for the agent.
pub fn deny(agent: HookAgent, reason: &str) -> String {
    let v = match agent {
        HookAgent::Agy => json!({ "decision": "deny", "reason": reason }),
        _ => json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason,
            }
        }),
    };
    json::to_ascii(&v.to_string())
}

/// The window's id for a call of the hook: `h` and 16 hexadecimal digits of FNV-1a (64 bits) of the agent, the session
/// and the tool call's id (the command when there is no id). The hook after the command computes the same.
pub fn window_id(call: &Call) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |s: &str| {
        for b in s.bytes().chain([0u8]) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    eat(call.agent.name());
    eat(call.session.as_deref().unwrap_or(""));
    match call.tool_id.as_deref() {
        Some(id) => eat(id),
        None => eat(&call.command),
    }
    format!("h{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn claude(
        event: &str,
        tool: &str,
        command: &str,
        description: &str,
        mode: &str,
    ) -> String {
        json!({
            "session_id": "s1",
            "transcript_path": "/t",
            "cwd": "/w",
            "hook_event_name": event,
            "permission_mode": mode,
            "tool_name": tool,
            "tool_input": { "command": command, "description": description, "timeout": 120000 },
            "tool_use_id": "toolu_1",
        })
        .to_string()
    }

    pub(crate) fn codex(event: &str, command: Value, mode: &str) -> String {
        json!({
            "session_id": "s2",
            "turn_id": "t",
            "cwd": "/w",
            "hook_event_name": event,
            "model": "m",
            "permission_mode": mode,
            "tool_name": "Bash",
            "tool_input": { "command": command },
            "tool_use_id": "call_1",
        })
        .to_string()
    }

    /// The permission modes in which the hook works: all of Claude Code's but `plan` (Codex sends `default` or
    /// `bypassPermissions`).
    const MODES: [&str; 5] = [
        "default",
        "acceptEdits",
        "auto",
        "dontAsk",
        "bypassPermissions",
    ];

    pub(crate) fn agy(event: &str, tool: &str, command: &str, summary: &str) -> String {
        json!({
            "toolCall": {
                "id": "toolu_01",
                "name": tool,
                "args": { "CommandLine": command, "WaitMsBeforeAsync": 5000, "toolSummary": summary },
            },
            "stepIdx": 3,
            "hookEventName": event,
            "cwd": "/w",
            "conversationId": "c3",
        })
        .to_string()
    }

    #[test]
    fn claude_calls() {
        let c = parse(
            HookAgent::Claude,
            &claude("PreToolUse", "Bash", "gh auth login", "Sign in", "default"),
            false,
        )
        .unwrap();
        assert_eq!(c.event, Event::Pre);
        assert_eq!(c.dialect, Dialect::Sh);
        assert_eq!(c.command, "gh auth login");
        assert_eq!(
            c.description,
            Some(("Sign in".into(), ReasonSource::BashDescription))
        );
        assert_eq!(c.session.as_deref(), Some("s1"));
        assert_eq!(c.tool_id.as_deref(), Some("toolu_1"));
        assert_eq!(c.cwd.as_deref(), Some("/w"));
        let p = parse(
            HookAgent::Claude,
            &claude("PostToolUse", "PowerShell", "gsudo x", "", "acceptEdits"),
            true,
        )
        .unwrap();
        assert_eq!((p.event, p.dialect), (Event::Post, Dialect::Ps));
        assert_eq!(p.description, None);
        let failed = parse(
            HookAgent::Claude,
            &claude("PostToolUseFailure", "Bash", "gsudo x", "", "default"),
            false,
        )
        .unwrap();
        assert_eq!(failed.event, Event::Post, "after a command that failed");
        for event in ["PreToolUse", "PostToolUse"] {
            assert_eq!(
                parse(
                    HookAgent::Claude,
                    &claude(event, "Bash", "gh auth login", "x", "plan"),
                    false
                ),
                None,
                "{event} in plan"
            );
            for mode in MODES {
                let c = parse(
                    HookAgent::Claude,
                    &claude(event, "Bash", "gh auth login", "x", mode),
                    false,
                );
                assert_eq!(
                    c.map(|c| (c.command, c.description)),
                    Some((
                        "gh auth login".to_owned(),
                        Some(("x".to_owned(), ReasonSource::BashDescription))
                    )),
                    "{event} in {mode}"
                );
            }
        }
        for other in [
            claude("PreToolUse", "Read", "x", "x", "default"),
            claude("UserPromptSubmit", "Bash", "x", "x", "default"),
            "not json".to_owned(),
            "{}".to_owned(),
            r#"{"tool_name":"Bash","tool_input":{"command":5}}"#.to_owned(),
        ] {
            assert_eq!(parse(HookAgent::Claude, &other, false), None, "{other}");
        }
    }

    #[test]
    fn codex_calls() {
        let c = parse(
            HookAgent::Codex,
            &codex("PreToolUse", json!("az login"), "default"),
            true,
        )
        .unwrap();
        assert_eq!(c.dialect, Dialect::Ps, "PowerShell on Windows");
        assert_eq!(c.description, None, "no description");
        assert_eq!(c.tool_id.as_deref(), Some("call_1"));
        let c = parse(
            HookAgent::Codex,
            &codex(
                "PostToolUse",
                json!(["bash", "-lc", "gh auth login"]),
                "bypassPermissions",
            ),
            false,
        )
        .unwrap();
        assert_eq!(c.event, Event::Post);
        assert_eq!(c.command, "bash -lc 'gh auth login'");
        let other =
            codex("PreToolUse", json!("x"), "default").replace("\"Bash\"", "\"apply_patch\"");
        assert_eq!(parse(HookAgent::Codex, &other, false), None);
        assert_eq!(
            parse(
                HookAgent::Codex,
                &codex("PreToolUse", json!("az login"), "plan"),
                false
            ),
            None,
            "plan"
        );
        for mode in MODES {
            let c = parse(
                HookAgent::Codex,
                &codex("PreToolUse", json!("az login"), mode),
                false,
            );
            assert_eq!(c.map(|c| c.command), Some("az login".to_owned()), "{mode}");
        }
    }

    #[test]
    fn agy_calls() {
        let c = parse(
            HookAgent::Agy,
            &agy(
                "PreToolUse",
                "run_command",
                "gcloud auth login",
                "Sign in to GCP",
            ),
            false,
        )
        .unwrap();
        assert_eq!(
            c.description,
            Some(("Sign in to GCP".into(), ReasonSource::AgySummary))
        );
        assert_eq!(c.session.as_deref(), Some("c3"));
        assert_eq!(c.tool_id.as_deref(), Some("toolu_01"));
        assert_eq!(
            parse(
                HookAgent::Agy,
                &agy("PreToolUse", "view_file", "x", ""),
                false
            ),
            None
        );
        assert_eq!(
            parse(
                HookAgent::Agy,
                &agy("PostToolUse", "run_command", "x", ""),
                true
            )
            .unwrap()
            .event,
            Event::Post
        );
    }

    #[test]
    fn answers_never_approve() {
        assert_eq!(pass(HookAgent::Claude), None);
        assert_eq!(pass(HookAgent::Codex), None);
        assert_eq!(
            pass(HookAgent::Agy).as_deref(),
            Some(r#"{"decision":"allow"}"#)
        );
        let d: Value = serde_json::from_str(&deny(HookAgent::Claude, "なぜ")).unwrap();
        assert_eq!(d["hookSpecificOutput"]["permissionDecision"], "deny");
        assert_eq!(d["hookSpecificOutput"]["permissionDecisionReason"], "なぜ");
        assert!(deny(HookAgent::Codex, "なぜ").is_ascii());
        let a: Value = serde_json::from_str(&deny(HookAgent::Agy, "why")).unwrap();
        assert_eq!(a, json!({ "decision": "deny", "reason": "why" }));
    }

    #[test]
    fn the_window_id_is_the_same_before_and_after() {
        let pre = parse(
            HookAgent::Claude,
            &claude("PreToolUse", "Bash", "gh auth login", "x", "default"),
            false,
        )
        .unwrap();
        let post = parse(
            HookAgent::Claude,
            &claude("PostToolUse", "Bash", "gh auth login", "x", "default"),
            false,
        )
        .unwrap();
        assert_eq!(window_id(&pre), window_id(&post));
        assert!(crate::request::valid_id(&window_id(&pre)));
        let mut other = pre.clone();
        other.tool_id = Some("toolu_2".into());
        assert_ne!(window_id(&pre), window_id(&other));
        let mut no_id = pre.clone();
        no_id.tool_id = None;
        assert_ne!(window_id(&pre), window_id(&no_id));
        assert_eq!(window_id(&pre).len(), 17);
    }

    #[test]
    fn agents_by_name() {
        assert_eq!(HookAgent::named("codex"), Some(HookAgent::Codex));
        assert_eq!(HookAgent::named("gemini"), None);
        assert_eq!(HookAgent::Agy.agent(), Agent::Agy);
    }
}
