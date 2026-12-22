# <img src="docs/images/icon.svg" alt="" width="56" height="56" align="absmiddle"> ask-reason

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

- **The header strip**: an icon for what is asked, the **`ask-reason` badge** (plus a **`TEST` badge** in test mode),
  the heading, the time, and a collapse/expand toggle (`▾` / `▸`). Clicking anywhere on the header strip folds the
  window into a compact card showing only the icon, badges, a one-line summary of the reason, and (while waiting) a
  thin 4 px countdown bar along the bottom; clicking again expands it. Buttons are hidden while collapsed so they
  cannot be clicked by mistake.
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
(dark or light), using a warm amber/gold palette by default (`amber`, distinct from `op-reason`'s blue) that you can
customize with `ask-reason settings` or `ask-reason color`; the language is English by default and can be switched via
`ask-reason settings` or `ASK_REASON_LANG=ja`.

A rule can show a **toast** instead: a small card at the top left for four seconds.

A window plays a notification sound when it appears (`crystal-ask` by default; change it with `ask-reason settings` or
`ask-reason sound`, or turn it off with `off`) and also posts a silent Windows notification (WinRT Toast) that clears
automatically when the window closes (or stays in the Windows Notification Center if a waiting window times out). Both
are configurable in `ask-reason settings`; test mode (`ASK_REASON_TEST_WINDOW=1`) always suppresses Windows
notifications. A toast plays no sound.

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

- `ask-reason-windows.msi`: the installer for Windows. It installs `ask-reason.exe` for your user, without
  administrator rights, and adds it to your `PATH` ([On Windows](#on-windows)).
- `ask-reason-windows.zip`: the same files, to put in place yourself: `ask-reason.exe` with the guide for agents
  (`SKILL.md`), the READMEs, the changelog and the licenses.
- `ask-reason-x86_64-linux` or `ask-reason-aarch64-linux`: the executable for Linux and WSL (static). Install it as
  `ask-reason` in your `PATH`.

On a WSL machine install both: the Linux executable in WSL and `ask-reason.exe` on Windows. WSL finds `ask-reason.exe`
in the Windows `PATH` that it appends to its own (after `wsl --shutdown`, when that `PATH` changed); otherwise set
`ASK_REASON_EXE` to its path (such as `/mnt/c/Users/me/AppData/Local/Programs/ask-reason/ask-reason.exe`).

Each asset has a `.sha256` file. Check it before you run the file:

```sh
sha256sum -c ask-reason-x86_64-linux.sha256
```

```powershell
(Get-FileHash ask-reason-windows.zip -Algorithm SHA256).Hash   # compare with the first word of ask-reason-windows.zip.sha256
```

### On Windows

`ask-reason.exe` and the installer are not signed: SmartScreen may warn before they start, and with Smart App Control
on, Windows may refuse to start them at all, again for each new version.

#### With the installer

In PowerShell, download the installer and its `.sha256` file, check it, and run it:

```powershell
$base = 'https://github.com/pollenjp/ask-reason/releases/latest/download'
$msi = "$env:TEMP\ask-reason-windows.msi"
Invoke-WebRequest "$base/ask-reason-windows.msi" -OutFile $msi -UseBasicParsing
Invoke-WebRequest "$base/ask-reason-windows.msi.sha256" -OutFile "$msi.sha256" -UseBasicParsing
$want = (Get-Content "$msi.sha256").Split(' ')[0]
if ((Get-FileHash $msi -Algorithm SHA256).Hash -ne $want) { throw 'the SHA-256 does not match' }
Start-Process msiexec.exe -ArgumentList "/i `"$msi`"" -Wait
```

It asks for no administrator rights: it installs for your user only, in `%LOCALAPPDATA%\Programs\ask-reason` unless you
choose another folder. Its Custom Setup page has three features:

- **ask-reason** (`Core`, needed): `ask-reason.exe`, `SKILL.md`, the READMEs, the changelog and the licenses, the files
  of `ask-reason-windows.zip`.
- **Add to user PATH** (`PathExe`, on by default): adds the folder to your user `PATH`. Terminals and agents started
  afterwards run `ask-reason`; WSL finds `ask-reason.exe` after `wsl --shutdown`.
- **Start Menu shortcut** (`StartMenuShortcut`, on by default): adds an **ask-reason** shortcut to your Start Menu that
  opens the settings window (`ask-reason.exe settings`).

To install it without its window (`/qn`), as a script does, wait for `msiexec`, which returns before it is done
otherwise:

```powershell
$p = Start-Process msiexec.exe -Wait -PassThru -ArgumentList "/i `"$msi`" /qn"
$p.ExitCode   # 0: installed
```

After `/qn` you can add:

- `ADDLOCAL=Core`: no `PATH` entry and no Start Menu shortcut (combine with `PathExe` or `StartMenuShortcut`, e.g.
  `ADDLOCAL=Core,PathExe`).
- `INSTALLFOLDER="<folder>"`: another folder.
- `/l*v "<file>"`: a log, which says why it failed.

Afterwards:

- **A newer version**: run its installer the same way. It replaces the installed version in place, in the same folder
  and with the same features.
- **An older version** does not install while a newer one is installed: `msiexec` ends with 1603, and the log says
  "A newer version of ask-reason is installed". Uninstall first to go back.
- **The same version again** is not installed again: Windows Installer opens the installed copy for a change (with its
  window: Change, Repair or Remove). Some changes need the MSI file it was installed from, and fail (1603) when that
  file is gone. To install the same version again, uninstall it first.
- **To change the features** (`PATH` entry or Start Menu shortcut), use **Settings → Apps → Installed apps →
  ask-reason → Modify**; it does not need the MSI file. Or uninstall, and install again with other features.
- **Uninstalling** (**Installed apps → ask-reason → Uninstall**, or the command above with `/x` in place of `/i` and
  the MSI of the installed version) removes the installed files, the `PATH` entry and the Start Menu shortcut. Your rules
  (`%LOCALAPPDATA%\ask-reason\rules.json`), settings (`%LOCALAPPDATA%\ask-reason\settings.json`) and the log stay. Remove the hooks from your agents' settings first: with
  `"onFailure": "block"`, Claude Code blocks every shell command once `ask-reason` is gone.
- Use the installer or the zip, not both in one folder. When you move from the zip to the installer, remove the folder
  that you added to the `PATH` for the zip.

#### With the zip

Unpack `ask-reason-windows.zip` and put `ask-reason.exe` in a folder of your `PATH` (it needs none of the other files).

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
  `nix develop --command`, `mise exec`, `npx`, `bash -c '…'`, `bash <script>`, `eval`, `cmd /c …`,
  `pwsh -Command '…'`, `powershell`/`pwsh -File <script>`, `pwsh <script>`, `Start-Process` and `Invoke-Expression`.
  Words in quotes, here-documents and comments are not commands, and what runs inside a script file is not seen (only
  the script name and its arguments). A command it cannot read (an unbalanced quote, a form it does not know) is denied
  when one of its words names the program of a rule that waits, and let through otherwise.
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
| `match.program` | (needed) | a file name (or a scoped npm package name such as `@playwright/cli`), or a list of them; compared in any case, without `.exe` (`gh` matches `gh.exe`); a name with `.exe` matches only that file |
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
| `sound` | (none) | notification sound for this rule: `default`, `off`, a built-in preset, or an absolute Windows `.wav` path (overrides `ASK_REASON_SOUND` and `settings.json`) |
| `disable` | `[]` | names of default rules to turn off |

A file with errors: the rules it gives with errors are left out (all of it, when it is not JSON), the hook warns on
stderr, and `ask-reason rules` lists the errors and exits 2.

Ready-to-copy example files under [`examples/rules/`](examples/rules/):

- [`examples/rules/playwright-cli.json`](examples/rules/playwright-cli.json): warns and waits for Continue before
  `playwright-cli attach --extension` triggers the Playwright Extension tab access prompt (matches `playwright-cli`,
  wrapper scripts such as `.cmd` / `.sh` / `.ps1`, and `npx @playwright/cli`; adapt the program list to your own
  wrapper script names).
- [`examples/rules/disable-defaults.json`](examples/rules/disable-defaults.json): turns off selected default rules with
  `"disable"`.

## Settings window and Windows notifications

On Windows (and from WSL via `ask-reason.exe`), `ask-reason` includes a native Win32 settings window (no system tray or
background daemon is needed). You can open it in three ways:

- **Start Menu**: click the **ask-reason** shortcut (installed by default with the MSI, or toggled in the settings
  window).
- **Command line (Windows and WSL)**: run `ask-reason settings` (WSL delegates to `ask-reason.exe settings`).
- **Double-click**: double-click `ask-reason.exe` in Explorer (running `ask-reason` with no arguments inside a terminal
  still prints usage help).

If the settings window is already open, launching it again brings the existing window to the front. It follows Windows'
Dark/Light mode and per-monitor DPI scaling.

Settings managed in the window (and saved in `%LOCALAPPDATA%\ask-reason\settings.json`):

- **Language** (`auto` / `en` / `ja`): controls the display language of windows and the settings UI. Priority order:
  `ASK_REASON_LANG` > `settings.json` `"lang"` > English.
- **Notification sound**: pick `default`, one of the 8 built-in presets, `off`, or browse for a custom `.wav` file, and
  click **Test** to preview.
- **Windows notification (WinRT Toast)**: ON by default, always silent (`<audio silent="true"/>`) so it never doubles up
  with the custom notification sound. When a window opens, a synced notification appears; when the user clicks
  Continue/Stop or the window closes normally, it is automatically cleared from both the screen and the Windows
  Notification Center. If a waiting window times out without an answer, the notification remains in the Notification
  Center as a record of what was missed. **Test mode (`ASK_REASON_TEST_WINDOW=1` / `show --test-window`) always
  suppresses Windows notifications.** Priority order: test mode (always off) > `ASK_REASON_WIN_NOTIFY` > `settings.json`
  `"win_notify"` > ON.
- **Window colors**: switch between `normal`/`test` mode and `dark`/`light` theme, pick a preset, edit any of the 11
  roles via the color picker or `#RRGGBB` input, open a silent **Preview** window, or reset to defaults.
- **Start Menu shortcut** and **Open folder**: toggle the Start Menu shortcut (`ask-reason.lnk`), or open
  `%LOCALAPPDATA%\ask-reason` (settings, rules, and logs) in Explorer.

CLI subcommands (work on Windows and via WSL delegation):

```sh
ask-reason settings                       # open the settings window
ask-reason settings get                   # show current language, sound, Windows notification, colors, Start menu
ask-reason settings set lang ja           # auto | en | ja
ask-reason settings set win-notify off    # on | off | default
ask-reason settings set start-menu on     # on | off
```

## Notification sound

When a window opens (whether waiting or not), `ask-reason.exe` plays a notification sound asynchronously through Win32 `PlaySoundW`. A toast (`display: "toast"`) plays no sound.

Eight built-in presets (shared with op-reason) are embedded in `ask-reason.exe`:

- `crystal-ask` (default), `crystal-op`
- `marimba-ask`, `marimba-op`
- `synth-ask`, `synth-op`
- `minimal-ask`, `minimal-op`

You can also choose `off` (silent), `default` (reset to `crystal-ask`), or an absolute Windows path to a `.wav` file (for example `C:\Users\me\sounds\alert.wav`). If a custom `.wav` file is missing or unreadable when a window opens, it falls back silently without playing the Windows default beep.

```sh
ask-reason sound                              # show the current setting and effective sound
ask-reason sound list                         # list the 8 built-in presets
ask-reason sound set marimba-ask              # pick a built-in preset
ask-reason sound set 'C:\Users\me\alert.wav'  # use a custom WAV file
ask-reason sound set off                      # turn off the notification sound
ask-reason sound set default                  # restore the default (crystal-ask)
ask-reason sound test                         # play the current effective sound
ask-reason sound test synth-ask               # preview a preset or WAV file
```

The setting is saved in `%LOCALAPPDATA%\ask-reason\settings.json` on Windows. Both Windows and WSL read this single file; from WSL, `ask-reason sound` delegates `get`, `set` and `test` to `ask-reason.exe` so settings and playback work the same way.

Priority order (first match wins):

1. The matched rule's `"sound"` field in `rules.json`
2. The `ASK_REASON_SOUND` environment variable
3. `%LOCALAPPDATA%\ask-reason\settings.json`
4. The built-in default (`crystal-ask`)

## Window colors and test mode

Normal windows use the warm amber/gold **`amber`** preset by default (both dark and light looks follow Windows' app
mode, and Windows 11 matches the caption color to `header_bg`). Test-mode windows use a distinct magenta/purple
**`test`** preset by default.

Six concrete presets are built in (shared with op-reason), plus `default`:

- `default` (resolves to `amber` for normal windows, `test` for test-mode windows)
- `amber`, `blue`, `teal`, `purple`, `slate`, `test`

You can also override any of the 11 color roles (`#RRGGBB`, normalized to lowercase) separately for `normal`/`test` and
`dark`/`light`: `background`, `header_bg`, `surface`, `border`, `accent`, `text`, `secondary`, `code_bg`, `band_bg`,
`caution`, `critical`. Text on `accent` and `caution` automatically switches between black and white for contrast.

```sh
ask-reason color                                         # show current presets and effective colors
ask-reason color get --mode normal --theme dark          # filter by mode and/or theme
ask-reason color list                                    # list presets and the 11 roles
ask-reason color set normal preset teal                  # switch the normal preset
ask-reason color set normal dark header_bg '#2e2214'     # override one role
ask-reason color set normal dark header_bg default       # restore one role to its preset
ask-reason color reset                                   # reset both normal and test to defaults
ask-reason color reset test                              # reset test mode only
ask-reason color preview                                 # open a normal preview window (15 s or until closed)
ask-reason color preview --test                          # open a test-mode preview window (collapsed initially)
```

Color settings live in the same `%LOCALAPPDATA%\ask-reason\settings.json` file alongside `"sound"`, and WSL delegates
`ask-reason color` (except `list`) to `ask-reason.exe`:

```json
{
  "v": 1,
  "sound": "crystal-ask",
  "colors": {
    "normal": {
      "preset": "default",
      "dark": { "header_bg": "#302517" },
      "light": { "accent": "#a84b06" }
    },
    "test": {
      "preset": "default"
    }
  }
}
```

### Test mode (`ASK_REASON_TEST_WINDOW=1`)

Set `ASK_REASON_TEST_WINDOW=1` (or pass `ask-reason show --test-window`) when running automated tests or trying
windows without covering the screen:

- The window opens **collapsed** as a compact card (~64–70 DIP tall); click its header strip to expand or fold again.
- The caption is prefixed with `[TEST] ask-reason — `, a **`TEST`** badge and a dashed border are drawn, and the
  `colors.test` palette is used.
- Windows (WinRT Toast) notifications are always suppressed in test mode so automated test runs never clutter the
  Notification Center. Combine with `ASK_REASON_SOUND=off` to silence audio as well. On WSL, `ASK_REASON_TEST_WINDOW`
  and `ASK_REASON_WIN_NOTIFY` are forwarded to `ask-reason.exe` automatically.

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
| `--test-window` (show) | open in test mode (collapsed initially, `[TEST]` badge, `colors.test` palette) |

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
| 0 | `show`, `close`, `sound`, `color`, `settings` and `hook` are done (the hook denies with its JSON answer, not with its exit code) |
| 1 | the window could not open; `sound`, `color` or `settings` failed to save or run; `hook` with wrong arguments (never 2) |
| 2 | wrong arguments; errors in the rules file (`rules`) or settings file (`sound`, `color`, `settings`) |
| 3 | `run --wait`, `show --wait`: Stop, or no answer in time |
| 126 | `run`: the command was found but could not start |
| 127 | the command, or `ask-reason.exe` (from WSL), was not found |

## Environment variables

| Variable | Meaning |
| --- | --- |
| `ASK_REASON` | the reason of `run` and `show`; written before a command, the reason the hook reads |
| `ASK_REASON_LANG` | `en` or `ja` (overrides `settings.json` `"lang"`; default: English) |
| `ASK_REASON_RULES` | the path of the rules file |
| `ASK_REASON_SOUND` | notification sound (`default`, `off`, a preset name, or an absolute Windows `.wav` path) |
| `ASK_REASON_WIN_NOTIFY` | silent Windows notification (`on` or `off`; overrides `settings.json` `"win_notify"`; always suppressed in test mode) |
| `ASK_REASON_TEST_WINDOW` | set to `1` to open windows in test mode (collapsed initially, `[TEST]` badge, `colors.test` palette, Windows notifications suppressed) |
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
nix develop path:./nix                  # Rust toolchain
cargo fmt --all && cargo clippy --all-targets -- -D warnings && cargo test --workspace
# ask-reason.exe is a Cargo workspace of its own: in crates/ask-reason-win, cargo test --workspace on Windows
# (the portable parts on Linux)
mise install --locked                   # Go release tools (go tool release-notes, go tool windows-dist) and linters
CGO_ENABLED=0 mise exec -- go test ./...
```

See [AGENTS.md](AGENTS.md) for the layout and the rules of this repository.

## License

MIT OR Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
