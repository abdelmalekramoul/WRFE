//! The object an app holds: Windows' file dialog as far as the app can tell, WRFE's window as far as the user can.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_POINTER, ERROR_CANCELLED, HWND, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{
    CoTaskMemAlloc, CoTaskMemFree, IClassFactory, IClassFactory_Impl, IServiceProvider, IServiceProvider_Impl, IServiceProvider_Vtbl,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl, IObjectWithSite_Vtbl, IOleWindow, IOleWindow_Impl, IOleWindow_Vtbl};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled};
use windows::Win32::UI::Shell::Common::{COMDLG_FILTERSPEC, ITEMIDLIST};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyDescriptionList, IPropertyStore};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, SetForegroundWindow};
use windows::core::{GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement, w};
use windows_core::{BOOL, IUnknownImpl as _};

use crate::ipc::{self, Broken};
use crate::model::{Controls, Model};
use crate::proto::{Answer, Event, Filter, Kind, Mode, Msg, Place, Reply, Request, Why, fos};
use crate::safety;

type DllGetClassObjectFn = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;

/// comdlg32.dll's own `DllGetClassObject` (our HKCU registration would otherwise point CoCreateInstance back at us).
fn comdlg32_class_object() -> Result<DllGetClassObjectFn> {
    unsafe {
        let lib = LoadLibraryW(w!("comdlg32.dll"))?;
        let f = GetProcAddress(lib, windows::core::s!("DllGetClassObject")).ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        Ok(std::mem::transmute::<unsafe extern "system" fn() -> isize, DllGetClassObjectFn>(f))
    }
}

/// Windows' own dialog class, from comdlg32.dll directly.
fn real_dialog(clsid: &GUID) -> Result<IFileDialog> {
    unsafe {
        let f = comdlg32_class_object()?;
        let mut factory: *mut c_void = std::ptr::null_mut();
        f(clsid, &IClassFactory::IID, &mut factory).ok()?;
        let factory = IClassFactory::from_raw(factory);
        factory.CreateInstance::<Option<&IUnknown>, IFileDialog>(None)
    }
}

fn wstr(p: &PCWSTR) -> String {
    if p.is_null() { String::new() } else { unsafe { p.to_string().unwrap_or_default() } }
}

fn co_string(s: &str) -> Result<PWSTR> {
    let w: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let p = CoTaskMemAlloc(w.len() * 2) as *mut u16;
        if p.is_null() {
            return Err(E_FAIL.into());
        }
        std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
        Ok(PWSTR(p))
    }
}

pub(crate) fn item_path(item: &IShellItem) -> Option<String> {
    unsafe {
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// A shell item for a path; a file being saved may not exist yet. Such a file is parsed with
/// a bind context in create mode, as Windows' own Save dialog does: the item is a real file
/// system item (windows::Win32::System::SystemServices::SFGAO_FILESYSTEM), which print drivers check ("Microsoft Print to PDF" fell
/// back to its own "Print to file" prompt with the bare ID list made below).
pub(crate) fn item_for(path: &str) -> Result<IShellItem> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), None) {
            return Ok(i);
        }
        if let Ok(bc) = windows::Win32::System::Com::CreateBindCtx(0) {
            let opts = windows::Win32::System::Com::BIND_OPTS {
                cbStruct: std::mem::size_of::<windows::Win32::System::Com::BIND_OPTS>() as u32,
                grfFlags: 0,
                grfMode: windows::Win32::System::Com::STGM_CREATE.0,
                dwTickCountDeadline: 0,
            };
            if bc.SetBindOptions(&opts).is_ok() {
                if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), &bc) {
                    return Ok(i);
                }
            }
        }
        let pidl = SHSimpleIDListFromPath(PCWSTR(wide.as_ptr()));
        if pidl.is_null() {
            return Err(E_FAIL.into());
        }
        let r = SHCreateItemFromIDList::<IShellItem>(pidl);
        CoTaskMemFree(Some(pidl as *const c_void));
        r
    }
}

/// The picked paths as an item array, each item made as [`item_for`] makes one: a real item of the file system.
///
/// WHY (issue 1107: Free Download Manager, a Qt 6 app, took no folder from WRFE's picker: "dialog.log: GetResults -> ok",
/// and the path box kept the old folder). The array was made of bare ID lists (`SHSimpleIDListFromPath`), which carry no
/// attributes: Qt's dialog code asks each item whether it is a file system item (SFGAO_FILESYSTEM) before it reads its path, got
/// no, and read nothing. Windows' own dialog gives real items, as `GetResult` here already did (print drivers check the same).
pub(crate) fn items_for(paths: &[String]) -> Result<IShellItemArray> {
    let mut pidls: Vec<*mut ITEMIDLIST> = Vec::new();
    for p in paths {
        // (the item's own ID list; a bare one only where the item cannot be made)
        let pidl = item_for(p).ok().and_then(|i| unsafe { SHGetIDListFromObject(&i) }.ok()).unwrap_or_else(|| {
            let wide: Vec<u16> = p.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe { SHSimpleIDListFromPath(PCWSTR(wide.as_ptr())) }
        });
        if !pidl.is_null() {
            pidls.push(pidl);
        }
    }
    let consts: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
    let r = unsafe { SHCreateShellItemArrayFromIDLists(&consts) };
    for p in pidls {
        unsafe { CoTaskMemFree(Some(p as *const c_void)) };
    }
    r
}

/// WRFE_DIALOG_TRACE=1: every call the app makes, to the log (diagnosing an app).
fn trace(call: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("WRFE_DIALOG_TRACE").is_some()) {
        crate::log(&format!("call {call}"));
    }
}

pub(crate) fn exe_name() -> String {
    std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default()
}

#[derive(Default)]
pub(crate) struct State {
    pub model: Model,
    options: FILEOPENDIALOGOPTIONS,
    type_index: u32,
    folder: Option<String>,
    default_folder: Option<String>,
    file_name: String,
    /// SetNavigationRoot: the user cannot go above it.
    root: Option<String>,
    client: String,
    forget: bool,
    sinks: Vec<(u32, IFileDialogEvents)>,
    /// The properties the app gave with SetProperties (a save dialog hands them back).
    properties: Option<IPropertyStore>,
    /// Picked in WRFE (None: not shown by us, the real dialog has the answer).
    result: Option<Vec<String>>,
    /// While the app's event sinks are asked what they do with a selection (`folder_label`): the path that is "selected".
    probe: Option<String>,
    /// While WRFE's window is up: the window that owns it (`IOleWindow`, until the window has said its own).
    showing_owner: Option<isize>,
    /// The app closed the window (IFileDialog::Close) with this code.
    closing: Option<HRESULT>,
    /// Windows' own window was shown for this object: what the user did in it is known to the real dialog alone.
    real_shown: bool,
}

impl State {
    fn showing(&self) -> bool {
        self.showing_owner.is_some()
    }
}

// not agile: Windows' dialog answers no to IAgileObject and IMarshal, so apps in another apartment get COM's proxy as they do with it
#[implement(IFileOpenDialog, IFileSaveDialog, IFileDialog2, IFileDialogCustomize, IOleWindow, IServiceProvider, IObjectWithSite, Agile = false)]
pub struct Dialog {
    save: bool,
    real: IFileDialog,
    /// (A cell of its own: the view an app asks for reads it too. No borrow is ever held across a call into the app or the Shell, which
    /// may come back into this object.)
    st: Rc<RefCell<State>>,
    /// While WRFE's window is up, what the real dialog would tell the app is not passed on: the app hears it from us.
    muted: Rc<Cell<bool>>,
}

impl Dialog {
    /// The paths picked, copied out: the state's borrow is over before a Shell call made with them.
    fn picked(&self) -> Option<Vec<String>> {
        self.st.borrow().result.clone()
    }

    fn sinks(&self) -> Vec<IFileDialogEvents> {
        self.st.borrow().sinks.iter().map(|(_, s)| s.clone()).collect()
    }

    fn new(save: bool) -> Result<Dialog> {
        let real = real_dialog(if save { &FileSaveDialog } else { &FileOpenDialog })?;
        // Windows' defaults (a Save dialog asks before overwriting): an app that never calls SetOptions relies on them
        let options = unsafe { real.GetOptions() }.unwrap_or_default();
        let mut st = State { type_index: 1, options, ..Default::default() };
        st.model.look.options = options.0;
        Ok(Dialog { save, real, st: Rc::new(RefCell::new(st)), muted: Rc::default() })
    }

    /// Changes what the window shows; it hears of it with the next reply.
    fn touch<R>(&self, how: impl FnOnce(&mut Model) -> R) -> R {
        self.st.borrow_mut().model.touch(how)
    }

    /// Whether the app's own controls are answered from here (not once the real dialog was shown with them).
    fn ours(&self) -> bool {
        !self.st.borrow().real_shown
    }

