//! The input language (keyboard layout): which ones the user has, which one the window in front is typing in, and a request to switch.
//!
//! WHY (issue 21, a user of the dock: "also i don't see language switcher icon"). Windows' taskbar shows the input language beside the
//! clock ("ENG", "TUR") and switches it on a click. With the dock in the taskbar's place nothing showed it, and a user with two
//! layouts could not tell which one a window was in.
//!
//! WHAT IS READ. The layout is a property of a THREAD: each window types in the layout of the thread that owns it, and Alt+Shift (or
//! Win+Space) changes it for the window in front. So "the current language" is the layout of the foreground window's thread, read
//! with two system calls. With a Japanese, Chinese or Korean layout the IME's mode is asked too (THE IME MODE, below). The dock looks
//! a few times a second while there is something to show: two input methods or more, or a layout that types through an IME.
//!
//! SWITCHING is from a list of the user's input methods, as on Windows 11's taskbar: each keyboard layout without an IME and each IME
//! ([`methods_of`]), and the one chosen is made the session's ([`activate_tool`]), as Windows' own list does.
//!
//! THE IME MODE (issue 453). With a Japanese, Chinese or Korean layout, Windows' taskbar also shows whether the IME is on and how it
//! types ("あ" hiragana, "A" off, "カ" katakana; "中"/"英"; "가"/"A"), and a click turns the IME on or off. With the dock in the taskbar's
//! place nothing showed it, and a user with only the Japanese layout saw no button at all (it was for two layouts or more). The mode is
//! asked of the IME's own window of the keyboard's thread (`ImmGetDefaultIMEWnd`, `WM_IME_CONTROL`), as the language bar's helpers do;
//! the question is sent with a short time limit and gives up on a window that does not answer, so a hung program costs nothing.

use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, GetKeyboardLayout, HKL, ToUnicodeEx, VK_LMENU, VK_RMENU};

/// Whether the Ctrl+Alt of the key being handled is AltGr: the right Alt alone, on a layout that has AltGr. Windows sends that key as
/// left Ctrl + right Alt, so a really held left Ctrl with the right Alt looks the same and counts too. For the thread that got the key.
pub fn altgr_held() -> bool {
    let down = |vk: u16| unsafe { GetKeyState(vk.into()) } < 0;
    down(VK_RMENU.0) && !down(VK_LMENU.0) && has_altgr(unsafe { GetKeyboardLayout(0) })
}

/// Whether the right Alt of a layout is AltGr: some key types a character with Ctrl+Alt. Windows has no call that tells it.
fn has_altgr(layout: HKL) -> bool {
    let mut state = [0u8; 256];
    for vk in [0x11, 0xA2, 0x12, 0xA5] {
        state[vk] = 0x80;
    }
    let mut units = [0u16; 8];
    // (the keys that type: digits, letters and the OEM ones; flag 4 leaves a dead key the user has typed alone)
    (0x30..=0xE2u32).any(|vk| {
        let n = unsafe { ToUnicodeEx(vk, 0, &state, &mut units, 4, Some(layout)) };
        // (below 0 is a dead key; a control character is no text)
        n < 0 || (n > 0 && units[0] >= 0x20 && units[0] != 0x7F)
    })
}
