//! `ask-reason.exe`: the command line on Windows, the process of a window (`ask-reason.exe __window`), and the
//! settings window (`ask-reason.exe settings` / double-clicking `ask-reason.exe` outside a terminal).

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if args.first().map(String::as_str) == Some(ask_reason_win::payload::COMMAND) {
        std::process::exit(ask_reason_win::window_main());
    }
    if args.first().map(String::as_str) == Some(ask_reason_win::SETTINGS_COMMAND) {
        std::process::exit(ask_reason_win::settings_window_main());
    }
    if args.is_empty() && ask_reason_win::started_alone() {
        std::process::exit(ask_reason_win::launch_settings());
    }
    std::process::exit(ask_reason_win::cli_main(&args));
}

#[cfg(not(windows))]
fn main() {
    eprintln!("ask-reason.exe: this is the Windows exe; build it for a Windows target");
    std::process::exit(2);
}
