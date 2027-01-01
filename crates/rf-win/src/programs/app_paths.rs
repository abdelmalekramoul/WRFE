//! Where Windows registered a program by its file name (`App Paths`).

use std::path::{Path, PathBuf};

/// The questions the pin rules ask of the machine, so the rules themselves are pure and tested with a made-up disk.
pub trait Disk {
    /// Where Windows registered a program of this file name (`App Paths`), if it did.
    fn registered(&self, exe_name: &str) -> Option<PathBuf>;
}

/// The real machine for [`Disk`].
pub struct RealDisk;

impl Disk for RealDisk {

    fn registered(&self, exe_name: &str) -> Option<PathBuf> {
        let sub = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
        let wow = format!(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
        for (root, path) in [(windows_registry::CURRENT_USER, &sub), (windows_registry::LOCAL_MACHINE, &sub), (windows_registry::LOCAL_MACHINE, &wow)] {
            // read-only: the key is only opened for reading
            let Ok(key) = root.open(path) else { continue };
            // the default value is the program itself; some installers give only `Path`, the folder it is in
            let exe = key.get_string("").ok().map(|s| PathBuf::from(s.trim_matches('"'))).filter(|p| p.exists());
            let in_dir = || key.get_string("Path").ok().and_then(|s| s.split(';').map(|d| Path::new(d.trim().trim_matches('"')).join(exe_name)).find(|p| p.exists()));
            if let Some(p) = exe.or_else(in_dir) {
                return Some(p);
            }
        }
        None
    }

}

