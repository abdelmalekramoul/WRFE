//! rustyfiles ve DirectLook'un ortak kodu; iki program da bu kütüphaneyi kullanır.

#[cfg(target_os = "linux")]
extern crate rf_linux as rf_win;
// the t! macro for the whole crate (it lives in rf-i18n): bare `t!` and `use crate::t;` both reach it
pub(crate) use rf_i18n::t;
mod actions;
mod about;
mod typeahead;
mod quiet;
mod wrfe_link;
mod state_api;
mod convert_audio;
mod convert_cli;
mod copy_cli;
mod convert_defaults;
mod convert_ring;
mod convert_table;
mod convert_video;
#[cfg(windows)]
mod convert_video_helper;
mod convert_documents;
mod aliases;
mod app_icon;
mod background;
mod background_picture;
mod cut_marks;
#[cfg(windows)]
mod fast_start;
mod brand;
mod ui_font;
mod settings_bundle;
mod settings_transfer;
mod archive_dialog;
mod archive_edits;
mod archive_collision;
mod new_folders;
mod tc_confirm;
mod archive_view;
mod bookmarks;
mod bulk_rename;
mod calc;
mod command_palette;
mod conflict_dialog;
mod ctx_menu;
mod nav_anim;
mod disk_dupes;
mod disk_usage;
mod fluent_menu;
mod flyout;
#[cfg(windows)]
mod glass;
#[cfg(windows)]
mod glass_watch;
mod liquid;
mod layout_panel;
mod git_ui;
mod prompt;
mod text_menu;
mod hover_tip;
mod prop_chooser;
mod hash_panel;
mod i18n;
// the English table is compiled in rf-i18n; rf-app's tests read it here
#[cfg(test)]
pub(crate) use rf_i18n::i18n_en;
mod folder_history;
mod folder_view;
mod icons;
mod icon_theme;
mod keymap_editor;
mod last_window;
mod launch_prefetch;
mod logfile;
mod layouts;
pub mod look;
mod image_cache;
mod flip_tiles;
mod projects;
mod sound_helper;
mod sound_tiles;
mod sound_waves;
#[cfg(windows)]
mod f3d;
#[cfg(windows)]
pub mod video_thumb;
#[cfg(windows)]
mod video_thumb_helper;
mod open_rules_page;
mod ops;
mod multi_rename;
mod organizer;
#[cfg(windows)]
mod picker;
mod nav_touch;
mod ui_stall;
mod network_menu;
mod settings_find;
mod places;
mod restart_windows;
mod settings;
mod sidebar_groups;
#[cfg(windows)]
mod shellless;
mod ftp_ask;
mod sftp_ask;
#[cfg(windows)]
mod shell_view;
mod shell_address;
mod select_box;
mod settings_nav;
mod settings_cards;
mod settings_changed;
mod settings_keys;
mod settings_overview;
mod settings_related;
mod settings_reset;
mod settings_search;
mod settings_spec;
mod spring_load;
mod notices;
mod settings_view;
mod share;
#[cfg(windows)]
mod taskbar_pin;
mod shelf_view;
mod status_center;
#[cfg(windows)]
mod dialog_jump;
mod transfer_view;
mod tags;
mod undo;
mod preview;
mod preview_trace;
mod program_launch;
mod properties_view;
mod quick_commands;
mod quick_jump;
mod quick_search;
mod quicklook;
mod recent_tab_list;
mod retry;
mod glass_preset;
mod run_names;
mod settings_rows;
mod search_kinds;
mod hotkey_field;
mod recycle_groups;
mod recycle_settings_view;
mod recycle_text;
mod recycle_view;
mod rtl;
pub(crate) mod toolbar_layout;
mod theme;
mod themes;
mod theme_bundle;
mod thumb_cache;
mod workspace;

use crate::settings::SettingsExt as _;
use std::path::PathBuf;

use gpui::*;
use rf_core::Location;

use crate::workspace::Workspace;

/// Restores the window on its original display, even when displays use different scales.
fn restored_bounds(cx: &App) -> Option<(WindowBounds, Option<DisplayId>)> {
    let prefs = cx.global::<settings::Settings>();
    saved_bounds(prefs.window?, prefs.window_display.as_ref(), cx)
}

/// Where a window saved at `values` (x, y, width, height, maximized) on `display` opens.
fn saved_bounds(values: [f32; 5], display: Option<&(String, [f32; 2])>, cx: &App) -> Option<(WindowBounds, Option<DisplayId>)> {
    let [x, y, w, h, max] = values;
    if !values.iter().all(|v| v.is_finite()) || w < 500. || h < 350. {
        return None;
    }
    let mut b = Bounds::new(point(px(x), px(y)), size(px(w), px(h)));
    let display = if let Some((key, [dx, dy])) = display {
        let saved = cx.displays().into_iter().find(|d| d.uuid().is_ok_and(|id| id.to_string() == *key));
        if let Some(d) = saved.as_ref().cloned().or_else(|| cx.primary_display()) {
            let origin = saved.filter(|_| dx.is_finite() && dy.is_finite())
                .map(|d| d.bounds().origin + point(px(*dx), px(*dy)));
            b = fit_window_bounds(b.size, origin, d.visible_bounds());
            Some(d.id())
        } else {
            None
        }
    } else {
        b = on_primary(b.size, cx);
        None
    };
    Some((if max > 0.5 { WindowBounds::Maximized(b) } else { WindowBounds::Windowed(b) }, display))
}

/// A window of `want` size in the middle of the main display's free area, made smaller when the display is smaller.
///
/// WHY (issue 176: "the RustyFiles window can only be resized from the top"): the first window was 1280 x 800 whatever the screen,
/// so on a 1366 x 768 screen (or a larger one at a larger scale) its edges lay beyond the screen and under the taskbar, where they
/// cannot be grabbed.
fn on_primary(want: Size<Pixels>, cx: &App) -> Bounds<Pixels> {
    match cx.primary_display() {
        Some(d) => fit_window_bounds(want, None, d.visible_bounds()),
        None => Bounds::centered(None, want, cx),
    }
}

/// Where a new main window goes while others are open: on the display of the active one (else the last one opened), maximized when
/// it is, else at its size one step down and right, as Explorer does. Issue 2339: it opened at 1280 x 800 on the main display.
fn like_open_window(cx: &mut App) -> Option<(WindowBounds, Option<DisplayId>)> {
    let mains = workspace::main_windows(cx);
    let from = cx.active_window().filter(|w| mains.iter().any(|m| m.window_id() == w.window_id())).or_else(|| mains.last().copied())?;
    let (bounds, display) = from.update(cx, |_, window, cx| (window.window_bounds(), window.display(cx))).ok()?;
    let area = display.as_ref().map(|d| d.visible_bounds());
    Some((next_window_bounds(bounds, area), display.map(|d| d.id())))
}

/// The cascade step of [`like_open_window`].
const CASCADE: f32 = 32.;

fn next_window_bounds(of: WindowBounds, area: Option<Bounds<Pixels>>) -> WindowBounds {
    let step = |b: Bounds<Pixels>| {
        let next = Bounds::new(b.origin + point(px(CASCADE), px(CASCADE)), b.size);
        match area {
            // past the free area's right or bottom edge: back to its top left corner, as a cascade does
            Some(a) if next.origin.x + next.size.width > a.origin.x + a.size.width || next.origin.y + next.size.height > a.origin.y + a.size.height => {
                fit_window_bounds(b.size, Some(a.origin), a)
            }
            _ => next,
        }
    };
    match of {
        // (its restore size steps too, for when it is restored)
        WindowBounds::Maximized(b) => WindowBounds::Maximized(step(b)),
        WindowBounds::Windowed(b) | WindowBounds::Fullscreen(b) => WindowBounds::Windowed(step(b)),
    }
}

fn fit_window_bounds(size: Size<Pixels>, origin: Option<Point<Pixels>>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let size = gpui::size(size.width.min(area.size.width), size.height.min(area.size.height));
    let center = area.center() - point(size.width / 2., size.height / 2.);
    let origin = origin.filter(|&p| area.contains(&Bounds::new(p, size).center())).unwrap_or(center);
    Bounds::new(origin, size)
}

#[cfg(test)]
mod placement_tests {
    use super::{fit_window_bounds, next_window_bounds};
    use gpui::{Bounds, WindowBounds, point, px, size};

    #[test]
    fn a_new_window_takes_the_open_ones_state_one_step_down() {
        let area = Bounds::new(point(px(1920.), px(0.)), size(px(1920.), px(1040.)));
        let b = Bounds::new(point(px(2000.), px(100.)), size(px(1000.), px(700.)));
        let stepped = Bounds::new(point(px(2032.), px(132.)), b.size);
        // maximized stays maximized, on that display
        assert_eq!(next_window_bounds(WindowBounds::Maximized(b), Some(area)), WindowBounds::Maximized(stepped));
        assert_eq!(next_window_bounds(WindowBounds::Windowed(b), Some(area)), WindowBounds::Windowed(stepped));
        // a step past the bottom right starts again at the top left of the free area
        let low = Bounds::new(point(px(2800.), px(330.)), b.size);
        assert_eq!(next_window_bounds(WindowBounds::Windowed(low), Some(area)), WindowBounds::Windowed(Bounds::new(area.origin, b.size)));
    }

    #[test]
    fn restores_negative_coordinates_and_centers_on_the_fallback_screen() {
        let secondary = Bounds::new(point(px(-1920.), px(0.)), size(px(1920.), px(1040.)));
        let original = Bounds::new(point(px(-1750.), px(40.)), size(px(1000.), px(700.)));
        assert_eq!(fit_window_bounds(original.size, Some(original.origin), secondary), original);
        let primary = Bounds::new(point(px(0.), px(0.)), size(px(1280.), px(720.)));
        let centered = fit_window_bounds(original.size, None, primary);
        assert_eq!(centered.center(), primary.center());
        assert_eq!(centered.size, original.size);
    }
}

/// Panics are written to %APPDATA%\rustyfiles\crash.log (the app has no console in release).
pub(crate) fn install_panic_log() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        rf_win::handover::trace("panic (see crash.log)");
        if let Some(dir) = crate::settings::app_dir() {
            let _ = std::fs::create_dir_all(&dir);
            let bt = std::backtrace::Backtrace::force_capture();
            let line = format!(
                "[{}] {info}\n{bt}\n\n",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
            );
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("crash.log")) {
                let _ = f.write_all(line.as_bytes());
            }
        }
        // (the shell host's process also says it in the log, where the other exit reasons are)
        prev(info);
        // (the process ends after this, and with it the thread that writes the log)
        logfile::flush();
    }));
}

