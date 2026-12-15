//! The texts of the window and the toast, in English or Japanese, built from a [`Request`]. The Windows exe draws them;
//! here they are plain data, tested everywhere. Every text that comes from outside (the reason, the command, the
//! directory, the repository, the rule's words) is shown with its invisible characters as code points and its breaks as
//! spaces ([`crate::invisible`]); the command keeps its lines.

use crate::invisible;
use crate::lang::Lang;
use crate::request::{Agent, Kind, ReasonSource, Request};
use crate::text;

/// What a chip stands for (its mark).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipKind {
    /// The repository and its branch.
    Repo,
    /// The directory.
    Folder,
    /// The WSL distribution.
    Wsl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub kind: ChipKind,
    pub text: String,
}

/// Everything the window shows, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// The window's text (read by screen readers and tools).
    pub window_title: String,
    /// The app badge text (`ask-reason`).
    pub title: String,
    /// The heading next to the app badge in the header strip.
    pub header_title: String,
    pub subtitle: String,
    pub time: String,
    pub kind: Kind,
    /// Whether this window is shown in test mode (`[TEST]` badge, collapsed initially, test palette).
    pub test_mode: bool,
    pub reason_label: String,
    /// `None`: no reason was given ([`View::no_reason`] stands in its place).
    pub reason: Option<String>,
    pub no_reason: String,
    pub ask_label: String,
    pub ask: String,
    /// Where the screen usually comes, with its label.
    pub where_: Option<String>,
    /// Who asks: the agent, its process, its session and the hc terminal.
    pub caller: String,
    pub chips: Vec<Chip>,
    pub command_label: String,
    pub command: String,
    /// How long the whole command is, when the window shows a part of it.
    pub command_note: Option<String>,
    /// The red line.
    pub footer: String,
    /// Continue and Stop, while the window waits for an answer.
    pub buttons: Option<[String; 2]>,
    /// The line of the seconds left, `{0}` for the seconds, while the window waits.
    pub countdown: Option<String>,
    /// A line after the answer (Continue): the window stays until the command ends.
    pub status: Option<String>,
}

/// The name of an agent, as the window and the log show it.
pub fn agent_name(agent: Agent, lang: Lang) -> &'static str {
    match (agent, lang) {
        (Agent::Claude, _) => "Claude Code",
        (Agent::Codex, _) => "Codex",
        (Agent::Agy, _) => "Antigravity",
        (Agent::Person, Lang::En) => "Person",
        (Agent::Person, Lang::Ja) => "人",
    }
}

/// The label of the reason: where it came from.
pub fn reason_label(source: Option<ReasonSource>, lang: Lang) -> &'static str {
    match (source, lang) {
        (Some(ReasonSource::BashDescription), Lang::En) => "Reason (from the Bash description)",
        (Some(ReasonSource::BashDescription), Lang::Ja) => "理由 (Bash の説明から)",
        (Some(ReasonSource::PowershellDescription), Lang::En) => {
            "Reason (from the PowerShell description)"
        }
        (Some(ReasonSource::PowershellDescription), Lang::Ja) => "理由 (PowerShell の説明から)",
        (Some(ReasonSource::AgySummary), Lang::En) => "Reason (from Antigravity's summary)",
        (Some(ReasonSource::AgySummary), Lang::Ja) => "理由 (Antigravity の要約から)",
        (_, Lang::En) => "Reason",
        (_, Lang::Ja) => "理由",
    }
}

fn line(s: &str) -> String {
    invisible::line(s)
}

