//! Real windows, and who put them up.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, E_ABORT, ERROR_CANCELLED, HWND, LPARAM, S_FALSE};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowThreadProcessId, IsWindowVisible};
use windows::core::{BOOL, Error, HSTRING, Interface, PWSTR, Ref, Result, implement, w};

use crate::check::{com, item, path_of, text};
use crate::report::{By, Shown};

/// The program a window belongs to, without its folder.
fn program_of(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if ok { String::from_utf16_lossy(&buf[..len as usize]).rsplit('\\').next().unwrap_or("").to_string() } else { String::new() }
    }
}

struct Look {
    owner: isize,
    found: By,
}

unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
    unsafe {
        let look = &mut *(data.0 as *mut Look);
        if !IsWindowVisible(h).as_bool() {
            return true.into();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            let mut class = [0u16; 64];
            let n = GetClassNameW(h, &mut class).max(0) as usize;
            if String::from_utf16_lossy(&class[..n]) == "#32770" {
                look.found = By::Windows;
                return false.into();
            }
        } else if look.owner != 0 && GetWindow(h, GW_OWNER).is_ok_and(|o| o.0 as isize == look.owner) && program_of(pid).eq_ignore_ascii_case("WRFE.exe") {
            look.found = By::Wrfe;
            return false.into();
        }
        true.into()
    }
}

/// Looks, while a window is asked for, whose window comes up.
struct Watch {
    stop: Arc<AtomicBool>,
    found: Arc<AtomicU8>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Watch {
    fn start(owner: isize) -> Watch {
        let (stop, found) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU8::new(0)));
        let (s, f) = (stop.clone(), found.clone());
        let thread = std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                let mut look = Look { owner, found: By::Nobody };
                let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut look as *mut Look as isize)) };
                match look.found {
                    By::Wrfe => f.store(1, Ordering::Relaxed),
                    By::Windows => f.store(2, Ordering::Relaxed),
                    By::Nobody => {}
                }
                std::thread::sleep(Duration::from_millis(40));
            }
        });
        Watch { stop, found, thread: Some(thread) }
    }

    fn end(mut self) -> By {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        match self.found.load(Ordering::Relaxed) {
            1 => By::Wrfe,
            2 => By::Windows,
            _ => By::Nobody,
        }
    }
}

fn paths(items: Result<IShellItemArray>) -> Vec<String> {
    let Ok(a) = items else { return Vec::new() };
    unsafe { (0..a.GetCount().unwrap_or(0)).filter_map(|i| a.GetItemAt(i).ok()).map(|i| path_of(&i)).collect() }
}

/// A program that is hard to please, for trying out what only few programs do: it refuses names that begin with "bad" and a folder
/// named "Music", renames the file when the type changes, and closes the window itself when its button is pressed.
#[implement(IFileDialogEvents, IFileDialogControlEvents)]
struct Picky(Rc<RefCell<String>>);

impl Picky_Impl {
    fn note(&self, what: &str) {
        let mut s = self.0.borrow_mut();
        if !s.is_empty() {
            s.push_str(", ");
        }
        s.push_str(what);
    }
}

