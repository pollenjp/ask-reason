//! Adapted from op-reason (crates/op-reason-core/src/hook/detect.rs).
//!
//! The program a simple command runs once wrappers, environment runners and shells' `-c` strings are looked through,
//! and the wrappers on the way (a rule may name one: Windows' `sudo`, `gsudo`).

use super::{Dialect, Word, program_name, sh};

/// What a simple command runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// The program is the word at this index, its arguments follow.
    At(usize),
    /// A command string run by a shell (`bash -c '…'`, `eval …`, `pwsh -c '…'`, `flock … -c '…'`).
    Text(String, Dialect),
    /// Nothing that can be seen: no words, a program made of expansions.
    Nothing,
}

fn is_name_value(v: &str) -> bool {
    sh::assignment(v).is_some()
}

/// The index of the first word from `i` that is not an option of a wrapper: words that start with `-` are skipped,
/// and the word after one of `valued` too; `--` ends the options.
fn skip_options(words: &[Word], mut i: usize, valued: &[&str]) -> usize {
    while let Some(w) = words.get(i) {
        let v = w.value.as_str();
        if v == "--" {
            return i + 1;
        }
        if !v.starts_with('-') || v == "-" {
            break;
        }
        i += if valued.contains(&v) { 2 } else { 1 };
    }
    i
}

/// Skips `NAME=VALUE` words (of `env` and `sudo`).
fn skip_assignments(words: &[Word], mut i: usize) -> usize {
    while words.get(i).is_some_and(|w| is_name_value(&w.value)) {
        i += 1;
    }
    i
}

/// The literal values of `words`, joined by spaces, when all are literal.
fn joined(words: &[Word]) -> Option<String> {
    words
        .iter()
        .map(|w| w.literal.then_some(w.value.as_str()))
        .collect::<Option<Vec<_>>>()
        .map(|v| v.join(" "))
}

/// PowerShell's options that take a value (before `-Command`).
const PWSH_VALUED: &[&str] = &[
    "-executionpolicy",
    "-ep",
    "-ex",
    "-workingdirectory",
    "-wd",
    "-configurationname",
    "-config",
    "-outputformat",
    "-of",
    "-o",
    "-inputformat",
    "-if",
    "-in",
    "-windowstyle",
    "-w",
    "-settingsfile",
    "-custompipename",
    "-version",
    "-v",
    "-psconsolefile",
];

/// The command text of `pwsh` or `powershell` (the words from `i`, after the program): the words after `-Command` (or
/// an abbreviation of it), joined. Windows PowerShell (`powershell`) also takes the rest of its line as the command when
/// a word that is not an option comes first; PowerShell 7 (`pwsh`) takes it as a script file.
fn powershell_text(words: &[Word], i: usize, windows_powershell: bool) -> Resolved {
    let mut k = i;
    while let Some(w) = words.get(k) {
        let v = w.value.to_ascii_lowercase();
        if v.len() >= 2 && "-command".starts_with(&v) {
            return match joined(words.get(k + 1..).unwrap_or(&[])) {
                Some(text) if !text.is_empty() => Resolved::Text(text, Dialect::Ps),
                _ => Resolved::Nothing,
            };
        }
        if v.len() >= 2 && ("-file".starts_with(&v) || "-encodedcommand".starts_with(&v)) {
            return Resolved::Nothing;
        }
        if v.starts_with('-') {
            k += if PWSH_VALUED.contains(&v.as_str()) {
                2
            } else {
                1
            };
            continue;
        }
        if windows_powershell {
            return match joined(words.get(k..).unwrap_or(&[])) {
                Some(text) if !text.is_empty() => Resolved::Text(text, Dialect::Ps),
                _ => Resolved::Nothing,
            };
        }
        return Resolved::Nothing;
    }
    Resolved::Nothing
}

