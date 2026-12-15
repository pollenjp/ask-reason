//! ask-reason on Windows as one exe (`ask-reason.exe`): the command line of `ask-reason-core` with the Windows platform
//! ([`platform`]), and the process of a window or toast (`ask-reason.exe __window`).
//!
//! The parts that do not depend on Windows are tested everywhere: the payload of a window's process ([`payload`]), where
//! a window goes on the screen ([`placement`]) and the colors of the two looks ([`theme`]).

pub mod payload;
pub mod placement;
pub mod sounds;
pub mod theme;

#[cfg(windows)]
pub mod platform;
#[cfg(windows)]
mod win;

/// Runs the process of a window (`ask-reason.exe __window`).
#[cfg(windows)]
pub fn window_main() -> i32 {
    win::windowproc::main()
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
