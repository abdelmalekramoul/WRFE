//! Tells when a registry key changes: a thread waits on the keys, nothing is polled and nothing is written.

use std::sync::Arc;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, REG_NOTIFY_THREAD_AGNOSTIC, RegCloseKey, RegNotifyChangeKeyValue,
    RegOpenKeyExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects};
use windows::core::PCWSTR;

pub struct RegWatch {
    stop: HANDLE,
    thread: Option<std::thread::JoinHandle<()>>,
}

// the event handle is only signalled from here and closed after the thread has ended
unsafe impl Send for RegWatch {}

struct Armed {
    key: &'static str,
    hkey: HKEY,
    event: HANDLE,
}

/// One step of the loop: the notification is armed AGAIN before the callback runs, so a change made while the callback is busy (it
/// may take seconds) is reported at the next turn instead of being lost. Returns whether the key could be armed again.
fn dispatch(i: usize, arm: &mut dyn FnMut(usize) -> bool, call: &mut dyn FnMut(usize)) -> bool {
    let armed_again = arm(i);
    call(i);
    armed_again
}

/// [`watch_keys`] with the choice of watching the sub-keys too (`subtree`). A watch of one key's own values (`false`) is quiet where
/// the subtree of a busy key, like Explorer's `Advanced`, is not.
pub fn watch_keys_with(keys: &[&'static str], subtree: bool, on_change: Arc<dyn Fn(&'static str) + Send + Sync>) -> RegWatch {
    watch_hive_keys(&keys.iter().map(|k| (HKEY_CURRENT_USER, *k)).collect::<Vec<_>>(), subtree, on_change)
}

/// [`watch_keys_with`] for keys of any hive: the machine-wide environment lives under HKEY_LOCAL_MACHINE (issue 3818).
pub fn watch_hive_keys(keys: &[(HKEY, &'static str)], subtree: bool, on_change: Arc<dyn Fn(&'static str) + Send + Sync>) -> RegWatch {
    let stop = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.unwrap_or_default();
    // (a hive handle is a raw pointer too: carried across as a number)
    let keys: Vec<(isize, &'static str)> = keys.iter().map(|(h, k)| (h.0 as isize, *k)).collect();
    // (a HANDLE is a raw pointer and does not cross threads by itself; this one is only waited on there)
    let stop_raw = stop.0 as isize;
    let thread = std::thread::Builder::new()
        .name("rf-regnotify".into())
        .spawn(move || {
            let stop = HANDLE(stop_raw as *mut _);
            let mut armed: Vec<Armed> = Vec::new();
            for (hive, key) in keys {
                let w = crate::wide::wide(key);
                let mut hkey = HKEY::default();
                if unsafe { RegOpenKeyExW(HKEY(hive as *mut _), PCWSTR(w.as_ptr()), None, KEY_NOTIFY, &mut hkey) }.is_err() {
                    continue;
                }
                let Ok(event) = (unsafe { CreateEventW(None, false, false, PCWSTR::null()) }) else {
                    unsafe {
                        let _ = RegCloseKey(hkey);
                    }
                    continue;
                };
                armed.push(Armed { key, hkey, event });
            }
            let arm = |a: &Armed| unsafe {
                // THREAD_AGNOSTIC: the notification does not die with the thread that asked for it
                let r = RegNotifyChangeKeyValue(a.hkey, subtree, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC, Some(a.event), true);
                r.is_ok()
            };
            armed.retain(|a| arm(a));
            if !armed.is_empty() && !stop.is_invalid() {
                let mut handles: Vec<HANDLE> = armed.iter().map(|a| a.event).collect();
                handles.push(stop);
                loop {
                    let r = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
                    let i = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                    if i >= armed.len() {
                        break; // the stop event, or a failure
                    }
                    let key = armed[i].key;
                    let again = dispatch(i, &mut |i| arm(&armed[i]), &mut |_| on_change(key));
                    if !again {
                        break;
                    }
                }
            }
            for a in armed {
                unsafe {
                    let _ = RegCloseKey(a.hkey);
                    let _ = CloseHandle(a.event);
                }
            }
        })
        .ok();
    RegWatch { stop, thread }
}

impl Drop for RegWatch {
    fn drop(&mut self) {
        if !self.stop.is_invalid() {
            unsafe {
                let _ = SetEvent(self.stop);
            }
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if !self.stop.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.stop);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_armed_again_before_the_callback_runs() {
        let log = std::cell::RefCell::new(Vec::new());
        let again = dispatch(3, &mut |i| { log.borrow_mut().push(format!("arm {i}")); true }, &mut |i| log.borrow_mut().push(format!("call {i}")));
        assert!(again);
        assert_eq!(*log.borrow(), ["arm 3", "call 3"], "a change made while the callback runs must still be seen");
        // a key that cannot be armed again still reports this change, and tells the loop to stop
        let called = std::cell::Cell::new(false);
        assert!(!dispatch(0, &mut |_| false, &mut |_| called.set(true)));
        assert!(called.get());
    }

}