/// The caller as one line: `Claude Code (pid 4242) · session 1a2b3c4d… · hc terminal t7w`.
pub fn caller_line(req: &Request, lang: Lang) -> String {
    let c = &req.caller;
    let mut parts = Vec::new();
    let name = agent_name(c.agent, lang);
    parts.push(match c.pid {
        Some(pid) => format!("{name} (pid {pid})"),
        None => name.to_owned(),
    });
    if let Some(s) = c.session.as_deref().filter(|s| !s.is_empty()) {
        let short = text::clip(&line(s), 8, "…");
        parts.push(match lang {
            Lang::En => format!("session {short}"),
            Lang::Ja => format!("会話 {short}"),
        });
    }
    if let Some(t) = c.terminal.as_deref().filter(|t| !t.is_empty()) {
        let t = text::clip(&line(t), 24, "…");
        parts.push(match lang {
            Lang::En => format!("hc terminal {t}"),
            Lang::Ja => format!("hc の端末 {t}"),
        });
    }
    let prefix = match lang {
        Lang::En => "Asked by: ",
        Lang::Ja => "呼び手: ",
    };
    format!("{prefix}{}", parts.join(" · "))
}

/// The chips: the repository with its branch, the directory, the WSL distribution.
pub fn chips(req: &Request) -> Vec<Chip> {
    let p = &req.place;
    let mut out = Vec::new();
    if let Some(repo) = p.repo.as_deref().filter(|r| !r.is_empty()) {
        let text = match p.branch.as_deref().filter(|b| !b.is_empty()) {
            // a detached head reads `(detached 0123abc)` already
            Some(b) if b.starts_with('(') => format!("{} {}", line(repo), line(b)),
            Some(b) => format!("{} ({})", line(repo), line(b)),
            None => line(repo),
        };
        out.push(Chip {
            kind: ChipKind::Repo,
            text,
        });
    }
    if !p.cwd.is_empty() {
        out.push(Chip {
            kind: ChipKind::Folder,
            text: line(&p.cwd),
        });
    }
    if let Some(d) = p.distro.as_deref().filter(|d| !d.is_empty()) {
        out.push(Chip {
            kind: ChipKind::Wsl,
            text: format!("WSL: {}", line(d)),
        });
    }
    out
}

/// The window's texts in `lang`; `answered`: the person chose Continue (the buttons are gone).
pub fn window(req: &Request, lang: Lang, answered: bool) -> View {
    let agent = agent_name(req.caller.agent, lang);
    let subtitle = match (req.caller.agent, lang) {
        (Agent::Person, Lang::En) => "A command is about to ask you".to_owned(),
        (Agent::Person, Lang::Ja) => "コマンドがこれから求めます".to_owned(),
        (_, Lang::En) => format!("{agent} is about to ask you"),
        (_, Lang::Ja) => format!("{agent} がこれから求めます"),
    };
    let reason = req.reason.as_deref().and_then(text::reason);
    let no_reason = match lang {
        Lang::En => "No reason given",
        Lang::Ja => "理由なし",
    }
    .to_owned();
    let ask = text::normalize(req.ask.get(lang));
    let where_ = Some(text::normalize(req.where_.get(lang)))
        .filter(|w| !w.is_empty())
        .map(|w| match lang {
            Lang::En => format!("Usually: {w}"),
            Lang::Ja => format!("ふつう出る所: {w}"),
        });
    let command = text::command_lines(&req.command);
    let shown = text::chars(&command);
    let command_note = (req.command_chars > shown).then(|| match lang {
        Lang::En => format!("{} characters in all; the rest is cut", req.command_chars),
        Lang::Ja => format!("全体で {} 字 (途中まで)", req.command_chars),
    });
    let waiting = req.wait && !answered;
    let header_title = if ask.is_empty() {
        subtitle.clone()
    } else {
        ask.clone()
    };
    let title_prefix = if req.test_window {
        "[TEST] ask-reason — "
    } else {
        "ask-reason — "
    };
    let window_title = if ask.is_empty() {
        format!(
            "{title_prefix}{}",
            reason.as_deref().unwrap_or(no_reason.as_str())
        )
    } else {
        format!(
            "{title_prefix}{ask} — {}",
            reason.as_deref().unwrap_or(no_reason.as_str())
        )
    };
    View {
        window_title: text::clip(&window_title, 200, "…"),
        title: "ask-reason".to_owned(),
        header_title,
        subtitle,
        time: line(&req.time),
        kind: req.kind,
        test_mode: req.test_window,
        reason_label: reason_label(req.reason_source, lang).to_owned(),
        reason,
        no_reason,
        ask_label: match lang {
            Lang::En => "What it asks for",
            Lang::Ja => "求めること",
        }
        .to_owned(),
        ask,
        where_,
        caller: caller_line(req, lang),
        chips: chips(req),
        command_label: match lang {
            Lang::En => "Command",
            Lang::Ja => "コマンド",
        }
        .to_owned(),
        command,
        command_note,
        footer: match lang {
            Lang::En => "Deny any confirmation screen that comes without this window.",
            Lang::Ja => "このウィンドウが出ていない確認の画面は拒否してください",
        }
        .to_owned(),
        buttons: waiting.then(|| match lang {
            Lang::En => ["Continue".to_owned(), "Stop".to_owned()],
            Lang::Ja => ["続ける".to_owned(), "やめる".to_owned()],
        }),
        countdown: waiting.then(|| match lang {
            Lang::En => "{0} s left · no answer: it will not run".to_owned(),
            Lang::Ja => "あと {0} 秒 · 答えが無ければ動きません".to_owned(),
        }),
        status: (req.wait && answered).then(|| match lang {
            Lang::En => "Continued. This window closes when the command ends.".to_owned(),
            Lang::Ja => "続けました。コマンドが終わるとこのウィンドウは閉じます。".to_owned(),
        }),
    }
}

