//! The rules: which commands ask the person for something (administrator rights, a sign-in in the browser, …), what the
//! window says about it, and whether the hook waits for Continue. ask-reason has a default set ([`defaults`]); a JSON
//! file adds rules, replaces a default rule of the same name and turns default rules off by name (`disable`). The file
//! is read on each call and never written.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::request::{Both, Display, Kind};
use crate::shell::{Dialect, Invocation, file_name, program_name};
use crate::sound;

/// The variable that names the rules file.
pub const ENV_RULES: &str = "ASK_REASON_RULES";
/// The rules file's name in its directory.
pub const FILE: &str = "rules.json";

/// The shell a rule is limited to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Powershell,
}

/// Where ask-reason runs: a rule may be limited to one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Wsl,
    /// Linux that is not WSL (and other Unix systems).
    Linux,
}

impl Os {
    fn named(word: &str) -> Option<Os> {
        match word {
            "windows" => Some(Os::Windows),
            "wsl" => Some(Os::Wsl),
            "linux" => Some(Os::Linux),
            _ => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Os::Windows => "Windows",
            Os::Wsl => "WSL",
            Os::Linux => "Linux",
        }
    }
}

/// One way a command can match a rule: all of its fields must hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// The program's names, in lowercase: a name without `.exe` is compared with the program's file name without
    /// `.exe` (so `gh` matches `gh.exe`); a name with `.exe` only with that file name.
    pub program: Vec<String>,
    /// The words that must follow the program, in lowercase.
    pub args: Vec<String>,
    /// Words that must each be among the arguments, in lowercase (`-Verb:RunAs` counts as `-Verb` and `RunAs`).
    pub contains: Vec<String>,
    pub shell: Option<Shell>,
    pub platform: Option<Os>,
}

/// Where a rule comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Default,
    /// A rule of the file.
    File,
    /// A rule of the file that replaces the default rule of the same name.
    Replaced,
}

/// One rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub name: String,
    /// The ways to match, any of them.
    pub matches: Vec<Match>,
    /// What the person will be asked.
    pub ask: Both,
    /// Where that screen usually comes; `None`: what the kind says.
    pub where_: Option<Both>,
    pub kind: Kind,
    /// The hook waits for Continue or Stop (and `run` waits before it starts the command).
    pub wait: bool,
    /// The hook denies the command when it gives no reason.
    pub require_reason: bool,
    pub display: Display,
    /// Optional per-rule notification sound override.
    pub sound: Option<sound::Setting>,
    pub source: Source,
}

impl Rule {
    /// Where the screen usually comes: the rule's own words, else those of its kind.
    pub fn where_text(&self) -> Both {
        self.where_.clone().unwrap_or_else(|| where_of(self.kind))
    }
}

/// Where the screen of each kind usually comes.
pub fn where_of(kind: Kind) -> Both {
    let (en, ja) = match kind {
        Kind::Uac => (
            "In the middle of the screen; everything else darkens.",
            "画面の中央。ほかは暗くなります。",
        ),
        Kind::Login => (
            "In your web browser (a new tab or window).",
            "ブラウザ (新しいタブかウィンドウ)。",
        ),
        Kind::Approval => (
            "In the app that asks: its own window or notification.",
            "求めるアプリの画面 (そのウィンドウか通知)。",
        ),
        Kind::Device => (
            "On a device: a security key, a phone or an authenticator app.",
            "機器の上 (セキュリティキー・スマートフォン・認証アプリ)。",
        ),
        Kind::Other => ("", ""),
    };
    Both {
        en: en.to_owned(),
        ja: ja.to_owned(),
    }
}

/// What a rule without its own words asks, by kind.
pub fn ask_of(kind: Kind) -> Both {
    let (en, ja) = match kind {
        Kind::Uac => (
            "Administrator rights (UAC). The screen darkens and Windows asks for confirmation.",
            "管理者の権限 (UAC) を求めます。画面が暗くなり、確認の画面が出ます。",
        ),
        Kind::Login => (
            "A sign-in in your web browser.",
            "ブラウザでのサインインを求めます。",
        ),
        Kind::Approval => (
            "An approval in another app.",
            "ほかのアプリでの承認を求めます。",
        ),
        Kind::Device => (
            "An action on a device (a security key, a phone).",
            "機器での操作 (セキュリティキー・スマートフォン) を求めます。",
        ),
        Kind::Other => (
            "Something from you (an approval or an input).",
            "あなたの操作 (承認か入力) を求めます。",
        ),
    };
    Both {
        en: en.to_owned(),
        ja: ja.to_owned(),
    }
}

fn m(program: &[&str], args: &[&str]) -> Match {
    Match {
        program: program.iter().map(|s| s.to_lowercase()).collect(),
        args: args.iter().map(|s| s.to_lowercase()).collect(),
        contains: Vec::new(),
        shell: None,
        platform: None,
    }
}

fn both(en: &str, ja: &str) -> Both {
    Both {
        en: en.to_owned(),
        ja: ja.to_owned(),
    }
}

fn rule(name: &str, matches: Vec<Match>, ask: Both, kind: Kind, wait: bool) -> Rule {
    Rule {
        name: name.to_owned(),
        matches,
        ask,
        where_: None,
        kind,
        wait,
        require_reason: true,
        display: Display::Window,
        sound: None,
        source: Source::Default,
    }
}

