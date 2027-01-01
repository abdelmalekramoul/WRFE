//! Starts a program and brings a window of it forward.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    GW_OWNER, GetClassNameW, GetLastActivePopup, GetWindow, HWND_TOP, IsIconic, IsWindow, IsWindowVisible, PostMessageW, SC_RESTORE, SW_RESTORE, SWP_ASYNCWINDOWPOS,
    SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindowAsync, WM_SYSCOMMAND,
};

use super::Launch;

/// Lets the program about to be started take the foreground.
///
/// WHY (Microsoft Store pinned to the Dock opened behind the window in front): the Dock's islands never become the active window, and
/// a packaged app is not started by this process but by the activation manager, so Windows' foreground lock applied to its window. A
/// program that hands the start to a copy of it already running has the same trouble. This process has just had the user's click, so
/// it may pass the right on, as the Start panel does before it starts an app (`let_it_come_forward`). Called right before the start:
/// the right passed on ends with the user's next click or key.
fn let_it_come_forward() {
    crate::look::win::allow_any_foreground();
}

/// Starts an app (a middle click starts another instance of one that is running: the same call). Packaged apps go through the
/// application activation manager, everything else through the shell's "open", as a double click in Explorer would.
pub fn start(launch: &Launch) -> anyhow::Result<()> {
    let_it_come_forward();
    match launch {
        Launch::Link(p) => open_with_shell(p.as_os_str(), "", None),
        Launch::Exe { path, args } => open_with_shell(path.as_os_str(), args, path.parent()),
        Launch::Packaged(id) => start_packaged(id),
    }
}

fn open_with_shell(file: &std::ffi::OsStr, args: &str, dir: Option<&std::path::Path>) -> anyhow::Result<()> {
    use windows::Win32::UI::Shell::{SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;
    crate::shell::ensure_com();
    let file = crate::wide::wide(file);
    let args = (!args.is_empty()).then(|| crate::wide::wide(args));
    let dir = dir.filter(|d| !d.as_os_str().is_empty()).map(crate::wide::wide);
    let (mon_mask, monitor) = crate::shell::launch_monitor();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // NOASYNC: the call returns when the shell is done. It runs on a thread that ends right after, and a verb the shell hands to
        // another thread (DDE, some extensions) would otherwise be lost with it.
        fMask: mon_mask | SEE_MASK_NOASYNC,
        // Null verb (the default action, as Explorer and `crate::shell` use): passing "open" on a `.lnk` makes `ShellExecuteExW`
        // enumerate and load every registered `ContextMenuHandlers` shell extension before starting the target.
        lpVerb: PCWSTR::null(),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: args.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
        lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        Anonymous: monitor,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info)? };
    Ok(())
}

fn start_packaged(aumid: &str) -> anyhow::Result<()> {
    start_packaged_with(aumid, "")
}

/// [`start`] of a packaged app with an argument string (a jump-list task such as "New window" carries one).
///
/// The activation goes through the one shared function (`crate::activate::packaged`: a thread of its own and a short wait, because
/// with no Explorer the activation manager starts the app and never returns). An error from it sends the start to the shell, as before;
/// when that fails too the error says both, so that "class not registered" from a shell that is not there is not taken for "the app
/// was moved". An activation that fails only AFTER its wait (it was reported as started) runs the same shell step from its own
/// thread, so the second step is not lost to a slow activation.
pub fn start_packaged_with(aumid: &str, args: &str) -> anyhow::Result<()> {
    let_it_come_forward();
    let first = match crate::activate::packaged_with(aumid, args, crate::activate::Late::Shell) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    // an id the manager does not know (a classic app that sets an id of its own): the shell can start it by the same name
    log::debug!("dock: activation of {aumid} failed ({first}), trying the shell");
    crate::shellfolder::open(&format!("shell:AppsFolder\\{aumid}")).map_err(|second| anyhow::anyhow!("{first}; the shell: {second}"))
}

/// How a window should be restored or minimized (issue 4818).
///
/// Classic Delphi applications (such as EZDML) route taskbar minimization and restoration through a hidden/0x0 `TApplication`
/// window (either the task window itself or the window's `GW_OWNER`). Calling `ShowWindowAsync(SW_RESTORE)` directly on
/// `TApplication` un-minimizes that 0x0 window without running Delphi's `WM_SYSCOMMAND(SC_RESTORE)` handler
/// (`Application.Restore`), leaving the main form hidden. Posting `WM_SYSCOMMAND` with `SC_RESTORE` (as Explorer's taskbar does)
/// restores both `TApplication` and its owned forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RestorePlan {
    /// Normal Win32 window: `ShowWindowAsync(target, SW_RESTORE)` as before.
    ShowWindow(isize),
    /// Delphi `TApplication` window: `PostMessageW(target, WM_SYSCOMMAND, SC_RESTORE, 0)`.
    SysCommand(isize),
}

