//! Inside the calling app: start WRFE's window and talk with it, without freezing the app (its messages keep being pumped while the
//! user picks).

use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, HANDLE, HMODULE, HWND, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CreateEventW, CreateProcessW, GetCurrentProcessId, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
    WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, DispatchMessageW, IsHungAppWindow, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, PostQuitMessage, QS_ALLINPUT, TranslateMessage, WM_PAINT, WM_QUIT,
};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::proto::{Event, Msg, Reply, Request};

/// How long WRFE may take to pick up the request (a cold start is well under a second).
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// A client that is gone again this soon after it connected, without an answer, was not the picker (see [`converse`]).
const LEFT_AT_ONCE: Duration = Duration::from_secs(1);

/// How long the picker may still take after such a client: Windows' own dialog must not be held back for the whole [`CONNECT_TIMEOUT`]
/// when it was WRFE after all, and broke off.
const AFTER_ONE_LEFT: Duration = Duration::from_secs(5);

/// How long WRFE may take from the request to its window (or to the answer of a check without a window).
const WINDOW_TIMEOUT: Duration = Duration::from_secs(20);

/// The window says something several times a second. Silent for this long, and not answering Windows either, it is taken for hung: the
/// app gets Windows' own window then. (Silent alone is no sign: a menu of Windows' own holds it, or the PC slept.)
const HUNG_AFTER: Duration = Duration::from_secs(25);

/// How long the call waits for WRFE's window to go away once all is said, so that the app's own window is not behind it for a moment.
const GOING: Duration = Duration::from_millis(600);

/// The folder this DLL was loaded from (WRFE.exe sits next to it).
fn own_dir() -> Option<PathBuf> {
    unsafe {
        let mut m = HMODULE::default();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(own_dir as *const c_void as *const u16),
            &mut m,
        )
        .ok()?;
        let mut buf = vec![0u16; 32768];
        let n = GetModuleFileNameW(Some(m), &mut buf) as usize;
        if n == 0 {
            return None;
        }
        PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(|p| p.to_path_buf())
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Done,
    TimedOut,
    /// The app is quitting (WM_QUIT, given back to its queue), or the wait failed.
    Quit,
}

/// Waits for `event` while dispatching the thread's messages.
fn pump_until(event: HANDLE, timeout: Option<Duration>) -> Wait {
    let start = Instant::now();
    loop {
        let left = timeout.map(|t| t.saturating_sub(start.elapsed()));
        if left == Some(Duration::ZERO) {
            return Wait::TimedOut;
        }
        let ms = left.map_or(u32::MAX, |l| l.as_millis().clamp(1, u32::MAX as u128 - 1) as u32);
        let r = unsafe { MsgWaitForMultipleObjectsEx(Some(&[event]), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
        if r == WAIT_OBJECT_0 {
            return Wait::Done;
        }
        if r == WAIT_TIMEOUT {
            return Wait::TimedOut;
        }
        if r.0 != WAIT_OBJECT_0.0 + 1 {
            return Wait::Quit;
        }
        let mut msg = MSG::default();
        let mut last_paint = None;
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    // the app is quitting: give the message back and stop waiting
                    PostQuitMessage(msg.wParam.0 as i32);
                    return Wait::Quit;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
                // In Concat, winit asks for another paint until Show returns. The queue
                // may never empty, so check the pipe and the deadline here. Give the
                // same window a short break between paints to avoid spinning a CPU core.
                let paint = (msg.message == WM_PAINT).then_some(msg.hwnd);
                let repeated = paint.is_some() && paint == last_paint;
                last_paint = paint;
                if WaitForSingleObject(event, u32::from(repeated)) == WAIT_OBJECT_0 {
                    return Wait::Done;
                }
                if timeout.is_some_and(|limit| start.elapsed() >= limit) {
                    return Wait::TimedOut;
                }
            }
        }
    }
}

