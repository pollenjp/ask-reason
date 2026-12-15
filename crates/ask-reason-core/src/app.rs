//! The command line of ask-reason, the same on every system: `run`, `show`, `close`, `hook`, `rules`, `log` and
//! `--skill`. What depends on the system (opening a window and waiting for its answer, finding processes, starting a
//! command) goes through [`Platform`]: `ask-reason.exe` on Windows, the Linux executable on WSL (which opens windows
//! through `ask-reason.exe`) and on Linux without WSL (which opens none and only keeps the log).

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::color::{self, ColorMode, ColorPreset, ColorRole, ColorTheme, Rgb};
use crate::hook::{self, Event, HookAgent};
use crate::lang::{self, Lang};
use crate::log::{self, Answer, End, Ended, Start, Started};
use crate::messages::{self, PREFIX};
use crate::request::{
    self, Agent, Both, Caller, Display, Kind, Place, ReasonSource, Request, Trigger,
};
use crate::rules::{self, Os, Rule, Rules};
use crate::settings::{
    self, LangSetting, StartMenuAct, StartMenuState, StartMenuStatus, WinNotifySource,
};
use crate::shell::{self, Invocation, program_name};
use crate::sound::{self, Preset, Setting, Sound, SoundSource};
use crate::{logview, mask, place, reason, retry, text, time};

/// The guide for agents (`ask-reason --skill`).
pub const SKILL: &str = include_str!("../../../skill/SKILL.md");
/// The version of ask-reason.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The variable that carries a request to `ask-reason.exe show --payload-env` (from WSL).
pub const ENV_PAYLOAD: &str = "ASK_REASON_PAYLOAD";
/// Exit code: the person chose Stop, or nobody answered in time.
pub const EXIT_STOP: i32 = 3;
/// Exit code: the command (or `ask-reason.exe` from WSL) was not found.
pub const EXIT_NOT_FOUND: i32 = 127;
/// Exit code: a wrong argument, or errors in the rules file (`rules`).
pub const EXIT_USAGE: i32 = 2;
/// How old an open-window note of the hook may get before it is dropped (seconds).
const OPEN_MAX_AGE: i64 = 24 * 3600;

/// A process: its id, when it started (a number of the system, to tell a reused id; 0: not known) and its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub started: u64,
    pub name: String,
}

/// Why no window opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoWindow {
    /// Linux without WSL: no windows at all.
    Unsupported,
    /// WSL: `ask-reason.exe` was not found.
    ExeMissing,
    /// The window could not start.
    Failed(String),
}

impl NoWindow {
    pub fn why(&self, lang: Lang) -> String {
        match self {
            NoWindow::Unsupported => messages::unsupported(lang).to_owned(),
            NoWindow::ExeMissing => messages::exe_missing(lang).to_owned(),
            NoWindow::Failed(e) => e.clone(),
        }
    }

    /// The word recorded in the log.
    fn tag(&self) -> &'static str {
        match self {
            NoWindow::Unsupported => "unsupported",
            NoWindow::ExeMissing => "exe-missing",
            NoWindow::Failed(_) => "failed",
        }
    }
}

/// The window (or toast) that does not wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Window,
    Toast,
    No(NoWindow),
}

/// The answer of a window that waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Continue,
    Stop,
    Timeout,
    No(NoWindow),
}

/// How a command that `run` started ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ran {
    Exit(i32),
    NotFound,
    Failed(String),
}

/// What depends on the system.
pub trait Platform {
    fn os(&self) -> Os;
    /// The WSL distribution.
    fn distro(&self) -> Option<String> {
        None
    }
    fn env(&self, key: &str) -> Option<String>;
    fn cwd(&self) -> Option<PathBuf>;
    /// UNIX seconds now.
    fn epoch(&self) -> i64;
    /// This process.
    fn this(&self) -> Option<Proc>;
    /// The parent process.
    fn parent(&self) -> Option<Proc>;
    /// The nearest ancestor whose name (lowercase, without `.exe`) is one of `names`; when none is, and `fallback`,
    /// the nearest one that is not a shell or a wrapper.
    fn ancestor(&self, names: &[&str], fallback: bool) -> Option<Proc>;
    /// Opens a window (or a toast) that does not wait and returns once it is up. `watch`: its end closes the window.
    fn show(&self, req: &Request, watch: Option<&Proc>) -> Shown;
    /// Opens a window that waits and returns its answer. After Continue the window stays, without its buttons, until
    /// it is closed.
    fn ask(&self, req: &Request, watch: Option<&Proc>) -> Asked;
    /// Closes the window of `id` (nothing when there is none).
    fn close(&self, id: &str);
    /// Runs a command with this process's standard streams, and returns how it ended.
    fn run(&self, argv: &[String]) -> Ran;
    /// Plays `sound` synchronously (for `ask-reason sound test`).
    fn play_sound(&self, sound: &Sound) -> Result<(), String>;
    /// On WSL: delegates `ask-reason sound <args>` to `ask-reason.exe` on Windows so settings and playback use the
    /// Windows side. Returns `None` when handled locally.
    fn sound_remote(
        &self,
        _args: &[String],
        _out: &mut dyn Write,
        _err: &mut dyn Write,
    ) -> Option<i32> {
        None
    }
    /// On WSL: delegates `ask-reason color <args>` to `ask-reason.exe` on Windows so settings and preview use the
    /// Windows side. Returns `None` when handled locally.
    fn color_remote(
        &self,
        _args: &[String],
        _out: &mut dyn Write,
        _err: &mut dyn Write,
    ) -> Option<i32> {
        None
    }
    /// On WSL: delegates `ask-reason settings <args>` to `ask-reason.exe` on Windows. Returns `None` when handled
    /// locally.
    fn settings_remote(
        &self,
        _args: &[String],
        _out: &mut dyn Write,
        _err: &mut dyn Write,
    ) -> Option<i32> {
        None
    }
    /// Opens the settings window (Windows only).
    fn open_settings(&self, lang: Lang) -> Result<(), String> {
        Err(messages::settings_unsupported(lang).to_owned())
    }
    /// Inspects, creates, or removes the Start menu shortcut (Windows only).
    fn start_menu(&self, _act: StartMenuAct) -> Result<StartMenuStatus, String> {
        Err("Start menu shortcuts are available on Windows only".to_owned())
    }
}

fn saved_lang(p: &dyn Platform) -> Option<Lang> {
    if p.os() != Os::Windows {
        return None;
    }
    sound::settings_path(true, &|k| p.env(k))
        .and_then(|path| settings::load_general(&path).settings.lang)
}

fn resolve_lang(p: &dyn Platform) -> Lang {
    if let Some(v) = p.env(lang::ENV_LANG).filter(|v| !v.is_empty()) {
        return Lang::from_code(&v);
    }
    saved_lang(p).unwrap_or(Lang::En)
}

/// Runs the command line `args` (without the program's name). Returns the exit code.
pub fn main(
    args: &[String],
    p: &dyn Platform,
    stdin: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let lang = resolve_lang(p);
    let rest = args.get(1..).unwrap_or(&[]);
    match args.first().map(String::as_str) {
        None => {
            let _ = err.write_all(messages::usage(lang).as_bytes());
            EXIT_USAGE
        }
        Some("-h" | "--help" | "help") => {
            let _ = out.write_all(messages::usage(lang).as_bytes());
            0
        }
        Some("-V" | "--version" | "version") => {
            let _ = writeln!(out, "ask-reason {VERSION}");
            0
        }
        Some("--skill") => {
            let _ = out.write_all(SKILL.as_bytes());
            0
        }
        Some("run") => run(rest, p, lang, out, err),
        Some("show") => show(rest, p, lang, out, err),
        Some("close") => close(rest, p, lang, err),
        Some("hook") => hook_cmd(rest, p, lang, stdin, out, err),
        Some("rules") => rules_cmd(rest, p, lang, out, err),
        Some("log") => logview::run(rest, state_dir(p).as_deref(), p.epoch(), lang, out, err),
        Some("sound") => sound_cmd(rest, p, lang, out, err),
        Some("color") => color_cmd(rest, p, lang, out, err),
        Some("settings") => settings_cmd(rest, p, lang, out, err),
        Some(other) => {
            let _ = writeln!(err, "{PREFIX}unknown command: {other}");
            let _ = err.write_all(messages::usage(lang).as_bytes());
            EXIT_USAGE
        }
    }
}

/// The state directory (the log and the notes of open windows).
pub fn state_dir(p: &dyn Platform) -> Option<PathBuf> {
    log::state_dir(p.os() == Os::Windows, &|k| p.env(k))
}

fn load_rules(p: &dyn Platform) -> Rules {
    rules::load(rules::default_path(p.os() == Os::Windows, &|k| p.env(k)).as_deref())
}

fn append(p: &dyn Platform, line: &str) {
    if let Some(dir) = state_dir(p) {
        log::append(&dir, line);
    }
}

/// The note of an open window, kept as `open/<id>.json` for the call `id`: for the hook after the command, for `close`
/// and for a retry of a command that the person continued.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Note {
    /// The window's id: the call's own, or that of the call whose window a retry took over.
    id: String,
    /// When that call started.
    epoch: i64,
    /// A toast, or no window: nothing to close.
    nothing_to_close: bool,
    /// The person chose Continue in the window of the hook.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    continued: Option<Continued>,
    /// The call is a retry that took over the window: when it started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retry: Option<i64>,
}

