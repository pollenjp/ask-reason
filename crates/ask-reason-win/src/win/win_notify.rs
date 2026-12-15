//! Adapted from op-reason (crates/op-reason-win/src/win/toast.rs).
//!
//! Silent Windows notifications (WinRT `ToastNotification`) synchronized with ask-reason's windows:
//! - Borrows Windows PowerShell's AppUserModelID so notifications work without COM activator registration (including
//!   portable zip installs).
//! - Always sets `<audio silent="true"/>` so Windows does not play its own sound alongside ask-reason's custom
//!   notification sound.
//! - Uses a per-window tag in group [`GROUP`] so [`Pending::hide`] removes the notification from both the screen and
//!   the Windows Notification Center (`Hide` + `RemoveGroupedTagWithId`) when the user interacts or the window closes.
//! - Leaving [`Pending`] un-hidden (when a waiting window times out) keeps the notification in the Notification Center
//!   as a record of what was missed.
//! - Always suppressed in test mode (`req.test_window` or `ASK_REASON_TEST_WINDOW=1`), or when disabled via
//!   `ASK_REASON_WIN_NOTIFY=off` or `settings.json` (`"win_notify": false`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use ask_reason_core::color;
use ask_reason_core::request::Request;
use ask_reason_core::settings::{self, ENV_WIN_NOTIFY};
use ask_reason_core::{sound, view};
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager, ToastNotifier};
use windows::core::HSTRING;

/// Windows PowerShell's AppUserModelID.
pub const AUMID: &str =
    r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe";
/// The group of ask-reason's window notifications in the Windows Notification Center.
pub const GROUP: &str = "ask-reason";

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// Builds the silent toast XML (`<audio silent="true"/>`).
pub(crate) fn build_xml(lines: &[String]) -> String {
    let mut xml = String::from(r#"<toast><visual><binding template="ToastGeneric">"#);
    for l in lines {
        xml.push_str("<text>");
        xml.push_str(&escape_xml(l));
        xml.push_str("</text>");
    }
    xml.push_str(r#"</binding></visual><audio silent="true"/></toast>"#);
    xml
}

struct Shown {
    notifier: ToastNotifier,
    toast: ToastNotification,
    tag: HSTRING,
}

impl Shown {
    /// Removes the notification from the screen and the Windows Notification Center (errors ignored).
    fn remove(&self) {
        let _ = self.notifier.Hide(&self.toast);
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.RemoveGroupedTagWithId(
                &self.tag,
                &HSTRING::from(GROUP),
                &HSTRING::from(AUMID),
            );
        }
    }
}

fn show(lines: &[String], tag: &str) -> windows::core::Result<Shown> {
    let xml = build_xml(lines);
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    let tag_h = HSTRING::from(tag);
    toast.SetTag(&tag_h)?;
    toast.SetGroup(&HSTRING::from(GROUP))?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))?;
    notifier.Show(&toast)?;
    Ok(Shown {
        notifier,
        toast,
        tag: tag_h,
    })
}

/// A silent Windows notification managed on a worker thread so opening a window never blocks on WinRT.
pub struct Pending {
    shown: mpsc::Receiver<bool>,
    hide: Option<mpsc::Sender<()>>,
    removed: mpsc::Receiver<()>,
    hidden: bool,
    skipped: bool,
}

impl Pending {
    /// A no-op notification that never touches WinRT.
    pub fn skipped() -> Pending {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(false);
        let (_removed_tx, removed_rx) = mpsc::channel();
        Pending {
            shown: rx,
            hide: None,
            removed: removed_rx,
            hidden: false,
            skipped: true,
        }
    }

    /// Whether this notification was suppressed (test mode or disabled).
    #[cfg(test)]
    pub fn is_skipped(&self) -> bool {
        self.skipped
    }

    /// Dismisses the notification from both the screen and the Notification Center once shown. Safe to call more than
    /// once.
    pub fn hide(&mut self) {
        if let Some(tx) = self.hide.take() {
            self.hidden = tx.send(()).is_ok();
        }
    }

