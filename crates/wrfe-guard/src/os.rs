//! Small questions to Windows, and small orders.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SW_SHOWNORMAL, WM_CLOSE};
use windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use crate::act::{Miss, Never};
use crate::report::{Check, Shown};

/// "31.12.2026 20:15", and the same for a file's name.
pub fn now() -> (String, String) {
    let t = unsafe { GetLocalTime() };
    (
        format!("{:04}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute),
        format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond),
    )
}

/// "Windows 11 Pro 24H2 (26100.2605)", from what Windows says of itself.
pub fn windows() -> String {
    const KEY: PCWSTR = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let text = |name: PCWSTR| -> String {
        let mut buf = [0u16; 256];
        let mut len = (buf.len() * 2) as u32;
        let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, KEY, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)) }.is_ok();
        if ok { String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]) } else { String::new() }
    };
    let (mut ubr, mut len) = (0u32, 4u32);
    let _ = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, KEY, w!("UBR"), RRF_RT_REG_DWORD, None, Some(&mut ubr as *mut u32 as *mut _), Some(&mut len)) };
    let build = text(w!("CurrentBuild"));
    // (Windows 11 still calls itself "Windows 10" there)
    let mut name = text(w!("ProductName"));
    if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        name = name.replace("Windows 10", "Windows 11");
    }
    format!("{name} {} ({build}.{ubr})", text(w!("DisplayVersion"))).replace("  ", " ")
}

/// Why this PC cannot use WRFE for file windows, if it cannot.
pub fn never() -> Option<Never> {
    use windows::Win32::System::SystemInformation::{IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_ARM64};
    use windows::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
    let (mut program, mut pc) = (IMAGE_FILE_MACHINE::default(), IMAGE_FILE_MACHINE::default());
    if unsafe { IsWow64Process2(GetCurrentProcess(), &mut program, Some(&mut pc)) }.is_ok() && pc == IMAGE_FILE_MACHINE_ARM64 {
        return Some(Never::Arm);
    }
    // (1: on. 2 is its trial time, in which it blocks nothing)
    let (mut state, mut len) = (0u32, 4u32);
    let key = w!(r"SYSTEM\CurrentControlSet\Control\CI\Policy");
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, w!("VerifiedAndReputablePolicyState"), RRF_RT_REG_DWORD, None, Some(&mut state as *mut u32 as *mut _), Some(&mut len)) };
    (read.is_ok() && state == 1).then_some(Never::SmartAppControl)
}

/// Opens a folder, a file or a program the way a double click does.
pub fn open(what: &Path, with: &str) {
    let dir = what.parent().map(HSTRING::from).unwrap_or_default();
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(what.as_os_str()), &HSTRING::from(with), &dir, SW_SHOWNORMAL);
    }
}

/// Tells the shell that what opens folders changed.
pub fn associations_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// The processes whose program is this file.
pub fn running(exe: &Path) -> Vec<u32> {
    let want = exe.to_string_lossy().to_lowercase();
    let name = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let end = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            if String::from_utf16_lossy(&e.szExeFile[..end]).to_lowercase() == name && image_of(e.th32ProcessID).is_none_or(|p| p.to_lowercase() == want) {
                out.push(e.th32ProcessID);
            }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

fn image_of(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; MAX_PATH as usize * 4];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

struct Windows {
    of: Vec<u32>,
    found: Vec<isize>,
}

unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
    unsafe {
        let w = &mut *(data.0 as *mut Windows);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if w.of.contains(&pid) && IsWindowVisible(h).as_bool() {
            w.found.push(h.0 as isize);
        }
        true.into()
    }
}

fn visible_windows(pids: &[u32]) -> Vec<isize> {
    let mut w = Windows { of: pids.to_vec(), found: Vec::new() };
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut w as *mut Windows as isize)) };
    w.found
}

/// Ends WRFE: asked politely first (it saves, and finishes what it copies). What is left without a window after that is only waiting in
/// the background and is ended. False: it still has a window open, or does something it may not be stopped in.
pub fn quit_wrfe(exe: &Path) -> bool {
    if running(exe).is_empty() {
        return true;
    }
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
    // (see rf-app's `quiet`: a pipe of its own that takes this one order)
    let pipe = format!(r"\\.\pipe\WRFE-control-{user}");
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(&pipe) {
        let _ = std::io::Write::write_all(&mut f, "\u{1}quit\n".as_bytes());
    }
    let gone = |limit: Duration| {
        let start = Instant::now();
        while start.elapsed() < limit {
            if running(exe).is_empty() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    };
    if gone(Duration::from_secs(5)) {
        return true;
    }
    let left = running(exe);
    for h in visible_windows(&left) {
        let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    if gone(Duration::from_secs(4)) {
        return true;
    }
    let left = running(exe);
    if !visible_windows(&left).is_empty() {
        return false;
    }
    for pid in left {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(h, 0);
                let _ = CloseHandle(h);
            }
        }
    }
    gone(Duration::from_secs(3))
}

/// The test program of a kind, beside this one.
fn tester(bits: u32) -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name(format!("wrfe-test{bits}.exe"))
}

fn ask(bits: u32, args: &[&str], limit: Duration) -> Result<String, String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let exe = tester(bits);
    if !exe.is_file() {
        return Err(exe.display().to_string());
    }
    let mut c = std::process::Command::new(&exe)
        .args(args.iter().map(OsStr::new))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut out = c.stdout.take().ok_or("no output")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    loop {
        match c.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() > limit => {
                let _ = c.kill();
                return Err("no answer in time".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(30)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let text = reader.join().unwrap_or_default();
    if text.trim().is_empty() { Err("it ended without an answer".into()) } else { Ok(text) }
}

/// Whether a program of that kind gets its file windows at all, whoever makes them (`act::Try`).
pub fn loads(bits: u32) -> Result<(), Miss> {
    let text = ask(bits, &["--loads"], Duration::from_secs(60)).map_err(Miss::NoAnswer)?;
    let c: Check = serde_json::from_str(&text).map_err(|e| Miss::NoAnswer(e.to_string()))?;
    match c.commands.iter().find(|s| !s.ok) {
        Some(s) => Err(Miss::Refused(s.note.clone())),
        None => Ok(()),
    }
}

/// The automatic check of one kind.
pub fn check(bits: u32) -> Result<Check, String> {
    serde_json::from_str(&ask(bits, &["--check"], Duration::from_secs(60))?).map_err(|e| e.to_string())
}

/// A real window of one kind, over the window `owner`. Ends when the user closed it.
pub fn show(bits: u32, how: &str, what: &str, owner: isize) -> Result<Shown, String> {
    let owner = owner.to_string();
    serde_json::from_str(&ask(bits, &[how, what, "--owner", &owner], Duration::from_secs(24 * 3600))?).map_err(|e| e.to_string())
}