/// Takes back an overlapped operation on `pipe` that is still running, and waits until the system is done with `ov` (and with the
/// buffer it was given). Call it before `ov` or its buffer goes out of scope with the operation unfinished.
///
/// WHY (issue 1126, a private review: "on ConnectNamedPipe timeout or WM_QUIT, pick()/io() return without calling CancelIoEx +
/// GetOverlappedResult(..., true)"). A pending read, write or connect keeps the addresses it was given; returning from the
/// function that owns them on a timeout or on the app's WM_QUIT left the kernel free to write into a stack that was already reused,
/// inside the app that asked for the dialog. Cancelled and waited for, nothing is written after the return.
fn abandon(pipe: HANDLE, ov: &OVERLAPPED) {
    let mut n = 0u32;
    // SAFETY: `ov` is the OVERLAPPED of the operation started on `pipe`; both outlive these two calls, and the wait returns only once
    // the system no longer uses them
    unsafe {
        let _ = CancelIoEx(pipe, Some(ov));
        let _ = GetOverlappedResult(pipe, ov, &mut n, true);
    }
}

/// How a read or a write ended, when it did not go through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Broken {
    /// The other end is gone.
    Gone,
    /// It took too long.
    Late,
    /// The app is quitting.
    Quit,
}

/// Overlapped read or write of exactly `buf.len()` bytes, pumping messages meanwhile. `late` is asked every `slice`, with the time
/// waited so far, whether to give up.
fn io(pipe: HANDLE, event: HANDLE, buf: &mut [u8], write: bool, slice: Duration, late: &mut dyn FnMut(Duration) -> bool) -> Result<(), Broken> {
    let mut done = 0usize;
    let start = Instant::now();
    while done < buf.len() {
        let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };
        let mut n = 0u32;
        let r = unsafe {
            if write {
                WriteFile(pipe, Some(&buf[done..]), Some(&mut n), Some(&mut ov))
            } else {
                ReadFile(pipe, Some(&mut buf[done..]), Some(&mut n), Some(&mut ov))
            }
        };
        match r {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                loop {
                    match pump_until(event, Some(slice)) {
                        Wait::Done => break,
                        Wait::TimedOut if !late(start.elapsed()) => {}
                        end => {
                            // (the read or write still holds `ov` and `buf`, see `abandon`)
                            abandon(pipe, &ov);
                            return Err(if end == Wait::Quit { Broken::Quit } else { Broken::Late });
                        }
                    }
                }
                if unsafe { GetOverlappedResult(pipe, &ov, &mut n, false) }.is_err() {
                    return Err(Broken::Gone);
                }
            }
            Err(_) => return Err(Broken::Gone),
        }
        if n == 0 {
            return Err(Broken::Gone);
        }
        done += n as usize;
    }
    Ok(())
}

/// 128 bits no other program can guess, for the pipe's name (a private security report: a name of the app's process id and a counter
/// could be guessed, and another program connected first to hand the app a forged answer).
fn unguessable() -> String {
    use std::hash::{BuildHasher, Hasher};
    let half = |salt: u64| {
        // (each RandomState has keys of its own, drawn from the system's random source)
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(salt);
        h.write_u128(Instant::now().elapsed().as_nanos());
        h.finish()
    };
    format!("{:016x}{:016x}", half(1), half(2))
}

/// The image of the process at the other end of `pipe`, when it can be asked.
fn client_image(pipe: HANDLE) -> Option<PathBuf> {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    let mut pid = 0u32;
    unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) }.ok()?;
    let h = Handle(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?);
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len) }.ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
}

/// Whether two paths name one file. Each is resolved first: Windows gives the client's image with every junction resolved, while the
/// DLL may have been loaded through one (Scoop starts programs through `scoop\apps\<name>\current`, a
/// junction to the version's folder, so the two spellings never matched and every app got Windows' own dialog (issue 2173).
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    let plain =
        |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().trim_start_matches(r"\\?\").to_string();
    plain(a).eq_ignore_ascii_case(&plain(b))
}

/// WRFE's program: beside this DLL (an installed copy), or where the file `wrfe-exe.txt` beside it says (a copy being tried out).
pub fn program() -> Option<PathBuf> {
    let dir = own_dir()?;
    Some(dir.join("WRFE.exe"))
        .filter(|p| p.exists())
        .or_else(|| std::fs::read_to_string(dir.join("wrfe-exe.txt")).ok().map(|s| PathBuf::from(s.trim())).filter(|p| p.exists()))
}