/// What a retry of a continued command has to match.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Continued {
    /// When the person chose Continue.
    epoch: i64,
    agent: String,
    session: String,
    /// [`retry::digest`] of the command.
    command: String,
}

impl Note {
    fn new(id: &str, epoch: i64, nothing_to_close: bool) -> Note {
        Note {
            id: id.to_owned(),
            epoch,
            nothing_to_close,
            continued: None,
            retry: None,
        }
    }
}

/// Keeps `note` for the call `id` (and drops the notes older than [`OPEN_MAX_AGE`]).
fn remember(p: &dyn Platform, id: &str, note: &Note) {
    let Some(dir) = state_dir(p).map(|d| d.join("open")) else {
        return;
    };
    if log::ensure_dir(&dir).is_err() {
        return;
    }
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let now = std::time::SystemTime::now();
        for e in entries.flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age.as_secs() as i64 > OPEN_MAX_AGE);
            if old {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    if let Ok(text) = serde_json::to_string(note) {
        let _ = std::fs::write(dir.join(format!("{id}.json")), text);
    }
}

/// The note of the call `id`, taken away.
fn recall(p: &dyn Platform, id: &str) -> Option<Note> {
    if !request::valid_id(id) {
        return None;
    }
    let path = state_dir(p)?.join("open").join(format!("{id}.json"));
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    serde_json::from_str(&text).ok()
}

/// Writes the end of the call `id` whose note is `note`: of the call whose window it was, and of the retry that took
/// it over.
fn note_ended(p: &dyn Platform, id: &str, note: &Note) {
    let now = time::at(p.epoch());
    append(
        p,
        &log::line(&End::of(&note.id, &now, note.epoch, Ended::Closed, None)),
    );
    if let Some(started) = note.retry {
        append(
            p,
            &log::line(&End::of(id, &now, started, Ended::Closed, None)),
        );
    }
}

/// When `call` runs again, with only `OPREASON_` variables set in front, a command that the person continued in the
/// same session less than [`retry::SECONDS`] ago and whose call has not ended: takes that window over for `call`
/// (`epoch`: its start) and returns the id of the first call. A window serves one retry.
fn take_over(p: &dyn Platform, call: &hook::Call, epoch: i64) -> Option<String> {
    let session = call.session.as_deref()?;
    let behind = retry::behind_prefix(call.dialect, &call.command)?;
    let digest = retry::digest(behind);
    let dir = state_dir(p)?.join("open");
    let mut found: Option<(i64, PathBuf, Note)> = None;
    for e in std::fs::read_dir(&dir).ok()?.flatten() {
        let path = e.path();
        let Some(note) = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Note>(&t).ok())
        else {
            continue;
        };
        let Some(c) = &note.continued else {
            continue;
        };
        let fits = c.agent == call.agent.name()
            && c.session == session
            && c.command == digest
            && (0..=retry::SECONDS).contains(&(epoch - c.epoch));
        if fits && found.as_ref().is_none_or(|(at, _, _)| c.epoch > *at) {
            found = Some((c.epoch, path, note));
        }
    }
    let (_, path, first) = found?;
    // another hook may take it at the same time: only the one that removes the note has it
    std::fs::remove_file(&path).ok()?;
    let id = first.id.clone();
    let note = Note {
        continued: None,
        retry: Some(epoch),
        ..first
    };
    remember(p, &hook::window_id(call), &note);
    Some(id)
}

/// The place: the directory (shown with `~`), its repository and branch, the WSL distribution.
fn place_of(p: &dyn Platform, dir: Option<&str>) -> Place {
    let dir = dir
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
        .or_else(|| p.cwd());
    let info = dir.as_deref().map(place::detect).unwrap_or_default();
    let home = p.env(if p.os() == Os::Windows {
        "USERPROFILE"
    } else {
        "HOME"
    });
    Place {
        cwd: dir
            .map(|d| place::tilde(&d.display().to_string(), home.as_deref()))
            .unwrap_or_default(),
        repo: info.repo,
        branch: info.branch,
        distro: p.distro(),
    }
}

/// Who calls `run` or `show`: an agent among the parent processes, else a person.
fn caller_of(
    p: &dyn Platform,
    agent: Option<Agent>,
    pid: Option<u32>,
    session: Option<String>,
) -> Caller {
    let found = p.ancestor(&["claude", "codex", "agy", "antigravity"], false);
    let by_name = found.as_ref().map(|f| program_name(&f.name));
    let agent = agent.unwrap_or(match by_name.as_deref() {
        Some("claude") => Agent::Claude,
        Some("codex") => Agent::Codex,
        Some("agy" | "antigravity") => Agent::Agy,
        _ if p.env("CLAUDECODE").as_deref() == Some("1") => Agent::Claude,
        _ => Agent::Person,
    });
    let pid = pid
        .or(found.map(|f| f.pid))
        .or_else(|| p.parent().map(|x| x.pid));
    let session = session.or_else(|| {
        (agent == Agent::Claude)
            .then(|| p.env("CLAUDE_CODE_SESSION_ID"))
            .flatten()
    });
    Caller {
        agent,
        pid,
        session,
        terminal: p.env("HC_TERMINAL_ID").filter(|t| !t.is_empty()),
    }
}

/// What the window says about the asking and how it behaves: from the rule, with what the options say instead.
struct Asking {
    rule: Option<String>,
    kind: Kind,
    ask: Both,
    where_: Both,
    wait: bool,
    display: Display,
    sound: Option<Setting>,
}

fn asking(rule: Option<&Rule>, o: &Opts) -> Asking {
    let kind = o.kind.or(rule.map(|r| r.kind)).unwrap_or_default();
    Asking {
        rule: rule.map(|r| r.name.clone()),
        kind,
        ask: match (&o.ask, rule) {
            (Some(a), _) => Both::same(a),
            (None, Some(r)) => r.ask.clone(),
            (None, None) => rules::ask_of(kind),
        },
        where_: match (o.kind, rule) {
            (None, Some(r)) => r.where_text(),
            _ => rules::where_of(kind),
        },
        wait: o.wait || rule.is_some_and(|r| r.wait),
        display: if o.toast {
            Display::Toast
        } else {
            rule.map_or(Display::Window, |r| r.display)
        },
        sound: rule.and_then(|r| r.sound.clone()),
    }
}

/// A request from its parts.
#[allow(clippy::too_many_arguments)]
fn request_of(
    p: &dyn Platform,
    id: String,
    trigger: Trigger,
    epoch: i64,
    a: Asking,
    timeout: u64,
    reason: (Option<String>, Option<ReasonSource>),
    caller: Caller,
    place: Place,
    command: &str,
    test_window: bool,
) -> Request {
    let shown = text::command_lines(command);
    let sound = a.sound.map(|s| s.as_str().to_owned()).or_else(|| {
        p.env(sound::ENV_SOUND)
            .filter(|v| !v.is_empty() && Setting::parse(v).is_ok())
    });
    let test_window =
        test_window || color::is_test_window_env(p.env(color::ENV_TEST_WINDOW).as_deref());
    let lang_from_env = lang::env_explicit(&|k| p.env(k));
    Request {
        v: request::VERSION,
        id,
        trigger,
        lang: resolve_lang(p).code().to_owned(),
        time: time::at(epoch).hms,
        epoch,
        kind: a.kind,
        display: a.display,
        wait: a.wait,
        timeout,
        expire: request::EXPIRE_SECONDS,
        rule: a.rule,
        ask: a.ask,
        where_: a.where_,
        reason: reason.0,
        reason_source: reason.1,
        caller,
        place,
        command: text::clip(&shown, text::COMMAND_MAX, "…"),
        command_chars: text::chars(&shown),
        sound,
        test_window,
        lang_from_env,
        win_notify: None,
    }
}

/// The options of `run` and `show`.
#[derive(Debug, Default)]
struct Opts {
    reason: Option<String>,
    ask: Option<String>,
    kind: Option<Kind>,
    rule: Option<String>,
    command: Option<String>,
    wait: bool,
    timeout: Option<u64>,
    toast: bool,
    id: Option<String>,
    agent: Option<Agent>,
    pid: Option<u32>,
    session: Option<String>,
    cwd: Option<String>,
    payload_env: bool,
    test_window: bool,
    /// `run`: the command.
    rest: Vec<String>,
}

