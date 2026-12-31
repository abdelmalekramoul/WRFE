//! Benchmark measurements of file managers on the user's machine (Settings → Speed test).
//!
//! An app is started with a folder; its new window is found by the folder's name in the title,
//! sized to 1200 × 800, and captured with `PrintWindow` every ~30 ms. The folder counts as
//! open when the picture last changed and then stayed the same for [`QUIET`]: the time of that
//! last change is the result (the wait itself is not counted). The same method produced the
//! numbers on wrfe.com (notes/benchmarks/2026-11-06).
//!
//! Alongside: the CPU time and memory of the process that owns the window and of its child processes (`tree`). When that process
//! was already running (Explorer's shell, a Files window the user had open) the numbers are
//! marked shared: CPU is counted from the moment the window appeared, memory is the whole
//! process.
//!
//! Only windows this run opened are touched, and only with `WM_CLOSE`; other apps' processes
//! are never killed.

/// A string value from the registry.
pub(crate) fn reg_string(root: windows::Win32::System::Registry::HKEY, key: &str, value: &str) -> Option<String> {
    use windows::Win32::System::Registry::{RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW};
    let (k, v) = (crate::wide::wide(key), crate::wide::wide(value));
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    unsafe {
        RegGetValueW(
            root,
            windows::core::PCWSTR(k.as_ptr()),
            windows::core::PCWSTR(v.as_ptr()),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut len),
        )
    }
    .ok()
    .ok()?;
    let n = (len as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..n]);
    Some(s.trim_end_matches('\0').to_string())
}

