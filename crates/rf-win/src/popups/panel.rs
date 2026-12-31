//! Shows and hides a small window of ours at a place on the screen without taking the keyboard, and answers what such a window asks
//! meanwhile: where the pointer is, whether a mouse button is down, whether its menu lost its owner.

use super::rect::Rect;

/// How long a pop-up menu of ours may be open without being the window in front before that counts ([`menu_orphaned`]): the time
/// Windows may take to hand it the foreground.
pub const MENU_FRONT_GRACE_MS: u64 = 700;

/// Whether a pop-up menu of ours has to be put away by its watch, because the usual way will never come.
///
/// A menu closes when its window stops being the active one. That only happens to a window that WAS active. A menu whose window
/// never got the foreground (another window took it at that very moment) is never deactivated: it stayed on the screen, over
/// everything, until the program was closed. So an open menu is also watched from outside: it goes when a mouse button goes down outside
/// its windows (`outside`: [`outside_click`] against every window of the menu), or when a window of ANOTHER program has been in
/// front since it opened or for longer than the grace. `front_is_ours`: the window in front belongs to this process (the menu,
/// its own window or another of ours: the usual way handles those).
pub fn menu_orphaned(outside: bool, front_is_ours: bool, open_ms: u64) -> bool {
    outside || (!front_is_ours && open_ms >= MENU_FRONT_GRACE_MS)
}

// ---------------------------------------------------------------- the few calls into Windows

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, HWND_TOPMOST, 
    SET_WINDOW_POS_FLAGS, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetWindowPos, ShowWindow, 
};

/// Whether any mouse button is down right now.
pub fn any_button_down() -> bool {
    unsafe { [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(|k| (GetAsyncKeyState(k.0 as i32) as u16 & 0x8000) != 0) }
}

/// The pointer, device px, screen coordinates.
pub fn cursor() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).ok()? };
    Some((p.x, p.y))
}

/// Distances from a window's outer rectangle to its client area (left, top, right, bottom), from where the client area starts and how
/// big it is. Never negative: a client area that sticks out of its window is a reading gone wrong, not a frame.
pub fn insets_from(window: Rect, client_origin: (i32, i32), client_size: (i32, i32)) -> [i32; 4] {
    [
        (client_origin.0 - window.left).max(0),
        (client_origin.1 - window.top).max(0),
        (window.right - (client_origin.0 + client_size.0)).max(0),
        (window.bottom - (client_origin.1 + client_size.1)).max(0),
    ]
}

/// The outer rectangle that gives a window a client area of exactly `client`.
pub fn outer_for_client(client: Rect, insets: [i32; 4]) -> Rect {
    Rect::new(client.left - insets[0], client.top - insets[1], client.right + insets[2], client.bottom + insets[3])
}

/// How far the window's outer rectangle reaches beyond its client area now, device px (all zero for a window that has no frame, and
/// when the window cannot be asked). The dock's pop-up windows can keep the system's invisible resize frame (the islands' do: 8 px at
/// 100 % left, right and below), and what a panel draws and what its glass covers is the client area, not the window.
pub fn frame_insets(hwnd: isize) -> [i32; 4] {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};
    let h = HWND(hwnd as *mut _);
    let (mut window, mut client, mut origin) = (RECT::default(), RECT::default(), POINT::default());
    unsafe {
        if GetWindowRect(h, &mut window).is_err() || GetClientRect(h, &mut client).is_err() || !ClientToScreen(h, &mut origin).as_bool() {
            return [0; 4];
        }
    }
    let size = (client.right - client.left, client.bottom - client.top);
    if size.0 <= 0 || size.1 <= 0 {
        return [0; 4];
    }
    insets_from(Rect::new(window.left, window.top, window.right, window.bottom), (origin.x, origin.y), size)
}

/// Moves and sizes the panel and shows it on top without activating it; the caller then brings it to the front
/// (`crate::window::bring_to_front`) so it gets the keyboard. `r` (device px, screen coordinates) is where the panel's CLIENT area
/// goes, which is what `place` worked out and what is seen: a window rectangle that is `r` itself would put the visible panel
/// inside the invisible frame, 8 px in on three sides, if the window has one.
///
/// A move onto a display of another scale changes the logical size the toolkit lays the panel out in, and the toolkit takes the
/// rectangle Windows suggests for the move: the window's old size times the ratio of the two scales (issue 1842, the 2061 menus).
/// The dock's menus are not islands, so `island_proc` does not put them back; this does, for every window shown through here,
/// and asks the toolkit to read its bounds once more afterwards: a panel that was already open on one display and is moved to
/// another (the clock's, pressed on the other island without closing) kept the logical size of the suggested rectangle and
/// came out 0.8 of its width, its columns squeezed together though its window was the size asked for (issue 1842 again, on
/// 1.2.2; the close-then-open path was fixed by #1850). The re-place is not left to whether `GetDpiForWindow` reports a
/// change: that answers for the window, and the toolkit's own scale is the one the layout follows.
pub fn show_at(hwnd: isize, r: Rect) -> bool {
    place_at(hwnd, r, Some(HWND_TOPMOST), SWP_NOACTIVATE | SWP_SHOWWINDOW)
}

