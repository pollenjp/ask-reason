//! Adapted from op-reason (crates/op-reason-core/src/ssh/shell.rs).
//!
//! Masking the values of secrets in a command before the window, the toast and the log show it: the value of an option
//! that names a secret (`--password`, `--token`, … see [`SECRET_OPTIONS`]) and the value of `name=value` become `***`,
//! word by word as a POSIX shell splits the line (quotes, escapes, operators), also inside a shell's `-c` string, the
//! words of `eval`, ssh's remote command and the command of `cmd /c` or `pwsh -Command`, however deep they are wrapped;
//! the rest of the line stays as it was written. A value covers what is glued to it, and a line whose quote does not
//! close is masked from the first word that could hold a value to its end: more is masked than needed rather than a
//! value shown.

use std::ops::Range;

/// What a masked value becomes.
const MASK: &str = "***";

/// How deep a command line inside command lines is read; a word deeper than that, holding blanks, is masked whole.
const DEPTH: usize = 8;

/// Where a character of a word's value was: outside quotes, in single quotes, in double quotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quote {
    Out,
    Single,
    Double,
}

/// One character of a word's value: where it is in the value, and where it was in the text (it is as long there) and in
/// which quotes.
#[derive(Debug, Clone, Copy)]
struct At {
    value: usize,
    text: usize,
    len: usize,
    quote: Quote,
}

/// A word as a POSIX shell splits a line: where it is in the text (quotes included), its value (quotes and escapes taken
/// off), and where each character of the value came from.
#[derive(Debug, Clone)]
struct Word {
    span: Range<usize>,
    value: String,
    at: Vec<At>,
    /// An operator outside quotes (a command line only).
    op: bool,
}

/// The characters between words: in a command line (`line`) blanks (space, tab, newline), as a shell reads it; in other
/// text spaces only, so that a tab or a newline stays a character of a value.
fn is_sep(c: char, line: bool) -> bool {
    if line {
        matches!(c, ' ' | '\t' | '\n')
    } else {
        c == ' '
    }
}

fn has_sep(s: &str, line: bool) -> bool {
    s.chars().any(|c| is_sep(c, line))
}

/// The characters that end a word outside quotes and make words of their own (`;`, `&&`, `||`, `|`, `(`, `)`).
fn is_operator(c: char) -> bool {
    matches!(c, ';' | '&' | '|' | '(' | ')')
}

/// The words of `text`, and where the word whose quote does not close starts (`None` when every quote closes). In a
/// command line (`line`) an operator outside quotes is a word of its own: a run of `;`, `&` and `|`, or one `(` or `)`.
/// A backslash before a newline joins the lines (a word of nothing else is no word).
fn words(text: &str, line: bool) -> (Vec<Word>, Option<usize>) {
    let mut out = Vec::new();
    let mut it = text.char_indices().peekable();
    loop {
        while it.next_if(|&(_, c)| is_sep(c, line)).is_some() {}
        let Some(&(start, first)) = it.peek() else {
            return (out, None);
        };
        if line && is_operator(first) {
            it.next();
            let mut end = start + first.len_utf8();
            if !matches!(first, '(' | ')') {
                while let Some((j, c)) = it.next_if(|&(_, c)| matches!(c, ';' | '&' | '|')) {
                    end = j + c.len_utf8();
                }
            }
            let value = text[start..end].to_owned();
            let at = value
                .char_indices()
                .map(|(k, c)| At {
                    value: k,
                    text: start + k,
                    len: c.len_utf8(),
                    quote: Quote::Out,
                })
                .collect();
            out.push(Word {
                span: start..end,
                value,
                at,
                op: true,
            });
            continue;
        }
        let mut value = String::new();
        let mut at = Vec::new();
        let mut push = |c: char, i: usize, quote: Quote| {
            at.push(At {
                value: value.len(),
                text: i,
                len: c.len_utf8(),
                quote,
            });
            value.push(c);
        };
        let mut quote = Quote::Out;
        // a quote was opened: an empty value is still a word ('')
        let mut quoted = false;
        let mut end = text.len();
        while let Some(&(i, c)) = it.peek() {
            if quote == Quote::Out && (is_sep(c, line) || (line && is_operator(c))) {
                end = i;
                break;
            }
            it.next();
            match (quote, c) {
                (Quote::Out, '\'') => {
                    quote = Quote::Single;
                    quoted = true;
                }
                (Quote::Out | Quote::Double, '"') => {
                    quoted = true;
                    quote = if quote == Quote::Out {
                        Quote::Double
                    } else {
                        Quote::Out
                    }
                }
                (Quote::Single, '\'') => quote = Quote::Out,
                (Quote::Out | Quote::Double, '\\') => match it.peek().copied() {
                    // a line continuation
                    Some((_, '\n')) => {
                        it.next();
                    }
                    // outside quotes a backslash takes any character; inside double quotes these four
                    Some((j, n)) if quote == Quote::Out || matches!(n, '\\' | '"' | '$' | '`') => {
                        it.next();
                        push(n, j, quote);
                    }
                    _ => push('\\', i, quote),
                },
                (q, c) => push(c, i, q),
            }
        }
        if quote != Quote::Out {
            return (out, Some(start));
        }
        if value.is_empty() && !quoted {
            continue;
        }
        out.push(Word {
            span: start..end,
            value,
            at,
            op: false,
        });
    }
}

