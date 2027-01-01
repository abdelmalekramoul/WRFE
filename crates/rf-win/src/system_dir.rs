//! Windows' own System32 folder, as Windows says it is.

use std::path::PathBuf;

/// The system folder from what was found: the known folder if it could be read, else `%SystemRoot%\System32`, else the usual place.
fn system_dir_from(known: Option<PathBuf>, system_root: Option<std::ffi::OsString>) -> PathBuf {
    known.filter(|p| p.is_absolute()).unwrap_or_else(|| {
        let root = system_root.map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        root.join("System32")
    })
}

/// Windows' system folder (`FOLDERID_System`, normally `C:\Windows\System32`).
pub fn system_dir() -> PathBuf {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_System, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    let known = unsafe {
        SHGetKnownFolderPath(&FOLDERID_System, KF_FLAG_DEFAULT, None).ok().and_then(|p| {
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s.map(PathBuf::from)
        })
    };
    system_dir_from(known, std::env::var_os("SystemRoot"))
}