/// Starts `exe --pick <pipe>` as a program of its own, not as a part of the app that asked:
/// * none of the app's open files and connections go along (a listening port the app closed would stay taken by WRFE),
/// * in WRFE's own folder (in the app's, that folder or its drive could not be removed while WRFE is ready for the next window),
/// * outside the app's job, where Windows allows that (a game launcher would think the game still runs, or end WRFE with it).
fn start(exe: &std::path::Path, pipe: &str) -> windows::core::Result<()> {
    let line = format!("\"{}\" --pick {pipe}", exe.display());
    let dir = HSTRING::from(exe.parent().unwrap_or(exe).as_os_str());
    let program = HSTRING::from(exe.as_os_str());
    let run = |flags: PROCESS_CREATION_FLAGS| {
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
        let mut pi = PROCESS_INFORMATION::default();
        // SAFETY: the texts live until the call returns; the two handles it gives are closed at once
        unsafe {
            CreateProcessW(&program, Some(PWSTR(line.as_mut_ptr())), None, None, false, flags, None, &dir, &si, &mut pi)?;
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
        }
        Ok(())
    };
    run(CREATE_BREAKAWAY_FROM_JOB).or_else(|_: windows::core::Error| run(PROCESS_CREATION_FLAGS(0)))
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::time::Duration;

    use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX};
    use windows::Win32::System::Pipes::{CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
    use windows::Win32::System::Threading::CreateEventW;

    use crate::proto::{Event, Msg, Reply, Request};

    #[test]
    fn the_picker_can_answer_while_the_app_still_has_messages() {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::System::Threading::SetEvent;
        use windows::Win32::UI::WindowsAndMessaging::{KillTimer, MSG, PM_REMOVE, PeekMessageW, PostMessageW, SetTimer, WM_APP};

        thread_local! {
            static DONE: super::Handle = super::Handle(unsafe { CreateEventW(None, true, false, None) }.unwrap());
        }

        // The app asks for another turn just as the I/O completes.
        unsafe extern "system" fn ready(_: HWND, _: u32, id: usize, _: u32) {
            unsafe {
                let _ = KillTimer(None, id);
                let _ = PostMessageW(None, WM_APP, WPARAM(0), LPARAM(0));
                let _ = DONE.with(|event| SetEvent(event.0));
            }
        }

        assert_ne!(unsafe { SetTimer(None, 0, 10, Some(ready)) }, 0);
        assert_eq!(DONE.with(|event| super::pump_until(event.0, Some(Duration::from_secs(2)))), super::Wait::Done);
        let pending = unsafe { PeekMessageW(&mut MSG::default(), None, WM_APP, WM_APP, PM_REMOVE) };
        assert!(pending.as_bool(), "The app should still have its next message");
    }

    /// The dialog's end of a pipe of the test's own, as `pick` makes it.
    fn pipe(name: &str) -> (super::Handle, super::Handle) {
        let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        let open = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE;
        let pipe = unsafe { CreateNamedPipeW(&windows::core::HSTRING::from(name), open, mode, 1, 64 << 10, 64 << 10, 0, None) };
        assert!(!pipe.is_invalid());
        (super::Handle(pipe), super::Handle(unsafe { CreateEventW(None, true, false, None) }.unwrap()))
    }

    /// The picker's end: takes the request, says that its window is up, and picks one file. The pipe can be busy for a moment, with
    /// the client before it.
    fn answer(name: &str) {
        let mut f = (0..200)
            .find_map(|_| {
                std::fs::OpenOptions::new().read(true).write(true).open(name).map_err(|_| std::thread::sleep(Duration::from_millis(10))).ok()
            })
            .expect("the pipe takes the picker");
        let _: Request = crate::proto::read_msg(&mut f).unwrap();
        crate::proto::write_msg(&mut f, &Msg { ev: Event::Ready { hwnd: 7 }, ..Default::default() }).unwrap();
        let _: Reply = crate::proto::read_msg(&mut f).unwrap();
        crate::proto::write_msg(&mut f, &Msg { ev: Event::Accept { paths: vec![r"C:\a.txt".into()], drop: None }, ..Default::default() }).unwrap();
        let _: Reply = crate::proto::read_msg(&mut f).unwrap();
        f.flush().unwrap();
    }

    /// Issue 8092: something opened the pipe and closed it before WRFE came, and every app got Windows' own dialog.
    #[test]
    fn a_client_that_leaves_at_once_does_not_cost_the_picker() {
        for visitors in [0, 1, 3] {
            let name = format!(r"\\.\pipe\wrfe-pick-test-{}-{visitors}", std::process::id());
            let (pipe, event) = pipe(&name);
            let picker = std::thread::spawn({
                let name = name.clone();
                move || {
                    for _ in 0..visitors {
                        let _ = std::path::Path::new(&name).exists();
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    answer(&name);
                }
            });
            let (mut window, first) = super::converse(pipe, event, &Request::default(), |_| true).expect("the picker's answer");
            assert_eq!(first.ev, Event::Ready { hwnd: 7 }, "{visitors} before the picker");
            window.reply(&Reply::default()).unwrap();
            assert!(matches!(window.next().unwrap().ev, Event::Accept { paths, .. } if paths.len() == 1));
            window.reply(&Reply::default()).unwrap();
            picker.join().unwrap();
            assert_eq!(window.next(), Err(super::Broken::Gone));
        }
    }

    /// A program that is not WRFE still gets no request, first or later.
    #[test]
    fn another_program_on_the_pipe_ends_the_wait() {
        let name = format!(r"\\.\pipe\wrfe-pick-test-{}-other", std::process::id());
        let (pipe, event) = pipe(&name);
        let other = std::thread::spawn(move || {
            let f = std::fs::OpenOptions::new().read(true).write(true).open(&name).unwrap();
            std::thread::sleep(Duration::from_millis(200));
            drop(f);
        });
        assert!(super::converse(pipe, event, &Request::default(), |_| false).is_none());
        other.join().unwrap();
    }

    /// The same file through a junction is the same file; another file is not.
    #[test]
    fn a_path_through_a_junction_names_the_same_file() {
        let root = std::env::temp_dir().join(format!("rf-dialog-junction-{}", std::process::id()));
        let real = root.join("1.2.1");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("WRFE.exe"), b"x").unwrap();
        std::fs::write(real.join("other.exe"), b"y").unwrap();
        let link = root.join("current");
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&real).output().is_ok_and(|o| o.status.success());
        if made {
            assert!(super::same_file(&real.join("WRFE.exe"), &link.join("WRFE.exe")));
            assert!(!super::same_file(&real.join("other.exe"), &link.join("WRFE.exe")));
        }
        let _ = std::fs::remove_dir(&link);
        let _ = std::fs::remove_dir_all(&root);
        assert!(super::same_file(std::path::Path::new(r"C:\Windows\notepad.exe"), std::path::Path::new(r"\\?\c:\windows\NOTEPAD.EXE")));
    }
}