/// Reads the options in `args`. `run`: the first word that is not an option (or the words after `--`) starts the
/// command; `show` takes its own options too.
fn parse_opts(args: &[String], run: bool) -> Result<Opts, String> {
    let mut o = Opts::default();
    let mut k = 0;
    while k < args.len() {
        let a = &args[k];
        if a == "--" {
            if !run {
                return Err("show takes no command after --; use --command".to_owned());
            }
            o.rest = args[k + 1..].to_vec();
            break;
        }
        if !a.starts_with("--") {
            if run {
                o.rest = args[k..].to_vec();
                break;
            }
            return Err(format!("unexpected argument: {a}"));
        }
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) => (n, Some(v.to_owned())),
            None => (a.as_str(), None),
        };
        let mut value = || -> Result<String, String> {
            if let Some(v) = &inline {
                return Ok(v.clone());
            }
            k += 1;
            args.get(k)
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        let show_only = matches!(
            name,
            "--command"
                | "--id"
                | "--agent"
                | "--pid"
                | "--session"
                | "--cwd"
                | "--payload-env"
                | "--test-window"
        );
        if run && show_only {
            return Err(format!("{name} is an option of show"));
        }
        match name {
            "--reason" => o.reason = Some(value()?),
            "--ask" => o.ask = Some(value()?).filter(|s| !s.trim().is_empty()),
            "--kind" => {
                let v = value()?;
                o.kind = Some(Kind::named(&v).ok_or(format!(
                    "--kind must be uac, login, approval, device or other, not {v}"
                ))?);
            }
            "--rule" => o.rule = Some(value()?),
            "--command" => o.command = Some(value()?),
            "--wait" if inline.is_none() => o.wait = true,
            "--timeout" => {
                let v = value()?;
                o.timeout = Some(
                    v.parse::<u64>()
                        .ok()
                        .filter(|s| (1..=3600).contains(s))
                        .ok_or(format!("--timeout must be 1 to 3600 seconds, not {v}"))?,
                );
            }
            "--toast" if inline.is_none() => o.toast = true,
            "--id" => {
                let v = value()?;
                if !request::valid_id(&v) {
                    return Err(format!(
                        "--id must be 1 to 64 of A-Z a-z 0-9 . _ - (not starting with .), not {v}"
                    ));
                }
                o.id = Some(v);
            }
            "--agent" => {
                let v = value()?;
                o.agent = Some(Agent::named(&v).ok_or(format!(
                    "--agent must be claude, codex, agy or person, not {v}"
                ))?);
            }
            "--pid" => {
                let v = value()?;
                o.pid = Some(
                    v.parse::<u32>()
                        .ok()
                        .filter(|p| *p > 0)
                        .ok_or(format!("--pid must be a process id, not {v}"))?,
                );
            }
            "--session" => o.session = Some(value()?).filter(|s| !s.is_empty()),
            "--cwd" => o.cwd = Some(value()?),
            "--payload-env" if inline.is_none() => o.payload_env = true,
            "--test-window" if inline.is_none() => o.test_window = true,
            _ => return Err(format!("unknown option: {a}")),
        }
        k += 1;
    }
    if o.wait && o.toast {
        return Err("a toast cannot wait: --wait and --toast do not go together".to_owned());
    }
    Ok(o)
}

fn usage_error(lang: Lang, err: &mut dyn Write, e: &str) -> i32 {
    let _ = writeln!(err, "{PREFIX}{e}");
    let _ = err.write_all(messages::usage(lang).as_bytes());
    EXIT_USAGE
}

/// The rule named by `--rule`, when it is in effect.
fn rule_named<'a>(rules: &'a Rules, name: &Option<String>) -> Result<Option<&'a Rule>, String> {
    match name {
        None => Ok(None),
        Some(n) => rules::named(&rules.rules, n)
            .map(Some)
            .ok_or_else(|| format!("no rule is named {n} (see ask-reason rules)")),
    }
}

fn answer_word(a: &Asked) -> &'static str {
    match a {
        Asked::Continue => "continue",
        Asked::Stop => "stop",
        Asked::Timeout => "timeout",
        Asked::No(_) => "no-window",
    }
}

/// Writes the records of a window that waited, from its answer.
fn record_asked(p: &dyn Platform, req: &Request, command: &str, asked: &Asked) {
    let lang = req.lang();
    match asked {
        Asked::No(nw) => {
            let why = format!("{}: {}", nw.tag(), nw.why(lang));
            append(
                p,
                &log::line(&Start::of(req, command, Started::NoWindow, Some(&why))),
            );
        }
        other => {
            append(
                p,
                &log::line(&Start::of(req, command, Started::Shown, None)),
            );
            let now = time::at(p.epoch());
            let line = match other {
                Asked::Continue => log::line(&Answer::continued(&req.id, &now, req.epoch)),
                Asked::Stop => log::line(&End::of(&req.id, &now, req.epoch, Ended::Stopped, None)),
                _ => log::line(&End::of(&req.id, &now, req.epoch, Ended::Timeout, None)),
            };
            append(p, &line);
        }
    }
}

/// Writes the `start` record of a window that does not wait.
fn record_shown(p: &dyn Platform, req: &Request, command: &str, shown: &Shown) {
    let lang = req.lang();
    let line = match shown {
        Shown::Window => log::line(&Start::of(req, command, Started::Shown, None)),
        Shown::Toast => log::line(&Start::of(req, command, Started::Toast, None)),
        Shown::No(nw) => {
            let why = format!("{}: {}", nw.tag(), nw.why(lang));
            log::line(&Start::of(req, command, Started::NoWindow, Some(&why)))
        }
    };
    append(p, &line);
}

fn show(
    args: &[String],
    p: &dyn Platform,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let o = match parse_opts(args, false) {
        Ok(o) => o,
        Err(e) => return usage_error(lang, err, &e),
    };
    if o.payload_env {
        // from WSL: the request as the Linux side built it, which also keeps the log
        let Some(mut req) = p.env(ENV_PAYLOAD).and_then(|t| Request::from_json(&t)) else {
            let _ = writeln!(err, "{PREFIX}{ENV_PAYLOAD} holds no request");
            return EXIT_USAGE;
        };
        if o.test_window || color::is_test_window_env(p.env(color::ENV_TEST_WINDOW).as_deref()) {
            req.test_window = true;
        }
        if !req.lang_from_env
            && !lang::env_explicit(&|k| p.env(k))
            && let Some(saved) = saved_lang(p)
        {
            req.lang = saved.code().to_owned();
        }
        return show_request(&req, None, p, out, err, false);
    }
    let rules = load_rules(p);
    let rule = match rule_named(&rules, &o.rule) {
        Ok(r) => r,
        Err(e) => return usage_error(lang, err, &e),
    };
    let a = asking(rule, &o);
    if a.wait && a.display == Display::Toast {
        return usage_error(
            lang,
            err,
            "a toast cannot wait (the rule shows a toast; leave out --wait or --rule)",
        );
    }
    let epoch = p.epoch();
    let id =
        o.id.clone()
            .unwrap_or_else(|| log::new_id(&time::at(epoch)));
    let command = mask::mask_line(o.command.as_deref().unwrap_or(""));
    let req = request_of(
        p,
        id,
        Trigger::Show,
        epoch,
        a,
        o.timeout.unwrap_or(request::WAIT_SECONDS),
        reason::given(o.reason.as_deref(), p.env(reason::ENV_REASON).as_deref()),
        caller_of(p, o.agent, o.pid, o.session.clone()),
        place_of(p, o.cwd.as_deref()),
        &command,
        o.test_window,
    );
    // by default the nearest caller that is not a shell: a shell may be gone right after `show` returns (Git Bash runs a
    // Windows program from a stub process that ends with it)
    let watch = match o.pid {
        Some(pid) => Some(Proc {
            pid,
            started: 0,
            name: String::new(),
        }),
        None => p.ancestor(&[], true).or_else(|| p.parent()),
    };
    show_request(&req, watch.as_ref(), p, out, err, true)
}

/// Shows `req` and prints its id (and the answer of a window that waits). `record`: write the records and the note of
/// the open window (not for a request from WSL, whose Linux side keeps them).
fn show_request(
    req: &Request,
    watch: Option<&Proc>,
    p: &dyn Platform,
    out: &mut dyn Write,
    err: &mut dyn Write,
    record: bool,
) -> i32 {
    let lang = req.lang();
    if req.wait {
        let asked = p.ask(req, watch);
        if record {
            record_asked(p, req, &req.command, &asked);
            if asked == Asked::Continue {
                remember(p, &req.id, &Note::new(&req.id, req.epoch, false));
            }
        }
        let _ = writeln!(out, "{}", req.id);
        let _ = writeln!(out, "{}", answer_word(&asked));
        return match asked {
            Asked::Continue => 0,
            Asked::Stop | Asked::Timeout => EXIT_STOP,
            Asked::No(nw) => {
                let _ = writeln!(err, "{PREFIX}{}", nw.why(lang));
                match nw {
                    NoWindow::ExeMissing => EXIT_NOT_FOUND,
                    NoWindow::Unsupported => EXIT_STOP,
                    NoWindow::Failed(_) => 1,
                }
            }
        };
    }
    let shown = p.show(req, watch);
    if record {
        record_shown(p, req, &req.command, &shown);
        remember(
            p,
            &req.id,
            &Note::new(&req.id, req.epoch, shown != Shown::Window),
        );
    }
    let _ = writeln!(out, "{}", req.id);
    match shown {
        Shown::Window | Shown::Toast => 0,
        Shown::No(nw) => {
            let _ = writeln!(err, "{PREFIX}{}", nw.why(lang));
            match nw {
                NoWindow::ExeMissing => EXIT_NOT_FOUND,
                NoWindow::Unsupported => 0,
                NoWindow::Failed(_) => 1,
            }
        }
    }
}

fn close(args: &[String], p: &dyn Platform, lang: Lang, err: &mut dyn Write) -> i32 {
    let id = match args {
        [flag, id] if flag == "--id" => id.clone(),
        [arg] if arg.starts_with("--id=") => arg["--id=".len()..].to_owned(),
        _ => return usage_error(lang, err, "close takes --id <id>"),
    };
    if !request::valid_id(&id) {
        return usage_error(lang, err, &format!("not an id: {id}"));
    }
    p.close(&id);
    if let Some(note) = recall(p, &id) {
        if note.id != id && !note.nothing_to_close {
            p.close(&note.id);
        }
        note_ended(p, &id, &note);
    }
    0
}