/// What the words read so far say about the next one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum State {
    /// The name of a command may come.
    #[default]
    Start,
    /// A POSIX shell's options: `-c` (alone or in a group) makes the words after it command lines.
    Shell,
    /// The words that follow are command lines.
    Lines,
    /// ssh's options, until its destination.
    Ssh,
    /// After ssh's `--`: the destination.
    SshDestination,
    /// cmd.exe's switches, until `/c` or `/k`.
    Cmd,
    /// PowerShell's options, until `-Command`.
    Pwsh,
}

/// The programs that read `-c <command line>`: POSIX shells, fish, `su` and `script`.
const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "mksh", "ash", "yash", "fish", "su", "script",
];

/// ssh's options that take a value (OpenSSH 9), as in [`super::cmdline::destination`].
const SSH_VALUED: &str = "BbcDEeFIiJLlmOoPpQRSWw";

/// PowerShell's options that take a value.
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
    "-encodedcommand",
    "-ec",
    "-e",
];

/// Which of the words are command lines: the words after a shell's `-c`, after `eval`, after ssh's destination, after
/// `cmd /c` and after `pwsh -Command` (also when another command runs them, as `sudo bash -c` or `env A=1 sh -c`). It
/// only decides how a `name=value` word that holds blanks is read: in a command line it starts with an assignment
/// (`GIT_SSH_COMMAND=ssh-wrapper git push`), elsewhere its whole value is masked.
#[derive(Debug, Clone, Copy, Default)]
struct Context {
    state: State,
    /// The word after this one is an option's value.
    value_next: bool,
    /// The command whose arguments come (its name as [`command_name`] gives it), when it is one of
    /// [`SHORT_PASSWORD`]'s.
    program: Option<&'static str>,
    /// The command's name was read (the words after it are its arguments).
    named: bool,
}

/// Programs whose `-p` is a password: `-p <value>` (az, sshpass), or glued, `-p<value>` (the MySQL clients).
const SHORT_PASSWORD: &[(&str, bool)] = &[
    ("az", false),
    ("sshpass", false),
    ("mysql", true),
    ("mysqldump", true),
    ("mysqladmin", true),
    ("mariadb", true),
];

/// A command's name as the rules compare it: its file name in lowercase, without `.exe`.
fn command_name(w: &str) -> String {
    let base = w
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(w)
        .to_ascii_lowercase();
    base.strip_suffix(".exe").map(str::to_owned).unwrap_or(base)
}

