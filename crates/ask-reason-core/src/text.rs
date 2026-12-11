//! Texts as ask-reason shows and records them: reasons on one line, commands with their lines, both with the characters
//! that are not drawn as themselves made visible ([`crate::invisible`]), and cut to a length.
//!
//! [`normalize`] and [`clip`] are adapted from op-reason (crates/op-reason-core/src/args.rs).

use crate::invisible;

/// The longest reason kept (characters); a longer one is cut with `…`.
pub const REASON_MAX: usize = 500;
/// The longest command handed to a window (characters); the window shows how long the whole command was.
pub const COMMAND_MAX: usize = 2000;
/// The longest command kept in a record (characters).
pub const LOG_COMMAND_MAX: usize = 4000;

/// A text as one line: control characters (newline, tab, escape, …), U+2028 and U+2029 become spaces, runs of spaces
/// fold into one, spaces at both ends go, and the characters that change the direction of text or are not drawn become
/// their code points, `<U+202E>`, so that a reason cannot read as something else in a window, a toast or the log.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_space = true;
    for c in text.chars() {
        if c == ' ' || invisible::is_break(c) {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else if invisible::is_invisible(c) {
            out.push_str(&invisible::mark(c));
            last_space = false;
        } else {
            out.push(c);
            last_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Cuts text longer than `n` characters and appends `ellipsis`.
pub fn clip(text: &str, n: usize, ellipsis: &str) -> String {
    match text.char_indices().nth(n) {
        Some((at, _)) => format!("{}{ellipsis}", &text[..at]),
        None => text.to_string(),
    }
}

/// A reason as it is shown and recorded: [`normalize`]d and cut to [`REASON_MAX`] characters. `None` when nothing is
/// left.
pub fn reason(text: &str) -> Option<String> {
    let r = clip(&normalize(text), REASON_MAX, "…");
    (!r.is_empty()).then_some(r)
}

/// A command as the window shows it: its lines kept (`\r\n` and `\r` as `\n`), a tab as a space, every other control
/// character and U+2028, U+2029 as a space, and the invisible characters as their code points. Trailing blank lines go.
pub fn command_lines(text: &str) -> String {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::with_capacity(unified.len());
    for c in unified.chars() {
        if c == '\n' {
            out.push('\n');
        } else if invisible::is_break(c) {
            out.push(' ');
        } else if invisible::is_invisible(c) {
            out.push_str(&invisible::mark(c));
        } else {
            out.push(c);
        }
    }
    out.trim_end_matches([' ', '\n']).to_owned()
}

/// The number of characters of a text.
pub fn chars(text: &str) -> usize {
    text.chars().count()
}

/// Program arguments as one line that reads like a shell command: each argument as it is when it is made only of
/// `[A-Za-z0-9_./:=@%+,*?\\-]`, otherwise in single quotes (a `'` inside as `'\''`); the program by its full name.
pub fn join_args(args: &[String]) -> String {
    let mut out = String::new();
    for (i, a) in args.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let plain = !a.is_empty()
            && a.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_./:=@%+,*?-\\".contains(&b));
        if plain {
            out.push_str(a);
        } else {
            out.push('\'');
            out.push_str(&a.replace('\'', r"'\''"));
            out.push('\'');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_one_visible_line() {
        assert_eq!(normalize("  sign in\n to  gh\t "), "sign in to gh");
        assert_eq!(normalize("fix\u{202E}gnp"), "fix<U+202E>gnp");
        assert_eq!(normalize("a\u{2028}b\u{85}c"), "a b c");
        assert_eq!(reason(" \n\t "), None);
        assert_eq!(reason("x").as_deref(), Some("x"));
        let long = "あ".repeat(REASON_MAX + 10);
        let r = reason(&long).unwrap();
        assert_eq!(r.chars().count(), REASON_MAX + 1);
        assert!(r.ends_with('…'));
    }

    #[test]
    fn clip_counts_characters() {
        assert_eq!(clip("abcdef", 3, "…"), "abc…");
        assert_eq!(clip("日本語", 3, "…"), "日本語");
        assert_eq!(clip("日本語です", 2, "…"), "日本…");
    }

    #[test]
    fn a_command_keeps_its_lines_and_shows_what_it_holds() {
        assert_eq!(
            command_lines("gh auth login \\\r\n  --web\r\n\r\n"),
            "gh auth login \\\n  --web"
        );
        assert_eq!(command_lines("a\tb\u{1b}[2Jc"), "a b [2Jc");
        assert_eq!(command_lines("rm x\u{202E}txt.exe"), "rm x<U+202E>txt.exe");
        assert_eq!(command_lines("a\u{2029}b"), "a b");
        assert_eq!(chars("日本 x"), 4);
    }

    #[test]
    fn arguments_read_like_a_shell_command() {
        let v = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(join_args(&v(&["gh", "auth", "login"])), "gh auth login");
        assert_eq!(
            join_args(&v(&["C:\\bin\\gsudo.exe", "net stop", "it's", ""])),
            r"C:\bin\gsudo.exe 'net stop' 'it'\''s' ''"
        );
    }
}
