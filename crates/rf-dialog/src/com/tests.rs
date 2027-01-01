//! Run on Windows (or Wine): the object against Windows' real dialog class, with WRFE's window played by a script.

use super::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

/// What the window does, one line after the other, and what it was told each time.
pub struct Script {
    lines: std::vec::IntoIter<Line>,
    told: Rc<RefCell<Vec<Reply>>>,
}

pub enum Line {
    Says(Msg),
    /// Depends on what it was last told.
    Then(Box<dyn FnOnce(&Reply) -> Msg>),
}

impl Talk for Script {
    fn next(&mut self) -> std::result::Result<Msg, Broken> {
        match self.lines.next() {
            Some(Line::Says(m)) => Ok(m),
            Some(Line::Then(f)) => {
                let last = self.told.borrow().last().cloned().unwrap_or_default();
                Ok(f(&last))
            }
            None => Err(Broken::Gone),
        }
    }
    fn reply(&mut self, r: &Reply) -> std::result::Result<(), Broken> {
        self.told.borrow_mut().push(r.clone());
        Ok(())
    }
}

thread_local! {
    pub static SCRIPT: RefCell<Option<Script>> = const { RefCell::new(None) };
}

fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

fn say(ev: Event) -> Line {
    Line::Says(Msg { ev, filter_index: 1, ..Default::default() })
}

fn accept(paths: &[&str]) -> Line {
    say(Event::Accept { paths: paths.iter().map(|p| p.to_string()).collect(), drop: None })
}

/// The next `Show` meets this window. Gives what the window will be told.
fn window(lines: Vec<Line>) -> Rc<RefCell<Vec<Reply>>> {
    let told = Rc::new(RefCell::new(Vec::new()));
    SCRIPT.with(|s| *s.borrow_mut() = Some(Script { lines: lines.into_iter(), told: told.clone() }));
    told
}

