//! Small windows over the others (menus, tips, the quick search) and what they have to know about the windows around them.

pub mod aim;
pub mod bare;
pub mod fullscreen;
pub mod monitors;
pub mod panel;
pub mod rect;
pub mod spring;

pub use rect::Rect;

/// The window in front for the click decision: its root owner (a dialog of an app counts as that app being in front), 0 when none.
///
/// A window another program has embedded into itself (`SetParent`, as WeChat does with an article view) answers `GA_ROOTOWNER` with
/// itself - its `GetParent` is null although it is in another's parent chain - while `GA_ROOT` follows that chain to the host. The host
/// is the app that is in front: without this the dock lit no app for a moment when WeChat embedded a page and the page took the focus
/// (issue: the front indicator went out and came back; Windows' taskbar does not blink there).
///
/// An owned window that asks for its own taskbar button (`WS_EX_APPWINDOW`, a main form owned by a hidden window) stands for itself:
/// it is the window the Dock lists, so answering its hidden owner made a click raise it again instead of minimising it (issue 5809).
pub fn foreground_root() -> isize {
    root_in_front(unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }).0 as isize
}

/// The one of `windows` that is in front, else [`foreground_root`]. A program can own its main window by a hidden one: the owner stood
/// for it, no icon's windows held that, and a click on the icon never minimized the window (issue 3446).
pub fn foreground_among(windows: &[isize]) -> isize {
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow};
    let (root, itself) = unsafe {
        let fg = GetForegroundWindow();
        (root_in_front(fg).0 as isize, if fg.0.is_null() { 0 } else { GetAncestor(fg, GA_ROOT).0 as isize })
    };
    among(windows, root, itself)
}

fn among(windows: &[isize], root: isize, itself: isize) -> isize {
    if !windows.contains(&root) && windows.contains(&itself) { itself } else { root }
}

/// [`foreground_root`] as a function of the window in front, with its root owner and root read: [`choose_root`] decides.
fn root_in_front(fg: windows::Win32::Foundation::HWND) -> windows::Win32::Foundation::HWND {
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GA_ROOTOWNER, GWL_EXSTYLE, GetAncestor, GetWindowLongPtrW, WS_EX_APPWINDOW};
    unsafe {
        if fg.0.is_null() {
            return fg;
        }
        let own_button = GetWindowLongPtrW(fg, GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW.0 != 0;
        choose_root(fg, GetAncestor(fg, GA_ROOTOWNER), GetAncestor(fg, GA_ROOT), own_button)
    }
}

/// The window that stands for the one in front, from its root owner, its root and whether it asks for a button of its own. Pure.
fn choose_root(
    fg: windows::Win32::Foundation::HWND,
    owner: windows::Win32::Foundation::HWND,
    root: windows::Win32::Foundation::HWND,
    own_button: bool,
) -> windows::Win32::Foundation::HWND {
    let owner = if owner.0.is_null() { fg } else { owner };
    let root = if root.0.is_null() { fg } else { root };
    // (an owned dialog's root owner is its app and its root itself: keep the owner; only an ownerless window that is in a parent chain
    // answers itself as root owner and another window as root)
    if owner == fg && root != fg {
        root
    } else if own_button && root == fg {
        fg
    } else {
        owner
    }
}

#[cfg(test)]
mod tests {
    use super::{among, choose_root};
    use windows::Win32::Foundation::HWND;

    fn h(n: isize) -> HWND {
        HWND(n as *mut _)
    }

    #[test]
    fn a_window_owned_by_a_hidden_one_is_in_front_itself() {
        assert_eq!(among(&[5, 6], 5, 5), 5);
        assert_eq!(among(&[5, 6], 1, 6), 6, "its hidden owner 1 has no icon");
        assert_eq!(among(&[5, 6], 5, 9), 5, "a dialog 9 of window 5");
        assert_eq!(among(&[5, 6], 1, 9), 1, "another program's");
        assert_eq!(among(&[], 0, 0), 0);
    }

    #[test]
    fn the_window_in_front_is_its_root_owner_or_the_window_it_is_embedded_in() {
        assert_eq!(choose_root(h(1), h(1), h(1), false), h(1), "a plain window stands for itself");
        assert_eq!(choose_root(h(2), h(1), h(2), false), h(1), "a dialog stands for the app that owns it");
        assert_eq!(choose_root(h(2), h(2), h(1), false), h(1), "an embedded view stands for the window that hosts it");
        assert_eq!(choose_root(h(0), h(0), h(0), false), h(0), "nothing in front");
        assert_eq!(choose_root(h(2), h(1), h(2), true), h(2), "an owned window with a button of its own stands for itself (issue 5809)");
    }
}