fn run(
    args: &[String],
    p: &dyn Platform,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let _ = out;
    let o = match parse_opts(args, true) {
        Ok(o) => o,
        Err(e) => return usage_error(lang, err, &e),
    };
    if o.rest.is_empty() {
        return usage_error(lang, err, "run needs a command");
    }
    let argv = o.rest.clone();
    let rules = load_rules(p);
    let named = match rule_named(&rules, &o.rule) {
        Ok(r) => r,
        Err(e) => return usage_error(lang, err, &e),
    };
    let invs = shell::argv_invocations(&argv);
    let hits = rules::find(&rules.rules, &invs, p.os());
    let rule = named.or_else(|| rules::primary(&hits).map(|h| h.rule));
    let a = asking(rule, &o);
    if a.wait && a.display == Display::Toast {
        return usage_error(
            lang,
            err,
            "a toast cannot wait (the rule shows a toast; leave out --wait or --rule)",
        );
    }
    let mut shown_words = vec![argv[0].clone()];
    shown_words.extend(mask::mask_args(Some(&argv[0]), &argv[1..]));
    let command = text::join_args(&shown_words);
    let epoch = p.epoch();
    let this = p.this();
    let req = request_of(
        p,
        log::new_id(&time::at(epoch)),
        Trigger::Run,
        epoch,
        a,
        o.timeout.unwrap_or(request::WAIT_SECONDS),
        reason::given(o.reason.as_deref(), p.env(reason::ENV_REASON).as_deref()),
        caller_of(p, None, None, None),
        place_of(p, None),
        &command,
        false,
    );
    let to_close = if req.wait {
        let asked = p.ask(&req, this.as_ref());
        record_asked(p, &req, &command, &asked);
        match asked {
            Asked::Continue => true,
            Asked::Stop | Asked::Timeout => {
                let _ = writeln!(
                    err,
                    "{PREFIX}{}",
                    match (asked == Asked::Stop, lang) {
                        (true, Lang::En) => "stopped in the window; the command did not run",
                        (true, Lang::Ja) =>
                            "ウィンドウで「やめる」が選ばれたので、コマンドを動かしませんでした",
                        (false, Lang::En) => "no answer in time; the command did not run",
                        (false, Lang::Ja) =>
                            "時間内に答えが無かったので、コマンドを動かしませんでした",
                    }
                );
                return EXIT_STOP;
            }
            Asked::No(nw) => {
                let _ = writeln!(err, "{PREFIX}{}", nw.why(lang));
                return match nw {
                    NoWindow::ExeMissing => EXIT_NOT_FOUND,
                    NoWindow::Unsupported => EXIT_STOP,
                    NoWindow::Failed(_) => 1,
                };
            }
        }
    } else {
        let shown = p.show(&req, this.as_ref());
        record_shown(p, &req, &command, &shown);
        shown == Shown::Window
    };
    let ran = p.run(&argv);
    if to_close {
        p.close(&req.id);
    }
    let exit = match &ran {
        Ran::Exit(c) => *c,
        Ran::NotFound => EXIT_NOT_FOUND,
        Ran::Failed(_) => 126,
    };
    let now = time::at(p.epoch());
    append(
        p,
        &log::line(&End::of(
            &req.id,
            &now,
            req.epoch,
            Ended::Closed,
            Some(exit),
        )),
    );
    match ran {
        Ran::Exit(_) => {}
        Ran::NotFound => {
            let _ = writeln!(err, "{PREFIX}command not found: {}", argv[0]);
        }
        Ran::Failed(e) => {
            let _ = writeln!(err, "{PREFIX}cannot run {}: {e}", argv[0]);
        }
    }
    exit
}

fn hook_cmd(
    args: &[String],
    p: &dyn Platform,
    lang: Lang,
    stdin: &mut dyn Read,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let agent = match args {
        [word] => HookAgent::named(word),
        _ => None,
    };
    let Some(agent) = agent else {
        // never 2: an agent reads exit code 2 as "block the call"
        let _ = err.write_all(messages::hook_usage(lang).as_bytes());
        return 1;
    };
    let mut input = String::new();
    let mut limited = stdin.take(hook::INPUT_MAX + 1);
    if limited.read_to_string(&mut input).is_err() || input.len() as u64 > hook::INPUT_MAX {
        input.clear();
    }
    let answer = match hook::parse(agent, &input, p.os() == Os::Windows) {
        None => hook::pass(agent),
        Some(call) => match call.event {
            Event::Post => {
                after(p, &call);
                hook::pass(agent)
            }
            Event::Pre => before(p, lang, &call, err),
        },
    };
    if let Some(a) = answer {
        let _ = writeln!(out, "{a}");
        let _ = out.flush();
    }
    0
}

/// The words of an invocation as the hook's messages show it: the program and up to two words after it.
fn seen(inv: &Invocation) -> String {
    let mut words = vec![program_name(&inv.program)];
    words.extend(
        inv.args
            .iter()
            .take(2)
            .take_while(|w| w.literal && !w.value.is_empty())
            .map(|w| crate::invisible::line(&w.value)),
    );
    words.join(" ")
}

/// The request of a call of the hook, for `rule`.
fn hook_request(
    p: &dyn Platform,
    call: &hook::Call,
    rule: &Rule,
    reason: (Option<String>, Option<ReasonSource>),
    agent_proc: Option<&Proc>,
    command: &str,
) -> Request {
    let a = Asking {
        rule: Some(rule.name.clone()),
        kind: rule.kind,
        ask: rule.ask.clone(),
        where_: rule.where_text(),
        wait: rule.wait,
        display: rule.display,
        sound: rule.sound.clone(),
    };
    let caller = Caller {
        agent: call.agent.agent(),
        pid: agent_proc.map(|a| a.pid),
        session: call.session.clone(),
        terminal: p.env("HC_TERMINAL_ID").filter(|t| !t.is_empty()),
    };
    request_of(
        p,
        hook::window_id(call),
        Trigger::Hook,
        p.epoch(),
        a,
        request::WAIT_SECONDS,
        reason,
        caller,
        place_of(p, call.cwd.as_deref()),
        command,
        false,
    )
}

/// A command that the lexer cannot follow (an unbalanced quote or bracket, or a form it does not know): denied when
/// one of its words names the program of a rule that waits (the hook cannot tell whether it runs it), else let through.
fn unreadable(p: &dyn Platform, lang: Lang, call: &hook::Call, rules: &[Rule]) -> Option<String> {
    let os = p.os();
    let words = call
        .command
        .split(|c: char| c.is_whitespace() || ";|&(){}<>'\"`$=,".contains(c))
        .filter(|w| !w.is_empty());
    for w in words {
        let name = program_name(w);
        let file = shell::file_name(w);
        let named = |r: &&Rule| {
            r.wait
                && r.matches.iter().any(|m| {
                    m.platform.is_none_or(|x| x == os)
                        && m.program.iter().any(|x| {
                            if x.ends_with(".exe") {
                                *x == file
                            } else {
                                *x == name
                            }
                        })
                })
        };
        if let Some(rule) = rules.iter().find(named) {
            let command = mask::mask_line(&call.command);
            let req = hook_request(p, call, rule, (None, None), None, &command);
            append(
                p,
                &log::line(&Start::of(
                    &req,
                    &command,
                    Started::Denied,
                    Some("unreadable"),
                )),
            );
            return Some(hook::deny(
                call.agent,
                &messages::unreadable(lang, &rule.name, &name),
            ));
        }
    }
    hook::pass(call.agent)
}

/// The hook before a command.
fn before(p: &dyn Platform, lang: Lang, call: &hook::Call, err: &mut dyn Write) -> Option<String> {
    let agent = call.agent;
    if call.command.trim().is_empty() {
        return hook::pass(agent);
    }
    let rules = load_rules(p);
    if !rules.errors.is_empty() {
        let _ = writeln!(err, "{}", messages::rules_errors(lang, rules.errors.len()));
    }
    let Some(invs) = shell::invocations(call.dialect, &call.command) else {
        return unreadable(p, lang, call, &rules.rules);
    };
    let hits = rules::find(&rules.rules, &invs, p.os());
    let Some(hit) = rules::primary(&hits) else {
        return hook::pass(agent);
    };
    let rule = hit.rule;
    let reason = match reason::from_command(call.dialect, &call.command, &invs, hit.at) {
        Some(r) => (Some(r), Some(ReasonSource::Command)),
        None => match call
            .description
            .as_ref()
            .and_then(|(d, s)| text::reason(d).map(|r| (r, *s)))
        {
            Some((r, s)) => (Some(r), Some(s)),
            None => (None, None),
        },
    };
    let missing = reason.0.is_none();
    let epoch = p.epoch();
    let agent_proc = p.ancestor(agent.agent().process_names(), true);
    let command = mask::mask_line(&call.command);
    let req = hook_request(p, call, rule, reason, agent_proc.as_ref(), &command);
    if let Some(first) = take_over(p, call, epoch) {
        append(
            p,
            &log::line(&Start::of(&req, &command, Started::Retry, Some(&first))),
        );
        return hook::pass(agent);
    }
    // one rule that needs a reason is enough (the window shows the rule that waits)
    if let Some(needing) = rules::needs_reason(&hits).filter(|_| missing) {
        append(
            p,
            &log::line(&Start::of(
                &req,
                &command,
                Started::Denied,
                Some("no-reason"),
            )),
        );
        let ask = text::normalize(needing.rule.ask.get(lang));
        return Some(hook::deny(
            agent,
            &messages::no_reason(
                lang,
                call.dialect,
                &needing.rule.name,
                &ask,
                &seen(&invs[needing.at]),
            ),
        ));
    }
    if req.wait {
        let asked = p.ask(&req, agent_proc.as_ref());
        record_asked(p, &req, &command, &asked);
        return match asked {
            Asked::Continue => {
                let continued = call.session.clone().map(|session| Continued {
                    epoch: p.epoch(),
                    agent: agent.name().to_owned(),
                    session,
                    command: retry::digest(&call.command),
                });
                let note = Note {
                    continued,
                    ..Note::new(&req.id, epoch, false)
                };
                remember(p, &req.id, &note);
                hook::pass(agent)
            }
            Asked::Stop => Some(hook::deny(agent, &messages::stopped(lang, &rule.name))),
            Asked::Timeout => Some(hook::deny(
                agent,
                &messages::timed_out(lang, &rule.name, req.timeout),
            )),
            Asked::No(nw) => Some(hook::deny(
                agent,
                &messages::no_window(lang, &rule.name, &nw.why(lang)),
            )),
        };
    }
    let shown = p.show(&req, agent_proc.as_ref());
    record_shown(p, &req, &command, &shown);
    remember(
        p,
        &req.id,
        &Note::new(&req.id, epoch, shown != Shown::Window),
    );
    hook::pass(agent)
}