/// A folder of the test's own, by its long name (a profile folder may have a short alias, and a shell item gives the path back long).
fn folder(name: &str) -> std::path::PathBuf {
    let temp = std::env::temp_dir();
    let temp = temp.canonicalize().map(|p| std::path::PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap_or(temp);
    let dir = temp.join(format!("wrfe-dialog-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn text(p: &std::path::Path) -> String {
    p.to_string_lossy().into_owned()
}

fn open_dialog() -> IFileOpenDialog {
    com();
    Dialog::new(false).unwrap().into()
}

fn save_dialog() -> IFileSaveDialog {
    com();
    Dialog::new(true).unwrap().into()
}

/// An app's event sink whose answers are closures: each test says what matters to it.
#[derive(Default)]
#[implement(IFileDialogEvents, IFileDialogControlEvents)]
struct App {
    log: Rc<RefCell<Vec<String>>>,
    on: Option<Rc<dyn Fn(&str, &IFileDialog) -> HRESULT>>,
    overwrite: Cell<FDE_OVERWRITE_RESPONSE>,
    share: Cell<FDE_SHAREVIOLATION_RESPONSE>,
}

impl App {
    fn hears(&self, what: String, d: Ref<IFileDialog>) -> Result<()> {
        self.log.borrow_mut().push(what.clone());
        match (&self.on, d.as_ref()) {
            (Some(f), Some(d)) => pass(f(&what, d)),
            _ => Ok(()),
        }
    }
}

impl IFileDialogEvents_Impl for App_Impl {
    fn OnFileOk(&self, d: Ref<IFileDialog>) -> Result<()> {
        self.hears("ok".into(), d)
    }
    fn OnFolderChanging(&self, d: Ref<IFileDialog>, folder: Ref<IShellItem>) -> Result<()> {
        let path = item_path(folder.ok()?).unwrap_or_default();
        self.hears(format!("changing {path}"), d)
    }
    fn OnFolderChange(&self, d: Ref<IFileDialog>) -> Result<()> {
        self.hears("folder".into(), d)
    }
    fn OnSelectionChange(&self, d: Ref<IFileDialog>) -> Result<()> {
        self.hears("selection".into(), d)
    }
    fn OnShareViolation(&self, d: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<FDE_SHAREVIOLATION_RESPONSE> {
        self.hears("share".into(), d).map(|_| self.share.get())
    }
    fn OnTypeChange(&self, d: Ref<IFileDialog>) -> Result<()> {
        self.hears("type".into(), d)
    }
    fn OnOverwrite(&self, d: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<FDE_OVERWRITE_RESPONSE> {
        self.hears("overwrite".into(), d).map(|_| self.overwrite.get())
    }
}

impl IFileDialogControlEvents_Impl for App_Impl {
    fn OnItemSelected(&self, c: Ref<IFileDialogCustomize>, id: u32, item: u32) -> Result<()> {
        self.log.borrow_mut().push(format!("item {id} {item}"));
        if let (Some(f), Ok(d)) = (&self.on, c.ok()?.cast::<IFileDialog>()) {
            let _ = f(&format!("item {id} {item}"), &d);
        }
        Ok(())
    }
    fn OnButtonClicked(&self, c: Ref<IFileDialogCustomize>, id: u32) -> Result<()> {
        self.log.borrow_mut().push(format!("button {id}"));
        if let (Some(f), Ok(d)) = (&self.on, c.ok()?.cast::<IFileDialog>()) {
            let _ = f(&format!("button {id}"), &d);
        }
        Ok(())
    }
    fn OnCheckButtonToggled(&self, _: Ref<IFileDialogCustomize>, id: u32, on: BOOL) -> Result<()> {
        self.log.borrow_mut().push(format!("check {id} {}", on.as_bool()));
        Ok(())
    }
    fn OnControlActivating(&self, _: Ref<IFileDialogCustomize>, id: u32) -> Result<()> {
        self.log.borrow_mut().push(format!("activating {id}"));
        Ok(())
    }
}

type Heard = Rc<RefCell<Vec<String>>>;

fn listen(d: &IFileDialog, on: impl Fn(&str, &IFileDialog) -> HRESULT + 'static) -> Heard {
    let log = Heard::default();
    let sink: IFileDialogEvents = App { log: log.clone(), on: Some(Rc::new(on)), ..Default::default() }.into();
    unsafe { d.Advise(&sink).unwrap() };
    log
}

fn cancelled(r: Result<()>) -> bool {
    r.is_err_and(|e| e.code() == ERROR_CANCELLED.to_hresult())
}

/// As Windows' dialog does, ours says no to IInspectable, IAgileObject and IMarshal from each of its interfaces, and still works.
#[test]
fn a_dialog_is_no_winrt_or_agile_object_as_windows_own_is_not() {
    const NO: [GUID; 3] = [
        windows::core::IInspectable::IID,
        GUID::from_u128(0x94ea2b94_e9cc_49e0_c0ff_ee64ca8f5b90), // IAgileObject
        GUID::from_u128(0x00000003_0000_0000_c000_000000000046), // IMarshal
    ];
    com();
    unsafe {
        for save in [false, true] {
            let unk = make(save).unwrap();
            let froms: [IUnknown; 5] = [
                unk.clone(),
                unk.cast::<IFileDialog>().unwrap().cast().unwrap(),
                unk.cast::<IFileDialogCustomize>().unwrap().into(),
                unk.cast::<IOleWindow>().unwrap().into(),
                unk.cast::<IServiceProvider>().unwrap().into(),
            ];
            for from in &froms {
                for iid in NO {
                    let mut p = std::ptr::null_mut();
                    assert_eq!(from.query(&iid, &mut p), E_NOINTERFACE, "{iid:?}");
                    assert!(p.is_null());
                }
            }
            let custom: IFileDialogCustomize = unk.cast().unwrap();
            assert_eq!(custom.cast::<IUnknown>().unwrap(), unk, "one identity");
            let dialog: IFileDialog = custom.cast().unwrap();
            dialog.SetTitle(w!("rf-dialog test")).unwrap();
            dialog.SetOptions(FOS_NOCHANGEDIR).unwrap();
            assert!(dialog.GetOptions().unwrap().contains(FOS_NOCHANGEDIR));
            for iid in [IFileOpenDialog::IID, IFileSaveDialog::IID, IFileDialog2::IID, IModalWindow::IID, IObjectWithSite::IID] {
                let mut p = std::ptr::null_mut();
                assert_eq!(dialog.query(&iid, &mut p), S_OK, "{iid:?}");
                drop(IUnknown::from_raw(p));
            }
        }
    }
}

/// The items of a pick are real file system items, a folder as a folder and a file being saved too, as Qt's dialog code asks before it
/// reads their paths.
#[test]
fn picked_items_are_file_system_items() {
    use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER};
    com();
    let dir = folder("items");
    let not_yet = dir.join("new file.txt");
    unsafe {
        let arr = items_for(&[text(&dir), text(&not_yet)]).unwrap();
        assert_eq!(arr.GetCount().unwrap(), 2);
        let folder = arr.GetItemAt(0).unwrap();
        let attrs = folder.GetAttributes(SFGAO_FILESYSTEM | SFGAO_FOLDER).unwrap();
        assert!(attrs.contains(SFGAO_FILESYSTEM) && attrs.contains(SFGAO_FOLDER), "{attrs:?}");
        assert_eq!(item_path(&folder), Some(text(&dir)));
        let file = arr.GetItemAt(1).unwrap();
        assert!(file.GetAttributes(SFGAO_FILESYSTEM).unwrap().contains(SFGAO_FILESYSTEM));
        assert_eq!(item_path(&file), Some(text(&not_yet)));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The shell's own processes are left to Windows' dialog, whatever the case of the name; other apps are not.
#[test]
fn the_shell_gets_windows_own_class() {
    for exe in ["explorer.exe", "EXPLORER.EXE", "sihost.exe", "StartMenuExperienceHost.exe", "SearchHost.exe"] {
        assert!(is_shell(exe), "{exe}");
    }
    for exe in ["notepad.exe", "chrome.exe", "WhatsApp.Root.exe", "WRFE.exe", "explorer.exe.bak", ""] {
        assert!(!is_shell(exe), "{exe}");
    }
}

/// What Windows' dialog tells the app's sink names the dialog the app holds, and the app's answer comes back whole. While our window is
/// up it says nothing.
#[test]
fn windows_dialog_events_reach_the_app_with_its_own_dialog() {
    let dialog = save_dialog();
    let mine = dialog.cast::<IFileDialog>().unwrap();
    let told: Rc<RefCell<Vec<*mut c_void>>> = Rc::default();
    let sink: IFileDialogEvents = App {
        on: Some(Rc::new({
            let told = told.clone();
            move |what: &str, d: &IFileDialog| {
                told.borrow_mut().push(d.as_raw());
                if what == "ok" { S_FALSE } else { S_OK }
            }
        })),
        ..Default::default()
    }
    .into();
    let theirs = real_dialog(&FileSaveDialog).unwrap();
    let muted = Rc::new(Cell::new(false));
    let me_custom = dialog.cast::<IFileDialogCustomize>().unwrap().as_raw();
    let relay: IFileDialogEvents = Relay { app: sink, me: mine.as_raw(), me_custom, muted: muted.clone() }.into();
    let ok = || unsafe { (Interface::vtable(&relay).OnFileOk)(Interface::as_raw(&relay), Interface::as_raw(&theirs)) };
    assert_eq!(ok(), S_FALSE, "the app's refusal reaches Windows' dialog");
    let _ = unsafe { relay.OnTypeChange(&theirs) };
    assert_eq!(*told.borrow(), vec![mine.as_raw(), mine.as_raw()], "the app is told about the dialog it holds");
    muted.set(true);
    assert_eq!(ok(), S_OK);
    assert_eq!(told.borrow().len(), 2);
}

/// WPF asks for the dialog's window in OnFileOk, then reads the result.
#[test]
fn an_app_reads_the_picked_path_and_the_window_in_on_file_ok() {
    let dir = folder("wpf");
    let picked = text(&dir.join("chosen.mp4"));
    let dialog = save_dialog();
    let got = Rc::new(RefCell::new(None));
    let seen = got.clone();
    listen(&dialog, move |what, d| {
        if what == "ok" {
            let window = unsafe { d.cast::<IOleWindow>().unwrap().GetWindow().unwrap() };
            let path = unsafe { item_path(&d.GetResult().unwrap()) };
            *seen.borrow_mut() = Some((window.0 as isize, path));
        }
        S_OK
    });
    unsafe { dialog.SetFileName(w!("default name.mp4")).unwrap() };
    window(vec![say(Event::Ready { hwnd: 1234 }), accept(&[&picked])]);
    unsafe { dialog.Show(None).unwrap() };
    assert_eq!(got.borrow().clone(), Some((1234, Some(picked.clone()))), "the path picked in WRFE, not the app's own default name");
    assert_eq!(unsafe { item_path(&dialog.GetResult().unwrap()) }, Some(picked));
    assert_eq!(unsafe { take_string(dialog.GetFileName().unwrap()) }, "chosen.mp4");
    assert_eq!(unsafe { item_path(&dialog.GetFolder().unwrap()) }, Some(text(&dir)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// "Open with" got the shortcut where it wanted the program.
#[test]
fn a_picked_shortcut_is_the_file_it_points_at_unless_the_app_wants_the_shortcut() {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
    com();
    let dir = folder("lnk");
    let (file, gone) = (dir.join("program.exe"), dir.join("gone.exe"));
    std::fs::write(&file, b"x").unwrap();
    let link_to = |name: &str, to: &std::path::Path| {
        let at = dir.join(name);
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&windows::core::HSTRING::from(to)).unwrap();
            link.cast::<IPersistFile>().unwrap().Save(&windows::core::HSTRING::from(at.as_path()), true).unwrap();
        }
        text(&at)
    };
    let (good, to_folder, broken) = (link_to("Good.lnk", &file), link_to("Folder.lnk", &dir), link_to("Broken.lnk", &gone));
    let file = text(&file);
    let pick = |save: bool, path: &str, options: Option<FILEOPENDIALOGOPTIONS>| unsafe {
        let dialog: IFileDialog = if save { save_dialog().cast().unwrap() } else { open_dialog().cast().unwrap() };
        if let Some(o) = options {
            dialog.SetOptions(o).unwrap();
        }
        window(vec![accept(&[path])]);
        dialog.Show(None).unwrap();
        item_path(&dialog.GetResult().unwrap()).unwrap()
    };
    assert_eq!(pick(false, &good, None), file);
    assert_eq!(pick(false, &good, Some(FOS_NODEREFERENCELINKS | FOS_NOCHANGEDIR)), good, "the app wants the shortcut");
    assert_eq!(pick(false, &file, None), file);
    assert_eq!(pick(false, &to_folder, None), to_folder, "not a file");
    assert_eq!(pick(false, &broken, None), broken, "its file is gone");
    assert_eq!(pick(true, &good, None), good, "a save goes where the user said");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A Qt 6 app keeps the folder only from OnFolderChanging, and reads it in OnFileOk.
#[test]
fn an_app_is_told_the_folder_of_the_pick_before_on_file_ok() {
    let dir = folder("qt");
    let dir_s = text(&dir);
    for folder_picker in [true, false] {
        let dialog = open_dialog();
        let heard = listen(&dialog, |_, _| S_OK);
        if folder_picker {
            unsafe { dialog.SetOptions(FOS_PICKFOLDERS).unwrap() };
        }
        let picked = if folder_picker { dir_s.clone() } else { text(&dir.join("a file.txt")) };
        window(vec![accept(&[&picked])]);
        unsafe { dialog.Show(None).unwrap() };
        assert_eq!(heard.borrow().iter().rev().take(2).rev().cloned().collect::<Vec<_>>(), [format!("changing {dir_s}"), "ok".into()]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// An MFC app read only the first of many files: GetResult fails for many, as Windows' does.
#[test]
fn get_result_fails_when_many_files_are_picked() {
    let dir = folder("many");
    let paths: Vec<String> = ["one.dwg", "two.dwg"].iter().map(|name| text(&dir.join(name))).collect();
    for path in &paths {
        std::fs::write(path, b"x").unwrap();
    }
    for count in [1, 2] {
        let dialog = open_dialog();
        window(vec![accept(&paths[..count].iter().map(String::as_str).collect::<Vec<_>>())]);
        unsafe { dialog.Show(None).unwrap() };
        let one = unsafe { dialog.cast::<IFileDialog>().unwrap().GetResult() };
        assert_eq!(one.is_ok(), count == 1, "picked: {count}");
        assert_eq!(unsafe { dialog.GetResults().unwrap().GetCount().unwrap() }, count as u32, "picked: {count}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pick_without_file_types_has_type_zero() {
    let types = [COMDLG_FILTERSPEC { pszName: w!("Text"), pszSpec: w!("*.txt") }, COMDLG_FILTERSPEC { pszName: w!("All"), pszSpec: w!("*.*") }];
    let dir = folder("types");
    let picked = text(&dir.join("export.har"));
    for (types, answered, expected) in [(&types[..0], 1, 0), (&types[..], 0, 1), (&types[..], 2, 2)] {
        let dialog = save_dialog();
        window(vec![Line::Says(Msg { ev: Event::Accept { paths: vec![picked.clone()], drop: None }, filter_index: answered, ..Default::default() })]);
        unsafe {
            if !types.is_empty() {
                dialog.SetFileTypes(types).unwrap();
            }
            dialog.Show(None).unwrap();
            assert_eq!(dialog.GetFileTypeIndex().unwrap(), expected, "{} types, {answered} answered", types.len());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// After a folder change the JetBrains runtime takes a cancelled dialog for "use the folder that was open": an app whose button says
/// something else for a folder is told of none.
#[test]
fn a_cancelled_pick_tells_no_folder_change_to_an_app_that_takes_a_folder() {
    let dir = text(&folder("jet"));
    for (takes_folder, told) in [(true, 0), (false, 1)] {
        let dialog = open_dialog();
        let heard = listen(&dialog, move |what, d| {
            if what == "selection" && takes_folder {
                let path = unsafe { item_path(&d.GetCurrentSelection().unwrap()) }.unwrap();
                let label = if std::path::Path::new(&path).is_dir() { w!("Select Folder") } else { w!("Open") };
                unsafe { d.SetOkButtonLabel(label).unwrap() };
            }
            S_OK
        });
        window(vec![say(Event::Ready { hwnd: 1 }), say(Event::Folder { path: dir.clone() }), say(Event::Cancel)]);
        assert!(cancelled(unsafe { dialog.Show(None) }), "a cancel stays a cancel");
        assert_eq!(heard.borrow().iter().filter(|h| *h == "folder").count(), told, "takes a folder: {takes_folder}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_request_takes_the_folder_from_an_absolute_file_name() {
    com();
    let d = Dialog::new(true).unwrap();
    let dir = folder("abs");
    d.st.borrow_mut().file_name = text(&dir.join("project.aep"));
    let req = d.request(HWND::default());
    assert_eq!(req.folder, Some(text(&dir)));
    assert_eq!(req.file_name, "project.aep");
    // a folder that is gone starts in the nearest one that exists
    d.st.borrow_mut().file_name = text(&dir.join("gone").join("project.aep"));
    assert_eq!(d.request(HWND::default()).folder, Some(text(&dir)));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The app refuses a pick (S_FALSE): the window stays, the user picks again, and only the second one is the answer.
#[test]
fn a_refused_pick_leaves_the_window_open() {
    let dir = folder("refuse");
    let (bad, good) = (text(&dir.join("bad.txt")), text(&dir.join("good.txt")));
    let dialog = save_dialog();
    let heard = listen(&dialog, |what, d| {
        let name = || unsafe { take_string(d.GetFileName().unwrap()) };
        if what == "ok" && name() == "bad.txt" { S_FALSE } else { S_OK }
    });
    let told = window(vec![accept(&[&bad]), say(Event::Tick), accept(&[&good])]);
    unsafe { dialog.Show(None).unwrap() };
    assert_eq!(told.borrow().iter().map(|r| r.answer).collect::<Vec<_>>(), [Answer::No(Why::App), Answer::Go, Answer::Go]);
    assert_eq!(heard.borrow().iter().filter(|h| *h == "ok").count(), 2);
    assert_eq!(unsafe { item_path(&dialog.GetResult().unwrap()) }, Some(good));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the app changes while it hears of something reaches the window with the answer.
#[test]
fn what_the_app_changes_reaches_the_window() {
    let dir = folder("live");
    let dialog = save_dialog();
    let types = [COMDLG_FILTERSPEC { pszName: w!("PNG"), pszSpec: w!("*.png") }, COMDLG_FILTERSPEC { pszName: w!("JPEG"), pszSpec: w!("*.jpg") }];
    unsafe {
        dialog.SetFileTypes(&types).unwrap();
        dialog.SetTitle(w!("Export")).unwrap();
        dialog.SetFileName(w!("photo.png")).unwrap();
    }
    listen(&dialog, |what, d| {
        if what == "type" && unsafe { d.GetFileTypeIndex() }.unwrap() == 2 {
            unsafe {
                d.SetFileName(w!("photo.jpg")).unwrap();
                d.SetOkButtonLabel(w!("&Export")).unwrap();
                d.SetDefaultExtension(w!(".jpg")).unwrap();
            }
        }
        S_OK
    });
    let kind = |i: u32| Line::Says(Msg { ev: Event::Type, filter_index: i, name: "photo.png".into(), ..Default::default() });
    let told = window(vec![kind(1), kind(2), say(Event::Tick), say(Event::Cancel)]);
    assert!(cancelled(unsafe { dialog.Show(None) }));
    let told = told.borrow();
    assert_eq!(told[0].look, None, "nothing changed");
    let look = told[1].look.as_ref().expect("news");
    assert_eq!((look.name.rev, look.name.value.as_str()), (1, "photo.jpg"));
    assert_eq!((look.ok_label.as_str(), look.default_ext.as_str(), look.title.as_str()), ("&Export", "jpg", "Export"));
    assert_eq!(told[2].look, None, "told once");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The app keeps the user out of a folder, or sends the user to another one.
#[test]
fn the_app_can_refuse_a_folder_or_name_another() {
    let dir = folder("walk");
    let (a, b, c) = (dir.join("a"), dir.join("b"), dir.join("c"));
    for d in [&a, &b, &c] {
        std::fs::create_dir(d).unwrap();
    }
    let (a, b, c) = (text(&a), text(&b), text(&c));
    let dialog = open_dialog();
    let (refused, sent_to, from) = (b.clone(), a.clone(), c.clone());
    let heard = listen(&dialog, move |what, d| {
        if what == format!("changing {refused}") {
            return E_FAIL;
        }
        if what == format!("changing {from}") {
            unsafe { d.SetFolder(&item_for(&sent_to).unwrap()).unwrap() };
        }
        S_OK
    });
    let go = |p: &str| say(Event::Folder { path: p.to_string() });
    let told = window(vec![go(&a), go(&b), go(&c), say(Event::Cancel)]);
    assert!(cancelled(unsafe { dialog.Show(None) }));
    let told = told.borrow();
    assert_eq!(told[0].answer, Answer::Go);
    assert_eq!(told[1].answer, Answer::No(Why::App));
    assert_eq!(told[2].look.as_ref().map(|l| l.folder.value.clone()), Some(a.clone()), "sent to another folder");
    assert_eq!(heard.borrow().iter().filter(|h| *h == "folder").count(), 1, "only the first one was gone to");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_user_cannot_go_above_the_root_the_app_set() {
    let dir = folder("root");
    let inside = dir.join("inside");
    std::fs::create_dir(&inside).unwrap();
    let dialog = open_dialog();
    // (Wine's dialog has no such call: the state is set as the call would)
    let set = unsafe { dialog.cast::<IFileDialog2>().unwrap().SetNavigationRoot(&item_for(&text(&dir)).unwrap()) };
    if set.is_err() {
        return;
    }
    let up = text(dir.parent().unwrap());
    let told = window(vec![say(Event::Folder { path: text(&inside) }), say(Event::Folder { path: up }), say(Event::Cancel)]);
    assert!(cancelled(unsafe { dialog.Show(None) }));
    assert_eq!(told.borrow().iter().map(|r| r.answer).collect::<Vec<_>>(), [Answer::Go, Answer::No(Why::App)]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The app closes the window itself: Show returns its code, and an app's own "close with S_OK" is no error.
#[test]
fn the_app_closes_the_window() {
    for code in [E_FAIL, S_OK, HRESULT(0x8001_2345u32 as i32)] {
        let dialog = open_dialog();
        let custom: IFileDialogCustomize = dialog.cast().unwrap();
        unsafe { custom.AddPushButton(9, w!("Later")).unwrap() };
        listen(&dialog, move |what, d| {
            if what == "button 9" {
                unsafe { d.Close(code).unwrap() };
            }
            S_OK
        });
        let told = window(vec![say(Event::Ready { hwnd: 5 }), say(Event::Button { id: 9 }), say(Event::Tick)]);
        let shown = unsafe { dialog.Show(None) };
        assert_eq!(shown.map_or_else(|e| e.code(), |_| S_OK), code);
        assert_eq!(told.borrow().last().unwrap().answer, Answer::Close);
        assert_eq!(told.borrow().len(), 2, "nothing is listened to after that");
    }
}

/// The app's own buttons and lists: shown in the window, told to the app, and read back by it afterwards.
#[test]
fn the_apps_own_controls_work_in_our_window() {
    let dir = folder("custom");
    let picked = text(&dir.join("notes.txt"));
    let dialog = save_dialog();
    let c: IFileDialogCustomize = dialog.cast().unwrap();
    unsafe {
        c.StartVisualGroup(100, w!("Encoding:")).unwrap();
        c.AddComboBox(1).unwrap();
        c.AddControlItem(1, 0, w!("ANSI")).unwrap();
        c.AddControlItem(1, 1, w!("UTF-8")).unwrap();
        c.SetSelectedControlItem(1, 0).unwrap();
        c.EndVisualGroup().unwrap();
        c.AddCheckButton(2, w!("&Read only"), true).unwrap();
        c.AddEditBox(3, w!("me")).unwrap();
        c.AddRadioButtonList(4).unwrap();
        c.AddControlItem(4, 7, w!("One")).unwrap();
        c.AddControlItem(4, 8, w!("Two")).unwrap();
        c.AddPushButton(5, w!("Options…")).unwrap();
        c.AddMenu(6, w!("Tools")).unwrap();
        c.AddControlItem(6, 60, w!("Map drive")).unwrap();
        c.AddText(8, w!("Words")).unwrap();
        c.AddSeparator(10).unwrap();
        assert!(c.AddPushButton(5, w!("again")).is_err(), "Windows refuses an id twice, and so do we");
        c.SetControlState(5, CDCS_VISIBLE).unwrap();
        assert_eq!(c.GetControlState(5).unwrap(), CDCS_VISIBLE);
        assert!(c.GetCheckButtonState(2).unwrap().as_bool());
        assert_eq!(c.GetSelectedControlItem(1).unwrap(), 0);
        assert!(c.SetSelectedControlItem(1, 55).is_err(), "no such item");
    }
    let d2 = dialog.clone();
    let heard = listen(&dialog, move |what, _| {
        if what == "item 1 1" {
            let c: IFileDialogCustomize = d2.cast().unwrap();
            unsafe {
                assert_eq!(c.GetSelectedControlItem(1).unwrap(), 1, "the choice stands when the app hears of it");
                c.SetCheckButtonState(2, false).unwrap();
                c.SetControlLabel(5, w!("More…")).unwrap();
            }
        }
        S_OK
    });
    let told = window(vec![
        say(Event::Ready { hwnd: 77 }),
        say(Event::Item { id: 1, item: 1 }),
        say(Event::Check { id: 2, on: true }),
        say(Event::Text { id: 3, text: "you".into() }),
        say(Event::Activating { id: 6 }),
        say(Event::Item { id: 6, item: 60 }),
        say(Event::Item { id: 4, item: 8 }),
        say(Event::Button { id: 5 }),
        accept(&[&picked]),
    ]);
    unsafe { dialog.Show(None).unwrap() };
    let look = told.borrow()[1].look.clone().expect("the app changed two controls");
    let control = |id: u32| look.controls.iter().find(|c| c.id == id).cloned().unwrap();
    assert_eq!((control(2).on, control(2).rev), (false, 1));
    assert_eq!((control(5).label.as_str(), control(5).enabled), ("More…", false));
    assert_eq!((control(1).group, control(2).group), (Some(100), None));
    let heard: Vec<String> = heard.borrow().iter().filter(|h| !h.starts_with("changing") && *h != "selection").cloned().collect();
    assert_eq!(heard, ["item 1 1", "check 2 true", "activating 6", "item 6 60", "item 4 8", "button 5", "ok"]);
    unsafe {
        assert!(c.GetCheckButtonState(2).unwrap().as_bool());
        assert_eq!(c.GetSelectedControlItem(1).unwrap(), 1);
        assert_eq!(c.GetSelectedControlItem(4).unwrap(), 8);
        assert!(c.GetSelectedControlItem(6).is_err(), "a menu keeps no choice");
        let t = PWSTR(c.GetEditBoxText(3).unwrap());
        assert_eq!(take_string(t), "you");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The arrow beside the Open button: the item it was opened with is there when the app checks the pick.
#[test]
fn an_item_of_the_open_buttons_arrow_is_read_in_on_file_ok() {
    let dir = folder("arrow");
    let file = dir.join("a.txt");
    std::fs::write(&file, b"x").unwrap();
    for (drop, expected) in [(None, 0), (Some((1, 5)), 5)] {
        let dialog = open_dialog();
        let c: IFileDialogCustomize = dialog.cast().unwrap();
        unsafe {
            c.EnableOpenDropDown(1).unwrap();
            c.AddControlItem(1, 0, w!("Open")).unwrap();
            c.AddControlItem(1, 5, w!("Open read-only")).unwrap();
        }
        let seen = Rc::new(Cell::new(99));
        let s = seen.clone();
        listen(&dialog, move |what, d| {
            if what == "ok" {
                s.set(unsafe { d.cast::<IFileDialogCustomize>().unwrap().GetSelectedControlItem(1) }.unwrap());
            }
            S_OK
        });
        window(vec![say(Event::Accept { paths: vec![text(&file)], drop })]);
        unsafe { dialog.Show(None).unwrap() };
        assert_eq!(seen.get(), expected);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_app_decides_about_an_existing_file() {
    let dir = folder("over");
    let file = dir.join("there.txt");
    std::fs::write(&file, b"x").unwrap();
    for (says, answer) in [(FDEOR_DEFAULT, Answer::Ask), (FDEOR_ACCEPT, Answer::Go), (FDEOR_REFUSE, Answer::No(Why::App))] {
        let dialog = save_dialog();
        let sink: IFileDialogEvents = App { overwrite: Cell::new(says), ..Default::default() }.into();
        unsafe { dialog.Advise(&sink).unwrap() };
        let told = window(vec![say(Event::Overwrite { path: text(&file) }), say(Event::Cancel)]);
        assert!(cancelled(unsafe { dialog.Show(None) }));
        assert_eq!(told.borrow()[0].answer, answer);
    }
    // an app that listens to nothing: the usual question
    let dialog = save_dialog();
    let told = window(vec![say(Event::Overwrite { path: text(&file) }), say(Event::Cancel)]);
    let _ = unsafe { dialog.Show(None) };
    assert_eq!(told.borrow()[0].answer, Answer::Ask);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A place that cannot be saved to is said in the window, not left to the app to stumble over; and the test leaves nothing behind.
#[test]
fn a_file_that_cannot_be_written_is_refused_in_the_window() {
    let dir = folder("write");
    let (new, locked) = (dir.join("new.txt"), dir.join("locked.txt"));
    std::fs::write(&locked, b"x").unwrap();
    let mut p = std::fs::metadata(&locked).unwrap().permissions();
    p.set_readonly(true);
    std::fs::set_permissions(&locked, p.clone()).unwrap();
    assert_eq!(cannot_write(&text(&new), 0), None);
    assert!(!new.exists(), "the test file is gone again");
    assert_eq!(cannot_write(&text(&locked), fos::NOREADONLYRETURN), Some(Why::ReadOnly));
    assert_eq!(cannot_write(&text(&locked), 0), None, "the app did not ask for that check");
    assert_eq!(cannot_write(&text(&dir.join("no folder").join("x.txt")), 0), None, "left to the app");
    let dialog = save_dialog();
    let told = window(vec![accept(&[&text(&locked)]), accept(&[&text(&new)])]);
    unsafe { dialog.Show(None).unwrap() };
    assert_eq!(told.borrow().iter().map(|r| r.answer).collect::<Vec<_>>(), [Answer::No(Why::ReadOnly), Answer::Go]);
    #[allow(clippy::permissions_set_readonly_false)]
    p.set_readonly(false);
    let _ = std::fs::set_permissions(&locked, p);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What an app asks the list of files for.
#[test]
fn the_view_answers_while_the_window_is_up() {
    let dir = folder("view");
    let file = dir.join("a.txt");
    std::fs::write(&file, b"x").unwrap();
    let (dir_s, file_s) = (text(&dir), text(&file));
    let dialog = open_dialog();
    let service = |d: &IFileDialog| -> Result<IFolderView2> {
        let sp: IServiceProvider = d.cast()?;
        unsafe { sp.QueryService(&IFolderView::IID) }
    };
    let ok = Rc::new(Cell::new(0));
    let (o, want_dir, want_file) = (ok.clone(), dir_s.clone(), file_s.clone());
    listen(&dialog, move |what, d| {
        let Ok(view) = service(d) else { return S_OK };
        unsafe {
            if what == "folder" {
                assert_eq!(view.GetCurrentViewMode().unwrap(), 4);
                assert_eq!(item_path(&view.GetFolder::<IShellItem>().unwrap()).unwrap(), want_dir);
                assert!(view.GetFolder::<IShellFolder>().is_ok());
                assert_eq!(view.ItemCount(SVGIO_ALLVIEW).unwrap(), 3);
                assert_eq!(view.ItemCount(SVGIO_SELECTION).unwrap(), 0);
                assert!(view.GetSelection(false).is_err());
                assert_eq!(view.GetSelection(true).unwrap().GetCount().unwrap(), 1);
                view.SetViewModeAndIconSize(FVM_ICON, 96).unwrap();
                o.set(o.get() + 1);
            }
            if what == "selection" && d.cast::<IFileOpenDialog>().unwrap().GetSelectedItems().is_ok() {
                let got = view.GetSelection(false).unwrap();
                assert_eq!(item_path(&got.GetItemAt(0).unwrap()).unwrap(), want_file);
                let items: IShellItemArray = view.Items(SVGIO_SELECTION).unwrap();
                assert_eq!(items.GetCount().unwrap(), 1);
                o.set(o.get() + 1);
            }
        }
        S_OK
    });
    let with = |ev| Line::Says(Msg { ev, view: (4, 0), count: 3, filter_index: 1, ..Default::default() });
    let told = window(vec![with(Event::Folder { path: dir_s }), with(Event::Selection { paths: vec![file_s.clone()] }), say(Event::Cancel)]);
    assert!(cancelled(unsafe { dialog.Show(None) }));
    assert_eq!(ok.get(), 2);
    assert_eq!(told.borrow()[0].look.as_ref().unwrap().view.value, (1, 96));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The app's current folder follows the file unless it asked for the opposite, as with Windows' dialog.
#[test]
fn the_current_folder_follows_only_when_the_app_leaves_it_to_us() {
    let dir = folder("cwd");
    let file = text(&dir.join("x.txt"));
    let before = std::env::current_dir().unwrap();
    let show = |options: Option<FILEOPENDIALOGOPTIONS>| {
        let dialog = save_dialog();
        if let Some(o) = options {
            unsafe { dialog.SetOptions(o).unwrap() };
        }
        window(vec![accept(&[&file])]);
        unsafe { dialog.Show(None).unwrap() };
    };
    show(Some(FOS_NOCHANGEDIR | FOS_NOTESTFILECREATE));
    assert_eq!(std::env::current_dir().unwrap(), before);
    show(Some(FOS_NOTESTFILECREATE));
    assert_eq!(std::env::current_dir().unwrap(), dir);
    std::env::set_current_dir(before).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
