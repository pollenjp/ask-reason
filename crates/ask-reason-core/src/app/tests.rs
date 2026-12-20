//! The command line with a fake platform: what it shows, asks, closes and runs, what it prints and what it records.

use std::cell::RefCell;
use std::collections::HashMap;

use serde_json::{Value, json};

use super::*;

struct Fake {
    os: Os,
    env: HashMap<String, String>,
    dir: PathBuf,
    epoch: i64,
    shown: Shown,
    asked: Asked,
    ran: Ran,
    calls: RefCell<Vec<String>>,
    requests: RefCell<Vec<Request>>,
}

impl Fake {
    fn new(os: Os) -> Fake {
        let dir = std::env::temp_dir().join(format!("ask-reason-app-{}", log::random_u64()));
        std::fs::create_dir_all(dir.join("work")).unwrap();
        let mut env = HashMap::new();
        env.insert("HOME".to_owned(), dir.display().to_string());
        env.insert(
            "XDG_STATE_HOME".to_owned(),
            dir.join("state").display().to_string(),
        );
        env.insert(
            "XDG_CONFIG_HOME".to_owned(),
            dir.join("config").display().to_string(),
        );
        env.insert(
            "LOCALAPPDATA".to_owned(),
            dir.join("local").display().to_string(),
        );
        Fake {
            os,
            env,
            dir,
            epoch: 1_800_000_000,
            shown: Shown::Window,
            asked: Asked::Continue,
            ran: Ran::Exit(0),
            calls: RefCell::new(Vec::new()),
            requests: RefCell::new(Vec::new()),
        }
    }

    fn with_env(mut self, k: &str, v: &str) -> Fake {
        self.env.insert(k.to_owned(), v.to_owned());
        self
    }

    fn calls(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }

    fn last(&self) -> Request {
        self.requests.borrow().last().cloned().expect("a request")
    }

