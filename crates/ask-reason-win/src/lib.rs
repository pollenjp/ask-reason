//! ask-reason on Windows as one exe (`ask-reason.exe`): the command line of `ask-reason-core` with the Windows platform
//! ([`platform`]), and the process of a window or toast (`ask-reason.exe __window`).
//!
//! The parts that do not depend on Windows are tested everywhere: the payload of a window's process ([`payload`]), where
//! a window goes on the screen ([`placement`]) and the colors of the two looks ([`theme`]).

pub mod manifest;
pub mod payload;
pub mod placement;
pub mod settings_ui;
pub mod sounds;
pub mod theme;

#[cfg(windows)]
pub mod platform;
#[cfg(windows)]
mod win;

/// Internal subcommand that runs the settings window process (`ask-reason.exe __settings`).
pub const SETTINGS_COMMAND: &str = "__settings";

/// Runs the process of a window (`ask-reason.exe __window`).
#[cfg(windows)]
pub fn window_main() -> i32 {
    win::windowproc::main()
}

/// Runs the process of the settings window (`ask-reason.exe __settings`).
#[cfg(windows)]
pub fn settings_window_main() -> i32 {
    win::settings::run_window()
}

/// Returns true when `ask-reason.exe` was started without a parent terminal (e.g. double-clicked in Explorer).
#[cfg(windows)]
pub fn started_alone() -> bool {
    win::console::started_alone()
}

/// Launches the settings window detached (or brings an open settings window to the front).
#[cfg(windows)]
pub fn launch_settings() -> i32 {
    match win::settings::launch() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("ask-reason: {e}");
            1
        }
    }
}

/// Runs the command line.
#[cfg(windows)]
pub fn cli_main(args: &[String]) -> i32 {
    ask_reason_core::app::main(
        args,
        &platform::Win,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}
