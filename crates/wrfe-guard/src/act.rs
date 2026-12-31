//! What the setup program does, without its window: how things stand, switching on and off, putting Windows back, checking that.
//! The registry is behind `wrfe_reg::Hive`, so all of it is tested on one in memory.

use std::path::{Path, PathBuf};

use wrfe_reg::{Backup, Feature, Files, Hive, Mode, Now, Outcome, store};

/// The folders this copy works with.
#[derive(Debug, Clone)]
pub struct Env {
    /// The program's files.
    pub files: PathBuf,
    /// The copy of Windows' settings from before WRFE.
    pub backup: PathBuf,
    /// WRFE's own data (its log, the switch that stops it everywhere).
    pub data: PathBuf,
}

impl Env {
    pub fn of_this_program() -> Option<Env> {
        let files = std::env::current_exe().ok()?.parent()?.to_path_buf();
        Some(Env { files, backup: store::dir()?, data: wrfe_dialog::safety::data_dir()? })
    }

    fn paths(&self) -> Files {
        Files::in_dir(&self.files)
    }
}

/// The copy of what was there before.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Copy {
    #[default]
    None,
    /// Taken then.
    Saved(String),
    Broken(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Status {
    /// For each of [`Feature::ALL`]: it is on.
    pub on: [bool; 4],
    /// Another program stands there now (its text in the registry).
    pub another: [Option<String>; 4],
    /// A file a feature that is on cannot do without, and that is gone.
    pub missing: Option<String>,
    pub copy: Copy,
    /// Stopped everywhere by the user, whatever is registered.
    pub stopped: bool,
}

pub fn at(f: Feature) -> usize {
    Feature::ALL.iter().position(|x| *x == f).unwrap_or(0)
}

pub fn status(hive: &dyn Hive, env: &Env) -> Status {
    let mut s = Status { stopped: wrfe_dialog::safety::switched_off(&env.data), ..Default::default() };
    for (i, f) in Feature::ALL.into_iter().enumerate() {
        s.on[i] = wrfe_reg::is_on(hive, f).unwrap_or(false);
        s.another[i] = f.places().iter().find_map(|p| wrfe_reg::text_now(hive, p).ok().flatten().filter(|_| wrfe_reg::place_now(hive, p) == Ok(Now::Another)));
        if s.missing.is_none() && let Ok(Some(file)) = wrfe_reg::registered_file(hive, f) {
            // (what is registered, and WRFE itself, without which the DLL hands everything back to Windows)
            let exe = env.paths().exe;
            s.missing = [file, exe].into_iter().find(|f| !Path::new(f).is_file());
        }
    }
    s.copy = match store::load(&env.backup) {
        Ok(None) => Copy::None,
        Ok(Some(b)) => Copy::Saved(b.taken),
        Err(e) => Copy::Broken(e),
    };
    s
}

/// Switches a feature on (after the copy is safe on the disk) or off again.
pub fn switch(hive: &dyn Hive, env: &Env, feature: Feature, on: bool, now: &str, windows: &str) -> Result<(), String> {
    if on {
        let files = env.paths();
        for needed in [files.needed(feature), files.exe.as_str()] {
            if !Path::new(needed).is_file() {
                return Err(needed.to_string());
            }
        }
        let copy = store::save_first(hive, &env.backup, now, windows, env!("CARGO_PKG_VERSION"))?;
        return wrfe_reg::apply(hive, feature, &files, &copy);
    }
    let copy = copy_or_fresh(hive, env)?;
    for (place, what) in wrfe_reg::restore(hive, &copy, &[feature], Mode::Ours, &|f| Path::new(f).is_file()) {
        if let Outcome::Failed(e) = what {
            return Err(format!("{}: {e}", place.shown()));
        }
    }
    Ok(())
}

/// The copy; without one (somebody deleted it) one of now, in which our own places count as "nothing was there".
fn copy_or_fresh(hive: &dyn Hive, env: &Env) -> Result<Backup, String> {
    match store::load(&env.backup)? {
        Some(b) => Ok(b),
        None => Backup::take(hive, "", "", ""),
    }
}

/// How putting back went.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Back {
    /// The places that were compared with the copy afterwards and are the same.
    pub same: usize,
    /// Programs that were registered before WRFE and are gone now: Windows' own window is used there.
    pub instead: Vec<String>,
    /// Places another program has taken since; left to it.
    pub left: Vec<String>,
    pub failed: Vec<String>,
}

impl Back {
    pub fn ok(&self) -> bool {
        self.failed.is_empty()
    }
}

