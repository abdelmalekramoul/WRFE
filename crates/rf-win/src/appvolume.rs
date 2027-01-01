//! One app's own sound level: read it, and turn it up or down by the mouse wheel's notches.
//!
//! WHY (issue 21, a user of the dock: "will be good control volume level per app by scrolling over app icon"). Windows keeps a level
//! for every program that plays sound (the "volume mixer"); the dock's icon is the nearest handle on a program there is.
//!
//! WHICH SOUNDS ARE AN APP'S. Windows names a sound session by the PROCESS that plays it, and that is often not the process of the
//! app's window: a browser plays from a helper process, an Electron app from a child. So a session belongs to the nearest process, going
//! up from the one that plays through its parents, that has a window on the dock ([`owner_of`]). "Nearest" matters: a player started
//! from a terminal has its own icon, and its sound is its own, not the terminal's. Three things end the walk with no owner: the shell's
//! process (nearly every program descends from it), this process (apps started from the dock are its children), and a "parent" that was
//! created AFTER its child: process numbers are reused, and such a parent is a newer program that only has the dead parent's number.
//!
//! WHAT IS CHANGED: the session's own level (`ISimpleAudioVolume`), the very value the volume mixer shows; the system's master level
//! is not touched. Every session of the app gets the same new level. Turning up takes the mute off, as the volume keys do.
//!
//! Everything here blocks for a few milliseconds (the audio service is asked across processes): call it off the UI thread. Two calls at
//! once would each read the old level and write the same new one; a lock makes each notch count.

use std::collections::HashMap;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};

/// The notches in a wheel event the toolkit reports in lines (it multiplies each notch by the system's "lines per notch").
pub fn notches_of_lines(lines: f32, lines_per_notch: u32) -> f32 {
    // (0 lines and "a page at a time", which Windows writes as the largest number, are no divisor: three, the usual value)
    let per = if (1..=100).contains(&lines_per_notch) { lines_per_notch } else { 3 };
    lines / per as f32
}

// ---------------------------------------------------------------- the system

/// Every process and its parent, as the system lists them now.
pub(crate) fn parents() -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    // SAFETY: the snapshot handle is used and closed here; `dwSize` is set as the API asks.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            out.insert(e.th32ProcessID, e.th32ParentProcessID);
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// The system's "lines per notch" of the wheel (what the toolkit multiplies a notch by).
pub fn wheel_lines() -> u32 {
    let mut lines = 3u32;
    // SAFETY: the out value is a u32, as this parameter asks.
    let _ = unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, Some(&mut lines as *mut u32 as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    lines
}

// ------------------------------------------------------------------ the mixer: every output device, and the programs that play on it
//
// EarTrumpet's flyout, which a user wanted in the dock's own sound button so that he could do without it: a section for every output
// device that is in use (an app can be sent to a device that is not the default one, and then its slider on the default device's
// list is no slider at all), with the device's own master level, and under it the programs that play THERE. So a row is a program ON
// A DEVICE: the same program on two devices is two rows, each with the level of its sessions on that device.