/// The hook after a command: closes the call's window (or the window it took over) and writes its end.
fn after(p: &dyn Platform, call: &hook::Call) {
    let id = hook::window_id(call);
    if let Some(note) = recall(p, &id) {
        if !note.nothing_to_close {
            p.close(&note.id);
        }
        note_ended(p, &id, &note);
    }
}

fn rules_cmd(
    args: &[String],
    p: &dyn Platform,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    if !args.is_empty() {
        return usage_error(lang, err, "rules takes no arguments");
    }
    let r = load_rules(p);
    let path = r
        .path
        .as_deref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "-".to_owned());
    let state = match (r.found, lang) {
        (true, Lang::En) => "",
        (true, Lang::Ja) => "",
        (false, Lang::En) => " (not found: the default rules only)",
        (false, Lang::Ja) => " (ありません: 既定の規則だけ)",
    };
    let _ = writeln!(
        out,
        "{}{path}{state}",
        match lang {
            Lang::En => "Rules file: ",
            Lang::Ja => "規則のファイル: ",
        }
    );
    let header = match lang {
        Lang::En => ["NAME", "FROM", "KIND", "WAIT", "REASON", "DISPLAY", "MATCH"],
        Lang::Ja => [
            "名前",
            "出どころ",
            "種類",
            "待つ",
            "理由",
            "出し方",
            "当てる形",
        ],
    };
    let widths = [22, 9, 9, 5, 9, 8];
    let cell = |s: &str, w: usize| {
        let n = s.chars().count();
        format!("{s}{} ", " ".repeat(w.saturating_sub(n)))
    };
    let mut head = String::new();
    for (h, w) in header.iter().zip(widths) {
        head.push_str(&cell(h, w));
    }
    head.push_str(header[6]);
    let _ = writeln!(out, "{head}");
    for rule in &r.rules {
        let from = match (rule.source, lang) {
            (rules::Source::Default, Lang::En) => "default",
            (rules::Source::Default, Lang::Ja) => "既定",
            (rules::Source::File, Lang::En) => "file",
            (rules::Source::File, Lang::Ja) => "ファイル",
            (rules::Source::Replaced, Lang::En) => "replaced",
            (rules::Source::Replaced, Lang::Ja) => "置き換え",
        };
        let yes_no = |b: bool| match (b, lang) {
            (true, Lang::En) => "yes",
            (false, Lang::En) => "no",
            (true, Lang::Ja) => "はい",
            (false, Lang::Ja) => "いいえ",
        };
        let reason = match (rule.require_reason, lang) {
            (true, Lang::En) => "needed",
            (false, Lang::En) => "optional",
            (true, Lang::Ja) => "要る",
            (false, Lang::Ja) => "なくてよい",
        };
        let display = match rule.display {
            Display::Window => "window",
            Display::Toast => "toast",
        };
        let matches = rule
            .matches
            .iter()
            .map(rules::Match::summary)
            .collect::<Vec<_>>()
            .join(" | ");
        let mut row = String::new();
        for (v, w) in [
            rule.name.as_str(),
            from,
            rule.kind.name(),
            yes_no(rule.wait),
            reason,
            display,
        ]
        .iter()
        .zip(widths)
        {
            row.push_str(&cell(v, w));
        }
        row.push_str(&matches);
        let _ = writeln!(out, "{row}");
    }
    if !r.disabled.is_empty() {
        let _ = writeln!(
            out,
            "{}{}",
            match lang {
                Lang::En => "Turned off: ",
                Lang::Ja => "外した既定の規則: ",
            },
            r.disabled.join(", ")
        );
    }
    if r.errors.is_empty() {
        return 0;
    }
    let _ = writeln!(
        out,
        "{}",
        match lang {
            Lang::En => "Errors (what they touch is left out):",
            Lang::Ja => "誤り (触れる所は使いません):",
        }
    );
    for e in &r.errors {
        let _ = writeln!(out, "  {e}");
    }
    EXIT_USAGE
}

fn sound_usage_error(lang: Lang, err: &mut dyn Write, msg: &str) -> i32 {
    let _ = writeln!(err, "{PREFIX}{msg}");
    let _ = err.write_all(messages::sound_usage(lang).as_bytes());
    EXIT_USAGE
}

fn sound_cmd(
    args: &[String],
    p: &dyn Platform,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match args.first().map(String::as_str) {
        Some("-h" | "--help" | "help") if args.len() == 1 => {
            let _ = out.write_all(messages::sound_usage(lang).as_bytes());
            return 0;
        }
        Some("list") => {
            if args.len() != 1 {
                return sound_usage_error(lang, err, "sound list takes no arguments");
            }
            for preset in Preset::ALL {
                if preset == sound::DEFAULT_PRESET {
                    let mark = match lang {
                        Lang::En => "  (default)",
                        Lang::Ja => "  (既定)",
                    };
                    let _ = writeln!(out, "{}{mark}", preset.name());
                } else {
                    let _ = writeln!(out, "{}", preset.name());
                }
            }
            return 0;
        }
        None | Some("get") => {
            if args.len() > 1 {
                return sound_usage_error(lang, err, "sound get takes no arguments");
            }
        }
        Some("set") => {
            if args.len() != 2 {
                return sound_usage_error(lang, err, "sound set takes a single value");
            }
        }
        Some("test") => {
            if args.len() > 2 {
                return sound_usage_error(lang, err, "sound test takes at most one value");
            }
        }
        Some(other) => {
            return sound_usage_error(lang, err, &format!("unknown sound command: {other}"));
        }
    }

    if let Some(code) = p.sound_remote(args, out, err) {
        return code;
    }

    if p.os() != Os::Windows {
        let _ = writeln!(err, "{PREFIX}{}", messages::sound_unsupported(lang));
        return 1;
    }

    let Some(path) = sound::settings_path(true, &|k| p.env(k)) else {
        let _ = writeln!(err, "{PREFIX}LOCALAPPDATA is not set");
        return 1;
    };

    match args.first().map(String::as_str) {
        None | Some("get") => sound_get(&path, p, lang, out, err),
        Some("set") => sound_set(&path, &args[1], lang, out, err),
        Some("test") => sound_test(&path, args.get(1).map(String::as_str), p, lang, out, err),
        _ => unreachable!(),
    }
}

fn sound_get(
    path: &Path,
    p: &dyn Platform,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let loaded = sound::load_settings(path);
    let env_raw = p.env(sound::ENV_SOUND).filter(|v| !v.is_empty());
    let env_invalid = env_raw
        .as_deref()
        .and_then(|v| Setting::parse(v).err().map(|e| (v, e)));
    let (effective, source) =
        sound::resolve_with_source(env_raw.as_deref(), loaded.setting.as_ref());
    let file_state = if !loaded.found && loaded.error.is_none() {
        match lang {
            Lang::En => " (not found)",
            Lang::Ja => " (ありません)",
        }
    } else {
        ""
    };
    let saved = match (&loaded.setting, &loaded.raw_sound) {
        (Some(s), _) => s.as_str(),
        (None, Some(raw)) => raw.as_str(),
        (None, None) => "default",
    };
    let source_label = match (source, lang) {
        (SoundSource::Env, _) => sound::ENV_SOUND,
        (SoundSource::Settings, _) => sound::FILE,
        (SoundSource::Default, Lang::En) => "default",
        (SoundSource::Default, Lang::Ja) => "既定",
    };
    match lang {
        Lang::En => {
            let _ = writeln!(out, "Settings file: {}{file_state}", path.display());
            let _ = writeln!(out, "Setting:       {saved}");
            if let Some(v) = &env_raw {
                let _ = writeln!(out, "Environment:   {}={v}", sound::ENV_SOUND);
            }
            let _ = writeln!(
                out,
                "Effective:     {} ({source_label})",
                effective.as_str()
            );
        }
        Lang::Ja => {
            let _ = writeln!(out, "設定ファイル: {}{file_state}", path.display());
            let _ = writeln!(out, "設定値:       {saved}");
            if let Some(v) = &env_raw {
                let _ = writeln!(out, "環境変数:     {}={v}", sound::ENV_SOUND);
            }
            let _ = writeln!(out, "実効値:       {} ({source_label})", effective.as_str());
        }
    }
    if let Some((v, e)) = env_invalid {
        let _ = writeln!(
            err,
            "{PREFIX}warning: {}={v:?} is ignored ({e})",
            sound::ENV_SOUND
        );
    }
    if let Some(e) = loaded.error {
        let _ = writeln!(err, "{PREFIX}{e}");
        return EXIT_USAGE;
    }
    0
}