/// Puts Windows back. [`Mode::Exact`]: every place as in the copy ("as it was"); [`Mode::Ours`]: only where WRFE stands (removing it).
pub fn put_back(hive: &dyn Hive, env: &Env, mode: Mode) -> Result<Back, String> {
    let copy = copy_or_fresh(hive, env)?;
    let mut back = Back::default();
    for (place, what) in wrfe_reg::restore(hive, &copy, &Feature::ALL, mode, &|f| Path::new(f).is_file()) {
        match what {
            Outcome::Restored | Outcome::Unchanged => back.same += 1,
            Outcome::WindowsInstead(f) => back.instead.push(f),
            Outcome::LeftToAnother(t) => back.left.push(t),
            Outcome::Failed(e) => back.failed.push(format!("{}: {e}", place.shown())),
        }
    }
    // (asked again of the registry itself: "back" is said only when nothing of ours is found)
    for f in Feature::ALL {
        match wrfe_reg::any_ours(hive, f) {
            Ok(false) => {}
            Ok(true) => back.failed.push(format!("{f:?}: still registered")),
            Err(e) => back.failed.push(format!("{f:?}: {e}")),
        }
    }
    Ok(back)
}

/// How many places are not as in the copy. `None`: there is no copy.
pub fn compare(hive: &dyn Hive, env: &Env) -> Result<Option<usize>, String> {
    let Some(copy) = store::load(&env.backup)? else { return Ok(None) };
    Ok(Some(wrfe_reg::differences(hive, &copy)?.len()))
}

/// Programs that would lose their place if everything went back exactly.
pub fn in_the_way(hive: &dyn Hive, env: &Env) -> Vec<String> {
    let Ok(Some(copy)) = store::load(&env.backup) else { return Vec::new() };
    let Ok(diff) = wrfe_reg::differences(hive, &copy) else { return Vec::new() };
    let mut out: Vec<String> = diff.into_iter().filter(|(_, now)| *now == Now::Another).filter_map(|(p, _)| wrfe_reg::text_now(hive, &p).ok().flatten()).collect();
    out.dedup();
    out
}

