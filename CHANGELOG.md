# Changelog

All notable changes to ask-reason are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/),
and the versions follow [Semantic Versioning](https://semver.org/).

## 0.4.1 — 2026-12-22

- **Application icon.** Added the ask-reason application icon to the READMEs (`docs/images/icon.svg`), embedded the
  multi-size icon (16–256 px) into `ask-reason.exe` and its Windows UI (reason window, settings window, and toast
  window), and set it as the installer icon (`ARPPRODUCTICON`) in `ask-reason-windows.msi`.

## 0.4.0 — 2026-12-20

- **Expanded shell command resolution.** The hook now resolves script and runner invocations through
  `powershell`/`pwsh -File <script>` (including `-File:<script>`), `pwsh <script>`, `bash <script>`, `mise exec`, and
  `npx`, matching against the script or command name and its arguments.
- **Scoped npm package names in `match.program`.** Rules can now specify scoped npm package names such as
  `@playwright/cli` in `match.program` (for example, to match `npx @playwright/cli`).
- **Example rule files.** Added ready-to-copy rule examples under `examples/rules/`:
  `examples/rules/playwright-cli.json` (warns and waits for Continue before `playwright-cli attach --extension`) and
  `examples/rules/disable-defaults.json` (turns off selected default rules with `"disable"`).

## 0.3.0 — 2026-12-16

- **Custom notification sounds.** `ask-reason.exe` embeds eight PCM WAV presets (`crystal-ask` by default,
  `crystal-op`, `marimba-ask`, `marimba-op`, `synth-ask`, `synth-op`, `minimal-ask`, `minimal-op`) and plays them
  asynchronously when a window opens (toasts remain silent). Configure the sound per rule in `rules.json` (`"sound"`),
  via `ASK_REASON_SOUND`, or in `%LOCALAPPDATA%\ask-reason\settings.json` (shared with WSL), and manage it with
  `ask-reason sound` (`get`, `set`, `list`, `test`; WSL delegates to `ask-reason.exe`).
- **Accordion collapse, warm amber default palette, and color customization.** Clicking a window's header strip folds
  it into a compact card (hiding buttons and keeping the 4 px countdown bar while waiting) and expands it again without
  stealing focus. The default palette is now warm amber/gold (`amber`, dark and light, with Windows 11 DWM caption
  color synced to `header_bg`), and all 11 color roles can be customized per mode (`normal` / `test`) and theme
  (`dark` / `light`) across six WCAG AA presets (`amber`, `blue`, `teal`, `purple`, `slate`, `test`) via
  `settings.json` or `ask-reason color` (`get`, `set`, `reset`, `list`, `preview`).
- **Test mode for windows.** `ASK_REASON_TEST_WINDOW=1` (also forwarded from WSL) and `ask-reason show --test-window`
  open windows initially collapsed with a `[TEST]` caption prefix, `TEST` badge, dashed border, and the `colors.test`
  palette.
- **Windows settings GUI and Start Menu shortcut.** A native Win32 settings window (dark/light theme tracking,
  per-monitor DPI awareness, English/Japanese language switching saved to `settings.json`, and single-instance
  foregrounding) opens via `ask-reason settings` (including from WSL), double-clicking `ask-reason.exe` outside a
  terminal, or the Start Menu shortcut. `ask-reason-windows.msi` adds the `StartMenuShortcut` feature (on by default).
- **Silent Windows notifications (WinRT Toast).** Opening a window posts a silent WinRT Toast notification that clears
  automatically when the window closes (or stays in the Windows Notification Center if a waiting window times out).
  Configure it in `settings.json` (`"win_notify"`) or via `ASK_REASON_WIN_NOTIFY`; notifications are always suppressed
  in test mode.

## 0.2.0 — 2026-12-14

- **An installer for Windows**, `ask-reason-windows.msi`, next to `ask-reason-windows.zip` in each release. It installs
  the files of the zip for the current user, without administrator rights, in `%LOCALAPPDATA%\Programs\ask-reason` (or
  a folder you choose), and adds that folder to your user `PATH` (a feature you can leave out). It works without its
  window too (`msiexec /i ask-reason-windows.msi /qn`). The installer of a newer version upgrades the installed one in
  place, in the same folder and with the same features; an older version stops without changing anything. Uninstalling
  removes what it installed and its `PATH` entry, and leaves your rules and the log in `%LOCALAPPDATA%\ask-reason`. Like
  `ask-reason.exe`, it is not signed. See the README's Install section.

## 0.1.0 — 2026-12-09

The first version.

- **A window before an agent asks you for something.** When a command of an AI coding agent will ask you for
  administrator rights or a sign-in, ask-reason shows a window at the top right of the screen first: the reason in
  large letters, what you will be asked and where that screen usually comes, who asks (the agent, its process and
  session), the repository, branch and directory, and the command. Windows of agents that run at the same time do
  not cover each other: they go under each other, or side by side when the screen is too short.
- **Hooks for Claude Code, Codex CLI and Antigravity CLI** (`ask-reason hook claude|codex|agy`), before and after each
  shell command. The hook never approves a command and never changes it: it shows the window, waits for Continue when
  a rule says so, or denies a command that gives no reason. The window closes when the command ends. A command run
  again right after Continue with only op-reason's `OPREASON_` variables put in front of it (Claude Code's auto mode
  leaves a call that a hook rewrote for the agent to run again) takes over the window instead of asking again.
- **Rules**: administrator rights on Windows (`gsudo`, Windows `sudo`, `runas`, `Start-Process -Verb RunAs`; they wait
  for Continue) and sign-ins in the browser (`gh auth login`, `gh auth refresh`, `az login`, `gcloud auth login`,
  `gcloud auth application-default login`, `aws sso login`). A JSON file adds, replaces and turns off rules;
  `ask-reason rules` lists them.
- **The reason** comes from `ASK_REASON` written before the command, else the description of the tool call (Claude
  Code) or its summary (Antigravity).
- **`ask-reason run`** shows the window while a command runs, and **`ask-reason show` / `ask-reason close`** let other
  tools show and close it.
- **Toasts**: a rule can show a small card for four seconds instead of a window.
- **WSL**: the Linux executable reads the rules and keeps the log, and opens its windows through `ask-reason.exe` on
  Windows.
- **The log**: every call as JSON Lines, with secrets in commands masked; `ask-reason log` shows it.
- **English and Japanese** (`ASK_REASON_LANG=ja`), dark and light as Windows' app mode says.
- **A guide for agents**: `ask-reason --skill`.
