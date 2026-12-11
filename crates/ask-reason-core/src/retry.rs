//! Retries of a continued command. Another hook may put assignments of its variables in front of a command (op-reason
//! puts `export OPREASON_SSH_REASON='…' …; ` there), and Claude Code's auto mode does not run a call that a hook
//! rewrote: the agent runs the command again in that form. When the person has just chosen Continue for the command,
//! the hook hands that window to the retry instead of asking again (`app`). Only `OPREASON_` variables set to text
//! count: a command with any other difference is asked as usual.

use std::hash::{DefaultHasher, Hasher};

use crate::shell::Dialect;
use crate::shell::ps::SINGLE_QUOTES;

/// How long after Continue a call can be a retry (seconds).
pub const SECONDS: i64 = 120;

/// The start of the names of the variables that a retry may set in front of the command.
const NAME_START: &str = "OPREASON_";

/// The command behind the statements at the start of `command` that only set `OPREASON_` variables to text:
/// `export OPREASON_A='…' OPREASON_B=word; ` and `OPREASON_A='…' ` before a command in Bash, `$env:OPREASON_A = '…'; `
/// in PowerShell (without the blanks after them). `None` when there is no such statement. A value is text in single
/// quotes, or characters that no shell expands (no `$`, backquote or double quote).
pub fn behind_prefix(dialect: Dialect, command: &str) -> Option<&str> {
    let rest = match dialect {
        Dialect::Sh => sh(command),
        Dialect::Ps => ps(command),
    };
    (rest.len() < command.len()).then(|| blanks(rest))
}

