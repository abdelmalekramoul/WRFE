use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

/// A registry in memory. `fail_after`: how many writes work before every further one fails.
#[derive(Default)]
struct Mem {
    root: RefCell<Node>,
    fail_after: RefCell<Option<usize>>,
}

impl Mem {
    fn count(&self) -> Res<()> {
        if let Some(n) = self.fail_after.borrow_mut().as_mut() {
            if *n == 0 {
                return Err("denied".into());
            }
            *n -= 1;
        }
        Ok(())
    }
    fn at<R>(&self, path: &str, f: impl FnOnce(Option<&mut Node>) -> R) -> R {
        let mut root = self.root.borrow_mut();
        let mut at: Option<&mut Node> = Some(&mut root);
        for part in path.split('\\').filter(|p| !p.is_empty()) {
            at = at.and_then(|n| {
                let name = n.keys.keys().find(|k| k.eq_ignore_ascii_case(part)).cloned()?;
                n.keys.get_mut(&name)
            });
        }
        f(at)
    }
    fn text(&self, path: &str, name: &str, text: &str) {
        self.create(path).unwrap();
        self.set(path, name, &Val::text(text)).unwrap();
    }
    fn state(&self) -> Node {
        self.root.borrow().clone()
    }
}

impl Hive for Mem {
    fn read(&self, path: &str) -> Res<Option<Node>> {
        Ok(self.at(path, |n| n.map(|n| n.clone())))
    }
    fn exists(&self, path: &str) -> Res<bool> {
        Ok(self.at(path, |n| n.is_some()))
    }
    fn create(&self, path: &str) -> Res<()> {
        self.count()?;
        let mut root = self.root.borrow_mut();
        let mut at: &mut Node = &mut root;
        for part in path.split('\\') {
            let name = at.keys.keys().find(|k| k.eq_ignore_ascii_case(part)).cloned().unwrap_or_else(|| part.to_string());
            at = at.keys.entry(name).or_default();
        }
        Ok(())
    }
    fn set(&self, path: &str, name: &str, val: &Val) -> Res<()> {
        self.count()?;
        self.at(path, |n| n.unwrap().values.insert(name.to_string(), val.clone()));
        Ok(())
    }
    fn get(&self, path: &str, name: &str) -> Res<Option<Val>> {
        Ok(self.at(path, |n| n.and_then(|n| n.values.get(name).cloned())))
    }
    fn remove_value(&self, path: &str, name: &str) -> Res<()> {
        self.at(path, |n| n.map(|n| n.values.remove(name)));
        Ok(())
    }
    fn remove_tree(&self, path: &str) -> Res<()> {
        let (up, last) = path.rsplit_once('\\').unwrap();
        self.at(up, |n| {
            if let Some(n) = n {
                n.keys.retain(|k, _| !k.eq_ignore_ascii_case(last));
            }
        });
        Ok(())
    }
    fn is_empty(&self, path: &str) -> Res<bool> {
        Ok(self.at(path, |n| n.is_some_and(|n| n.values.is_empty() && n.keys.is_empty())))
    }
}

fn files() -> Files {
    Files { exe: r"C:\WRFE\WRFE.exe".into(), dll64: r"C:\WRFE\wrfe_dialog.dll".into(), dll32: r"C:\WRFE\wrfe_dialog32.dll".into() }
}

fn yes(_: &str) -> bool {
    true
}