/// The toast's texts: what it asks for, the reason, and who asks where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub window_title: String,
    pub line1: String,
    pub line2: String,
    pub line3: String,
}

pub fn toast(req: &Request, lang: Lang) -> Toast {
    let v = window(req, lang, false);
    let mut third = agent_name(req.caller.agent, lang).to_owned();
    if let Some(c) = v.chips.iter().find(|c| c.kind == ChipKind::Repo) {
        third.push_str(" · ");
        third.push_str(&c.text);
    } else if let Some(c) = v.chips.iter().find(|c| c.kind == ChipKind::Folder) {
        third.push_str(" · ");
        third.push_str(&c.text);
    }
    Toast {
        window_title: v.window_title,
        line1: if v.ask.is_empty() {
            v.command.lines().next().unwrap_or("").to_owned()
        } else {
            v.ask
        },
        line2: v.reason.unwrap_or(v.no_reason),
        line3: third,
    }
}

/// Lines shown in a Windows (WinRT Toast) notification for `req`.
pub fn win_notify_lines(req: &Request, lang: Lang) -> Vec<String> {
    let t = toast(req, lang);
    let title = if t.line1.is_empty() {
        "ask-reason".to_owned()
    } else {
        format!("ask-reason — {}", t.line1)
    };
    let mut lines = vec![title];
    if !t.line2.is_empty() {
        lines.push(t.line2);
    }
    if !t.line3.is_empty() {
        lines.push(t.line3);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::{Both, Caller, Display, Place, Trigger, VERSION};

    fn req() -> Request {
        Request {
            v: VERSION,
            id: "x".into(),
            trigger: Trigger::Hook,
            lang: "en".into(),
            time: "21:03:15".into(),
            epoch: 0,
            kind: Kind::Uac,
            display: Display::Window,
            wait: true,
            timeout: 60,
            expire: 600,
            rule: Some("gsudo".into()),
            ask: Both {
                en: "Administrator rights (UAC).".into(),
                ja: "管理者の権限 (UAC) を求めます。".into(),
            },
            where_: Both {
                en: "In the middle of the screen.".into(),
                ja: "画面の中央。".into(),
            },
            reason: Some("restart the print spooler".into()),
            reason_source: Some(ReasonSource::BashDescription),
            caller: Caller {
                agent: Agent::Claude,
                pid: Some(4242),
                session: Some("1a2b3c4d-5e6f-7a8b".into()),
                terminal: Some("t7w".into()),
            },
            place: Place {
                cwd: "~/src/app".into(),
                repo: Some("o/app".into()),
                branch: Some("fix/spool".into()),
                distro: Some("Ubuntu".into()),
            },
            command: "gsudo net stop spooler".into(),
            command_chars: 22,
            sound: None,
            test_window: false,
            lang_from_env: false,
            win_notify: None,
        }
    }

    #[test]
    fn a_window_that_waits_in_english() {
        let v = window(&req(), Lang::En, false);
        assert_eq!(v.subtitle, "Claude Code is about to ask you");
        assert_eq!(v.reason_label, "Reason (from the Bash description)");
        assert_eq!(v.reason.as_deref(), Some("restart the print spooler"));
        assert_eq!(v.ask, "Administrator rights (UAC).");
        assert_eq!(
            v.where_.as_deref(),
            Some("Usually: In the middle of the screen.")
        );
        assert_eq!(
            v.caller,
            "Asked by: Claude Code (pid 4242) · session 1a2b3c4d… · hc terminal t7w"
        );
        assert_eq!(
            v.chips,
            vec![
                Chip {
                    kind: ChipKind::Repo,
                    text: "o/app (fix/spool)".into()
                },
                Chip {
                    kind: ChipKind::Folder,
                    text: "~/src/app".into()
                },
                Chip {
                    kind: ChipKind::Wsl,
                    text: "WSL: Ubuntu".into()
                },
            ]
        );
        assert_eq!(v.buttons, Some(["Continue".to_owned(), "Stop".to_owned()]));
        // no answer is not Stop: the command does not run
        let countdown = v.countdown.unwrap();
        assert!(
            countdown.contains("{0}") && !countdown.contains("Stop"),
            "{countdown}"
        );
        let ja = window(&req(), Lang::Ja, false).countdown.unwrap();
        assert!(ja.contains("{0}") && !ja.contains("やめる"), "{ja}");
        assert_eq!(v.status, None);
        assert_eq!(v.command_note, None);
        assert_eq!(
            v.footer,
            "Deny any confirmation screen that comes without this window."
        );
        assert_eq!(
            v.window_title,
            "ask-reason — Administrator rights (UAC). — restart the print spooler"
        );
        assert_eq!(v.header_title, "Administrator rights (UAC).");
        assert!(!v.test_mode);

        let mut tr = req();
        tr.test_window = true;
        let tv = window(&tr, Lang::En, false);
        assert!(tv.test_mode);
        assert_eq!(
            tv.window_title,
            "[TEST] ask-reason — Administrator rights (UAC). — restart the print spooler"
        );
    }

    #[test]
    fn after_continue_and_in_japanese() {
        let v = window(&req(), Lang::Ja, true);
        assert_eq!(v.subtitle, "Claude Code がこれから求めます");
        assert_eq!(v.reason_label, "理由 (Bash の説明から)");
        assert_eq!(v.ask, "管理者の権限 (UAC) を求めます。");
        assert_eq!(v.where_.as_deref(), Some("ふつう出る所: 画面の中央。"));
        assert!(
            v.caller
                .starts_with("呼び手: Claude Code (pid 4242) · 会話 1a2b3c4d…")
        );
        assert_eq!(v.buttons, None);
        assert_eq!(v.countdown, None);
        assert!(v.status.unwrap().starts_with("続けました"));
        assert_eq!(
            v.footer,
            "このウィンドウが出ていない確認の画面は拒否してください"
        );
    }

    #[test]
    fn no_reason_a_person_and_a_window_that_does_not_wait() {
        let mut r = req();
        r.reason = None;
        r.reason_source = None;
        r.wait = false;
        r.caller = Caller {
            agent: Agent::Person,
            pid: None,
            session: None,
            terminal: None,
        };
        r.place = Place {
            cwd: "C:\\work".into(),
            repo: None,
            branch: None,
            distro: None,
        };
        let v = window(&r, Lang::En, false);
        assert_eq!(v.reason, None);
        assert_eq!(v.no_reason, "No reason given");
        assert_eq!(v.reason_label, "Reason");
        assert_eq!(v.subtitle, "A command is about to ask you");
        assert_eq!(v.caller, "Asked by: Person");
        assert_eq!(v.buttons, None);
        assert_eq!(v.status, None);
        assert_eq!(v.chips.len(), 1);
        assert!(v.window_title.ends_with("— No reason given"));
        assert_eq!(window(&r, Lang::Ja, false).no_reason, "理由なし");
        assert_eq!(window(&r, Lang::Ja, false).caller, "呼び手: 人");
    }

    #[test]
    fn what_comes_from_outside_shows_what_it_holds() {
        let mut r = req();
        r.reason = Some("fix\u{202E}gnp.exe".into());
        r.command = "rm a\u{202E}txt.exe\nsecond line\u{1b}[2J".into();
        r.place.branch = Some("main\u{200B}".into());
        r.ask = Both::same("Sign\nin\u{2066}");
        let v = window(&r, Lang::En, false);
        assert_eq!(v.reason.as_deref(), Some("fix<U+202E>gnp.exe"));
        assert_eq!(v.command, "rm a<U+202E>txt.exe\nsecond line [2J");
        assert_eq!(v.chips[0].text, "o/app (main<U+200B>)");
        assert_eq!(v.ask, "Sign in<U+2066>");
    }

    #[test]
    fn a_detached_head_in_the_repository_chip() {
        let mut r = req();
        r.place.branch = Some("(detached 3f65cc8)".into());
        assert_eq!(chips(&r)[0].text, "o/app (detached 3f65cc8)");
    }

    #[test]
    fn a_cut_command_says_how_long_it_was() {
        let mut r = req();
        r.command = "x".repeat(100);
        r.command_chars = 5000;
        assert_eq!(
            window(&r, Lang::En, false).command_note.as_deref(),
            Some("5000 characters in all; the rest is cut")
        );
        assert_eq!(
            window(&r, Lang::Ja, false).command_note.as_deref(),
            Some("全体で 5000 字 (途中まで)")
        );
    }

    #[test]
    fn labels_of_the_reason() {
        assert_eq!(
            reason_label(Some(ReasonSource::AgySummary), Lang::En),
            "Reason (from Antigravity's summary)"
        );
        assert_eq!(
            reason_label(Some(ReasonSource::AgySummary), Lang::Ja),
            "理由 (Antigravity の要約から)"
        );
        assert_eq!(
            reason_label(Some(ReasonSource::PowershellDescription), Lang::Ja),
            "理由 (PowerShell の説明から)"
        );
        assert_eq!(reason_label(Some(ReasonSource::Command), Lang::Ja), "理由");
    }

    #[test]
    fn a_toast_in_three_lines() {
        let t = toast(&req(), Lang::En);
        assert_eq!(t.line1, "Administrator rights (UAC).");
        assert_eq!(t.line2, "restart the print spooler");
        assert_eq!(t.line3, "Claude Code · o/app (fix/spool)");
    }

    #[test]
    fn win_notify_lines_include_app_prefix_and_sanitize() {
        let mut r = req();
        r.reason = Some("restart\u{202E}spooler".into());
        let lines = win_notify_lines(&r, Lang::En);
        assert_eq!(
            lines,
            vec![
                "ask-reason — Administrator rights (UAC).",
                "restart<U+202E>spooler",
                "Claude Code · o/app (fix/spool)",
            ]
        );
        let ja = win_notify_lines(&r, Lang::Ja);
        assert_eq!(ja[0], "ask-reason — 管理者の権限 (UAC) を求めます。");
    }
}