impl RestorePlan {
    pub(crate) fn target(self) -> isize {
        match self {
            RestorePlan::ShowWindow(h) | RestorePlan::SysCommand(h) => h,
        }
    }
}

pub(crate) fn is_delphi_app_class(class: &str) -> bool {
    class.eq_ignore_ascii_case("TApplication")
}

/// Pure decision for [`restore_target_async`] and [`is_minimized_target`]: returns which handle to restore and how, plus whether
/// it is currently minimized.
pub(crate) fn plan_restore(hwnd: isize, class: &str, owner: Option<(isize, &str, bool)>, hwnd_minimized: bool) -> (RestorePlan, bool) {
    if is_delphi_app_class(class) {
        return (RestorePlan::SysCommand(hwnd), hwnd_minimized);
    }
    if let Some((owner_hwnd, owner_class, owner_minimized)) = owner
        && owner_hwnd != 0
        && is_delphi_app_class(owner_class)
        // Issue 5987 (MobaXterm): the form alone is minimized and its owner is not. Such a program ignores SC_RESTORE on the
        // owner; restoring the form itself works.
        && (owner_minimized || !hwnd_minimized)
    {
        return (RestorePlan::SysCommand(owner_hwnd), owner_minimized || hwnd_minimized);
    }
    (RestorePlan::ShowWindow(hwnd), hwnd_minimized)
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    if n <= 0 { String::new() } else { String::from_utf16_lossy(&buf[..n as usize]) }
}

/// The hidden `TApplication` window behind `h` (either `h` itself or its `GW_OWNER`), when `h` belongs to a classic Delphi app.
fn delphi_app_window(h: HWND) -> Option<HWND> {
    if is_delphi_app_class(&class_of(h)) {
        return Some(h);
    }
    let owner = unsafe { GetWindow(h, GW_OWNER) }.ok()?;
    if !owner.is_invalid() && is_delphi_app_class(&class_of(owner)) { Some(owner) } else { None }
}

fn inspect_restore(h: HWND) -> (RestorePlan, bool) {
    let class = class_of(h);
    let owner_hwnd = unsafe { GetWindow(h, GW_OWNER) }.ok().filter(|o| !o.is_invalid());
    let owner_info = owner_hwnd.map(|o| (o.0 as isize, class_of(o), unsafe { IsIconic(o).as_bool() }));
    let hwnd_min = unsafe { IsIconic(h).as_bool() };
    plan_restore(h.0 as isize, &class, owner_info.as_ref().map(|(oh, c, m)| (*oh, c.as_str(), *m)), hwnd_min)
}

/// Whether `h` (or its Delphi `TApplication` owner) is minimized.
pub(crate) fn is_minimized_target(h: HWND) -> bool {
    inspect_restore(h).1
}

/// The handle to restore (the window itself, or its Delphi `TApplication` owner).
pub(crate) fn restore_target(h: HWND) -> HWND {
    HWND(inspect_restore(h).0.target() as *mut _)
}

/// Asks to restore `h` (or its Delphi `TApplication` owner via `WM_SYSCOMMAND`/`SC_RESTORE`) without blocking on the target thread.
/// Returns `(restore_hwnd, minimized, accepted)`.
pub(crate) fn restore_target_async(h: HWND) -> (HWND, bool, bool) {
    let (plan, minimized) = inspect_restore(h);
    let target = HWND(plan.target() as *mut _);
    if !minimized {
        return (target, false, false);
    }
    let accepted = match plan {
        RestorePlan::ShowWindow(_) => unsafe { ShowWindowAsync(target, SW_RESTORE).as_bool() },
        RestorePlan::SysCommand(_) => unsafe { PostMessageW(Some(target), WM_SYSCOMMAND, WPARAM(SC_RESTORE as usize), LPARAM(0)).is_ok() },
    };
    (target, true, accepted)
}

