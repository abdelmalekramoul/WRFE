//! Folders, Win+E, This PC and the Recycle Bin may open in WRFE (what is registered for that belongs to the setup program, see the crate
//! `wrfe-reg`). Then WRFE is also asked for things that are no folders, shell places such as Control Panel, and hands those back to
//! Explorer.

/// True when the argument should be handed back to Explorer (shell namespaces, non-folders).
pub fn should_forward_to_explorer(arg: &str) -> bool {
    let a = arg.trim().trim_matches('"');
    !a.is_empty() && (a.starts_with("::") || a.starts_with("shell:") || !std::path::Path::new(a).is_dir())
}

/// Opens a place of the shell (`::{CLSID}`, `shell:...`: Control Panel, Fonts, Credential Manager) in File Explorer through
/// Explorer's own "open in new window" verb, whose handler is Explorer's and never ours. True when Windows took it.
///
/// WHY (issue 2273: with WRFE as the default file manager, Control Panel and its pages opened only every other time). They
/// were handed back as `explorer.exe ::{CLSID}`; with Explorer as the shell that comes back through `Folder\shell\open`, which
/// is ours, and the loop guard then dropped it. Measured here: three opens of Control Panel through this verb, three windows, and
/// WRFE never called.
pub fn open_place_in_explorer(arg: &str) -> bool {
    use windows::Win32::UI::Shell::{SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::core::{PCWSTR, w};
    let file = crate::wide::wide(arg.trim().trim_matches('"'));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("opennewwindow"),
        lpFile: PCWSTR(file.as_ptr()),
        nShow: windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL.0,
        ..Default::default()
    };
    crate::shell::ensure_com();
    // This process is windowless and ends at once. Without the handover Explorer cannot take the foreground and Control Panel
    // opens behind the window in front (issue 4557). The value is ASFW_ANY so whichever process shows the window may come forward.
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX) };
    // SAFETY: the strings outlive the call; `info` is set up as the API asks.
    unsafe { ShellExecuteExW(&mut info) }.is_ok()
}

/// Whether `arg` names a place of the shell rather than a path (`::{CLSID}...`, `shell:...`).
pub fn is_shell_place(arg: &str) -> bool {
    let a = arg.trim().trim_matches('"');
    a.starts_with("::") || a.get(..6).is_some_and(|p| p.eq_ignore_ascii_case("shell:"))
}

/// Explorer opens folders through the same `Folder\shell\open` verb we take over, so an
/// argument we hand to it can come straight back (a server root like `\\nas`, a folder that
/// looked like a file). Forwards are remembered for a few seconds to break such a loop.
fn forward_log() -> std::path::PathBuf {
    std::env::temp_dir().join("wrfe-forward.txt")
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// True when `arg` was handed to Explorer within the last few seconds.
pub fn forwarded_recently(arg: &str) -> bool {
    forwarded_within(&forward_log(), arg, now_ms(), 5_000)
}

/// Remembers that `arg` is being handed to Explorer.
pub fn note_forward(arg: &str) {
    note_in(&forward_log(), arg, now_ms());
}

fn forwarded_within(log: &std::path::Path, arg: &str, now: u128, window_ms: u128) -> bool {
    let Ok(text) = std::fs::read_to_string(log) else { return false };
    text.lines().filter_map(|l| l.split_once('\t')).any(|(t, a)| a == arg && t.parse::<u128>().is_ok_and(|t| now.saturating_sub(t) <= window_ms))
}

fn note_in(log: &std::path::Path, arg: &str, now: u128) {
    let old = std::fs::read_to_string(log).unwrap_or_default();
    let mut lines: Vec<&str> = old.lines().filter(|l| !l.is_empty()).collect();
    let keep = lines.len().saturating_sub(7);
    lines.drain(..keep);
    let mut out: String = lines.iter().map(|l| format!("{l}\n")).collect();
    out.push_str(&format!("{now}\t{arg}\n"));
    let _ = std::fs::write(log, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_loop_guard() {
        let log = std::env::temp_dir().join(format!("rf-fwd-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&log);
        assert!(!forwarded_within(&log, r"\\nas", 1_000, 5_000));
        note_in(&log, r"\\nas", 1_000);
        assert!(forwarded_within(&log, r"\\nas", 4_000, 5_000));
        assert!(!forwarded_within(&log, r"\\nas", 9_000, 5_000)); // long ago: forward again
        assert!(!forwarded_within(&log, r"\\other", 2_000, 5_000));
        for i in 0..20 {
            note_in(&log, &format!("x{i}"), 2_000 + i);
        }
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 8); // bounded
        let _ = std::fs::remove_file(&log);
    }
}