impl IFileDialogEvents_Impl for Picky_Impl {
    fn OnFileOk(&self, d: Ref<IFileDialog>) -> Result<()> {
        let path = unsafe { path_of(&d.ok()?.GetResult()?) };
        let name = path.rsplit('\\').next().unwrap_or("").to_lowercase();
        if name.starts_with("bad") {
            self.note("refused");
            unsafe { d.ok()?.SetFileName(w!("better.txt"))? };
            return Err(Error::from_hresult(S_FALSE));
        }
        self.note("ok");
        Ok(())
    }
    fn OnFolderChanging(&self, _: Ref<IFileDialog>, folder: Ref<IShellItem>) -> Result<()> {
        if path_of(folder.ok()?).ends_with("\\Music") {
            self.note("not there");
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn OnFolderChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        Ok(())
    }
    fn OnSelectionChange(&self, _: Ref<IFileDialog>) -> Result<()> {
        Ok(())
    }
    fn OnShareViolation(&self, _: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<FDE_SHAREVIOLATION_RESPONSE> {
        Ok(FDESVR_DEFAULT)
    }
    fn OnTypeChange(&self, d: Ref<IFileDialog>) -> Result<()> {
        let d = d.ok()?;
        unsafe {
            if d.GetFileTypeIndex()? == 3 {
                d.SetFileName(w!("picture by the program.png"))?;
                d.SetOkButtonLabel(w!("Save &picture"))?;
            }
        }
        Ok(())
    }
    fn OnOverwrite(&self, _: Ref<IFileDialog>, _: Ref<IShellItem>) -> Result<FDE_OVERWRITE_RESPONSE> {
        self.note("asked about overwriting");
        Ok(FDEOR_DEFAULT)
    }
}

impl IFileDialogControlEvents_Impl for Picky_Impl {
    fn OnItemSelected(&self, _: Ref<IFileDialogCustomize>, id: u32, item: u32) -> Result<()> {
        self.note(&format!("item {id}/{item}"));
        Ok(())
    }
    fn OnButtonClicked(&self, c: Ref<IFileDialogCustomize>, _: u32) -> Result<()> {
        self.note("closed by the program");
        unsafe { c.ok()?.cast::<IFileDialog>()?.Close(E_ABORT) }
    }
    fn OnCheckButtonToggled(&self, c: Ref<IFileDialogCustomize>, _: u32, on: BOOL) -> Result<()> {
        // (one control rules another)
        unsafe { c.ok()?.SetControlState(24, if on.as_bool() { CDCS_ENABLEDVISIBLE } else { CDCS_VISIBLE }) }
    }
    fn OnControlActivating(&self, _: Ref<IFileDialogCustomize>, _: u32) -> Result<()> {
        Ok(())
    }
}

/// Everything few programs use, in one window.
fn make_picky(d: &IFileDialog, heard: &Rc<RefCell<String>>) -> Result<()> {
    unsafe {
        let c: IFileDialogCustomize = d.cast()?;
        c.EnableOpenDropDown(20)?;
        c.AddControlItem(20, 0, w!("&Save"))?;
        c.AddControlItem(20, 1, w!("Save and close"))?;
        c.AddControlItem(20, 2, w!("Save a copy"))?;
        c.AddPushButton(21, w!("&Close from the program"))?;
        c.StartVisualGroup(22, w!("Quality:"))?;
        c.AddRadioButtonList(23)?;
        c.AddControlItem(23, 1, w!("Good"))?;
        c.AddControlItem(23, 2, w!("Best"))?;
        c.SetSelectedControlItem(23, 1)?;
        c.EndVisualGroup()?;
        c.AddMenu(24, w!("Tools"))?;
        c.AddControlItem(24, 1, w!("First tool"))?;
        c.AddControlItem(24, 2, w!("Second tool"))?;
        c.AddText(25, w!("A few words."))?;
        c.AddSeparator(26)?;
        c.AddCheckButton(27, w!("Tools on"), true)?;
        c.MakeProminent(27)?;
        d.SetFileNameLabel(w!("Name of the picture:"))?;
        let _ = d.cast::<IFileDialog2>().and_then(|d| d.SetCancelButtonLabel(w!("&Leave")));
        for place in ["C:\\windows", "C:\\"] {
            d.AddPlace(&item(place)?, FDAP_BOTTOM)?;
        }
        let sink: IFileDialogEvents = Picky(heard.clone()).into();
        d.Advise(&sink)?;
    }
    Ok(())
}

/// The window as programs of today ask for it.
pub fn new_kind(kind: &str, owner: isize) -> Shown {
    com();
    let mut out = Shown { bits: usize::BITS, ..Default::default() };
    let save = matches!(kind, "save" | "extra" | "picky");
    let extra: Mutex<String> = Mutex::default();
    let heard: Rc<RefCell<String>> = Rc::default();
    let run = || -> Result<Vec<String>> {
        unsafe {
            let class = if save { FileSaveDialog } else { FileOpenDialog };
            let d: IFileDialog = CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)?;
            let types = [
                COMDLG_FILTERSPEC { pszName: w!("All files (*.*)"), pszSpec: w!("*.*") },
                COMDLG_FILTERSPEC { pszName: w!("Text files (*.txt)"), pszSpec: w!("*.txt") },
                COMDLG_FILTERSPEC { pszName: w!("Pictures (*.png; *.jpg)"), pszSpec: w!("*.png;*.jpg;*.jpeg") },
            ];
            let bits = usize::BITS;
            let options = d.GetOptions()? | FOS_NOCHANGEDIR | FOS_DONTADDTORECENT;
            match kind {
                "folder" => {
                    d.SetOptions(options | FOS_PICKFOLDERS)?;
                    d.SetTitle(&HSTRING::from(format!("Test: pick a folder ({bits}-bit)")))?;
                }
                "many" => {
                    d.SetFileTypes(&types)?;
                    d.SetOptions(options | FOS_ALLOWMULTISELECT)?;
                    d.SetTitle(&HSTRING::from(format!("Test: pick several files ({bits}-bit)")))?;
                }
                "save" | "extra" | "picky" => {
                    // (nothing is written: the test only asks where)
                    d.SetFileTypes(&types)?;
                    d.SetFileTypeIndex(2)?;
                    d.SetDefaultExtension(w!("txt"))?;
                    d.SetOptions(options)?;
                    d.SetFileName(w!("WRFE test.txt"))?;
                    d.SetTitle(&HSTRING::from(format!("Test: save a file ({bits}-bit). Nothing is written")))?;
                }
                _ => {
                    d.SetFileTypes(&types)?;
                    d.SetOptions(options)?;
                    d.SetTitle(&HSTRING::from(format!("Test: open a file ({bits}-bit)")))?;
                }
            }
            if let Some(home) = std::env::var("USERPROFILE").ok().and_then(|h| item(&h).ok()) {
                d.SetDefaultFolder(&home)?;
            }
            if kind == "picky" {
                make_picky(&d, &heard)?;
            }
            let c = if kind == "extra" { Some(d.cast::<IFileDialogCustomize>()?) } else { None };
            if let Some(c) = &c {
                c.StartVisualGroup(10, w!("Encoding:"))?;
                c.AddComboBox(1)?;
                for (i, t) in [w!("UTF-8"), w!("UTF-16"), w!("ANSI")].into_iter().enumerate() {
                    c.AddControlItem(1, i as u32, t)?;
                }
                c.SetSelectedControlItem(1, 0)?;
                c.EndVisualGroup()?;
                c.AddCheckButton(2, w!("Add a &date to the name"), true)?;
                c.AddEditBox(3, w!("A note"))?;
                c.AddPushButton(4, w!("&Options…"))?;
            }
            d.Show(Some(HWND(owner as *mut _)))?;
            if let Some(c) = &c {
                let note = text(PWSTR(c.GetEditBoxText(3)?));
                let encoding = ["UTF-8", "UTF-16", "ANSI"].get(c.GetSelectedControlItem(1)? as usize).copied().unwrap_or("?");
                *extra.lock().unwrap() = format!("{encoding}, date: {}, note: {note}", if c.GetCheckButtonState(2)?.as_bool() { "yes" } else { "no" });
            }
            Ok(if save { vec![path_of(&d.GetResult()?)] } else { paths(d.cast::<IFileOpenDialog>()?.GetResults()) })
        }
    };
    let watch = Watch::start(owner);
    match run() {
        Ok(p) => out.paths = p,
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => out.cancelled = true,
        Err(e) => out.error = format!("0x{:08X} {}", e.code().0 as u32, e.message()),
    }
    out.by = watch.end();
    out.extra = extra.into_inner().unwrap_or_default();
    if kind == "picky" {
        out.extra = heard.take();
    }
    out
}

#[repr(C)]
struct OpenFileName {
    size: u32,
    owner: HWND,
    instance: isize,
    filter: *const u16,
    custom_filter: *mut u16,
    custom_len: u32,
    filter_index: u32,
    file: *mut u16,
    file_len: u32,
    title: *mut u16,
    title_len: u32,
    initial_dir: *const u16,
    caption: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    default_ext: *const u16,
    custom_data: isize,
    hook: usize,
    template: *const u16,
    reserved: usize,
    reserved2: u32,
    flags_ex: u32,
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(o: *mut OpenFileName) -> BOOL;
    fn GetSaveFileNameW(o: *mut OpenFileName) -> BOOL;
    fn CommDlgExtendedError() -> u32;
}

/// The window through the old functions.
pub fn old_kind(kind: &str, owner: isize) -> Shown {
    com();
    let mut out = Shown { bits: usize::BITS, ..Default::default() };
    let owner_h = HWND(owner as *mut _);
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let watch = Watch::start(owner);
    if kind == "folder" {
        let title = wide(&format!("Test: pick a folder, the old way ({}-bit)", usize::BITS));
        let mut name = [0u16; 260];
        let info = BROWSEINFOW {
            hwndOwner: owner_h,
            pszDisplayName: PWSTR(name.as_mut_ptr()),
            lpszTitle: windows::core::PCWSTR(title.as_ptr()),
            ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS,
            ..Default::default()
        };
        unsafe {
            let id = SHBrowseForFolderW(&info);
            if id.is_null() {
                out.cancelled = true;
            } else {
                let mut path = [0u16; 260];
                if SHGetPathFromIDListW(id, &mut path).as_bool() {
                    let end = path.iter().position(|c| *c == 0).unwrap_or(path.len());
                    out.paths.push(String::from_utf16_lossy(&path[..end]));
                }
                CoTaskMemFree(Some(id as *const _));
            }
        }
    } else {
        const EXPLORER: u32 = 0x0008_0000;
        const PATHMUSTEXIST: u32 = 0x800;
        const HIDEREADONLY: u32 = 0x4;
        const NOCHANGEDIR: u32 = 0x8;
        const DONTADDTORECENT: u32 = 0x0200_0000;
        let mut file = vec![0u16; 4096];
        if kind == "save" {
            for (at, c) in "WRFE test.txt".encode_utf16().enumerate() {
                file[at] = c;
            }
        }
        let filter = wide("All files\0*.*\0Text files\0*.txt\0");
        let title = wide(&format!("Test: the old way ({}-bit). Nothing is written", usize::BITS));
        let mut o = OpenFileName {
            size: std::mem::size_of::<OpenFileName>() as u32,
            owner: owner_h,
            instance: 0,
            filter: filter.as_ptr(),
            custom_filter: std::ptr::null_mut(),
            custom_len: 0,
            filter_index: 1,
            file: file.as_mut_ptr(),
            file_len: file.len() as u32,
            title: std::ptr::null_mut(),
            title_len: 0,
            initial_dir: std::ptr::null(),
            caption: title.as_ptr(),
            flags: EXPLORER | PATHMUSTEXIST | HIDEREADONLY | NOCHANGEDIR | DONTADDTORECENT,
            file_offset: 0,
            file_extension: 0,
            default_ext: std::ptr::null(),
            custom_data: 0,
            hook: 0,
            template: std::ptr::null(),
            reserved: 0,
            reserved2: 0,
            flags_ex: 0,
        };
        unsafe {
            let ok = if kind == "save" { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) };
            if ok.as_bool() {
                let end = file.iter().position(|c| *c == 0).unwrap_or(file.len());
                out.paths.push(String::from_utf16_lossy(&file[..end]));
            } else {
                match CommDlgExtendedError() {
                    0 => out.cancelled = true,
                    e => out.error = format!("0x{e:04X}"),
                }
            }
        }
    }
    out.by = watch.end();
    out
}