fn place_at(hwnd: isize, r: Rect, after: Option<HWND>, flags: SET_WINDOW_POS_FLAGS) -> bool {
    super::bare::remember(hwnd, r);
    let h = HWND(hwnd as *mut _);
    let set = |outer: Rect| unsafe { SetWindowPos(h, after, outer.left, outer.top, outer.width().max(1), outer.height().max(1), flags).is_ok() };
    let placed = set(outer_for_client(r, frame_insets(hwnd)));
    if !placed {
        return false;
    }
    // Placed again, now at the new scale, the window gets the rectangle asked for (its frame measured again at that scale), and
    // the toolkit is asked to read its bounds once more, so the size it lays out in is the one the window now has.
    set(outer_for_client(r, frame_insets(hwnd)));
    // `WM_USER + 11` is the toolkit's own "read your bounds again" (its `WM_GPUI_REPLAY_BOUNDS`, events.rs): it re-reads the
    // client rectangle and tells the app the size again at the scale the window is at now. A plain post, like the toolkit's own
    // replay at the end of a task; a window that is not the toolkit's ignores it.
    const WM_GPUI_REPLAY_BOUNDS: u32 = 0x0400 + 11;
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(h), WM_GPUI_REPLAY_BOUNDS, windows::Win32::Foundation::WPARAM(0), windows::Win32::Foundation::LPARAM(0));
    }
    placed
}

/// Hides the panel.
pub fn hide(hwnd: isize) {
    unsafe {
        let _ = ShowWindow(HWND(hwnd as *mut _), SW_HIDE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_menu_that_never_got_the_foreground_is_put_away_by_its_watch() {
        // the usual case: the menu is in front, nothing is pressed outside
        assert!(!menu_orphaned(false, true, 0));
        assert!(!menu_orphaned(false, true, 60_000), "a menu the user is reading stays as long as they like");
        // a button went down outside its windows: it goes, whoever is in front
        assert!(menu_orphaned(true, true, 100));
        assert!(menu_orphaned(true, false, 100));
        // another program is in front: for a moment that is Windows handing the foreground over
        assert!(!menu_orphaned(false, false, 0));
        assert!(!menu_orphaned(false, false, MENU_FRONT_GRACE_MS - 1));
        // and after it, the menu never got the foreground (or lost it without being told): it goes
        assert!(menu_orphaned(false, false, MENU_FRONT_GRACE_MS));
        assert!(menu_orphaned(false, false, 3_600_000));
    }

    #[test]
    fn a_frame_is_taken_off_the_window_and_put_back_around_the_client_area() {
        // a window at (100, 200) that is 640 x 700 with the system's invisible frame: 8 px left, right and below, none above
        let window = Rect::new(100, 200, 740, 900);
        let insets = insets_from(window, (108, 200), (624, 692));
        assert_eq!(insets, [8, 0, 8, 8]);
        // the client area the panel wants is the rectangle `place` gave: the window is that, grown by the frame
        let want = Rect::new(12, 286, 632, 966);
        let outer = outer_for_client(want, insets);
        assert_eq!(outer, Rect::new(4, 286, 640, 974));
        // and the client area of that window is exactly the wanted one
        assert_eq!(insets_from(outer, (want.left, want.top), (want.width(), want.height())), insets);
        // no frame: nothing changes
        assert_eq!(insets_from(window, (100, 200), (640, 700)), [0; 4]);
        assert_eq!(outer_for_client(want, [0; 4]), want);
        // a reading that puts the client area outside its window is no frame
        assert_eq!(insets_from(window, (90, 190), (700, 800)), [0; 4]);
    }

}

/// Whether Escape is held down at this moment.
pub fn escape_down() -> bool {
    (unsafe { GetAsyncKeyState(windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE.0 as i32) } as u16 & 0x8000) != 0
}
