---
name: ask-reason
description: >-
  Use when a command you run will ask the person for something (administrator rights through UAC, gsudo or Windows
  sudo, browser tab access through Playwright Extension such as playwright-cli attach --extension, a sign-in in the web
  browser such as gh auth login, az login, gcloud auth login or aws sso login, or anything a rule of ask-reason names)
  on a machine where ask-reason's hook stands in front of your shell tool, or when that hook denied a command for a
  missing reason, or because the person chose Stop or did not answer. Covers how to give the reason (ASK_REASON before
  the command, or ask-reason run --reason), what to do when a command is denied, and why you must not run a stopped
  command again.
---

# ask-reason

ask-reason shows the person **why** you run a command before the command asks them for something: a window at the
top right of the screen with your reason, what the command will ask for (administrator rights, a sign-in in the
browser, …), who asks (you, your process and session), the repository, branch and directory, and the command. It also
keeps a log of these calls (`ask-reason log`). A hook runs before each of your shell commands; it never approves a
command, it only shows the window, waits for the person when a rule says so, or denies the command.

## Give a reason

Write one sentence: what for, and what the command does. The person reads it before they approve the screen that
follows; "needed" or "test" is not a reason.

Bash (and Git Bash), right before the command:

```sh
ASK_REASON='sign in to GitHub so that I can push the fix to origin' gh auth login --web
```

PowerShell, as a statement before the command:

```powershell
$env:ASK_REASON = 'restart the print spooler that hangs the build'; gsudo Restart-Service Spooler
```

- In Claude Code, the description of the Bash or PowerShell call is the reason when the command has none: write a
  description that says what for. `ASK_REASON` in the command comes first.
- In Antigravity, your summary of the command (`toolSummary`) is the reason when the command has none.
- Codex has no description: write `ASK_REASON` in the command.
- The hook reads the command and does not change it. It sees the commands it can read in the text (also through
  `bash -c '…'`, `bash <script>`, `env`, `timeout`, `nix develop --command`, `mise exec`, `npx`, `pwsh -Command '…'`,
  `powershell`/`pwsh -File <script>`, `pwsh <script>`), not what runs inside a script file.
- From a script or a terminal, wrap the command: `ask-reason run --reason '<why>' -- <command…>`. The window stays
  while the command runs; `ask-reason run` exits with the command's exit code.

## When the hook denies a command

- **No reason**: the command matched a rule that needs one. Run it again with `ASK_REASON` (above).
- **The person chose Stop** (pressed Stop or closed the window): do not run the command again, not even reworded or
  wrapped. Ask the person what to do.
- **Nobody answered in time** (60 seconds by default; the denial says that the time ran out, not Stop): do not run it
  again by yourself. Tell the person that the time ran out and ask whether to try again.
- **No window could be shown** (for example `ask-reason.exe` was not found from WSL): do not run it again; tell the
  person.

## Things to know

- Some rules wait: the window shows Continue and Stop, and the command does not start until the person clicks
  Continue. Give such a tool call a long timeout.
- A screen that asks for approval without ask-reason's window is a warning sign for the person: do not try to make
  such a screen come some other way (another tool, a script) to get around the window.
- Secrets in commands (`--password`, `--token`, `name=value`) are masked in the window and the log, but keep them off
  command lines anyway.
- `ask-reason rules` lists the rules in effect; `ask-reason log` shows the calls of the last day; `ask-reason settings` opens the Windows settings window (also from WSL, or `get`/`set` `lang`, `win-notify`, `start-menu`); `ask-reason sound` manages the window notification sound; `ask-reason color` manages window color presets and role overrides. Set `ASK_REASON_TEST_WINDOW=1` (and `ASK_REASON_SOUND=off`) during automated tests so windows open collapsed and silent Windows notifications are suppressed.