/// Whether rustyfiles is registered as the default file manager (HKCU).
pub static DEFAULT_FM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// rustyfiles answers other apps' Open/Save dialogs (registry state, read off the UI thread).
pub static FILE_DIALOGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Opens a rustyfiles window. `start = None` restores the session (first window) or opens Home.
pub fn open_main_window(
    start: Option<Location>,
    ipc: Option<futures::channel::mpsc::UnboundedReceiver<String>>,
    bounds: Option<WindowBounds>,
    cx: &mut App,
) {
    open_main_window_made(start, ipc, bounds, cx);
}

/// [`open_main_window`], saying whether the window was made (a second launch waits for that answer: see `rf_win::handover`).
pub fn open_main_window_made(
    start: Option<Location>,
    ipc: Option<futures::channel::mpsc::UnboundedReceiver<String>>,
    bounds: Option<WindowBounds>,
    cx: &mut App,
) -> bool {
    let made = open_main_window_handle(start.into(), ipc, bounds, cx).is_some();
    // (on Linux a window Wayland could not draw may be on its way through Xwayland: see `xwayland`)
    #[cfg(target_os = "linux")]
    let made = made || xwayland::switching();
    made
}

/// Opens a window that was open before a restart. False when it could not be made.
pub(crate) fn open_saved_window(saved: restart_windows::SavedWindow, cx: &mut App) -> bool {
    open_main_window_handle(workspace::WindowStart::Saved(saved), None, None, cx).is_some()
}

/// A new main window for a key the running program caught itself (Win+E while rustyfiles is the default file manager), brought to
/// the front.
///
/// A window opened like that is opened by a program that is NOT in front (it may be minimized, or behind another program), and
/// Windows then shows the window without giving it the keyboard: it opened behind what was in front, and Win+E seemed to do
/// nothing (issue 367: "when an instance is already open, pressing Win + E spawns an additional window without giving it focus").
/// A second process started by Explorer does not have this trouble: it hands its right to come forward to the first
/// (`rf_win::handover`). Here the window is taken to the front with the sequence the Dock's window switcher uses
/// (`rf_win::switcher::activate`): the plain call, then the thread-input route, and a flash of its taskbar button when Windows
/// still refuses. No key is sent.
pub fn open_main_window_in_front(start: Option<Location>, cx: &mut App) -> Option<rf_win::switcher::activate::Outcome> {
    open_main_window_in_front_at(start, None, cx)
}

/// [`open_main_window_in_front`] at explicit `bounds` (issue 658: "Open in New Window" from Save/Open
/// modals and workspace actions must transfer both Win32 foreground and GPUI focus to the new window).
pub fn open_main_window_in_front_at(
    start: Option<Location>,
    bounds: Option<WindowBounds>,
    cx: &mut App,
) -> Option<rf_win::switcher::activate::Outcome> {
    open_main_window_in_front_with_start(start.into(), bounds, cx)
}

fn open_main_window_in_front_with_start(
    start: workspace::WindowStart,
    bounds: Option<WindowBounds>,
    cx: &mut App,
) -> Option<rf_win::switcher::activate::Outcome> {
    let (handle, ws) = open_main_window_handle(start, None, bounds, cx)?;
    if cfg!(target_os = "linux") {
        // Linux has no Win32 HWND (hwnd_of is 0): returning None here made the second launch's hand-over
        // answer "no" even though this window had just opened. The sender then retried and started its
        // own instance, opening several windows. Raise this window with GPUI instead and report success.
        let _ = handle.update(cx, |_, window, _| {
            window.activate_window();
            window.on_next_frame(move |window, cx| ws.update(cx, |ws, cx| ws.focus_active(window, cx)));
        });
        return Some(rf_win::switcher::activate::Outcome::Gone);
    }
    let hwnd = handle.update(cx, |_, window, _| look::window::hwnd_of(window)).ok().filter(|h| *h != 0)?;
    let outcome = rf_win::switcher::activate::activate(&mut rf_win::switcher::activate::Win32Ops, hwnd);
    let _ = handle.update(cx, |_, window, _| {
        let ws = ws.clone();
        // Once the first frame draws (and any closing context-menu popup finishes destroying on the
        // next loop turn), ensure the new window keeps foreground if our app still owns it and focus
        // its active folder view so keyboard input works right away.
        window.on_next_frame(move |window, cx| {
            let hwnd = look::window::hwnd_of(window);
            if hwnd != 0 && !rf_win::window::is_foreground(hwnd) && rf_win::window::app_in_front() {
                rf_win::switcher::activate::activate(&mut rf_win::switcher::activate::Win32Ops, hwnd);
            }
            ws.update(cx, |ws, cx| ws.focus_active(window, cx));
        });
    });
    Some(outcome)
}

/// Starts main-process background services (Explorer window catch, state pipe, organizer)
/// once for the primary single-instance process. Idempotent: safe to call both at startup and when a `--pick` /
/// `--quick-search` primary process later opens a main window or stays in the notification area.
pub(crate) fn activate_main_services(cx: &mut App) {
    if !background::try_activate_main_services() {
        return;
    }
    let s = cx.global::<settings::Settings>().clone();
    log::info!("main services activated (catch_explorer_windows={})", s.catch_explorer_windows);
    background::sync_explorer_catch(s.catch_explorer_windows);
    if std::env::var_os("RUSTYFILES_CONFIG_DIR").is_none() || std::env::var_os("RUSTYFILES_STATE_API").is_some() {
        state_api::apply(s.state_api, cx);
    }
    // the folder organizer's watchers (only if a rule runs by itself); not in helper processes
    organizer::init(cx);
    #[cfg(windows)]
    cx.background_spawn(async { ctx_menu::find_bridge() }).detach();
    // (once the sign-in is over; never from a test copy, whose settings are not the user's)
    #[cfg(windows)]
    if std::env::var_os("RUSTYFILES_CONFIG_DIR").is_none() && std::env::var_os("RUSTYFILES_MULTI_INSTANCE").is_none() {
        let later = cx.background_executor().timer(std::time::Duration::from_secs(90));
        cx.background_spawn(async move {
            later.await;
            if let Ok(exe) = std::env::current_exe() {
                rf_win::dialogs::repair_sign_in_task(&rf_win::package::launch_path(&exe));
            }
        })
        .detach();
    }
}

fn open_main_window_handle(
    start: workspace::WindowStart,
    ipc: Option<futures::channel::mpsc::UnboundedReceiver<String>>,
    bounds: Option<WindowBounds>,
    cx: &mut App,
) -> Option<(AnyWindowHandle, Entity<Workspace>)> {
    // (a window asked for meanwhile would open on no display server at all and draw nothing)
    #[cfg(target_os = "linux")]
    if xwayland::switching() {
        return None;
    }
    #[cfg(target_os = "linux")]
    let again = ipc.is_none().then(|| (start.clone(), bounds));
    let no_session = matches!(start, workspace::WindowStart::WithoutSession);
    // (the glass's graphics device is made while the window is: it is most of what a window with the glass waits for)
    if settings::glass_available() && cx.global::<settings::Settings>().backdrop_in_use() == settings::BackdropPref::Glass {
        rf_win::glass::warm();
    }
    activate_main_services(cx);
    let (bounds, display_id) = match bounds {
        Some(bounds) => (bounds, None),
        None => {
            // (a window from before a restart goes back to its own place, also beside the ones that are back already)
            let own = match &start {
                workspace::WindowStart::Saved(w) => w.bounds.and_then(|b| saved_bounds(b, w.display.as_ref(), cx)),
                _ => None,
            };
            let placed = own.or_else(|| if workspace::any_main_window(cx) { like_open_window(cx) } else { restored_bounds(cx) });
            placed.unwrap_or_else(|| (WindowBounds::Windowed(on_primary(size(px(1280.), px(800.)), cx)), None))
        }
    };
    let options = gpui::WindowOptions {
        window_bounds: Some(bounds),
        display_id,
        window_min_size: Some(size(px(MAIN_WINDOW_MIN_SIZE.0), px(MAIN_WINDOW_MIN_SIZE.1))),
        window_background: crate::theme::window_material(WindowBackgroundAppearance::MicaBackdrop),
        #[cfg(target_os = "linux")]
        app_id: Some(about::window_app_id().into()),
        ..rf_ui::title_bar::window_options()
    };
    match rf_ui::root::open(options, cx, move |window, cx| {
        // Pickers also create a Workspace, but only a main window can answer the Dock's File Explorer button (6700).
        #[cfg(windows)]
        rf_win::window::mark_file_manager(look::window::hwnd_of(window));
        cx.new(|cx| Workspace::new(start, ipc, window, cx))
    }) {
        Ok((handle, ws)) => {
            app_icon::on_window_opened(cx);
            Some((handle, ws))
        }
        Err(e) => {
            log::error!("open window: {e:#}");
            rf_win::handover::trace("open window: failed");
            // Wayland without a Vulkan driver: the same window through Xwayland
            #[cfg(target_os = "linux")]
            if let Some((start, bounds)) = again {
                xwayland::open_on_x11(start, bounds, cx);
            }
            None
        }
    }
}

#[cfg(target_os = "windows")]
const MAIN_WINDOW_MIN_SIZE: (f32, f32) = (320., 240.);

#[cfg(not(target_os = "windows"))]
const MAIN_WINDOW_MIN_SIZE: (f32, f32) = (720., 420.);

#[cfg(all(test, target_os = "windows"))]
mod main_window_min_size_tests {
    use super::MAIN_WINDOW_MIN_SIZE;

    #[test]
    fn narrow_columns_and_half_height_zones_fit_at_both_monitor_scales() {
        let (minimum_width, minimum_height) = MAIN_WINDOW_MIN_SIZE;
        assert!(minimum_width <= 330.);
        for (width_px, height_px, dpi_scale) in [(3200., 1840., 2.), (1920., 980., 1.25)] {
            assert!(minimum_width * dpi_scale <= width_px / 4.);
            assert!(minimum_height * dpi_scale <= height_px / 2.);
        }
    }
}

/// Copy/move/delete operations under way (an app or file the quick search is still starting counts as running work).
fn running_work(cx: &App) -> usize {
    cx.try_global::<status_center::OpsGlobal>().map_or(0, |g| g.0.read(cx).running()) + quick_search::launching()
}

/// Quits now, or once running copy/move/delete operations finish (closing the window must not
/// cut a copy in half). A window opened meanwhile (second launch) cancels the quit.
pub(crate) fn quit_when_idle(cx: &mut App) {
    if running_work(cx) == 0 {
        save_and_quit(cx);
        return;
    }
    cx.spawn(async move |cx| loop {
        cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
        let done = cx.update(|cx| {
            if workspace::any_main_window(cx) {
                return Some(false);
            }
            (running_work(cx) == 0).then_some(true)
        });
        match done {
            Some(true) => {
                cx.update(save_and_quit);
                break;
            }
            Some(false) => break,
            None => {}
        }
    })
    .detach();
}

