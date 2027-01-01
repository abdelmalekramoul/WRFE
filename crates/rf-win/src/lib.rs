//! rf-win: Windows platform layer (fast enumeration, Shell COM, icons/thumbnails, file ops, watcher).
//!
//! Every function here may block (disk, network, shell extensions). Never call them on the UI thread.

pub mod accent;
pub mod bin_dirs;
pub mod desktop_dir;
mod hook_thread;
pub mod integrity;
pub mod popups;
pub mod programs;
pub mod regnotify;
pub mod sid;
pub mod system_dir;
pub mod window_owner;
pub mod activate;
pub mod appvolume;
pub mod tr;
pub mod userenv;
pub mod apppkg;
pub mod apps;
pub mod assoc_watch;
pub mod package;
pub mod datefmt;
pub mod helper;
pub mod share;
pub mod apps_direct;
pub mod bench;
pub mod cert;
pub mod clipboard;
pub mod collate;
pub mod vfiles;
pub mod complete;
pub mod ctxmenu;
pub mod extpin;
pub mod memory;
pub mod menu_theme;
pub mod menuskip;
pub mod default_fm;
pub mod design;
pub mod psd_thumb;
pub mod dc_thumb;
mod dng_exif;
pub mod embedded_thumb;
pub mod dialog_jump;
pub mod dialogs;
pub mod smart_app_control;
pub mod diskusage;
pub mod duplicates;
pub use rf_core::elf;
pub mod dnd;
pub mod lockers;
mod desktop_peek;
pub mod docs;
pub mod drives;
pub mod encoding;
pub mod engine_guard;
pub mod fastcopy;
pub mod fastdelete;
pub mod fastrecycle;
pub mod fileops;
pub mod foldersize;
pub mod everything;
pub mod sysparams;
pub mod overlays;
pub mod press_activate;
pub mod syncroots;
pub mod syncstatus;
pub mod git;
pub mod grant_access;
pub mod git_program;
pub mod wt_profiles;
/// The glass backdrop lives in its own crate (rf-glass) so the HyperTask add-on can use it without the rest of rf-win.
pub use rf_glass as glass;
mod double_ctrl;
pub mod hotkey;
pub mod hash;
pub mod indexer;
pub mod inputlang;
pub mod known;
pub mod libraries;
pub mod ftp;
pub mod remote;
pub mod sftp;
pub mod keys;
pub mod explorer_catch;
pub mod look;
pub mod listing;
pub mod localized;
pub mod nameindex;
pub mod netprobe;
pub mod organize;
pub mod osver;
pub mod vblank;
pub mod pkgverbs;
pub mod portable;
pub mod neighbours;
pub mod openrules;
pub mod openwith;
pub mod ownfolder;
pub mod picker_uia;
pub mod taskbar_pin;
pub mod taskbar_progress;
pub mod usn;
pub mod network;
pub mod pe;
pub mod security;
pub mod signature;
pub mod shell_switch;
/// Waking a packaged app that Windows left suspended, when no Explorer is the shell (issue 2279).
pub mod plm;
pub mod statepipe;
pub mod compat;
pub mod folder_custom;
pub mod fp_guard;
pub mod fileactions;
pub mod fileinfo;
pub mod journal;
pub mod editors;
pub mod jumplist;
pub mod wsearch;
pub mod preview_host;
pub mod props;
pub mod protected;
pub mod propcols;
pub mod recycle;
pub mod recycle_settings;
pub mod search;
pub mod runcmd;
pub mod runfind;
pub mod settingscat;
pub mod stdhandles;
pub mod shell;
pub mod shellfolder;
pub mod sysstatus;
pub mod junction;
pub mod shortcut;
pub mod internet_shortcut;
pub mod app_icon;
pub mod convert;
pub mod convert_audio;
pub mod convert_video;
pub mod convert_documents;
pub mod device_eject;
pub mod scrollbars;
pub mod sendto;
pub mod single_instance;
pub mod handover;
pub mod shell_window;
pub mod sta;
pub mod stayup;
pub mod holders;
pub mod removal;
pub mod pane_picture;
pub mod rotate;
pub mod text_mask;
pub mod thumb_disk;
mod thumb_limit;
pub mod thumbs;
pub mod tray;
pub mod watch;
pub mod window;
pub mod volume;
pub mod tasklist;
pub mod teracopy;
// (not called `notify`: that is the name of a crate this one uses)
pub mod sound;
pub mod tree_watch;
pub mod ui_watch;
pub mod wide;

/// Held by tests that measure short times and by tests that load every core (the glass tests, now in rf-glass's own test binary,
/// drew with the software renderer, which uses them all), so the two kinds never run at the same moment: with both in one parallel run the keyboard hook's "under one
/// millisecond" test failed in half of the runs.
#[cfg(test)]
pub(crate) static TEST_QUIET: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub use drives::{Drive, DriveKind, list_drives};
pub use known::{KnownFolder, known_folders};
pub use listing::{ListError, has_subfolder, list_dir, stat_entry};

/// Milliseconds since this process was created (start-up timing).
pub fn process_age_ms() -> u64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut created, mut a, mut b, mut c) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe {
        if GetProcessTimes(GetCurrentProcess(), &mut created, &mut a, &mut b, &mut c).is_err() {
            return 0;
        }
        let now = GetSystemTimePreciseAsFileTime();
        let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
        t(now).saturating_sub(t(created)) / 10_000
    }
}

/// Loads one of Windows' own DLLs from System32 and nowhere else. By a bare name Windows looks beside our program first, and a DLL
/// put there under that name would run inside WRFE.
///
/// # Safety
/// As `LoadLibraryW`: the DLL's start code runs.
pub(crate) unsafe fn load_system_dll(name: windows::core::PCWSTR) -> windows::core::Result<windows::Win32::Foundation::HMODULE> {
    use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn windows_own_dlls_load_and_their_calls_are_found() {
        use windows::Win32::System::LibraryLoader::GetProcAddress;
        use windows::core::{s, w};
        unsafe {
            let mpr = super::load_system_dll(w!("mpr.dll")).unwrap();
            assert!(GetProcAddress(mpr, s!("WNetRestoreSingleConnectionW")).is_some());
            let power = super::load_system_dll(w!("powrprof.dll")).unwrap();
            assert!(GetProcAddress(power, s!("PowerGetEffectiveOverlayScheme")).is_some());
            assert!(super::load_system_dll(w!("rf-no-such-library.dll")).is_err());
        }
    }
}
