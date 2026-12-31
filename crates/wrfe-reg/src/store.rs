//! The backup and the note of what is on, as files.
//!
//! They stand in a folder of their own, `%LOCALAPPDATA%\WRFE Backup`, not in the program's folder: removing or updating the program
//! never takes the way back away with it.

use crate::{Backup, Hive, Res, reg_file};
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub const BACKUP_FILE: &str = "windows-before-WRFE.json";
pub const REG_FILE: &str = "Put Windows back (double-click).reg";

/// The folder of the backup (`WRFE_BACKUP_DIR` for tests).
pub fn dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("WRFE_BACKUP_DIR") {
        return Some(d.into());
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("WRFE Backup"))
}

/// The backup on disk. `Ok(None)`: there is none; an error: there is one and it cannot be read (it is never written over then).
pub fn load(dir: &Path) -> Res<Option<Backup>> {
    let file = dir.join(BACKUP_FILE);
    let text = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let b: Backup = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    if b.format > crate::FORMAT {
        return Err(format!("{}: made by a newer WRFE", file.display()));
    }
    Ok(Some(b))
}

/// Makes sure the backup is on disk before anything is changed, and gives it back. One that is there is kept as it is: it is from
/// before the first change, and what is registered now may be ours. (Places a newer version touches and an older copy lacks are added.)
pub fn save_first(hive: &dyn Hive, dir: &Path, taken: &str, windows: &str, wrfe: &str) -> Res<Backup> {
    if let Some(mut b) = load(dir)? {
        if !b.covers_all() && b.complete(hive)? {
            write(dir, &b)?;
        }
        return Ok(b);
    }
    let b = Backup::take(hive, taken, windows, wrfe)?;
    write(dir, &b)?;
    match load(dir)? {
        // (read back from the disk: a copy that is not there or not the same is no copy)
        Some(back) if back == b => Ok(b),
        _ => Err("the backup on the disk is not what was written".into()),
    }
}

/// Writes both files, each whole or not at all.
fn write(dir: &Path, b: &Backup) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let json = serde_json::to_string_pretty(b).map_err(|e| e.to_string())?;
    put(&dir.join(BACKUP_FILE), json.as_bytes())?;
    let reg: Vec<u8> = [0xFEFF_u16].into_iter().chain(reg_file(b).encode_utf16()).flat_map(u16::to_le_bytes).collect();
    put(&dir.join(REG_FILE), &reg)
}

fn put(file: &Path, bytes: &[u8]) -> Res<()> {
    let tmp = file.with_extension("tmp");
    let told = |e: std::io::Error| format!("{}: {e}", file.display());
    let mut f = std::fs::File::create(&tmp).map_err(told)?;
    f.write_all(bytes).map_err(told)?;
    f.sync_all().map_err(told)?;
    drop(f);
    std::fs::rename(&tmp, file).map_err(told)
}

/// After a restore that was checked: the copy is put aside under its date, so that the next first change takes a new one.
pub fn retire(dir: &Path, stamp: &str) -> Res<()> {
    for (name, ext) in [(BACKUP_FILE, "json"), (REG_FILE, "reg")] {
        let file = dir.join(name);
        if file.exists() {
            let to = dir.join(format!("used {stamp}.{ext}"));
            let _ = std::fs::remove_file(&to);
            std::fs::rename(&file, &to).map_err(|e| format!("{}: {e}", file.display()))?;
        }
    }
    Ok(())
}