/// The session/placement save on window close runs on a helper thread; write once more here,
/// synchronously, so quitting cannot cut it off (a small file, only at exit).
fn save_and_quit(cx: &mut App) {
    // The quit and a second launch's request meet here (GitHub issue 15): a request that was taken and is not acted on yet stops the
    // quit (it opens a window, and that keeps the process); once the quit goes ahead, requests are refused with `leaving` and the
    // second launch shows its folder itself. Without this a folder opened while the app was quitting was forwarded to a process
    // that closed the window it opened, or that never looked at it.
    if !rf_win::handover::GATE.try_leave() {
        rf_win::handover::trace("quit: held back, a request is in flight");
        return;
    }
    rf_win::handover::trace("quit: leaving, requests are refused from now on");
    // Windows that never went through `on_window_should_close` (restart, `quit_all`, a quit deferred by
    // `quit_when_idle`) are still on screen for the settings save and the indexer's shutdown below
    // (up to 2 s on this thread). Hide them now, after the gate: a held-back quit must not hide a
    // window it is keeping (issue 3699).
    workspace::hide_all_windows(cx);
    cx.global::<settings::Settings>().clone().save();
    // the search index keeps its place in the change journal (or its changes): the next start
    // then catches up instead of walking the drives; bounded, quitting must not hang on it
    let (tx, rx) = std::sync::mpsc::channel();
    // DirectLook leaves with rustyfiles unless it has work of its own (issue 440: it stayed, idle, holding 200 MB)
    let look_leaves = !background::one_shot() && !look::config::LookSettings::load().stays_alone();
    std::thread::spawn(move || {
        if look_leaves {
            rf_win::single_instance::send_to(&look::ipc::app_name(), &look::ipc::Msg::Quit.encode());
        }
        rf_win::indexer::stop();
        let _ = tx.send(());
    });
    // (kept on the UI thread and before the process ends on purpose: the index must be at rest when the next process opens it, and
    // a launch meanwhile is told `leaving` and waits for the mutex; the trace gives the real time of this wait)
    let stopped = rx.recv_timeout(std::time::Duration::from_secs(2)).is_ok();
    rf_win::handover::trace(&format!("quit: index stopped {}, ending", if stopped { "in time" } else { "late (2 s limit)" }));
    cx.quit();
}

/// After an eject that failed: what rustyfiles' own processes hold open on the drive, into the log (`rf_win::holders`, issue 622:
/// "the drive is in use" through three versions, with nothing saying by what). On a thread of its own, so that neither the
/// interface nor the eject waits for it.
pub(crate) fn log_drive_holders(letter: char) {
    let _ = std::thread::Builder::new().name("drive-holders".into()).spawn(move || {
        let held = rf_win::holders::own_handles_on(letter);
        if held.is_empty() {
            log::warn!("{letter}: none of rustyfiles' own processes holds a file open on it: another program does");
        }
        for line in held {
            log::warn!("{letter}: held open by {line}");
        }
    });
}

/// The variable a restarted rustyfiles is started with: the process id of the one that is ending (see [`restart`]).
const AFTER_EXIT_ENV: &str = "RUSTYFILES_AFTER_EXIT";

/// Restarts rustyfiles: DirectLook and the dock are asked to stop, a new rustyfiles is started that waits for this one to end, and
/// this one quits the usual way (settings and session written). The new one opens the windows that were open and brings the dock and
/// DirectLook back as the settings say. WHY (after a morning where the dock came up empty): there was no way to start everything afresh short of ending the processes by
/// hand. Ctrl+Alt+Shift+R and the command palette.
pub(crate) fn restart(cx: &mut App) {
    let Ok(me) = std::env::current_exe() else { return };
    let pid = std::process::id().to_string();
    std::thread::spawn(move || {
        rf_win::single_instance::send_to(&look::ipc::app_name(), &look::ipc::Msg::Quit.encode());
        // (no folder: the new process opens the last session; its working directory is never the installation folder)
        let dir = std::env::temp_dir();
        if let Err(e) = std::process::Command::new(&me).env(AFTER_EXIT_ENV, &pid).current_dir(dir).spawn() {
            log::warn!("restart: the new rustyfiles did not start: {e}");
        }
    });
    // (give the stops their moment, then quit; the new process waits for this one to be gone)
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(600)).await;
        cx.update(|cx| {
            rf_win::handover::GATE.leave_now();
            workspace::save_all_sessions(cx);
            restart_windows::remember(cx);
            save_and_quit(cx)
        });
    })
    .detach();
}

/// A restarted rustyfiles: waits (up to ten seconds) for the one that started it to end, so that it does not hand its start to
/// that one as a second launch does.
fn wait_for_the_old_one() {
    let Some(pid) = std::env::var(AFTER_EXIT_ENV).ok().and_then(|p| p.trim().parse::<u32>().ok()) else { return };
    // (not inherited by what this process starts)
    unsafe { std::env::remove_var(AFTER_EXIT_ENV) };
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
        // SAFETY: a handle to wait on, closed right after
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                let _ = WaitForSingleObject(h, 10_000);
                let _ = windows::Win32::Foundation::CloseHandle(h);
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
}

/// A path as an argument or a launch message carries it, without the spaces and quotes around it. Only plain spaces go: `str::trim`
/// also takes the no-break space, and a folder named with nothing but that one (Alt+255, a folder "without a name" on the desktop)
/// lost its whole name, so the folder above it opened. Windows allows no plain space at the end of a name.
pub(crate) fn trim_arg(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_ascii_whitespace()).trim_matches('"')
}

/// What an argument list asks for when it is nothing but one folder written in full (`D:\Photos`, `\\nas\share`): the text a running
/// instance is sent for it. Anything else (options, Explorer's `/select,`, shell names, several folders, a relative path) is
/// `None`, and the whole start-up decides. Pure.
fn plain_folder_launch(args: &[String]) -> Option<String> {
    let [arg] = args else { return None };
    let path = trim_arg(arg);
    let b = path.as_bytes();
    let in_full = (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')) || path.starts_with(r"\\");
    // (`\\?\` and `\\.\` name devices and namespaces, not folders to open from here)
    let device = path.starts_with(r"\\?\") || path.starts_with(r"\\.\");
    (in_full && !device).then(|| path.to_string())
}

/// A folder or file named on the command line as a full path. A relative name (`.`, `..`, `Photos`) is read from the
/// folder this launch ran in, here, before it can be handed to the running window: that window has a folder of its
/// own, so a relative name sent there opens the wrong place or nothing (issue 5696). Options, shell names and
/// addresses with a colon are not paths and pass through. Pure.
fn launch_arg_path(arg: &str, cwd: Option<&std::path::Path>) -> String {
    if arg.is_empty() || arg.contains(':') || arg.starts_with('/') || arg.starts_with('\\') || arg.starts_with('-') || !std::path::Path::new(arg).is_relative() {
        return arg.to_string();
    }
    let Some(cwd) = cwd else { return arg.to_string() };
    let mut full = cwd.to_path_buf();
    for part in std::path::Path::new(arg).components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                let _ = full.pop();
            }
            std::path::Component::Normal(name) => full.push(name),
            _ => return arg.to_string(),
        }
    }
    full.to_string_lossy().into_owned()
}

/// `launch_arg_path` read from this launch's own folder, with the folders' own names.
fn full_launch_path(arg: &str) -> String {
    in_own_names(launch_arg_path(arg, std::env::current_dir().ok().as_deref()))
}

/// A path another program hands over in its short form (`C:\WORK\AAAAAA~1`), written with the items' own names: programs that cannot
/// go past 260 characters pass a deep folder that way, and the address bar then showed the short names (issue 6224). Asks the disk,
/// only about a path with a `~`, and with a limit: a share that does not answer keeps the path as it came.
fn in_own_names(path: String) -> String {
    let b = path.as_bytes();
    let full = path.starts_with(r"\\") || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':');
    if !full || !path.contains('~') {
        return path;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let short = PathBuf::from(&path);
    std::thread::spawn(move || {
        let _ = tx.send(rf_win::wide::long_names(&[short]).remove(0));
    });
    match rx.recv_timeout(std::time::Duration::from_secs(2)) {
        Ok(long) => long.to_string_lossy().into_owned(),
        Err(_) => path,
    }
}

#[cfg(all(test, windows))]
mod own_names_tests {
    use super::in_own_names;

    /// Issue 6224: a program that handed over `AAAAAA~1` got a window whose address bar said just that.
    #[test]
    fn a_short_path_opens_under_the_folders_own_names() {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        let dir = std::env::temp_dir().join(format!("rf-own-names-{}", std::process::id()));
        let deep = dir.join("a folder with a long name").join("another one inside it");
        std::fs::create_dir_all(&deep).unwrap();
        let wide: Vec<u16> = deep.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut buf = vec![0u16; 1024];
        // SAFETY: `wide` is NUL-terminated and the buffer is as long as it is said to be.
        let n = unsafe { windows::Win32::Storage::FileSystem::GetShortPathNameW(windows::core::PCWSTR(wide.as_ptr()), Some(&mut buf)) } as usize;
        let short = std::ffi::OsString::from_wide(&buf[..n]).to_string_lossy().into_owned();
        // (a volume can be set not to make short names: nothing to test there)
        if short.contains('~') {
            let long = in_own_names(short);
            assert!(long.ends_with(r"\a folder with a long name\another one inside it"), "{long}");
        }
        let _ = std::fs::remove_dir_all(&dir);
        for as_it_is in [r"C:\no such folder here\AAAAAA~1", "~", "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", r"D:\Photos"] {
            assert_eq!(in_own_names(as_it_is.to_string()), as_it_is);
        }
    }
}

/// Whether a plain folder launch is handed to the running instance before the rest of the start-up: the settings, logging, the
/// registry upkeep and the other things this process would do only to end a moment later. Not when a copy is started for a test
/// (`RUSTYFILES_MULTI_INSTANCE`), when rustyfiles is the default file manager (the shell then names a file to select a moment after
/// the folder, and this process waits for that: see `shell_select` in `main`), or when the path is a file (it goes to Explorer or
/// opens as an archive: the full start-up decides). A path that did not answer in time counts as a folder, as it does there. Pure.
fn hands_over_early(multi_instance: bool, default_file_manager: bool, is_dir: Option<bool>) -> bool {
    !multi_instance && !default_file_manager && is_dir != Some(false)
}