fn sound_set(path: &Path, raw: &str, lang: Lang, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let setting = match Setting::parse(raw) {
        Ok(s) => s,
        Err(e) => return sound_usage_error(lang, err, &e),
    };
    if let Err(e) = sound::save_sound(path, &setting) {
        let _ = writeln!(err, "{PREFIX}{e}");
        return 1;
    }
    if let Setting::Sound(Sound::File(f)) = &setting
        && !Path::new(f).is_file()
    {
        match lang {
            Lang::En => {
                let _ = writeln!(err, "{PREFIX}warning: file not found: {f}");
            }
            Lang::Ja => {
                let _ = writeln!(err, "{PREFIX}注意: ファイルが見つかりません: {f}");
            }
        }
    }
    match (&setting, lang) {
        (Setting::Default, Lang::En) => {
            let _ = writeln!(out, "Sound: default ({})", sound::DEFAULT_PRESET.name());
        }
        (Setting::Default, Lang::Ja) => {
            let _ = writeln!(out, "通知音: default ({})", sound::DEFAULT_PRESET.name());
        }
        (Setting::Sound(s), Lang::En) => {
            let _ = writeln!(out, "Sound: {}", s.as_str());
        }
        (Setting::Sound(s), Lang::Ja) => {
            let _ = writeln!(out, "通知音: {}", s.as_str());
        }
    }
    0
}

fn sound_test(
    path: &Path,
    raw: Option<&str>,
    p: &dyn Platform,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let effective = match raw {
        Some(v) => match Setting::parse(v) {
            Ok(s) => s.resolve(),
            Err(e) => return sound_usage_error(lang, err, &e),
        },
        None => {
            let loaded = sound::load_settings(path);
            let env_raw = p.env(sound::ENV_SOUND);
            sound::resolve_with_source(env_raw.as_deref(), loaded.setting.as_ref()).0
        }
    };
    if effective == Sound::Off {
        match lang {
            Lang::En => {
                let _ = writeln!(out, "Sound is off (nothing played).");
            }
            Lang::Ja => {
                let _ = writeln!(out, "通知音は off です (再生しません)。");
            }
        }
        return 0;
    }
    if let Err(e) = p.play_sound(&effective) {
        let _ = writeln!(err, "{PREFIX}{e}");
        return 1;
    }
    match lang {
        Lang::En => {
            let _ = writeln!(out, "Played: {}", effective.as_str());
        }
        Lang::Ja => {
            let _ = writeln!(out, "再生しました: {}", effective.as_str());
        }
    }
    0
}

fn color_usage_error(lang: Lang, err: &mut dyn Write, msg: &str) -> i32 {
    let _ = writeln!(err, "{PREFIX}{msg}");
    let _ = err.write_all(messages::color_usage(lang).as_bytes());
    EXIT_USAGE
}

enum ColorAction {
    Get {
        mode: Option<ColorMode>,
        theme: Option<ColorTheme>,
    },
    SetPreset {
        mode: ColorMode,
        preset: ColorPreset,
    },
    SetRole {
        mode: ColorMode,
        theme: ColorTheme,
        role: ColorRole,
        color: Option<Rgb>,
    },
    Reset {
        mode: Option<ColorMode>,
    },
    Preview {
        test_mode: bool,
    },
}

fn parse_color_get(args: &[String]) -> Result<ColorAction, String> {
    let mut mode: Option<ColorMode> = None;
    let mut theme: Option<ColorTheme> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (a.as_str(), None),
        };
        let mut value = || -> Result<&str, String> {
            if let Some(v) = inline {
                return Ok(v);
            }
            i += 1;
            args.get(i)
                .map(String::as_str)
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match name {
            "--mode" => {
                let v = value()?;
                mode = Some(
                    ColorMode::named(v)
                        .ok_or_else(|| format!("--mode must be normal or test, not {v}"))?,
                );
            }
            "--theme" => {
                let v = value()?;
                theme = Some(
                    ColorTheme::named(v)
                        .ok_or_else(|| format!("--theme must be dark or light, not {v}"))?,
                );
            }
            _ => return Err(format!("unknown option for color get: {a}")),
        }
        i += 1;
    }
    Ok(ColorAction::Get { mode, theme })
}

fn parse_color_action(args: &[String]) -> Result<ColorAction, String> {
    match args.first().map(String::as_str) {
        None => Ok(ColorAction::Get {
            mode: None,
            theme: None,
        }),
        Some(first) if first.starts_with("--") => parse_color_get(args),
        Some("get") => parse_color_get(&args[1..]),
        Some("set") => {
            let Some(mode_raw) = args.get(1).map(String::as_str) else {
                return Err(
                    "color set needs <normal|test> preset <preset> or <normal|test> <dark|light> <role> <#RRGGBB|default>"
                        .to_owned(),
                );
            };
            let mode = ColorMode::named(mode_raw)
                .ok_or_else(|| format!("mode must be normal or test, not {mode_raw}"))?;
            match args.get(2).map(String::as_str) {
                Some("preset") => {
                    if args.len() != 4 {
                        return Err(
                            "color set <normal|test> preset takes a single preset name".to_owned()
                        );
                    }
                    let preset_raw = &args[3];
                    let preset = ColorPreset::named(preset_raw).ok_or_else(|| {
                        format!(
                            "preset must be default, amber, blue, teal, purple, slate or test, not {preset_raw}"
                        )
                    })?;
                    Ok(ColorAction::SetPreset { mode, preset })
                }
                Some(theme_raw) => {
                    let theme = ColorTheme::named(theme_raw).ok_or_else(|| {
                        format!("expected preset, dark or light, not {theme_raw}")
                    })?;
                    if args.len() != 5 {
                        return Err(
                            "color set <normal|test> <dark|light> takes <role> <#RRGGBB|default>"
                                .to_owned(),
                        );
                    }
                    let role_raw = &args[3];
                    let role = ColorRole::named(role_raw).ok_or_else(|| {
                        format!("unknown color role: {role_raw} (see ask-reason color list)")
                    })?;
                    let val_raw = &args[4];
                    let color = if val_raw == "default" {
                        None
                    } else {
                        Some(Rgb::parse_hex(val_raw)?)
                    };
                    Ok(ColorAction::SetRole {
                        mode,
                        theme,
                        role,
                        color,
                    })
                }
                None => Err(
                    "color set needs preset <preset> or <dark|light> <role> <#RRGGBB|default>"
                        .to_owned(),
                ),
            }
        }
        Some("reset") => match args.len() {
            1 => Ok(ColorAction::Reset { mode: None }),
            2 => {
                let mode = ColorMode::named(&args[1]).ok_or_else(|| {
                    format!("color reset mode must be normal or test, not {}", args[1])
                })?;
                Ok(ColorAction::Reset { mode: Some(mode) })
            }
            _ => Err("color reset takes at most one mode (normal or test)".to_owned()),
        },
        Some("preview") => match args.len() {
            1 => Ok(ColorAction::Preview { test_mode: false }),
            2 if args[1] == "--test" => Ok(ColorAction::Preview { test_mode: true }),
            _ => Err("color preview takes at most --test".to_owned()),
        },
        Some(other) => Err(format!("unknown color command: {other}")),
    }
}

fn color_cmd(
    args: &[String],
    p: &dyn Platform,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match args.first().map(String::as_str) {
        Some("-h" | "--help" | "help") if args.len() == 1 => {
            let _ = out.write_all(messages::color_usage(lang).as_bytes());
            return 0;
        }
        Some("list") => {
            if args.len() != 1 {
                return color_usage_error(lang, err, "color list takes no arguments");
            }
            color_list(lang, out);
            return 0;
        }
        _ => {}
    }

    let action = match parse_color_action(args) {
        Ok(a) => a,
        Err(e) => return color_usage_error(lang, err, &e),
    };

    if let Some(code) = p.color_remote(args, out, err) {
        return code;
    }

    if p.os() != Os::Windows {
        let _ = writeln!(err, "{PREFIX}{}", messages::color_unsupported(lang));
        return 1;
    }

    let Some(path) = sound::settings_path(true, &|k| p.env(k)) else {
        let _ = writeln!(err, "{PREFIX}LOCALAPPDATA is not set");
        return 1;
    };

    match action {
        ColorAction::Get { mode, theme } => color_get(&path, mode, theme, lang, out, err),
        ColorAction::SetPreset { mode, preset } => {
            color_set_preset(&path, mode, preset, lang, out, err)
        }
        ColorAction::SetRole {
            mode,
            theme,
            role,
            color,
        } => color_set_role(&path, (mode, theme, role), color, lang, out, err),
        ColorAction::Reset { mode } => color_reset(&path, mode, lang, out, err),
        ColorAction::Preview { test_mode } => color_preview(p, test_mode, lang, out, err),
    }
}