    fn request(&self, owner: HWND) -> Request {
        let st = self.st.borrow();
        let options = st.options.0;
        let mode = if options & fos::PICKFOLDERS != 0 {
            Mode::Folder
        } else if self.save {
            Mode::Save
        } else {
            Mode::Open
        };
        let (file_dir, clean_file_name) = {
            let p = std::path::Path::new(&st.file_name);
            if p.is_absolute() {
                (
                    p.parent().map(|d| d.to_string_lossy().into_owned()),
                    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| st.file_name.clone()),
                )
            } else {
                (None, st.file_name.clone())
            }
        };
        let folder_from_app = st.folder.is_some() || file_dir.is_some();
        let folder = st
            .folder
            .clone()
            .or_else(|| st.default_folder.clone())
            .or(file_dir)
            .or_else(|| unsafe { self.real.GetFolder() }.ok().and_then(|item| item_path(&item)));
        // a folder that has gone (a drive that is not connected, a folder deleted since the app remembered it) would make the
        // window fail to open: start in the nearest folder that exists, as Windows' own dialog does
        let folder = folder
            .and_then(|f| crate::proto::nearest_existing_folder(std::path::Path::new(&f), &|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned()));
        Request {
            proto: crate::proto::PROTO,
            mode,
            multi: options & fos::ALLOWMULTISELECT != 0,
            folder,
            file_name: clean_file_name,
            filter_index: st.type_index.max(1),
            overwrite_prompt: self.save && options & fos::OVERWRITEPROMPT != 0,
            owner: owner.0 as isize,
            app: exe_name(),
            small: cfg!(target_pointer_width = "32"),
            folder_label: String::new(),
            folder_from_app: Some(folder_from_app),
            not_recent: options & fos::DONTADDTORECENT != 0,
            client: st.client.clone(),
            forget: st.forget,
            probe: None,
            look: st.model.whole_look(),
        }
    }
}

/// Windows' dialog is told to forget the relays this wrapper gave it before the wrapper goes (a relay holds the wrapper's address
/// without a count, see `Relay`; Windows' dialog could outlive the wrapper while a caller still holds it and call a relay that points at
/// freed memory). Each app sink still advised is unadvised here.
impl Drop for Dialog {
    fn drop(&mut self) {
        let cookies: Vec<u32> = match self.st.try_borrow_mut() {
            Ok(mut st) => st.sinks.drain(..).map(|(c, _)| c).collect(),
            Err(_) => return,
        };
        for c in cookies {
            // SAFETY: `real` is alive until this struct is gone, and the cookie came from its own Advise
            let _ = unsafe { self.real.Unadvise(c) };
        }
    }
}

/// The interfaces a [`Dialog`] has a table for, with the number of entries in each.
const TABLES: [(GUID, usize); 8] = [
    (IUnknown::IID, size_of::<windows_core::IInspectable_Vtbl>() / size_of::<usize>()),
    (IFileOpenDialog::IID, size_of::<IFileOpenDialog_Vtbl>() / size_of::<usize>()),
    (IFileSaveDialog::IID, size_of::<IFileSaveDialog_Vtbl>() / size_of::<usize>()),
    (IFileDialog2::IID, size_of::<IFileDialog2_Vtbl>() / size_of::<usize>()),
    (IFileDialogCustomize::IID, size_of::<IFileDialogCustomize_Vtbl>() / size_of::<usize>()),
    (IOleWindow::IID, size_of::<IOleWindow_Vtbl>() / size_of::<usize>()),
    (IServiceProvider::IID, size_of::<IServiceProvider_Vtbl>() / size_of::<usize>()),
    (IObjectWithSite::IID, size_of::<IObjectWithSite_Vtbl>() / size_of::<usize>()),
];

/// Our copies of the tables, one per original: `[original table, QueryInterface without IInspectable, the rest of the original]`.
static COPIES: std::sync::Mutex<Vec<(usize, usize)>> = std::sync::Mutex::new(Vec::new());

/// QueryInterface of the copied tables: no to IInspectable, the original's answer otherwise.
unsafe extern "system" fn query_without_inspectable(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    unsafe {
        if !iid.is_null() && *iid == windows::core::IInspectable::IID {
            if !out.is_null() {
                *out = std::ptr::null_mut();
            }
            return E_NOINTERFACE;
        }
        let table = *(this as *const *const usize);
        let original = *table.sub(1) as *const usize;
        let query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT = std::mem::transmute(*original);
        query(this, iid, out)
    }
}

/// A new dialog as COM sees it. `#[implement]` makes every object an IInspectable, Windows' dialog is not one, and .NET's
/// WinRT layer (CsWinRT) wraps an IInspectable as a WinRT object that then won't cast to IFileOpenDialog (issue 589,
/// SyncFolders: "Invalid cast from 'WinRT.IInspectable'"). So each of its tables is swapped for a copy that says no to it.
fn make(save: bool) -> Result<IUnknown> {
    let unk: IUnknown = Dialog::new(save)?.into();
    let mut copies = COPIES.lock().unwrap_or_else(|e| e.into_inner());
    for (iid, len) in TABLES {
        let mut slot = std::ptr::null_mut();
        if unsafe { unk.query(&iid, &mut slot) }.is_err() || slot.is_null() {
            continue;
        }
        // the reference the query added goes back at once: `unk` keeps the object alive
        let field = unsafe { IUnknown::from_raw(slot) }.as_raw() as *mut usize;
        let table = unsafe { *field };
        if copies.iter().any(|&(_, copy)| copy == table) {
            continue; // two interfaces of one table (IFileDialog's chain)
        }
        let copy = match copies.iter().find(|&&(orig, _)| orig == table) {
            Some(&(_, copy)) => copy,
            None => {
                let mut t = Vec::with_capacity(len + 1);
                t.push(table);
                t.push(query_without_inspectable as *const () as usize);
                t.extend((1..len).map(|i| unsafe { *(table as *const usize).add(i) }));
                let copy = unsafe { Box::leak(t.into_boxed_slice()).as_ptr().add(1) } as usize;
                copies.push((table, copy));
                copy
            }
        };
        unsafe { *field = copy };
    }
    Ok(unk)
}

/// The file a shortcut points at. `None`: not a shortcut, or none to a file that is there (one to a folder, a web page, a program
/// Windows installs on first use).
fn link_target(path: &str) -> Option<String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
    if !std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
        return None;
    }
    let file: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    let mut target = [0u16; 1024];
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(PCWSTR(file.as_ptr()), STGM_READ).ok()?;
        link.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
    }
    let len = target.iter().position(|&c| c == 0)?;
    Some(String::from_utf16_lossy(&target[..len])).filter(|t| std::path::Path::new(t).is_file())
}

/// A folder and a file that every Windows has, for asking an app what its OK button says for each.
fn probe_paths() -> Option<(String, String)> {
    let dir = std::path::PathBuf::from(std::env::var_os("SystemRoot").or_else(|| std::env::var_os("windir"))?);
    let file = ["win.ini", "notepad.exe", "explorer.exe"].iter().map(|n| dir.join(n)).find(|p| p.is_file())?;
    dir.is_dir().then(|| (dir.to_string_lossy().into_owned(), file.to_string_lossy().into_owned()))
}

/// How `Show` ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// The app took the pick.
    Taken,
    /// The user dismissed the window. Only ever that: a pick the app refused leaves the window open, and an answer that never came gets
    /// Windows' window, so that a selection is not lost as a "cancel".
    Cancelled,
    /// The app closed it, with this code.
    Closed(HRESULT),
    /// Windows' own window, now.
    Windows,
}

/// The window the talk is with: WRFE's over the pipe, or a scripted one in tests.
trait Talk {
    fn next(&mut self) -> std::result::Result<Msg, Broken>;
    fn reply(&mut self, r: &Reply) -> std::result::Result<(), Broken>;
}

impl Talk for ipc::Window {
    fn next(&mut self) -> std::result::Result<Msg, Broken> {
        ipc::Window::next(self)
    }
    fn reply(&mut self, r: &Reply) -> std::result::Result<(), Broken> {
        ipc::Window::reply(self, r)
    }
}

/// The app's window, out of reach while ours is up, as under any dialog. Given back however the call ends, and only if it was this call
/// that took it.
struct Owner {
    top: HWND,
    taken: bool,
}

impl Owner {
    fn take(owner: HWND) -> Owner {
        if owner.is_invalid() {
            return Owner { top: owner, taken: false };
        }
        // (an app may name a control inside its window)
        let root = unsafe { GetAncestor(owner, GA_ROOT) };
        let top = if root.is_invalid() { owner } else { root };
        let taken = unsafe { IsWindowEnabled(top) }.as_bool();
        if taken {
            let _ = unsafe { EnableWindow(top, false) };
        }
        Owner { top, taken }
    }

    fn give_back(&mut self) {
        if std::mem::take(&mut self.taken) {
            let _ = unsafe { EnableWindow(self.top, true) };
        }
    }

    fn to_front(&self) {
        if !self.top.is_invalid() {
            let _ = unsafe { SetForegroundWindow(self.top) };
        }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.give_back();
    }
}

/// The state while WRFE's window is up, ended however `Show` returns.
struct Showing<'a>(&'a Dialog);

impl Drop for Showing<'_> {
    fn drop(&mut self) {
        self.0.muted.set(false);
        if let Ok(mut st) = self.0.st.try_borrow_mut() {
            st.showing_owner = None;
            st.closing = None;
            st.model.live = None;
        }
    }
}

/// Whether saving to `target` would fail, asked the way Windows' own dialog does: by making the file and taking it away again. Only what
/// is certain counts (no right to write there, a write-protected disk): anything else is left to the app.
fn cannot_write(target: &str, options: u32) -> Option<Why> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_WRITE_PROTECT};
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const DELETE: u32 = 0x0001_0000;
    const DELETE_ON_CLOSE: u32 = 0x0400_0000;
    const READ_ONLY: u32 = 1;
    match std::fs::symlink_metadata(target) {
        Ok(m) => return (options & fos::NOREADONLYRETURN != 0 && !m.is_dir() && m.file_attributes() & READ_ONLY != 0).then_some(Why::ReadOnly),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return None,
        Err(_) => {}
    }
    if options & fos::NOTESTFILECREATE != 0 {
        return None;
    }
    let made =
        std::fs::OpenOptions::new().write(true).create_new(true).access_mode(GENERIC_WRITE | DELETE).custom_flags(DELETE_ON_CLOSE).open(target);
    let code = made.err()?.raw_os_error()? as u32;
    match code {
        c if c == ERROR_ACCESS_DENIED.0 => Some(Why::NoPermission),
        c if c == ERROR_WRITE_PROTECT.0 => Some(Why::WriteProtected),
        _ => None,
    }
}