/// The parameters of Start-Process that take no value.
const START_PROCESS_SWITCHES: &[&str] = &[
    "-wait",
    "-passthru",
    "-nonewwindow",
    "-usenewenvironment",
    "-loaduserprofile",
];

/// The index of the program that Start-Process starts (its words from `i`): the value of `-FilePath` (`-Path`, `-PSPath`,
/// or a prefix of `-FilePath`), else the first word that is not a parameter or a parameter's value.
fn start_process_target(words: &[Word], mut i: usize) -> Option<usize> {
    while let Some(w) = words.get(i) {
        if !w.literal {
            return None;
        }
        let v = w.value.to_ascii_lowercase();
        if !v.starts_with('-') || v.len() < 2 {
            return Some(i);
        }
        let name = v.split(':').next().unwrap_or(&v);
        let file = (name.len() >= 3 && "-filepath".starts_with(name))
            || name == "-path"
            || name == "-pspath";
        if file {
            return if v.contains(':') {
                None
            } else {
                words.get(i + 1).map(|_| i + 1)
            };
        }
        i += if START_PROCESS_SWITCHES.contains(&name) || v.contains(':') {
            1
        } else {
            2
        };
    }
    None
}

/// What the simple command `words` runs, looking from `from` through leading assignments, wrappers, environment
/// runners and shells' command strings; and the indexes of the wrappers looked through, in order.
pub fn resolve(words: &[Word], from: usize) -> (Vec<usize>, Resolved) {
    let mut wrappers = Vec::new();
    let mut i = from;
    for _ in 0..16 {
        while words.get(i).is_some_and(|w| w.assign.is_some()) {
            i += 1;
        }
        let Some(w) = words.get(i) else {
            return (wrappers, Resolved::Nothing);
        };
        if !w.literal {
            return (wrappers, Resolved::Nothing);
        }
        let next = |k: usize| words.get(i + k).map(|w| w.value.as_str());
        let name = program_name(&w.value);
        let at = i;
        i = match name.as_str() {
            "env" => skip_assignments(
                words,
                skip_options(
                    words,
                    i + 1,
                    &["-u", "--unset", "-C", "--chdir", "-S", "--split-string"],
                ),
            ),
            "sudo" => skip_assignments(
                words,
                skip_options(
                    words,
                    i + 1,
                    &[
                        "-u",
                        "-g",
                        "-h",
                        "-p",
                        "-C",
                        "-D",
                        "-r",
                        "-t",
                        "-U",
                        "-T",
                        "--user",
                        "--group",
                        "--host",
                        "--prompt",
                        "--chdir",
                        "--role",
                        "--type",
                        "--other-user",
                        "--close-from",
                        "--command-timeout",
                    ],
                ),
            ),
            "gsudo" => skip_options(words, i + 1, &["-u", "--user", "-d", "--direct"]),
            "doas" => skip_options(words, i + 1, &["-u", "-C"]),
            "nohup" | "chronic" | "builtin" | "unbuffer" | "setsid" => {
                skip_options(words, i + 1, &[])
            }
            "command" => {
                // `-v` and `-V` (also among other letters: `-pv`) look a command up
                let lookup = words[i + 1..]
                    .iter()
                    .take_while(|w| w.value.starts_with('-') && w.value != "--")
                    .any(|w| w.value.contains(['v', 'V']));
                if lookup {
                    return (wrappers, Resolved::Nothing);
                }
                skip_options(words, i + 1, &[])
            }
            "exec" => skip_options(words, i + 1, &["-a"]),
            "time" => skip_options(words, i + 1, &["-f", "--format", "-o", "--output"]),
            "nice" => skip_options(words, i + 1, &["-n", "--adjustment"]),
            "ionice" => skip_options(words, i + 1, &["-c", "--class", "-n", "--classdata"]),
            "stdbuf" => skip_options(
                words,
                i + 1,
                &["-i", "-o", "-e", "--input", "--output", "--error"],
            ),
            "timeout" => skip_options(words, i + 1, &["-s", "--signal", "-k", "--kill-after"]) + 1,
            "xargs" => skip_options(
                words,
                i + 1,
                &[
                    "-I",
                    "-L",
                    "-n",
                    "-P",
                    "-s",
                    "-d",
                    "-E",
                    "-a",
                    "--arg-file",
                    "--delimiter",
                    "--max-args",
                    "--max-procs",
                    "--max-chars",
                    "--max-lines",
                    "--eof",
                    "--process-slot-var",
                ],
            ),
            "watch" => skip_options(words, i + 1, &["-n", "--interval", "-q", "--equexit"]),
            "flock" => {
                let file = skip_options(
                    words,
                    i + 1,
                    &["-w", "--timeout", "-E", "--conflict-exit-code"],
                );
                match words.get(file + 1).map(|w| w.value.as_str()) {
                    Some("-c" | "--command") => {
                        wrappers.push(at);
                        return match words.get(file + 2) {
                            Some(c) if c.literal => {
                                (wrappers, Resolved::Text(c.value.clone(), Dialect::Sh))
                            }
                            _ => (wrappers, Resolved::Nothing),
                        };
                    }
                    _ => file + 1,
                }
            }
            "nix" if matches!(next(1), Some("develop" | "shell")) => {
                match words[i..]
                    .iter()
                    .position(|w| w.value == "--command" || w.value == "-c")
                {
                    Some(k) => i + k + 1,
                    None => return (wrappers, Resolved::At(at)),
                }
            }
            "uv" | "poetry" | "pipenv" if next(1) == Some("run") => skip_options(
                words,
                i + 2,
                &[
                    "--with",
                    "--with-editable",
                    "--with-requirements",
                    "--python",
                    "-p",
                    "--project",
                    "--directory",
                    "--package",
                    "--extra",
                    "--group",
                    "--env-file",
                    "--index",
                    "--default-index",
                    "--index-url",
                    "--extra-index-url",
                    "--find-links",
                    "-f",
                ],
            ),
            "bundle" if next(1) == Some("exec") => i + 2,
            "mise" if matches!(next(1), Some("exec" | "x")) => {
                match words[i..].iter().position(|w| w.value == "--") {
                    Some(k) => i + k + 1,
                    None => return (wrappers, Resolved::At(at)),
                }
            }
            "direnv" if next(1) == Some("exec") => i + 3,
            "bash" | "sh" | "zsh" | "dash" | "ksh" | "mksh" | "ash" => {
                // `-c` (alone or among other letters: `-lc`, `-ec`), then the command string; the value of `-o`
                // (`-o pipefail`, also at the end of a group: `-euo pipefail`) and of the rc file is skipped
                let mut k = i + 1;
                let mut command = false;
                while let Some(o) = words.get(k) {
                    let v = o.value.as_str();
                    let group = (v.starts_with('-') || v.starts_with('+')) && !v.starts_with("--");
                    if !(group || v.starts_with("--")) || v.len() < 2 || v == "--" {
                        break;
                    }
                    if group && v.contains('c') {
                        command = true;
                    }
                    let valued =
                        (group && v.ends_with(['o', 'O'])) || v == "--rcfile" || v == "--init-file";
                    k += if valued { 2 } else { 1 };
                }
                return match words.get(k) {
                    Some(c) if command && c.literal => {
                        wrappers.push(at);
                        (wrappers, Resolved::Text(c.value.clone(), Dialect::Sh))
                    }
                    _ => (wrappers, Resolved::At(at)),
                };
            }
            "eval" | "iex" | "invoke-expression" => {
                wrappers.push(at);
                let dialect = if name == "eval" {
                    Dialect::Sh
                } else {
                    Dialect::Ps
                };
                return match joined(words.get(i + 1..).unwrap_or(&[])) {
                    Some(text) => (wrappers, Resolved::Text(text, dialect)),
                    None => (wrappers, Resolved::Nothing),
                };
            }
            "cmd" => {
                // cmd.exe's switches, then `/c` or `/k` and the command line (read as Bash reads it: near enough for
                // the programs it names)
                let mut k = i + 1;
                while let Some(o) = words.get(k) {
                    let v = o.value.to_ascii_lowercase();
                    if v == "/c" || v == "/k" {
                        return match joined(words.get(k + 1..).unwrap_or(&[])) {
                            Some(text) if !text.is_empty() => {
                                wrappers.push(at);
                                (wrappers, Resolved::Text(text, Dialect::Sh))
                            }
                            _ => (wrappers, Resolved::At(at)),
                        };
                    }
                    if !v.starts_with('/') {
                        break;
                    }
                    k += 1;
                }
                return (wrappers, Resolved::At(at));
            }
            "start-process" | "saps" => {
                // PowerShell's Start-Process starts the program of `-FilePath` (or its first word without a name)
                match start_process_target(words, i + 1) {
                    Some(t) => {
                        wrappers.push(at);
                        return (wrappers, Resolved::At(t));
                    }
                    None => return (wrappers, Resolved::At(at)),
                }
            }
            "pwsh" | "powershell" => {
                return match powershell_text(words, i + 1, name == "powershell") {
                    Resolved::Text(text, d) => {
                        wrappers.push(at);
                        (wrappers, Resolved::Text(text, d))
                    }
                    _ => (wrappers, Resolved::At(at)),
                };
            }
            _ => return (wrappers, Resolved::At(i)),
        };
        wrappers.push(at);
    }
    (wrappers, Resolved::Nothing)
}