/// The default rules: administrator rights on Windows (they wait for Continue) and sign-ins in the browser.
pub fn defaults() -> Vec<Rule> {
    let uac = ask_of(Kind::Uac);
    let on = |mut x: Match, os: Os| {
        x.platform = Some(os);
        x
    };
    let mut runas = rule(
        "runas",
        vec![m(&["runas"], &[])],
        both(
            "To run a program as another user: runas asks for that user's password.",
            "別のユーザーとしてプログラムを動かすことを求めます。runas がそのユーザーのパスワードを求めます。",
        ),
        Kind::Uac,
        true,
    );
    runas.where_ = Some(both(
        "In the terminal that runs the command.",
        "コマンドを動かしている端末。",
    ));
    let mut start = m(&["start-process", "start", "saps"], &[]);
    start.contains = vec!["runas".to_owned()];
    start.shell = Some(Shell::Powershell);
    vec![
        rule(
            "gsudo",
            vec![m(&["gsudo"], &[])],
            uac.clone(),
            Kind::Uac,
            true,
        ),
        rule(
            "windows-sudo",
            vec![
                on(m(&["sudo"], &[]), Os::Windows),
                on(m(&["sudo.exe"], &[]), Os::Wsl),
            ],
            uac.clone(),
            Kind::Uac,
            true,
        ),
        runas,
        rule("start-process-runas", vec![start], uac, Kind::Uac, true),
        rule(
            "gh-auth-login",
            vec![m(&["gh"], &["auth", "login"])],
            both(
                "A sign-in to GitHub: gh opens your web browser (or shows a one-time code) and asks you to approve it.",
                "GitHub へのサインインを求めます。gh がブラウザを開くか 1 回限りのコードを出し、承認を求めます。",
            ),
            Kind::Login,
            false,
        ),
        rule(
            "gh-auth-refresh",
            vec![m(&["gh"], &["auth", "refresh"])],
            both(
                "More permissions for the GitHub CLI: gh opens your web browser and asks you to approve them.",
                "GitHub CLI の権限の追加を求めます。gh がブラウザを開き、承認を求めます。",
            ),
            Kind::Login,
            false,
        ),
        rule(
            "az-login",
            vec![m(&["az"], &["login"])],
            both(
                "A sign-in to Azure: az opens your web browser and asks you to sign in.",
                "Azure へのサインインを求めます。az がブラウザを開き、サインインを求めます。",
            ),
            Kind::Login,
            false,
        ),
        rule(
            "gcloud-auth-login",
            vec![m(&["gcloud"], &["auth", "login"])],
            both(
                "A sign-in to Google Cloud: gcloud opens your web browser and asks you to allow access.",
                "Google Cloud へのサインインを求めます。gcloud がブラウザを開き、アクセスの許可を求めます。",
            ),
            Kind::Login,
            false,
        ),
        rule(
            "gcloud-adc-login",
            vec![m(&["gcloud"], &["auth", "application-default", "login"])],
            both(
                "Credentials for programs on Google Cloud (Application Default Credentials): gcloud opens your web browser and asks you to allow access.",
                "Google Cloud のプログラム用の認証情報 (ADC) を求めます。gcloud がブラウザを開き、アクセスの許可を求めます。",
            ),
            Kind::Login,
            false,
        ),
        rule(
            "aws-sso-login",
            vec![m(&["aws"], &["sso", "login"])],
            both(
                "A sign-in to AWS IAM Identity Center: aws opens your web browser and asks you to confirm a code.",
                "AWS IAM Identity Center へのサインインを求めます。aws がブラウザを開き、コードの確認を求めます。",
            ),
            Kind::Login,
            false,
        ),
    ]
}

/// The rules in effect, and what the file said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    pub rules: Vec<Rule>,
    /// The file read, when there is one.
    pub path: Option<PathBuf>,
    /// The file was found (and read).
    pub found: bool,
    /// Default rules turned off.
    pub disabled: Vec<String>,
    /// What is wrong in the file: the rules it gives, or all of it, are left out.
    pub errors: Vec<String>,
}

/// The rules file: `ASK_REASON_RULES`, else `%LOCALAPPDATA%\ask-reason\rules.json` (Windows) or
/// `${XDG_CONFIG_HOME:-~/.config}/ask-reason/rules.json`.
pub fn default_path(windows: bool, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty());
    if let Some(p) = set(ENV_RULES) {
        return Some(PathBuf::from(p));
    }
    if windows {
        return set("LOCALAPPDATA").map(|d| PathBuf::from(d).join("ask-reason").join(FILE));
    }
    let base = set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| set("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("ask-reason").join(FILE))
}

/// The default rules with the file at `path` (none when it does not exist).
pub fn load(path: Option<&Path>) -> Rules {
    let mut out = Rules {
        rules: defaults(),
        path: path.map(Path::to_path_buf),
        found: false,
        disabled: Vec::new(),
        errors: Vec::new(),
    };
    let Some(path) = path else {
        return out;
    };
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
        Err(e) => {
            out.errors.push(format!("cannot read the file: {e}"));
            return out;
        }
    };
    out.found = true;
    let file = parse_file(&text);
    out.errors = file.errors;
    for name in &file.disable {
        if out.rules.iter().any(|r| &r.name == name) {
            out.rules.retain(|r| &r.name != name);
            out.disabled.push(name.clone());
        } else {
            out.errors
                .push(format!("disable: no default rule is named {name:?}"));
        }
    }
    for mut r in file.rules {
        match out.rules.iter().position(|d| d.name == r.name) {
            Some(i) => {
                r.source = Source::Replaced;
                out.rules[i] = r;
            }
            None => {
                let default = defaults().iter().any(|d| d.name == r.name);
                r.source = if default {
                    Source::Replaced
                } else {
                    Source::File
                };
                out.rules.push(r);
            }
        }
    }
    out
}

