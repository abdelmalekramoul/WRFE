//! What this window knows of the setup program (`WRFE-Setup.exe`).
//!
//! WHY THE EXPLORER ITSELF CHANGES NOTHING. Every change to Windows (whose Open and Save windows open, what opens folders, what starts
//! at sign-in) is made by the setup program alone: it saves what was there before the first change and can put it back even when this
//! window does not start. So here we only read whether it is on, and open that program.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui::AnyElement;
use rf_ui::IconName as L;

use crate::settings_view::{button, card};
use crate::t;
use crate::theme::Palette;

/// The setup program's file, beside this one.
pub const SETUP_EXE: &str = "WRFE-Setup.exe";

/// What is switched on now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
    /// Open and Save windows of 64-bit programs open here.
    pub dialogs64: bool,
    /// Those of 32-bit programs.
    pub dialogs32: bool,
    /// Folders and Win+E open here.
    pub default_fm: bool,
}

/// The state as last read. The registry is read at most every two seconds: Settings asks at every draw.
pub fn state() -> State {
    static LAST: Mutex<Option<(Instant, State)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, s)) = *last
        && at.elapsed() < Duration::from_secs(2)
    {
        return s;
    }
    let s = read();
    *last = Some((Instant::now(), s));
    s
}

#[cfg(windows)]
fn read() -> State {
    let (dialogs64, dialogs32) = wrfe_reg::dialogs_on();
    State { dialogs64, dialogs32, default_fm: wrfe_reg::default_fm_on() }
}

#[cfg(not(windows))]
fn read() -> State {
    State::default()
}

/// Reads the state anew into the switches the rest of the program looks at.
pub fn refresh_state() {
    let s = read();
    crate::DEFAULT_FM.store(s.default_fm, std::sync::atomic::Ordering::Relaxed);
    crate::FILE_DIALOGS.store(s.dialogs64 || s.dialogs32, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the dialog DLL is beside this program.
pub fn has_dll() -> bool {
    std::env::current_exe().is_ok_and(|e| e.with_file_name(wrfe_reg::DLL_NAME).exists())
}

fn setup_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?.with_file_name(SETUP_EXE);
    exe.is_file().then_some(exe)
}

/// Opens the setup and test window (`arg`: one of its own switches, or nothing).
pub fn open_setup(arg: &str) {
    let arg = arg.to_string();
    std::thread::spawn(move || {
        let Some(exe) = setup_exe() else {
            log::warn!("{SETUP_EXE} is not beside this program");
            return;
        };
        let mut cmd = std::process::Command::new(exe);
        if !arg.is_empty() {
            cmd.arg(arg);
        }
        if let Err(e) = cmd.spawn() {
            log::warn!("cannot start {SETUP_EXE}: {e}");
        }
    });
}

/// The card that leads there, with what is on now in words.
pub(crate) fn setup_card(p: &Palette) -> AnyElement {
    let s = state();
    let on = |b: bool| if b { t!("Açık") } else { t!("Kapalı") };
    let desc = format!(
        "{} {} (64-bit), {} (32-bit) · {} {}\n{}",
        t!("Aç / Kaydet pencereleri:"),
        on(s.dialogs64),
        on(s.dialogs32),
        t!("Klasörler ve Win+E:"),
        on(s.default_fm),
        t!("Açma, kapatma, sınama ve Windows'u eski hâline döndürme bu pencerede. İlk değişiklikten önce eski ayarlarınız kaydedilir.")
    );
    card(p, L::ShieldCheck, t!("WRFE Kurulum ve Sınama"), Some(&desc), button("wrfe-setup", p, t!("Aç"), |_, _| open_setup("")))
}