    /// Waits briefly before process exit so WinRT finishes showing (when kept for a timeout) or removing (when
    /// dismissed via [`Pending::hide`]).
    pub fn finish(self) {
        if self.skipped {
            return;
        }
        let _ = self.shown.recv_timeout(Duration::from_secs(2));
        if self.hidden {
            let _ = self.removed.recv_timeout(Duration::from_secs(2));
        }
    }
}

/// Whether a silent Windows notification should be emitted for `req`.
pub fn should_notify(req: &Request) -> bool {
    let test_window = req.test_window
        || color::is_test_window_env(std::env::var(color::ENV_TEST_WINDOW).ok().as_deref());
    let env_val = std::env::var(ENV_WIN_NOTIFY).ok();
    let settings_val = sound::settings_path(true, &|k| std::env::var(k).ok())
        .and_then(|p| settings::load_general(&p).settings.win_notify);
    settings::resolve_win_notify(
        test_window,
        req.win_notify,
        env_val.as_deref(),
        settings_val,
    )
}

/// Starts showing a silent Windows notification for `req`'s window. Returns [`Pending::skipped`] immediately when
/// suppressed (test mode, `req.win_notify == Some(false)`, `ASK_REASON_WIN_NOTIFY=off`, or `settings.json`
/// `"win_notify": false`).
pub fn start_for_window(req: &Request) -> Pending {
    if !should_notify(req) {
        return Pending::skipped();
    }
    let lines = view::win_notify_lines(req, req.lang());
    spawn(lines)
}

fn spawn(lines: Vec<String>) -> Pending {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let tag = format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    );
    let (tx, rx) = mpsc::channel();
    let (hide_tx, hide_rx) = mpsc::channel::<()>();
    let (removed_tx, removed_rx) = mpsc::channel::<()>();
    thread::spawn(move || match show(&lines, &tag) {
        Ok(shown) => {
            let _ = tx.send(true);
            if hide_rx.recv().is_ok() {
                shown.remove();
                let _ = removed_tx.send(());
            }
        }
        Err(_) => {
            let _ = tx.send(false);
        }
    });
    Pending {
        shown: rx,
        hide: Some(hide_tx),
        removed: removed_rx,
        hidden: false,
        skipped: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ask_reason_core::request::{
        Agent, Both, Caller, Display, Kind, Place, Request, Trigger, VERSION,
    };

    fn sample_req(test_window: bool) -> Request {
        Request {
            v: VERSION,
            id: "notify-test".into(),
            trigger: Trigger::Show,
            lang: "en".into(),
            time: "12:00:00".into(),
            epoch: 0,
            kind: Kind::Uac,
            display: Display::Window,
            wait: true,
            timeout: 60,
            expire: 600,
            rule: Some("gsudo".into()),
            ask: Both::same("Administrator rights (UAC)"),
            where_: Both::default(),
            reason: Some("Check notifications".into()),
            reason_source: None,
            caller: Caller {
                agent: Agent::Claude,
                pid: None,
                session: None,
                terminal: None,
            },
            place: Place::default(),
            command: "gsudo whoami".into(),
            command_chars: 12,
            sound: Some("off".into()),
            test_window,
            lang_from_env: false,
            win_notify: None,
        }
    }

    #[test]
    fn build_xml_is_always_silent_and_escapes_special_chars() {
        let lines = vec![
            "ask-reason — UAC".to_owned(),
            "A & <B> \"C\" 'D'".to_owned(),
        ];
        let xml = build_xml(&lines);
        assert_eq!(
            xml,
            r#"<toast><visual><binding template="ToastGeneric"><text>ask-reason — UAC</text><text>A &amp; &lt;B&gt; &quot;C&quot; &apos;D&apos;</text></binding></visual><audio silent="true"/></toast>"#
        );
    }

    #[test]
    fn test_window_always_skips_win_notify() {
        let req = sample_req(true);
        assert!(!should_notify(&req));
        let mut pending = start_for_window(&req);
        assert!(pending.is_skipped());
        pending.hide();
        pending.finish();
    }

    #[test]
    fn request_win_notify_false_skips() {
        let mut req = sample_req(false);
        req.win_notify = Some(false);
        assert!(!should_notify(&req));
        let pending = start_for_window(&req);
        assert!(pending.is_skipped());
        pending.finish();
    }
}