/// What a rules file holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct File {
    pub rules: Vec<Rule>,
    pub disable: Vec<String>,
    pub errors: Vec<String>,
}

/// Reads a rules file's text. A text that is not a JSON object gives no rules at all; a rule with an error is left out,
/// and the others stay.
pub fn parse_file(text: &str) -> File {
    let mut out = File::default();
    let top: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            out.errors.push(format!("not JSON: {e}"));
            return out;
        }
    };
    let Some(top) = top.as_object() else {
        out.errors
            .push("the file must hold a JSON object with \"rules\" and \"disable\"".to_owned());
        return out;
    };
    for key in top.keys() {
        if key != "rules" && key != "disable" {
            out.errors.push(format!(
                "unknown key {key:?} (the keys are \"rules\" and \"disable\")"
            ));
        }
    }
    match top.get("disable") {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                match item.as_str() {
                    Some(s) if !s.is_empty() => out.disable.push(s.to_owned()),
                    _ => out
                        .errors
                        .push(format!("disable[{i}]: must be the name of a rule")),
                }
            }
        }
        Some(_) => out
            .errors
            .push("disable: must be a list of rule names".to_owned()),
    }
    match top.get("rules") {
        None => {}
        Some(Value::Array(items)) => {
            for (i, item) in items.iter().enumerate() {
                match parse_rule(item) {
                    Ok(r) => {
                        if out.rules.iter().any(|x| x.name == r.name) {
                            out.errors.push(format!(
                                "rules[{i}]: another rule of the file is named {:?}",
                                r.name
                            ));
                        } else {
                            out.rules.push(r);
                        }
                    }
                    Err(e) => out.errors.push(format!("rules[{i}]: {e}")),
                }
            }
        }
        Some(_) => out.errors.push("rules: must be a list".to_owned()),
    }
    out
}

fn parse_rule(v: &Value) -> Result<Rule, String> {
    let o = v.as_object().ok_or("must be an object")?;
    const KEYS: [&str; 9] = [
        "name",
        "match",
        "ask",
        "where",
        "kind",
        "wait",
        "require-reason",
        "display",
        "sound",
    ];
    for key in o.keys() {
        if !KEYS.contains(&key.as_str()) {
            return Err(format!(
                "unknown key {key:?} (the keys are {})",
                KEYS.join(", ")
            ));
        }
    }
    let name = match o.get("name").and_then(Value::as_str) {
        Some(n) if !n.is_empty() && !n.chars().any(char::is_whitespace) => n.to_owned(),
        _ => return Err("\"name\" must be a name without spaces".to_owned()),
    };
    let kind = match o.get("kind") {
        None => Kind::Other,
        Some(k) => k.as_str().and_then(Kind::named).ok_or(format!(
            "{name}: \"kind\" must be one of uac, login, approval, device, other"
        ))?,
    };
    let flag = |key: &str, default: bool| -> Result<bool, String> {
        match o.get(key) {
            None => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(format!("{name}: {key:?} must be true or false")),
        }
    };
    let wait = flag("wait", false)?;
    let require_reason = flag("require-reason", true)?;
    let display = match o.get("display").map(|d| d.as_str()) {
        None => Display::Window,
        Some(Some("window")) => Display::Window,
        Some(Some("toast")) => Display::Toast,
        Some(_) => return Err(format!("{name}: \"display\" must be window or toast")),
    };
    if wait && display == Display::Toast {
        return Err(format!(
            "{name}: a toast cannot wait (\"wait\": true needs \"display\": \"window\")"
        ));
    }
    let ask = match o.get("ask") {
        None => ask_of(kind),
        Some(a) => both_text(a).ok_or(format!(
            "{name}: \"ask\" must be a text or {{\"en\": …, \"ja\": …}}"
        ))?,
    };
    let where_ = match o.get("where") {
        None => None,
        Some(a) => Some(both_text(a).ok_or(format!(
            "{name}: \"where\" must be a text or {{\"en\": …, \"ja\": …}}"
        ))?),
    };
    let sound = match o.get("sound") {
        None => None,
        Some(Value::String(s)) => {
            Some(sound::Setting::parse(s).map_err(|e| format!("{name}: \"sound\": {e}"))?)
        }
        Some(_) => return Err(format!("{name}: \"sound\" must be a string")),
    };
    let matches = match o.get("match") {
        Some(Value::Object(x)) => vec![parse_match(x).map_err(|e| format!("{name}: {e}"))?],
        Some(Value::Array(xs)) if !xs.is_empty() => xs
            .iter()
            .map(|x| {
                x.as_object()
                    .ok_or_else(|| "each \"match\" must be an object".to_owned())
                    .and_then(parse_match)
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("{name}: {e}"))?,
        _ => {
            return Err(format!(
                "{name}: \"match\" must be an object or a list of objects"
            ));
        }
    };
    Ok(Rule {
        name,
        matches,
        ask,
        where_,
        kind,
        wait,
        require_reason,
        display,
        sound,
        source: Source::File,
    })
}

/// A text for both languages: a string, or `{"en": …, "ja": …}` (a missing one takes the other).
fn both_text(v: &Value) -> Option<Both> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(Both::same(s)),
        Value::Object(o) => {
            if o.keys().any(|k| k != "en" && k != "ja") {
                return None;
            }
            let en = o.get("en").and_then(Value::as_str).unwrap_or("");
            let ja = o.get("ja").and_then(Value::as_str).unwrap_or("");
            if en.trim().is_empty() && ja.trim().is_empty() {
                return None;
            }
            Some(Both {
                en: if en.trim().is_empty() { ja } else { en }.to_owned(),
                ja: if ja.trim().is_empty() { en } else { ja }.to_owned(),
            })
        }
        _ => None,
    }
}

