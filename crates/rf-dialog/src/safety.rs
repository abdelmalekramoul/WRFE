//! The brakes: when an app gets Windows' own window although WRFE is switched on. All of it is files in `%LOCALAPPDATA%\WRFE`, looked
//! at each time an app asks, so that a DLL which an app loaded hours ago follows them too.
//!
//! * `dialogs-off`: WRFE steps back everywhere, at once. Written before WRFE is removed, and by "stop now" in the setup window.
//! * `asking/<program>.<process id>`: there while a file window of that program is up. When the program is gone and the mark is still
//!   there, it ended in the middle of it: that is a strike.
//! * `dialog-strikes.txt`: strikes for each program. [`STRIKES`] in a row, and that program gets Windows' window until the user says
//!   otherwise; one good answer in between clears them.

use std::path::{Path, PathBuf};

pub const OFF_FILE: &str = "dialogs-off";
pub const ASKING_DIR: &str = "asking";
pub const STRIKES_FILE: &str = "dialog-strikes.txt";
pub const STRIKES: u32 = 2;

/// WRFE's data folder (a test copy, `WRFE_CONFIG_DIR`, has its own).
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("WRFE_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    std::env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("WRFE"))
}

pub fn switched_off(dir: &Path) -> bool {
    dir.join(OFF_FILE).exists()
}

/// `(program, strikes)` from the file's text; the program in lower case.
pub fn read_strikes(text: &str) -> Vec<(String, u32)> {
    text.lines()
        .filter_map(|l| l.rsplit_once('\t'))
        .filter_map(|(app, n)| Some((app.trim().to_lowercase(), n.trim().parse().ok()?)))
        .filter(|(app, _)| !app.is_empty())
        .collect()
}

fn load(dir: &Path) -> Vec<(String, u32)> {
    std::fs::read_to_string(dir.join(STRIKES_FILE)).map(|t| read_strikes(&t)).unwrap_or_default()
}

fn save(dir: &Path, all: &[(String, u32)]) {
    let path = dir.join(STRIKES_FILE);
    if all.is_empty() {
        let _ = std::fs::remove_file(path);
        return;
    }
    let text: String = all.iter().map(|(a, n)| format!("{a}\t{n}\n")).collect();
    let _ = std::fs::write(path, text);
}

/// The programs WRFE stepped back for.
pub fn stepped_back(dir: &Path) -> Vec<String> {
    load(dir).into_iter().filter(|(_, n)| *n >= STRIKES).map(|(a, _)| a).collect()
}

/// Gives `app` WRFE's window back (or forgets its strikes after a good answer).
pub fn forgive(dir: &Path, app: &str) {
    let mut all = load(dir);
    let before = all.len();
    all.retain(|(a, _)| *a != app.to_lowercase());
    if all.len() != before {
        save(dir, &all);
    }
}

/// Whether `app` gets Windows' window because it ended in the middle of ours too often. Marks of processes that are gone are counted
/// and cleared away here. `alive`: whether a process with that id still runs.
pub fn steps_back(dir: &Path, app: &str, alive: impl Fn(u32) -> bool) -> bool {
    let app = app.to_lowercase();
    let mut all = load(dir);
    let mut fell = 0;
    if let Ok(marks) = std::fs::read_dir(dir.join(ASKING_DIR)) {
        for m in marks.flatten() {
            let name = m.file_name().to_string_lossy().into_owned();
            let Some((who, pid)) = name.rsplit_once('.') else { continue };
            let Ok(pid) = pid.parse::<u32>() else { continue };
            if who == app && !alive(pid) && std::fs::remove_file(m.path()).is_ok() {
                fell += 1;
            }
        }
    }
    let at = all.iter().position(|(a, _)| *a == app);
    if fell > 0 {
        // (several marks of one program: its processes ended together, once)
        match at {
            Some(i) => all[i].1 += 1,
            None => all.push((app.clone(), 1)),
        }
        save(dir, &all);
    }
    all.iter().any(|(a, n)| *a == app && *n >= STRIKES)
}

/// The mark that `app` has a window of ours up. It goes with this value, however the call ends; only a program that dies leaves it.
pub struct Asking(Option<PathBuf>);

impl Asking {
    pub fn mark(dir: &Path, app: &str, pid: u32) -> Asking {
        // (no data folder: WRFE was removed, and a DLL still loaded somewhere must not bring the folder back)
        if app.is_empty() || !dir.is_dir() {
            return Asking(None);
        }
        let at = dir.join(ASKING_DIR);
        let _ = std::fs::create_dir(&at);
        let path = at.join(format!("{}.{pid}", app.to_lowercase()));
        Asking(std::fs::write(&path, b"").is_ok().then_some(path))
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wrfe-safety-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_program_that_dies_twice_under_our_window_gets_windows_own() {
        let d = dir("twice");
        let dead = |_| false;
        // it ends well: no mark, no strike
        drop(Asking::mark(&d, "App.exe", 10));
        assert!(!steps_back(&d, "app.exe", dead));
        // it dies: the mark stays (the value is never dropped)
        std::mem::forget(Asking::mark(&d, "App.exe", 11));
        assert!(!steps_back(&d, "APP.exe", dead), "one strike is not enough");
        assert!(!steps_back(&d, "app.exe", dead), "and it is counted once");
        std::mem::forget(Asking::mark(&d, "App.exe", 12));
        assert!(steps_back(&d, "app.exe", dead));
        assert_eq!(stepped_back(&d), ["app.exe"]);
        assert!(!steps_back(&d, "other.exe", dead), "only that program");
        forgive(&d, "App.EXE");
        assert!(!steps_back(&d, "app.exe", dead) && stepped_back(&d).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_good_answer_clears_a_strike_and_a_running_program_is_none() {
        let d = dir("clears");
        std::mem::forget(Asking::mark(&d, "a.exe", 7));
        assert!(!steps_back(&d, "a.exe", |pid| pid == 7), "it still runs: another window of it asks now");
        assert!(d.join(ASKING_DIR).join("a.exe.7").exists());
        assert!(!steps_back(&d, "a.exe", |_| false));
        forgive(&d, "a.exe");
        std::mem::forget(Asking::mark(&d, "a.exe", 8));
        assert!(!steps_back(&d, "a.exe", |_| false), "the first strike was forgiven");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn nothing_is_written_where_wrfe_is_gone() {
        let d = dir("gone");
        std::fs::remove_dir_all(&d).unwrap();
        drop(Asking::mark(&d, "a.exe", 1));
        assert!(!steps_back(&d, "a.exe", |_| false));
        forgive(&d, "a.exe");
        assert!(!d.exists());
        assert!(!switched_off(&d));
    }

    #[test]
    fn the_off_file_stops_everything() {
        let d = dir("off");
        assert!(!switched_off(&d));
        std::fs::write(d.join(OFF_FILE), b"").unwrap();
        assert!(switched_off(&d));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_damaged_strikes_file_harms_nobody() {
        assert_eq!(read_strikes("a.exe\t2\nnonsense\n\t3\nb.exe\tx\nC.exe\t1"), [("a.exe".to_string(), 2), ("c.exe".to_string(), 1)]);
    }
}