fn color_list(lang: Lang, out: &mut dyn Write) {
    let (presets_hdr, roles_hdr) = match lang {
        Lang::En => ("Presets:", "Roles (11):"),
        Lang::Ja => ("プリセット:", "ロール (11 種):"),
    };
    let _ = writeln!(out, "{presets_hdr}");
    for preset in ColorPreset::ALL {
        let _ = writeln!(out, "  {:<8}  {}", preset.name(), preset.description(lang));
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "{roles_hdr}");
    for role in ColorRole::ALL {
        let _ = writeln!(out, "  {:<10}  {}", role.name(), role.description(lang));
    }
}

fn color_get(
    path: &Path,
    mode_filter: Option<ColorMode>,
    theme_filter: Option<ColorTheme>,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let loaded = color::load_colors(path);
    let file_state = if !loaded.found && loaded.error.is_none() {
        match lang {
            Lang::En => " (not found)",
            Lang::Ja => " (ありません)",
        }
    } else {
        ""
    };
    let file_label = match lang {
        Lang::En => "Settings file: ",
        Lang::Ja => "設定ファイル: ",
    };
    let _ = writeln!(out, "{file_label}{}{file_state}", path.display());

    let modes: &[ColorMode] = match mode_filter {
        Some(ColorMode::Normal) => &[ColorMode::Normal],
        Some(ColorMode::Test) => &[ColorMode::Test],
        None => &ColorMode::ALL,
    };
    let themes: &[ColorTheme] = match theme_filter {
        Some(ColorTheme::Dark) => &[ColorTheme::Dark],
        Some(ColorTheme::Light) => &[ColorTheme::Light],
        None => &ColorTheme::ALL,
    };
    let custom_mark = match lang {
        Lang::En => "  (custom)",
        Lang::Ja => "  (設定)",
    };

    for &mode in modes {
        let cfg = loaded.colors.mode(mode);
        let resolved = cfg.preset.resolve(mode);
        let preset_text = if cfg.preset == ColorPreset::Default {
            format!("default ({})", resolved.name())
        } else {
            cfg.preset.name().to_owned()
        };
        let _ = writeln!(out, "\n[{}] preset: {preset_text}", mode.name());
        for &theme in themes {
            let eff = loaded.colors.resolve_roles(mode, theme);
            let ov = cfg.overrides(theme);
            let _ = writeln!(out, "  {}:", theme.name());
            for role in ColorRole::ALL {
                let mark = if ov.get(role).is_some() {
                    custom_mark
                } else {
                    ""
                };
                let _ = writeln!(
                    out,
                    "    {:<10}  {}{mark}",
                    role.name(),
                    eff.get(role).to_hex()
                );
            }
        }
    }

    if let Some(e) = loaded.error {
        let _ = writeln!(err, "{PREFIX}{e}");
        return EXIT_USAGE;
    }
    0
}

fn color_set_preset(
    path: &Path,
    mode: ColorMode,
    preset: ColorPreset,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let loaded = color::load_colors(path);
    if let Some(e) = loaded.error {
        let _ = writeln!(err, "{PREFIX}{e}");
        return 1;
    }
    let mut cfg = loaded.colors;
    cfg.mode_mut(mode).preset = preset;
    if let Err(e) = color::save_colors(path, &cfg) {
        let _ = writeln!(err, "{PREFIX}{e}");
        return 1;
    }
    let resolved = preset.resolve(mode);
    match lang {
        Lang::En => {
            if preset == ColorPreset::Default {
                let _ = writeln!(
                    out,
                    "Color ({}) preset: default ({})",
                    mode.name(),
                    resolved.name()
                );
            } else {
                let _ = writeln!(out, "Color ({}) preset: {}", mode.name(), preset.name());
            }
        }
        Lang::Ja => {
            if preset == ColorPreset::Default {
                let _ = writeln!(
                    out,
                    "カラー ({}) プリセット: default ({})",
                    mode.name(),
                    resolved.name()
                );
            } else {
                let _ = writeln!(
                    out,
                    "カラー ({}) プリセット: {}",
                    mode.name(),
                    preset.name()
                );
            }
        }
    }
    0
}

fn color_set_role(
    path: &Path,
    (mode, theme, role): (ColorMode, ColorTheme, ColorRole),
    val: Option<Rgb>,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let loaded = color::load_colors(path);
    if let Some(e) = loaded.error {
        let _ = writeln!(err, "{PREFIX}{e}");
        return 1;
    }
    let mut cfg = loaded.colors;
    cfg.mode_mut(mode).overrides_mut(theme).set(role, val);
    if let Err(e) = color::save_colors(path, &cfg) {
        let _ = writeln!(err, "{PREFIX}{e}");
        return 1;
    }
    let eff = cfg.resolve_roles(mode, theme).get(role).to_hex();
    match (val, lang) {
        (Some(c), Lang::En) => {
            let _ = writeln!(
                out,
                "Color ({} {}): {} = {}",
                mode.name(),
                theme.name(),
                role.name(),
                c.to_hex()
            );
        }
        (Some(c), Lang::Ja) => {
            let _ = writeln!(
                out,
                "カラー ({} {}): {} = {}",
                mode.name(),
                theme.name(),
                role.name(),
                c.to_hex()
            );
        }
        (None, Lang::En) => {
            let _ = writeln!(
                out,
                "Color ({} {}): {} = default ({eff})",
                mode.name(),
                theme.name(),
                role.name()
            );
        }
        (None, Lang::Ja) => {
            let _ = writeln!(
                out,
                "カラー ({} {}): {} = default ({eff})",
                mode.name(),
                theme.name(),
                role.name()
            );
        }
    }
    0
}

fn color_reset(
    path: &Path,
    mode: Option<ColorMode>,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let loaded = color::load_colors(path);
    if let Some(e) = loaded.error {
        let _ = writeln!(err, "{PREFIX}{e}");
        return 1;
    }
    let mut cfg = loaded.colors;
    match mode {
        Some(m) => *cfg.mode_mut(m) = color::ModeColorConfig::default(),
        None => cfg = color::ColorSettings::default(),
    }
    if let Err(e) = color::save_colors(path, &cfg) {
        let _ = writeln!(err, "{PREFIX}{e}");
        return 1;
    }
    match (mode, lang) {
        (Some(m), Lang::En) => {
            let _ = writeln!(out, "Color ({}): reset to default", m.name());
        }
        (Some(m), Lang::Ja) => {
            let _ = writeln!(out, "カラー ({}): 既定に戻しました", m.name());
        }
        (None, Lang::En) => {
            let _ = writeln!(out, "Color: reset normal and test to default");
        }
        (None, Lang::Ja) => {
            let _ = writeln!(out, "カラー: 通常時・テスト時とも既定に戻しました");
        }
    }
    0
}

fn color_preview(
    p: &dyn Platform,
    test_mode: bool,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let epoch = p.epoch();
    let id = log::new_id(&time::at(epoch));
    let (reason, ask, where_) = if test_mode {
        (
            match lang {
                Lang::En => {
                    "Preview of ask-reason test-mode window colors (click header to expand)"
                }
                Lang::Ja => {
                    "ask-reason テストモードのカラープレビュー (ヘッダーをクリックして展開)"
                }
            },
            Both {
                en: "Administrator rights (UAC) — color preview".to_owned(),
                ja: "管理者の権限 (UAC) — カラープレビュー".to_owned(),
            },
            Both {
                en: "In the middle of the screen (click the header bar to collapse or expand)."
                    .to_owned(),
                ja: "画面の中央 (ヘッダー帯をクリックすると折りたたみ / 展開できます)。".to_owned(),
            },
        )
    } else {
        (
            match lang {
                Lang::En => "Preview of ask-reason window colors (click header to collapse)",
                Lang::Ja => {
                    "ask-reason ウィンドウのカラープレビュー (ヘッダーをクリックして折りたたみ)"
                }
            },
            Both {
                en: "Administrator rights (UAC) — color preview".to_owned(),
                ja: "管理者の権限 (UAC) — カラープレビュー".to_owned(),
            },
            Both {
                en: "In the middle of the screen (click the header bar to collapse or expand)."
                    .to_owned(),
                ja: "画面の中央 (ヘッダー帯をクリックすると折りたたみ / 展開できます)。".to_owned(),
            },
        )
    };
    let req = Request {
        v: request::VERSION,
        id: id.clone(),
        trigger: Trigger::Show,
        lang: lang.code().to_owned(),
        time: time::at(epoch).hms,
        epoch,
        kind: Kind::Uac,
        display: Display::Window,
        wait: false,
        timeout: request::WAIT_SECONDS,
        expire: 15,
        rule: Some("preview".to_owned()),
        ask,
        where_,
        reason: Some(reason.to_owned()),
        reason_source: Some(ReasonSource::Option),
        caller: caller_of(p, Some(Agent::Person), None, None),
        place: place_of(p, None),
        command: "gsudo Restart-Service -Name Spooler".to_owned(),
        command_chars: 35,
        sound: Some("off".to_owned()),
        test_window: test_mode,
        lang_from_env: lang::env_explicit(&|k| p.env(k)),
        win_notify: Some(false),
    };
    match p.show(&req, None) {
        Shown::Window | Shown::Toast => {
            let _ = writeln!(out, "{id}");
            0
        }
        Shown::No(nw) => {
            let _ = writeln!(err, "{PREFIX}{}", nw.why(lang));
            match nw {
                NoWindow::ExeMissing => EXIT_NOT_FOUND,
                NoWindow::Unsupported => 1,
                NoWindow::Failed(_) => 1,
            }
        }
    }
}

