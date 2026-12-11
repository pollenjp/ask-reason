# ask-reason

日本語版は [README.ja.md](README.ja.md) にあります。

ask-reason shows you **why** an AI coding agent runs a command **before** the command asks you for something:
administrator rights (a UAC prompt), a sign-in in the web browser, or anything else a rule names. A window opens at
the top right of the screen with the reason in large letters, what you will be asked and where that screen usually
comes, who asks, where, and the command. Every such call is kept in a log.

It works with the hooks of Claude Code, Codex CLI and Antigravity CLI, and around any command
(`ask-reason run -- <command…>`). The windows are drawn on Windows, also for agents that run in WSL.

## Why

A UAC prompt, a browser that opens a sign-in page, an approval dialog: none of them says which agent asked, in which
repository, or what for. When several agents run at once, you approve screens without knowing whose they are.
ask-reason puts the agent's reason and the facts of the call in front of you first, and gives you one rule to follow:
**deny any confirmation screen that comes without ask-reason's window**.

## What the window shows

From top to bottom:

- **The reason**, the largest text. Its label says where it came from: given with the command, or taken from the
  description of the tool call ("Reason (from the Bash description)") or from Antigravity's summary. Without one:
  "No reason given".
- **What it asks for**, from the rule (for example "Administrator rights (UAC). The screen darkens and Windows asks for
  confirmation."), and where that screen usually comes, with a small picture of the screen.
- **Who asks**: the agent (Claude Code, Codex, Antigravity, or a person) and its process id, its session, and the hc
  terminal when there is one (`HC_TERMINAL_ID`).
- **Where**: the repository and branch, the directory, and the WSL distribution.
- **The command**, in a monospace box; a long command is cut, with its length in characters. Secrets in it
  (`--password`, `--token`, the value of `name=value`) are masked.
- **The red line**: "Deny any confirmation screen that comes without this window."

A rule that waits (administrator rights, by default) adds **Continue** and **Stop** and the seconds left to answer
(60 by default; without an answer the command does not run). The command starts only after Continue. Only a click
answers: the window never takes the focus, has no default button, and ignores a click in its first 400 ms, so a key
typed elsewhere or a click meant for something else does not answer it.

A window that does not wait has only its close button. It closes when the command ends, when the agent's process
ends, after 10 minutes, or when you close it. Windows of agents that run at the same time do not cover each other: a
new one goes under the ones there, or into a column to their left when the screen is too short.

Characters that are drawn as nothing or change the direction of text (U+202E and others) are shown as their code
points (`<U+202E>`), so that a reason or a command cannot read as something else. The colors follow Windows' app mode
(dark or light); the language is English unless `ASK_REASON_LANG=ja`.

A rule can show a **toast** instead: a small card at the top left for four seconds.

## How it works

```
agent ──(before a shell command)──> ask-reason hook <agent>
                                     │ the rules: does the command ask you for something?
                                     │ the reason: ASK_REASON in the command, else the call's description
                                     ├─ no rule matches ─────────────> nothing (the command goes on)
                                     ├─ no reason, and the rule needs one ─> denied, with how to give one
                                     └─ the window opens (and waits for Continue when the rule says so)
command runs ──> the prompt (UAC, the browser, …) comes, under ask-reason's window
agent ──(after the command)──> ask-reason hook <agent> ──> the window closes, the log gets the end
```

- The hook **never approves** a command and never changes it: the agent's own permission rules and modes still apply.
  It only shows the window, waits when a rule says so, or denies.
- On **Windows**, `ask-reason.exe` does everything. Each window is a process of its own, so it stays after the hook
  returns and closes when the command ends.
- On **WSL**, the Linux executable `ask-reason` reads the rules, answers the hooks and keeps the log; it opens the
  windows through `ask-reason.exe` on Windows (found in `PATH`, or where `ASK_REASON_EXE` says).
- On **Linux without WSL** there are no windows: the calls are only logged (a rule that waits stops the command, as
  nobody can answer).

## Install

### From a release

Download from the [releases](https://github.com/pollenjp/ask-reason/releases):

- `ask-reason-windows.zip`: `ask-reason.exe` with the guide for agents (`SKILL.md`), the READMEs and the licenses. Put
  `ask-reason.exe` in a directory of your `PATH`. It is not signed: Smart App Control or SmartScreen may block it.
- `ask-reason-x86_64-linux` or `ask-reason-aarch64-linux`: the executable for Linux and WSL (static). Install it as
  `ask-reason` in your `PATH`.

On a WSL machine install both: the Linux executable in WSL and `ask-reason.exe` on Windows. WSL finds `ask-reason.exe`
in the Windows `PATH` that it appends to its own; otherwise set `ASK_REASON_EXE` to its path (such as
`/mnt/c/Users/me/bin/ask-reason.exe`).

Each asset has a `.sha256` file. Check it before you run the file:

```sh
sha256sum -c ask-reason-x86_64-linux.sha256
```

```powershell
(Get-FileHash ask-reason-windows.zip -Algorithm SHA256).Hash   # compare with the first word of ask-reason-windows.zip.sha256
```

### With Nix (Linux and WSL)

```sh
nix profile install github:pollenjp/ask-reason
```

## Hooks

Register the hook before **and** after each shell command. The hook after the command closes the window; without it
the window closes when the agent ends or after 10 minutes.

> **Give the hook a timeout longer than the time to answer** (60 seconds; 90 below). An agent that stops a hook at its
> timeout, or whose hook fails, lets the command go on as if there were no hook. In Claude Code (v2.1.295 or later),
> `"onFailure": "block"` makes a hook that fails or times out block the command instead (then a missing
> `ask-reason` blocks every shell command, too).

Claude Code, in `~/.claude/settings.json`, in exec form (no shell reads the command). After a command that fails,
Claude Code calls `PostToolUseFailure` instead of `PostToolUse`:

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "Bash|PowerShell",
        "hooks": [
          { "type": "command", "command": "ask-reason", "args": ["hook", "claude"], "timeout": 90, "onFailure": "block" }
        ]
      }
    ],
    "PostToolUse": [
      {
        "matcher": "Bash|PowerShell",
        "hooks": [{ "type": "command", "command": "ask-reason", "args": ["hook", "claude"], "timeout": 30 }]
      }
    ],
    "PostToolUseFailure": [
      {
        "matcher": "Bash|PowerShell",
        "hooks": [{ "type": "command", "command": "ask-reason", "args": ["hook", "claude"], "timeout": 30 }]
      }
    ]
  }
}
```

On Windows the command is `ask-reason.exe` (its full path when it is not in `PATH`).

Codex CLI, in `~/.codex/hooks.json` (`%USERPROFILE%\.codex\hooks.json`); Codex runs it only after you trust it in
`/hooks`:

```json
{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "ask-reason hook codex", "timeout": 90 }] }
    ],
    "PostToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "ask-reason hook codex", "timeout": 30 }] }
    ]
  }
}
```

Antigravity CLI (`agy`), in `~/.gemini/config/hooks.json` (or a trusted workspace's `.agents/hooks.json`); the
top-level key is the hook's name:

```json
{
  "ask-reason": {
    "PreToolUse": [
      { "matcher": "run_command", "hooks": [{ "type": "command", "command": "ask-reason hook agy", "timeout": 90 }] }
    ],
    "PostToolUse": [
      { "matcher": "run_command", "hooks": [{ "type": "command", "command": "ask-reason hook agy", "timeout": 30 }] }
    ]
  }
}
```

Codex and agy read the command as a string. On Windows, give the full path of `ask-reason.exe` when it is not in
`PATH`, in the form their shell reads:

- Codex reads it with PowerShell: `"commandWindows": "& 'C:\\path\\to\\ask-reason.exe' hook codex"`
- agy reads it with `cmd /c`: `"command": "\"C:\\path\\to\\ask-reason.exe\" hook agy"`

What the hook does with a call:

| | Claude Code | Codex CLI | Antigravity CLI |
| --- | --- | --- | --- |
| The calls | the Bash and PowerShell tools | its shell tool (`Bash`) | `run_command` |
| The shell read | Bash, or PowerShell for the PowerShell tool | Bash; PowerShell on Windows | Bash; PowerShell on Windows |
| The reason when the command has none | the call's `description` | none (write `ASK_REASON`) | the call's `toolSummary` |
| When it lets the command go on | no output | no output | `{"decision":"allow"}` (approves nothing) |
| When it denies | `permissionDecision: "deny"` with how to go on | the same | `{"decision":"deny"}` with how to go on |

- The hook works the same in every permission mode (in Claude Code: `default`, `acceptEdits`, `plan`, `auto`, `dontAsk`,
  `bypassPermissions`): a command that you allowed ahead also gets its window, and waits for Continue when its rule
  waits.
- After you chose Continue, a call that runs the same command again with only `OPREASON_` variables set in front of it
  is not asked again: it takes over the first window, which closes when the retried command ends. op-reason's hook puts
  `export OPREASON_SSH_REASON='…' …; ` (PowerShell: `$env:OPREASON_SSH_REASON = '…'; …`) in front of commands, and
  Claude Code's auto mode does not run a call that a hook rewrote, so the agent runs it again. This holds once per
  Continue, in the same session, within 120 seconds. A call with any other difference, and a retry after Stop or no
  answer, is asked as usual.
- The hook sees the commands it can read in the text, also through `env`, `sudo`, `gsudo`, `timeout`,
  `nix develop --command`, `bash -c '…'`, `eval`, `cmd /c …`, `pwsh -Command '…'`, `Start-Process` and
  `Invoke-Expression`. Words in quotes, here-documents and comments are not commands, and what a script runs is not
  seen. A command it cannot read (an unbalanced quote, a form it does not know) is denied when one of its words names
  the program of a rule that waits, and let through otherwise.
- It never exits 2 (which an agent reads as "block").

## Giving a reason

Bash, right before the command:

```sh
ASK_REASON='sign in to GitHub so that I can push the fix to origin' gh auth login --web
```

PowerShell, as a statement before the command:

```powershell
$env:ASK_REASON = 'restart the print spooler that hangs the build'; gsudo Restart-Service Spooler
```

`export ASK_REASON='…'` earlier in the same command line counts too. When the command gives no reason, the description
of a Claude Code call or the summary of an Antigravity call is the reason. A rule needs a reason by default: without
one the hook denies the command and tells the agent how to give one. `ask-reason --skill` prints a guide for agents
that says the same.

## Rules

The default rules (`ask-reason rules` lists the rules in effect):

| Name | Matches | Asks for | Waits |
| --- | --- | --- | --- |
| `gsudo` | `gsudo` | administrator rights (UAC) | yes |
| `windows-sudo` | `sudo` on Windows, `sudo.exe` from WSL (not Linux's `sudo`) | administrator rights (UAC) | yes |
| `runas` | `runas` | another user's password | yes |
| `start-process-runas` | PowerShell `Start-Process` (`start`, `saps`) with `RunAs` | administrator rights (UAC) | yes |
| `gh-auth-login` | `gh auth login` | a sign-in to GitHub in the browser | no |
| `gh-auth-refresh` | `gh auth refresh` | more permissions for the GitHub CLI | no |
| `az-login` | `az login` | a sign-in to Azure in the browser | no |
| `gcloud-auth-login` | `gcloud auth login` | a sign-in to Google Cloud in the browser | no |
| `gcloud-adc-login` | `gcloud auth application-default login` | credentials for programs on Google Cloud | no |
| `aws-sso-login` | `aws sso login` | a sign-in to AWS IAM Identity Center | no |

Your rules go in a JSON file: `%LOCALAPPDATA%\ask-reason\rules.json` on Windows,
`${XDG_CONFIG_HOME:-~/.config}/ask-reason/rules.json` on Linux and WSL, or the path in `ASK_REASON_RULES`. ask-reason
reads it on each call and never writes it.

```json
{
  "rules": [
    {
      "name": "terraform-apply",
      "match": { "program": "terraform", "args": ["apply"] },
      "ask": { "en": "Changes to the cloud resources of this repository.", "ja": "この repo のクラウドの資源を変えます。" },
      "kind": "approval",
      "wait": true
    },
    {
      "name": "gh-auth-login",
      "match": { "program": "gh", "args": ["auth", "login"] },
      "display": "toast",
      "require-reason": false
    }
  ],
  "disable": ["gh-auth-refresh"]
}
```

| Field | Default | Meaning |
| --- | --- | --- |
| `name` | (needed) | the rule's name; a default rule of the same name is replaced |
| `match` | (needed) | an object, or a list of objects (any of them matches), with: |
| `match.program` | (needed) | a file name, or a list of them; compared in any case, without `.exe` (`gh` matches `gh.exe`); a name with `.exe` matches only that file |
| `match.args` | `[]` | the words that must follow the program (any case); options before them, and their values, are skipped (`aws --profile dev sso login`) |
| `match.contains` | `[]` | words that must each be among the arguments (`-Verb:RunAs` counts as `-Verb` and `RunAs`) |
| `match.shell` | either | `bash` or `powershell`: the shell the command is read in |
| `match.platform` | any | `windows`, `wsl` or `linux` |
| `ask` | by `kind` | what will be asked: a text, or `{"en": …, "ja": …}` |
| `where` | by `kind` | where that screen usually comes |
| `kind` | `other` | `uac`, `login`, `approval`, `device` or `other`: the window's mark and picture |
| `wait` | `false` | wait for Continue (the hook denies the command on Stop or no answer) |
| `require-reason` | `true` | deny a command that gives no reason |
| `display` | `window` | `window` or `toast` (a toast cannot wait) |
| `disable` | `[]` | names of default rules to turn off |

A file with errors: the rules it gives with errors are left out (all of it, when it is not JSON), the hook warns on
stderr, and `ask-reason rules` lists the errors and exits 2.

## `run`, `show` and `close`

```sh
ask-reason run --reason 'renew the dev certificate' -- gsudo certutil -addstore Root dev.crt
```

`run` shows the window while the command runs and exits with the command's exit code. It takes the rule that the
command matches (or `--rule <name>`); `--wait` waits for Continue before it starts the command. The reason is
`--reason`, else `ASK_REASON` of the environment.

Other tools show and close a window themselves:

```sh
id=$(ask-reason show --reason 'sign in for the deploy' --rule az-login --command 'az login')
az login
ask-reason close --id "$id"
```

`show --wait` waits for the answer and prints it after the id (`continue`, `stop`, `timeout`, or `no-window` when no
window could open). Options:

| Option | Meaning |
| --- | --- |
| `--reason <text>` | the reason (default: `ASK_REASON`) |
| `--rule <name>` | take what is asked, the kind, waiting and the display from this rule |
| `--ask <text>`, `--kind <kind>` | what will be asked, instead of the rule's |
| `--wait`, `--timeout <s>` | wait for Continue or Stop, this many seconds (default 60) |
| `--toast` | a toast instead of a window |
| `--command <text>` (show) | the command to show |
| `--id <id>` (show) | the window's id (default: a new one) |
| `--agent <name>`, `--pid <pid>`, `--session <id>`, `--cwd <dir>` (show) | who asks and where; the window closes when that process ends |

## The log

`%LOCALAPPDATA%\ask-reason\log.jsonl` on Windows, `${XDG_STATE_HOME:-~/.local/state}/ask-reason/log.jsonl` on Linux and
WSL (renamed to `log.1.jsonl` at 1 MiB). Each call has a `start` (the window opened, the hook denied the command, no
window could open, or `retry`: it took over the window of the call it retries, whose id is in `why`), an `answer` after
Continue, and an `end` (the command ended, Stop, or no answer), with the time, the agent, its process and session, the
directory, repository and branch, the rule, the reason and where it came from, and the command with its secrets masked.

```sh
ask-reason log              # the last day
ask-reason log --since 2h   # 30m, 2h, 1d …
ask-reason log --all --json # everything left, one JSON object per call
```

## Exit codes

| Code | Meaning |
| --- | --- |
| the command's | `run`: the command ran |
| 0 | `show`, `close` and `hook` are done (the hook denies with its JSON answer, not with its exit code) |
| 1 | the window could not open; `hook` with wrong arguments (never 2) |
| 2 | wrong arguments; errors in the rules file (`rules`) |
| 3 | `run --wait`, `show --wait`: Stop, or no answer in time |
| 126 | `run`: the command was found but could not start |
| 127 | the command, or `ask-reason.exe` (from WSL), was not found |

## Environment variables

| Variable | Meaning |
| --- | --- |
| `ASK_REASON` | the reason of `run` and `show`; written before a command, the reason the hook reads |
| `ASK_REASON_LANG` | `en` (default) or `ja` |
| `ASK_REASON_RULES` | the path of the rules file |
| `ASK_REASON_EXE` | WSL: the path of `ask-reason.exe` (default: found in `PATH`) |

## What it does not stop

- A program of your own account can fake the window, the toast or the log, or click Continue. ask-reason shows facts,
  not proofs.
- **A confirmation screen without ask-reason's window is the sign.** Deny it: a command the hook did not see (inside a
  script, typed into a running session) or a program that is not an agent may be behind it.
- The hook only sees the command's text; what a script runs is not seen.
- An agent that stops the hook at its timeout, or whose hook fails, lets the command go on: give the hook a timeout
  longer than the time to answer (and in Claude Code, `"onFailure": "block"`).
- On Linux without WSL there is no window, only the log.

## Development

```sh
nix develop path:./nix                  # Rust, shellcheck, shfmt, jq
cargo fmt --all && cargo clippy --all-targets -- -D warnings && cargo test --workspace
# ask-reason.exe is a Cargo workspace of its own: in crates/ask-reason-win, cargo test --workspace on Windows
# (the portable parts on Linux)
```

See [AGENTS.md](AGENTS.md) for the layout and the rules of this repository.

## License

MIT OR Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
