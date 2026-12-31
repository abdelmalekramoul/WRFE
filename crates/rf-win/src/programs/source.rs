//! Questions about other programs' windows.

use std::path::PathBuf;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

// ---------------------------------------------------------------- the facts

pub(crate) fn cloak_bits(h: HWND) -> u32 {
    let mut v: u32 = 0;
    if unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut u32 as *mut _, 4) }.is_ok() { v } else { 0 }
}

// ---------------------------------------------------------------- whose window

/// The program of a process.
pub fn exe_of(pid: u32) -> Option<PathBuf> {
    crate::tasklist::exe_of(pid)
}

/// Whether a folder opened from outside may go into the window `h`: it is on the desktop in front, so the launch does not jump to
/// another one (issue 2033). On Windows 10 with no Explorer running (WRFE as the shell) nobody answers that: the class is not
/// registered. The window is taken then. Counted as "unknown", every folder got a new window (issue 6943). Windows 11 (build 26300)
/// answers without Explorer too.
pub fn launch_may_use(h: isize) -> bool {
    may_use(ask_desktop(h))
}

/// Any other error is a window whose desktop is unknown, and that one is left alone. Pure.
fn may_use(answer: Result<bool, windows::core::HRESULT>) -> bool {
    answer.unwrap_or_else(|code| code == windows::Win32::Foundation::REGDB_E_CLASSNOTREG)
}

fn ask_desktop(h: isize) -> Result<bool, windows::core::HRESULT> {
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
    if h == 0 {
        return Ok(false);
    }
    crate::shell::ensure_com();
    let ask = || unsafe {
        let mgr: IVirtualDesktopManager = CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL)?;
        mgr.IsWindowOnCurrentVirtualDesktop(hwnd(h))
    };
    ask().map(|b| b.as_bool()).map_err(|e| e.code())
}