/// A list of words: a string or a list of strings, in lowercase. `required`: at least one.
fn words(v: Option<&Value>, key: &str, required: bool) -> Result<Vec<String>, String> {
    let list = match v {
        None if !required => return Ok(Vec::new()),
        None => return Err(format!("\"{key}\" is needed")),
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(xs)) => xs
            .iter()
            .map(|x| x.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or(format!("\"{key}\" must be a word or a list of words"))?,
        Some(_) => return Err(format!("\"{key}\" must be a word or a list of words")),
    };
    if list.iter().any(|w| w.is_empty()) || (required && list.is_empty()) {
        return Err(format!("\"{key}\" must not be empty"));
    }
    Ok(list.into_iter().map(|w| w.to_lowercase()).collect())
}

fn parse_match(o: &Map<String, Value>) -> Result<Match, String> {
    const KEYS: [&str; 5] = ["program", "args", "contains", "shell", "platform"];
    for key in o.keys() {
        if !KEYS.contains(&key.as_str()) {
            return Err(format!(
                "unknown key {key:?} in \"match\" (the keys are {})",
                KEYS.join(", ")
            ));
        }
    }
    let program = words(o.get("program"), "program", true)?;
    if program
        .iter()
        .any(|p| p.contains(['/', '\\']) && !crate::shell::is_scoped_npm_package(p))
    {
        return Err("\"program\" is a file name, not a path".to_owned());
    }
    let shell = match o.get("shell").map(|s| s.as_str()) {
        None => None,
        Some(Some("bash")) => Some(Shell::Bash),
        Some(Some("powershell")) => Some(Shell::Powershell),
        Some(_) => return Err("\"shell\" must be bash or powershell".to_owned()),
    };
    let platform = match o.get("platform").map(|s| s.as_str()) {
        None => None,
        Some(Some(p)) => Some(Os::named(p).ok_or("\"platform\" must be windows, wsl or linux")?),
        Some(None) => return Err("\"platform\" must be windows, wsl or linux".to_owned()),
    };
    Ok(Match {
        program,
        args: words(o.get("args"), "args", false)?,
        contains: words(o.get("contains"), "contains", false)?,
        shell,
        platform,
    })
}

impl Match {
    /// Whether the invocation matches, on `os`.
    pub fn matches(&self, inv: &Invocation, os: Os) -> bool {
        if self.platform.is_some_and(|p| p != os) {
            return false;
        }
        match self.shell {
            Some(Shell::Bash) if inv.dialect != Dialect::Sh => return false,
            Some(Shell::Powershell) if inv.dialect != Dialect::Ps => return false,
            _ => {}
        }
        let name = program_name(&inv.program);
        let file = file_name(&inv.program);
        let program = self.program.iter().any(|p| {
            if p.ends_with(".exe") {
                *p == file
            } else {
                *p == name
            }
        });
        if !program {
            return false;
        }
        if !self.args_follow(inv) {
            return false;
        }
        self.contains.iter().all(|want| {
            inv.args.iter().filter(|w| w.literal).any(|w| {
                let v = w.value.to_lowercase();
                v == *want || v.split([':', '=']).any(|part| part == want)
            })
        })
    }

    /// Whether the rule's `args` follow the program: the words that are not options, from the first of them, or from a
    /// later one when every word before it may be the value of an option (`aws --profile dev sso login`,
    /// `gcloud --project x auth login`).
    fn args_follow(&self, inv: &Invocation) -> bool {
        if self.args.is_empty() {
            return true;
        }
        // the words that are not options, and whether each comes right after an option (it may be the option's value)
        let mut words: Vec<(Option<String>, bool)> = Vec::new();
        let mut after_option = false;
        for w in &inv.args {
            let v = w.value.to_lowercase();
            if w.literal && v.len() > 1 && v.starts_with('-') {
                after_option = !v.contains('=');
                continue;
            }
            words.push((w.literal.then_some(v), after_option));
            after_option = false;
        }
        let fits = |start: usize| {
            self.args.iter().enumerate().all(|(k, want)| {
                words
                    .get(start + k)
                    .is_some_and(|(v, _)| v.as_deref() == Some(want))
            })
        };
        (0..words.len().max(1))
            .take_while(|&s| s == 0 || words[s - 1].1)
            .any(fits)
    }