/// Whether another program holds `path` so that it cannot be opened for reading.
fn in_use(path: &str) -> bool {
    use windows::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    std::fs::File::open(path)
        .err()
        .and_then(|e| e.raw_os_error())
        .is_some_and(|c| c as u32 == ERROR_SHARING_VIOLATION.0 || c as u32 == ERROR_LOCK_VIOLATION.0)
}

impl Dialog_Impl {
    /// This object as the app's event sinks are told of it.
    fn me(&self) -> Result<IFileDialog> {
        self.to_interface::<IFileOpenDialog>().cast()
    }

    /// Tells every sink something. (Called through the table and not through the wrapper methods, which take any success code for "yes":
    /// S_FALSE means something here.)
    fn tell(&self, what: impl Fn(&IFileDialogEvents, *mut c_void) -> HRESULT) -> Vec<HRESULT> {
        let Ok(me) = self.me() else { return Vec::new() };
        self.sinks().iter().map(|s| what(s, Interface::as_raw(&me))).collect()
    }

    /// Tells every sink that listens to the app's own controls something.
    fn tell_controls(&self, what: impl Fn(&IFileDialogControlEvents, *mut c_void) -> HRESULT) {
        let me = self.to_interface::<IFileDialogCustomize>();
        for s in self.sinks() {
            if let Ok(c) = s.cast::<IFileDialogControlEvents>() {
                let _ = what(&c, Interface::as_raw(&me));
            }
        }
    }

    /// What the app's OK button says while a FOLDER is selected, when that is something else than for a file: such an app takes
    /// the folder as the answer (`proto::folder_label_from` says why). Asked of the app's own event sinks before the window is
    /// shown, as Windows' dialog asks them on every change of the selection: once with a folder "selected", once with a file.
    /// Only selection changes are told, never a change of folder: after that one the JetBrains runtime takes a cancelled dialog
    /// for "use the folder that was open". Empty for a Save dialog, a folder picker, and an app that listens to nothing.
    fn folder_label(&self) -> String {
        let (none, before, plain_open) = {
            let st = self.st.borrow();
            (st.sinks.is_empty(), st.model.look.ok_label.clone(), !self.save && st.options.0 & fos::PICKFOLDERS == 0)
        };
        if !plain_open || none {
            return String::new();
        }
        let Some((folder, file)) = probe_paths() else { return String::new() };
        let ask = |path: &str| -> String {
            {
                let mut st = self.st.borrow_mut();
                st.probe = Some(path.to_string());
                st.model.look.ok_label = String::new();
            }
            // (what the app answers does not matter; what it calls the button while it is asked does)
            self.tell(|s, me| unsafe { (Interface::vtable(s).OnSelectionChange)(Interface::as_raw(s), me) });
            self.st.borrow().model.look.ok_label.clone()
        };
        let for_folder = ask(&folder);
        let for_file = ask(&file);
        let mut st = self.st.borrow_mut();
        st.probe = None;
        // the button is left as the app names it for a file, or as it was
        st.model.look.ok_label = if for_file.trim().is_empty() { before } else { for_file.clone() };
        crate::proto::folder_label_from(&for_folder, &for_file)
    }

