//! The reason of a call, from where it was given: `--reason` and `ASK_REASON` for `run` and `show`; for the hook,
//! `ASK_REASON` written in the command (`ASK_REASON='…' <command>` in Bash, `$env:ASK_REASON = '…'` in PowerShell),
//! else the description of the tool call. The hook reads the command and never changes it.

use crate::request::ReasonSource;
use crate::shell::{Dialect, Invocation, Word};
use crate::text;

/// The variable of the reason.
pub const ENV_REASON: &str = "ASK_REASON";

/// The value of `ASK_REASON=…` in a Bash word: what follows `=` (its quotes off when it is literal, as written when it
/// holds an expansion, which the hook cannot know).
fn assigned(w: &Word) -> Option<String> {
    let len = w.assign?;
    let name = w.raw.get(..len)?;
    if name != format!("{ENV_REASON}=") {
        return None;
    }
    if w.literal {
        w.value.get(len..).map(str::to_owned)
    } else {
        w.raw.get(len..).map(str::to_owned)
    }
}

/// The reason a top-level simple command sets for the commands after it: Bash `ASK_REASON=…` alone or after
/// `export`, `declare -x` or `typeset -x`; PowerShell `$env:ASK_REASON = …` (any case).
fn set_by(dialect: Dialect, words: &[Word]) -> Option<String> {
    match dialect {
        Dialect::Sh => {
            let first = words.first()?;
            if words.iter().all(|w| w.assign.is_some()) {
                return words.iter().rev().find_map(assigned);
            }
            if matches!(first.value.as_str(), "export" | "declare" | "typeset") {
                return words[1..].iter().rev().find_map(assigned);
            }
            None
        }
        Dialect::Ps => {
            let name = words.first()?.raw.to_ascii_lowercase();
            if name != format!("$env:{}", ENV_REASON.to_ascii_lowercase())
                || words.get(1)?.raw != "="
            {
                return None;
            }
            let v = words.get(2)?;
            Some(if v.literal {
                v.value.clone()
            } else {
                v.raw.clone()
            })
        }
    }
}

/// The reason written in `command` for the invocation `invs[k]`: an `ASK_REASON=` right before it or before a wrapper
/// that runs it (Bash), else the last that a top-level command before it set. `None` when there is none (or it is
/// empty).
pub fn from_command(
    dialect: Dialect,
    command: &str,
    invs: &[Invocation],
    k: usize,
) -> Option<String> {
    let inv = invs.get(k)?;
    let own = inv.assignments.iter().rev().find_map(assigned).or_else(|| {
        invs[..k]
            .iter()
            .rev()
            .filter(|w| w.top == inv.top)
            .find_map(|w| w.assignments.iter().rev().find_map(assigned))
    });
    if let Some(r) = own.and_then(|r| text::reason(&r)) {
        return Some(r);
    }
    let simples = dialect.parse(command)?;
    simples
        .iter()
        .take(inv.top)
        .filter_map(|s| set_by(dialect, &s.words))
        .next_back()
        .and_then(|r| text::reason(&r))
}

/// Whether `command` mentions `ASK_REASON` as a word (any case in PowerShell): the agent gave a reason somewhere the
/// hook may not follow, or does something with the variable.
pub fn mentions(command: &str, dialect: Dialect) -> bool {
    let (hay, needle) = match dialect {
        Dialect::Sh => (command.to_owned(), ENV_REASON.to_owned()),
        Dialect::Ps => (
            command.to_ascii_lowercase(),
            ENV_REASON.to_ascii_lowercase(),
        ),
    };
    let mut from = 0;
    while let Some(at) = hay.get(from..).and_then(|h| h.find(&needle)) {
        let start = from + at;
        let end = start + needle.len();
        let before = start
            .checked_sub(1)
            .and_then(|i| hay.as_bytes().get(i))
            .copied()
            .unwrap_or(b' ');
        let after = hay.as_bytes().get(end).copied().unwrap_or(b' ');
        let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if !word(before) && !word(after) {
            return true;
        }
        from = end;
    }
    false
}

