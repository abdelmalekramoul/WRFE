//! What the setup program does, without its window: how things stand, switching on and off, putting Windows back, checking that.
//! The registry is behind `wrfe_reg::Hive`, so all of it is tested on one in memory.

use std::path::{Path, PathBuf};

use wrfe_reg::{Backup, Feature, Files, Hive, Mode, Now, Outcome, store};

/// Why WRFE cannot be switched on for file windows on this PC. Windows would refuse to load the DLL there, and a program whose file window
/// cannot be loaded opens none at all: so it is not even tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Never {
    /// An ARM processor: its own programs cannot load a DLL made for Intel and AMD.
    Arm,
    /// Smart App Control lets only signed programs in.
    SmartAppControl,
}

/// What went wrong with a change. Nothing was changed then, or it was put back at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    Never(Never),
    MissingFile(String),
    /// Windows did not load the DLL into the test program of that kind.
    NotLoaded(u32, String),
    Other(String),
}

impl From<String> for Trouble {
    fn from(e: String) -> Trouble {
        Trouble::Other(e)
    }
}

/// Why a test program did not get a file window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Miss {
    /// Windows said no: every program of that kind would get no window.
    Refused(String),
    /// The test program itself did not run, or not in time. Nothing is known then.
    NoAnswer(String),
}

/// Asks a test program of that kind (64 or 32) whether Windows really loads what is registered now.
pub type Try<'a> = &'a dyn Fn(u32) -> Result<(), Miss>;

