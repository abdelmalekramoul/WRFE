//! Which monitor a window is on.

/// Makes the calling thread per-monitor DPI aware (v2) for as long as it lives, so that rectangles come back in device px whatever
/// the process was started as. GPUI's own process already is; this makes the functions here correct from any caller.
struct Aware(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT);

impl Aware {
    fn enter() -> Aware {
        use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
        Aware(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for Aware {
    fn drop(&mut self) {
        use windows::Win32::UI::HiDpi::SetThreadDpiAwarenessContext;
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}

/// The monitor (its handle) a window is on. A minimised window is on the monitor it will be restored to (its rectangle while minimised
/// is far off the screen). `None` when the window is gone or no monitor can be told. Cheap (one or two window calls).
pub fn monitor_of_window(hwnd: isize) -> Option<isize> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MonitorFromRect, MonitorFromWindow};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowPlacement, IsIconic, IsWindow, WINDOWPLACEMENT};
    let h = HWND(hwnd as *mut _);
    let _aware = Aware::enter();
    // SAFETY: plain queries about a window handle; a handle that is gone makes them fail, which is the `None` below.
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return None;
        }
        let mon = if IsIconic(h).as_bool() {
            let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            GetWindowPlacement(h, &mut wp).ok()?;
            MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromWindow(h, MONITOR_DEFAULTTONULL)
        };
        (!mon.is_invalid()).then_some(mon.0 as isize)
    }
}
