//! Two small questions about the shell this process runs beside. (WRFE never becomes the shell itself.)

use std::path::Path;

/// Whether Explorer is this session's shell right now: the shell's window is a visible window of an explorer.exe process.
pub fn explorer_is_shell() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId, IsWindowVisible};
    // SAFETY: plain queries; the process handle is closed here.
    unsafe {
        let hwnd = GetShellWindow();
        if hwnd.0.is_null() || !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        named && Path::new(&String::from_utf16_lossy(&buf[..len as usize])).file_name().is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"))
    }
}

/// Lets this process, and every program it starts, take Ctrl+C again. A process started in a process group of its own has Ctrl+C turned
/// off, and what it starts inherits that: `ping -t` in a cmd opened from there could not be stopped (issue 3318; PowerShell and Windows
/// Terminal turn it back on for themselves, cmd does not).
pub fn allow_ctrl_c() {
    use windows::Win32::System::Console::SetConsoleCtrlHandler;
    // SAFETY: no handler is added; this only clears the process's "ignore Ctrl+C" mark.
    unsafe {
        let _ = SetConsoleCtrlHandler(None, false);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shell_question_answers_without_failing() {
        let _ = super::explorer_is_shell();
    }
}
