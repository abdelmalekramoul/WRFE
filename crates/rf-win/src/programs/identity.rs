//! The app a process belongs to, by the name Windows knows packaged apps by.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

// kernel32 has had these since Windows 8; the `windows` crate feature that wraps them is not enabled here, and two read-only calls
// do not justify one.
unsafe extern "system" {
    fn GetApplicationUserModelId(process: HANDLE, len: *mut u32, id: *mut u16) -> i32;
}

// ntdll's ProcessUserModelId (50), the undocumented class the taskbar groups a process's windows by (see the module). The buffer is
// `{ u32 flags; u16 length_in_bytes; WCHAR id[length / 2]; }` (US20150326690); bit 0x1000 in the flags says the string is an explicit
// AppUserModelID, not the program's path or the shortcut the process was launched from. Measured on Windows 11 10.0.26300: WPS
// Office's window process gives 0x5000 and `Kingsoft.Office.KPrometheus`; a process with no explicit id gives 0x0100 and its program.
#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(process: HANDLE, class: u32, info: *mut std::ffi::c_void, len: u32, written: *mut u32) -> i32;
}

/// The identity the taskbar groups a process's windows by: the explicit AppUserModelID the process set for itself, else the
/// AppUserModelID of the package it runs in. `None` for a program that sets neither (the caller groups it by its path, or reads the
/// shortcut's id only when the program itself uses it - see [`with_implicit_ids`]).
pub fn process_aumid(pid: u32) -> Option<String> {
    explicit_aumid(pid).or_else(|| packaged_aumid(pid))
}

/// `NtQueryInformationProcess(ProcessUserModelId = 50)`: the explicit AppUserModelID a classic program set on its process
/// (`SetCurrentProcessExplicitAppUserModelID`). `None` for a process that sets none (the class then names its program or shortcut),
/// for a process that cannot be opened, or for a Windows that does not know the class.
fn explicit_aumid(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u8; 1024];
        let mut written = 0u32;
        let status = NtQueryInformationProcess(h, 50, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut written);
        let _ = CloseHandle(h);
        // NTSTATUS >= 0 is success; a Windows without the class answers STATUS_INVALID_INFO_CLASS.
        if status < 0 {
            return None;
        }
        explicit_aumid_from_info(&buf, written)
    }
}

/// The explicit id in a `ProcessUserModelId` buffer, when the flags say it holds one. Pure, so the layout is tested without a process.
fn explicit_aumid_from_info(buf: &[u8], written: u32) -> Option<String> {
    let written = written as usize;
    if written < 6 || written > buf.len() {
        return None;
    }
    let flags = u32::from_le_bytes(buf[0..4].try_into().ok()?);
    let len = u16::from_le_bytes(buf[4..6].try_into().ok()?) as usize;
    // 0x1000: an explicit AppUserModelID (not the program's path or the launching shortcut). The length counts bytes, not characters.
    if flags & 0x1000 == 0 || len == 0 || len % 2 != 0 || 6 + len > written {
        return None;
    }
    let units: Vec<u16> = buf[6..6 + len].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    let id = String::from_utf16_lossy(&units);
    let id = id.trim_end_matches('\0');
    (!id.is_empty()).then(|| id.to_string())
}

/// The AppUserModelID of the package a process runs in (`None` for a program that is not packaged, or that cannot be asked).
fn packaged_aumid(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut len = 512u32;
        let mut buf = vec![0u16; len as usize];
        let r = GetApplicationUserModelId(h, &mut len, buf.as_mut_ptr());
        let _ = CloseHandle(h);
        // 0 is success; `len` counts the terminating NUL
        (r == 0 && len > 1).then(|| String::from_utf16_lossy(&buf[..(len - 1) as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `ProcessUserModelId` buffer as the class writes it: flags, length in bytes, the UTF-16 id.
    fn info(flags: u32, id: &str) -> Vec<u8> {
        let units: Vec<u16> = id.encode_utf16().collect();
        let len = (units.len() * 2) as u16;
        let mut buf = Vec::with_capacity(6 + len as usize);
        buf.extend_from_slice(&flags.to_le_bytes());
        buf.extend_from_slice(&len.to_le_bytes());
        for u in units {
            buf.extend_from_slice(&u.to_le_bytes());
        }
        buf
    }

    #[test]
    fn an_explicit_process_id_is_read_and_a_path_or_shortcut_is_not() {
        // The bytes measured on Windows 11 10.0.26300 for WPS Office's window process (pid 12684 of that run) and WRFE's own.
        let wps = info(0x5000, "Kingsoft.Office.KPrometheus");
        assert_eq!(explicit_aumid_from_info(&wps, wps.len() as u32).as_deref(), Some("Kingsoft.Office.KPrometheus"));
        let ours = info(0x5080, "velopack.WRFE");
        assert_eq!(explicit_aumid_from_info(&ours, ours.len() as u32).as_deref(), Some("velopack.WRFE"));
        // no explicit id: the class names the program (WPS helper) or the shortcut the process came from (WeChat)
        for (flags, path) in [
            (0x0100, r"C:\Program Files\Kingsoft\WPS Office\12.1.0.29670\office6\wps.exe"),
            (0x0801, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\微信\微信.lnk"),
        ] {
            let buf = info(flags, path);
            assert_eq!(explicit_aumid_from_info(&buf, buf.len() as u32), None, "{flags:#x} {path}");
        }
        // an explicit id cut short, an odd length and no id at all are refused, not half-read
        let full = info(0x5000, "Kingsoft.Office.KPrometheus");
        assert_eq!(explicit_aumid_from_info(&full, full.len() as u32 - 2), None);
        let mut odd = info(0x5000, "x");
        odd[4] = 1;
        assert_eq!(explicit_aumid_from_info(&odd, odd.len() as u32), None);
        let mut empty = info(0x5000, "");
        empty[4] = 0;
        assert_eq!(explicit_aumid_from_info(&empty, empty.len() as u32), None);
    }

    #[test]
    fn the_real_process_of_a_plain_program_has_no_explicit_or_package_id() {
        // this test's own process is not packaged and sets no explicit id
        assert_eq!(process_aumid(std::process::id()), None);
        assert_eq!(process_aumid(0), None);
    }

}