/// Stops WRFE in every program at once, or lets it go on.
pub fn stop_everywhere(env: &Env, stop: bool) -> std::io::Result<()> {
    let file = env.data.join(wrfe_dialog::safety::OFF_FILE);
    if stop {
        std::fs::create_dir_all(&env.data)?;
        return std::fs::write(file, b"");
    }
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// After the files are in place. A first installation switches the file windows on; an update leaves the user's own choice.
pub fn install(hive: &dyn Hive, env: &Env, now: &str, windows: &str) -> Result<(), String> {
    std::fs::create_dir_all(&env.data).map_err(|e| format!("{}: {e}", env.data.display()))?;
    let first = store::load(&env.backup)?.is_none();
    if first {
        for f in [Feature::Dialogs64, Feature::Dialogs32] {
            if let Err(e) = switch(hive, env, f, true, now, windows) {
                // (all or nothing: a half installation is put back at once)
                let _ = put_back(hive, env, Mode::Exact);
                return Err(e);
            }
        }
    } else {
        // (the places are the same; written again in case the program moved to another folder)
        let copy = store::save_first(hive, &env.backup, now, windows, env!("CARGO_PKG_VERSION"))?;
        for f in Feature::ALL {
            if wrfe_reg::is_on(hive, f)? {
                wrfe_reg::apply(hive, f, &env.paths(), &copy)?;
            }
        }
    }
    stop_everywhere(env, false).map_err(|e| e.to_string())
}

/// Before the files go: Windows is put back and that is checked. An error: the files must stay.
pub fn uninstall(hive: &dyn Hive, env: &Env, stamp: &str) -> Result<Back, String> {
    let back = put_back(hive, env, Mode::Ours)?;
    if !back.ok() {
        return Err(back.failed.join("\n"));
    }
    // (put aside, not deleted: it stays readable, and a later installation takes a new one)
    store::retire(&env.backup, stamp)?;
    Ok(back)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wrfe_reg::mem::Mem;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn env(name: &str) -> (Dir, Env) {
        let d = std::env::temp_dir().join(format!("wrfe-guard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let e = Env { files: d.join("program"), backup: d.join("backup"), data: d.join("data") };
        std::fs::create_dir_all(&e.files).unwrap();
        for f in ["WRFE.exe", wrfe_reg::DLL_NAME, wrfe_reg::DLL_NAME_32] {
            std::fs::write(e.files.join(f), b"x").unwrap();
        }
        (Dir(d), e)
    }

    /// A Windows with a few things of its own at the places, as a real one has.
    fn windows() -> Mem {
        let m = Mem::default();
        m.text(r"Software\Classes\Folder\shell", "", "");
        m.text(r"Software\Microsoft\Windows\CurrentVersion\Run", "OneDrive", r"C:\OneDrive.exe");
        m
    }

    #[test]
    fn a_first_installation_switches_both_kinds_on_and_removing_leaves_no_trace() {
        let (_d, e) = env("first");
        let m = windows();
        let before = m.state();
        assert_eq!(status(&m, &e), Status::default());
        install(&m, &e, "today", "Windows 11").unwrap();
        let s = status(&m, &e);
        assert_eq!((s.on, s.copy.clone(), s.missing.clone(), s.stopped), ([true, true, false, false], Copy::Saved("today".into()), None, false));
        switch(&m, &e, Feature::Folders, true, "", "").unwrap();
        switch(&m, &e, Feature::Startup, true, "", "").unwrap();
        assert_eq!(status(&m, &e).on, [true; 4]);
        assert!(compare(&m, &e).unwrap().unwrap() > 0);
        let back = uninstall(&m, &e, "later").unwrap();
        assert!(back.ok() && back.instead.is_empty() && back.left.is_empty());
        assert_eq!(m.state(), before, "the registry is byte for byte as it was");
        assert_eq!(status(&m, &e).copy, Copy::None, "the next first change takes a new copy");
        assert!(e.backup.join("used later.json").exists(), "the old one is still there to look at");
    }

    #[test]
    fn an_update_keeps_the_users_choice() {
        let (_d, e) = env("update");
        let m = windows();
        install(&m, &e, "today", "").unwrap();
        switch(&m, &e, Feature::Dialogs32, false, "", "").unwrap();
        stop_everywhere(&e, true).unwrap();
        assert!(status(&m, &e).stopped);
        install(&m, &e, "tomorrow", "").unwrap();
        let s = status(&m, &e);
        assert_eq!((s.on, s.stopped, s.copy), ([true, false, false, false], false, Copy::Saved("today".into())));
    }

    #[test]
    fn an_installation_that_fails_half_way_changes_nothing() {
        let (_d, e) = env("half");
        for n in 0..12 {
            let _ = std::fs::remove_dir_all(&e.backup);
            let m = windows();
            let before = m.state();
            *m.fail_after.borrow_mut() = Some(n);
            let done = install(&m, &e, "today", "");
            // (a real registry that refused one write takes the next: the way back is not blocked)
            *m.fail_after.borrow_mut() = None;
            if done.is_err() {
                let _ = put_back(&m, &e, Mode::Exact);
                assert_eq!(m.state(), before, "after {n} writes");
            }
        }
        // a file that is not there: refused before anything is touched
        let m = windows();
        let before = m.state();
        std::fs::remove_file(e.files.join(wrfe_reg::DLL_NAME_32)).unwrap();
        let _ = std::fs::remove_dir_all(&e.backup);
        assert!(install(&m, &e, "", "").unwrap_err().ends_with(wrfe_reg::DLL_NAME_32));
        assert_eq!(m.state(), before);
    }

    #[test]
    fn a_program_that_came_later_keeps_its_place_when_wrfe_goes_and_is_named_before_an_exact_return() {
        let (_d, e) = env("later");
        let m = windows();
        install(&m, &e, "today", "").unwrap();
        let key = format!(r"Software\Classes\CLSID\{}\InprocServer32", wrfe_reg::OPEN_CLSID);
        m.text(&key, "", r"C:\other\dialog.dll");
        assert_eq!(status(&m, &e).another[0].as_deref(), Some(r"C:\other\dialog.dll"));
        assert_eq!(in_the_way(&m, &e), [r"C:\other\dialog.dll"]);
        let back = put_back(&m, &e, Mode::Ours).unwrap();
        assert_eq!(back.left, [r"C:\other\dialog.dll"]);
        assert!(back.ok());
        assert_eq!(status(&m, &e).another[0].as_deref(), Some(r"C:\other\dialog.dll"));
        let back = put_back(&m, &e, Mode::Exact).unwrap();
        assert!(back.ok() && status(&m, &e).another[0].is_none());
        assert_eq!(compare(&m, &e), Ok(Some(0)));
    }

    #[test]
    fn a_damaged_copy_stops_every_change() {
        let (_d, e) = env("damaged");
        let m = windows();
        std::fs::create_dir_all(&e.backup).unwrap();
        std::fs::write(e.backup.join(store::BACKUP_FILE), b"{ half").unwrap();
        let before = m.state();
        assert!(matches!(status(&m, &e).copy, Copy::Broken(_)));
        assert!(install(&m, &e, "", "").is_err() && switch(&m, &e, Feature::Startup, true, "", "").is_err());
        assert_eq!(m.state(), before);
        assert_eq!(std::fs::read(e.backup.join(store::BACKUP_FILE)).unwrap(), b"{ half", "never written over");
    }

    #[test]
    fn a_missing_file_is_noticed() {
        let (_d, e) = env("missing");
        let m = windows();
        install(&m, &e, "", "").unwrap();
        std::fs::remove_file(e.files.join("WRFE.exe")).unwrap();
        assert!(status(&m, &e).missing.unwrap().ends_with("WRFE.exe"));
        // and Windows can still be put back without it
        assert!(put_back(&m, &e, Mode::Exact).unwrap().ok());
    }

    #[test]
    fn without_a_copy_only_what_is_ours_goes() {
        let (_d, e) = env("nocopy");
        let m = windows();
        let before = m.state();
        install(&m, &e, "", "").unwrap();
        std::fs::remove_dir_all(&e.backup).unwrap();
        let back = uninstall(&m, &e, "x").unwrap();
        assert!(back.ok());
        for f in Feature::ALL {
            assert!(!wrfe_reg::any_ours(&m, f).unwrap());
        }
        assert_eq!(m.state().text_at(r"Software\Microsoft\Windows\CurrentVersion\Run", "OneDrive"), before.text_at(r"Software\Microsoft\Windows\CurrentVersion\Run", "OneDrive"));
    }
}
