//! WRFE as the Open / Save window. This DLL is registered (for this user only, HKCU) as the COM server of Windows' FileOpenDialog and
//! FileSaveDialog classes, so apps that ask Windows for the common file window load it. It is built twice, for 64-bit and for 32-bit
//! programs: Windows loads a DLL only into programs of its own kind.
//!
//! Each object wraps Windows' real dialog (taken straight from comdlg32.dll, whatever the registry says): every call the app makes is
//! recorded and passed on to it. `Show` puts up WRFE's window instead (`ipc`), and talks with it for as long as it is up (`com`): what
//! the user does goes to the app as the events it asked for, and what the app changes goes to the window. When WRFE can't be reached,
//! breaks off, or steps back (`safety`), the real dialog is shown, already set up exactly as the app asked.

#![allow(non_snake_case)]

pub mod model;
pub mod proto;
pub mod safety;

#[cfg(windows)]
mod com;
#[cfg(windows)]
mod ipc;
#[cfg(windows)]
mod view;

#[cfg(windows)]
pub use com::{DllCanUnloadNow, DllGetClassObject};

/// The log both sides write to, in WRFE's data folder (kept under 256 KB): which app asked, what answered, and how the app read the
/// result. The setup window lists the programs that were tried from it.
pub const LOG_FILE: &str = "dialog.log";

#[cfg(windows)]
pub(crate) fn log(line: &str) {
    use std::io::Write;
    let Some(dir) = safety::data_dir() else { return };
    let path = dir.join(LOG_FILE);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 << 10) {
        let _ = std::fs::remove_file(&path);
    }
    // (no folder is made: after an uninstall this DLL may still be asked, and must not bring WRFE's folder back)
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let line = format!("{secs} {}[{}] dll{} {}-{} {line}\n", com::exe_name(), std::process::id(), usize::BITS, env!("CARGO_PKG_VERSION"), env!("WRFE_COMMIT"));
        // (in one write: two programs may write at once)
        let _ = f.write_all(line.as_bytes());
    }
}

/// Whether an environment variable's text means yes.
#[cfg(any(windows, test))]
pub(crate) fn says_yes(val: Option<&str>) -> bool {
    val.map(str::trim).is_some_and(|v| v.eq_ignore_ascii_case("1") || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("on"))
}

#[cfg(test)]
mod tests {
    use super::says_yes;

    #[test]
    fn only_a_yes_is_a_yes() {
        for yes in ["1", " true ", "YES", "On"] {
            assert!(says_yes(Some(yes)), "{yes}");
        }
        for no in [None, Some(""), Some("0"), Some("false")] {
            assert!(!says_yes(no), "{no:?}");
        }
    }
}
