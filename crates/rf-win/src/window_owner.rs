//! Which program a window belongs to.

use std::path::PathBuf;



/// What is known of the process that owns a window. Program names only: this goes into a report that is read out loud.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    pub class: String,
    /// The file name of the image (`explorer.exe`); empty when it could not be read.
    pub program: String,
    /// The full path of the image, when it could be read.
    pub path: Option<String>,
    pub pid: u32,
    /// The window belongs to this very process.
    pub own_process: bool,
}



/// The class and the owning process of a window. Read-only.
pub fn owner_of(hwnd: isize) -> Owner {
    use windows::Win32::Foundation::{CloseHandle, HWND};
    use windows::Win32::System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowThreadProcessId};
    use windows::core::PWSTR;
    let h = HWND(hwnd as *mut _);
    let mut class = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut class) };
    let class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let mut path: Option<String> = None;
    if pid != 0
        && let Ok(p) = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
    {
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        if unsafe { QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut len) }.is_ok() {
            path = Some(String::from_utf16_lossy(&buf[..len as usize]));
        }
        let _ = unsafe { CloseHandle(p) };
    }
    let program = path.as_deref().and_then(|p| PathBuf::from(p).file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
    Owner { class, program, path, pid, own_process: pid != 0 && pid == unsafe { GetCurrentProcessId() } }
}