#[cfg(test)]
mod tests {
    use super::super::{ps, sh};
    use super::*;

    fn sh_resolve(src: &str) -> (Vec<String>, Option<String>) {
        let s = &sh::parse(src).unwrap()[0];
        let (wrappers, r) = resolve(&s.words, 0);
        let names = wrappers
            .iter()
            .map(|&i| program_name(&s.words[i].value))
            .collect();
        let target = match r {
            Resolved::At(i) => Some(program_name(&s.words[i].value)),
            Resolved::Text(t, _) => Some(format!("text: {t}")),
            Resolved::Nothing => None,
        };
        (names, target)
    }

    #[test]
    fn through_wrappers_runners_and_shells() {
        for (src, wrappers, target) in [
            ("gh auth login", vec![], "gh"),
            ("ASK_REASON='x' gh auth login", vec![], "gh"),
            ("env -u X FOO=1 az login", vec!["env"], "az"),
            ("sudo -u deploy gcloud auth login", vec!["sudo"], "gcloud"),
            ("timeout 30 aws sso login", vec!["timeout"], "aws"),
            ("timeout -k 5 30s gh auth refresh", vec!["timeout"], "gh"),
            ("nohup nice -n 5 az login", vec!["nohup", "nice"], "az"),
            ("command gh auth login", vec!["command"], "gh"),
            ("exec gh auth login", vec!["exec"], "gh"),
            (
                "nix develop path:./nix --command gh auth login",
                vec!["nix"],
                "gh",
            ),
            ("uv run --with x gh auth login", vec!["uv"], "gh"),
            ("mise exec -- gh auth login", vec!["mise"], "gh"),
            ("direnv exec . gh auth login", vec!["direnv"], "gh"),
            ("gsudo --user x net stop spooler", vec!["gsudo"], "net"),
            (
                "bash -c 'gh auth login'",
                vec!["bash"],
                "text: gh auth login",
            ),
            ("eval gh auth login", vec!["eval"], "text: gh auth login"),
            (
                "pwsh -NoProfile -Command 'Start-Process x -Verb RunAs'",
                vec!["pwsh"],
                "text: Start-Process x -Verb RunAs",
            ),
            (
                "powershell -ExecutionPolicy Bypass Start-Process x -Verb RunAs",
                vec!["powershell"],
                "text: Start-Process x -Verb RunAs",
            ),
        ] {
            let (w, t) = sh_resolve(src);
            assert_eq!(w, wrappers, "{src}");
            assert_eq!(t.as_deref(), Some(target), "{src}");
        }
    }