/// The reason and its source for `run` and `show`: `--reason`, else `ASK_REASON` of the environment.
pub fn given(option: Option<&str>, env: Option<&str>) -> (Option<String>, Option<ReasonSource>) {
    if let Some(r) = option.and_then(text::reason) {
        return (Some(r), Some(ReasonSource::Option));
    }
    if let Some(r) = env.and_then(text::reason) {
        return (Some(r), Some(ReasonSource::Env));
    }
    (None, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::{invocations, program_name};

    fn reason_for(d: Dialect, command: &str, program: &str) -> Option<String> {
        let invs = invocations(d, command).unwrap();
        let k = invs
            .iter()
            .position(|i| program_name(&i.program) == program)
            .unwrap();
        from_command(d, command, &invs, k)
    }

    #[test]
    fn bash_assignments_before_the_command() {
        let sh = |c: &str| reason_for(Dialect::Sh, c, "gh");
        assert_eq!(
            sh("ASK_REASON='push the fix: gh needs a new token' gh auth login").as_deref(),
            Some("push the fix: gh needs a new token")
        );
        assert_eq!(
            sh("cd /w && ASK_REASON=\"sign in\" gh auth login").as_deref(),
            Some("sign in")
        );
        assert_eq!(
            sh("ASK_REASON='as root' timeout 60 gh auth login").as_deref(),
            Some("as root"),
            "on a wrapper"
        );
        assert_eq!(
            sh("ASK_REASON='inner' bash -c 'gh auth login'").as_deref(),
            Some("inner"),
            "on the shell that runs it"
        );
        assert_eq!(
            sh("export ASK_REASON='exported'; gh auth login").as_deref(),
            Some("exported")
        );
        assert_eq!(
            sh("ASK_REASON='set'\ngh auth login").as_deref(),
            Some("set")
        );
        assert_eq!(
            sh("ASK_REASON=\"for $USER\" gh auth login").as_deref(),
            Some("\"for $USER\""),
            "an expansion: as written"
        );
        assert_eq!(sh("gh auth login"), None);
        assert_eq!(sh("ASK_REASON= gh auth login"), None, "empty");
        assert_eq!(
            sh("gh auth login; export ASK_REASON='late'"),
            None,
            "after the command"
        );
        assert_eq!(
            sh("ASK_REASON2='x' gh auth login"),
            None,
            "another variable"
        );
    }

    #[test]
    fn powershell_environment_assignments() {
        let ps = |c: &str| reason_for(Dialect::Ps, c, "gsudo");
        assert_eq!(
            ps("$env:ASK_REASON = 'restart the print spooler'; gsudo net stop spooler").as_deref(),
            Some("restart the print spooler")
        );
        assert_eq!(
            ps("$Env:ask_reason=\"x y\"\ngsudo whoami").as_deref(),
            Some("x y")
        );
        assert_eq!(ps("gsudo whoami"), None);
    }

    #[test]
    fn reasons_are_normalized() {
        assert_eq!(
            reason_for(
                Dialect::Sh,
                "ASK_REASON=$'a\\nb\\u202e' gh auth login",
                "gh"
            )
            .as_deref(),
            Some("a bu202e")
        );
        assert_eq!(
            reason_for(
                Dialect::Sh,
                "ASK_REASON='fix\u{202E}gnp' gh auth login",
                "gh"
            )
            .as_deref(),
            Some("fix<U+202E>gnp")
        );
    }

    #[test]
    fn mentions_as_a_word() {
        assert!(mentions("ASK_REASON='x' gh auth login", Dialect::Sh));
        assert!(mentions("echo $ASK_REASON", Dialect::Sh));
        assert!(!mentions("MY_ASK_REASON=x gh", Dialect::Sh));
        assert!(!mentions("ASK_REASONS=x gh", Dialect::Sh));
        assert!(mentions("$env:ask_reason = 'x'", Dialect::Ps));
        assert!(!mentions("$env:ask_reason = 'x'", Dialect::Sh));
    }

    #[test]
    fn given_reasons() {
        assert_eq!(
            given(Some(" a \n b "), Some("env")),
            (Some("a b".into()), Some(ReasonSource::Option))
        );
        assert_eq!(
            given(Some("  "), Some("env")),
            (Some("env".into()), Some(ReasonSource::Env))
        );
        assert_eq!(given(None, None), (None, None));
    }
}
