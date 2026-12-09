//! `ask-reason` on Linux and WSL: the command line of `ask-reason-core` with the Linux platform. On WSL its windows are
//! those of `ask-reason.exe` on Windows; on Linux without WSL it opens none and only keeps the log.

#[cfg(unix)]
mod child;
#[cfg(unix)]
mod platform;
#[cfg(unix)]
mod procfs;
#[cfg(unix)]
mod watch;
#[cfg(unix)]
mod wsl;

#[cfg(unix)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some(watch::COMMAND) {
        let close = |id: &str| {
            if let Some(exe) = wsl::find_exe(&|k| std::env::var(k).ok()) {
                wsl::close(&exe, id);
            }
        };
        std::process::exit(watch::run(
            &args[1..],
            &close,
            &ask_reason_core::time::epoch_now,
        ));
    }
    let platform = platform::Unix::new();
    let code = ask_reason_core::app::main(
        &args,
        &platform,
        &mut std::io::stdin().lock(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    );
    std::process::exit(code);
}

#[cfg(not(unix))]
fn main() {
    eprintln!("ask-reason: this is the Linux and WSL executable; on Windows use ask-reason.exe");
    std::process::exit(2);
}