    /// The match as a short text: `gh auth login`, `Start-Process/start/saps … runas (PowerShell)`.
    pub fn summary(&self) -> String {
        let mut s = self.program.join("/");
        for a in &self.args {
            s.push(' ');
            s.push_str(a);
        }
        if !self.contains.is_empty() {
            s.push_str(" … ");
            s.push_str(&self.contains.join(" "));
        }
        let mut cond = Vec::new();
        if let Some(sh) = self.shell {
            cond.push(match sh {
                Shell::Bash => "bash",
                Shell::Powershell => "PowerShell",
            });
        }
        if let Some(os) = self.platform {
            cond.push(os.label());
        }
        if !cond.is_empty() {
            s.push_str(&format!(" ({})", cond.join(", ")));
        }
        s
    }
}

/// A rule that matched one of the invocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit<'a> {
    pub rule: &'a Rule,
    /// The index of the invocation.
    pub at: usize,
}

/// Every pair of an invocation and a rule that it matches, in the order of the invocations, then of the rules: an
/// invocation that matches several rules (a rule of the file over a default one) gives a hit for each, so that the
/// most careful of them decides ([`primary`], [`needs_reason`]).
pub fn find<'a>(rules: &'a [Rule], invocations: &[Invocation], os: Os) -> Vec<Hit<'a>> {
    invocations
        .iter()
        .enumerate()
        .flat_map(|(at, inv)| {
            rules
                .iter()
                .filter(move |r| r.matches.iter().any(|m| m.matches(inv, os)))
                .map(move |rule| Hit { rule, at })
        })
        .collect()
}

/// The first hit whose rule needs a reason: one rule that needs it is enough.
pub fn needs_reason<'a, 'b>(hits: &'b [Hit<'a>]) -> Option<&'b Hit<'a>> {
    hits.iter().find(|h| h.rule.require_reason)
}

/// The hit that decides the window: the first that waits, else the first window, else the first.
pub fn primary<'a, 'b>(hits: &'b [Hit<'a>]) -> Option<&'b Hit<'a>> {
    hits.iter()
        .find(|h| h.rule.wait)
        .or_else(|| hits.iter().find(|h| h.rule.display == Display::Window))
        .or_else(|| hits.first())
}