    /// Why Windows' own window is shown without asking WRFE.
    fn windows_instead(&self) -> Option<&'static str> {
        if crate::says_yes(std::env::var("WRFE_DIALOG_OFF").ok().as_deref()) {
            return Some("WRFE_DIALOG_OFF");
        }
        if switched_off(self.save) {
            return Some("WRFE is switched off");
        }
        let dir = safety::data_dir()?;
        if safety::steps_back(&dir, &exe_name(), process_runs) {
            return Some("this program ended in the middle of a WRFE window before");
        }
        None
    }

    /// Windows' own window, set up as the app asked, and with what the user already did in ours.
    fn windows_own(&self, owner: HWND) -> Result<()> {
        let (live, name) = {
            let mut st = self.st.borrow_mut();
            st.real_shown = true;
            st.result = None;
            (st.model.live.take(), st.file_name.clone())
        };
        if let Some(l) = live.filter(|l| l.hwnd != 0) {
            unsafe {
                if let Some(item) = l.folder.and_then(|f| item_for(&f).ok()) {
                    let _ = self.real.SetFolder(&item);
                }
                if !l.name.is_empty() && l.name != name {
                    let _ = self.real.SetFileName(&windows::core::HSTRING::from(l.name));
                }
                if l.filter_index > 0 {
                    let _ = self.real.SetFileTypeIndex(l.filter_index);
                }
            }
        }
        unsafe { self.real.Show(Some(owner)) }
    }

    /// WRFE's window, from the request to the end.
    fn show_ours(&self, owner: HWND) -> End {
        let folder_label = self.folder_label();
        let mut req = self.request(owner);
        if !folder_label.is_empty() {
            crate::log(&format!("show: the app takes a folder too (its button says {folder_label:?} for one)"));
        }
        req.folder_label = folder_label;
        // (the setup program's check of the whole way: it asks for an answer without a window, with this file)
        req.probe = std::env::var("WRFE_DIALOG_CHECK").ok().filter(|p| !p.is_empty());
        let names: Vec<String> = req.look.controls.iter().map(|c| format!("{:?} {:?}", c.kind, c.label)).collect();
        crate::log(&format!("show: {:?}, owner {:?}, {} control(s) {}", req.mode, owner.0, names.len(), names.join(", ")));
        let _mark = safety::data_dir().map(|d| safety::Asking::mark(&d, &exe_name(), std::process::id()));
        let mut held = Owner::take(owner);
        {
            let mut st = self.st.borrow_mut();
            st.model.begin();
            st.showing_owner = Some(owner.0 as isize);
            st.closing = None;
        }
        self.muted.set(true);
        #[cfg(test)]
        if let Some(mut script) = tests::SCRIPT.with(|s| s.borrow_mut().take()) {
            let first = Talk::next(&mut script).expect("a script says something");
            return self.talk(&mut script, first, &req, &mut held);
        }
        let Some((mut window, first)) = ipc::open(&req) else { return End::Windows };
        let end = self.talk(&mut window, first, &req, &mut held);
        if end != End::Windows {
            held.give_back();
            window.let_go();
            held.to_front();
        }
        end
    }

    /// Listens to the window and answers it, until the user or the app is done.
    fn talk(&self, window: &mut dyn Talk, first: Msg, req: &Request, held: &mut Owner) -> End {
        let mut heard = Ok(first);
        loop {
            let msg = match heard {
                Ok(m) => m,
                Err(Broken::Quit) => return End::Cancelled,
                Err(e) => {
                    crate::log(&format!("show: WRFE's window is gone without an answer ({e:?})"));
                    return End::Windows;
                }
            };
            if let Some(l) = &mut self.st.borrow_mut().model.live {
                l.name = msg.name.clone();
                l.filter_index = msg.filter_index;
                l.view = msg.view;
                l.count = msg.count;
            }
            let (mut answer, mut end) = match msg.ev {
                // (the last words: nothing is answered)
                Event::Cancel => return End::Cancelled,
                Event::Windows => {
                    crate::log("show: Windows' window was asked for");
                    return End::Windows;
                }
                Event::Accept { paths, drop } => match self.accept(paths, drop, req, msg.filter_index) {
                    Answer::Go => (Answer::Go, Some(End::Taken)),
                    other => (other, None),
                },
                ev => (self.happened(ev, req, msg.filter_index), None),
            };
            if let Some(code) = self.st.borrow_mut().closing.take() {
                crate::log(&format!("show: the app closed the window ({code:?})"));
                (answer, end) = (Answer::Close, Some(End::Closed(code)));
            }
            if end.is_some() {
                // (before the window hears it: when it goes, the app's own window is the next one in front, if it can be)
                held.give_back();
            }
            let look = self.st.borrow_mut().model.news();
            let said = window.reply(&Reply { answer, look });
            if let Some(end) = end {
                return end;
            }
            heard = said.and_then(|_| window.next());
        }
    }

    /// One thing the user did, told to the app.
    fn happened(&self, ev: Event, req: &Request, filter_index: u32) -> Answer {
        match ev {
            Event::Ready { hwnd } => {
                if let Some(l) = &mut self.st.borrow_mut().model.live {
                    l.hwnd = hwnd;
                }
                Answer::Go
            }
            Event::Folder { path } => self.folder_shown(path, req),
            Event::Selection { paths } => {
                if let Some(l) = &mut self.st.borrow_mut().model.live {
                    l.selection = paths;
                }
                self.tell(|s, me| unsafe { (Interface::vtable(s).OnSelectionChange)(Interface::as_raw(s), me) });
                Answer::Go
            }
            Event::Type => {
                self.st.borrow_mut().type_index = filter_index;
                let _ = unsafe { self.real.SetFileTypeIndex(filter_index) };
                self.tell(|s, me| unsafe { (Interface::vtable(s).OnTypeChange)(Interface::as_raw(s), me) });
                Answer::Go
            }
            Event::Button { id } => {
                self.tell_controls(|c, me| unsafe { (Interface::vtable(c).OnButtonClicked)(Interface::as_raw(c), me, id) });
                Answer::Go
            }
            Event::Check { id, on } => {
                self.st.borrow_mut().model.controls.change(id, |c| c.on = on);
                self.to_real(|c| unsafe { c.SetCheckButtonState(id, on) });
                self.tell_controls(|c, me| unsafe { (Interface::vtable(c).OnCheckButtonToggled)(Interface::as_raw(c), me, id, on.into()) });
                Answer::Go
            }
            Event::Item { id, item } => {
                self.choose(id, item);
                self.tell_controls(|c, me| unsafe { (Interface::vtable(c).OnItemSelected)(Interface::as_raw(c), me, id, item) });
                Answer::Go
            }
            Event::Activating { id } => {
                self.tell_controls(|c, me| unsafe { (Interface::vtable(c).OnControlActivating)(Interface::as_raw(c), me, id) });
                Answer::Go
            }
            Event::Text { id, text } => {
                self.to_real(|c| unsafe { c.SetEditBoxText(id, &windows::core::HSTRING::from(&text)) });
                self.st.borrow_mut().model.controls.change(id, |c| c.text = text);
                Answer::Go
            }
            Event::Overwrite { path } => self.overwrite(path),
            Event::Tick | Event::Accept { .. } | Event::Cancel | Event::Windows => Answer::Go,
        }
    }

    fn to_real(&self, what: impl FnOnce(&IFileDialogCustomize) -> Result<()>) {
        if let Ok(c) = self.real.cast::<IFileDialogCustomize>() {
            let _ = what(&c);
        }
    }

    /// An item of a list, of a radio group or of the Open button's arrow is the chosen one now. (A menu has none.)
    fn choose(&self, id: u32, item: u32) {
        let keeps = {
            let mut st = self.st.borrow_mut();
            st.model.controls.change(id, |c| {
                if c.kind != Kind::Menu {
                    c.chosen = Some(item);
                }
            });
            st.model.controls.get(id).is_some_and(|c| c.kind != Kind::Menu)
        };
        if keeps {
            self.to_real(|c| unsafe { c.SetSelectedControlItem(id, item) });
        }
    }

    /// The window shows another folder. The app may send it back, or somewhere else (it calls SetFolder while it is asked).
    fn folder_shown(&self, path: String, req: &Request) -> Answer {
        let (root, set_before) = {
            let st = self.st.borrow();
            (st.root.clone(), st.model.look.folder.rev)
        };
        // (an empty path: a place that is no folder, such as WRFE's Home. The app hears that the window moved, but not to where.)
        let real_place = !path.is_empty();
        if real_place && root.is_some_and(|r| !crate::model::within(&r, &path)) {
            return Answer::No(Why::App);
        }
        if real_place && let Ok(item) = item_for(&path) {
            let answers = self.tell(|s, me| unsafe { (Interface::vtable(s).OnFolderChanging)(Interface::as_raw(s), me, Interface::as_raw(&item)) });
            if self.st.borrow().model.look.folder.rev != set_before {
                return Answer::Go;
            }
            // (yes is S_OK, or that the app does not care: E_NOTIMPL)
            if answers.iter().any(|hr| *hr != S_OK && *hr != E_NOTIMPL) {
                return Answer::No(Why::App);
            }
        }
        if let Some(l) = &mut self.st.borrow_mut().model.live {
            l.folder = Some(path).filter(|p| !p.is_empty());
            l.selection.clear();
        }
        // (an app that takes a folder too is not told: after a folder change the JetBrains runtime takes a cancelled dialog for use
        // the folder that was open, so cancelling in GoLand opened the starting folder as a project)
        if req.folder_label.is_empty() {
            self.tell(|s, me| unsafe { (Interface::vtable(s).OnFolderChange)(Interface::as_raw(s), me) });
        }
        Answer::Go
    }

    /// The file is there already: the app may decide, else the user is asked.
    fn overwrite(&self, path: String) -> Answer {
        let Ok(item) = item_for(&path) else { return Answer::Ask };
        self.st.borrow_mut().result = Some(vec![path]);
        let said = Cell::new(FDEOR_DEFAULT);
        self.tell(|s, me| {
            let mut r = FDEOR_DEFAULT;
            let hr = unsafe { (Interface::vtable(s).OnOverwrite)(Interface::as_raw(s), me, Interface::as_raw(&item), &mut r) };
            if hr == S_OK && r != FDEOR_DEFAULT {
                said.set(r);
            }
            hr
        });
        self.st.borrow_mut().result = None;
        match said.get() {
            FDEOR_ACCEPT => Answer::Go,
            FDEOR_REFUSE => Answer::No(Why::App),
            _ => Answer::Ask,
        }
    }

    /// The user pressed Open / Save.
    fn accept(&self, mut paths: Vec<String>, drop: Option<(u32, u32)>, req: &Request, filter_index: u32) -> Answer {
        let Some(first) = paths.first().cloned() else { return Answer::No(Why::App) };
        let options = self.st.borrow().options.0;
        if let Some((id, item)) = drop {
            self.choose(id, item);
        }
        // A shortcut stands for the file it points at, as in Windows' dialog, unless the app asked for the shortcut itself. Windows'
        // "Open with" started the picked .lnk as a program: "This app can't run on your PC".
        if req.mode == Mode::Open && options & fos::NODEREFERENCELINKS == 0 {
            for p in paths.iter_mut() {
                if let Some(target) = link_target(p) {
                    *p = target;
                }
            }
        }
        if options & fos::NOVALIDATE == 0 {
            if req.mode == Mode::Save
                && let Some(why) = cannot_write(&first, options)
            {
                crate::log(&format!("show: that place cannot be saved to ({why:?})"));
                return Answer::No(why);
            }
            if req.mode == Mode::Open && options & fos::SHAREAWARE != 0 {
                for p in &paths {
                    if in_use(p)
                        && let Some(no) = self.share_violation(p)
                    {
                        return no;
                    }
                }
            }
        }
        crate::log(&format!("show: {:?} picked {} item(s), {} event sink(s)", req.mode, paths.len(), self.st.borrow().sinks.len()));
        // The folder the pick was made in is told first, as Windows' dialog tells every folder it goes to (OnFolderChanging): Qt 6
        // keeps its `currentFolder` only from there, and Free Download Manager reads that, not the selection. A folder picker's folder
        // is the one picked; a file's is the folder it is in, which was told already unless the user typed another path. What the app
        // answers does not matter here: the pick is made.
        let picked_in = if req.mode == Mode::Folder {
            Some(first.clone())
        } else {
            std::path::Path::new(&first).parent().map(|d| d.to_string_lossy().into_owned())
        };
        let told = self.st.borrow().model.live.as_ref().and_then(|l| l.folder.clone());
        if let Some(dir) = picked_in.filter(|d| !d.is_empty() && !told.is_some_and(|t| t.eq_ignore_ascii_case(d)))
            && let Ok(item) = item_for(&dir)
        {
            self.tell(|s, me| unsafe { (Interface::vtable(s).OnFolderChanging)(Interface::as_raw(s), me, Interface::as_raw(&item)) });
        }
        {
            let mut st = self.st.borrow_mut();
            // (an app that set no file types gets 0, as from Windows' dialog: Flutter reads 1 as the first entry of its empty list)
            st.type_index = if st.model.look.filters.is_empty() { 0 } else { filter_index.max(1) };
            st.file_name = std::path::Path::new(&paths[0]).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            st.result = Some(paths.clone());
        }
        // The app may still refuse the choice: only S_FALSE from OnFileOk does that, and the window stays. Anything else accepts, as in
        // Windows' dialog: Chrome's sinks answer E_NOTIMPL.
        for hr in self.tell(|s, me| unsafe { (Interface::vtable(s).OnFileOk)(Interface::as_raw(s), me) }) {
            if hr == S_FALSE {
                crate::log("show: the app refused the choice in OnFileOk (S_FALSE)");
                self.st.borrow_mut().result = None;
                return Answer::No(Why::App);
            }
            if hr != S_OK {
                crate::log(&format!("show: OnFileOk answered {hr:?}, taken as accepted"));
            }
        }
        // Without this option the app's current folder follows the file, as with Windows' dialog (old programs read "file.txt" there).
        if options & fos::NOCHANGEDIR == 0
            && req.mode != Mode::Folder
            && let Some(dir) = std::path::Path::new(&paths[0]).parent()
        {
            let _ = std::env::set_current_dir(dir);
        }
        Answer::Go
    }

    /// Another program holds the file. `None`: the app takes it all the same.
    fn share_violation(&self, path: &str) -> Option<Answer> {
        let item = item_for(path).ok()?;
        let said = Cell::new(FDESVR_DEFAULT);
        self.tell(|s, me| {
            let mut r = FDESVR_DEFAULT;
            let hr = unsafe { (Interface::vtable(s).OnShareViolation)(Interface::as_raw(s), me, Interface::as_raw(&item), &mut r) };
            if hr == S_OK && r != FDESVR_DEFAULT {
                said.set(r);
            }
            hr
        });
        match said.get() {
            FDESVR_ACCEPT => None,
            FDESVR_REFUSE => Some(Answer::No(Why::App)),
            _ => Some(Answer::No(Why::InUse)),
        }
    }
}

/// Whether a process with that id runs (one that may not be looked at does).
fn process_runs(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, STILL_ACTIVE};
    use windows::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => {
                let mut code = 0u32;
                let ok = GetExitCodeProcess(h, &mut code).is_ok();
                let _ = CloseHandle(h);
                !ok || code == STILL_ACTIVE.0 as u32
            }
            Err(e) => e.code() != ERROR_INVALID_PARAMETER.to_hresult(),
        }
    }
}