    #[test]
    fn cmd_bash_options_start_process_and_invoke_expression() {
        for (src, wrappers, target) in [
            ("cmd /c gsudo whoami", vec!["cmd"], "text: gsudo whoami"),
            (
                "cmd.exe /d /s /c \"gsudo net stop x\"",
                vec!["cmd"],
                "text: gsudo net stop x",
            ),
            (
                "bash -o pipefail -c 'gsudo whoami'",
                vec!["bash"],
                "text: gsudo whoami",
            ),
            (
                "bash -euo pipefail -c 'gh auth login'",
                vec!["bash"],
                "text: gh auth login",
            ),
            (
                "bash --rcfile x -c 'az login'",
                vec!["bash"],
                "text: az login",
            ),
        ] {
            let (w, t) = sh_resolve(src);
            assert_eq!(w, wrappers, "{src}");
            assert_eq!(t.as_deref(), Some(target), "{src}");
        }
        assert_eq!(sh_resolve("cmd").1.as_deref(), Some("cmd"));
        let ps_resolve = |src: &str| {
            let s = &ps::parse(src).unwrap()[0];
            let (wrappers, r) = resolve(&s.words, 0);
            let names: Vec<String> = wrappers
                .iter()
                .map(|&i| program_name(&s.words[i].value))
                .collect();
            let target = match r {
                Resolved::At(i) => Some(program_name(&s.words[i].value)),
                Resolved::Text(t, d) => Some(format!("{d:?}: {t}")),
                Resolved::Nothing => None,
            };
            (names, target)
        };
        assert_eq!(
            ps_resolve("Start-Process gsudo -ArgumentList 'net stop x'"),
            (vec!["start-process".to_owned()], Some("gsudo".to_owned()))
        );
        assert_eq!(
            ps_resolve("Start-Process -Wait -FilePath C:\\bin\\gsudo.exe -Verb RunAs"),
            (vec!["start-process".to_owned()], Some("gsudo".to_owned()))
        );
        assert_eq!(
            ps_resolve("saps -WindowStyle Hidden notepad"),
            (vec!["saps".to_owned()], Some("notepad".to_owned()))
        );
        assert_eq!(
            ps_resolve("iex 'gsudo whoami'"),
            (vec!["iex".to_owned()], Some("Ps: gsudo whoami".to_owned()))
        );
        assert_eq!(
            ps_resolve("Invoke-Expression \"az login\""),
            (
                vec!["invoke-expression".to_owned()],
                Some("Ps: az login".to_owned())
            )
        );
    }

    #[test]
    fn the_wrapper_itself_when_it_runs_nothing_visible() {
        assert_eq!(sh_resolve("bash deploy.sh").1.as_deref(), Some("bash"));
        assert_eq!(sh_resolve("pwsh -File x.ps1").1.as_deref(), Some("pwsh"));
        assert_eq!(sh_resolve("pwsh script.ps1").1.as_deref(), Some("pwsh"));
        assert_eq!(sh_resolve("nix develop").1.as_deref(), Some("nix"));
        assert_eq!(sh_resolve("command -v gh").1, None);
        assert_eq!(sh_resolve("$GH auth login").1, None);
    }

    #[test]
    fn powershell_call_operator_and_case() {
        let s = &ps::parse("& 'C:\\Program Files\\GitHub CLI\\GH.EXE' auth login").unwrap()[0];
        let (_, r) = resolve(&s.words, 0);
        assert_eq!(r, Resolved::At(0));
        assert_eq!(program_name(&s.words[0].value), "gh");
    }
}
