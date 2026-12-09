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

/// The permission modes in which the hook works: all of Claude Code's but `plan` (Codex sends `default` or
/// `bypassPermissions`).
const MODES: [&str; 5] = [
    "default",
    "acceptEdits",
    "auto",
    "dontAsk",
    "bypassPermissions",
];

/// A call of `agent`'s hook in `mode` (agy's calls carry none), with `reason` as the call's description (Claude Code),
/// written in the command (Codex), or as the call's summary (agy); an empty `reason` gives none.
fn call_of(agent: &str, mode: Option<&str>, event: &str, command: &str, reason: &str) -> String {
    let input = match agent {
        "claude" => claude(event, command, reason),
        "codex" if reason.is_empty() => codex(event, command),
        "codex" => codex(event, &format!("ASK_REASON='{reason}' {command}")),
        _ => agy(event, command, reason),
    };
    let mut v: Value = serde_json::from_str(&input).unwrap();
    if let Some(mode) = mode {
        v["permission_mode"] = json!(mode);
    }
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
        (Asked::Stop, Some("chose Stop"), Some("stopped")),
        (Asked::Timeout, Some("within 60 seconds"), Some("timeout")),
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
fn every_mode_but_plan_shows_waits_and_denies_alike() {
    let mut calls: Vec<(&str, Option<&str>)> = Vec::new();
    for agent in ["claude", "codex"] {
        calls.extend(MODES.map(|mode| (agent, Some(mode))));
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
            (Asked::Stop, Some("chose Stop")),
            (Asked::Timeout, Some("within 60 seconds")),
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

#[test]
fn the_plan_mode_other_commands_and_garbage_are_left_alone() {
    let p = Fake::new(Os::Linux);
    for agent in ["claude", "codex"] {
        for (command, reason) in [
            ("gh auth login", "Sign in"),
            ("gsudo whoami", "Check the rights"),
            ("az login", ""),
        ] {
            for event in ["PreToolUse", "PostToolUse"] {
                assert_eq!(
                    cli(
                        &p,
                        &["hook", agent],
                        &call_of(agent, Some("plan"), event, command, reason)
                    ),
                    (0, String::new(), String::new()),
                    "{agent} {event} {command}"
                );
            }
        }
    }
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