impl Context {
    /// Whether the word `w` (its value) is a command line, then what it says about the words after it.
    fn next(&mut self, w: &str) -> bool {
        if matches!(
            w,
            ";" | "&&" | "||" | "|" | "|&" | "&" | ";;" | "(" | ")" | "{" | "}" | "!"
        ) {
            *self = Context::default();
            return false;
        }
        if self.value_next {
            self.value_next = false;
            return false;
        }
        match self.state {
            State::Lines => return true,
            State::Start => {
                // the first word that is not an assignment names the command
                let assignment = w.split_once('=').is_some_and(|(n, _)| {
                    !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                });
                if !self.named && !assignment {
                    self.named = true;
                    self.program = SHORT_PASSWORD
                        .iter()
                        .map(|(p, _)| *p)
                        .find(|p| *p == command_name(w));
                }
                if w == "eval" {
                    self.state = State::Lines;
                } else {
                    let name = command_name(w);
                    self.state = match name.as_str() {
                        n if SHELLS.contains(&n) => State::Shell,
                        "ssh" => State::Ssh,
                        "cmd" => State::Cmd,
                        "pwsh" | "powershell" => State::Pwsh,
                        _ => State::Start,
                    };
                }
            }
            State::Shell => {
                if w == "--command" {
                    self.state = State::Lines;
                } else if matches!(w, "-o" | "+o" | "-O" | "+O" | "--rcfile" | "--init-file") {
                    self.value_next = true;
                } else if let Some(group) = w.strip_prefix('-').filter(|g| !g.starts_with('-')) {
                    if group.contains('c') {
                        self.state = State::Lines;
                    }
                } else if !(w.starts_with("--") || w.starts_with('+')) {
                    // a script (or su's user): its arguments are words
                    self.state = State::Start;
                }
            }
            State::Ssh => {
                if w == "--" {
                    self.state = State::SshDestination;
                } else if let Some(flags) = w.strip_prefix('-').filter(|f| !f.is_empty()) {
                    if let Some((i, c)) =
                        flags.char_indices().find(|&(_, c)| SSH_VALUED.contains(c))
                    {
                        self.value_next = flags[i + c.len_utf8()..].is_empty();
                    }
                } else {
                    // the destination: the words after it are the remote command
                    self.state = State::Lines;
                }
            }
            State::SshDestination => self.state = State::Lines,
            State::Cmd => {
                if w.eq_ignore_ascii_case("/c") || w.eq_ignore_ascii_case("/k") {
                    self.state = State::Lines;
                } else if !w.starts_with('/') {
                    self.state = State::Start;
                }
            }
            State::Pwsh => {
                let lower = w.to_ascii_lowercase();
                match lower.as_str() {
                    "-command" | "-c" | "-commandwithargs" | "-cwa" => self.state = State::Lines,
                    "-file" | "-f" => self.state = State::Start,
                    o if PWSH_VALUED.contains(&o) => self.value_next = true,
                    o if o.starts_with('-') => {}
                    // Windows PowerShell takes the rest of its line as the command
                    _ => {
                        self.state = State::Lines;
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// What the rules do with one word (its value).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// It stays.
    Keep,
    /// An option that names a secret ([`is_secret_option`]): the next word is the value.
    Next,
    /// The value after the `=` at this byte of the word.
    Value(usize),
    /// It holds blanks: the words inside it.
    Inside,
}

/// The options whose value is a secret, without their dashes, in lowercase: `--password` and `-Password` (PowerShell)
/// alike, in any case.
pub const SECRET_OPTIONS: &[&str] = &[
    "password",
    "passwd",
    "pass",
    "token",
    "secret",
    "secret-key",
    "session",
    "api-key",
    "apikey",
    "access-token",
    "accesstoken",
    "auth-token",
    "client-secret",
    "clientsecret",
    "private-key",
];

/// An option that names a secret ([`SECRET_OPTIONS`]), written with one or two dashes: the option whose next word is
/// its value.
fn is_secret_option(w: &str) -> bool {
    let name = w
        .strip_prefix("--")
        .or_else(|| w.strip_prefix('-'))
        .unwrap_or("");
    !name.is_empty() && SECRET_OPTIONS.iter().any(|s| name.eq_ignore_ascii_case(s))
}

/// The rule for the word `w` (its value), written as `written` in the text; `line`: it is a command line
/// ([`Context`]), and its inside is read as one. An option or a reference stays only as written: a quote or a backslash
/// in front (`'--verbose=x'`) makes it a word like another (its value after `=` is masked).
fn rule(w: &str, written: &str, line: bool, program: Option<&str>) -> Rule {
    if is_secret_option(w) {
        return Rule::Next;
    }
    // `--password=x`, and PowerShell's `-Password:x`
    if let Some(eq) = w.find(['=', ':'])
        && is_secret_option(&w[..eq])
    {
        return Rule::Value(eq);
    }
    // a here-string carries a value: `<<< token`, `<<<token`
    if written == "<<<" {
        return Rule::Next;
    }
    if written.starts_with("<<<") && w.starts_with("<<<") && w.len() > 3 {
        return Rule::Value(2);
    }
    if let Some((_, glued)) = SHORT_PASSWORD.iter().find(|(p, _)| Some(*p) == program) {
        if w == "-p" && written == "-p" {
            return Rule::Next;
        }
        if *glued && w.len() > 2 && w.starts_with("-p") && written.starts_with("-p") {
            return Rule::Value(1);
        }
    }
    let blank = has_sep(w, line);
    if (w.starts_with('-') && written.starts_with('-'))
        || (w.starts_with("op://") && written.starts_with("op://"))
    {
        return if blank { Rule::Inside } else { Rule::Keep };
    }
    // `name=value`: a name without blanks before the first `=` (`env A=1 b` is a command line, not a name)
    match w.find('=').filter(|&eq| !has_sep(&w[..eq], line)) {
        Some(_) if blank && line => Rule::Inside,
        Some(eq) => Rule::Value(eq),
        None if blank => Rule::Inside,
        None => Rule::Keep,
    }
}

/// An edit of a text: a range, and what goes there.
type Edit = (Range<usize>, String);

/// The edits that mask the text `text`, and whether its last word asks for the next word as its value (`--token` at
/// its end). `depth`: how deep `text` is inside other command lines; `line`: it is a command line, split as a shell
/// splits it (else at spaces only).
fn scan(text: &str, depth: usize, line: bool) -> (Vec<Edit>, bool) {
    let (words, open) = words(text, line);
    let mut ctx = Context::default();
    let mut edits = Vec::new();
    let mut pending = false;
    let mut k = 0;
    while k < words.len() {
        let w = &words[k];
        if w.op {
            // the command ends: a secret option before it has no value
            ctx = Context::default();
            pending = false;
            k += 1;
            continue;
        }
        let is_line = ctx.next(&w.value);
        // a value covers the words glued to it (no blank between), but not the operators at their end
        let last = glued_end(&words, k);
        if pending {
            // `--token --token X`: the second is a value, or the option again; either way X is masked too
            if !is_secret_option(&w.value) {
                edits.push((w.span.start..words[last].span.end, MASK.to_owned()));
                pending = false;
            }
            k = last + 1;
            continue;
        }
        match rule(&w.value, &text[w.span.clone()], is_line, ctx.program) {
            Rule::Keep => {}
            Rule::Next => pending = true,
            Rule::Value(eq) => {
                let (range, with) = value_edit(w, eq);
                edits.push((range.start..range.end.max(words[last].span.end), with));
                k = last + 1;
                continue;
            }
            Rule::Inside if depth >= DEPTH => edits.push((w.span.clone(), MASK.to_owned())),
            Rule::Inside => {
                let (inner, next) = scan(&w.value, depth + 1, is_line);
                pending = next;
                edits.extend(lift(w, &inner));
            }
        }
        k += 1;
    }
    if let Some(start) = open {
        if let Some(from) = first_masked(&text[start..], pending, line) {
            edits.push((start + from..text.len(), MASK.to_owned()));
        }
        pending = false;
    }
    (edits, pending)
}

/// The last word that a value starting at word `k` covers: the words glued to it (no blank between them), without the
/// operators at their end (`k;` keeps its `;`, `a&3` is one value).
fn glued_end(words: &[Word], k: usize) -> usize {
    let mut last = k;
    while words
        .get(last + 1)
        .is_some_and(|n| n.span.start == words[last].span.end)
    {
        last += 1;
    }
    while last > k && words[last].op {
        last -= 1;
    }
    last
}

/// The edit that masks what follows the `=` at byte `eq` of the word's value, to the end of the word, closing the quote
/// the `=` was in.
fn value_edit(w: &Word, eq: usize) -> Edit {
    let Some(a) =
        w.at.binary_search_by_key(&eq, |a| a.value)
            .ok()
            .and_then(|i| w.at.get(i))
    else {
        return (w.span.clone(), MASK.to_owned());
    };
    let close = match a.quote {
        Quote::Out => "",
        Quote::Single => "'",
        Quote::Double => "\"",
    };
    (a.text + a.len..w.span.end, format!("{MASK}{close}"))
}

/// The edits of a word's value as edits of the text: each where its characters were, when they stood side by side in
/// the text (no quote or escape between them) and what goes there means the same in their quotes; otherwise the whole
/// word, in single quotes, with every edit made.
fn lift(w: &Word, edits: &[Edit]) -> Vec<Edit> {
    if edits.is_empty() {
        return Vec::new();
    }
    let placed: Option<Vec<Edit>> = edits
        .iter()
        .map(|(range, with)| place(w, range, with).map(|r| (r, with.clone())))
        .collect();
    placed.unwrap_or_else(|| {
        let masked = apply(&w.value, edits);
        vec![(
            w.span.clone(),
            format!("'{}'", masked.replace('\'', r"'\''")),
        )]
    })
}

/// Where a range of a word's value was in the text, when that is the plain place to edit ([`lift`]).
fn place(w: &Word, range: &Range<usize>, with: &str) -> Option<Range<usize>> {
    // the characters are in the order of the value
    let first = w.at.binary_search_by_key(&range.start, |a| a.value).ok()?;
    let last =
        w.at.partition_point(|a| a.value < range.end)
            .checked_sub(1)?;
    let chars = w.at.get(first..=last)?;
    let (head, tail) = (chars.first()?, chars.last()?);
    if tail.value + tail.len != range.end
        || chars.windows(2).any(|p| p[1].text != p[0].text + p[0].len)
    {
        return None;
    }
    let plain = match head.quote {
        Quote::Out => !with.contains(|c: char| c.is_whitespace() || matches!(c, '\'' | '"' | '\\')),
        Quote::Single => !with.contains('\''),
        Quote::Double => !with.contains(['"', '\\', '$', '`']),
    };
    plain.then(|| head.text..tail.text + tail.len)
}

/// `text` with the edits made (they are in the order of the text and do not overlap).
fn apply(text: &str, edits: &[Edit]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (range, with) in edits {
        if range.start < at {
            continue;
        }
        out.push_str(&text[at..range.start]);
        out.push_str(with);
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}

/// Where masking starts in `rest`, the end of a line whose quote does not close, read word by word between blanks with
/// its quotes as plain characters: the first word when the word before asked for a value (`pending`), else the value of
/// the first word that has one (an option that names a secret makes it the word after).
fn first_masked(rest: &str, mut pending: bool, line: bool) -> Option<usize> {
    let mut start = 0;
    for piece in rest.split(|c| is_sep(c, line)) {
        let here = start;
        start += piece.len() + 1;
        if piece.is_empty() {
            continue;
        }
        let bare: String = piece.chars().filter(|c| !matches!(c, '\'' | '"')).collect();
        if pending && !is_secret_option(&bare) {
            return Some(here);
        }
        match rule(&bare, piece, false, None) {
            Rule::Next => pending = true,
            Rule::Value(_) => return Some(here + piece.find(['=', ':']).map_or(0, |e| e + 1)),
            Rule::Keep | Rule::Inside => {}
        }
    }
    None
}

/// The arguments of `program` (its name or path; `None` when it is not known) as the window and the records show them:
/// the value of an option that names a secret ([`SECRET_OPTIONS`]) and of `name=value` become `***` (other options and
/// `op://` references stay), and inside every argument that holds blanks, the same rules word by word ([`scan`]). No
/// rule for what follows `--`.
pub fn mask_args(program: Option<&str>, args: &[String]) -> Vec<String> {
    let mut ctx = Context::default();
    if let Some(p) = program {
        ctx.next(p);
    }
    let mut out = Vec::with_capacity(args.len());
    let mut pending = false;
    for a in args {
        let line = ctx.next(a);
        if pending {
            // `--token --token X`: the second is a value, or the option again; either way X is masked too
            if is_secret_option(a) {
                out.push(a.clone());
            } else {
                out.push(MASK.to_owned());
                pending = false;
            }
            continue;
        }
        out.push(match rule(a, a, line, ctx.program) {
            Rule::Keep => a.clone(),
            Rule::Next => {
                pending = true;
                a.clone()
            }
            // the separator stays as it was (`=`, `:`, the `p` of `-p<value>`, the last `<` of `<<<`): an ASCII
            // character, so the byte after it starts a character
            Rule::Value(eq) => format!("{}{MASK}", &a[..eq + 1]),
            Rule::Inside => {
                let (edits, next) = scan(a, 1, line);
                pending = next;
                apply(a, &edits)
            }
        });
    }
    out
}

/// A command line (one string, as a shell reads it) masked by the rules of [`mask_args`].
pub fn mask_line(text: &str) -> String {
    apply(text, &scan(text, 0, true).0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn values(text: &str) -> Vec<String> {
        words(text, true).0.into_iter().map(|w| w.value).collect()
    }

    #[test]
    fn words_as_a_posix_shell_splits_them() {
        assert_eq!(values("a  b\tc\nd"), v(&["a", "b", "c", "d"]));
        assert_eq!(values(r#"'a b' "c d" e\ f"#), v(&["a b", "c d", "e f"]));
        assert_eq!(values(r"eval 'it'\''s'"), v(&["eval", "it's"]));
        assert_eq!(values("a\\\nb"), v(&["ab"]), "a line continuation");
        assert_eq!(
            values("a;b&&c||d|e (f) 'g;h' i\\;j"),
            v(&[
                "a", ";", "b", "&&", "c", "||", "d", "|", "e", "(", "f", ")", "g;h", "i;j"
            ])
        );
        let (w, open) = words("a 'b c", true);
        assert_eq!((w.len(), open), (1, Some(2)), "a quote that does not close");
    }

    #[test]
    fn secret_options_in_any_case_with_one_or_two_dashes() {
        for o in [
            "--password",
            "--PASSWORD",
            "-Password",
            "--token",
            "-Token",
            "--api-key",
            "--client-secret",
            "--session",
        ] {
            assert!(is_secret_option(o), "{o}");
        }
        for o in ["password", "--pass-through", "-p", "--", "-", "--verbose"] {
            assert!(!is_secret_option(o), "{o}");
        }
    }

    #[test]
    fn values_of_secret_options_and_assignments_are_masked() {
        assert_eq!(
            mask_line("gh auth login --with-token --hostname example.com"),
            "gh auth login --with-token --hostname example.com",
            "nothing to mask: as written"
        );
        assert_eq!(
            mask_line("mysql -u root --password hunter2 db"),
            "mysql -u root --password *** db"
        );
        assert_eq!(
            mask_line("tool --token=abc123 --name x"),
            "tool --token=*** --name x"
        );
        assert_eq!(mask_line("tool --token 'my token' x"), "tool --token *** x");
        assert_eq!(
            mask_line(r#"API_TOKEN="a b" deploy.sh"#),
            "API_TOKEN=*** deploy.sh"
        );
        assert_eq!(
            mask_line("Connect-Thing -Token abc -Name x"),
            "Connect-Thing -Token *** -Name x"
        );
        assert_eq!(
            mask_line("true --token k1; X=k2&& (tool --password k3)"),
            "true --token ***; X=***&& (tool --password ***)"
        );
        assert_eq!(mask_line("  spaced   out  "), "  spaced   out  ");
    }

    #[test]
    fn short_password_options_here_strings_and_powershell_values() {
        assert_eq!(
            mask_line("az login -u app -p S3cret"),
            "az login -u app -p ***"
        );
        assert_eq!(
            mask_line("sshpass -p pw ssh host"),
            "sshpass -p *** ssh host"
        );
        assert_eq!(
            mask_line("mysql -u root -pS3cret db"),
            "mysql -u root -p*** db"
        );
        assert_eq!(
            mask_line("docker run -p 8080:80 img"),
            "docker run -p 8080:80 img",
            "-p is a password only for the programs that say so"
        );
        assert_eq!(
            mask_line("gh auth login --with-token <<< ghp_abc"),
            "gh auth login --with-token <<< ***"
        );
        assert_eq!(mask_line("tool <<<ghp_abc"), "tool <<<***");
        assert_eq!(
            mask_line("Connect-Thing -Password:S3cret -Name x"),
            "Connect-Thing -Password:*** -Name x"
        );
        assert_eq!(
            mask_args(Some("az"), &v(&["login", "-p", "S3cret"])),
            v(&["login", "-p", "***"])
        );
        assert_eq!(
            mask_args(Some("tool"), &v(&["-Password:S3cret", "--token=x"])),
            v(&["-Password:***", "--token=***"])
        );
        assert_eq!(mask_args(Some("mysql"), &v(&["-pS3cret"])), v(&["-p***"]));
    }

    #[test]
    fn wrapped_command_lines_are_read_inside_out() {
        assert_eq!(
            mask_line("bash -c 'tool --token s3cret && echo done'"),
            "bash -c 'tool --token *** && echo done'"
        );
        assert_eq!(
            mask_line(r#"sh -c "eval 'tool --password s3cret' && echo done""#),
            r#"sh -c "eval 'tool --password ***' && echo done""#
        );
        assert_eq!(
            mask_line(r"eval 'tool --token '\''my token'\'''"),
            r"eval 'tool --token ***'"
        );
        let mut line = "tool --token s".to_owned();
        for _ in 0..DEPTH + 1 {
            line = format!("sh -c '{}'", line.replace('\'', r"'\''"));
        }
        let masked = mask_line(&line);
        assert!(!masked.contains(" s'") && masked.contains(MASK), "{masked}");
    }

    #[test]
    fn a_quoted_option_is_a_word_like_another() {
        assert_eq!(
            mask_line("mysql -u root '--password=hunter2' db"),
            "mysql -u root '--password=***' db"
        );
        assert_eq!(mask_line(r"x \-p=k y"), r"x \-p=*** y");
        assert_eq!(
            mask_line("git log --format=%H -n1"),
            "git log --format=%H -n1",
            "an option as written stays"
        );
    }

    #[test]
    fn a_line_continuation_is_no_word() {
        assert_eq!(
            mask_line("tool get x --token \\\n    abc123def --fields name"),
            "tool get x --token \\\n    *** --fields name"
        );
    }

    #[test]
    fn a_value_is_masked_to_the_end_of_what_is_glued_to_it() {
        assert_eq!(mask_line("X=a&3 b"), "X=*** b");
        assert_eq!(mask_line("tool --token k&3 x"), "tool --token *** x");
        assert_eq!(mask_line("tool --token k; x"), "tool --token ***; x");
        assert_eq!(mask_line(r#"X="a b";y z"#), "X=*** z");
        assert_eq!(
            mask_line("tool --token ; x"),
            "tool --token ; x",
            "no value before the operator"
        );
    }

    #[test]
    fn a_quote_that_does_not_close_is_masked_from_the_first_value() {
        assert_eq!(mask_line("tool --token 'abc def"), "tool --token ***");
        assert_eq!(mask_line("tool --token='abc def"), "tool --token=***");
        assert_eq!(mask_line("X=1 Y='a b"), "X=*** Y=***");
        assert_eq!(
            mask_line("git commit -m it's done"),
            "git commit -m it's done",
            "nothing that could hold a value: as written"
        );
    }

    #[test]
    fn arguments_of_a_program_are_masked_one_by_one() {
        assert_eq!(
            mask_args(
                Some("docker"),
                &v(&["run", "-e", "PASSWORD=my secret pass", "img"])
            ),
            v(&["run", "-e", "PASSWORD=***", "img"])
        );
        assert_eq!(
            mask_args(Some("sh"), &v(&["-c", "RUST_LOG=debug cargo test"])),
            v(&["-c", "RUST_LOG=*** cargo test"])
        );
        assert_eq!(
            mask_args(
                Some("tool"),
                &v(&["--token", "s3cret", "--password=k", "x"])
            ),
            v(&["--token", "***", "--password=***", "x"])
        );
        assert_eq!(
            mask_args(Some("sh"), &v(&["-c", "tool --token", "k"])),
            v(&["-c", "tool --token", "***"]),
            "a command line that ends with a secret option: its value is the next argument"
        );
    }

    #[test]
    fn many_values_in_one_long_word_are_quick() {
        let inner: String = (0..8000).map(|i| format!("A{}=b ", i % 10)).collect();
        let line = format!("eval '{inner}'");
        let t0 = std::time::Instant::now();
        let masked = mask_line(&line);
        assert!(masked.contains("A1=*** A2=***"), "{}", &masked[..60]);
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            t0.elapsed()
        );
    }

    #[test]
    fn any_line_is_masked_without_a_panic() {
        let pieces = [
            " ",
            "\t",
            "\n",
            "'",
            "\"",
            "\\",
            "=",
            "-",
            "--token",
            "--password=",
            "-Secret",
            "eval",
            "sh",
            "-c",
            "ssh",
            "cmd",
            "/c",
            "pwsh",
            "-Command",
            "A=",
            "x",
            "日本",
            "😀",
            "$(",
            ")",
            "`",
            ";",
            "&&",
            "|",
            "''",
            "\\'",
        ];
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize
        };
        for _ in 0..3000 {
            let n = next() % 24;
            let line: String = (0..n).map(|_| pieces[next() % pieces.len()]).collect();
            let masked = mask_line(&line);
            let args = mask_args(
                Some("bash"),
                &[String::from("-c"), line.clone(), line.clone()],
            );
            assert_eq!(args.len(), 3);
            if !line.contains('=')
                && !line.contains("--token")
                && !line.contains("--password")
                && !line.contains("-Secret")
            {
                assert_eq!(masked, line);
            }
        }
    }
}
