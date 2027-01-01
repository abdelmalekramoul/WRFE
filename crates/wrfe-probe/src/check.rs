//! The check without a window.

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;
use std::time::Instant;

use windows::Win32::Foundation::{HMODULE, HWND, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IClassFactory, IServiceProvider,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW, GetProcAddress, LoadLibraryW,
};
use windows::Win32::System::Ole::{IObjectWithSite, IOleWindow};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PSCreateMemoryPropertyStore};
use windows::Win32::UI::Shell::*;
use windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement, s, w};

use crate::report::{Check, Step};

pub fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
}

pub fn item(path: &str) -> Result<IShellItem> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }
}

pub fn text(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

pub fn path_of(i: &IShellItem) -> String {
    unsafe { i.GetDisplayName(SIGDN_FILESYSPATH) }.map(text).unwrap_or_default()
}

/// The file whose code an object runs.
fn home_of(object: &IUnknown) -> String {
    unsafe {
        let table = *(object.as_raw() as *const *const usize);
        let mut m = HMODULE::default();
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(flags, PCWSTR(*table as *const u16), &mut m).is_err() {
            return String::new();
        }
        let mut buf = vec![0u16; 1024];
        let n = GetModuleFileNameW(Some(m), &mut buf) as usize;
        String::from_utf16_lossy(&buf[..n])
    }
}

/// Makes the two windows as any program does, and says where they came from.
pub fn loads() -> Check {
    com();
    let mut c = Check { bits: usize::BITS, ..Default::default() };
    for (class, name) in [(FileOpenDialog, "Open"), (FileSaveDialog, "Save")] {
        let (from, note) = match unsafe { CoCreateInstance::<_, IUnknown>(&class, None, CLSCTX_INPROC_SERVER) } {
            Ok(d) => (home_of(&d), String::new()),
            Err(e) => (String::new(), format!("{} (0x{:08X})", e.message().trim(), e.code().0 as u32)),
        };
        c.commands.push(Step { name: name.into(), ok: note.is_empty(), note });
        *(if class == FileOpenDialog { &mut c.open_from } else { &mut c.save_from }) = from;
    }
    c.ours = is_wrfe(&c.open_from) && is_wrfe(&c.save_from);
    c
}

/// Windows' own window object, past any registration.
fn windows_own(class: &GUID) -> Result<IFileDialog> {
    type Get = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
    unsafe {
        let lib = LoadLibraryW(w!("comdlg32.dll"))?;
        let get = GetProcAddress(lib, s!("DllGetClassObject")).ok_or_else(windows::core::Error::from_thread)?;
        let get: Get = std::mem::transmute(get);
        let mut factory = std::ptr::null_mut();
        get(class, &IClassFactory::IID, &mut factory).ok()?;
        IClassFactory::from_raw(factory).CreateInstance::<Option<&IUnknown>, IFileDialog>(None)
    }
}

fn is_wrfe(file: &str) -> bool {
    let name = file.rsplit('\\').next().unwrap_or("").to_lowercase();
    name.starts_with("wrfe_dialog") && name.ends_with(".dll")
}

/// A sink that only counts what it hears.
#[implement(IFileDialogEvents, IFileDialogControlEvents)]
struct Ears {
    heard: Rc<RefCell<Vec<String>>>,
    expected: String,
}

impl Ears_Impl {
    fn note(&self, what: &str) -> Result<()> {
        self.heard.borrow_mut().push(what.to_string());
        Ok(())
    }
}

impl IFileDialogEvents_Impl for Ears_Impl {
    fn OnFileOk(&self, d: Ref<IFileDialog>) -> Result<()> {
        // what programs read at this moment
        let d = d.ok()?;
        unsafe {
            if path_of(&d.GetResult()?).eq_ignore_ascii_case(&self.expected) {
                self.note("the file")?;
            }
            if d.cast::<IOleWindow>()?.GetWindow().is_ok() {
                self.note("the window")?;
            }
            if d.GetFolder().is_ok() && !text(d.GetFileName()?).is_empty() {
                self.note("folder and name")?;
            }
        }
        self.note("OnFileOk")
    }
    fn OnFolderChanging(&self, _: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<()> {
        self.note("OnFolderChanging")
    }
    fn OnFolderChange(&self, d: Ref<IFileDialog>) -> Result<()> {
        // the list of files, as programs ask for it
        let view: Result<IFolderView2> = d.ok()?.cast::<IServiceProvider>().and_then(|s| unsafe { s.QueryService(&IFolderView::IID) });
        if view.is_ok_and(|v| unsafe { v.GetCurrentViewMode() }.is_ok()) {
            self.note("the list")?;
        }
        self.note("OnFolderChange")
    }
    fn OnSelectionChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        self.note("OnSelectionChange")
    }
    fn OnShareViolation(&self, _: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<FDE_SHAREVIOLATION_RESPONSE> {
        Ok(FDESVR_DEFAULT)
    }
    fn OnTypeChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        self.note("OnTypeChange")
    }
    fn OnOverwrite(&self, _: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<FDE_OVERWRITE_RESPONSE> {
        Ok(FDEOR_DEFAULT)
    }
}

impl IFileDialogControlEvents_Impl for Ears_Impl {
    fn OnItemSelected(&self, _: Ref<IFileDialogCustomize>, _: u32, _: u32) -> Result<()> {
        self.note("OnItemSelected")
    }
    fn OnButtonClicked(&self, _: Ref<IFileDialogCustomize>, _: u32) -> Result<()> {
        self.note("OnButtonClicked")
    }
    fn OnCheckButtonToggled(&self, _: Ref<IFileDialogCustomize>, _: u32, _: BOOL) -> Result<()> {
        self.note("OnCheckButtonToggled")
    }
    fn OnControlActivating(&self, _: Ref<IFileDialogCustomize>, _: u32) -> Result<()> {
        Ok(())
    }
}

const TYPES: [COMDLG_FILTERSPEC; 2] =
    [COMDLG_FILTERSPEC { pszName: w!("Text files"), pszSpec: w!("*.txt") }, COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") }];

/// Every command of the file windows, one after the other on one object, each with what it answered. The order is a program's: what
/// one command makes, a later one uses.
fn every_command(d: &IFileDialog, save: bool, dir: &str) -> Vec<(String, i32)> {
    let mut out: Vec<(String, i32)> = Vec::new();
    let mut did = |name: &str, r: Result<()>| out.push((name.to_string(), r.map_or_else(|e| e.code().0, |_| S_OK.0)));
    let here = item(dir);
    unsafe {
        did("IFileDialog.SetFileTypes", d.SetFileTypes(&TYPES));
        did("IFileDialog.SetFileTypeIndex", d.SetFileTypeIndex(2));
        did("IFileDialog.GetFileTypeIndex", d.GetFileTypeIndex().map(|_| ()));
        let sink: IFileDialogEvents = Ears { heard: Rc::default(), expected: String::new() }.into();
        let cookie = d.Advise(&sink);
        did("IFileDialog.Advise", cookie.clone().map(|_| ()));
        did("IFileDialog.Unadvise", d.Unadvise(cookie.unwrap_or(0)));
        did("IFileDialog.GetOptions", d.GetOptions().map(|_| ()));
        did("IFileDialog.SetOptions", d.GetOptions().and_then(|o| d.SetOptions(o | FOS_FORCEFILESYSTEM)));
        did("IFileDialog.SetDefaultFolder", here.clone().and_then(|i| d.SetDefaultFolder(&i)));
        did("IFileDialog.SetFolder", here.clone().and_then(|i| d.SetFolder(&i)));
        did("IFileDialog.GetFolder", d.GetFolder().map(|_| ()));
        did("IFileDialog.GetCurrentSelection", d.GetCurrentSelection().map(|_| ()));
        did("IFileDialog.SetFileName", d.SetFileName(w!("name.txt")));
        did("IFileDialog.GetFileName", d.GetFileName().map(|p| drop(text(p))));
        did("IFileDialog.SetTitle", d.SetTitle(w!("Title")));
        did("IFileDialog.SetOkButtonLabel", d.SetOkButtonLabel(w!("&Take it")));
        did("IFileDialog.SetFileNameLabel", d.SetFileNameLabel(w!("Name:")));
        did("IFileDialog.GetResult", d.GetResult().map(|_| ()));
        did("IFileDialog.AddPlace", here.clone().and_then(|i| d.AddPlace(&i, FDAP_TOP)));
        did("IFileDialog.SetDefaultExtension", d.SetDefaultExtension(w!("txt")));
        did("IFileDialog.SetClientGuid", d.SetClientGuid(&GUID::from_u128(0x57524645_0001_4a5b_9c00_000000000001)));
        did("IFileDialog.ClearClientData", d.ClearClientData());
        let d2 = d.cast::<IFileDialog2>();
        did("IFileDialog2.SetCancelButtonLabel", d2.clone().and_then(|d| d.SetCancelButtonLabel(w!("No"))));
        did("IFileDialog2.SetNavigationRoot", d2.and_then(|d| here.clone().and_then(|i| d.SetNavigationRoot(&i))));
        let c = d.cast::<IFileDialogCustomize>();
        did("QueryInterface(IFileDialogCustomize)", c.clone().map(|_| ()));
        if let Ok(c) = c {
            did("IFileDialogCustomize.EnableOpenDropDown", c.EnableOpenDropDown(1));
            did("IFileDialogCustomize.AddMenu", c.AddMenu(2, w!("Menu")));
            did("IFileDialogCustomize.AddPushButton", c.AddPushButton(3, w!("Button")));
            did("IFileDialogCustomize.AddComboBox", c.AddComboBox(4));
            did("IFileDialogCustomize.AddRadioButtonList", c.AddRadioButtonList(5));
            did("IFileDialogCustomize.AddCheckButton", c.AddCheckButton(6, w!("Check"), true));
            did("IFileDialogCustomize.AddEditBox", c.AddEditBox(7, w!("Text")));
            did("IFileDialogCustomize.AddSeparator", c.AddSeparator(8));
            did("IFileDialogCustomize.AddText", c.AddText(9, w!("Words")));
            did("IFileDialogCustomize.StartVisualGroup", c.StartVisualGroup(10, w!("Group")));
            did("IFileDialogCustomize.EndVisualGroup", c.EndVisualGroup());
            did("IFileDialogCustomize.SetControlLabel", c.SetControlLabel(3, w!("Other")));
            did("IFileDialogCustomize.SetControlState", c.SetControlState(3, CDCS_ENABLEDVISIBLE));
            did("IFileDialogCustomize.GetControlState", c.GetControlState(3).map(|_| ()));
            did("IFileDialogCustomize.SetEditBoxText", c.SetEditBoxText(7, w!("New")));
            did("IFileDialogCustomize.GetEditBoxText", c.GetEditBoxText(7).map(|p| drop(text(PWSTR(p)))));
            did("IFileDialogCustomize.SetCheckButtonState", c.SetCheckButtonState(6, false));
            did("IFileDialogCustomize.GetCheckButtonState", c.GetCheckButtonState(6).map(|_| ()));
            for (id, n) in [(1u32, 1u32), (2, 2), (4, 1), (4, 2), (5, 1), (5, 2)] {
                did(&format!("IFileDialogCustomize.AddControlItem({id},{n})"), c.AddControlItem(id, n, w!("Item")));
            }
            did("IFileDialogCustomize.SetControlItemState", c.SetControlItemState(4, 2, CDCS_ENABLEDVISIBLE));
            did("IFileDialogCustomize.GetControlItemState", c.GetControlItemState(4, 2).map(|_| ()));
            did("IFileDialogCustomize.SetControlItemText", c.SetControlItemText(4, 2, w!("Second")));
            did("IFileDialogCustomize.SetSelectedControlItem", c.SetSelectedControlItem(4, 2));
            did("IFileDialogCustomize.GetSelectedControlItem", c.GetSelectedControlItem(4).map(|_| ()));
            did("IFileDialogCustomize.MakeProminent", c.MakeProminent(6));
            did("IFileDialogCustomize.RemoveControlItem", c.RemoveControlItem(5, 2));
            did("IFileDialogCustomize.RemoveAllControlItems", c.RemoveAllControlItems(5));
        }
        if save {
            let s = d.cast::<IFileSaveDialog>();
            did("QueryInterface(IFileSaveDialog)", s.clone().map(|_| ()));
            if let Ok(s) = s {
                did("IFileSaveDialog.SetSaveAsItem", here.clone().and_then(|i| s.SetSaveAsItem(&i)));
                let mut p = std::ptr::null_mut();
                let store = PSCreateMemoryPropertyStore(&IPropertyStore::IID, &mut p).map(|_| IPropertyStore::from_raw(p));
                did("IFileSaveDialog.SetProperties", store.clone().and_then(|p| s.SetProperties(&p)));
                did("IFileSaveDialog.GetProperties", s.GetProperties().map(|_| ()));
            }
        } else {
            let o = d.cast::<IFileOpenDialog>();
            did("QueryInterface(IFileOpenDialog)", o.clone().map(|_| ()));
            if let Ok(o) = o {
                did("IFileOpenDialog.GetResults", o.GetResults().map(|_| ()));
                did("IFileOpenDialog.GetSelectedItems", o.GetSelectedItems().map(|_| ()));
            }
        }
        did("QueryInterface(IModalWindow)", d.cast::<IModalWindow>().map(|_| ()));
        did("QueryInterface(IOleWindow)", d.cast::<IOleWindow>().map(|_| ()));
        did("QueryInterface(IObjectWithSite)", d.cast::<IObjectWithSite>().map(|_| ()));
        did("QueryInterface(IServiceProvider)", d.cast::<IServiceProvider>().map(|_| ()));
    }
    out
}

/// The same commands to the window programs get and to Windows' own, answer by answer.
fn commands(class: &GUID, save: bool, dir: &str) -> Vec<Step> {
    let kind = if save { "Save" } else { "Open" };
    let got: Result<IFileDialog> = unsafe { CoCreateInstance(class, None, CLSCTX_INPROC_SERVER) };
    let (Ok(got), Ok(own)) = (got, windows_own(class)) else {
        return vec![Step { name: format!("{kind}: CoCreateInstance"), ok: false, note: "no window object".into() }];
    };
    let (mine, theirs) = (every_command(&got, save, dir), every_command(&own, save, dir));
    mine.into_iter()
        .zip(theirs)
        .map(|((name, a), (_, b))| {
            // (the same kind of answer is what counts: a success where Windows has one, an error where it has one; to have one more
            // interface than an old Windows is no fault)
            let ok = (a >= 0) == (b >= 0) || a >= 0 && name.starts_with("QueryInterface");
            Step { name: format!("{kind}: {name}"), ok, note: if ok { String::new() } else { format!("0x{:08X}, Windows' own: 0x{:08X}", a as u32, b as u32) } }
        })
        .collect()
}

/// The whole way: this program, the DLL, WRFE, and back. WRFE answers at once with the file named here instead of putting a window up.
fn way(class: &GUID, save: bool, file: &str) -> Vec<Step> {
    let kind = if save { "Save" } else { "Open" };
    let heard = Rc::new(RefCell::new(Vec::new()));
    let run = || -> Result<String> {
        unsafe {
            let d: IFileDialog = CoCreateInstance(class, None, CLSCTX_INPROC_SERVER)?;
            d.SetFileTypes(&TYPES)?;
            d.SetFileName(w!("name.txt"))?;
            // (no overwrite question and no writing test: nothing on the disk is touched)
            d.SetOptions(d.GetOptions()? | FOS_NOCHANGEDIR | FOS_NOTESTFILECREATE | FOS_DONTADDTORECENT)?;
            let c: IFileDialogCustomize = d.cast()?;
            c.AddPushButton(1, w!("Button"))?;
            c.AddCheckButton(2, w!("Check"), false)?;
            c.AddComboBox(3)?;
            c.AddControlItem(3, 1, w!("One"))?;
            c.AddControlItem(3, 2, w!("Two"))?;
            c.SetSelectedControlItem(3, 1)?;
            let sink: IFileDialogEvents = Ears { heard: heard.clone(), expected: file.to_string() }.into();
            d.Advise(&sink)?;
            d.Show(None::<HWND>)?;
            if c.GetSelectedControlItem(3)? == 2 && c.GetCheckButtonState(2)?.as_bool() {
                heard.borrow_mut().push("its own controls".into());
            }
            Ok(path_of(&d.GetResult()?))
        }
    };
    let result = run();
    let heard = heard.borrow();
    let mut out = vec![Step {
        name: format!("{kind}: the answer"),
        ok: result.as_ref().is_ok_and(|p| p.eq_ignore_ascii_case(file)),
        note: match &result {
            Ok(p) if p.eq_ignore_ascii_case(file) => String::new(),
            Ok(p) => p.clone(),
            Err(e) => format!("0x{:08X} {}", e.code().0 as u32, e.message()),
        },
    }];
    for what in [
        "OnFolderChanging",
        "OnFolderChange",
        "the list",
        "OnTypeChange",
        "OnSelectionChange",
        "OnButtonClicked",
        "OnCheckButtonToggled",
        "OnItemSelected",
        "OnFileOk",
        "the file",
        "folder and name",
        "the window",
        "its own controls",
    ] {
        out.push(Step { name: format!("{kind}: {what}"), ok: heard.iter().any(|h| h == what), note: String::new() });
    }
    out
}

pub fn run() -> Check {
    com();
    let mut out = Check { bits: usize::BITS, ..Default::default() };
    for (class, save) in [(FileOpenDialog, false), (FileSaveDialog, true)] {
        let d: Result<IUnknown> = unsafe { CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER) };
        let from = d.map_or_else(|e| format!("0x{:08X}", e.code().0 as u32), |d| home_of(&d));
        *(if save { &mut out.save_from } else { &mut out.open_from }) = from;
    }
    out.ours = is_wrfe(&out.open_from) && is_wrfe(&out.save_from);
    // (a file and a folder every Windows has)
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let file = ["win.ini", "notepad.exe", "explorer.exe"].iter().map(|n| format!(r"{root}\{n}")).find(|p| std::path::Path::new(p).is_file()).unwrap_or_default();
    for (class, save) in [(FileOpenDialog, false), (FileSaveDialog, true)] {
        out.commands.extend(commands(&class, save, &root));
    }
    if out.ours {
        // SAFETY: this program has one thread
        unsafe { std::env::set_var("WRFE_DIALOG_CHECK", &file) };
        let start = Instant::now();
        for (class, save) in [(FileOpenDialog, false), (FileSaveDialog, true)] {
            out.way.extend(way(&class, save, &file));
        }
        out.way_ms = start.elapsed().as_millis() as u64;
    }
    out
}
