//! Where the user's desktop folder is (it may be moved, to OneDrive for example).

use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::GUID;

/// How long the shell thread may take to answer.
const LIMIT: std::time::Duration = std::time::Duration::from_secs(5);

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let id = *id;
    crate::sta::call(LIMIT, move || unsafe {
        let p = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    })
    .flatten()
}

/// The user's Desktop folder, wherever Windows has put it (`FOLDERID_Desktop`: localised, possibly redirected to OneDrive).
pub fn user_desktop_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Desktop)
}
