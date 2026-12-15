//! The platform of the Linux executable: on WSL the windows are `ask-reason.exe`'s ([`crate::wsl`]) and a watcher closes
//! them when their caller ends ([`crate::watch`]); on Linux without WSL there is no window, and the calls are only
//! recorded.

use std::io::Write;
use std::path::{Path, PathBuf};

use ask_reason_core::app::{Asked, EXIT_NOT_FOUND, NoWindow, Platform, Proc, Ran, Shown};
use ask_reason_core::request::{Display, Request};
use ask_reason_core::rules::Os;
use ask_reason_core::sound::Sound;

use crate::{child, procfs, watch, wsl};

pub struct Unix {
    /// `Some` on WSL, with the distribution when it is known.
    wsl: Option<Option<String>>,
}

impl Unix {
    pub fn new() -> Unix {
        Unix {
            wsl: wsl::detect(&|k| std::env::var(k).ok()),
        }
    }

    fn exe(&self) -> Option<PathBuf> {
        wsl::find_exe(&|k| std::env::var(k).ok())
    }

    /// Starts the watcher of a window that stays (WSL): it closes the window when `watch` ends.
    fn watch(&self, req: &Request, watch: Option<&Proc>) {
        if let Some(w) = watch {
            let deadline = ask_reason_core::time::epoch_now() + req.expire as i64 + 60;
            watch::start(&req.id, w, deadline);
        }
    }
}

fn proc_root() -> &'static Path {
    Path::new("/proc")
}

impl Platform for Unix {
    fn os(&self) -> Os {
        if self.wsl.is_some() {
            Os::Wsl
        } else {
            Os::Linux
        }
    }

    fn distro(&self) -> Option<String> {
        self.wsl.clone().flatten()
    }

    fn env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok()
    }

    fn cwd(&self) -> Option<PathBuf> {
        std::env::current_dir().ok()
    }

    fn epoch(&self) -> i64 {
        ask_reason_core::time::epoch_now()
    }

    fn this(&self) -> Option<Proc> {
        procfs::proc_of(proc_root(), std::process::id())
    }

    fn parent(&self) -> Option<Proc> {
        procfs::ancestors(proc_root(), std::process::id())
            .into_iter()
            .next()
    }

    fn ancestor(&self, names: &[&str], fallback: bool) -> Option<Proc> {
        procfs::pick(
            &procfs::ancestors(proc_root(), std::process::id()),
            names,
            fallback,
        )
    }

    fn show(&self, req: &Request, watch: Option<&Proc>) -> Shown {
        if self.wsl.is_none() {
            return Shown::No(NoWindow::Unsupported);
        }
        let Some(exe) = self.exe() else {
            return Shown::No(NoWindow::ExeMissing);
        };
        let shown = wsl::show(&exe, req);
        if shown == Shown::Window && req.display == Display::Window {
            self.watch(req, watch);
        }
        shown
    }

    fn ask(&self, req: &Request, watch: Option<&Proc>) -> Asked {
        if self.wsl.is_none() {
            return Asked::No(NoWindow::Unsupported);
        }
        let Some(exe) = self.exe() else {
            return Asked::No(NoWindow::ExeMissing);
        };
        let asked = wsl::ask(&exe, req);
        if asked == Asked::Continue {
            self.watch(req, watch);
        }
        asked
    }

    fn close(&self, id: &str) {
        if self.wsl.is_some()
            && let Some(exe) = self.exe()
        {
            wsl::close(&exe, id);
        }
    }

    fn run(&self, argv: &[String]) -> Ran {
        child::run(argv)
    }

    fn play_sound(&self, _sound: &Sound) -> Result<(), String> {
        let lang = ask_reason_core::lang::resolve(&|k| self.env(k));
        Err(ask_reason_core::messages::sound_unsupported(lang).to_owned())
    }

    fn sound_remote(
        &self,
        args: &[String],
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Option<i32> {
        self.wsl.as_ref()?;
        let lang = ask_reason_core::lang::resolve(&|k| self.env(k));
        let Some(exe) = self.exe() else {
            let _ = writeln!(
                err,
                "{}{}",
                ask_reason_core::messages::PREFIX,
                ask_reason_core::messages::exe_missing(lang)
            );
            return Some(EXIT_NOT_FOUND);
        };
        Some(wsl::sound(&exe, args, out, err))
    }

    fn color_remote(
        &self,
        args: &[String],
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Option<i32> {
        self.wsl.as_ref()?;
        let lang = ask_reason_core::lang::resolve(&|k| self.env(k));
        let Some(exe) = self.exe() else {
            let _ = writeln!(
                err,
                "{}{}",
                ask_reason_core::messages::PREFIX,
                ask_reason_core::messages::exe_missing(lang)
            );
            return Some(EXIT_NOT_FOUND);
        };
        Some(wsl::color(&exe, args, out, err))
    }

    fn settings_remote(
        &self,
        args: &[String],
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Option<i32> {
        self.wsl.as_ref()?;
        let lang = ask_reason_core::lang::resolve(&|k| self.env(k));
        let Some(exe) = self.exe() else {
            let _ = writeln!(
                err,
                "{}{}",
                ask_reason_core::messages::PREFIX,
                ask_reason_core::messages::exe_missing(lang)
            );
            return Some(EXIT_NOT_FOUND);
        };
        Some(wsl::settings(&exe, args, out, err))
    }
}