/// The early hand-over of a launch that is one plain folder: true when the running instance has it and this process is done. False
/// leaves everything to the rest of `main`, which asks again in the same way (nobody ran: this process becomes the first instance
/// there, with its guard).
fn early_handover() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(message) = plain_folder_launch(&args).map(in_own_names) else { return false };
    let multi = std::env::var_os("RUSTYFILES_MULTI_INSTANCE").is_some();
    let default_file_manager = !multi && rf_win::default_fm::is_enabled(rf_win::default_fm::CLASSES);
    let is_dir = if multi || default_file_manager { None } else { is_dir_bounded(PathBuf::from(&message), std::time::Duration::from_secs(2)) };
    if !hands_over_early(multi, default_file_manager, is_dir) {
        return false;
    }
    // (a running copy that cannot be reached from here is dealt with where it always was)
    if rf_win::single_instance::runs_elevated_elsewhere(&rf_win::single_instance::instance_name()) {
        return false;
    }
    matches!(rf_win::handover::acquire(&message), rf_win::single_instance::Role::Forwarded)
}

#[cfg(test)]
mod early_handover_tests {
    use super::{hands_over_early, launch_arg_path, plain_folder_launch};

    fn one(a: &str) -> Vec<String> {
        vec![a.to_string()]
    }

