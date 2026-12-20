//! The programs that a command visibly runs, as an agent's shell tool would run it: the simple commands of the text
//! ([`sh`] for Bash, [`ps`] for PowerShell), and through wrappers, environment runners and shells' command strings
//! ([`resolve`]). Words in quotes, here-documents, comments and arguments are not programs. What a script runs is not
//! seen.
//!
//! The types and [`program_name`] are adapted from op-reason (crates/op-reason-core/src/hook/mod.rs and config.rs).

pub mod ps;
pub mod resolve;
pub mod sh;

/// The deepest nesting the lexers and the resolution follow (substitutions, `-c` strings, wrappers).
pub const DEPTH_MAX: usize = 64;

/// A word of a simple command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// The word with its quotes and escapes taken off (an expansion leaves nothing).
    pub value: String,
    /// No expansion in it: `value` is what the program gets.
    pub literal: bool,
    /// The word as written.
    pub raw: String,
    /// Bash: the length of `NAME=` (or `NAME+=`) when the word starts with an assignment.
    pub assign: Option<usize>,
    /// Its bytes in the command, when it is part of the command's own text (not inside a string parsed as a command of
    /// its own, nor inside backquotes).
    pub span: Option<(usize, usize)>,
}

/// A simple command: its words, redirections taken out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Simple {
    pub words: Vec<Word>,
}

/// The shell of a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialect {
    /// Bash (or zsh; Git Bash on Windows).
    Sh,
    /// PowerShell.
    Ps,
}

impl Dialect {
    /// The simple commands of `command` in this shell (`None`: the lexer cannot follow it).
    pub fn parse(self, command: &str) -> Option<Vec<Simple>> {
        match self {
            Dialect::Sh => sh::parse(command),
            Dialect::Ps => ps::parse(command),
        }
    }

    fn parse_at(self, text: &str, depth: usize) -> Option<Vec<Simple>> {
        match self {
            Dialect::Sh => sh::parse_at(text, false, depth),
            Dialect::Ps => ps::parse_at(text, false, depth),
        }
    }
}

/// Whether `word` is a scoped npm package name (`@scope/pkg`, without another path separator).
pub(crate) fn is_scoped_npm_package(word: &str) -> bool {
    let Some(rest) = word.strip_prefix('@') else {
        return false;
    };
    let Some((scope, pkg)) = rest.split_once('/') else {
        return false;
    };
    !scope.is_empty() && !pkg.is_empty() && !scope.contains('\\') && !pkg.contains(['/', '\\'])
}

/// A command's name as rules compare it: its file name in lowercase, without `.exe`.
/// Scoped npm package names (`@scope/pkg`) are kept intact in lowercase.
pub fn program_name(word: &str) -> String {
    if is_scoped_npm_package(word) {
        return word.to_lowercase();
    }
    let file = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let lower = file.to_lowercase();
    match lower.strip_suffix(".exe") {
        Some(stem) => stem.to_owned(),
        None => lower,
    }
}

/// A command's file name in lowercase, `.exe` kept (for rules that name `sudo.exe`).
/// Scoped npm package names (`@scope/pkg`) are kept intact in lowercase.
pub fn file_name(word: &str) -> String {
    if is_scoped_npm_package(word) {
        return word.to_lowercase();
    }
    word.rsplit(['/', '\\'])
        .next()
        .unwrap_or(word)
        .to_lowercase()
}

/// One program that the command visibly runs, with the words after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    /// The program word (its value).
    pub program: String,
    /// The words after it.
    pub args: Vec<Word>,
    /// The shell it is read in.
    pub dialect: Dialect,
    /// The top-level simple command it came from (its index in [`Dialect::parse`]'s list).
    pub top: usize,
    /// Bash: the assignments right before the program (`ASK_REASON='…' gh auth login`).
    pub assignments: Vec<Word>,
}

/// Every program that `command` visibly runs in `dialect`, in the order of the simple commands, each wrapper before the
/// command it runs (`sudo gh auth login` gives `sudo`, then `gh`). `None` when the lexer cannot follow the command.
pub fn invocations(dialect: Dialect, command: &str) -> Option<Vec<Invocation>> {
    let simples = dialect.parse(command)?;
    let mut out = Vec::new();
    for (top, s) in simples.iter().enumerate() {
        walk(&s.words, dialect, top, 0, &mut out);
    }
    Some(out)
}

/// The programs that a program and its arguments (`run -- <command…>`) visibly run: the program, and through wrappers and
/// shells' command strings what it runs.
pub fn argv_invocations(argv: &[String]) -> Vec<Invocation> {
    let words: Vec<Word> = argv
        .iter()
        .map(|a| Word {
            value: a.clone(),
            literal: true,
            raw: a.clone(),
            assign: None,
            span: None,
        })
        .collect();
    let mut out = Vec::new();
    walk(&words, Dialect::Sh, 0, 0, &mut out);
    out
}