impl IModalWindow_Impl for Dialog_Impl {
    fn Show(&self, owner: HWND) -> Result<()> {
        trace("Show");
        if self.st.borrow().showing() {
            return Err(E_FAIL.into()); // (it is up already)
        }
        self.st.borrow_mut().result = None;
        if let Some(why) = self.windows_instead() {
            crate::log(&format!("show: Windows' window: {why}"));
            return self.windows_own(owner);
        }
        // (a fault of ours must not become the app's: it ends here, and the app gets Windows' window)
        let end = {
            let shown = Showing(self);
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.show_ours(owner))).unwrap_or_else(|_| {
                crate::log("show: a fault in this DLL");
                End::Windows
            });
            if end == End::Windows {
                // (kept for `windows_own`: what the user already did in our window)
                let live = self.st.try_borrow_mut().ok().and_then(|mut st| st.model.live.take());
                std::mem::drop(shown);
                if let Ok(mut st) = self.st.try_borrow_mut() {
                    st.model.live = live;
                }
            }
            end
        };
        match end {
            End::Taken => {
                if let Some(dir) = safety::data_dir() {
                    safety::forgive(&dir, &exe_name());
                }
                Ok(())
            }
            End::Cancelled => {
                crate::log("show: cancelled");
                Err(ERROR_CANCELLED.to_hresult().into())
            }
            End::Closed(code) => pass(code),
            End::Windows => {
                crate::log("show: Windows' window");
                self.windows_own(owner)
            }
        }
    }
}

// The dialog's window is WRFE's while it is up (WPF asks for it in OnFileOk, as the parent of its own questions, and gives up on the
// pick without one). It belongs to another process: an app can put its message boxes over it, but not change what is inside.
impl IOleWindow_Impl for Dialog_Impl {
    fn GetWindow(&self) -> Result<HWND> {
        trace("GetWindow");
        let ours = {
            let st = self.st.borrow();
            st.showing_owner.map(|o| st.model.live.as_ref().map(|l| l.hwnd).filter(|h| *h != 0).unwrap_or(o))
        };
        if let Some(h) = ours {
            return Ok(HWND(h as *mut c_void));
        }
        unsafe { self.real.cast::<IOleWindow>()?.GetWindow() }
    }
    fn ContextSensitiveHelp(&self, enter: BOOL) -> Result<()> {
        trace("ContextSensitiveHelp");
        unsafe { self.real.cast::<IOleWindow>()?.ContextSensitiveHelp(enter.as_bool()) }
    }
}

impl IServiceProvider_Impl for Dialog_Impl {
    fn QueryService(&self, service: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        trace("QueryService");
        if service.is_null() || iid.is_null() || out.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *out = std::ptr::null_mut() };
        // (SID_SFolderView is the id of IFolderView)
        if self.st.borrow().showing() {
            if unsafe { *service } == IFolderView::IID {
                return unsafe { crate::view::View::new(self.st.clone()).query(iid, out).ok() };
            }
            return Err(E_NOINTERFACE.into());
        }
        let real = self.real.cast::<IServiceProvider>()?;
        unsafe { (Interface::vtable(&real).QueryService)(Interface::as_raw(&real), service, iid, out).ok() }
    }
}

impl IObjectWithSite_Impl for Dialog_Impl {
    fn SetSite(&self, site: Ref<IUnknown>) -> Result<()> {
        trace("SetSite");
        unsafe { self.real.cast::<IObjectWithSite>()?.SetSite(site.as_ref()) }
    }
    fn GetSite(&self, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        trace("GetSite");
        let real = self.real.cast::<IObjectWithSite>()?;
        unsafe { (Interface::vtable(&real).GetSite)(Interface::as_raw(&real), iid, out).ok() }
    }
}

// In all that follows the real dialog is asked first: what it refuses is refused to the app in the same words, and is not taken over.

impl IFileDialog2_Impl for Dialog_Impl {
    fn SetCancelButtonLabel(&self, label: &PCWSTR) -> Result<()> {
        trace("SetCancelButtonLabel");
        unsafe { self.real.cast::<IFileDialog2>()?.SetCancelButtonLabel(*label)? };
        self.touch(|m| m.look.cancel_label = wstr(label));
        Ok(())
    }
    fn SetNavigationRoot(&self, psi: Ref<IShellItem>) -> Result<()> {
        trace("SetNavigationRoot");
        let item = psi.ok()?;
        unsafe { self.real.cast::<IFileDialog2>()?.SetNavigationRoot(item)? };
        let root = item_path(item);
        self.st.borrow_mut().root = root;
        Ok(())
    }
}

impl IFileDialog_Impl for Dialog_Impl {
    fn SetFileTypes(&self, n: u32, specs: *const COMDLG_FILTERSPEC) -> Result<()> {
        trace("SetFileTypes");
        if specs.is_null() || n == 0 {
            return unsafe { (Interface::vtable(&self.real).SetFileTypes)(Interface::as_raw(&self.real), n, specs).ok() };
        }
        let specs = unsafe { std::slice::from_raw_parts(specs, n as usize) };
        unsafe { self.real.SetFileTypes(specs)? };
        let filters = specs.iter().map(|s| Filter { name: wstr(&s.pszName), spec: wstr(&s.pszSpec) }).collect();
        self.touch(|m| m.look.filters = filters);
        Ok(())
    }
    fn SetFileTypeIndex(&self, i: u32) -> Result<()> {
        trace("SetFileTypeIndex");
        unsafe { self.real.SetFileTypeIndex(i)? };
        let mut st = self.st.borrow_mut();
        st.type_index = i;
        st.model.touch(|m| m.look.filter_index.put(i));
        Ok(())
    }
    fn GetFileTypeIndex(&self) -> Result<u32> {
        trace("GetFileTypeIndex");
        {
            let st = self.st.borrow();
            if st.result.is_some() || st.showing() {
                return Ok(st.type_index);
            }
        }
        unsafe { self.real.GetFileTypeIndex() }
    }
    fn Advise(&self, sink: Ref<IFileDialogEvents>) -> Result<u32> {
        trace("Advise");
        let s = sink.ok()?;
        // Windows' dialog is given a relay: what it tells the sink names THIS object, the one the app holds (see `Relay`)
        let me = self.me()?;
        let me_custom = self.to_interface::<IFileDialogCustomize>();
        let relay: IFileDialogEvents = Relay { app: s.clone(), me: me.as_raw(), me_custom: me_custom.as_raw(), muted: self.muted.clone() }.into();
        let cookie = unsafe { self.real.Advise(&relay)? };
        self.st.borrow_mut().sinks.push((cookie, s.clone()));
        Ok(cookie)
    }
    fn Unadvise(&self, cookie: u32) -> Result<()> {
        trace("Unadvise");
        let gone: Vec<_> = {
            let mut st = self.st.borrow_mut();
            let (gone, kept) = std::mem::take(&mut st.sinks).into_iter().partition(|(c, _)| *c == cookie);
            st.sinks = kept;
            gone
        };
        // (let go of outside the borrow: it may be the app's last reference to its sink)
        drop::<Vec<(u32, IFileDialogEvents)>>(gone);
        unsafe { self.real.Unadvise(cookie) }
    }
    fn SetOptions(&self, options: FILEOPENDIALOGOPTIONS) -> Result<()> {
        trace("SetOptions");
        unsafe { self.real.SetOptions(options)? };
        let mut st = self.st.borrow_mut();
        st.options = options;
        st.model.touch(|m| m.look.options = options.0);
        Ok(())
    }
    fn GetOptions(&self) -> Result<FILEOPENDIALOGOPTIONS> {
        trace("GetOptions");
        unsafe { self.real.GetOptions() }
    }
    fn SetDefaultFolder(&self, psi: Ref<IShellItem>) -> Result<()> {
        trace("SetDefaultFolder");
        let i = psi.ok()?;
        unsafe { self.real.SetDefaultFolder(i)? };
        let path = item_path(i);
        self.st.borrow_mut().default_folder = path;
        Ok(())
    }
    fn SetFolder(&self, psi: Ref<IShellItem>) -> Result<()> {
        trace("SetFolder");
        let i = psi.ok()?;
        unsafe { self.real.SetFolder(i)? };
        let path = item_path(i);
        let mut st = self.st.borrow_mut();
        if let Some(p) = path.clone().filter(|_| st.showing()) {
            st.model.touch(|m| m.look.folder.put(p));
        }
        st.folder = path;
        Ok(())
    }
    fn GetFolder(&self) -> Result<IShellItem> {
        trace("GetFolder");
        let path = {
            let st = self.st.borrow();
            match &st.result {
                Some(r) => r.first().and_then(|f| std::path::Path::new(f).parent()).map(|d| d.to_string_lossy().into_owned()),
                None => st.model.live.as_ref().and_then(|l| l.folder.clone()),
            }
        };
        match path {
            Some(p) => item_for(&p),
            None => unsafe { self.real.GetFolder() },
        }
    }
    fn GetCurrentSelection(&self) -> Result<IShellItem> {
        trace("GetCurrentSelection");
        // (while the app is asked what it does with a selection: that selection)
        let (path, showing) = {
            let st = self.st.borrow();
            let live = st.model.live.as_ref().and_then(|l| l.selection.first().cloned());
            (st.probe.clone().or_else(|| st.result.as_ref().and_then(|r| r.first().cloned())).or(live), st.showing())
        };
        match path {
            Some(p) => item_for(&p),
            None if showing => Err(E_FAIL.into()),
            None => unsafe { self.real.GetCurrentSelection() },
        }
    }
    fn SetFileName(&self, name: &PCWSTR) -> Result<()> {
        trace("SetFileName");
        unsafe { self.real.SetFileName(*name)? };
        let name = wstr(name);
        let mut st = self.st.borrow_mut();
        st.file_name = name.clone();
        if st.showing() {
            st.model.touch(|m| {
                m.look.name.put(name.clone());
                if let Some(l) = &mut m.live {
                    l.name = name;
                }
            });
        }
        Ok(())
    }
    fn GetFileName(&self) -> Result<PWSTR> {
        trace("GetFileName");
        let name = {
            let st = self.st.borrow();
            if st.probe.is_some() || st.result.is_some() {
                Some(st.file_name.clone())
            } else {
                st.model.live.as_ref().filter(|l| l.hwnd != 0).map(|l| l.name.clone())
            }
        };
        match name {
            Some(n) => co_string(&n),
            None => unsafe { self.real.GetFileName() },
        }
    }
    fn SetTitle(&self, title: &PCWSTR) -> Result<()> {
        trace("SetTitle");
        unsafe { self.real.SetTitle(*title)? };
        self.touch(|m| m.look.title = wstr(title));
        Ok(())
    }
    fn SetOkButtonLabel(&self, text: &PCWSTR) -> Result<()> {
        trace("SetOkButtonLabel");
        unsafe { self.real.SetOkButtonLabel(*text)? };
        self.touch(|m| m.look.ok_label = wstr(text));
        Ok(())
    }
    fn SetFileNameLabel(&self, label: &PCWSTR) -> Result<()> {
        trace("SetFileNameLabel");
        unsafe { self.real.SetFileNameLabel(*label)? };
        self.touch(|m| m.look.name_label = wstr(label));
        Ok(())
    }
    fn GetResult(&self) -> Result<IShellItem> {
        trace("GetResult");
        // Windows says GetResult fails when many items were chosen and the app must read them with GetResults. An app that trusts
        // that answer takes a success here as one file and never asks for the rest (an MFC app read only the first of many files).
        if let Some(picked) = self.picked() {
            let [first] = picked.as_slice() else {
                crate::log(&format!("GetResult -> FAILED ({} items picked)", picked.len()));
                return Err(E_FAIL.into());
            };
            let r = item_for(first);
            crate::log(&format!("GetResult -> {}", if r.is_ok() { "ok" } else { "FAILED" }));
            return r;
        }
        unsafe { self.real.GetResult() }
    }
    fn AddPlace(&self, psi: Ref<IShellItem>, at: FDAP) -> Result<()> {
        trace("AddPlace");
        let item = psi.ok()?;
        unsafe { self.real.AddPlace(item, at)? };
        if let Some(path) = item_path(item) {
            let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().map(take_string).filter(|n| !n.is_empty());
            let name = name.unwrap_or_else(|| path.rsplit('\\').find(|p| !p.is_empty()).unwrap_or(&path).to_string());
            self.touch(|m| m.add_place(Place { name, path }, at == FDAP_TOP));
        }
        Ok(())
    }
    fn SetDefaultExtension(&self, ext: &PCWSTR) -> Result<()> {
        trace("SetDefaultExtension");
        unsafe { self.real.SetDefaultExtension(*ext)? };
        self.touch(|m| m.look.default_ext = wstr(ext).trim_start_matches('.').to_string());
        Ok(())
    }
    fn Close(&self, hr: HRESULT) -> Result<()> {
        trace("Close");
        if self.st.borrow().showing() {
            self.st.borrow_mut().closing = Some(hr);
            return Ok(());
        }
        unsafe { self.real.Close(hr) }
    }
    fn SetClientGuid(&self, guid: *const GUID) -> Result<()> {
        trace("SetClientGuid");
        if guid.is_null() {
            return Err(E_POINTER.into());
        }
        let g = unsafe { *guid };
        unsafe { self.real.SetClientGuid(&g)? };
        self.st.borrow_mut().client = crate::model::guid_text(g.data1, g.data2, g.data3, g.data4);
        Ok(())
    }
    fn ClearClientData(&self) -> Result<()> {
        trace("ClearClientData");
        self.st.borrow_mut().forget = true;
        unsafe { self.real.ClearClientData() }
    }
    fn SetFilter(&self, filter: Ref<IShellItemFilter>) -> Result<()> {
        trace("SetFilter");
        unsafe { self.real.SetFilter(filter.ok()?) }
    }
}