/// WRFE's window, up and talking.
pub struct Window {
    pipe: Handle,
    event: Handle,
    hwnd: isize,
}

impl Window {
    /// The next thing that happens in it. The time without a limit: the user takes as long as the user takes.
    pub fn next(&mut self) -> Result<Msg, Broken> {
        let hwnd = self.hwnd;
        self.read(Duration::from_secs(5), &mut |waited| {
            waited >= HUNG_AFTER && hwnd != 0 && unsafe { IsHungAppWindow(HWND(hwnd as *mut c_void)) }.as_bool()
        })
    }

    fn read(&mut self, slice: Duration, late: &mut dyn FnMut(Duration) -> bool) -> Result<Msg, Broken> {
        let mut len = [0u8; 4];
        io(self.pipe.0, self.event.0, &mut len, false, slice, late)?;
        let mut body = vec![0u8; u32::from_le_bytes(len).min(16 << 20) as usize];
        io(self.pipe.0, self.event.0, &mut body, false, slice, late)?;
        let msg: Msg = serde_json::from_slice(&body).map_err(|e| {
            crate::log(&format!("pick: a line this DLL does not understand: {e}"));
            Broken::Gone
        })?;
        if let Event::Ready { hwnd } = msg.ev {
            self.hwnd = hwnd;
        }
        Ok(msg)
    }

    pub fn reply(&mut self, r: &Reply) -> Result<(), Broken> {
        let mut message = Vec::new();
        crate::proto::write_msg(&mut message, r).map_err(|_| Broken::Gone)?;
        io(self.pipe.0, self.event.0, &mut message, true, Duration::from_secs(5), &mut |waited| waited >= HUNG_AFTER)
    }

    /// All is said: waits a moment for the window to be gone (WRFE closes its end then).
    pub fn let_go(mut self) {
        let _ = self.read(GOING, &mut |_| true);
    }
}

