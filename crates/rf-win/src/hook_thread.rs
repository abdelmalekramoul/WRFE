//! What the thread of a keyboard hook needs: how its starter and it agree on whether it lives, how it is told to end, and its priority.

/// The meeting point of the starter and the hook thread when the starter may give up waiting. Without it a hook thread that was merely
/// slow (heavy load) would install its hook AFTER `start_raw` had returned an error: nobody holds the thread's handle or id, so nobody
/// could stop it, and the next reinstallation would add a second hook. Each side does its store first and then looks at the other's
/// (`SeqCst`), so at least one of them sees the other: either the starter finds the id and ends the thread, or the thread finds the
/// flag and ends itself.
#[derive(Default)]
pub(crate) struct Handshake {
    id: std::sync::atomic::AtomicU32,
    abandoned: std::sync::atomic::AtomicBool,
}

impl Handshake {
    /// The hook thread has its hook and its queue. False: the starter gave up, the thread must remove its hook and end.
    pub(crate) fn publish(&self, id: u32) -> bool {
        use std::sync::atomic::Ordering::SeqCst;
        self.id.store(id, SeqCst);
        !self.abandoned.load(SeqCst)
    }

    /// The starter gives up waiting. Some(id): the thread is already up and must be told to quit; None: it will see the flag.
    pub(crate) fn abandon(&self) -> Option<u32> {
        use std::sync::atomic::Ordering::SeqCst;
        self.abandoned.store(true, SeqCst);
        let id = self.id.load(SeqCst);
        (id != 0).then_some(id)
    }
}

/// Asks a hook thread to end (its message loop leaves on `WM_QUIT`, removes the hook and returns).
pub(crate) fn post_quit(thread_id: u32) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
    unsafe {
        let _ = PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
    }
}

/// Puts the calling thread, the one a low-level keyboard hook was installed on, at the top priority. Windows calls the hook on that
/// thread for every key of the system and skips it when it does not answer within `LowLevelHooksTimeout`; on a machine busy with
/// builds (2026-12-14: three compilers and their tests at once) the hook answered late, the layer took the skipped keys for a lost
/// hook, installed it again five times within a minute and turned itself off for five minutes, Win+Shift+S with it. The callback
/// does almost nothing, so the priority costs the machine nothing.
pub fn hook_thread_priority() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
    // SAFETY: the current thread's own pseudo handle.
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
}