/// A certificate warning can open while another app has the keyboard. Clicking the Dock then gave
/// the keyboard to the disabled window behind it. The warning may never have been active.
fn enabled_dialog(owner: HWND) -> Option<HWND> {
    use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
    use windows::Win32::UI::WindowsAndMessaging::{GW_ENABLEDPOPUP, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowThreadProcessId, WS_EX_NOACTIVATE};

    // SAFETY: these queries borrow no window data. A popup can close between calls.
    unsafe {
        if IsWindowEnabled(owner).as_bool() {
            return None;
        }
        let dialog = GetWindow(owner, GW_ENABLEDPOPUP).ok()?;
        if dialog == owner || !IsWindowVisible(dialog).as_bool() || !IsWindowEnabled(dialog).as_bool() || IsIconic(dialog).as_bool()
            || GetWindowLongPtrW(dialog, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE.0 != 0 || crate::tasklist::cloaked(dialog)
        {
            return None;
        }
        let (mut app, mut popup) = (0, 0);
        if GetWindowThreadProcessId(owner, Some(&mut app)) == 0 || GetWindowThreadProcessId(dialog, Some(&mut popup)) == 0
            || app != popup || GetWindow(dialog, GW_OWNER).ok()? != owner || IsWindowEnabled(owner).as_bool()
        {
            return None;
        }
        Some(dialog)
    }
}

/// Give a disabled window's dialog the keyboard. A Delphi TApplication keeps its own choice of form.
pub(crate) fn focus_target(h: HWND) -> HWND {
    let Some(app) = delphi_app_window(h) else { return enabled_dialog(h).unwrap_or(h) };
    let popup = unsafe { GetLastActivePopup(app) };
    if !popup.is_invalid() && popup != app && unsafe { IsWindowVisible(popup).as_bool() } { popup } else { h }
}

/// What [`see_it_on_top`] does at one of its looks. Pure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lift {
    /// It stands where it should, or the user is somewhere else by now.
    Leave,
    Raise,
    /// Raising did not help: the way Alt+Tab itself switches.
    AltTab,
}

fn lift(has_keyboard: bool, covered: bool, look: usize) -> Lift {
    match (has_keyboard && covered, look) {
        (false, _) => Lift::Leave,
        (true, 0) => Lift::Raise,
        (true, _) => Lift::AltTab,
    }
}

/// Looks twice, a moment after a window was brought forward, whether the window that got the keyboard also came above the others, and
/// lifts it when it did not. Issue 3446: some programs (Tauri windows) were left under the window that had been in front, with the raise that goes with the
/// foreground call already done; the same program run as administrator, whose restore goes the Alt+Tab way ([`way`]), always came up.
pub(crate) fn see_it_on_top(hwnd: isize) {
    const LOOKS_MS: [u64; 2] = [80, 250];
    let look = move || {
        let h = HWND(hwnd as *mut _);
        wait_restored(h, std::time::Duration::from_millis(400));
        for (n, ms) in LOOKS_MS.into_iter().enumerate() {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            let over = normal_window_over(hwnd);
            let what = lift(crate::popups::foreground_among(&[hwnd]) == hwnd, over.is_some(), n);
            if what == Lift::Leave {
                continue;
            }
            log::warn!("dock: a window brought forward ({}) has the keyboard but stands under another ({}): {what:?}", class_of(h), over.map(class_of).unwrap_or_default());
            unsafe {
                match what {
                    Lift::Raise => {
                        let _ = SetWindowPos(h, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS);
                    }
                    _ => windows::Win32::UI::WindowsAndMessaging::SwitchToThisWindow(h, true),
                }
            }
        }
    };
    if let Err(e) = std::thread::Builder::new().name("dock-restored-on-top".into()).spawn(look) {
        log::debug!("dock: cannot look after the window brought forward: {e}");
    }
}

/// The nearest ordinary window of another program that stands above `hwnd`: seen, with a size, not always on top (those belong above),
/// not a tool window, and not one of `hwnd`'s own dialogs.
fn normal_window_over(hwnd: isize) -> Option<HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GA_ROOTOWNER, GW_HWNDPREV, GWL_EXSTYLE, GetAncestor, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };
    let own = std::process::id();
    let mut h = HWND(hwnd as *mut _);
    for _ in 0..2_000 {
        h = unsafe { GetWindow(h, GW_HWNDPREV) }.ok().filter(|w| !w.is_invalid())?;
        unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetAncestor(h, GA_ROOTOWNER).0 as isize == hwnd {
                continue;
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            if ex & (WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
                continue;
            }
            let (mut pid, mut r) = (0u32, windows::Win32::Foundation::RECT::default());
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == own || GetWindowRect(h, &mut r).is_err() || r.right - r.left < 8 || r.bottom - r.top < 8 {
                continue;
            }
            let mut cloaked = 0u32;
            use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, size_of::<u32>() as u32);
            if cloaked == 0 {
                return Some(h);
            }
        }
    }
    None
}