fn walk(words: &[Word], dialect: Dialect, top: usize, depth: usize, out: &mut Vec<Invocation>) {
    if depth > DEPTH_MAX {
        return;
    }
    let (wrappers, resolved) = resolve::resolve(words, 0);
    let assignments = |at: usize| -> Vec<Word> {
        let mut k = at;
        while k > 0 && words[k - 1].assign.is_some() {
            k -= 1;
        }
        words[k..at].to_vec()
    };
    for &i in &wrappers {
        out.push(Invocation {
            program: words[i].value.clone(),
            args: words[i + 1..].to_vec(),
            dialect,
            top,
            assignments: assignments(i),
        });
    }
    match resolved {
        resolve::Resolved::At(i) => out.push(Invocation {
            program: words[i].value.clone(),
            args: words[i + 1..].to_vec(),
            dialect,
            top,
            assignments: assignments(i),
        }),
        resolve::Resolved::Named(program, args_from) => out.push(Invocation {
            program,
            args: words.get(args_from..).unwrap_or(&[]).to_vec(),
            dialect,
            top,
            assignments: Vec::new(),
        }),
        resolve::Resolved::Text(text, d) => {
            if let Some(inner) = d.parse_at(&text, depth + 1) {
                for s in &inner {
                    walk(&s.words, d, top, depth + 1, out);
                }
            }
        }
        resolve::Resolved::Nothing => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn programs(d: Dialect, src: &str) -> Vec<String> {
        invocations(d, src)
            .unwrap()
            .iter()
            .map(|i| program_name(&i.program))
            .collect()
    }

    #[test]
    fn names_as_rules_compare_them() {
        assert_eq!(program_name("/usr/bin/gh"), "gh");
        assert_eq!(program_name(r"C:\Tools\GSUDO.EXE"), "gsudo");
        assert_eq!(program_name("sudo.exe"), "sudo");
        assert_eq!(program_name("@playwright/cli"), "@playwright/cli");
        assert_eq!(program_name("@Playwright/CLI"), "@playwright/cli");
        assert_eq!(program_name("/usr/bin/@playwright/cli"), "cli");
        assert_eq!(file_name(r"C:\Windows\System32\sudo.exe"), "sudo.exe");
        assert_eq!(file_name("Start-Process"), "start-process");
        assert_eq!(file_name("@playwright/cli"), "@playwright/cli");
    }

    #[test]
    fn wrappers_and_what_they_run() {
        assert_eq!(
            programs(Dialect::Sh, "sudo -u me gh auth login"),
            vec!["sudo", "gh"]
        );
        assert_eq!(
            programs(
                Dialect::Sh,
                "timeout 30 nix develop path:./nix --command az login"
            ),
            vec!["timeout", "nix", "az"]
        );
        assert_eq!(
            programs(Dialect::Sh, "bash -c 'cd x && gcloud auth login'"),
            vec!["bash", "cd", "gcloud"]
        );
        assert_eq!(
            programs(
                Dialect::Sh,
                "bash /path/to/playwright-cli.sh attach --extension=chrome"
            ),
            vec!["bash", "playwright-cli.sh"]
        );
        assert_eq!(
            programs(
                Dialect::Sh,
                "pwsh -NoProfile -Command 'Start-Process x -Verb RunAs'"
            ),
            vec!["pwsh", "start-process", "x"]
        );
        assert_eq!(
            programs(
                Dialect::Ps,
                "powershell -NoProfile -ExecutionPolicy Bypass -File 'C:\\path\\playwright-cli.ps1' attach --extension=chrome"
            ),
            vec!["powershell", "playwright-cli.ps1"]
        );
        assert_eq!(
            programs(
                Dialect::Sh,
                "npx -y @playwright/cli@0.1.0 attach --extension=chrome"
            ),
            vec!["npx", "@playwright/cli"]
        );
        assert_eq!(
            programs(Dialect::Ps, "gsudo net stop spooler"),
            vec!["gsudo", "net"]
        );
    }

    #[test]
    fn assignments_and_the_top_level_command() {
        let inv = invocations(Dialect::Sh, "cd /w && ASK_REASON='sign in' gh auth login").unwrap();
        let gh = inv.iter().find(|i| i.program == "gh").unwrap();
        assert_eq!(gh.top, 1);
        assert_eq!(gh.assignments.len(), 1);
        assert_eq!(gh.assignments[0].value, "ASK_REASON=sign in");
        assert_eq!(gh.args[0].value, "auth");
    }

    #[test]
    fn the_arguments_of_run() {
        let v = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let names = |argv: &[&str]| {
            argv_invocations(&v(argv))
                .iter()
                .map(|i| program_name(&i.program))
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&["gh", "auth", "login"]), vec!["gh"]);
        assert_eq!(
            names(&["sudo.exe", "net", "stop", "x"]),
            vec!["sudo", "net"]
        );
        assert_eq!(
            names(&["powershell", "-Command", "Start-Process x -Verb RunAs"]),
            vec!["powershell", "start-process", "x"]
        );
        assert_eq!(names(&["env", "A=1 B", "az", "login"]), vec!["env", "az"]);
    }

    #[test]
    fn quotes_comments_and_heredocs_run_nothing() {
        assert!(programs(Dialect::Sh, "echo 'gh auth login' # gsudo x").eq(&["echo"]));
        assert!(programs(Dialect::Sh, "cat <<'EOF'\ngsudo x\nEOF").eq(&["cat"]));
        assert!(
            programs(Dialect::Ps, "'gsudo x'; Write-Output \"az login\"").eq(&["write-output"])
        );
        assert_eq!(invocations(Dialect::Sh, "echo 'x"), None);
    }
}
