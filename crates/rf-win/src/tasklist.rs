//! The windows a taskbar shows, found with the same rules as Explorer's taskbar, grouped by
//! application (first step of our own taskbar, see notes/design: görev çubuğu). Read-only:
//! nothing here changes any window.
//!
//! A window is a task when it is visible, not cloaked by DWM (other virtual desktops, suspended
//! UWP frames), top-level (not a window another program has parented into itself), and either
//! has no owner and isn't a tool window, or asks for a taskbar button with `WS_EX_APPWINDOW`.
//! Windows are grouped by their AppUserModelID, or by their program when they have none — as
//! Explorer groups them.

use std::path::PathBuf;

use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::core::PWSTR;

pub(crate) fn cloaked(h: HWND) -> bool {
    crate::programs::source::cloak_bits(h) != 0
}

pub(crate) fn exe_of(pid: u32) -> Option<PathBuf> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        r.ok()?;
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }
}

// ---------- change tracking ----------

use std::cell::RefCell;
use std::sync::mpsc::Sender;

thread_local! {
    static EVENTS: RefCell<Option<Sender<u32>>> = const { RefCell::new(None) };
}
