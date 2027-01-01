//! The running app without a window: the greeting of a second start that opens nothing, the order to quit, and staying ready for a
//! while after an Open or Save window was answered.
//!
//! A pipe of its own (`<instance name>-control`, one-way) and not the launch pipe: the launch pipe turns every line it does not know
//! into a folder to open. `WRFE-Setup.exe` sends [`QUIT_MSG`] here before it changes or removes files.

use std::sync::atomic::{AtomicU64, Ordering};

/// What a second start with `--background` says to the running app, which only takes note of it.
pub const START_MSG: &str = "\u{1}background-start";

/// "Close every window and end." Sent by the setup program before an update or a removal.
pub const QUIT_MSG: &str = "\u{1}quit";

/// The pipe the app listens on for [`QUIT_MSG`] (a test copy with its own instance name has its own).
pub fn app_name() -> String {
    format!("{}-control", rf_win::single_instance::instance_name())
}

/// Listens for the orders above; the lines go to `tx`, the app's message queue.
pub fn serve(tx: futures::channel::mpsc::UnboundedSender<String>) {
    rf_win::single_instance::serve_app(&app_name(), move |m| {
        // (only the orders of this module: a line of any other kind is not a launch argument)
        if m.trim() == QUIT_MSG || m.trim() == START_MSG {
            let _ = tx.unbounded_send(m);
        }
    });
}

/// How long the app stays ready after it answered an Open or Save window, when it was started for that window alone. The next
/// Browse then opens at once instead of after a whole start.
pub const READY_MS: u64 = 10 * 60 * 1000;
/// How often that is looked at.
const CHECK: std::time::Duration = std::time::Duration::from_secs(30);

/// When the last file window was asked for or answered, ms since 1970. 0: this process never answered one.
static LAST_PICK: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A file window was asked for or answered: the time begins again.
pub fn touch() {
    LAST_PICK.store(now_ms(), Ordering::Relaxed);
}

/// Whether the app is to stay although it has no window: a file window was answered a short while ago.
pub fn stays_ready() -> bool {
    ready_at(LAST_PICK.load(Ordering::Relaxed), now_ms())
}

fn ready_at(last: u64, now: u64) -> bool {
    last != 0 && now.saturating_sub(last) < READY_MS
}

/// Looks now and then whether the time is over, and ends the app then when it still has no window.
pub fn watch(cx: &mut gpui::App) {
    static WATCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if WATCHING.swap(true, Ordering::Relaxed) {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(CHECK).await;
            if stays_ready() {
                continue;
            }
            WATCHING.store(false, Ordering::Relaxed);
            cx.update(|cx| crate::last_window::settle(cx, false));
            break;
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_stays_ready_for_a_while_after_a_file_window() {
        assert!(!ready_at(0, 5_000), "a process that never answered one does not stay");
        assert!(ready_at(1_000, 1_000));
        assert!(ready_at(1_000, 1_000 + READY_MS - 1));
        assert!(!ready_at(1_000, 1_000 + READY_MS));
        assert!(ready_at(5_000, 1_000), "a clock that was set back does not end it");
    }
}