impl IFileOpenDialog_Impl for Dialog_Impl {
    fn GetResults(&self) -> Result<IShellItemArray> {
        trace("GetResults");
        if let Some(r) = self.picked() {
            let a = items_for(&r);
            crate::log(&format!("GetResults -> {}", if a.is_ok() { "ok" } else { "FAILED" }));
            return a;
        }
        unsafe { self.real.cast::<IFileOpenDialog>()?.GetResults() }
    }
    fn GetSelectedItems(&self) -> Result<IShellItemArray> {
        trace("GetSelectedItems");
        let (paths, showing) = {
            let st = self.st.borrow();
            let live = st.model.live.as_ref().map(|l| l.selection.clone());
            (st.probe.clone().map(|p| vec![p]).or_else(|| st.result.clone()).or(live).unwrap_or_default(), st.showing())
        };
        if !paths.is_empty() {
            return items_for(&paths);
        }
        if showing {
            return Err(E_FAIL.into());
        }
        unsafe { self.real.cast::<IFileOpenDialog>()?.GetSelectedItems() }
    }
}

impl IFileSaveDialog_Impl for Dialog_Impl {
    fn SetSaveAsItem(&self, psi: Ref<IShellItem>) -> Result<()> {
        trace("SetSaveAsItem");
        let i = psi.ok()?;
        unsafe { self.real.cast::<IFileSaveDialog>()?.SetSaveAsItem(i)? };
        if let Some(p) = item_path(i) {
            let path = std::path::Path::new(&p);
            let mut st = self.st.borrow_mut();
            st.folder = path.parent().map(|d| d.to_string_lossy().into_owned());
            st.file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        }
        Ok(())
    }
    fn SetProperties(&self, store: Ref<IPropertyStore>) -> Result<()> {
        trace("SetProperties");
        let s = store.ok()?;
        unsafe { self.real.cast::<IFileSaveDialog>()?.SetProperties(s)? };
        self.st.borrow_mut().properties = Some(s.clone());
        Ok(())
    }
    fn SetCollectedProperties(&self, list: Ref<IPropertyDescriptionList>, append_default: BOOL) -> Result<()> {
        trace("SetCollectedProperties");
        unsafe { self.real.cast::<IFileSaveDialog>()?.SetCollectedProperties(list.ok()?, append_default.as_bool()) }
    }
    fn GetProperties(&self) -> Result<IPropertyStore> {
        trace("GetProperties");
        // Picked in WRFE: the real dialog was never shown and has none to give (it fails, and "Microsoft Print to PDF", which asks for
        // them, then gave up on the file). The app's own properties, else an empty store: nothing was edited.
        let (ours, given) = {
            let st = self.st.borrow();
            (st.result.is_some(), st.properties.clone())
        };
        if ours {
            if let Some(s) = given {
                return Ok(s);
            }
            let mut p: *mut c_void = std::ptr::null_mut();
            unsafe { windows::Win32::UI::Shell::PropertiesSystem::PSCreateMemoryPropertyStore(&IPropertyStore::IID, &mut p)? };
            return Ok(unsafe { IPropertyStore::from_raw(p) });
        }
        unsafe { self.real.cast::<IFileSaveDialog>()?.GetProperties() }
    }
    fn ApplyProperties(&self, psi: Ref<IShellItem>, store: Ref<IPropertyStore>, hwnd: HWND, sink: Ref<IFileOperationProgressSink>) -> Result<()> {
        trace("ApplyProperties");
        unsafe { self.real.cast::<IFileSaveDialog>()?.ApplyProperties(psi.ok()?, store.ok()?, hwnd, sink.as_ref()) }
    }
}

/// Text Windows gave us to free.
fn take_string(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// What Windows' dialog tells the app's event sink, passed on with the dialog the app holds (this wrapper) in place of Windows' own
/// object. An app that keeps its state per dialog (or compares the dialog it is told about with its own) does not recognise Windows'
/// object. The custom controls' events (`IFileDialogControlEvents`) go the same way when the app's sink takes them.
///
/// `me` and `me_custom` are not counted references: the wrapper owns Windows' dialog, which owns this relay, so the wrapper outlives
/// every call made here (a counted one would keep the three alive for ever).
#[implement(IFileDialogEvents, IFileDialogControlEvents)]
struct Relay {
    app: IFileDialogEvents,
    me: *mut c_void,
    me_custom: *mut c_void,
    muted: Rc<Cell<bool>>,
}

/// An HRESULT as the `Result` of an implemented method, keeping a success code other than S_OK (an OnFileOk's S_FALSE refuses the
/// file).
fn pass(hr: HRESULT) -> Result<()> {
    if hr == S_OK { Ok(()) } else { Err(windows::core::Error::from_hresult(hr)) }
}

impl Relay {
    /// The sink's own table, or `None` while it is not to hear Windows' dialog.
    fn on(&self) -> Option<&IFileDialogEvents> {
        (!self.muted.get()).then_some(&self.app)
    }

    fn controls(&self) -> Result<IFileDialogControlEvents> {
        self.on().and_then(|a| a.cast().ok()).ok_or_else(|| E_NOTIMPL.into())
    }
}

impl IFileDialogEvents_Impl for Relay_Impl {
    fn OnFileOk(&self, _: Ref<IFileDialog>) -> Result<()> {
        let Some(app) = self.on() else { return Ok(()) };
        pass(unsafe { (Interface::vtable(app).OnFileOk)(Interface::as_raw(app), self.me) })
    }
    fn OnFolderChanging(&self, _: Ref<IFileDialog>, folder: Ref<IShellItem>) -> Result<()> {
        let Some(app) = self.on() else { return Ok(()) };
        let f = folder.as_ref().map_or(std::ptr::null_mut(), Interface::as_raw);
        pass(unsafe { (Interface::vtable(app).OnFolderChanging)(Interface::as_raw(app), self.me, f) })
    }
    fn OnFolderChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        let Some(app) = self.on() else { return Ok(()) };
        pass(unsafe { (Interface::vtable(app).OnFolderChange)(Interface::as_raw(app), self.me) })
    }
    fn OnSelectionChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        let Some(app) = self.on() else { return Ok(()) };
        pass(unsafe { (Interface::vtable(app).OnSelectionChange)(Interface::as_raw(app), self.me) })
    }
    fn OnShareViolation(&self, _: Ref<IFileDialog>, item: Ref<IShellItem>) -> Result<FDE_SHAREVIOLATION_RESPONSE> {
        let mut r = FDE_SHAREVIOLATION_RESPONSE::default();
        let Some(app) = self.on() else { return Ok(r) };
        let i = item.as_ref().map_or(std::ptr::null_mut(), Interface::as_raw);
        pass(unsafe { (Interface::vtable(app).OnShareViolation)(Interface::as_raw(app), self.me, i, &mut r) }).map(|_| r)
    }
    fn OnTypeChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        let Some(app) = self.on() else { return Ok(()) };
        pass(unsafe { (Interface::vtable(app).OnTypeChange)(Interface::as_raw(app), self.me) })
    }
    fn OnOverwrite(&self, _: Ref<IFileDialog>, item: Ref<IShellItem>) -> Result<FDE_OVERWRITE_RESPONSE> {
        let mut r = FDE_OVERWRITE_RESPONSE::default();
        let Some(app) = self.on() else { return Ok(r) };
        let i = item.as_ref().map_or(std::ptr::null_mut(), Interface::as_raw);
        pass(unsafe { (Interface::vtable(app).OnOverwrite)(Interface::as_raw(app), self.me, i, &mut r) }).map(|_| r)
    }
}