/// The rule named `name`.
pub fn named<'a>(rules: &'a [Rule], name: &str) -> Option<&'a Rule> {
    rules.iter().find(|r| r.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::invocations;

    fn hit(src: &str, d: Dialect, os: Os) -> Option<String> {
        let rules = defaults();
        let invs = invocations(d, src).unwrap();
        let hits = find(&rules, &invs, os);
        primary(&hits).map(|h| h.rule.name.clone())
    }

    #[test]
    fn the_default_rules_match_what_they_name() {
        for (src, d, os, want) in [
            ("gsudo net stop spooler", Dialect::Ps, Os::Windows, "gsudo"),
            ("gsudo.exe whoami", Dialect::Sh, Os::Wsl, "gsudo"),
            (
                "sudo winget upgrade --all",
                Dialect::Ps,
                Os::Windows,
                "windows-sudo",
            ),
            ("sudo.exe net stop x", Dialect::Sh, Os::Wsl, "windows-sudo"),
            ("runas /user:admin cmd", Dialect::Ps, Os::Windows, "runas"),
            (
                "Start-Process pwsh -Verb RunAs",
                Dialect::Ps,
                Os::Windows,
                "start-process-runas",
            ),
            (
                "start notepad -verb:runas",
                Dialect::Ps,
                Os::Windows,
                "start-process-runas",
            ),
            (
                "powershell.exe -Command \"Start-Process x -Verb RunAs\"",
                Dialect::Sh,
                Os::Wsl,
                "start-process-runas",
            ),
            (
                "gh auth login --web",
                Dialect::Sh,
                Os::Linux,
                "gh-auth-login",
            ),
            (
                "GH.EXE Auth Login",
                Dialect::Ps,
                Os::Windows,
                "gh-auth-login",
            ),
            (
                "gh auth refresh -s repo",
                Dialect::Sh,
                Os::Wsl,
                "gh-auth-refresh",
            ),
            (
                "az login --use-device-code",
                Dialect::Sh,
                Os::Linux,
                "az-login",
            ),
            (
                "gcloud auth login",
                Dialect::Sh,
                Os::Linux,
                "gcloud-auth-login",
            ),
            (
                "gcloud auth application-default login",
                Dialect::Sh,
                Os::Linux,
                "gcloud-adc-login",
            ),
            (
                "aws sso login --profile p",
                Dialect::Sh,
                Os::Linux,
                "aws-sso-login",
            ),
            (
                "cd x && ASK_REASON='y' timeout 60 gh auth login",
                Dialect::Sh,
                Os::Linux,
                "gh-auth-login",
            ),
        ] {
            assert_eq!(hit(src, d, os).as_deref(), Some(want), "{src}");
        }
    }

    #[test]
    fn what_the_default_rules_leave_alone() {
        for (src, d, os) in [
            ("sudo apt update", Dialect::Sh, Os::Wsl),
            ("sudo apt update", Dialect::Sh, Os::Linux),
            ("sudo.exe x", Dialect::Sh, Os::Linux),
            ("gh auth status", Dialect::Sh, Os::Linux),
            ("gh pr create", Dialect::Sh, Os::Linux),
            ("echo 'gh auth login'", Dialect::Sh, Os::Linux),
            ("start notepad", Dialect::Ps, Os::Windows),
            ("Start-Process notepad", Dialect::Ps, Os::Windows),
            ("start x -Verb RunAs", Dialect::Sh, Os::Windows),
            ("$GH auth login", Dialect::Sh, Os::Linux),
            ("# gsudo x", Dialect::Ps, Os::Windows),
        ] {
            assert_eq!(hit(src, d, os), None, "{src}");
        }
    }

    #[test]
    fn options_before_the_words_of_a_rule() {
        for (src, want) in [
            ("aws --profile dev sso login", Some("aws-sso-login")),
            ("aws --profile=dev sso login", Some("aws-sso-login")),
            ("gcloud --project x auth login", Some("gcloud-auth-login")),
            ("gh --repo o/r auth login", Some("gh-auth-login")),
            ("gh pr create --title auth login", None),
            ("az account login", None),
        ] {
            assert_eq!(hit(src, Dialect::Sh, Os::Linux).as_deref(), want, "{src}");
        }
    }

    #[test]
    fn a_waiting_rule_of_the_file_wins_over_a_default_rule() {
        let file = parse_file(
            r#"{"rules": [
                {"name": "gh-anything", "match": {"program": "gh"}, "wait": true, "require-reason": false},
                {"name": "quiet-gsudo", "match": {"program": "gsudo"}, "wait": true, "require-reason": false}
            ]}"#,
        );
        assert!(file.errors.is_empty(), "{:?}", file.errors);
        let mut rules = defaults();
        rules.retain(|r| r.name != "gsudo");
        rules.extend(file.rules);
        let invs = invocations(Dialect::Sh, "gh auth login").unwrap();
        let hits = find(&rules, &invs, Os::Linux);
        assert_eq!(hits.len(), 2, "both rules");
        assert_eq!(
            primary(&hits).unwrap().rule.name,
            "gh-anything",
            "the one that waits"
        );
        assert_eq!(
            needs_reason(&hits).unwrap().rule.name,
            "gh-auth-login",
            "one rule that needs a reason is enough"
        );
        let invs = invocations(Dialect::Ps, "gsudo whoami").unwrap();
        assert!(needs_reason(&find(&rules, &invs, Os::Windows)).is_none());
    }

    #[test]
    fn a_waiting_rule_decides_the_window() {
        assert_eq!(
            hit("gh auth login && gsudo x", Dialect::Ps, Os::Windows).as_deref(),
            Some("gsudo")
        );
        assert_eq!(
            hit("sudo gh auth login", Dialect::Ps, Os::Windows).as_deref(),
            Some("windows-sudo"),
            "the wrapper is seen too"
        );
    }

    fn temp_file(name: &str, text: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ask-reason-rules-{name}-{}",
            crate::log::random_u64()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(FILE);
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn a_file_adds_replaces_and_turns_off_rules() {
        let p = temp_file(
            "merge",
            r#"{
              "rules": [
                {"name": "terraform-apply", "match": {"program": "terraform", "args": ["apply"]},
                 "ask": {"en": "Changes to the cloud", "ja": "クラウドの変更"}, "kind": "approval", "wait": true},
                {"name": "gh-auth-login", "match": [{"program": ["gh", "gh.exe"], "args": "auth"}],
                 "ask": "Anything of gh auth", "display": "toast", "require-reason": false}
              ],
              "disable": ["az-login"]
            }"#,
        );
        let r = load(Some(&p));
        assert!(r.found);
        assert_eq!(r.errors, Vec::<String>::new());
        assert_eq!(r.disabled, vec!["az-login".to_owned()]);
        assert!(named(&r.rules, "az-login").is_none());
        let tf = named(&r.rules, "terraform-apply").unwrap();
        assert_eq!(tf.source, Source::File);
        assert_eq!(tf.kind, Kind::Approval);
        assert!(tf.wait && tf.require_reason);
        assert_eq!(tf.ask.ja, "クラウドの変更");
        let gh = named(&r.rules, "gh-auth-login").unwrap();
        assert_eq!(gh.source, Source::Replaced);
        assert_eq!(gh.display, Display::Toast);
        assert!(!gh.require_reason);
        assert_eq!(gh.ask.en, "Anything of gh auth");
        assert_eq!(gh.ask.ja, "Anything of gh auth");
        let invs = invocations(Dialect::Sh, "terraform apply -auto-approve").unwrap();
        assert_eq!(
            find(&r.rules, &invs, Os::Linux)[0].rule.name,
            "terraform-apply"
        );
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }

    #[test]
    fn errors_leave_out_what_they_touch() {
        let p = temp_file(
            "errors",
            r#"{
              "rules": [
                {"name": "ok", "match": {"program": "x"}},
                {"name": "bad kind", "match": {"program": "y"}},
                {"name": "k", "match": {"program": "y"}, "kind": "admin"},
                {"name": "t", "match": {"program": "y"}, "wait": true, "display": "toast"},
                {"name": "p", "match": {"program": "/usr/bin/y"}},
                {"name": "u", "match": {"program": "y", "argz": ["a"]}},
                {"name": "ok", "match": {"program": "z"}}
              ],
              "disable": ["no-such-rule"],
              "extra": 1
            }"#,
        );
        let r = load(Some(&p));
        assert!(named(&r.rules, "ok").is_some());
        assert_eq!(
            r.rules
                .iter()
                .filter(|x| x.source != Source::Default)
                .count(),
            1
        );
        assert_eq!(r.errors.len(), 8, "{:#?}", r.errors);
        assert!(r.errors.iter().any(|e| e.contains("\"extra\"")));
        assert!(r.errors.iter().any(|e| e.contains("no-such-rule")));
        assert!(r.errors.iter().any(|e| e.contains("cannot wait")));
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        let broken = temp_file("broken", "{ not json");
        let r = load(Some(&broken));
        assert_eq!(r.rules, defaults(), "the default rules stay");
        assert!(r.errors[0].starts_with("not JSON"), "{:?}", r.errors);
        std::fs::remove_dir_all(broken.parent().unwrap()).unwrap();
    }

    #[test]
    fn no_file_is_no_error() {
        let r = load(Some(Path::new("/nonexistent/ask-reason/rules.json")));
        assert!(!r.found);
        assert!(r.errors.is_empty());
        assert_eq!(r.rules, defaults());
        assert_eq!(load(None).rules, defaults());
    }

    #[test]
    fn where_the_file_is() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                pairs
                    .iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| v.to_string())
            }
        };
        assert_eq!(
            default_path(
                false,
                &env(&[("ASK_REASON_RULES", "/x.json"), ("HOME", "/h")])
            ),
            Some(PathBuf::from("/x.json"))
        );
        assert_eq!(
            default_path(false, &env(&[("XDG_CONFIG_HOME", "/c"), ("HOME", "/h")])),
            Some(PathBuf::from("/c/ask-reason/rules.json"))
        );
        assert_eq!(
            default_path(false, &env(&[("HOME", "/h")])),
            Some(PathBuf::from("/h/.config/ask-reason/rules.json"))
        );
        assert_eq!(
            default_path(true, &env(&[("LOCALAPPDATA", "C:\\L")])),
            Some(PathBuf::from("C:\\L").join("ask-reason").join("rules.json"))
        );
        assert_eq!(default_path(false, &env(&[])), None);
    }

    #[test]
    fn summaries() {
        let d = defaults();
        let s = |n: &str| {
            named(&d, n)
                .unwrap()
                .matches
                .iter()
                .map(Match::summary)
                .collect::<Vec<_>>()
                .join(" | ")
        };
        assert_eq!(s("gh-auth-login"), "gh auth login");
        assert_eq!(s("windows-sudo"), "sudo (Windows) | sudo.exe (WSL)");
        assert_eq!(
            s("start-process-runas"),
            "start-process/start/saps … runas (PowerShell)"
        );
    }

    #[test]
    fn rule_sound_field_is_parsed_and_validated() {
        let p = temp_file(
            "sound",
            r#"{
              "rules": [
                {"name": "r-preset", "match": {"program": "x"}, "sound": "marimba-ask"},
                {"name": "r-off", "match": {"program": "y"}, "sound": "off"},
                {"name": "r-default", "match": {"program": "z"}, "sound": "default"},
                {"name": "r-wav", "match": {"program": "w"}, "sound": "C:\\sounds\\alert.wav"},
                {"name": "r-bad-val", "match": {"program": "a"}, "sound": "no-such-preset"},
                {"name": "r-bad-type", "match": {"program": "b"}, "sound": 123}
              ]
            }"#,
        );
        let r = load(Some(&p));
        assert_eq!(
            named(&r.rules, "r-preset").unwrap().sound,
            Some(sound::Setting::Sound(sound::Sound::Preset(
                sound::Preset::MarimbaAsk
            )))
        );
        assert_eq!(
            named(&r.rules, "r-off").unwrap().sound,
            Some(sound::Setting::Sound(sound::Sound::Off))
        );
        assert_eq!(
            named(&r.rules, "r-default").unwrap().sound,
            Some(sound::Setting::Default)
        );
        assert_eq!(
            named(&r.rules, "r-wav").unwrap().sound,
            Some(sound::Setting::Sound(sound::Sound::File(
                r"C:\sounds\alert.wav".to_owned()
            )))
        );
        assert!(named(&r.rules, "r-bad-val").is_none());
        assert!(named(&r.rules, "r-bad-type").is_none());
        assert_eq!(r.errors.len(), 2, "{:?}", r.errors);
        assert!(r.errors[0].contains("r-bad-val") && r.errors[0].contains("\"sound\""));
        assert!(r.errors[1].contains("r-bad-type") && r.errors[1].contains("must be a string"));
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }

    #[test]
    fn playwright_cli_example_rule_matches_and_ignores_other_commands() {
        assert!(
            named(&defaults(), "playwright-cli-attach").is_none(),
            "playwright-cli-attach is an example rule, not a default rule"
        );

        let text = include_str!("../../../examples/rules/playwright-cli.json");
        let parsed = parse_file(text);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);

        let p = temp_file("example-playwright", text);
        let loaded = load(Some(&p));
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        assert!(loaded.found);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);

        let rule = named(&loaded.rules, "playwright-cli-attach").unwrap();
        assert_eq!(rule.source, Source::File);
        assert_eq!(rule.kind, Kind::Approval);
        assert!(rule.wait);
        assert!(rule.require_reason);
        assert_eq!(rule.display, Display::Window);
        assert!(rule.where_text().en.contains("Playwright Extension"));
        assert!(rule.where_text().ja.contains("Playwright Extension"));

        let hit_in = |src: &str, d: Dialect, os: Os| -> Option<String> {
            let invs = invocations(d, src).unwrap();
            let hits = find(&loaded.rules, &invs, os);
            primary(&hits).map(|h| h.rule.name.clone())
        };

        for (src, d, os) in [
            (
                "playwright-cli attach --extension=chrome --session=demo",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "playwright-cli attach --extension=chrome --session=demo",
                Dialect::Ps,
                Os::Windows,
            ),
            (
                "playwright-cli -s=demo attach --extension",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "playwright-cli -s demo attach --extension=msedge",
                Dialect::Sh,
                Os::Wsl,
            ),
            (
                "playwright-cli.cmd attach --extension=chrome",
                Dialect::Ps,
                Os::Windows,
            ),
            (
                "/path/to/playwright-cli.sh attach --extension=chrome",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "bash /path/to/playwright-cli.sh attach --extension=chrome",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "& 'C:\\path\\playwright-cli.ps1' attach --extension=chrome",
                Dialect::Ps,
                Os::Windows,
            ),
            (
                "powershell -NoProfile -ExecutionPolicy Bypass -File 'C:\\path\\playwright-cli.ps1' attach --extension=chrome",
                Dialect::Ps,
                Os::Windows,
            ),
            (
                "powershell.exe -NoProfile -ExecutionPolicy Bypass -File 'C:\\path\\playwright-cli.ps1' attach --extension=chrome",
                Dialect::Sh,
                Os::Wsl,
            ),
            (
                "powershell -NoProfile -File:C:\\path\\playwright-cli.ps1 attach --extension=chrome",
                Dialect::Ps,
                Os::Windows,
            ),
            (
                "pwsh -NoProfile -File /path/playwright-cli.ps1 attach --extension=chrome",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "pwsh /path/playwright-cli.ps1 attach --extension",
                Dialect::Ps,
                Os::Windows,
            ),
            (
                "mise exec node@24.0.0 npm:@playwright/cli@1.0.0 -- playwright-cli attach --extension=chrome",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "npx -y @playwright/cli attach --extension=chrome",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "npx --yes @playwright/cli@0.1.0 attach --extension=msedge",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "npx -y playwright-cli@1.0.0 attach --extension",
                Dialect::Ps,
                Os::Windows,
            ),
        ] {
            assert_eq!(
                hit_in(src, d, os).as_deref(),
                Some("playwright-cli-attach"),
                "{src}"
            );
        }

        for (src, d, os) in [
            (
                "playwright-cli open https://example.com",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "playwright-cli attach --cdp http://localhost:9222",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "playwright-cli attach --endpoint ws://localhost:9222",
                Dialect::Ps,
                Os::Windows,
            ),
            ("playwright-cli snapshot", Dialect::Sh, Os::Linux),
            ("playwright-cli attach", Dialect::Sh, Os::Linux),
            (
                "bash -s /path/to/playwright-cli.sh attach --extension=chrome",
                Dialect::Sh,
                Os::Linux,
            ),
            (
                "npx -y @playwright/cli open https://example.com",
                Dialect::Sh,
                Os::Linux,
            ),
        ] {
            assert_eq!(hit_in(src, d, os), None, "{src}");
        }

        // Scoped npm package names are allowed in rules.json match.program, while file paths stay rejected
        let f = parse_file(
            r#"{"rules": [
                {"name": "scoped-ok", "match": {"program": "@example/tool", "args": ["auth"]}},
                {"name": "path-err", "match": {"program": "/usr/local/bin/tool"}}
            ]}"#,
        );
        assert!(named(&f.rules, "scoped-ok").is_some());
        assert!(named(&f.rules, "path-err").is_none());
        assert_eq!(f.errors.len(), 1, "{:?}", f.errors);
    }

    #[test]
    fn disable_defaults_example_turns_off_default_rules() {
        let text = include_str!("../../../examples/rules/disable-defaults.json");
        let parsed = parse_file(text);
        assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
        assert!(!parsed.disable.is_empty());

        let p = temp_file("example-disable-defaults", text);
        let loaded = load(Some(&p));
        std::fs::remove_dir_all(p.parent().unwrap()).unwrap();
        assert!(loaded.found);
        assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
        assert_eq!(loaded.disabled, parsed.disable);
        for name in &parsed.disable {
            assert!(named(&loaded.rules, name).is_none(), "{name}");
        }
        // Disabled default rules no longer match, while other default rules remain active
        let invs_refresh = invocations(Dialect::Sh, "gh auth refresh").unwrap();
        assert!(find(&loaded.rules, &invs_refresh, Os::Linux).is_empty());
        let invs_az = invocations(Dialect::Sh, "az login").unwrap();
        assert!(find(&loaded.rules, &invs_az, Os::Linux).is_empty());
        let invs_gh = invocations(Dialect::Sh, "gh auth login").unwrap();
        assert_eq!(
            find(&loaded.rules, &invs_gh, Os::Linux)[0].rule.name,
            "gh-auth-login"
        );
    }
}