/// Waits until `h` is no longer minimised, at most `limit` (a window that hangs is left as it is).
fn wait_restored(h: HWND, limit: std::time::Duration) {
    let start = std::time::Instant::now();
    while unsafe { IsIconic(h) }.as_bool() && unsafe { IsWindow(Some(h)) }.as_bool() && start.elapsed() < limit {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clicking_a_disabled_window_focuses_its_visible_dialog_even_if_it_never_had_focus() {
        use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_POPUP};
        use windows::core::w;

        struct Pair(HWND);
        impl Drop for Pair {
            fn drop(&mut self) {
                // SAFETY: destroying the owner on this thread also destroys its popup.
                unsafe { let _ = DestroyWindow(self.0); }
            }
        }

        // SAFETY: both windows belong to this test. Neither takes the keyboard.
        unsafe {
            let make = |style, owner| CreateWindowExW(style, w!("STATIC"), w!(""), WS_POPUP, -3000, -3000, 16, 16, owner, None, None, None).unwrap();
            for (style, takes_focus) in [(Default::default(), true), (WS_EX_NOACTIVATE, false)] {
                let owner = Pair(make(Default::default(), None));
                let popup = make(style, Some(owner.0));
                let _ = ShowWindow(popup, SW_SHOWNOACTIVATE);
                assert_eq!(focus_target(owner.0), owner.0, "the main window still takes input");
                let _ = EnableWindow(owner.0, false);
                assert_eq!(focus_target(owner.0), if takes_focus { popup } else { owner.0 });
                let _ = ShowWindow(popup, SW_HIDE);
                assert_eq!(focus_target(owner.0), owner.0, "a hidden popup stays hidden");
            }
        }
    }

    #[test]
    fn a_restored_window_under_another_is_raised_and_then_switched_to() {
        assert_eq!(lift(true, false, 0), Lift::Leave, "on top");
        assert_eq!(lift(false, true, 0), Lift::Leave, "the user went to another window meanwhile");
        assert_eq!((lift(true, true, 0), lift(true, true, 1)), (Lift::Raise, Lift::AltTab));
    }

    #[test]
    fn every_way_the_dock_starts_something_lets_it_come_to_the_front() {
        let src = include_str!("launch.rs");
        for head in ["pub fn start(", "pub fn open_files(", "pub fn start_packaged_with("] {
            let body = src.split(head).nth(1).and_then(|rest| rest.split("\n}").next()).expect("the function is there");
            assert!(body.contains("let_it_come_forward();"), "{head} starts a program without the right to the foreground");
        }
    }

    #[test]
    fn delphi_tapplication_and_owned_forms_restore_through_syscommand() {
        assert_eq!(plan_restore(10, "TApplication", None, true), (RestorePlan::SysCommand(10), true));
        assert_eq!(plan_restore(10, "tapplication", None, false), (RestorePlan::SysCommand(10), false));
        // Main form owned by a minimized TApplication: restore the TApplication owner via SC_RESTORE.
        assert_eq!(plan_restore(20, "TMainForm", Some((10, "TApplication", true)), false), (RestorePlan::SysCommand(10), true));
        // Issue 5987: the form is minimized and the owner is not: the form is restored.
        assert_eq!(plan_restore(20, "TMainForm", Some((10, "TApplication", false)), true), (RestorePlan::ShowWindow(20), true));
        assert_eq!(plan_restore(20, "TMainForm", Some((10, "TApplication", true)), true), (RestorePlan::SysCommand(10), true));
        assert_eq!(plan_restore(20, "TMainForm", Some((10, "TApplication", false)), false), (RestorePlan::SysCommand(10), false));
        // Ordinary Win32 windows keep ShowWindowAsync on themselves.
        assert_eq!(plan_restore(30, "Notepad", None, true), (RestorePlan::ShowWindow(30), true));
        assert_eq!(plan_restore(40, "Dialog", Some((30, "Notepad", true)), false), (RestorePlan::ShowWindow(40), false));
    }

}