impl IFileDialogControlEvents_Impl for Relay_Impl {
    fn OnItemSelected(&self, _: Ref<IFileDialogCustomize>, id: u32, item: u32) -> Result<()> {
        let c = self.controls()?;
        pass(unsafe { (Interface::vtable(&c).OnItemSelected)(Interface::as_raw(&c), self.me_custom, id, item) })
    }
    fn OnButtonClicked(&self, _: Ref<IFileDialogCustomize>, id: u32) -> Result<()> {
        let c = self.controls()?;
        pass(unsafe { (Interface::vtable(&c).OnButtonClicked)(Interface::as_raw(&c), self.me_custom, id) })
    }
    fn OnCheckButtonToggled(&self, _: Ref<IFileDialogCustomize>, id: u32, checked: BOOL) -> Result<()> {
        let c = self.controls()?;
        pass(unsafe { (Interface::vtable(&c).OnCheckButtonToggled)(Interface::as_raw(&c), self.me_custom, id, checked) })
    }
    fn OnControlActivating(&self, _: Ref<IFileDialogCustomize>, id: u32) -> Result<()> {
        let c = self.controls()?;
        pass(unsafe { (Interface::vtable(&c).OnControlActivating)(Interface::as_raw(&c), self.me_custom, id) })
    }
}

// The app's own controls (IFileDialogCustomize) are kept twice: in the real dialog, so that it can take over at any moment, and in the
// model WRFE's window is drawn from and the app's questions are answered from. A call goes to the real dialog first and is taken over
// when that agreed.
impl Dialog_Impl {
    fn custom(&self) -> Result<IFileDialogCustomize> {
        self.real.cast()
    }

    /// Adds a control to the model after the real dialog took it.
    fn added(&self, id: u32, kind: Kind, label: &str, how: impl FnOnce(&mut crate::proto::Control)) -> Result<()> {
        self.touch(|m| {
            m.controls.add(id, kind, label);
            m.controls.change(id, how);
        });
        Ok(())
    }

    /// A value from the model, when it is the one to ask.
    fn read<T>(&self, get: impl FnOnce(&Controls) -> Option<T>) -> Option<T> {
        if !self.ours() {
            return None;
        }
        get(&self.st.borrow().model.controls)
    }
}

impl IFileDialogCustomize_Impl for Dialog_Impl {
    fn EnableOpenDropDown(&self, id: u32) -> Result<()> {
        trace("EnableOpenDropDown");
        unsafe { self.custom()?.EnableOpenDropDown(id)? };
        self.added(id, Kind::OpenDrop, "", |_| {})
    }
    fn AddMenu(&self, id: u32, label: &PCWSTR) -> Result<()> {
        trace("AddMenu");
        unsafe { self.custom()?.AddMenu(id, *label)? };
        self.added(id, Kind::Menu, &wstr(label), |_| {})
    }
    fn AddPushButton(&self, id: u32, label: &PCWSTR) -> Result<()> {
        trace("AddPushButton");
        unsafe { self.custom()?.AddPushButton(id, *label)? };
        self.added(id, Kind::Button, &wstr(label), |_| {})
    }
    fn AddComboBox(&self, id: u32) -> Result<()> {
        trace("AddComboBox");
        unsafe { self.custom()?.AddComboBox(id)? };
        self.added(id, Kind::Combo, "", |_| {})
    }
    fn AddRadioButtonList(&self, id: u32) -> Result<()> {
        trace("AddRadioButtonList");
        unsafe { self.custom()?.AddRadioButtonList(id)? };
        self.added(id, Kind::Radio, "", |_| {})
    }
    fn AddCheckButton(&self, id: u32, label: &PCWSTR, checked: BOOL) -> Result<()> {
        trace("AddCheckButton");
        unsafe { self.custom()?.AddCheckButton(id, *label, checked.as_bool())? };
        self.added(id, Kind::Check, &wstr(label), |c| c.on = checked.as_bool())
    }
    fn AddEditBox(&self, id: u32, text: &PCWSTR) -> Result<()> {
        trace("AddEditBox");
        unsafe { self.custom()?.AddEditBox(id, *text)? };
        self.added(id, Kind::Edit, "", |c| c.text = wstr(text))
    }
    fn AddSeparator(&self, id: u32) -> Result<()> {
        trace("AddSeparator");
        unsafe { self.custom()?.AddSeparator(id)? };
        self.added(id, Kind::Separator, "", |_| {})
    }
    fn AddText(&self, id: u32, text: &PCWSTR) -> Result<()> {
        trace("AddText");
        unsafe { self.custom()?.AddText(id, *text)? };
        self.added(id, Kind::Text, &wstr(text), |_| {})
    }
    fn SetControlLabel(&self, id: u32, label: &PCWSTR) -> Result<()> {
        trace("SetControlLabel");
        unsafe { self.custom()?.SetControlLabel(id, *label)? };
        self.touch(|m| m.controls.change(id, |c| c.label = wstr(label)));
        Ok(())
    }
    fn GetControlState(&self, id: u32) -> Result<CDCONTROLSTATEF> {
        trace("GetControlState");
        match self.read(|c| c.state(id)) {
            Some(s) => Ok(CDCONTROLSTATEF(s as i32)),
            None => unsafe { self.custom()?.GetControlState(id) },
        }
    }
    fn SetControlState(&self, id: u32, state: CDCONTROLSTATEF) -> Result<()> {
        trace("SetControlState");
        unsafe { self.custom()?.SetControlState(id, state)? };
        self.touch(|m| m.controls.set_state(id, state.0 as u32));
        Ok(())
    }
    fn GetEditBoxText(&self, id: u32) -> Result<*mut u16> {
        trace("GetEditBoxText");
        match self.read(|c| c.get(id).filter(|c| c.kind == Kind::Edit).map(|c| c.text.clone())) {
            Some(t) => Ok(co_string(&t)?.0),
            None => unsafe { self.custom()?.GetEditBoxText(id) },
        }
    }
    fn SetEditBoxText(&self, id: u32, text: &PCWSTR) -> Result<()> {
        trace("SetEditBoxText");
        unsafe { self.custom()?.SetEditBoxText(id, *text)? };
        self.touch(|m| m.controls.set_value(id, |c| c.text = wstr(text)));
        Ok(())
    }
    fn GetCheckButtonState(&self, id: u32) -> Result<BOOL> {
        trace("GetCheckButtonState");
        match self.read(|c| c.get(id).filter(|c| c.kind == Kind::Check).map(|c| c.on)) {
            Some(on) => Ok(on.into()),
            None => unsafe { self.custom()?.GetCheckButtonState(id) },
        }
    }
    fn SetCheckButtonState(&self, id: u32, checked: BOOL) -> Result<()> {
        trace("SetCheckButtonState");
        unsafe { self.custom()?.SetCheckButtonState(id, checked.as_bool())? };
        self.touch(|m| m.controls.set_value(id, |c| c.on = checked.as_bool()));
        Ok(())
    }
    fn AddControlItem(&self, id: u32, item: u32, label: &PCWSTR) -> Result<()> {
        trace("AddControlItem");
        unsafe { self.custom()?.AddControlItem(id, item, *label)? };
        self.touch(|m| m.controls.add_item(id, item, &wstr(label)));
        Ok(())
    }
    fn RemoveControlItem(&self, id: u32, item: u32) -> Result<()> {
        trace("RemoveControlItem");
        unsafe { self.custom()?.RemoveControlItem(id, item)? };
        self.touch(|m| m.controls.remove_item(id, item));
        Ok(())
    }
    fn RemoveAllControlItems(&self, id: u32) -> Result<()> {
        trace("RemoveAllControlItems");
        let real = unsafe { self.custom()?.RemoveAllControlItems(id) };
        // (Windows has never carried this one out for every kind of control: it answers "not implemented". Then the app takes the items
        // away one by one, and so must see them still there.)
        real?;
        self.touch(|m| m.controls.remove_all_items(id));
        Ok(())
    }
    fn GetControlItemState(&self, id: u32, item: u32) -> Result<CDCONTROLSTATEF> {
        trace("GetControlItemState");
        match self.read(|c| c.item_state(id, item)) {
            Some(s) => Ok(CDCONTROLSTATEF(s as i32)),
            None => unsafe { self.custom()?.GetControlItemState(id, item) },
        }
    }
    fn SetControlItemState(&self, id: u32, item: u32, state: CDCONTROLSTATEF) -> Result<()> {
        trace("SetControlItemState");
        unsafe { self.custom()?.SetControlItemState(id, item, state)? };
        self.touch(|m| m.controls.set_item_state(id, item, state.0 as u32));
        Ok(())
    }
    fn GetSelectedControlItem(&self, id: u32) -> Result<u32> {
        trace("GetSelectedControlItem");
        match self.read(|c| c.get(id).map(|c| c.chosen)) {
            Some(Some(item)) => Ok(item),
            // (nothing chosen: the button's arrow stands for its first item, and Windows answers an error for the others)
            Some(None) => {
                self.read(|c| c.get(id).filter(|c| c.kind == Kind::OpenDrop).and_then(|c| c.items.first()).map(|i| i.id)).ok_or_else(|| E_FAIL.into())
            }
            None => unsafe { self.custom()?.GetSelectedControlItem(id) },
        }
    }
    fn SetSelectedControlItem(&self, id: u32, item: u32) -> Result<()> {
        trace("SetSelectedControlItem");
        if self.read(|c| c.get(id).map(|c| c.items.iter().any(|i| i.id == item))) == Some(false) {
            return Err(E_INVALIDARG.into());
        }
        unsafe { self.custom()?.SetSelectedControlItem(id, item)? };
        self.touch(|m| m.controls.set_value(id, |c| c.chosen = Some(item)));
        Ok(())
    }
    fn StartVisualGroup(&self, id: u32, label: &PCWSTR) -> Result<()> {
        trace("StartVisualGroup");
        unsafe { self.custom()?.StartVisualGroup(id, *label)? };
        self.added(id, Kind::Group, &wstr(label), |_| {})
    }
    fn EndVisualGroup(&self) -> Result<()> {
        trace("EndVisualGroup");
        unsafe { self.custom()?.EndVisualGroup()? };
        self.touch(|m| m.controls.end_group());
        Ok(())
    }
    fn MakeProminent(&self, id: u32) -> Result<()> {
        trace("MakeProminent");
        unsafe { self.custom()?.MakeProminent(id)? };
        self.touch(|m| m.controls.make_prominent(id));
        Ok(())
    }
    fn SetControlItemText(&self, id: u32, item: u32, label: &PCWSTR) -> Result<()> {
        trace("SetControlItemText");
        unsafe { self.custom()?.SetControlItemText(id, item, *label)? };
        self.touch(|m| {
            if let Some(i) = m.controls.item_mut(id, item) {
                i.label = wstr(label);
            }
        });
        Ok(())
    }
}

