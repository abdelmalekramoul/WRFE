//! Whether another program runs with more rights than this one: keys and drops sent to it are thrown away by Windows then.

/// Whether the window's program runs at a higher integrity level than we do (an administrator window while we are not): Windows'
/// UIPI drops our Ctrl+V for it and tells nobody. When the answer cannot be found out the target is taken as higher: the entry then
/// stays on the clipboard and the panel says so, which is the harmless way to be wrong.
pub fn target_is_higher_integrity(hwnd: isize) -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    unsafe fn level_of_token(token: HANDLE) -> Option<u32> {
        unsafe {
            let mut need = 0u32;
            let _ = GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut need);
            if need == 0 {
                return None;
            }
            let mut buf = vec![0u8; need as usize];
            GetTokenInformation(token, TokenIntegrityLevel, Some(buf.as_mut_ptr() as *mut _), need, &mut need).ok()?;
            let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
            let sid = label.Label.Sid;
            let count = *GetSidSubAuthorityCount(sid);
            if count == 0 {
                return None;
            }
            Some(*GetSidSubAuthority(sid, u32::from(count) - 1))
        }
    }

    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(windows::Win32::Foundation::HWND(hwnd as *mut _), Some(&mut pid));
        if pid == 0 {
            return true;
        }
        let mut mine = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut mine).is_err() {
            return true;
        }
        let my_level = level_of_token(mine);
        let _ = CloseHandle(mine);
        let Ok(proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        let mut theirs = HANDLE::default();
        let their_level = if OpenProcessToken(proc, TOKEN_QUERY, &mut theirs).is_ok() {
            let l = level_of_token(theirs);
            let _ = CloseHandle(theirs);
            l
        } else {
            None
        };
        let _ = CloseHandle(proc);
        match (my_level, their_level) {
            (Some(m), Some(t)) => t > m,
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {

}