    #[test]
    fn only_one_folder_in_full_is_a_plain_launch() {
        assert_eq!(plain_folder_launch(&one(r"D:\Photos")).as_deref(), Some(r"D:\Photos"));
        assert_eq!(plain_folder_launch(&one(r#""D:\My Photos\""#)).as_deref(), Some(r"D:\My Photos\"));
        assert_eq!(plain_folder_launch(&one("E:/")).as_deref(), Some("E:/"));
        // (a name of one no-break space keeps it)
        assert_eq!(plain_folder_launch(&one("\"D:\\Desktop\\\u{a0}\" ")).as_deref(), Some("D:\\Desktop\\\u{a0}"));
        assert_eq!(plain_folder_launch(&one(r"\\nas\share")).as_deref(), Some(r"\\nas\share"));
    }

    #[test]
    fn everything_else_goes_the_long_way() {
        for a in [
            "",
            "Photos",
            r"..\Photos",
            "--new-window",
            "--no-session",
            "--background",
            "--pick",
            r"/select,D:\a.txt",
            r"-select,D:\a.txt",
            "shell:Downloads",
            "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
            "ftp://host/dir",
            r"search-ms:query=a&crumb=location:D:\x",
            r"\\?\D:\x",
            r"\\.\pipe\x",
            "D:",
            "D:x",
        ] {
            assert_eq!(plain_folder_launch(&one(a)), None, "{a:?}");
        }
        assert_eq!(plain_folder_launch(&[]), None);
        assert_eq!(plain_folder_launch(&[r"D:\a".to_string(), r"D:\b".to_string()]), None, "two folders are two tabs: the full start-up opens the rest");
        assert_eq!(plain_folder_launch(&[r"D:\a".to_string(), "--new-window".to_string()]), None);
    }

    #[test]
    fn a_relative_launch_path_is_read_from_the_folder_it_ran_in() {
        let cwd = std::path::Path::new("work").join("docs");
        let cwd_text = cwd.to_string_lossy().into_owned();
        assert_eq!(launch_arg_path(".", Some(&cwd)), cwd_text);
        assert_eq!(launch_arg_path("..", Some(&cwd)), "work");
        assert_eq!(launch_arg_path("photos", Some(&cwd)), cwd.join("photos").to_string_lossy().into_owned());
        assert_eq!(launch_arg_path(".", None), ".");
        for a in [r"D:\Photos", "shell:Downloads", "--help", r"/select,D:\a.txt", "ftp://host/dir"] {
            assert_eq!(launch_arg_path(a, Some(&cwd)), a, "{a:?}");
        }
    }

    #[test]
    fn the_early_hand_over_leaves_the_special_launches_alone() {
        assert!(hands_over_early(false, false, Some(true)));
        // a share that did not answer in time is a folder, as in the full start-up
        assert!(hands_over_early(false, false, None));
        // a file: Explorer or the archive view decides
        assert!(!hands_over_early(false, false, Some(false)));
        // a copy started for a test never hands over
        assert!(!hands_over_early(true, false, Some(true)));
        // the shell names the file to select a moment after the folder: this process has to stay for it
        assert!(!hands_over_early(false, true, Some(true)));
    }
}

/// Whether a non-elevated launch beside an already running elevated instance should open a
/// one-shot window instead of showing the "already running as administrator" dialog (issue 2591).
///
/// True only for interactive launches that carry an explicit target (a folder, `--select`, shell
/// location, etc.) — e.g. Steam's "Browse local files" or `Folder\shell\open`. Empty launches
/// (opening the app shortcut without a path) and windowless starts (`--background`, `--no-window`)
/// keep the #1732 behavior.
fn elevated_handoff_opens_one_shot(message: &str, background_start: bool) -> bool {
    !background_start && !message.trim().is_empty()
}

#[cfg(test)]
mod elevated_handoff_tests {
    use super::elevated_handoff_opens_one_shot;

    #[test]
    fn opens_one_shot_for_explicit_targets_only() {
        assert!(!elevated_handoff_opens_one_shot("", false), "empty shortcut launch keeps #1732 dialog");
        assert!(!elevated_handoff_opens_one_shot("   ", false), "whitespace-only message is empty");
        assert!(elevated_handoff_opens_one_shot(r"C:\Program Files (x86)\Steam\steamapps\common\Game", false), "folder launch opens one-shot window");
        assert!(elevated_handoff_opens_one_shot(&format!("{}{}", crate::workspace::SELECT_PREFIX, r"C:\work\a.txt"), false), "--select opens one-shot window");
        assert!(!elevated_handoff_opens_one_shot(crate::quiet::START_MSG, true), "background start never opens a window");
    }
}

/// The file a command line asks to be shown selected: Explorer's `/select,<file>` (or `-select,`, and `/select, <file>` with the path as
/// the next argument), or `--select <file>` / `--select=<file>` (issue 848). Quotes and spaces around the path are dropped.
/// Decodes a `file://` URI (as passed by desktop launchers and browsers)
/// into a local filesystem path; non-`file://` arguments are returned unchanged.
fn decode_file_uri_arg(s: &str) -> String {
    let Some(rest) = s.get(..7).filter(|p| p.eq_ignore_ascii_case("file://")).map(|_| &s[7..]) else {
        return s.to_string();
    };
    let path_part = if rest.starts_with('/') {
        rest
    } else if rest.get(..10).is_some_and(|p| p.eq_ignore_ascii_case("localhost/")) {
        &rest[9..]
    } else {
        return s.to_string();
    };
    let bytes = path_part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = ((bytes[i + 1] as char).to_digit(16), (bytes[i + 2] as char).to_digit(16)) {
                out.push(((hi << 4) | lo) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    // In file:///C:/... the slash before the drive belongs to the URI. Keeping it makes the path relative on Windows.
    #[cfg(windows)]
    if matches!(out.as_slice(), [b'/', drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic()) {
        out.remove(0);
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn select_arg(args: &[String]) -> Option<String> {
    let clean = |s: &str| Some(decode_file_uri_arg(trim_arg(s))).filter(|s| !s.is_empty());
    let first = args.first()?;
    let lower = first.to_ascii_lowercase();
    if lower == "--select" {
        return args.get(1).and_then(|p| clean(p));
    }
    if lower.starts_with("--select=") {
        return clean(&first["--select=".len()..]);
    }
    let all = args.join(" ");
    let lower = all.to_ascii_lowercase();
    (lower.starts_with("/select,") || lower.starts_with("-select,")).then(|| clean(&all[8..])).flatten()
}

/// The window layer the program is built with is rf-gpui, our fork of the official GPUI, and only it.
///
/// WHY. Every gpui crate is taken from the fork through `[patch.crates-io]`, and a patch only applies while its version is the one
/// the dependency graph asks for. An update that pulls in a newer gpui can leave the patch unused:
/// cargo only warns, builds the registry's layer, and everything the fork adds (drawing on demand, the drag and drop effects, the
/// hybrid renderer and the fast start) is gone without an error. That happened in a sibling project (rustyeq, 2026-12-04: a
/// minimized window repainted for every screen refresh). The patch is in the root Cargo.toml; this test is the lock on it.
#[cfg(test)]
mod fork_tests {
    #[test]
    fn the_lock_file_has_one_window_layer_and_it_is_our_fork() {
        let lock = include_str!("../../../Cargo.lock");
        for name in ["gpui", "gpui_platform", "gpui_platform_windows", "gpui_renderer_d3d11"] {
            let mut sources = Vec::new();
            let mut lines = lock.lines();
            while let Some(line) = lines.next() {
                if line.trim() == format!("name = \"{name}\"") {
                    // (name, version, then the source; a path patch has no source line)
                    let source = lines.by_ref().take(2).find(|l| l.starts_with("source = ")).unwrap_or("source = (a local path)");
                    sources.push(source.to_string());
                }
            }
            assert_eq!(sources.len(), 1, "exactly one {name} in Cargo.lock: {sources:?}");
            assert!(!sources[0].contains("registry+"), "{name} comes from the registry, the fork's patch is not applied: {}", sources[0]);
        }
    }
}

#[cfg(test)]
mod select_arg_tests {
    fn sel(args: &[&str]) -> Option<String> {
        super::select_arg(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
    }

    #[cfg(windows)]
    #[test]
    fn local_file_uris_name_an_absolute_windows_path() {
        use std::path::Path;
        let selected = sel(&["--select", "file:///C:/My%20Files/a.txt"]).unwrap();
        assert!(Path::new(&selected).is_absolute(), "{selected}");
        assert_eq!(Path::new(&selected), Path::new(r"C:\My Files\a.txt"));
        assert_eq!(sel(&["--select=FILE://localhost/C%3A/My%20Files/a.txt"]), Some(selected));
        assert_eq!(super::decode_file_uri_arg("file:///d:/"), "d:/");
        assert_eq!(super::decode_file_uri_arg("file:///data/a%20b"), "/data/a b");
        assert_eq!(super::decode_file_uri_arg("file://server/share"), "file://server/share");
        assert_eq!(super::decode_file_uri_arg("file:///C:relative"), "/C:relative");
    }

    #[test]
    fn explorers_select_and_the_dashed_form_name_the_same_file() {
        let want = Some(r"C:\work\a b.txt".to_string());
        assert_eq!(sel(&[r"/select,C:\work\a b.txt"]), want);
        assert_eq!(sel(&[r#"/select,"C:\work\a b.txt""#]), want, "quoted");
        assert_eq!(sel(&["/select,", r"C:\work\a b.txt"]), want, "the path as the next argument");
        assert_eq!(sel(&[r"-SELECT,C:\work\a b.txt"]), want);
        assert_eq!(sel(&["--select", r"C:\work\a b.txt"]), want, "issue 848");
        assert_eq!(sel(&["--SELECT", r#""C:\work\a b.txt""#]), want);
        assert_eq!(sel(&[r"--select=C:\work\a b.txt"]), want);
        assert_eq!(sel(&["--select"]), None, "no path");
        assert_eq!(sel(&[r"C:\work"]), None, "a folder alone is not a selection");
        assert_eq!(sel(&[]), None);
    }
}

/// Whether a launch argument that no option of ours took is a mistyped one, and not a file or folder whose name starts that way.
/// Explorer's own switches (`/select,`, `/e,`) begin with a slash or one dash and still go to Explorer.
fn unknown_option(arg: &str, there: impl Fn(&std::path::Path) -> bool) -> bool {
    arg.starts_with("--") && !there(std::path::Path::new(arg))
}

/// Names the option where the caller can read it, as `rustyfiles convert` does; in a message box when there is no terminal (a
/// shortcut, Win+R).
fn tell_unknown_option(arg: &str) {
    if !state_api::write_out(&format!("unknown option: {arg}")) {
        crate::i18n::set(settings::Settings::load_readonly().map_or(crate::i18n::Lang::System, |s| s.language));
        rf_win::single_instance::notice("rustyfiles", &format!("{} {arg}", t!("Bilinmeyen seçenek:")));
    }
}

#[cfg(test)]
mod unknown_option_tests {
    use super::unknown_option;

    #[test]
    fn only_a_dashed_word_that_is_no_file_or_folder_is_an_unknown_option() {
        assert!(unknown_option("--whatever", |_| false));
        assert!(unknown_option("--whatever=1", |_| false));
        assert!(!unknown_option("--a folder", |p| p == std::path::Path::new("--a folder")), "a folder of that name");
        for a in [r"/select,D:\a.txt", r"-select,D:\a.txt", r"/e,D:\", r"/root,D:\", "shell:Downloads", "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}", r"D:\--gone", "gone"] {
            assert!(!unknown_option(a, |_| false), "{a:?}");
        }
    }
}

/// `Path::is_dir` with a time limit (it can block for the SMB timeout on an offline share).
pub(crate) fn is_dir_bounded(p: PathBuf, limit: std::time::Duration) -> Option<bool> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(p.is_dir());
    });
    rx.recv_timeout(limit).ok()
}

/// A launcher can pass a file URI for every folder (issue 125). Decode the later ones just like the first, before checking the disk.
fn folder_launch_arg(arg: &str) -> String {
    full_launch_path(&decode_file_uri_arg(trim_arg(arg)))
}

/// Paths checked for being folders side by side, against one deadline: shares that do not answer cost the limit once, not each.
struct FolderChecks {
    deadline: std::time::Instant,
    checks: Vec<(String, std::sync::mpsc::Receiver<bool>)>,
}

impl FolderChecks {
    fn start(paths: Vec<String>, limit: std::time::Duration) -> Self {
        Self::start_with(paths, limit, std::path::Path::is_dir)
    }

    fn start_with(paths: Vec<String>, limit: std::time::Duration, is_dir: fn(&std::path::Path) -> bool) -> Self {
        let deadline = std::time::Instant::now() + limit;
        let checks = paths
            .into_iter()
            .map(|p| {
                let (tx, rx) = std::sync::mpsc::channel();
                let path = PathBuf::from(&p);
                std::thread::spawn(move || {
                    let _ = tx.send(is_dir(&path));
                });
                (p, rx)
            })
            .collect();
        Self { deadline, checks }
    }

    /// The folders in the order given, each once the paths before it are known; no answer by the deadline counts as no folder.
    fn each_folder(self, mut found: impl FnMut(String)) {
        for (path, rx) in self.checks {
            if rx.recv_timeout(self.deadline.saturating_duration_since(std::time::Instant::now())) == Ok(true) {
                found(path);
            }
        }
    }
}

#[cfg(test)]
mod folder_checks_tests {
    use super::FolderChecks;
    use std::time::{Duration, Instant};

    #[test]
    fn extra_folder_arguments_decode_file_uris_once_and_keep_plain_paths() {
        let paths = [r#""file:///tmp/Second%20folder""#, "/tmp/literal%20name", "file://localhost/tmp/Third%2520folder"];
        let paths = paths.map(super::folder_launch_arg);
        assert_eq!(paths, ["/tmp/Second folder", "/tmp/literal%20name", "/tmp/Third%20folder"]);
    }

    /// "slow…" paths answer after 10 s, as a share whose server is gone does; "…dir" ones are folders.
    fn fake_is_dir(p: &std::path::Path) -> bool {
        let name = p.to_string_lossy();
        if name.starts_with("slow") {
            std::thread::sleep(Duration::from_secs(10));
        }
        name.ends_with("dir")
    }

    #[test]
    fn folders_come_in_order_and_shares_that_do_not_answer_cost_the_limit_once() {
        let begun = Instant::now();
        let mut found = Vec::new();
        let paths = ["a-dir", "slow1-dir", "b-file", "slow2-dir", "slow3-dir", "c-dir"].map(String::from).to_vec();
        FolderChecks::start_with(paths, Duration::from_secs(1), fake_is_dir).each_folder(|p| found.push(p));
        assert_eq!(found, ["a-dir", "c-dir"]);
        // one after the other, the three that do not answer would take three times the limit
        assert!(begun.elapsed() < Duration::from_secs(2), "{:?}", begun.elapsed());
    }
}

/// A shell namespace argument resolved to a folder we list ourselves that is not on the file
/// system (see `rf_win::shellfolder::browsable`), within `limit`.
fn shell_place_bounded(arg: &str, limit: std::time::Duration) -> Option<rf_win::shellfolder::Place> {
    let (tx, rx) = std::sync::mpsc::channel();
    let arg = arg.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(rf_win::shellfolder::browsable(&arg));
    });
    rx.recv_timeout(limit).ok().flatten().filter(|p| p.fs_path.is_none())
}

/// The last thing a process of rustyfiles does, after [`main`] has returned and what it held is dropped, and before the `exit` of an
/// update: one that has drawn a PDF page (DirectLook, the converter) ends here, see `rf_win::look::pdf::end_process_after_use`. Any
/// other goes on to its usual end. The last lines of the log are written first: the thread that writes them ends with the process.
pub fn end_after_pdf(code: i32) {
    logfile::flush();
    rf_win::look::pdf::end_process_after_use(code);
}

/// rustyfiles'ın girişi.
/// Start-up timing (`RUSTYFILES_TRACE_START=1`, logged at info): milliseconds since the process
/// was created, at the steps before the first window.
pub(crate) fn start_mark(step: &str) {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("RUSTYFILES_TRACE_START").is_some()) {
        eprintln!("start: {step} at {} ms", rf_win::process_age_ms());
    }
}

fn configure_text_encoding() {
    // chardetng expects a country-code TLD. Use the same regional ANSI code
    // page as the sidebar preview to select a hint for legacy Chinese text.
    let hint: Option<&'static [u8]> = match rf_win::encoding::legacy_ansi_codepage() {
        936 => Some(b"cn"),
        950 => Some(b"tw"),
        _ if rf_win::encoding::user_locale_is_turkish() => Some(b"tr"),
        _ => None,
    };
    rf_core::textload::set_locale_hint(hint);
}

fn run_ui(interface: rf_ui::Interface, launch: impl FnOnce(&mut App) + 'static) {
    // (before the first swap chain of the process, or it does nothing: issue 6053)
    #[cfg(windows)]
    rf_win::vblank::follow_real_rate();
    gpui_platform::application().with_assets(rf_ui::IconAssets).run(move |cx| {
        // (the shell's launches go off this thread: see rf_win::shell::off_ui)
        rf_win::shell::mark_ui_thread();
        start_mark("app running");
        settings::follow_system_motion(cx);
        rf_ui::init(cx, interface);
        // The pointer hides while text is typed into a field and at no other key: Space, a letter or a shortcut pressed over a file
        // list took it away until the mouse moved, with nothing typed anywhere (issue 6179).
        cx.set_cursor_hide_mode(gpui::CursorHideMode::OnTextInput);
        launch(cx);
    });
}

pub fn main() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    rf_win::memory::configure_heap();
    // (a Dock started in a process group of its own passed "Ctrl+C off" on to every cmd it opened, issue 3318)
    #[cfg(windows)]
    rf_win::shell_switch::allow_ctrl_c();
    // `--directlook ...`: DirectLook, the preview, which runs in this program since it stopped being a copy of it of its own (63 MB
    // of the Setup). Before everything else: it is a program of its own with its own start-up (look::app::main).
    if std::env::args().nth(1).as_deref() == Some(look::app::DISPATCH_ARG) {
        look::app::main();
        return;
    }
    // `--delete-shared-desktop <path>...`: the elevated copy that deletes items of the Public Desktop after Windows' administrator
    // prompt, and nothing else: before the wait for an older copy and every other start-up step (see rf_win::desktop::shared_delete)
    if std::env::args().nth(1).as_deref() == Some(rf_win::desktop::shared_delete::ARG) {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(rf_win::desktop::shared_delete::helper_main(&rest));
    }
    // `--dialog-jump <window> <folder>`: takes another program's Open / Save window to a folder and ends (rf_win::dialog_jump::go).
    // Before the wait for an older copy: the window is on the screen and the user looks at it
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some(rf_win::dialog_jump::ARG) {
        let rest: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
        std::process::exit(rf_win::dialog_jump::helper_main(&rest));
    }
    start_mark("main");
    wait_for_the_old_one();
    // Not in the installation folder: the updater renames it, and Windows refuses while it is a working directory of this process
    // or of anything this process starts (`rf_win::ownfolder`). Before everything else, so that every child inherits the way out.
    rf_win::ownfolder::leave();
    // `--menu-ask <class id> <kind> <path>…`: one right-click menu extension asked in a process of its own (see rf_win::menuskip)
    #[cfg(windows)]
    if std::env::args_os().nth(1).is_some_and(|a| a == rf_win::menuskip::ARG) {
        rf_win::menuskip::helper_main();
    }
    // `--open-with-folder <file> <property> <1|0>`: a file opened in a packaged app with its folder, from a process that ends at once
    // (see rf_win::neighbours::launch)
    if std::env::args().nth(1).as_deref() == Some(rf_win::neighbours::ARG) {
        std::process::exit(rf_win::neighbours::helper_main());
    }
    // `--thumb-helper`: the process that decodes video thumbnails for the file manager, nothing else (see video_thumb): no window, no
    // settings, no logging; it talks on stdin and stdout and ends with them
    if video_thumb_helper::is_arg(std::env::args().nth(1).as_deref()) {
        std::process::exit(video_thumb_helper::run());
    }
    // `--sound-helper`: the process that reads and plays the sounds of the grid's tiles, nothing else (see sound_helper)
    if sound_helper::is_arg(std::env::args().nth(1).as_deref()) {
        std::process::exit(sound_helper::run());
    }
    // `--audio-helper <file> ...`: one audio file converted in a process of its own, nothing else (see convert_audio)
    if convert_audio::is_arg(std::env::args().nth(1).as_deref()) {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(convert_audio::run(&rest));
    }
    // `--convert-video-helper <source> <new file> ...`: the process that converts one video with Windows' Media Foundation, nothing
    // else (see convert_video): no window, no settings, no logging; it answers on stdout and ends with the file
    if convert_video_helper::is_arg(std::env::args().nth(1).as_deref()) {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(convert_video_helper::run(&rest));
    }
    // `--state`: the running rustyfiles' open folders and selection as JSON, when the user has allowed it (issue 690; see state_api)
    if std::env::args().nth(1).as_deref() == Some("--state") {
        std::process::exit(state_api::cli_main());
    }
    // `copy <items...> --to <folder>`: our copy engine from a terminal or a script, no window (see copy_cli)
    if std::env::args().nth(1).as_deref() == Some(copy_cli::ARG) {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(copy_cli::run(&rest));
    }
    // `convert <files...> --to <format>`: the converter from a terminal or a script, no window (see convert_cli)
    if std::env::args().nth(1).as_deref() == Some(convert_cli::ARG) {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(convert_cli::run(&rest));
    }
    if std::env::args().nth(1).as_deref() == Some(convert_cli::HEIF_WORKER_ARG) {
        let rest: Vec<_> = std::env::args_os().skip(2).collect();
        std::process::exit(convert_cli::run_heif_worker(&rest));
    }
    // `--table-helper <file> <format>`: one table file converted in a process of its own, nothing else (see convert_table)
    if convert_table::is_arg(std::env::args().nth(1).as_deref()) {
        let rest: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(convert_table::run(&rest));
    }
    // A folder opened while rustyfiles already runs: handed over before anything else of the start is done (see `early_handover`)
    if early_handover() {
        return;
    }
    // the id Velopack gives the Start menu / taskbar shortcuts: a pin survives updates
    rf_win::window::set_app_id(about::window_app_id());
    install_panic_log();
    // (before any shell code is loaded: see the module)
    rf_win::fp_guard::install();
    rf_win::shell::suppress_critical_error_dialogs();
    // before any shell icon/thumbnail work: see keep_gdiplus_alive (loader-lock deadlock)
    rf_win::thumbs::keep_gdiplus_alive();
    // Logs go to stderr and to rustyfiles.log in the settings folder; override the level with
    // RUST_LOG, or with log-filter.txt in the settings folder (`logfile::filter_override`: the shell host the guard starts gets no
    // RUST_LOG of ours). The hybrid renderer (gpui_platform_windows and gpui_renderer_d3d11 in the new fork, gpui_windows before) logs its GPU/CPU switches at info level.
    let filter = std::env::var("RUST_LOG").ok().filter(|f| !f.trim().is_empty()).or_else(logfile::filter_override).unwrap_or_else(|| "warn,gpui_windows=info,gpui_platform_windows=info,gpui_renderer_d3d11=info,rustyfiles::start=info".to_string());
    env_logger::Builder::new()
        .parse_filters(&filter)
        .target(env_logger::Target::Pipe(logfile::Later::new()))
        .format_timestamp_millis()
        .init();
    start_mark("logging");
    // programs started from here get the variables as the user last set them (issue 3818)
    #[cfg(windows)]
    rf_win::userenv::follow();
    // As default file manager we also receive shell namespaces (Control Panel = "::{…}") and
    // non-folders: hand those back to Explorer so nothing becomes unreachable.
    // The folder check is bounded: an offline network path must not keep the window from
    // appearing for the whole SMB timeout. Undecided after 2 s = treat as a (slow) folder.
    // `--settings=<category>/<page>#<id>` (design 4.13, `settings_nav::place_from_arg`): `preview/directlook` from DirectLook's
    // tray menu, `dock/dock` from the Dock, `system/diagnostics#action:speed_test` for the speed test; the old names
    // (`directlook`, `dock`, `speed`, `shell/dockright`...) still open what they opened
    let settings_arg = std::env::args().nth(1).and_then(|a| a.strip_prefix("--settings=").map(str::to_string));
    let open_look_settings = settings_arg.is_some();
    // `--pick <pipe>`: an app's Open/Save dialog (rustyfiles_dialog.dll) asks for a file
    let pick = (std::env::args().nth(1).as_deref() == Some("--pick")).then(|| std::env::args().nth(2)).flatten();
    // `--quick-search`: the quick search window, as its hotkey opens it (a shortcut of the
    // user's own can run this)
    let quick_search = std::env::args().nth(1).as_deref() == Some(quick_search::LAUNCH_ARG);
    // the start at sign-in: no window (see background::START_ARG)
    let background_start = std::env::args().nth(1).as_deref() == Some(background::START_ARG);
    let arg = std::env::args()
        .nth(1)
        .map(|a| decode_file_uri_arg(trim_arg(&a)))
        .filter(|a| !a.is_empty());
    let arg = arg.filter(|_| !open_look_settings && pick.is_none() && !quick_search && !background_start);
    // jump list task "New window"
    let new_window = arg.as_deref() == Some(rf_win::jumplist::NEW_WINDOW_ARG);
    let no_session = arg.as_deref() == Some(workspace::NO_SESSION_ARG);
    let arg = arg.filter(|_| !new_window && !no_session);
    let win_e = arg.as_deref() == Some(workspace::WIN_E_ARG);
    let explicit_this_pc = win_e || arg.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(workspace::WIN_E_PLACE));
    // Win+E starting a fresh process opens where File Explorer is set to open (This PC or Home).
    let arg = if win_e { Some(workspace::win_e_place().to_string()) } else { arg };
    // a relative folder is read from here, not from the running window it may be handed to (issue 5696)
    // (the folder exactly as it was given, when that was a short form: the shell asks for a selection under that name, see `shell_select`)
    let short_dir = arg.clone().filter(|a| a.contains('~'));
    let arg = arg.map(|a| full_launch_path(&a));
    let short_dir = short_dir.filter(|a| arg.as_ref().is_some_and(|own| own != a));
    // several folders on the command line (issue 125): a first one that is gone (moved, renamed) is passed over, not handed to Explorer
    // with its error, and the first one that is there opens instead; `first_taken` is how many arguments that used up
    let mut first_taken = 1;
    let arg = match arg {
        Some(a) if std::env::args().nth(2).is_some() && !a.starts_with("::") && !a.to_ascii_lowercase().starts_with("shell:") && !a.starts_with("/") && !a.starts_with('-') && !std::path::Path::new(&a).exists() => {
            let later = std::env::args()
                .enumerate()
                .skip(2)
                .map(|(i, x)| (i, folder_launch_arg(&x)))
                .find(|(_, x)| !x.is_empty() && !x.starts_with("--") && is_dir_bounded(PathBuf::from(x), std::time::Duration::from_secs(2)) == Some(true));
            match later {
                Some((i, x)) => {
                    first_taken = i;
                    Some(x)
                }
                None => Some(a),
            }
        }
        other => other,
    };
    let mut start: Option<Location> = None;
    // Explorer's `/select,<file>`: its folder, with the file selected
    // (callers also write `/select, <file>`: the path then comes as the next argument)
    // (and `--select <file>`, issue 848: the same for scripts and agents that do not know Explorer's form)
    let all_args = std::env::args().skip(1).collect::<Vec<_>>();
    let dashed_select = all_args.first().is_some_and(|a| a.eq_ignore_ascii_case("--select") || a.to_ascii_lowercase().starts_with("--select="));
    let mut select = {
        select_arg(&all_args)
            .map(|file| full_launch_path(&file))
            // bounded like the folder check below: an offline share must not hold the window
            .filter(|file| {
                PathBuf::from(file)
                    .parent()
                    .is_some_and(|d| is_dir_bounded(d.to_path_buf(), std::time::Duration::from_secs(2)) != Some(false))
            })
    };
    if dashed_select && select.is_none() {
        // (not handed to Explorer, which knows no `--select`: the caller is told by the exit code)
        log::warn!("--select: no such folder: {:?}", all_args.get(1..));
        logfile::exit(2);
    }
    if let Some(file) = &select {
        let p = PathBuf::from(file);
        start = p.parent().map(|d| Location::Path(d.to_path_buf()));
        *workspace::START_SELECT.lock().unwrap() = p.file_name().map(|n| n.to_string_lossy().into_owned());
    }
    let arg = if select.is_some() { None } else { arg };
    // desktop icons (This PC, Recycle Bin) arrive as shell namespaces: those we show ourselves
    if let Some(loc) = arg.as_deref().and_then(Location::from_shell_name) {
        start = Some(loc);
    } else if let Some(arg) = arg {
        let shell_namespace = arg.starts_with("::") || arg.to_ascii_lowercase().starts_with("shell:");
        // a namespace folder we can list ourselves (a phone, Network, a library…) opens here;
        // Control Panel and other applets (and anything that does not enumerate) stay with Explorer.
        // Bounded like the folder check: a device that hangs must not keep the window away.
        let shell_place = if shell_namespace { shell_place_bounded(&arg, std::time::Duration::from_secs(3)) } else { None };
        if let Some(place) = shell_place {
            start = Some(Location::Shell { parsing: place.parsing, name: place.name });
        } else {
            // a network server root (\\nas) isn't a "directory" to Rust, but we browse its shares
            // (an FTP address is browsed here too: it went to Explorer)
            // an empty optical or removable drive root (e.g. D:\) also answers is_dir() == false: keep
            // it here so we show the no-media view instead of handing it to Explorer's "Insert disk" box
            let present_drive_root = {
                let s = arg.strip_prefix(r"\\?\").unwrap_or(&arg);
                let b = s.trim_end_matches(['\\', '/']).as_bytes();
                b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && rf_win::drives::letter_present(b[0] as char)
            };
            let server = rf_win::network::server_root(std::path::Path::new(&arg)).is_some()
                || rf_win::ftp::is_remote(std::path::Path::new(&arg))
                || present_drive_root;
            let is_dir = if shell_namespace {
                Some(false)
            } else if server {
                Some(true)
            } else {
                is_dir_bounded(PathBuf::from(&arg), std::time::Duration::from_secs(2))
            };
            // a browsable archive (DirectLook's "rustyfiles'ta aç") opens like a folder, here
            let archive = !shell_namespace && archive_view::is_browsable(std::path::Path::new(&arg));
            // Every option of ours was taken out above, and Explorer has none with two dashes: handed to it, a mistyped one opened
            // Explorer, and the same one again within 5 s (`forwarded_recently`) a window of ours at a place that is not there (issue 5696)
            if is_dir == Some(false) && !archive && unknown_option(&arg, |p| p.exists()) {
                log::warn!("unknown option: {arg}");
                tell_unknown_option(&arg);
                logfile::exit(2);
            }
            if is_dir == Some(false) && !archive {
                #[cfg(windows)]
                {
                    // Explorer opens folders through the verb we took over: what we just handed it may
                    // come straight back. Never ping-pong; a path is then shown here (with its error).
                    rf_win::handover::trace("main: not a folder for us (or a namespace we do not list): to Explorer unless it just came from there");
                    // A place of the shell (Control Panel, Fonts) goes through Explorer's own verb, which never comes back here
                    // (issue 2273: handed over as `explorer.exe ::{CLSID}`, it came back through our verb and the guard dropped it)
                    if rf_win::default_fm::is_shell_place(&arg) {
                        rf_win::explorer_catch::quiet_for(std::time::Duration::from_secs(5));
                        if rf_win::default_fm::open_place_in_explorer(&arg) {
                            rf_win::handover::trace("main: a place of the shell, opened by Explorer's own verb; this process ends");
                            return;
                        }
                    }
                    if !rf_win::default_fm::forwarded_recently(&arg) {
                        rf_win::default_fm::note_forward(&arg);
                        rf_win::handover::trace("main: handed to Explorer, this process ends");
                        rf_win::explorer_catch::quiet_for(std::time::Duration::from_secs(5));
                        let _ = std::process::Command::new("explorer.exe").arg(&arg).spawn();
                        return;
                    }
                }
                if shell_namespace {
                    return;
                }
                // a file path (or an archive type Windows browses but we don't, e.g. .cpio):
                // open its folder, with the file selected
                let p = PathBuf::from(&arg);
                if let (Some(dir), Some(name)) = (p.parent().filter(|_| p.is_file()), p.file_name()) {
                    start = Some(Location::Path(dir.to_path_buf()));
                    *workspace::START_SELECT.lock().unwrap() = Some(name.to_string_lossy().into_owned());
                    select = Some(arg.clone());
                }
            }
            if start.is_none() {
                start = Some(Location::Path(PathBuf::from(arg)));
            }
        }
    }
    // Cache the registry state for the settings page (read once, off the hot path).
    // A picker started for another app's Open/Save (--pick) only reads: whichever rustyfiles.exe
    // the dialog DLL started (a test build too) must not re-point the user's registrations.
    // (nor from a portable copy while the installed one is there: those registrations are the installed copy's, discussion 1208)
    let portable_beside_installed = rf_win::portable::data_dir().is_some()
        && std::env::var_os("LOCALAPPDATA").is_some_and(|d| std::path::Path::new(&d).join(r"rustyfiles\current\rustyfiles.exe").is_file());
    let registers = pick.is_none() && std::env::var_os("RUSTYFILES_CONFIG_DIR").is_none() && !portable_beside_installed;
    let _ = std::thread::Builder::new().name("rf-start-checks".into()).spawn(move || {
        // copies opened/copied out of archives days ago, and drops from archivers a transfer never finished with
        crate::archive_view::clean_temp();
        crate::workspace::sweep_old_drops(&std::env::temp_dir());
        // (what is registered in Windows belongs to the setup program, `WRFE-Setup.exe`: this one only looks)
        wrfe_link::refresh_state();
    });

    // more folders on the command line (`rustyfiles.exe "C:\My Pictures" "D:\My Videos"`): each one a tab of the same window, after the
    // first (issue 125). Only plain folders that are there (one that is gone is passed over without a word), after a first argument that
    // was one too.
    let more_folders: Vec<String> = if matches!(start, Some(Location::Path(_))) && select.is_none() {
        std::env::args()
            .skip(first_taken + 1)
            .map(|a| folder_launch_arg(&a))
            .filter(|a| !a.is_empty() && !a.starts_with("--"))
            .collect()
    } else {
        Vec::new()
    };
    // (checked side by side while the window opens: a share that does not answer holds back only the tabs from it on, for 2 s)
    let more_folders = FolderChecks::start(more_folders, std::time::Duration::from_secs(2));
    // "Show in folder" from other apps (SHOpenFolderAndSelectItems: Telegram, browsers) while we
    // are the default file manager: Windows opens the folder through our verb and names the
    // file afterwards, to a window it finds in its window list (see rf_win::shell_window). The
    // folder opens at once; the file, if one comes, is selected in it.
    const SHELL_SELECT_WAIT: std::time::Duration = std::time::Duration::from_secs(4);
    let shell_select = match &start {
        Some(Location::Path(dir)) if select.is_none() && std::env::var_os("RUSTYFILES_MULTI_INSTANCE").is_none() && std::env::var_os("RUSTYFILES_INSTANCE").is_none() && rf_win::default_fm::is_enabled(rf_win::default_fm::CLASSES) => {
            let (tx, rx) = std::sync::mpsc::channel();
            // (the shell finds the window only by the ID list of the name it gave: a short form stays one here, issue 6224)
            let dir = short_dir.map_or_else(|| dir.clone(), PathBuf::from);
            std::thread::spawn(move || {
                let _ = tx.send(rf_win::shell_window::wait_for_select(&dir, SHELL_SELECT_WAIT));
            });
            Some(rx)
        }
        _ => None,
    };
    let shell_selected = move |rx: std::sync::mpsc::Receiver<Option<PathBuf>>| {
        rx.recv_timeout(SHELL_SELECT_WAIT + std::time::Duration::from_secs(1)).ok().flatten().map(|f| format!("{}{}", workspace::SELECT_HERE_PREFIX, in_own_names(f.to_string_lossy().into_owned())))
    };

    // Single instance: a second launch opens its folder as a tab in the running window.
    let message = match &start {
        // (the page goes along: forwarded as DirectLook's own "open my settings", the Dock's "Dock settings" opened DirectLook's page)
        _ if open_look_settings => format!("{}{}", settings_view::OPEN_PAGE_PREFIX, settings_arg.as_deref().unwrap_or_default()),
        _ if pick.is_some() => format!("{}{}", picker::PICK_PREFIX, pick.as_deref().unwrap_or_default()),
        _ if new_window => rf_win::jumplist::NEW_WINDOW_ARG.to_string(),
        _ if no_session => workspace::NO_SESSION_ARG.to_string(),
        _ if quick_search => quick_search::LAUNCH_ARG.to_string(),
        _ if background_start => quiet::START_MSG.to_string(),
        _ if select.is_some() => format!("{}{}", workspace::SELECT_PREFIX, select.as_deref().unwrap_or_default()),
        _ if win_e => workspace::WIN_E_ARG.to_string(),
        Some(Location::Path(p)) => p.to_string_lossy().into_owned(),
        Some(Location::Home) => rf_core::history::HOME_SHELL_PARSING.to_owned(),
        Some(Location::RecycleBin) => "shell:RecycleBinFolder".to_string(),
        Some(Location::Shell { parsing, .. }) => format!("{}{parsing}", workspace::SHELL_PREFIX),
        // a search link goes on to the running window as a search link
        Some(Location::Search { root, query }) => Location::search_ms_link(root, query),
        _ => String::new(),
    };
    // RUSTYFILES_MULTI_INSTANCE=1 skips forwarding (automated tests run several copies).
    let multi = std::env::var_os("RUSTYFILES_MULTI_INSTANCE").is_some();
    rf_win::handover::trace(&format!("main: launch, request of {} bytes, multi {multi}", message.len()));
    let mut elevated_one_shot = false;
    let _instance = if multi {
        None
    } else {
        // rustyfiles runs as administrator and this launch does not: the two cannot talk, and this one ran on as a second instance
        // with its own DirectLook, left behind on every such launch (issue 1732). For an explicit folder/file launch (e.g. Steam's
        // "Browse local files", issue 2591), open a one-shot window that leaves no background services behind; otherwise show the
        // existing notice and end.
        let leave_to_elevated = || {
            log::warn!("main: rustyfiles already runs as administrator and cannot be reached from this process; this one ends");
            if !background_start {
                crate::i18n::set(settings::Settings::load().language);
                rf_win::single_instance::notice(
                    "rustyfiles",
                    t!("rustyfiles zaten yönetici olarak çalışıyor ve normal açılan bir rustyfiles ona ulaşamıyor. O pencereyi kullanın ya da onu kapatıp rustyfiles'ı yeniden açın."),
                );
            }
        };
        let open_one_shot = elevated_handoff_opens_one_shot(&message, background_start);
        if rf_win::single_instance::runs_elevated_elsewhere(&rf_win::single_instance::instance_name()) {
            if open_one_shot {
                log::info!("main: rustyfiles already runs as administrator; opening a one-shot window beside it for this launch");
                elevated_one_shot = true;
                None
            } else {
                leave_to_elevated();
                return;
            }
        } else {
            // (the hand-over waits for the running instance's answer, and shows the folder here when that one is leaving: see rf_win::handover)
            match rf_win::handover::acquire(&message) {
                rf_win::single_instance::Role::Forwarded => {
                    // the folder is on its way to the running window; the file to select follows
                    if let Some(msg) = shell_select.and_then(shell_selected) {
                        rf_win::handover::send_followup(&msg);
                    }
                    more_folders.each_folder(|folder| {
                        rf_win::handover::send_followup(&folder);
                    });
                    return;
                }
                // the hand-over found nobody to talk to: an elevated copy that the mutex did not give away is looked for among the
                // processes (only here, so a launch that hands over pays nothing for it; issue 1732)
                rf_win::single_instance::Role::Primary(_) if rf_win::single_instance::elevated_copy_runs() => {
                    if open_one_shot {
                        log::info!("main: rustyfiles already runs as administrator; opening a one-shot window beside it for this launch");
                        elevated_one_shot = true;
                        None
                    } else {
                        leave_to_elevated();
                        return;
                    }
                }
                rf_win::single_instance::Role::Primary(guard) => Some(guard),
            }
        }
    };
    // (the hand-over reached no one although another copy holds the mutex: this process is not the main one either)
    let one_shot = elevated_one_shot || _instance.as_ref().is_some_and(|g| !g.is_owner());
    if one_shot && background_start {
        // nothing to show, and the services are the other copy's: staying would leave a process with no window and no tray icon
        log::warn!("main: the running rustyfiles does not answer; this background start ends");
        return;
    }
    if one_shot {
        background::ONE_SHOT_PROCESS.store(true, std::sync::atomic::Ordering::Relaxed);
        quick_search::disable_hotkey();
    }
    let promotable_primary = _instance.is_some() && !one_shot && !multi;
    let (ipc_tx, ipc_rx) = futures::channel::mpsc::unbounded::<String>();
    // second launches: each comes with the acknowledgement it waits for (the other senders of ipc_tx need none)
    let (launch_tx, launch_rx) = futures::channel::mpsc::unbounded::<(String, rf_win::handover::Ack)>();
    // (this process is the first: its own extra folders open as tabs once the window is there, like second launches do)
    if !more_folders.checks.is_empty() {
        let tx = ipc_tx.clone();
        let _ = std::thread::Builder::new().name("rf-more-folders".into()).spawn(move || {
            more_folders.each_folder(|folder| {
                let _ = tx.unbounded_send(folder);
            })
        });
    }
    if let Some(rx) = shell_select {
        let tx = ipc_tx.clone();
        std::thread::spawn(move || {
            if let Some(msg) = shell_selected(rx) {
                let _ = tx.unbounded_send(msg);
            }
        });
    }
    if !multi && !one_shot {
        // the setup program's order to quit has a pipe of its own (see `quiet`)
        quiet::serve(ipc_tx.clone());
        rf_win::handover::serve(move |m, ack| {
            let _ = launch_tx.unbounded_send((m, ack));
        });
    }
    // a drag of files that live inside the source (a mail's attachment, a browser's image) is dropped as files (see rf_win::vfiles)
    gpui_platform_windows::dnd_hint::set_virtual_reader(rf_win::vfiles::drag_paths);
    // (issue 590: files another program makes in %TEMP% for a drag and takes away after it are kept at the drop)
    gpui_platform_windows::dnd_hint::set_drop_keeper(rf_win::vfiles::keep_dropped);
    // (what draws the first window, the card or the CPU: asked before the window layer makes its devices)
    // the app's window keeps its active look under Windows' own menus, as under ours
    #[cfg(windows)]
    rf_win::ctxmenu::on_active_look(|on| gpui_platform_windows::KEEP_ACTIVE_LOOK.store(on, std::sync::atomic::Ordering::Relaxed));
    gpui_platform_windows::hybrid::set_mode(settings::start_renderer_mode());
    // (the first window on the CPU renderer or on the card: what this machine was like the last time, see `fast_start`)
    fast_start::before_app(pick.is_none() && !quick_search && !open_look_settings);
    start_mark("before the app");
    run_ui(rf_ui::Interface::Workspace, move |cx| {
        ui_stall::start(cx);
        // (always on and cheap: a line in the log when the window stops answering for a second or more, issue 748)
        rf_win::ui_watch::start("file manager");
        cx.set_global(settings::Settings::load());
        start_mark("settings loaded");
        // (an update may have written the shortcuts again: the chosen icon goes back on them)
        app_icon::reapply(cx.global::<settings::Settings>().app_icon.clone());
        rf_core::sort::set_turkish_collation(rf_win::encoding::user_locale_is_turkish());
        // (names the way Explorer orders them: pinyin on a Chinese Windows, accents beside their
        // base letter, issue 1071)
        rf_core::sort::set_char_collator(rf_win::collate::compare_chars);
        configure_text_encoding();
        settings::apply_window_theme(cx);
        settings::prewarm_icon_pack(cx);
        cx.set_global(tags::load());
        // (the file manager alone tidies the tags: the dock process has its own copy of them, and one writer is enough)
        if !background::DOCK_PROCESS.load(std::sync::atomic::Ordering::Relaxed) {
            tags::prune_gone(cx);
        }
        let ops = cx.new(status_center::Ops::new);
        // the Status Center flyout is its own Acrylic window, opened/closed with `open`
        cx.observe(&ops, |ops, cx| {
            status_center::sync_popup(&ops, cx);
            status_center::sync_taskbar(&ops, cx);
        })
        .detach();
        cx.set_global(status_center::OpsGlobal(ops));
        actions::rebind(cx);
        // (the layout forms of Ctrl+Shift+digit follow the keyboard layout in use)
        cx.on_keyboard_layout_change(actions::rebind).detach();
        #[cfg(windows)]
        actions::altgr_enter(cx);
        keymap_editor::init(cx);
        theme::follow_system_accent(cx);
        #[cfg(windows)]
        image_cache::follow_default_apps(cx);
        if let Some(page) = &settings_arg {
            settings_view::open_link(page, cx);
        }
        // copies and moves keep a crash-safe journal there (see rf_win::fastcopy)
        if let Some(d) = settings::app_dir() {
            rf_win::fastcopy::set_journal_dir(d.join("jobs"));
        }
        // folder sizes survive a restart (shown at once, measured again when asked for)
        if let Some(d) = settings::local_data_dir() {
            rf_win::foldersize::shared_cache().persist(d.join("foldersizes.bin"));
            // each drive's Recycle Bin size survives a restart (checked against the bin folder's time before use)
            rf_win::fastrecycle::set_cache_file(d.join("recycle-bins.tsv"));
        }
        match pick.clone() {
            // started only to answer a dialog: no main window
            Some(pipe) => {
                picker::begin(pipe, cx);
            }
            // started for the quick search only: no main window (it quits when that closes,
            // unless running in the background)
            None if quick_search => quick_search::toggle(cx),
            // the start at sign-in: everything but the window
            None if background_start => {
                start_mark("started in the background");
                fast_start::remember(cx);
            }
            None => {
                start_mark("opening the window");
                let start = if win_e {
                    workspace::win_e_folder(workspace::WIN_E_ARG, cx.global::<settings::Settings>()).or(start)
                } else if explicit_this_pc {
                    start
                } else {
                    start.filter(|l| !(*l == Location::Home && workspace::startup_folder(cx.global::<settings::Settings>()).is_some()))
                };
                // (the window is made from a task, as the window layer wants: made inside this start-up callback its first frame stayed
                // on the screen while the app went on, the sidebar and the list never drawn, until something else made the window paint)
                let first = if open_look_settings { Some(Location::Settings) } else { start };
                cx.spawn(async move |cx| {
                    let _ = cx.update(|cx| {
                        if no_session {
                            // A window saved before an update can contain the same crashing tab (issue 8143).
                            let _ = open_main_window_handle(workspace::WindowStart::WithoutSession, None, None, cx);
                        } else if restart_windows::reopen(cx) == 0 || first.is_some() {
                            // After a restart, open an explicitly requested folder alongside the restored windows (issue 5132).
                            open_main_window(first, None, None, cx);
                        }
                        start_mark("window opened");
                fast_start::remember(cx);
                    });
                })
                .detach();
                // a copy or move cut off last time: ask to carry it on
                status_center::offer_resume(cx);
            }
        }
        // (asked before a menu needs it: the first convert menu after a start had no HEVC and AV1, because opening it was what asked.
        // A few seconds later, so that it takes nothing from the start itself (issue 7987).)
        let later = cx.background_executor().timer(std::time::Duration::from_secs(3));
        cx.background_spawn(async move {
            later.await;
            rf_win::convert_video::encoders_cached();
        })
        .detach();
        background::allow_main_services_promotion(promotable_primary);
        // Leave picker startup alone until a main window opens or the last picker closes (#1955).
        if background::should_activate_main_services_at_start(pick.is_some(), quick_search) {
            activate_main_services(cx);
        }
        // Test copies (`multi == true`) explicitly asking for the state pipe still get it when not a picker / quick search.
        if !promotable_primary && pick.is_none() && !quick_search && std::env::var_os("RUSTYFILES_STATE_API").is_some() {
            let on = cx.global::<settings::Settings>().state_api;
            state_api::apply(on, cx);
        }
        // DirectLook ayrı süreç: önceden başlatılır ki ilk Boşluk beklemesin (testlerde değil)
        if cx.global::<settings::Settings>().directlook_enabled && std::env::var_os("RUSTYFILES_MULTI_INSTANCE").is_none() && !one_shot {
            look::ipc::send(look::ipc::Msg::Wake, true);
        }
        // "Safely remove" / eject: let go of a drive when Windows asks (see rf_win::removal)
        {
            let (tx, mut rx) = futures::channel::mpsc::unbounded::<(char, std::sync::mpsc::Sender<()>)>();
            // a drive that stayed after all gets its panes back (issue 5738)
            let (stayed_tx, mut stayed_rx) = futures::channel::mpsc::unbounded::<char>();
            rf_win::removal::on_stayed(move |letter| {
                let _ = stayed_tx.unbounded_send(letter);
            });
            rf_win::removal::start(move |letter, ack| {
                let _ = tx.unbounded_send((letter, ack));
            });
            cx.spawn(async move |cx| {
                use futures::StreamExt;
                while let Some(letter) = stayed_rx.next().await {
                    cx.update(|cx| workspace::restore_drive(letter, cx));
                }
            })
            .detach();
            cx.spawn(async move |cx| {
                use futures::StreamExt;
                while let Some((letter, ack)) = rx.next().await {
                    cx.update(|cx| workspace::release_drive(letter, cx));
                    let _ = ack.send(());
                }
            })
            .detach();
        }
        // Second launches arrive here and go to whichever window is still open.
        let mut ipc_rx = ipc_rx;
        cx.spawn(async move |cx| {
            use futures::StreamExt;
            while let Some(msg) = ipc_rx.next().await {
                cx.update(|cx| workspace::route_ipc(msg, cx));
            }
        })
        .detach();
        // The launches of second processes, which wait for this answer: told once the tab or window is there. A quit that was held
        // back for the sake of a request (see save_and_quit) is looked at again when the last one is acted on, and goes ahead if the
        // request left nothing open.
        let mut launch_rx = launch_rx;
        cx.spawn(async move |cx| {
            use futures::StreamExt;
            while let Some((msg, ack)) = launch_rx.next().await {
                rf_win::handover::trace("first: acting on a request");
                cx.update(|cx| {
                    workspace::route_ipc_with_ack(msg, cx, move |shown, cx| {
                        // (no window could be made: the second launch is told, and shows the folder itself)
                        let quit_held_back = if shown { ack.done() } else { ack.refuse() };
                        if quit_held_back {
                            last_window::settle(cx, false);
                        }
                    });
                });
            }
        })
        .detach();
        // The last window closing ends the app (GPUI does not on its own: the process would
        // linger invisibly and swallow every later launch through the single-instance pipe).
        // With "run in the background" on, the app stays in the notification area instead.
        if !one_shot {
            background::init(cx);
        }
        last_window::start_gpu_log();
        quick_search::init(cx);
        #[cfg(windows)]
        dialog_jump::init(cx);
        // GPUI would quit by itself when the last window closes (QuitMode::Default on Windows):
        // that cut running copies in half and makes background mode impossible. We decide.
        cx.set_quit_mode(QuitMode::Explicit);
        cx.on_window_closed(move |cx, id| {
            workspace::save_closed_placement(id, cx);
            last_window::settle(cx, false);
        })
        .detach();
        cx.activate(true);
    });
    rf_win::handover::trace("main: event loop ended");
    rf_win::tray::leave();
    rf_win::clipboard::flush_on_exit();
}