// Apps that get Windows' own dialog object, untouched (not wrapped), whatever they do with it.
// * PickerHost.exe shows the dialog for packaged apps' FileSavePicker / FileOpenPicker (Snipping Tool's Save as). It drives
//   Windows' dialog through a private interface ({9EA5491C-89C8-4BEF-93D3-7F665FB82A33}) we can't pass on, and fails the pick
//   without it.
// * SLDWORKS.exe: SolidWorks' "Save as PDF" failed with the wrapper in between, although Windows' dialog itself was shown (it adds
//   its own controls) (issue 163: "Corrupts the ability of my CAD software from being able to save a drawing as a pdf").
// * WindowsTerminal.exe: Terminal crashed a few seconds after its icon picker opened WRFE's window (issue 1162: Windows 11
//   24H2 26100.9711, Terminal 1.25; "Application Error" in Windows.UI.Xaml.dll, exception 0xC000027B, a stowed exception of
//   XAML's, while our window was up and the app's thread waited in Show). The same calls made by a plain program here pick and
//   return normally, so it is something of Terminal's XAML while its UI thread pumps inside our Show. Until that is found, Terminal
//   keeps Windows' dialog.
// * dia.exe: Dia from the Store showed no dialog at all on an upload button while the wrapper was in between (issue 2979). Edge
//   on the same PC opened WRFE fine. The reporter put dia.exe on the Windows dialog list by hand and uploads worked again.
//   Until the wrapper works inside Dia it keeps the Windows dialog.
// * reaper.exe: REAPER closed with no crash log on Ctrl+S in a new project while the dialog was on (1.3.0-beta.1, Windows 11 24H2
//   26100.9711, Discord "Reaper crash when this setting is on", 2026-12-16), and saved normally with the dialog off. REAPER is not
//   here to find where it fails, so until then it keeps the Windows dialog.
// * firefox.exe: with the wrapper in between, Firefox's file picker fails before it asks: the upload button and Save Image As
//   show Firefox's own "The Windows file dialog could not be opened" bar and the WRFE picker never appears (issues 2724
//   and 2809, WRFE 1.2.2; dragging the file from WRFE works). Firefox picked fine on a PC here, and no dialog.log
//   from a failing one has said which step stops yet. Until it does, Firefox keeps the Windows dialog.
// (the list is proto::BUILT_IN_WINDOWS_APPS: Settings shows it and can switch one off, issue 3325)

/// Modules other programs put into every app that hook Windows' dialog object: where one is loaded, the app gets Windows' own
/// class straight from comdlg32.dll (not even our factory), so the object it hooks is the one it expects.
/// * SecurityEv_x64.dll / SecurityEv.dll: Sangfor's DLP agent (EAIO). Word crashed in it on start whenever our dialog was
///   registered, and started normally without (issue 625).
const HOOKED_BY: [PCWSTR; 2] = [w!("SecurityEv_x64.dll"), w!("SecurityEv.dll")];

/// Windows' own shell processes: they get Windows' class straight from comdlg32.dll, so none of our code runs in them. With the
/// dialog registered, explorer.exe and sihost.exe crashed again and again on one PC from 1.0.7 on, which took down the Start menu, the
/// taskbar and packaged apps; with only the dialog turned off they ran normally (issue 977). The shell has no Open / Save dialog a
/// user would want WRFE in, so it is never wrapped there.
const SHELL: [&str; 12] = [
    "explorer.exe",
    "sihost.exe",
    "ShellExperienceHost.exe",
    "StartMenuExperienceHost.exe",
    "ShellHost.exe",
    "SearchHost.exe",
    "SearchApp.exe",
    "TextInputHost.exe",
    "ApplicationFrameHost.exe",
    "RuntimeBroker.exe",
    "LockApp.exe",
    "taskhostw.exe",
];

fn is_shell(exe: &str) -> bool {
    SHELL.iter().any(|s| exe.eq_ignore_ascii_case(s))
}

/// The first of [`HOOKED_BY`] loaded in this process.
fn hooked_by() -> Option<String> {
    HOOKED_BY.iter().find(|m| unsafe { GetModuleHandleW(**m) }.is_ok()).map(|m| wstr(m))
}

/// Whether WRFE is off by now: stopped everywhere, or no longer registered for this kind of program. A program that was open at that
/// moment has this DLL loaded and goes on asking it, so the DLL looks each time.
fn switched_off(save: bool) -> bool {
    if safety::data_dir().is_some_and(|d| safety::switched_off(&d)) {
        return true;
    }
    !cfg!(test) && !still_registered(if save { &FileSaveDialog } else { &FileOpenDialog })
}

/// Whether Windows still names a DLL of ours for the class. (The merged view of the registry, as COM itself reads it; a 32-bit program
/// sees its own part there.)
fn still_registered(class: &GUID) -> bool {
    use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
    let key = windows::core::HSTRING::from(format!(r"CLSID\{{{class:?}}}\InprocServer32"));
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let read = unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &key, None, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut c_void), Some(&mut len)) };
    if read.is_err() {
        return false;
    }
    let text = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1).min(buf.len())]).to_lowercase();
    text.trim().rsplit(['\\', '/']).next().is_some_and(|name| name.starts_with("wrfe_dialog"))
}

#[implement(IClassFactory)]
struct Factory {
    save: bool,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if object.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *object = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        // some apps need Windows' own dialog object (see BUILT_IN_WINDOWS_APPS), and the user may have chosen it for others
        let exe = exe_name();
        let listed = || {
            let text = crate::proto::windows_apps_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
            crate::proto::keeps_windows_dialog(&text, &exe)
        };
        let why = if crate::says_yes(std::env::var("WRFE_WINDOWS_DIALOG").ok().as_deref()) {
            Some("WRFE_WINDOWS_DIALOG")
        } else if switched_off(self.save) {
            Some("WRFE is switched off")
        } else {
            listed().then_some("built in or listed by the user")
        };
        if let Some(why) = why {
            crate::log(&format!("create: {why}, Windows' dialog"));
            let real = real_dialog(if self.save { &FileSaveDialog } else { &FileOpenDialog })?;
            return unsafe { real.query(iid, object).ok() };
        }
        let unk = make(self.save)?;
        unsafe { unk.query(iid, object).ok() }
    }
    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

/// COM entry point: our two classes.
///
/// # Safety
/// Called by COM with valid pointers.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if clsid.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    let save = match unsafe { *clsid } {
        c if c == FileOpenDialog => false,
        c if c == FileSaveDialog => true,
        _ => return CLASS_E_CLASSNOTAVAILABLE,
    };
    let hooked = hooked_by();
    if let Some(m) = &hooked {
        crate::log(&format!("create: {m} is loaded, Windows' dialog class"));
    }
    if hooked.is_some() || is_shell(&exe_name()) {
        return match comdlg32_class_object() {
            Ok(f) => unsafe { f(clsid, iid, out) },
            Err(e) => e.code(),
        };
    }
    let f: IClassFactory = Factory { save }.into();
    unsafe { f.query(iid, out) }
}

/// Kept loaded: the app may still hold objects, and loading is cheap.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests;