/// Starts WRFE and hands it the request: its window and the first thing it says. `None`: it can't be reached, or broke off (the caller
/// shows Windows' own window instead).
pub fn open(req: &Request) -> Option<(Window, Msg)> {
    static N: AtomicU32 = AtomicU32::new(0);
    let name = format!(r"\\.\pipe\wrfe-pick-{}-{}-{}", unsafe { GetCurrentProcessId() }, N.fetch_add(1, Ordering::Relaxed), unguessable());
    let Some(exe) = program() else {
        crate::log(&format!("pick: no WRFE.exe found from {}", own_dir().unwrap_or_default().display()));
        return None;
    };
    unsafe {
        let pipe = Handle(
            // (the first and only instance of the name, and not from another PC)
            CreateNamedPipeW(
                &HSTRING::from(name.as_str()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64 << 10,
                64 << 10,
                0,
                None,
            ),
        );
        if pipe.0.is_invalid() {
            crate::log("pick: no pipe");
            return None;
        }
        let event = Handle(CreateEventW(None, true, false, None).ok()?);
        // WRFE's window has to come to the front over this app
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Err(e) = start(&exe, &name) {
            crate::log(&format!("pick: can't start {}: {e}", exe.display()));
            return None;
        }
        // only WRFE itself may answer (another program that connected first could hand the app a forged answer)
        converse(pipe, event, req, |img| same_file(img, &exe))
    }
}

/// Waits for WRFE on `pipe`, hands it the request and takes the first thing it says. `ours`: whether a client's program is WRFE.
///
/// A client that connects and is gone at once is not the end: merely asking whether a path exists does that to a pipe, and the path
/// stands on a command line where anything that looks at new processes finds it. The pipe is made free again and WRFE, which is still
/// on its way, takes it.
fn converse(pipe: Handle, event: Handle, req: &Request, ours: impl Fn(&std::path::Path) -> bool) -> Option<(Window, Msg)> {
    let mut message = Vec::new();
    crate::proto::write_msg(&mut message, req).ok()?;
    let mut window = Window { pipe, event, hwnd: 0 };
    let mut deadline = Instant::now() + CONNECT_TIMEOUT;
    loop {
        let (p, ev) = (window.pipe.0, window.event.0);
        if !connect(p, ev, deadline.saturating_duration_since(Instant::now())) {
            return None;
        }
        let connected = Instant::now();
        match client_image(p) {
            Some(img) if ours(&img) => {}
            other => {
                crate::log(&format!("pick: the pipe's other end is not WRFE ({:?}); Windows' dialog instead", other));
                return None;
            }
        }
        let sent = io(p, ev, &mut message, true, WINDOW_TIMEOUT, &mut |_| true);
        match sent.and_then(|_| window.read(WINDOW_TIMEOUT, &mut |_| true)) {
            Ok(first) => return Some((window, first)),
            Err(Broken::Gone) if connected.elapsed() < LEFT_AT_ONCE => {}
            Err(e) => {
                crate::log(&format!("pick: WRFE took the request and gave no window ({e:?})"));
                return None;
            }
        }
        crate::log("pick: a client connected and left at once, waiting for the picker");
        deadline = deadline.min(connected + AFTER_ONE_LEFT);
        // (without this the pipe stays with the client that is gone, and nobody else can connect)
        if unsafe { DisconnectNamedPipe(p) }.is_err() {
            return None;
        }
    }
}

/// Waits until a client has opened `pipe`, dispatching the thread's messages meanwhile. False when none came within `limit`, or the
/// app quits.
fn connect(pipe: HANDLE, event: HANDLE, limit: Duration) -> bool {
    let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };
    match unsafe { ConnectNamedPipe(pipe, Some(&mut ov)) } {
        Ok(()) => true,
        Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => true,
        Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
            let came = pump_until(event, Some(limit)) == Wait::Done;
            if !came {
                crate::log("pick: WRFE didn't connect");
                // (the connect still holds `ov` on this stack, see `abandon`)
                abandon(pipe, &ov);
            }
            came
        }
        // a client that came and went before this call: `converse` finds it gone and waits for the next
        Err(e) => e.code() == ERROR_NO_DATA.to_hresult(),
    }
}
