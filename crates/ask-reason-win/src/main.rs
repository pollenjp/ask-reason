//! `ask-reason.exe`: the command line on Windows, and the process of a window (`ask-reason.exe __window`).

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if args.first().map(String::as_str) == Some(ask_reason_win::payload::COMMAND) {
        std::process::exit(ask_reason_win::window_main());
    }
    std::process::exit(ask_reason_win::cli_main(&args));
}

#[cfg(not(windows))]
fn main() {
    eprintln!("ask-reason.exe: this is the Windows exe; build it for a Windows target");
    std::process::exit(2);
}