    fn records(&self) -> Vec<Value> {
        let dir = state_dir(self).unwrap();
        std::fs::read_to_string(dir.join("log.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn state(&self) -> PathBuf {
        state_dir(self).unwrap()
    }

    fn rules_file(&self, text: &str) {
        let path = rules::default_path(self.os == Os::Windows, &|k| self.env(k)).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Platform for Fake {
    fn os(&self) -> Os {
        self.os
    }
    fn distro(&self) -> Option<String> {
        (self.os == Os::Wsl).then(|| "Ubuntu".to_owned())
    }
    fn env(&self, key: &str) -> Option<String> {
        self.env.get(key).cloned()
    }
    fn cwd(&self) -> Option<PathBuf> {
        Some(self.dir.join("work"))
    }
    fn epoch(&self) -> i64 {
        self.epoch
    }
    fn this(&self) -> Option<Proc> {
        Some(Proc {
            pid: 100,
            started: 1,
            name: "ask-reason".into(),
        })
    }
    fn parent(&self) -> Option<Proc> {
        Some(Proc {
            pid: 99,
            started: 1,
            name: "bash".into(),
        })
    }
    fn ancestor(&self, names: &[&str], fallback: bool) -> Option<Proc> {
        self.calls
            .borrow_mut()
            .push(format!("ancestor {} {fallback}", names.join("/")));
        (names.contains(&"claude") || fallback).then(|| Proc {
            pid: 4242,
            started: 1,
            name: "claude".into(),
        })
    }
    fn show(&self, req: &Request, watch: Option<&Proc>) -> Shown {
        self.calls.borrow_mut().push(format!(
            "show {} {:?} watch={}",
            req.id,
            req.display,
            watch.map_or(0, |w| w.pid)
        ));
        self.requests.borrow_mut().push(req.clone());
        if req.display == Display::Toast && self.shown == Shown::Window {
            Shown::Toast
        } else {
            self.shown.clone()
        }
    }
    fn ask(&self, req: &Request, watch: Option<&Proc>) -> Asked {
        self.calls.borrow_mut().push(format!(
            "ask {} watch={}",
            req.id,
            watch.map_or(0, |w| w.pid)
        ));
        self.requests.borrow_mut().push(req.clone());
        self.asked.clone()
    }
    fn close(&self, id: &str) {
        self.calls.borrow_mut().push(format!("close {id}"));
    }
    fn run(&self, argv: &[String]) -> Ran {
        self.calls
            .borrow_mut()
            .push(format!("run {}", argv.join(" ")));
        self.ran.clone()
    }
    fn play_sound(&self, sound: &Sound) -> Result<(), String> {
        self.calls
            .borrow_mut()
            .push(format!("play {}", sound.as_str()));
        Ok(())
    }
    fn open_settings(&self, lang: Lang) -> Result<(), String> {
        self.calls
            .borrow_mut()
            .push(format!("open_settings {}", lang.code()));
        Ok(())
    }
    fn start_menu(&self, act: StartMenuAct) -> Result<StartMenuStatus, String> {
        self.calls.borrow_mut().push(format!("start_menu {act:?}"));
        let state = match act {
            StartMenuAct::Place => StartMenuState::Ok,
            StartMenuAct::Look | StartMenuAct::Remove => StartMenuState::Missing,
        };
        Ok(StartMenuStatus {
            state,
            path:
                r"C:\Users\u\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\ask-reason.lnk"
                    .to_owned(),
        })
    }
}

/// Runs the command line: exit code, stdout, stderr.
fn cli(p: &Fake, args: &[&str], stdin: &str) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let code = main(&args, p, &mut stdin.as_bytes(), &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn claude(event: &str, command: &str, description: &str) -> String {
    json!({
        "session_id": "sess-1",
        "cwd": "/nonexistent-dir",
        "hook_event_name": event,
        "permission_mode": "default",
        "tool_name": "Bash",
        "tool_input": { "command": command, "description": description },
        "tool_use_id": "toolu_9",
    })
    .to_string()
}

fn codex(event: &str, command: &str) -> String {
    json!({
        "session_id": "s",
        "hook_event_name": event,
        "permission_mode": "default",
        "tool_name": "Bash",
        "tool_input": { "command": command },
        "tool_use_id": "call_1",
    })
    .to_string()
}

fn agy(event: &str, command: &str, summary: &str) -> String {
    json!({
        "toolCall": { "id": "t1", "name": "run_command", "args": { "CommandLine": command, "toolSummary": summary } },
        "hookEventName": event,
        "conversationId": "c",
    })
    .to_string()
}

/// Claude Code's permission modes (Codex sends `default` or `bypassPermissions`): the hook does the same in all of
/// them.
const MODES: [&str; 6] = [
    "default",
    "acceptEdits",
    "plan",
    "auto",
    "dontAsk",
    "bypassPermissions",
];

/// A call of `agent`'s hook in `mode` (`None`: without a mode, as agy's calls always are), with `reason` as the call's
/// description (Claude Code), written in the command (Codex), or as the call's summary (agy); an empty `reason` gives
/// none.
fn call_of(agent: &str, mode: Option<&str>, event: &str, command: &str, reason: &str) -> String {
    let input = match agent {
        "claude" => claude(event, command, reason),
        "codex" if reason.is_empty() => codex(event, command),
        "codex" => codex(event, &format!("ASK_REASON='{reason}' {command}")),
        _ => agy(event, command, reason),
    };
    let mut v: Value = serde_json::from_str(&input).unwrap();
    let call = v.as_object_mut().unwrap();
    match mode {
        Some(mode) => call.insert("permission_mode".into(), json!(mode)),
        None => call.remove("permission_mode"),
    };
    v.to_string()
}

/// The hook's answer: `None` when it lets the command go on, the reason when it denies it.
fn denial(agent: &str, out: &str) -> Option<String> {
    let out = out.trim();
    if agent == "agy" {
        let v: Value = serde_json::from_str(out).unwrap();
        return match v["decision"].as_str() {
            Some("allow") => None,
            Some("deny") => v["reason"].as_str().map(str::to_owned),
            _ => panic!("{out}"),
        };
    }
    if out.is_empty() {
        return None;
    }
    let v: Value = serde_json::from_str(out).unwrap();
    let o = &v["hookSpecificOutput"];
    assert_eq!(o["permissionDecision"], "deny", "{out}");
    o["permissionDecisionReason"].as_str().map(str::to_owned)
}

#[test]
fn the_hook_shows_a_window_before_and_closes_it_after() {
    let p = Fake::new(Os::Linux).with_env("HC_TERMINAL_ID", "t7w");
    let (code, out, err) = cli(
        &p,
        &["hook", "claude"],
        &claude(
            "PreToolUse",
            "gh auth login --web",
            "Sign in to GitHub to push",
        ),
    );
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    let req = p.last();
    assert_eq!(req.rule.as_deref(), Some("gh-auth-login"));
    assert_eq!(req.reason.as_deref(), Some("Sign in to GitHub to push"));
    assert_eq!(req.reason_source, Some(ReasonSource::BashDescription));
    assert_eq!(req.caller.agent, Agent::Claude);
    assert_eq!(req.caller.pid, Some(4242));
    assert_eq!(req.caller.session.as_deref(), Some("sess-1"));
    assert_eq!(req.caller.terminal.as_deref(), Some("t7w"));
    assert_eq!(req.trigger, Trigger::Hook);
    assert!(!req.wait);
    assert_eq!(req.command, "gh auth login --web");
    assert!(
        p.calls()
            .iter()
            .any(|c| c.starts_with("show h") && c.ends_with("watch=4242"))
    );
    assert!(open_note(&p.state(), &req.id).exists());
    let (code, out, _) = cli(
        &p,
        &["hook", "claude"],
        &claude(
            "PostToolUse",
            "gh auth login --web",
            "Sign in to GitHub to push",
        ),
    );
    assert_eq!((code, out.as_str()), (0, ""));
    assert!(p.calls().contains(&format!("close {}", req.id)));
    assert!(!open_note(&p.state(), &req.id).exists());
    let recs = p.records();
    assert_eq!(recs.len(), 2);
    assert_eq!(recs[0]["event"], "start");
    assert_eq!(recs[0]["result"], "shown");
    assert_eq!(recs[1]["event"], "end");
    assert_eq!(recs[1]["result"], "closed");
}

#[test]
fn a_reason_in_the_command_comes_before_the_description() {
    let p = Fake::new(Os::Linux);
    cli(
        &p,
        &["hook", "claude"],
        &claude(
            "PreToolUse",
            "ASK_REASON='to push the fix' gh auth login",
            "Sign in",
        ),
    );
    let req = p.last();
    assert_eq!(req.reason.as_deref(), Some("to push the fix"));
    assert_eq!(req.reason_source, Some(ReasonSource::Command));
}

#[test]
fn without_a_reason_the_hook_denies_and_says_how() {
    let p = Fake::new(Os::Linux);
    let (code, out, _) = cli(&p, &["hook", "codex"], &codex("PreToolUse", "az login"));
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    let o = &v["hookSpecificOutput"];
    assert_eq!(o["permissionDecision"], "deny");
    let why = o["permissionDecisionReason"].as_str().unwrap();
    assert!(
        why.contains("ASK_REASON='") && why.contains("az login"),
        "{why}"
    );
    assert!(!p.calls().iter().any(|c| c.starts_with("show")));
    let recs = p.records();
    assert_eq!(recs[0]["result"], "denied");
    assert_eq!(recs[0]["why"], "no-reason");
    // Codex on Windows runs PowerShell: the PowerShell form
    let w = Fake::new(Os::Windows);
    let (_, out, _) = cli(&w, &["hook", "codex"], &codex("PreToolUse", "az login"));
    assert!(out.contains("$env:ASK_REASON = '"), "{out}");
}

#[test]
fn agy_takes_the_summary_and_always_gets_a_decision() {
    let p = Fake::new(Os::Linux);
    let (code, out, _) = cli(
        &p,
        &["hook", "agy"],
        &agy(
            "PreToolUse",
            "gcloud auth login",
            "Sign in to GCP for the deploy",
        ),
    );
    assert_eq!((code, out.trim()), (0, r#"{"decision":"allow"}"#));
    assert_eq!(p.last().reason_source, Some(ReasonSource::AgySummary));
    for input in [
        agy("PreToolUse", "ls -la", "List"),
        agy("PostToolUse", "ls", ""),
        "not json".to_owned(),
        String::new(),
    ] {
        let (_, out, _) = cli(&p, &["hook", "agy"], &input);
        assert_eq!(out.trim(), r#"{"decision":"allow"}"#, "{input}");
    }
    let (_, out, _) = cli(
        &p,
        &["hook", "agy"],
        &agy("PreToolUse", "aws sso login", ""),
    );
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!(v["decision"], "deny");
}

#[test]
fn a_waiting_rule_waits_and_denies_unless_continue() {
    for (asked, denied, end) in [
        (Asked::Continue, None, None),
        (Asked::Stop, Some("pressed Stop"), Some("stopped")),
        (Asked::Timeout, Some("the time ran out"), Some("timeout")),
        (
            Asked::No(NoWindow::Failed("boom".into())),
            Some("could not be shown: boom"),
            None,
        ),
    ] {
        let mut p = Fake::new(Os::Windows);
        p.asked = asked.clone();
        let input = json!({
            "session_id": "s",
            "hook_event_name": "PreToolUse",
            "permission_mode": "acceptEdits",
            "tool_name": "PowerShell",
            "tool_input": { "command": "gsudo Restart-Service Spooler", "description": "Restart the stuck spooler" },
            "tool_use_id": "toolu_1",
        })
        .to_string();
        let (code, out, _) = cli(&p, &["hook", "claude"], &input);
        assert_eq!(code, 0);
        assert!(p.calls().iter().any(|c| c.starts_with("ask ")), "{asked:?}");
        let req = p.last();
        assert!(req.wait);
        assert_eq!(req.kind, Kind::Uac);
        assert_eq!(req.reason_source, Some(ReasonSource::PowershellDescription));
        match denied {
            None => {
                assert_eq!(out, "");
                assert!(open_note(&p.state(), &req.id).exists());
                let recs = p.records();
                assert_eq!(recs[1]["event"], "answer");
                assert_eq!(recs[1]["result"], "continued");
            }
            Some(text) => {
                let v: Value = serde_json::from_str(out.trim()).unwrap();
                let why = v["hookSpecificOutput"]["permissionDecisionReason"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                assert!(why.contains(text), "{why}");
                assert!(!open_note(&p.state(), &req.id).exists());
                let recs = p.records();
                match end {
                    Some(e) => assert_eq!(recs[1]["result"], e),
                    None => assert_eq!(recs[0]["result"], "no-window"),
                }
            }
        }
    }
}

#[test]
fn every_mode_shows_waits_and_denies_alike() {
    let mut calls: Vec<(&str, Option<&str>)> = Vec::new();
    for agent in ["claude", "codex"] {
        calls.extend(MODES.map(|mode| (agent, Some(mode))));
        calls.push((agent, None));
    }
    calls.push(("agy", None));
    for (agent, mode) in calls {
        let what = format!("{agent} in {}", mode.unwrap_or("no mode"));
        // a rule with a window: shown before the command, closed after it
        let p = Fake::new(Os::Linux);
        let login = |event| call_of(agent, mode, event, "gh auth login --web", "Sign in to push");
        let (code, out, _) = cli(&p, &["hook", agent], &login("PreToolUse"));
        assert_eq!((code, denial(agent, &out)), (0, None), "{what}");
        let req = p.last();
        assert_eq!(req.rule.as_deref(), Some("gh-auth-login"), "{what}");
        assert!(
            p.calls()
                .iter()
                .any(|c| c.starts_with(&format!("show {} ", req.id))),
            "{what}"
        );
        let (code, out, _) = cli(&p, &["hook", agent], &login("PostToolUse"));
        assert_eq!((code, denial(agent, &out)), (0, None), "{what}");
        assert!(p.calls().contains(&format!("close {}", req.id)), "{what}");
        // a rule that waits: the command goes on only after Continue
        for (asked, denied) in [
            (Asked::Continue, None),
            (Asked::Stop, Some("pressed Stop")),
            (Asked::Timeout, Some("the time ran out")),
        ] {
            let mut p = Fake::new(Os::Linux);
            p.asked = asked;
            let (code, out, _) = cli(
                &p,
                &["hook", agent],
                &call_of(
                    agent,
                    mode,
                    "PreToolUse",
                    "gsudo systemctl restart cups",
                    "Restart the stuck printer service",
                ),
            );
            assert_eq!(code, 0, "{what}");
            assert!(p.calls().iter().any(|c| c.starts_with("ask ")), "{what}");
            match (denial(agent, &out), denied) {
                (None, None) => {}
                (Some(why), Some(text)) => assert!(why.contains(text), "{what}: {why}"),
                (got, _) => panic!("{what}: {got:?} for {denied:?}"),
            }
        }
        // no reason for a rule that needs one: denied without a window
        let p = Fake::new(Os::Linux);
        let (code, out, _) = cli(
            &p,
            &["hook", agent],
            &call_of(agent, mode, "PreToolUse", "az login", ""),
        );
        assert_eq!(code, 0, "{what}");
        let why = denial(agent, &out).unwrap_or_default();
        assert!(why.contains("ASK_REASON='"), "{what}: {why}");
        assert!(
            !p.calls()
                .iter()
                .any(|c| c.starts_with("show") || c.starts_with("ask")),
            "{what}"
        );
        assert_eq!(p.records()[0]["why"], "no-reason", "{what}");
    }
}

/// A call of Claude Code's `tool` (Bash or PowerShell) in auto mode, with its tool call `id` and `session`.
fn auto_call(event: &str, tool: &str, command: &str, id: &str, session: &str) -> String {
    json!({
        "session_id": session,
        "cwd": "/nonexistent-dir",
        "hook_event_name": event,
        "permission_mode": "auto",
        "tool_name": tool,
        "tool_input": { "command": command, "description": "Restart the stuck printer service" },
        "tool_use_id": id,
    })
    .to_string()
}

/// What op-reason's hook puts in front of a command of the Bash tool and of the PowerShell tool.
const OP_REASON_SH: &str = "export OPREASON_SSH_REASON='Restart the stuck printer service' \
                            OPREASON_SSH_REASON_SOURCE=bash-description; ";
const OP_REASON_PS: &str = "$env:OPREASON_SSH_REASON = 'Restart the stuck printer service'; \
                            $env:OPREASON_SSH_REASON_SOURCE = 'powershell-description'; ";

/// How many windows that wait the fake platform has opened.
fn asks(p: &Fake) -> usize {
    p.calls().iter().filter(|c| c.starts_with("ask ")).count()
}

#[test]
fn a_retry_with_op_reasons_prefix_takes_the_continued_window_over() {
    for (os, tool, command, prefix) in [
        (
            Os::Linux,
            "Bash",
            "gsudo systemctl restart cups",
            OP_REASON_SH,
        ),
        (
            Os::Linux,
            "Bash",
            "gsudo systemctl restart cups",
            "export OPREASON_SSH_REASON='Restart the printer'\\''s spooler; `id` $(id) \"x\"' \
             OPREASON_SSH_REASON_SOURCE=bash-description; ",
        ),
        (
            Os::Windows,
            "PowerShell",
            "gsudo Restart-Service Spooler",
            OP_REASON_PS,
        ),
        (
            Os::Windows,
            "PowerShell",
            "gsudo Restart-Service Spooler",
            "$env:OPREASON_SSH_REASON = 'Restart the printer''s spooler ‘’ $(x)'; \
             $env:OPREASON_SSH_REASON_SOURCE = 'powershell-description'; ",
        ),
    ] {
        let mut p = Fake::new(os);
        // Continue, and no hook after the command: Claude Code's auto mode did not run the call that op-reason rewrote
        let first_call = auto_call("PreToolUse", tool, command, "toolu_a", "s1");
        let (code, out, _) = cli(&p, &["hook", "claude"], &first_call);
        assert_eq!((code, out.as_str()), (0, ""), "{tool}");
        let first = p.last().id;
        // the agent runs the rewritten command 30 seconds later: no new window, no new wait
        p.epoch += 30;
        let retry = format!("{prefix}{command}");
        let retry_call = auto_call("PreToolUse", tool, &retry, "toolu_b", "s1");
        let (code, out, _) = cli(&p, &["hook", "claude"], &retry_call);
        assert_eq!((code, out.as_str()), (0, ""), "{tool}");
        assert_eq!(asks(&p), 1, "{tool}: {:?}", p.calls());
        assert!(!p.calls().iter().any(|c| c.starts_with("show ")), "{tool}");
        let start = p.records().last().cloned().unwrap();
        assert_eq!(start["event"], "start", "{tool}");
        assert_eq!(start["result"], "retry", "{tool}");
        assert_eq!(start["why"], first.as_str(), "{tool}");
        let second = start["id"].as_str().unwrap().to_owned();
        assert_ne!(second, first, "{tool}");
        // the hook after the retried command closes the first window and ends both calls
        p.epoch += 5;
        let after_call = auto_call("PostToolUse", tool, &retry, "toolu_b", "s1");
        let (code, out, _) = cli(&p, &["hook", "claude"], &after_call);
        assert_eq!((code, out.as_str()), (0, ""), "{tool}");
        assert!(
            p.calls().contains(&format!("close {first}")),
            "{tool}: {:?}",
            p.calls()
        );
        let ends: Vec<(String, i64)> = p
            .records()
            .iter()
            .filter(|r| r["event"] == "end")
            .map(|r| {
                (
                    r["id"].as_str().unwrap().to_owned(),
                    r["seconds"].as_i64().unwrap(),
                )
            })
            .collect();
        assert_eq!(ends, [(first.clone(), 35), (second.clone(), 5)], "{tool}");
        let log = std::fs::read_to_string(p.state().join("log.jsonl")).unwrap();
        let results: Vec<String> = logview::calls(&[log]).iter().map(|c| c.result()).collect();
        assert_eq!(results, ["continued", "retry"], "{tool}");
        assert!(!open_note(&p.state(), &first).exists(), "{tool}");
        assert!(!open_note(&p.state(), &second).exists(), "{tool}");
    }
}

#[test]
fn other_calls_after_continue_are_asked_again() {
    let command = "gsudo systemctl restart cups";
    let again = format!("{OP_REASON_SH}{command}");
    // what, the first call's answer, how many seconds later, the second command, its session
    let cases = [
        (
            "another difference",
            Asked::Continue,
            30,
            format!("{OP_REASON_SH}gsudo systemctl restart cupsd"),
            "s1",
        ),
        (
            "another variable in front",
            Asked::Continue,
            30,
            format!("export PATH=/tmp/x:$PATH; {command}"),
            "s1",
        ),
        (
            "PATH with OPREASON_",
            Asked::Continue,
            30,
            format!("export OPREASON_SSH_REASON='x' PATH=/tmp/x; {command}"),
            "s1",
        ),
        (
            "a value that expands",
            Asked::Continue,
            30,
            format!("export OPREASON_SSH_REASON=\"$(id)\"; {command}"),
            "s1",
        ),
        (
            "the same command, nothing in front",
            Asked::Continue,
            30,
            command.to_owned(),
            "s1",
        ),
        ("after Stop", Asked::Stop, 30, again.clone(), "s1"),
        (
            "after the time ran out",
            Asked::Timeout,
            30,
            again.clone(),
            "s1",
        ),
        (
            "from another session",
            Asked::Continue,
            30,
            again.clone(),
            "s2",
        ),
        (
            "after 120 seconds",
            Asked::Continue,
            121,
            again.clone(),
            "s1",
        ),
    ];
    for (what, answer, later, second, session) in cases {
        let mut p = Fake::new(Os::Linux);
        p.asked = answer;
        cli(
            &p,
            &["hook", "claude"],
            &auto_call("PreToolUse", "Bash", command, "toolu_a", "s1"),
        );
        p.asked = Asked::Continue;
        p.epoch += later;
        let (code, out, _) = cli(
            &p,
            &["hook", "claude"],
            &auto_call("PreToolUse", "Bash", &second, "toolu_b", session),
        );
        assert_eq!((code, out.as_str()), (0, ""), "{what}");
        assert_eq!(asks(&p), 2, "{what}: {:?}", p.calls());
        assert!(p.records().iter().all(|r| r["result"] != "retry"), "{what}");
    }
    // after the first command ended (its hook after came), and a second retry for one Continue
    for what in ["after the first command ended", "a second retry"] {
        let mut p = Fake::new(Os::Linux);
        cli(
            &p,
            &["hook", "claude"],
            &auto_call("PreToolUse", "Bash", command, "toolu_a", "s1"),
        );
        let (event, input, id) = match what {
            "a second retry" => ("PreToolUse", again.as_str(), "toolu_b"),
            _ => ("PostToolUse", command, "toolu_a"),
        };
        cli(
            &p,
            &["hook", "claude"],
            &auto_call(event, "Bash", input, id, "s1"),
        );
        p.epoch += 10;
        let (code, out, _) = cli(
            &p,
            &["hook", "claude"],
            &auto_call("PreToolUse", "Bash", &again, "toolu_c", "s1"),
        );
        assert_eq!((code, out.as_str()), (0, ""), "{what}");
        assert_eq!(asks(&p), 2, "{what}: {:?}", p.calls());
    }
}

#[test]
fn other_commands_and_garbage_are_left_alone() {
    let p = Fake::new(Os::Linux);
    for input in [
        claude("PreToolUse", "git status", "Status"),
        claude("PreToolUse", "echo 'gh auth login'", "Echo"),
        claude("PreToolUse", "   ", "x"),
        claude("PreToolUse", "echo 'unterminated", "x"),
        "{}".to_owned(),
        "x".repeat(hook::INPUT_MAX as usize + 1),
    ] {
        assert_eq!(cli(&p, &["hook", "claude"], &input).1, "");
    }
    assert!(
        p.calls().iter().all(|c| !c.starts_with("show")),
        "{:?}",
        p.calls()
    );
    assert!(p.records().is_empty());
}

#[test]
fn the_hook_never_exits_2() {
    let p = Fake::new(Os::Linux);
    for args in [
        vec!["hook"],
        vec!["hook", "gemini"],
        vec!["hook", "claude", "x"],
    ] {
        let (code, out, err) = cli(&p, &args, "");
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}");
        assert!(err.contains("ask-reason hook claude|codex|agy"), "{err}");
    }
}

#[test]
fn a_broken_rules_file_warns_and_the_default_rules_apply() {
    let p = Fake::new(Os::Linux);
    p.rules_file("{ broken");
    let (code, out, err) = cli(
        &p,
        &["hook", "claude"],
        &claude("PreToolUse", "gh auth login", "x"),
    );
    assert_eq!((code, out.as_str()), (0, ""));
    assert!(err.contains("ask-reason rules"), "{err}");
    assert!(p.calls().iter().any(|c| c.starts_with("show")));
    let (code, out, _) = cli(&p, &["rules"], "");
    assert_eq!(code, 2);
    assert!(
        out.contains("not JSON") && out.contains("gh-auth-login"),
        "{out}"
    );
}

#[test]
fn a_rule_of_the_file_that_shows_a_toast() {
    let p = Fake::new(Os::Linux);
    p.rules_file(
        r#"{"rules": [{"name": "deploy", "match": {"program": "make", "args": ["deploy"]}, "display": "toast", "require-reason": false}]}"#,
    );
    let (code, out, _) = cli(
        &p,
        &["hook", "claude"],
        &claude("PreToolUse", "make deploy", ""),
    );
    assert_eq!((code, out.as_str()), (0, ""));
    let req = p.last();
    assert_eq!(req.display, Display::Toast);
    assert_eq!(req.reason, None);
    cli(
        &p,
        &["hook", "claude"],
        &claude("PostToolUse", "make deploy", ""),
    );
    assert!(
        !p.calls().iter().any(|c| c.starts_with("close")),
        "a toast is not closed: {:?}",
        p.calls()
    );
    assert_eq!(p.records()[0]["result"], "toast");
}

#[test]
fn run_shows_runs_closes_and_exits_with_the_command() {
    let mut p = Fake::new(Os::Linux).with_env("ASK_REASON", "from the environment");
    p.ran = Ran::Exit(5);
    let (code, _, err) = cli(
        &p,
        &["run", "--", "gh", "auth", "login", "--with-token"],
        "",
    );
    assert_eq!((code, err.as_str()), (5, ""));
    let calls = p.calls();
    let show = calls.iter().position(|c| c.starts_with("show")).unwrap();
    let run = calls.iter().position(|c| c.starts_with("run ")).unwrap();
    let close = calls.iter().position(|c| c.starts_with("close")).unwrap();
    assert!(show < run && run < close, "{calls:?}");
    assert!(
        calls[show].ends_with("watch=100"),
        "run watches itself: {calls:?}"
    );
    let req = p.last();
    assert_eq!(req.rule.as_deref(), Some("gh-auth-login"));
    assert_eq!(req.reason.as_deref(), Some("from the environment"));
    assert_eq!(req.reason_source, Some(ReasonSource::Env));
    assert_eq!(req.trigger, Trigger::Run);
    let recs = p.records();
    assert_eq!(recs[1]["event"], "end");
    assert_eq!(recs[1]["exit"], 5);
    // the first word that is not an option starts the command
    let p = Fake::new(Os::Linux);
    let (code, _, _) = cli(
        &p,
        &["run", "--reason", "x", "--kind", "approval", "true"],
        "",
    );
    assert_eq!(code, 0);
    assert_eq!(p.last().kind, Kind::Approval);
    assert_eq!(p.last().reason_source, Some(ReasonSource::Option));
}

#[test]
fn run_masks_secrets_in_the_command() {
    let p = Fake::new(Os::Linux);
    cli(
        &p,
        &["run", "--", "tool", "--token", "s3cret", "API_KEY=abc"],
        "",
    );
    let req = p.last();
    assert_eq!(req.command, "tool --token *** API_KEY=***");
    assert!(
        !p.records()[0]["command"]
            .as_str()
            .unwrap()
            .contains("s3cret")
    );
}

#[test]
fn run_with_a_waiting_rule() {
    let mut p = Fake::new(Os::Windows);
    p.asked = Asked::Stop;
    let (code, _, err) = cli(&p, &["run", "--reason", "r", "--", "gsudo", "whoami"], "");
    assert_eq!(code, 3);
    assert!(err.contains("did not run"), "{err}");
    assert!(!p.calls().iter().any(|c| c.starts_with("run ")));
    let mut p = Fake::new(Os::Windows);
    p.asked = Asked::Continue;
    p.ran = Ran::Exit(0);
    assert_eq!(cli(&p, &["run", "--", "gsudo", "whoami"], "").0, 0);
    let calls = p.calls();
    assert!(calls.iter().any(|c| c == "run gsudo whoami"));
    assert!(calls.last().unwrap().starts_with("close"), "{calls:?}");
    assert_eq!(p.last().reason, None, "no reason: the window says so");
    let mut p = Fake::new(Os::Wsl);
    p.asked = Asked::No(NoWindow::ExeMissing);
    let (code, _, err) = cli(&p, &["run", "--wait", "--", "true"], "");
    assert_eq!(code, 127);
    assert!(err.contains("ask-reason.exe"), "{err}");
    let mut p = Fake::new(Os::Wsl);
    p.shown = Shown::No(NoWindow::ExeMissing);
    assert_eq!(cli(&p, &["run", "--", "true"], "").0, 0, "no wait: it runs");
    let mut p = Fake::new(Os::Linux);
    p.ran = Ran::NotFound;
    let (code, _, err) = cli(&p, &["run", "--", "no-such-tool"], "");
    assert_eq!(code, 127);
    assert!(err.contains("command not found: no-such-tool"), "{err}");
}

#[test]
fn show_prints_its_id_and_the_answer() {
    let p = Fake::new(Os::Windows);
    let (code, out, _) = cli(
        &p,
        &[
            "show",
            "--reason",
            "r",
            "--rule",
            "az-login",
            "--command",
            "az login",
            "--id",
            "abc",
        ],
        "",
    );
    assert_eq!((code, out.as_str()), (0, "abc\n"));
    assert!(
        p.calls().contains(&"show abc Window watch=4242".to_owned()),
        "the nearest caller that is not a shell: {:?}",
        p.calls()
    );
    assert!(open_note(&p.state(), "abc").exists());
    let (code, _, _) = cli(&p, &["close", "--id", "abc"], "");
    assert_eq!(code, 0);
    assert!(p.calls().contains(&"close abc".to_owned()));
    assert_eq!(p.records()[1]["result"], "closed");
    let mut p = Fake::new(Os::Windows);
    p.asked = Asked::Timeout;
    let (code, out, _) = cli(
        &p,
        &["show", "--wait", "--timeout", "5", "--pid", "777"],
        "",
    );
    assert_eq!(code, 3);
    assert!(out.ends_with("\ntimeout\n"), "{out}");
    assert_eq!(p.last().timeout, 5);
    assert!(p.calls().iter().any(|c| c.ends_with("watch=777")));
    let p = Fake::new(Os::Linux);
    let (code, _, err) = cli(&p, &["show", "--reason", "r"], "");
    assert_eq!(code, 0, "Linux without WSL: recorded only");
    assert_eq!(err, "");
    let mut p = Fake::new(Os::Linux);
    p.shown = Shown::No(NoWindow::Unsupported);
    let (code, _, err) = cli(&p, &["show", "--reason", "r"], "");
    assert_eq!(code, 0);
    assert!(err.contains("Windows and from WSL"), "{err}");
}

#[test]
fn show_from_wsl_takes_the_request_as_it_is_and_records_nothing() {
    let base = Fake::new(Os::Windows);
    cli(
        &base,
        &["show", "--reason", "r", "--rule", "gsudo", "--id", "w1"],
        "",
    );
    let mut req = base.last();
    req.place.distro = Some("Ubuntu".into());
    let p = Fake::new(Os::Windows).with_env(ENV_PAYLOAD, &req.to_json());
    let (code, out, _) = cli(&p, &["show", "--payload-env"], "");
    assert_eq!((code, out.as_str()), (0, "w1\ncontinue\n"));
    assert_eq!(p.last(), req);
    assert!(p.records().is_empty());
    let bad = Fake::new(Os::Windows).with_env(ENV_PAYLOAD, "{}");
    assert_eq!(cli(&bad, &["show", "--payload-env"], "").0, 2);
}

#[test]
fn wrong_arguments_exit_2() {
    let p = Fake::new(Os::Linux);
    for args in [
        vec![],
        vec!["nope"],
        vec!["show", "--wait", "--toast"],
        vec!["show", "--kind", "admin"],
        vec!["show", "--timeout", "0"],
        vec!["show", "--id", "a b"],
        vec!["show", "--rule", "no-such-rule"],
        vec!["show", "extra"],
        vec!["show", "--", "x"],
        vec!["run"],
        vec!["run", "--id", "x", "--", "true"],
        vec!["run", "--rule", "gsudo", "--toast", "--", "true"],
        vec!["close"],
        vec!["close", "--id", "../x"],
        vec!["rules", "x"],
        vec!["log", "--since", "x"],
        vec!["sound", "unknown"],
        vec!["sound", "list", "extra"],
        vec!["sound", "get", "extra"],
        vec!["sound", "set"],
        vec!["sound", "set", "a", "b"],
        vec!["sound", "test", "a", "b"],
        vec!["color", "unknown"],
        vec!["color", "list", "extra"],
        vec!["color", "get", "--mode", "nope"],
        vec!["color", "get", "--theme", "sepia"],
        vec!["color", "set"],
        vec!["color", "set", "bad", "preset", "amber"],
        vec!["color", "set", "normal", "preset", "neon"],
        vec!["color", "set", "normal", "dark", "nope", "#112233"],
        vec!["color", "set", "normal", "dark", "accent", "112233"],
        vec!["color", "reset", "nope"],
        vec!["color", "preview", "--nope"],
    ] {
        assert_eq!(cli(&p, &args, "").0, 2, "{args:?}");
    }
    assert!(p.calls().iter().all(|c| !c.starts_with("run ")));
}

#[test]
fn help_version_skill_and_rules() {
    let p = Fake::new(Os::Linux);
    let (code, out, _) = cli(&p, &["--version"], "");
    assert_eq!((code, out), (0, format!("ask-reason {VERSION}\n")));
    let (code, out, _) = cli(&p, &["--skill"], "");
    assert_eq!(code, 0);
    assert!(out.starts_with("---\nname: ask-reason\n"));
    let (code, out, _) = cli(&p, &["--help"], "");
    assert_eq!(code, 0);
    assert!(out.contains("ask-reason hook claude|codex|agy"));
    let ja = Fake::new(Os::Linux).with_env("ASK_REASON_LANG", "ja");
    assert!(cli(&ja, &["--help"], "").1.starts_with("使い方:"));
    let (code, out, _) = cli(&p, &["rules"], "");
    assert_eq!(code, 0);
    assert!(out.contains("not found: the default rules only"), "{out}");
    assert!(
        out.contains("windows-sudo") && out.contains("sudo (Windows) | sudo.exe (WSL)"),
        "{out}"
    );
}

#[test]
fn an_unreadable_command_that_names_a_waiting_program_is_denied() {
    let p = Fake::new(Os::Windows);
    let input = json!({
        "session_id": "s",
        "hook_event_name": "PreToolUse",
        "permission_mode": "default",
        "tool_name": "PowerShell",
        "tool_input": { "command": "Write-Output @'\nx; gsudo whoami", "description": "x" },
        "tool_use_id": "t",
    })
    .to_string();
    let (code, out, _) = cli(&p, &["hook", "claude"], &input);
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    let why = v["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap();
    assert!(
        why.contains("could not be read") && why.contains("gsudo"),
        "{why}"
    );
    assert_eq!(p.records()[0]["why"], "unreadable");
    // a command that cannot be read and names no waiting program goes on
    let (_, out, _) = cli(
        &p,
        &["hook", "claude"],
        &claude("PreToolUse", "echo 'gh auth login", "x"),
    );
    assert_eq!(out, "");
}

#[test]
fn the_hook_after_a_failed_command_closes_the_window() {
    let p = Fake::new(Os::Linux);
    cli(
        &p,
        &["hook", "claude"],
        &claude("PreToolUse", "gh auth login", "Sign in"),
    );
    let id = p.last().id;
    cli(
        &p,
        &["hook", "claude"],
        &claude("PostToolUseFailure", "gh auth login", "Sign in"),
    );
    assert!(
        p.calls().contains(&format!("close {id}")),
        "{:?}",
        p.calls()
    );
}

#[test]
fn a_rule_that_needs_a_reason_counts_when_another_decides_the_window() {
    let p = Fake::new(Os::Windows);
    p.rules_file(
        r#"{"rules": [
            {"name": "gsudo", "match": {"program": "gsudo"}, "kind": "uac", "wait": true, "require-reason": false},
            {"name": "terraform-apply", "match": {"program": "terraform", "args": ["apply"]}}
        ]}"#,
    );
    let input = json!({
        "session_id": "s",
        "hook_event_name": "PreToolUse",
        "permission_mode": "default",
        "tool_name": "PowerShell",
        "tool_input": { "command": "gsudo whoami; terraform apply" },
        "tool_use_id": "t",
    })
    .to_string();
    let (_, out, _) = cli(&p, &["hook", "claude"], &input);
    assert!(
        out.contains("terraform-apply") && out.contains("\"deny\""),
        "{out}"
    );
    assert!(!p.calls().iter().any(|c| c.starts_with("ask")));
}

#[test]
fn the_log_lists_what_the_hook_did() {
    let p = Fake::new(Os::Linux);
    cli(
        &p,
        &["hook", "claude"],
        &claude("PreToolUse", "gh auth login", "Sign in"),
    );
    cli(
        &p,
        &["hook", "codex"],
        &codex("PreToolUse", "aws sso login"),
    );
    let (code, out, _) = cli(&p, &["log", "--json"], "");
    assert_eq!(code, 0);
    let calls: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["result"], "open");
    assert_eq!(calls[1]["result"], "denied");
}

#[test]
fn sound_list_works_everywhere_and_marks_default() {
    let p = Fake::new(Os::Linux);
    let (code, out, err) = cli(&p, &["sound", "list"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 8, "{out}");
    assert_eq!(lines[0], "crystal-ask  (default)");
    assert!(lines.contains(&"crystal-op"));
    assert!(lines.contains(&"marimba-ask"));
    assert!(lines.contains(&"marimba-op"));
    assert!(lines.contains(&"synth-ask"));
    assert!(lines.contains(&"synth-op"));
    assert!(lines.contains(&"minimal-ask"));
    assert!(lines.contains(&"minimal-op"));

    let ja = Fake::new(Os::Linux).with_env("ASK_REASON_LANG", "ja");
    let (code, out, _) = cli(&ja, &["sound", "list"], "");
    assert_eq!(code, 0);
    assert!(out.starts_with("crystal-ask  (既定)\n"), "{out}");
}

#[test]
fn sound_get_set_and_test_on_windows() {
    let p = Fake::new(Os::Windows);
    // Initial state: no settings.json, default effective sound
    let (code, out, err) = cli(&p, &["sound"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("(not found)"), "{out}");
    assert!(out.contains("crystal-ask (default)"), "{out}");

    // Test plays effective default
    let (code, out, err) = cli(&p, &["sound", "test"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("Played: crystal-ask"), "{out}");
    assert_eq!(p.calls(), vec!["play crystal-ask"]);

    // Set to a preset
    let (code, out, err) = cli(&p, &["sound", "set", "marimba-ask"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("Sound: marimba-ask"), "{out}");

    let (code, out, err) = cli(&p, &["sound", "get"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(!out.contains("(not found)"), "{out}");
    assert!(out.contains("Setting:       marimba-ask"), "{out}");
    assert!(
        out.contains("Effective:     marimba-ask (settings.json)"),
        "{out}"
    );

    // Test with explicit value overrides saved setting
    let (code, out, _) = cli(&p, &["sound", "test", "synth-op"], "");
    assert_eq!(code, 0);
    assert!(out.contains("Played: synth-op"), "{out}");
    assert_eq!(p.calls().last().unwrap(), "play synth-op");

    // Set to off
    let (code, _, _) = cli(&p, &["sound", "set", "off"], "");
    assert_eq!(code, 0);
    let calls_before = p.calls().len();
    let (code, out, _) = cli(&p, &["sound", "test"], "");
    assert_eq!(code, 0);
    assert!(out.contains("off"), "{out}");
    assert_eq!(p.calls().len(), calls_before, "off plays nothing");

    // Set back to default removes "sound" from settings.json
    let (code, out, _) = cli(&p, &["sound", "set", "default"], "");
    assert_eq!(code, 0);
    assert!(out.contains("Sound: default (crystal-ask)"), "{out}");
    let settings_file = p.dir.join("local").join("ask-reason").join("settings.json");
    let raw: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_file).unwrap()).unwrap();
    assert_eq!(raw["v"], 1);
    assert!(raw.get("sound").is_none());

    // Invalid value on set or test exits 2
    let (code, _, err) = cli(&p, &["sound", "set", "bogus"], "");
    assert_eq!(code, 2);
    assert!(err.contains("crystal-ask"), "{err}");
    let (code, _, _) = cli(&p, &["sound", "test", "bogus"], "");
    assert_eq!(code, 2);
}

#[test]
fn sound_env_overrides_settings_and_rule_overrides_env() {
    let p = Fake::new(Os::Windows).with_env("ASK_REASON_SOUND", "synth-ask");
    cli(&p, &["sound", "set", "minimal-ask"], "");
    let (code, out, _) = cli(&p, &["sound", "get"], "");
    assert_eq!(code, 0);
    assert!(out.contains("Setting:       minimal-ask"), "{out}");
    assert!(out.contains("ASK_REASON_SOUND=synth-ask"), "{out}");
    assert!(
        out.contains("Effective:     synth-ask (ASK_REASON_SOUND)"),
        "{out}"
    );

    // Without rule sound, Request carries ASK_REASON_SOUND
    let (code, _, _) = cli(&p, &["show", "--reason", "r"], "");
    assert_eq!(code, 0);
    assert_eq!(p.last().sound.as_deref(), Some("synth-ask"));

    // With rule sound, Request carries rule sound over ASK_REASON_SOUND
    p.rules_file(
        r#"{"rules": [{"name": "gh-auth-login", "match": {"program": "gh", "args": ["auth", "login"]}, "sound": "marimba-op"}]}"#,
    );
    let (code, _, _) = cli(
        &p,
        &["hook", "claude"],
        &claude("PreToolUse", "gh auth login", "Sign in"),
    );
    assert_eq!(code, 0);
    assert_eq!(p.last().sound.as_deref(), Some("marimba-op"));
}

#[test]
fn sound_get_set_test_report_unsupported_on_plain_linux() {
    let p = Fake::new(Os::Linux);
    for args in [
        vec!["sound"],
        vec!["sound", "get"],
        vec!["sound", "set", "off"],
        vec!["sound", "test"],
    ] {
        let (code, _, err) = cli(&p, &args, "");
        assert_eq!(code, 1, "{args:?}");
        assert!(err.contains("Windows and from WSL"), "{err}");
    }
}

#[test]
fn color_list_works_everywhere_in_en_and_ja() {
    let p = Fake::new(Os::Linux);
    let (code, out, err) = cli(&p, &["color", "list"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    for word in [
        "default",
        "amber",
        "blue",
        "teal",
        "purple",
        "slate",
        "test",
        "background",
        "header_bg",
        "surface",
        "border",
        "accent",
        "text",
        "secondary",
        "code_bg",
        "band_bg",
        "caution",
        "critical",
    ] {
        assert!(out.contains(word), "missing {word} in:\n{out}");
    }
    let ja = Fake::new(Os::Linux).with_env("ASK_REASON_LANG", "ja");
    let (code, out, _) = cli(&ja, &["color", "list"], "");
    assert_eq!(code, 0);
    assert!(
        out.contains("プリセット:") && out.contains("ロール (11 種):"),
        "{out}"
    );
}

#[test]
fn color_get_set_reset_and_preview_on_windows() {
    let p = Fake::new(Os::Windows);
    // Initial state: no settings.json, defaults shown
    let (code, out, err) = cli(&p, &["color"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("(not found)"), "{out}");
    assert!(out.contains("[normal] preset: default (amber)"), "{out}");
    assert!(out.contains("[test] preset: default (test)"), "{out}");

    // Filter by mode and theme
    let (code, out, err) = cli(
        &p,
        &["color", "get", "--mode", "normal", "--theme", "dark"],
        "",
    );
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("[normal]"), "{out}");
    assert!(!out.contains("[test]"), "{out}");
    assert!(out.contains("dark:") && !out.contains("light:"), "{out}");

    // Set sound first to verify coexistence
    assert_eq!(cli(&p, &["sound", "set", "marimba-ask"], "").0, 0);

    // Set normal preset and role override (case-insensitive hex normalized to lowercase)
    let (code, out, err) = cli(&p, &["color", "set", "normal", "preset", "teal"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("Color (normal) preset: teal"), "{out}");

    let (code, out, err) = cli(
        &p,
        &["color", "set", "normal", "dark", "header_bg", "#1A2B3C"],
        "",
    );
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(out.contains("header_bg = #1a2b3c"), "{out}");

    let (code, out, _) = cli(
        &p,
        &["color", "set", "test", "light", "accent", "#CC11DD"],
        "",
    );
    assert_eq!(code, 0);
    assert!(out.contains("accent = #cc11dd"), "{out}");

    // Verify settings.json contains both sound and normalized colors
    let settings_file = p.dir.join("local").join("ask-reason").join("settings.json");
    let raw: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_file).unwrap()).unwrap();
    assert_eq!(raw["v"], 1);
    assert_eq!(raw["sound"], "marimba-ask");
    assert_eq!(raw["colors"]["normal"]["preset"], "teal");
    assert_eq!(raw["colors"]["normal"]["dark"]["header_bg"], "#1a2b3c");
    assert_eq!(raw["colors"]["test"]["light"]["accent"], "#cc11dd");

    // color get marks custom overrides
    let (code, out, _) = cli(
        &p,
        &["color", "get", "--mode", "normal", "--theme", "dark"],
        "",
    );
    assert_eq!(code, 0);
    assert!(out.contains("header_bg   #1a2b3c  (custom)"), "{out}");

    // Restoring single role to default removes that override
    let (code, out, _) = cli(
        &p,
        &["color", "set", "normal", "dark", "header_bg", "default"],
        "",
    );
    assert_eq!(code, 0);
    assert!(out.contains("header_bg = default"), "{out}");

    // Resetting test leaves normal intact
    let (code, _, _) = cli(&p, &["color", "reset", "test"], "");
    assert_eq!(code, 0);
    let raw: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_file).unwrap()).unwrap();
    assert_eq!(raw["colors"]["normal"]["preset"], "teal");
    assert!(raw["colors"].get("test").is_none());

    // Resetting all removes "colors" while preserving "sound"
    let (code, _, _) = cli(&p, &["color", "reset"], "");
    assert_eq!(code, 0);
    let raw: Value =
        serde_json::from_str(&std::fs::read_to_string(&settings_file).unwrap()).unwrap();
    assert_eq!(raw["sound"], "marimba-ask");
    assert!(raw.get("colors").is_none());

    // Preview normal and test
    let (code, out, err) = cli(&p, &["color", "preview"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(!out.trim().is_empty());
    assert!(!p.last().test_window);
    assert_eq!(p.last().sound.as_deref(), Some("off"));

    let (code, out, err) = cli(&p, &["color", "preview", "--test"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(!out.trim().is_empty());
    assert!(p.last().test_window);
}

#[test]
fn test_window_env_and_flag_set_request_field() {
    let p = Fake::new(Os::Windows);
    assert_eq!(cli(&p, &["show", "--reason", "r"], "").0, 0);
    assert!(!p.last().test_window);

    assert_eq!(
        cli(&p, &["show", "--test-window", "--reason", "r"], "").0,
        0
    );
    assert!(p.last().test_window);

    let env_p = Fake::new(Os::Windows).with_env("ASK_REASON_TEST_WINDOW", "1");
    assert_eq!(cli(&env_p, &["show", "--reason", "r"], "").0, 0);
    assert!(env_p.last().test_window);

    let env_off = Fake::new(Os::Windows).with_env("ASK_REASON_TEST_WINDOW", "0");
    assert_eq!(cli(&env_off, &["show", "--reason", "r"], "").0, 0);
    assert!(!env_off.last().test_window);
}

#[test]
fn color_commands_report_unsupported_on_plain_linux() {
    let p = Fake::new(Os::Linux);
    for args in [
        vec!["color"],
        vec!["color", "get"],
        vec!["color", "set", "normal", "preset", "blue"],
        vec!["color", "reset"],
        vec!["color", "preview"],
    ] {
        let (code, _, err) = cli(&p, &args, "");
        assert_eq!(code, 1, "{args:?}");
        assert!(err.contains("Windows and from WSL"), "{err}");
    }
}

#[test]
fn settings_commands_on_windows_and_linux() {
    let p = Fake::new(Os::Windows);

    // `settings` opens the GUI
    let (code, _, err) = cli(&p, &["settings"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(p.calls().contains(&"open_settings en".to_owned()));

    // `settings get` reports defaults before settings.json exists
    let (code, out, err) = cli(&p, &["settings", "get"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    assert!(
        out.contains("Language:       auto (effective: en)"),
        "{out}"
    );
    assert!(out.contains("Win notify:     on (default)"), "{out}");

    // `settings set lang ja` persists and takes effect when ASK_REASON_LANG is unset
    let (code, _, err) = cli(&p, &["settings", "set", "lang", "ja"], "");
    assert_eq!((code, err.as_str()), (0, ""));
    let (code, out, _) = cli(&p, &["settings", "get"], "");
    assert_eq!(code, 0);
    assert!(out.contains("言語:"), "{out}");
    assert!(out.contains("実効: ja"), "{out}");

    // `show` picks up saved lang when ASK_REASON_LANG is unset
    assert_eq!(cli(&p, &["show", "--reason", "r"], "").0, 0);
    assert_eq!(p.last().lang, "ja");
    assert!(!p.last().lang_from_env);

    // `show --payload-env` from WSL without lang_from_env uses saved Windows lang
    let mut from_wsl = p.last();
    from_wsl.lang = "en".to_owned();
    from_wsl.lang_from_env = false;
    let p_wsl = Fake::new(Os::Windows).with_env(ENV_PAYLOAD, &from_wsl.to_json());
    // Copy settings.json into p_wsl
    let src_settings = p.dir.join("local").join("ask-reason").join("settings.json");
    let dst_settings = p_wsl
        .dir
        .join("local")
        .join("ask-reason")
        .join("settings.json");
    std::fs::create_dir_all(dst_settings.parent().unwrap()).unwrap();
    std::fs::copy(&src_settings, &dst_settings).unwrap();
    assert_eq!(cli(&p_wsl, &["show", "--payload-env"], "").0, 0);
    assert_eq!(p_wsl.last().lang, "ja");

    // When WSL explicitly set ASK_REASON_LANG, Windows settings.json does NOT override it
    from_wsl.lang_from_env = true;
    let p_wsl_env = Fake::new(Os::Windows).with_env(ENV_PAYLOAD, &from_wsl.to_json());
    let dst_settings2 = p_wsl_env
        .dir
        .join("local")
        .join("ask-reason")
        .join("settings.json");
    std::fs::create_dir_all(dst_settings2.parent().unwrap()).unwrap();
    std::fs::copy(&src_settings, &dst_settings2).unwrap();
    assert_eq!(cli(&p_wsl_env, &["show", "--payload-env"], "").0, 0);
    assert_eq!(p_wsl_env.last().lang, "en");

    // `settings set win-notify off` and `start-menu on/off`
    let (code, _, _) = cli(&p, &["settings", "set", "win-notify", "off"], "");
    assert_eq!(code, 0);
    let (code, out, _) = cli(&p, &["settings", "get"], "");
    assert_eq!(code, 0);
    assert!(out.contains("off (settings.json)"), "{out}");

    let (code, out, _) = cli(&p, &["settings", "set", "start-menu", "on"], "");
    assert_eq!(code, 0);
    assert!(out.contains("on ("), "{out}");
    assert!(p.calls().contains(&"start_menu Place".to_owned()));

    let (code, out, _) = cli(&p, &["settings", "set", "start-menu", "off"], "");
    assert_eq!(code, 0);
    assert!(out.contains("off ("), "{out}");
    assert!(p.calls().contains(&"start_menu Remove".to_owned()));

    // `color preview` sets win_notify = Some(false)
    let (code, _, _) = cli(&p, &["color", "preview"], "");
    assert_eq!(code, 0);
    assert_eq!(p.last().win_notify, Some(false));

    // Plain Linux without WSL reports unsupported
    let linux = Fake::new(Os::Linux);
    let (code, _, err) = cli(&linux, &["settings"], "");
    assert_eq!(code, 1);
    assert!(err.contains("Windows and from WSL"), "{err}");
    // `--help` works everywhere
    let (code, out, _) = cli(&linux, &["settings", "--help"], "");
    assert_eq!(code, 0);
    assert!(out.contains("ask-reason settings"), "{out}");
}

#[test]
fn playwright_cli_attach_waits_for_approval_and_requires_reason() {
    let example_rules = include_str!("../../../../examples/rules/playwright-cli.json");
    let ps_cmd = "powershell -NoProfile -ExecutionPolicy Bypass -File 'C:\\path\\playwright-cli.ps1' attach --extension=chrome";
    let ps_input = json!({
        "session_id": "s",
        "hook_event_name": "PreToolUse",
        "permission_mode": "default",
        "tool_name": "PowerShell",
        "tool_input": { "command": ps_cmd, "description": "Attach to the signed-in browser tab to inspect the layout" },
        "tool_use_id": "toolu_pw_1",
    })
    .to_string();

    // Without rules.json (default rules only), playwright-cli attach passes through
    let p_default = Fake::new(Os::Windows);
    let (code, out, err) = cli(&p_default, &["hook", "claude"], &ps_input);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    assert!(p_default.calls().is_empty(), "{:?}", p_default.calls());

    // With examples/rules/playwright-cli.json loaded, PowerShell wrapper invocation waits for Continue/Stop
    let mut p_ok = Fake::new(Os::Windows);
    p_ok.rules_file(example_rules);
    p_ok.asked = Asked::Continue;
    let (code, out, err) = cli(&p_ok, &["hook", "claude"], &ps_input);
    assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
    assert!(p_ok.calls().iter().any(|c| c.starts_with("ask ")));
    let req = p_ok.last();
    assert_eq!(req.rule.as_deref(), Some("playwright-cli-attach"));
    assert_eq!(req.kind, Kind::Approval);
    assert!(req.wait);
    assert_eq!(
        req.reason.as_deref(),
        Some("Attach to the signed-in browser tab to inspect the layout")
    );

    let mut p_stop = Fake::new(Os::Windows);
    p_stop.rules_file(example_rules);
    p_stop.asked = Asked::Stop;
    let (code, out, _) = cli(&p_stop, &["hook", "claude"], &ps_input);
    assert_eq!(code, 0);
    let why = denial("claude", &out).expect("denied on Stop");
    assert!(why.contains("pressed Stop"), "{why}");

    // Without a reason, the hook denies before opening any window
    let p_no_reason = Fake::new(Os::Linux);
    p_no_reason.rules_file(example_rules);
    let (code, out, _) = cli(
        &p_no_reason,
        &["hook", "codex"],
        &codex(
            "PreToolUse",
            "bash /path/to/playwright-cli.sh attach --extension=chrome",
        ),
    );
    assert_eq!(code, 0);
    let why = denial("codex", &out).expect("denied without reason");
    assert!(why.contains("ASK_REASON='"), "{why}");
    assert!(
        !p_no_reason
            .calls()
            .iter()
            .any(|c| c.starts_with("ask ") || c.starts_with("show "))
    );
    assert_eq!(p_no_reason.records()[0]["why"], "no-reason");

    // Reason given via ASK_REASON before npx is picked up for the resolved scoped package
    let p_npx = Fake::new(Os::Linux);
    p_npx.rules_file(example_rules);
    let (code, out, _) = cli(
        &p_npx,
        &["hook", "codex"],
        &codex(
            "PreToolUse",
            "ASK_REASON='Inspect the open docs tab' npx -y @playwright/cli@0.1.0 attach --extension=chrome",
        ),
    );
    assert_eq!((code, out.as_str()), (0, ""));
    let req = p_npx.last();
    assert_eq!(req.rule.as_deref(), Some("playwright-cli-attach"));
    assert_eq!(req.reason.as_deref(), Some("Inspect the open docs tab"));
    assert!(req.wait);

    // Non-extension playwright-cli commands pass through without opening a window
    let p_pass = Fake::new(Os::Linux);
    p_pass.rules_file(example_rules);
    for cmd in [
        "playwright-cli open https://example.com",
        "playwright-cli attach --cdp http://localhost:9222",
        "playwright-cli snapshot",
        "playwright-cli attach",
    ] {
        let (code, out, _) = cli(
            &p_pass,
            &["hook", "claude"],
            &claude("PreToolUse", cmd, "Inspect page"),
        );
        assert_eq!((code, out.as_str()), (0, ""), "{cmd}");
    }
    assert!(p_pass.calls().is_empty(), "{:?}", p_pass.calls());
}