/// A digest of `command` (its white space at the start ignored): what the note of a continued window keeps to know a
/// retry, instead of the command, which may hold secrets. The standard library's SipHash with fixed keys, twice: the
/// same in every run of one build (a note of another build only fails to match, and the retry is asked as usual).
pub fn digest(command: &str) -> String {
    let text = command.trim_start();
    let mut out = String::with_capacity(32);
    for half in [0u8, 1] {
        let mut h = DefaultHasher::new();
        h.write_u8(half);
        h.write(text.as_bytes());
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

fn blanks(s: &str) -> &str {
    s.trim_start_matches([' ', '\t'])
}

/// `OPREASON_` and more letters, digits or `_` at the start of `s` (`any_case`: in any case, as PowerShell reads
/// names): the rest after the name.
fn name(s: &str, any_case: bool) -> Option<&str> {
    let head = s.get(..NAME_START.len())?;
    let same = if any_case {
        head.eq_ignore_ascii_case(NAME_START)
    } else {
        head == NAME_START
    };
    if !same {
        return None;
    }
    let tail = &s[NAME_START.len()..];
    let end = tail
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(tail.len());
    (end > 0).then(|| &tail[end..])
}

/// A Bash assignment `OPREASON_…=value` at the start of `s`: the rest after it. The value is made of text in single
/// quotes, characters after a backslash and plain characters, up to a blank, `;` or the end.
fn sh_assignment(s: &str) -> Option<&str> {
    let mut rest = name(s, false)?.strip_prefix('=')?;
    loop {
        match rest.chars().next() {
            None | Some(' ' | '\t' | ';') => return Some(rest),
            Some('\'') => {
                let end = rest[1..].find('\'')?;
                rest = &rest[end + 2..];
            }
            Some('\\') => {
                let c = rest[1..].chars().next().filter(|c| *c != '\n')?;
                rest = &rest[1 + c.len_utf8()..];
            }
            Some(c) if c.is_ascii_alphanumeric() || "_.,:/@%+-=".contains(c) => rest = &rest[1..],
            Some(_) => return None,
        }
    }
}

/// `command` without its Bash statements in front: `export` with assignments and `;`, and assignments before a command.
fn sh(command: &str) -> &str {
    let mut rest = command;
    loop {
        let s = blanks(rest);
        if let Some(after) = s
            .strip_prefix("export")
            .filter(|a| a.starts_with([' ', '\t']))
        {
            let mut r = blanks(after);
            let mut any = false;
            while let Some(next) = sh_assignment(r) {
                any = true;
                r = blanks(next);
            }
            match r.strip_prefix(';') {
                Some(next) if any => {
                    rest = next;
                    continue;
                }
                _ => return rest,
            }
        }
        let mut r = s;
        while let Some(next) = sh_assignment(r) {
            let after = blanks(next);
            if after.len() == next.len() {
                // not followed by a command (`;` or the end)
                break;
            }
            r = after;
        }
        let command_follows =
            !r.is_empty() && !r.starts_with(['|', '&', ';', '<', '>', '(', ')', '\n', '\r']);
        if r.len() < s.len() && command_follows {
            rest = r;
        }
        return rest;
    }
}

/// A PowerShell string in single quotes at the start of `s` (any of its single-quote characters; two of them stand for
/// one): the rest after it.
fn ps_quoted(s: &str) -> Option<&str> {
    let mut chars = s.char_indices().peekable();
    let (_, open) = chars.next()?;
    if !SINGLE_QUOTES.contains(&open) {
        return None;
    }
    while let Some((i, c)) = chars.next() {
        if SINGLE_QUOTES.contains(&c) {
            match chars.peek() {
                Some((_, next)) if SINGLE_QUOTES.contains(next) => {
                    chars.next();
                }
                _ => return Some(&s[i + c.len_utf8()..]),
            }
        }
    }
    None
}

/// `$env:OPREASON_… = '…';` at the start of `s`: the rest after it.
fn ps_statement(s: &str) -> Option<&str> {
    const ENV: &str = "$env:";
    if !s.get(..ENV.len())?.eq_ignore_ascii_case(ENV) {
        return None;
    }
    let r = blanks(name(&s[ENV.len()..], true)?);
    let r = blanks(r.strip_prefix('=')?);
    let r = blanks(ps_quoted(r)?);
    r.strip_prefix(';')
}

/// `command` without its PowerShell statements in front.
fn ps(command: &str) -> &str {
    let mut rest = command;
    while let Some(next) = ps_statement(blanks(rest)) {
        rest = next;
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_reasons_prefixes_come_off() {
        for (dialect, command, behind) in [
            (
                Dialect::Sh,
                "export OPREASON_SSH_REASON='Deploy the site' OPREASON_SSH_REASON_SOURCE=bash-description; make deploy",
                "make deploy",
            ),
            (
                Dialect::Sh,
                r#"export OPREASON_SSH_REASON='it'\''s "$HOME" `id` $(id) \ ; & | > 日本' OPREASON_SSH_REASON_SOURCE=agy-summary; gsudo whoami"#,
                "gsudo whoami",
            ),
            (
                Dialect::Sh,
                "OPREASON_SSH_REASON='push it' OPREASON_X=a\\ b git push",
                "git push",
            ),
            (
                Dialect::Sh,
                "export OPREASON_A=1;export OPREASON_B=''; OPREASON_C=x  gsudo whoami",
                "gsudo whoami",
            ),
            (
                Dialect::Ps,
                "$env:OPREASON_SSH_REASON = 'Deploy it'; $env:OPREASON_SSH_REASON_SOURCE = 'powershell-description'; ./deploy.ps1",
                "./deploy.ps1",
            ),
            (
                Dialect::Ps,
                "$ENV:opreason_ssh_reason='it''s ‘’ ‛‚ ; $(x)';gsudo whoami",
                "gsudo whoami",
            ),
        ] {
            assert_eq!(behind_prefix(dialect, command), Some(behind), "{command}");
        }
    }

    #[test]
    fn other_statements_stay() {
        for (dialect, command) in [
            (Dialect::Sh, "gsudo whoami"),
            (Dialect::Sh, "export PATH=/tmp/x:$PATH; gsudo whoami"),
            (Dialect::Sh, "export OPREASON_A='x' PATH=/tmp; gsudo whoami"),
            (Dialect::Sh, "export OPREASON_A=\"$(id)\"; gsudo whoami"),
            (Dialect::Sh, "export OPREASON_A=$HOME; gsudo whoami"),
            (Dialect::Sh, "export OPREASON_A=`id`; gsudo whoami"),
            (Dialect::Sh, "export OPREASON_A='x' gsudo whoami"),
            (Dialect::Sh, "export OPREASON_A='unclosed; gsudo whoami"),
            (Dialect::Sh, "export -n OPREASON_A=1; gsudo whoami"),
            (Dialect::Sh, "export OPREASON_A; gsudo whoami"),
            (Dialect::Sh, "export OPREASON_=1; gsudo whoami"),
            (Dialect::Sh, "export opreason_a=1; gsudo whoami"),
            (Dialect::Sh, "OPREASON_A=1; gsudo whoami"),
            (Dialect::Sh, "OPREASON_A+=1 gsudo whoami"),
            (Dialect::Sh, "OPREASON_A=1"),
            (Dialect::Sh, "OPREASON_A=1 | gsudo whoami"),
            (Dialect::Sh, "OPREASON_A=1\ngsudo whoami"),
            (Dialect::Ps, "gsudo whoami"),
            (Dialect::Ps, "$env:PATH = 'C:\\x'; gsudo whoami"),
            (Dialect::Ps, "$env:OPREASON_A = \"$(whoami)\"; gsudo whoami"),
            (Dialect::Ps, "$env:OPREASON_A = 'x'"),
            (Dialect::Ps, "$env:OPREASON_A += 'x'; gsudo whoami"),
            (Dialect::Ps, "${env:OPREASON_A} = 'x'; gsudo whoami"),
            (Dialect::Ps, "$OPREASON_A = 'x'; gsudo whoami"),
        ] {
            assert_eq!(behind_prefix(dialect, command), None, "{command}");
        }
        // the statements that come off stop at the first other one
        assert_eq!(
            behind_prefix(Dialect::Ps, "$env:OPREASON_A = 'x' ; ; gsudo whoami"),
            Some("; gsudo whoami")
        );
        assert_eq!(
            behind_prefix(
                Dialect::Sh,
                "export OPREASON_A=1; export PATH=/x; gsudo whoami"
            ),
            Some("export PATH=/x; gsudo whoami")
        );
    }

    #[test]
    fn digests_tell_commands_apart() {
        assert_eq!(digest("gsudo whoami"), digest("  gsudo whoami"));
        assert_ne!(digest("gsudo whoami"), digest("gsudo whoami "));
        assert_ne!(digest("gsudo whoami"), digest("gsudo  whoami"));
        assert_eq!(digest("x").len(), 32);
        assert!(digest("x").bytes().all(|b| b.is_ascii_hexdigit()));
    }
}