fn settings_usage_error(lang: Lang, err: &mut dyn Write, msg: &str) -> i32 {
    let _ = writeln!(err, "{PREFIX}{msg}");
    let _ = err.write_all(messages::settings_usage(lang).as_bytes());
    EXIT_USAGE
}

fn settings_cmd(
    args: &[String],
    p: &dyn Platform,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match args.first().map(String::as_str) {
        Some("-h" | "--help" | "help") if args.len() == 1 => {
            let _ = out.write_all(messages::settings_usage(lang).as_bytes());
            return 0;
        }
        None => {}
        Some("get") => {
            if args.len() != 1 {
                return settings_usage_error(lang, err, "settings get takes no arguments");
            }
        }
        Some("set") => {
            if args.len() != 3 {
                return settings_usage_error(lang, err, "settings set takes <key> <value>");
            }
            if !matches!(args[1].as_str(), "lang" | "win-notify" | "start-menu") {
                return settings_usage_error(
                    lang,
                    err,
                    &format!(
                        "unknown setting: {} (expected lang, win-notify or start-menu)",
                        args[1]
                    ),
                );
            }
        }
        Some(other) => {
            return settings_usage_error(lang, err, &format!("unknown settings command: {other}"));
        }
    }

    if let Some(code) = p.settings_remote(args, out, err) {
        return code;
    }

    if p.os() != Os::Windows {
        let _ = writeln!(err, "{PREFIX}{}", messages::settings_unsupported(lang));
        return 1;
    }

    match args.first().map(String::as_str) {
        None => match p.open_settings(lang) {
            Ok(()) => 0,
            Err(e) => {
                let _ = writeln!(err, "{PREFIX}{e}");
                1
            }
        },
        Some("get") => settings_get(p, lang, out, err),
        Some("set") => settings_set(p, &args[1], &args[2], lang, out, err),
        _ => unreachable!(),
    }
}

fn settings_get(p: &dyn Platform, lang: Lang, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(path) = sound::settings_path(true, &|k| p.env(k)) else {
        let _ = writeln!(err, "{PREFIX}LOCALAPPDATA is not set");
        return 1;
    };
    let general = settings::load_general(&path);
    let sound_loaded = sound::load_settings(&path);
    let colors_loaded = color::load_colors(&path);
    let file_state = if !general.found && general.error.is_none() {
        match lang {
            Lang::En => " (not found)",
            Lang::Ja => " (ありません)",
        }
    } else {
        ""
    };
    let lang_saved = LangSetting::from_saved(general.settings.lang);
    let lang_env = p.env(lang::ENV_LANG).filter(|v| !v.is_empty());
    let lang_eff = resolve_lang(p);
    let (sound_eff, sound_src) = sound::resolve_with_source(
        p.env(sound::ENV_SOUND).as_deref(),
        sound_loaded.setting.as_ref(),
    );
    let test_mode = color::is_test_window_env(p.env(color::ENV_TEST_WINDOW).as_deref());
    let notify_env = p.env(settings::ENV_WIN_NOTIFY).filter(|v| !v.is_empty());
    let (notify_eff, notify_src) = settings::resolve_win_notify_with_source(
        test_mode,
        notify_env.as_deref(),
        general.settings.win_notify,
    );
    let notify_word = if notify_eff { "on" } else { "off" };
    let notify_src_label = match (notify_src, lang) {
        (WinNotifySource::TestMode, _) => color::ENV_TEST_WINDOW,
        (WinNotifySource::Env, _) => settings::ENV_WIN_NOTIFY,
        (WinNotifySource::Settings, _) => sound::FILE,
        (WinNotifySource::Default, Lang::En) => "default",
        (WinNotifySource::Default, Lang::Ja) => "既定",
    };
    let sound_src_label = match (sound_src, lang) {
        (SoundSource::Env, _) => sound::ENV_SOUND,
        (SoundSource::Settings, _) => sound::FILE,
        (SoundSource::Default, Lang::En) => "default",
        (SoundSource::Default, Lang::Ja) => "既定",
    };
    let start_menu_text = match p.start_menu(StartMenuAct::Look) {
        Ok(st) => match st.state {
            StartMenuState::Ok => format!("on ({})", st.path),
            StartMenuState::Differs(target) => format!("on (points to {target})"),
            StartMenuState::Missing => "off".to_owned(),
            StartMenuState::Foreign(what) => format!("foreign ({what})"),
        },
        Err(e) => format!("error ({e})"),
    };
    let normal_preset = colors_loaded.colors.normal.preset;
    let test_preset = colors_loaded.colors.test.preset;
    match lang {
        Lang::En => {
            let _ = writeln!(out, "Settings file:  {}{file_state}", path.display());
            let _ = writeln!(
                out,
                "Language:       {} (effective: {}{})",
                lang_saved.as_str(),
                lang_eff.code(),
                lang_env
                    .as_deref()
                    .map(|v| format!(", {}={v}", lang::ENV_LANG))
                    .unwrap_or_default()
            );
            let _ = writeln!(
                out,
                "Sound:          {} ({sound_src_label})",
                sound_eff.as_str()
            );
            let _ = writeln!(out, "Win notify:     {notify_word} ({notify_src_label})");
            let _ = writeln!(
                out,
                "Colors:         normal={}, test={}",
                normal_preset.name(),
                test_preset.name()
            );
            let _ = writeln!(out, "Start menu:     {start_menu_text}");
        }
        Lang::Ja => {
            let _ = writeln!(out, "設定ファイル:   {}{file_state}", path.display());
            let _ = writeln!(
                out,
                "言語:           {} (実効: {}{})",
                lang_saved.as_str(),
                lang_eff.code(),
                lang_env
                    .as_deref()
                    .map(|v| format!("、{}={v}", lang::ENV_LANG))
                    .unwrap_or_default()
            );
            let _ = writeln!(
                out,
                "通知音:         {} ({sound_src_label})",
                sound_eff.as_str()
            );
            let _ = writeln!(out, "Windows 通知:   {notify_word} ({notify_src_label})");
            let _ = writeln!(
                out,
                "配色:           normal={}, test={}",
                normal_preset.name(),
                test_preset.name()
            );
            let _ = writeln!(out, "スタートメニュー: {start_menu_text}");
        }
    }
    if let Some(e) = general.error.or(sound_loaded.error).or(colors_loaded.error) {
        let _ = writeln!(err, "{PREFIX}{e}");
        return EXIT_USAGE;
    }
    0
}

fn settings_set(
    p: &dyn Platform,
    key: &str,
    raw: &str,
    lang: Lang,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    match key {
        "lang" => {
            let setting = match LangSetting::parse(raw) {
                Ok(s) => s,
                Err(e) => return settings_usage_error(lang, err, &e),
            };
            let Some(path) = sound::settings_path(true, &|k| p.env(k)) else {
                let _ = writeln!(err, "{PREFIX}LOCALAPPDATA is not set");
                return 1;
            };
            if let Err(e) = settings::save_lang(&path, setting) {
                let _ = writeln!(err, "{PREFIX}{e}");
                return 1;
            }
            match lang {
                Lang::En => {
                    let _ = writeln!(out, "Language: {}", setting.as_str());
                }
                Lang::Ja => {
                    let _ = writeln!(out, "言語: {}", setting.as_str());
                }
            }
            0
        }
        "win-notify" => {
            let enabled = match settings::parse_win_notify_setting(raw) {
                Ok(b) => b,
                Err(e) => return settings_usage_error(lang, err, &e),
            };
            let Some(path) = sound::settings_path(true, &|k| p.env(k)) else {
                let _ = writeln!(err, "{PREFIX}LOCALAPPDATA is not set");
                return 1;
            };
            if let Err(e) = settings::save_win_notify(&path, enabled) {
                let _ = writeln!(err, "{PREFIX}{e}");
                return 1;
            }
            let word = if enabled { "on" } else { "off" };
            match lang {
                Lang::En => {
                    let _ = writeln!(out, "Win notify: {word}");
                }
                Lang::Ja => {
                    let _ = writeln!(out, "Windows 通知: {word}");
                }
            }
            0
        }
        "start-menu" => {
            let act = match raw.trim().to_ascii_lowercase().as_str() {
                "on" | "1" | "true" | "yes" => StartMenuAct::Place,
                "off" | "0" | "false" | "no" => StartMenuAct::Remove,
                _ => {
                    return settings_usage_error(
                        lang,
                        err,
                        &format!("start-menu must be on or off, not {raw:?}"),
                    );
                }
            };
            match p.start_menu(act) {
                Ok(st) => {
                    let word = if st.state.is_on() { "on" } else { "off" };
                    match lang {
                        Lang::En => {
                            let _ = writeln!(out, "Start menu: {word} ({})", st.path);
                        }
                        Lang::Ja => {
                            let _ = writeln!(out, "スタートメニュー: {word} ({})", st.path);
                        }
                    }
                    0
                }
                Err(e) => {
                    let _ = writeln!(err, "{PREFIX}{e}");
                    1
                }
            }
        }
        _ => unreachable!(),
    }
}

/// A path for tests and tools: where the hook keeps the note of an open window.
pub fn open_note(state: &Path, id: &str) -> PathBuf {
    state.join("open").join(format!("{id}.json"))
}

#[cfg(test)]
mod tests;
