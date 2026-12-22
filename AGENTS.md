# AGENTS.md

Guidance for coding agents (and people) working in this repository.

ask-reason shows why an AI coding agent runs a command before the command asks the person for something (UAC, a
sign-in in the browser, …): a window with the reason, what is asked, who asks, where, and the command, plus a log. It
runs as hooks of Claude Code, Codex CLI and Antigravity CLI, and around any command (`ask-reason run`). See README.md.

## What goes in this repository

- Do not commit design deliberations, open questions, rejected alternatives, specs, or implementation plans to this
  repository; keep them in the maintainer's private notes. This repository holds code and user-facing documentation
  only (README.md, README.ja.md, CHANGELOG.md, this file, and the guide for agents in `skill/SKILL.md`).
- The same holds for commit messages and pull requests: say what changed, how to use it and how to check it, not how
  the decision was reached. Do not create a folder for design documents.
- This repository is public: do not write the names of private repositories, ticket ids or URLs of a private tracker,
  machine names, or personal data in files, commit messages or pull requests.

## Layout

| Path | What |
| --- | --- |
| `crates/ask-reason-core` | everything that does not depend on the system: the rules, the shell lexers, the reasons, the hooks' input and output, the request handed to a window and its texts (en/ja), the notification sound settings, the log, the masking of secrets, and the command line (`app::main` over the `Platform` trait) |
| `crates/ask-reason` | the Linux and WSL executable: its `Platform` (on WSL the windows are `ask-reason.exe`'s, through `ASK_REASON_PAYLOAD` and `WSLENV`), the watcher that closes a window when its caller ends, `run`'s signals |
| `crates/ask-reason-win` | `ask-reason.exe`, **a Cargo workspace of its own** (the `windows` crate stays out of the main `Cargo.lock`): its `Platform`, the window and the toast (Direct2D, DirectWrite), the 8 embedded WAV presets and Win32 `PlaySoundW` playback, the process of a window (`ask-reason.exe __window`) and its named events |
| `cmd/release-notes`, `cmd/windows-dist`, `internal/` | the pure-Go (`CGO_ENABLED=0`) release tools (`go tool release-notes`, `go tool windows-dist`), declared in root `go.mod` and pinned with `mise.toml` / `mise.lock` and `.golangci.yml` |
| `skill/SKILL.md` | the guide for agents, printed by `ask-reason --skill` |
| `installer/windows` | `ask-reason.wxs`, the per-user Windows installer `ask-reason-windows.msi` (WiX Toolset v3): the files of `ask-reason-windows.zip`, and the folder in the user's `PATH` |
| `.github/workflows` | `ci.yml` (Linux, Go tools, Nix, the core on Windows), `windows-exe.yml` (the exe, its windows on a real desktop, screenshots as the run's artifact, the MSI installed, upgraded and uninstalled), `release.yml` (a draft release from a `v*` tag) |
| `nix/` | the development shell (a flake of its own, read with `path:`); the root `flake.nix` packages the Linux executable |

## Commands

```sh
nix develop path:./nix                                    # Rust toolchain
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --workspace                           # the core, and the Linux executable as a black box

# ask-reason.exe (run cargo from its directory; rust-toolchain.toml pins the toolchain)
cd crates/ask-reason-win
cargo fmt --check -p ask-reason-win
cargo clippy --locked --workspace --all-targets -- -D warnings   # on Linux: the portable parts only
cargo test --locked --workspace

# Go release tools (from the repository root; mise.toml / mise.lock pin Go, golangci-lint v2, govulncheck)
mise install --locked
mise exec -- gofmt -l .
CGO_ENABLED=0 mise exec -- go vet ./...
CGO_ENABLED=0 mise exec -- golangci-lint run
mise exec -- govulncheck ./...
CGO_ENABLED=0 mise exec -- go test ./...
GOOS=windows GOARCH=amd64 CGO_ENABLED=0 mise exec -- go build ./...
CGO_ENABLED=0 mise exec -- go tool release-notes
```

The Windows-only code compiles only for Windows. From Linux, type-check and lint it for the MSVC target (no linking
needed): `rustup target add --toolchain 1.99.1 x86_64-pc-windows-msvc`, then in `crates/ask-reason-win`
`cargo +1.99.1 clippy --target x86_64-pc-windows-msvc --all-targets -- -D warnings`. The build scripts of the host need
a C linker (the development shell has one; set `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER` when cargo comes from
rustup). The windows themselves are checked by `.github/scripts/windows-exe-tests.ps1` in the Windows CI job.

The Windows zip is built by `go tool windows-dist`, and the MSI is built from the zip by `.github/scripts/windows-msi.ps1`
with WiX Toolset v3 (on GitHub's Windows runners; not in the development shell), and `.github/scripts/windows-msi-tests.ps1`
installs, changes, upgrades and uninstalls it in its own CI job.

## Rules of the code

- The hook never approves a command and never changes it, and never exits 2 (agents read 2 as "block"); a hook with
  wrong arguments exits 1. Claude Code and Codex get no output when the command goes on, agy gets
  `{"decision":"allow"}`.
- A window never takes the focus by itself and has no default button; only a press and a release on a button answers.
- Text that comes from outside (reasons, commands, paths, branch names, rule texts) is shown with its invisible and
  direction-changing characters as code points (`invisible`), and commands are masked (`mask`) before they are shown or
  logged.
- Every user-facing text exists in English and Japanese (but for the installer's pages, WiX's own, which are in
  English: the READMEs explain them in both). Keep README.md and README.ja.md in step (same sections, same examples).
- Tests sit next to the code (`#[cfg(test)]`); the command line is tested with a fake `Platform`
  (`crates/ask-reason-core/src/app/tests.rs`).
- `unsafe` blocks carry a `// SAFETY:` comment.
- The MSI's `UpgradeCode` and its components' GUIDs (`installer/windows/ask-reason.wxs`) never change: Windows Installer
  finds the installed version through them to upgrade it. A file added to the zip is added to the `.wxs` too
  (`windows-msi.ps1` stops while they differ).
- Code adapted from op-reason keeps a first line that says so (`Adapted from op-reason (<path>)`).
- A version change goes to `Cargo.toml` and `crates/ask-reason-win/Cargo.toml` together, with its section in
  CHANGELOG.md (`## <version> — <date>`); `go tool release-notes` checks them.
- Dependencies: change versions through the lockfiles, to releases published at least 7 days earlier. GitHub Actions
  are pinned by commit SHA. The flake locks are checked by `flake-lock-age` in CI.
- Commit messages, comments and documentation in this repository are in English, except README.ja.md and the Japanese
  texts of the program.