/// The folders this copy works with.
#[derive(Debug, Clone)]
pub struct Env {
    pub never: Option<Never>,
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
        Some(Env { never: None, files, backup: store::dir()?, data: wrfe_dialog::safety::data_dir()? })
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
    pub on: [bool; 5],
    /// Another program stands there now (its text in the registry).
    pub another: [Option<String>; 5],
    /// A file a feature that is on cannot do without, and that is gone.
    pub missing: Option<String>,
    pub copy: Copy,
    /// Stopped everywhere by the user, whatever is registered.
    pub stopped: bool,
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

/// Switches a feature on (after the copy is safe on the disk) or off again. File windows are tried at once with a real program of that
/// kind: when Windows does not load the DLL, everything goes back before anybody else asks for a window.
pub fn switch(hive: &dyn Hive, env: &Env, feature: Feature, on: bool, now: &str, windows: &str, works: Try) -> Result<(), Trouble> {
    let dialogs = matches!(feature, Feature::Dialogs64 | Feature::Dialogs32);
    if !on {
        off(hive, env, feature)?;
        return watch(hive, env);
    }
    if dialogs && let Some(n) = env.never {
        return Err(Trouble::Never(n));
    }
    let files = env.paths();
    for needed in [files.needed(feature), files.exe.as_str()] {
        if !Path::new(needed).is_file() {
            return Err(Trouble::MissingFile(needed.to_string()));
        }
    }
    let copy = store::save_first(hive, &env.backup, now, windows, env!("CARGO_PKG_VERSION"))?;
    wrfe_reg::apply(hive, feature, &files, &copy)?;
    if dialogs {
        let bits = if feature == Feature::Dialogs64 { 64 } else { 32 };
        if let Err(Miss::Refused(e) | Miss::NoAnswer(e)) = works(bits) {
            off(hive, env, feature)?;
            return Err(Trouble::NotLoaded(bits, e));
        }
    }
    // (stopped everywhere before: with this switch the user starts again)
    forget_stop(env)?;
    watch(hive, env)
}

fn off(hive: &dyn Hive, env: &Env, feature: Feature) -> Result<(), String> {
    let copy = copy_or_fresh(hive, env)?;
    for (place, what) in wrfe_reg::restore(hive, &copy, &[feature], Mode::Ours, &|f| Path::new(f).is_file()) {
        if let Outcome::Failed(e) = what {
            return Err(format!("{}: {e}", place.shown()));
        }
    }
    Ok(())
}

/// The look at sign-in goes with the file windows: on while one of them is.
fn watch(hive: &dyn Hive, env: &Env) -> Result<(), Trouble> {
    let wanted = wrfe_reg::is_on(hive, Feature::Dialogs64)? || wrfe_reg::is_on(hive, Feature::Dialogs32)?;
    if wanted == wrfe_reg::is_on(hive, Feature::Watch)? {
        return Ok(());
    }
    if !wanted {
        return Ok(off(hive, env, Feature::Watch)?);
    }
    let copy = copy_or_fresh(hive, env)?;
    Ok(wrfe_reg::apply(hive, Feature::Watch, &env.paths(), &copy)?)
}

/// The look at sign-in: a file window whose DLL is gone, or that Windows does not load any more, is given back to Windows. Gives the
/// kinds that were, and why.
pub fn look_after(hive: &dyn Hive, env: &Env, works: Try) -> Vec<(Feature, String)> {
    let copy = store::load(&env.backup).ok().flatten();
    let mut out = wrfe_reg::rescue(hive, copy.as_ref(), &|f| Path::new(f).is_file()).unwrap_or_default();
    for (f, bits) in [(Feature::Dialogs64, 64), (Feature::Dialogs32, 32)] {
        // (no answer at all proves nothing: a PC is busy right after the sign-in)
        if wrfe_reg::is_on(hive, f) == Ok(true)
            && let Err(Miss::Refused(e)) = works(bits)
            && off(hive, env, f).is_ok()
        {
            out.push((f, e));
        }
    }
    let _ = watch(hive, env);
    out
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
/// (Programs that have the DLL loaded already get Windows' own window from then on too: it looks whether it is still registered.)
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
    if back.ok() {
        // (nothing is left to start again)
        forget_stop(env)?;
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

// ------------------------------------------------------------------------------------------------ stopping for a while

const FOR_UPDATE: &str = "update";

fn off_file(env: &Env) -> PathBuf {
    env.data.join(wrfe_dialog::safety::OFF_FILE)
}

fn forget_stop(env: &Env) -> Result<(), String> {
    match std::fs::remove_file(off_file(env)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", off_file(env).display())),
        _ => Ok(()),
    }
}

/// Stops WRFE everywhere at once. Two things together: a file that the DLL looks at each time (programs that are open have it loaded
/// already), and nothing of WRFE registered any more, so that a program that starts now does not even load it. What was on is written
/// into the file, for [`go_on`]. `for_update`: only while the files are replaced; a stop of the user's own stays the user's.
pub fn stop(hive: &dyn Hive, env: &Env, for_update: bool) -> Result<(), String> {
    if wrfe_dialog::safety::switched_off(&env.data) {
        return Ok(());
    }
    let mut text = String::new();
    if for_update {
        text.push_str(FOR_UPDATE);
        text.push('\n');
    }
    for f in Feature::ALL {
        if wrfe_reg::is_on(hive, f)? {
            text.push_str(&format!("{f:?}\n"));
        }
    }
    let shown = |e: std::io::Error| format!("{}: {e}", off_file(env).display());
    std::fs::create_dir_all(&env.data).map_err(shown)?;
    std::fs::write(off_file(env), text).map_err(shown)?;
    for f in Feature::ALL {
        if wrfe_reg::any_ours(hive, f)? {
            off(hive, env, f)?;
        }
    }
    Ok(())
}

/// Starts again what was on when WRFE was stopped. What cannot be switched on comes back as trouble.
pub fn go_on(hive: &dyn Hive, env: &Env, now: &str, windows: &str, works: Try) -> Result<Vec<Trouble>, String> {
    let text = std::fs::read_to_string(off_file(env)).unwrap_or_default();
    let mut trouble = Vec::new();
    for f in Feature::ALL {
        if f != Feature::Watch
            && text.lines().any(|l| l.trim() == format!("{f:?}"))
            && let Err(e) = switch(hive, env, f, true, now, windows, works)
        {
            trouble.push(e);
        }
    }
    forget_stop(env)?;
    Ok(trouble)
}

/// Stopped only while the files are replaced.
fn stopped_for_update(env: &Env) -> bool {
    std::fs::read_to_string(off_file(env)).is_ok_and(|t| t.lines().next() == Some(FOR_UPDATE))
}

/// After the files are in place. A first installation switches the file windows on; an update leaves the user's own choice. What cannot be
/// switched on comes back as trouble; the other kind stays on then, and WRFE itself is installed all the same.
pub fn install(hive: &dyn Hive, env: &Env, now: &str, windows: &str, works: Try) -> Result<Vec<Trouble>, String> {
    std::fs::create_dir_all(&env.data).map_err(|e| format!("{}: {e}", env.data.display()))?;
    let first = store::load(&env.backup)?.is_none();
    let mut trouble = Vec::new();
    if first {
        forget_stop(env)?;
        // (the copy first of all, also when nothing can be switched on)
        store::save_first(hive, &env.backup, now, windows, env!("CARGO_PKG_VERSION"))?;
        for f in [Feature::Dialogs64, Feature::Dialogs32] {
            if let Err(e) = switch(hive, env, f, true, now, windows, works) {
                let same_for_both = matches!(e, Trouble::Never(_));
                trouble.push(e);
                if same_for_both {
                    break;
                }
            }
        }
    } else if stopped_for_update(env) {
        return go_on(hive, env, now, windows, works);
    } else {
        // (the places are the same; written again in case the program moved to another folder. Nothing is on while the user has WRFE
        // stopped, so that stays as it is)
        for f in [Feature::Dialogs64, Feature::Dialogs32, Feature::Folders, Feature::Startup] {
            if wrfe_reg::is_on(hive, f)?
                && let Err(e) = switch(hive, env, f, true, now, windows, works)
            {
                trouble.push(e);
            }
        }
    }
    Ok(trouble)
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
        let e = Env { never: None, files: d.join("program"), backup: d.join("backup"), data: d.join("data") };
        std::fs::create_dir_all(&e.files).unwrap();
        for f in ["WRFE.exe", wrfe_reg::SETUP_EXE, wrfe_reg::DLL_NAME, wrfe_reg::DLL_NAME_32] {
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
        assert_eq!(install(&m, &e, "today", "Windows 11", &yes), Ok(vec![]));
        let s = status(&m, &e);
        assert_eq!((s.on, s.copy.clone(), s.missing.clone(), s.stopped), ([true, true, false, false, true], Copy::Saved("today".into()), None, false));
        switch(&m, &e, Feature::Folders, true, "", "", &yes).unwrap();
        switch(&m, &e, Feature::Startup, true, "", "", &yes).unwrap();
        assert_eq!(status(&m, &e).on, [true; 5]);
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
        install(&m, &e, "today", "", &yes).unwrap();
        switch(&m, &e, Feature::Dialogs32, false, "", "", &yes).unwrap();
        // while the files are replaced nothing of ours is registered: a program that starts just then gets Windows' own window
        stop(&m, &e, true).unwrap();
        let s = status(&m, &e);
        assert_eq!((s.on, s.stopped), ([false; 5], true));
        assert_eq!(compare(&m, &e), Ok(Some(0)));
        assert_eq!(install(&m, &e, "tomorrow", "", &yes), Ok(vec![]));
        let s = status(&m, &e);
        assert_eq!((s.on, s.stopped, s.copy), ([true, false, false, false, true], false, Copy::Saved("today".into())));
        // an update that never got to its end can be made good by the button too
        stop(&m, &e, true).unwrap();
        assert_eq!(go_on(&m, &e, "", "", &yes), Ok(vec![]));
        assert_eq!(status(&m, &e).on, [true, false, false, false, true]);
    }

    #[test]
    fn stopped_by_the_user_everything_is_off_until_the_user_starts_it_again() {
        let (_d, e) = env("stopped");
        let m = windows();
        let before = m.state();
        install(&m, &e, "today", "", &yes).unwrap();
        switch(&m, &e, Feature::Folders, true, "", "", &yes).unwrap();
        stop(&m, &e, false).unwrap();
        assert_eq!(m.state(), before);
        // an update in between changes nothing about it
        stop(&m, &e, true).unwrap();
        install(&m, &e, "tomorrow", "", &yes).unwrap();
        let s = status(&m, &e);
        assert_eq!((s.on, s.stopped), ([false; 5], true));
        assert_eq!(go_on(&m, &e, "", "", &yes), Ok(vec![]));
        let s = status(&m, &e);
        assert_eq!((s.on, s.stopped), ([true, true, true, false, true], false));
        // one switch by hand starts just that one
        stop(&m, &e, false).unwrap();
        switch(&m, &e, Feature::Dialogs64, true, "", "", &yes).unwrap();
        let s = status(&m, &e);
        assert_eq!((s.on, s.stopped), ([true, false, false, false, true], false));
        // and putting Windows back ends a stop as well
        stop(&m, &e, false).unwrap();
        assert!(put_back(&m, &e, Mode::Exact).unwrap().ok());
        assert!(!status(&m, &e).stopped);
        assert_eq!(m.state(), before);
    }

    #[test]
    fn an_installation_that_fails_half_way_changes_nothing() {
        let (_d, e) = env("half");
        for n in 0..12 {
            let _ = std::fs::remove_dir_all(&e.backup);
            let m = windows();
            let before = m.state();
            *m.fail_after.borrow_mut() = Some(n);
            let done = switch(&m, &e, Feature::Dialogs64, true, "today", "", &yes);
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
        let t = switch(&m, &e, Feature::Dialogs32, true, "", "", &yes).unwrap_err();
        assert!(matches!(&t, Trouble::MissingFile(f) if f.ends_with(wrfe_reg::DLL_NAME_32)), "{t:?}");
        assert_eq!(m.state(), before);
    }

    #[test]
    fn a_program_that_came_later_keeps_its_place_when_wrfe_goes_and_is_named_before_an_exact_return() {
        let (_d, e) = env("later");
        let m = windows();
        install(&m, &e, "today", "", &yes).unwrap();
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
        assert!(install(&m, &e, "", "", &yes).is_err() && switch(&m, &e, Feature::Startup, true, "", "", &yes).is_err());
        assert_eq!(m.state(), before);
        assert_eq!(std::fs::read(e.backup.join(store::BACKUP_FILE)).unwrap(), b"{ half", "never written over");
    }

    fn yes(_: u32) -> Result<(), Miss> {
        Ok(())
    }

    /// Windows does not load the DLL into 32-bit programs (blocked, or taken away): that kind goes back at once, the other stays.
    #[test]
    fn what_windows_does_not_load_is_not_left_registered() {
        let (_d, e) = env("blocked");
        let m = windows();
        let before = m.state();
        let only64 = |bits: u32| if bits == 64 { Ok(()) } else { Err(Miss::Refused("0x800711C7".to_string())) };
        assert_eq!(install(&m, &e, "today", "", &only64), Ok(vec![Trouble::NotLoaded(32, "0x800711C7".into())]));
        let s = status(&m, &e);
        assert_eq!((s.on, s.copy), ([true, false, false, false, true], Copy::Saved("today".into())));
        // later the other one is blocked too: noticed at the next sign-in, and the look itself goes with the last of them
        assert_eq!(look_after(&m, &e, &|_| Err(Miss::NoAnswer("busy".into()))), [], "no answer proves nothing");
        let gone = look_after(&m, &e, &|_| Err(Miss::Refused("blocked".into())));
        assert_eq!(gone, [(Feature::Dialogs64, "blocked".to_string())]);
        assert_eq!(m.state(), before);
    }

    #[test]
    fn a_dll_that_is_taken_away_later_is_noticed_at_sign_in() {
        let (_d, e) = env("taken");
        let m = windows();
        install(&m, &e, "", "", &yes).unwrap();
        assert_eq!(look_after(&m, &e, &yes), []);
        std::fs::remove_file(e.files.join(wrfe_reg::DLL_NAME)).unwrap();
        let gone = look_after(&m, &e, &yes);
        assert_eq!(gone.iter().map(|(f, _)| *f).collect::<Vec<_>>(), [Feature::Dialogs64]);
        assert_eq!(status(&m, &e).on, [false, true, false, false, true]);
    }

    #[test]
    fn a_pc_that_cannot_load_the_dll_is_left_alone() {
        for n in [Never::Arm, Never::SmartAppControl] {
            let (_d, mut e) = env("never");
            e.never = Some(n);
            let m = windows();
            let before = m.state();
            assert_eq!(install(&m, &e, "today", "", &yes), Ok(vec![Trouble::Never(n)]));
            assert_eq!(m.state(), before);
            // what needs no DLL works there too
            switch(&m, &e, Feature::Folders, true, "", "", &yes).unwrap();
            assert_eq!(status(&m, &e).on, [false, false, true, false, false]);
        }
    }

    #[test]
    fn a_missing_file_is_noticed() {
        let (_d, e) = env("missing");
        let m = windows();
        install(&m, &e, "", "", &yes).unwrap();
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
        install(&m, &e, "", "", &yes).unwrap();
        std::fs::remove_dir_all(&e.backup).unwrap();
        let back = uninstall(&m, &e, "x").unwrap();
        assert!(back.ok());
        for f in Feature::ALL {
            assert!(!wrfe_reg::any_ours(&m, f).unwrap());
        }
        assert_eq!(m.state().text_at(r"Software\Microsoft\Windows\CurrentVersion\Run", "OneDrive"), before.text_at(r"Software\Microsoft\Windows\CurrentVersion\Run", "OneDrive"));
    }
}