/// A user's registry as it is on most PCs: the classes key is there, none of ours is.
fn plain() -> Mem {
    let m = Mem::default();
    m.text(r"Software\Classes\.txt", "", "txtfile");
    m.text(r"Software\Microsoft\Windows\CurrentVersion\Run", "OneDrive", r#""C:\OneDrive.exe" /background"#);
    m
}

/// One where other programs were there first.
fn used() -> Mem {
    let m = plain();
    m.text(&format!(r"Software\Classes\CLSID\{OPEN_CLSID}\InprocServer32"), "", r"C:\Other\other.dll");
    m.text(&format!(r"Software\Classes\CLSID\{OPEN_CLSID}\InprocServer32"), "ThreadingModel", "Both");
    m.text(&format!(r"Software\Classes\CLSID\{OPEN_CLSID}"), "Note", "theirs");
    m.create(&format!(r"Software\Classes\CLSID\{OPEN_CLSID}\TreatAs")).unwrap();
    m.set(r"Software\Classes\.txt", "blob", &Val { kind: 3, data: vec![0, 1, 2, 255] }).unwrap();
    m.create(r"Software\Classes\Folder\shell\open\command").unwrap();
    m.set(r"Software\Classes\Folder\shell\open\command", "", &Val { kind: EXPAND_SZ, data: Val::text(r"%ProgramFiles%\Pilot\pilot.exe %1").data }).unwrap();
    m
}

#[test]
fn every_feature_goes_on_and_off_and_leaves_no_trace() {
    for m in [plain(), used()] {
        let before = m.state();
        let b = Backup::take(&m, "t", "w", "v").unwrap();
        assert_eq!(m.state(), before, "taking the backup changes nothing");
        for f in Feature::ALL {
            assert!(!is_on(&m, f).unwrap());
            apply(&m, f, &files(), &b).unwrap();
            assert!(is_on(&m, f).unwrap(), "{f:?}");
        }
        assert_eq!(differences(&m, &b).unwrap().len(), Feature::ALL.iter().map(|f| f.places().len()).sum::<usize>());
        let done = restore(&m, &b, &Feature::ALL, Mode::Ours, &yes);
        assert!(done.iter().all(|(_, o)| *o == Outcome::Restored), "{done:?}");
        assert_eq!(m.state(), before, "byte for byte, with no emptied key left behind");
        assert!(differences(&m, &b).unwrap().is_empty());
    }
}

#[test]
fn features_are_apart_from_each_other() {
    let m = used();
    let b = Backup::take(&m, "t", "w", "v").unwrap();
    apply(&m, Feature::Dialogs64, &files(), &b).unwrap();
    apply(&m, Feature::Dialogs32, &files(), &b).unwrap();
    restore(&m, &b, &[Feature::Dialogs64], Mode::Ours, &yes);
    assert!(!any_ours(&m, Feature::Dialogs64).unwrap());
    assert!(is_on(&m, Feature::Dialogs32).unwrap());
    assert_eq!(registered_file(&m, Feature::Dialogs32).unwrap().as_deref(), Some(r"C:\WRFE\wrfe_dialog32.dll"));
}

#[test]
fn a_write_that_fails_half_way_leaves_everything_as_it_was() {
    let writes = {
        let m = used();
        let b = Backup::take(&m, "t", "w", "v").unwrap();
        *m.fail_after.borrow_mut() = Some(usize::MAX);
        apply(&m, Feature::Folders, &files(), &b).unwrap();
        usize::MAX - m.fail_after.borrow().unwrap()
    };
    assert!(writes > 10);
    for n in 0..writes {
        let m = used();
        let before = m.state();
        let b = Backup::take(&m, "t", "w", "v").unwrap();
        *m.fail_after.borrow_mut() = Some(n);
        let r = apply(&m, Feature::Folders, &files(), &b);
        assert!(r.is_err(), "write {n} of {writes} failed and was not noticed");
        // (the writes work again, as after a passing lock: what the failed call left is put back by the restore)
        *m.fail_after.borrow_mut() = None;
        restore(&m, &b, &Feature::ALL, Mode::Exact, &yes);
        assert_eq!(m.state(), before, "after a failure at write {n}");
    }
}

#[test]
fn a_feature_whose_places_are_not_in_the_backup_is_refused() {
    let m = plain();
    let mut b = Backup::take(&m, "t", "w", "v").unwrap();
    b.places.retain(|s| s.feature != Feature::Dialogs32);
    assert!(apply(&m, Feature::Dialogs32, &files(), &b).is_err());
    assert!(!b.covers_all());
    assert!(b.complete(&m).unwrap());
    assert!(b.covers_all());
    apply(&m, Feature::Dialogs32, &files(), &b).unwrap();
}

#[test]
fn a_program_that_took_a_place_since_keeps_it_unless_the_exact_state_is_asked_for() {
    let m = plain();
    let before = m.state();
    let b = Backup::take(&m, "t", "w", "v").unwrap();
    apply(&m, Feature::Dialogs64, &files(), &b).unwrap();
    let key = format!(r"Software\Classes\CLSID\{SAVE_CLSID}\InprocServer32");
    m.text(&key, "", r"C:\New\new.dll");
    let done = restore(&m, &b, &[Feature::Dialogs64], Mode::Ours, &yes);
    assert_eq!(done[0].1, Outcome::Restored);
    assert_eq!(done[1].1, Outcome::LeftToAnother(r"C:\New\new.dll".into()));
    assert_eq!(m.get(&key, "").unwrap(), Some(Val::text(r"C:\New\new.dll")));
    let done = restore(&m, &b, &[Feature::Dialogs64], Mode::Exact, &yes);
    assert_eq!(done[1].1, Outcome::Restored);
    assert_eq!(m.state(), before);
}

#[test]
fn a_dll_that_is_gone_is_never_registered_again() {
    let m = used();
    let b = Backup::take(&m, "t", "w", "v").unwrap();
    apply(&m, Feature::Dialogs64, &files(), &b).unwrap();
    let done = restore(&m, &b, &[Feature::Dialogs64], Mode::Exact, &|f| !f.contains("other.dll"));
    assert_eq!(done[0].1, Outcome::WindowsInstead(r"C:\Other\other.dll".into()));
    assert_eq!(place_now(&m, &Feature::Dialogs64.places()[0]).unwrap(), Now::Windows);
}

#[test]
fn a_backup_taken_over_our_own_leftovers_does_not_keep_them() {
    let m = plain();
    let clean = m.state();
    let b = Backup::take(&m, "t", "w", "v").unwrap();
    apply(&m, Feature::Dialogs64, &files(), &b).unwrap();
    // (the backup is lost, WRFE is installed again)
    let b2 = Backup::take(&m, "t", "w", "v").unwrap();
    assert!(b2.others().is_empty());
    restore(&m, &b2, &Feature::ALL, Mode::Exact, &yes);
    assert_eq!(place_now(&m, &Feature::Dialogs64.places()[0]).unwrap(), Now::Windows);
    assert_eq!(m.state().text_at(r"Software\Classes\.txt", ""), clean.text_at(r"Software\Classes\.txt", ""));
}

#[test]
fn the_other_start_up_programs_are_not_touched() {
    let m = plain();
    let b = Backup::take(&m, "t", "w", "v").unwrap();
    apply(&m, Feature::Startup, &files(), &b).unwrap();
    m.text(RUN, "Later", "x.exe");
    restore(&m, &b, &Feature::ALL, Mode::Exact, &yes);
    assert_eq!(m.get(RUN, RUN_VALUE).unwrap(), None);
    assert!(m.get(RUN, "OneDrive").unwrap().is_some());
    assert_eq!(m.get(RUN, "Later").unwrap(), Some(Val::text("x.exe")));
}

#[test]
fn what_is_ours_is_told_by_the_file() {
    for ours in [r"C:\a b\wrfe_dialog.dll", r"C:\x\WRFE_DIALOG32.DLL", r#""C:\Users\me\AppData\Local\Programs\WRFE\WRFE.exe" "%1""#] {
        assert!(is_ours(ours), "{ours}");
    }
    for not in ["", r"C:\WRFE\other.dll", r"C:\Windows\explorer.exe C:\WRFE.exe", r#""C:\Tools\my-wrfe.exe" "%1""#, r"C:\rustyfiles\rustyfiles_dialog.dll"] {
        assert!(!is_ours(not), "{not}");
    }
}

#[test]
fn the_backup_survives_the_disk_and_is_never_written_over() {
    let dir = std::env::temp_dir().join(format!("wrfe-reg-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let m = used();
    let first = store::save_first(&m, &dir, "2026-12-31 20:00", "Windows 11", "1.0.0").unwrap();
    assert_eq!(first.others().len(), 2, "{:?}", first.others());
    apply(&m, Feature::Dialogs64, &files(), &first).unwrap();
    let again = store::save_first(&m, &dir, "later", "Windows 11", "1.0.1").unwrap();
    assert_eq!(first, again, "the copy from before the first change stays");
    std::fs::write(dir.join(store::BACKUP_FILE), "{ broken").unwrap();
    assert!(store::save_first(&m, &dir, "later", "", "").is_err(), "a damaged copy stops the change");
    assert_eq!(std::fs::read_to_string(dir.join(store::BACKUP_FILE)).unwrap(), "{ broken", "and is not written over");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_reg_file_says_the_same_as_the_backup() {
    let m = used();
    let b = Backup::take(&m, "t", "w", "v").unwrap();
    let r = reg_file(&b);
    assert!(r.starts_with("Windows Registry Editor Version 5.00\r\n"));
    assert!(r.contains(&format!("[-HKEY_CURRENT_USER\\Software\\Classes\\CLSID\\{SAVE_CLSID}]\r\n")));
    assert!(r.contains("@=\"C:\\\\Other\\\\other.dll\"\r\n\"ThreadingModel\"=\"Both\"\r\n"), "{r}");
    assert!(r.contains("@=hex(2):25,00,50,00"), "an expandable text keeps its type: {r}");
    assert!(r.contains("[HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run]\r\n\"WRFE\"=-\r\n"));
    assert!(!r.contains("OneDrive"), "other programs' values are not in it");
}

#[test]
fn odd_values_keep_their_bytes() {
    for v in [Val { kind: 3, data: vec![] }, Val { kind: 4, data: vec![1, 0, 0, 0] }, Val { kind: 1, data: vec![65, 0] }, Val { kind: 0x2000, data: vec![9] }] {
        let j = serde_json::to_string(&v).unwrap();
        assert_eq!(serde_json::from_str::<Val>(&j).unwrap(), v);
    }
    assert_eq!(reg_value(&Val { kind: 1, data: vec![65, 0] }), "hex(1):41,00", "a text without its end is written as bytes");
    assert_eq!(reg_value(&Val { kind: 4, data: vec![1, 0, 0, 0] }), "hex(4):01,00,00,00");
    let mut keys = BTreeMap::new();
    keys.insert("A".to_string(), Node::default());
    let mut lower = BTreeMap::new();
    lower.insert("a".to_string(), Node::default());
    assert!(Node { values: BTreeMap::new(), keys }.same(&Node { values: BTreeMap::new(), keys: lower }));
}
