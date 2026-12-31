//! "Reset to default" (issue 2143): a settings page's own button, and a "reset all" on the backup page.
//!
//! A page's reset puts the fields drawn on that page back to [`Settings::default`]'s values and leaves every other field as it
//! is; the reset-all does the same for every field of every page. Two groups of fields are never touched by either, because
//! they are not settings of the pages at all:
//! - [`KEEP_ALWAYS`]: the run's own bookkeeping (what was offered or answered already, how often rustyfiles started, what the
//!   tips have shown) and one-time migrations. Resetting them would only make a one-time notice or migration happen again.
//! - [`KEEP_PRIVATE`]: this machine's own history (the last session's tabs and panes, the searches typed, the folders the
//!   dialogs last opened in, the weather city, Ferry's name and inbox, the window placement). These are the fields
//!   `settings_transfer::PRIVATE_KEYS` keeps out of an export for the same reason. The issue asks the saved tabs and panes to
//!   stay; the rest of the group would be a worse surprise than a reset: a reset is for a setting that misbehaves, and none of
//!   these is a setting a page draws (the size and placement the windows keep, the searches already run).
//! The interface language is kept too (the issue asks for it), so resetting the language page leaves the language as it is and
//! resets the date format and the size format drawn there with it.
//!
//! Which page resets a field is not a list of its own any more: it is the field's one home in the settings registry
//! (`settings_spec::PLACEMENT`, design 4.1 and step M25), on the sub-page that draws that home today (`settings_nav::drawn_on`).
//! WHY: the hand-kept lists drifted from the pages in every inventory of the redesign (a field reset by two pages, by none, or by
//! a page that no longer drew it). A field kept with its page without a control of its own (the sidebar's width, the bookmarks
//! bar's height, a migrated switch) is reset by that page too; the reset-all reaches every field a page resets.
//!
//! DirectLook's pages draw most of their settings from a file of its own (`directlook.toml`, [`LookSettings`]): [`look_changed_on`]
//! and [`reset_look_fields`] do for it what the rest does for [`Settings`].
//!
//! This module is pure: it names fields and copies values. The page applies the result through `settings::update`, so the saved
//! file, the dock process, DirectLook's reload and the icon caches all follow the usual path.

use crate::look::config::LookSettings;
use crate::settings::Settings;
use crate::settings_nav::Sub;

/// Fields no reset touches, on any page: the run's bookkeeping and one-time migrations.
///
pub(crate) const KEEP_ALWAYS: &[&str] = &[
    "disk_list_width",
    "background_notice_due",
    "first_start_ms",
    "sidebar_devices_split",
];

/// Fields no reset touches: this machine's own history, the same ones an export leaves out
/// (`settings_transfer::PRIVATE_KEYS`): the last session's tabs and panes, the searches typed, the folders the dialogs last
/// opened in, the recent-items clearing moment, the window's placement — and the
/// picker dialogs' remembered size and pane, the last search's globe position, and the sidebar click's own memory
/// (`sidebar_folded`: "not a choice of Settings", the struct says so) — and what the user removed from Recent
/// (`recent_hidden`, `recent_removed`, paths of this PC, kept out of an export too).
/// `sidebar_groups` is kept by resets but still exported: the user's own groups are no setting a reset should take away.
pub(crate) const KEEP_PRIVATE: &[&str] = &[
    "dialog_folders", "dialog_last_folders",
    "picker_place", "picker_preview_open", "picker_search_everywhere", "picker_size", "props_size",
    "recent_cleared_ms", "saved_sessions", "search_history", "session_active", "session_panes",
    "session_tab_marks", "session_tab_used", "session_tabs", "sidebar_folded", "window", "window_display",
    "recent_hidden", "recent_removed", "sidebar_groups",
    // (the projects are the user's own as the groups are)
    "projects", "project_open", "projects_outside_pinned", "projects_outside_groups",
    // (what Settings itself remembers, M26: the changes the Overview can undo would undo the reset itself, and the page it opens on
    // is no setting)
    "settings_recent", "settings_page",
];

/// DirectLook's own settings, in `directlook.toml` (look/config.rs: a file of its own, so the two processes do not write over each
/// other's changes): the fields each of its pages puts back, by the rule of [`fields_on`] (what the page draws, and the state kept
/// with no control of its own). WHY: the DirectLook pages' "Reset to defaults" reset nothing of this file (design 1.7, inventory-d
/// §6); only the three switches kept in `settings.toml` went back.
pub(crate) const LOOK_FIELDS_ON: &[(Sub, &[&str])] = &[
    (Sub::LookWindow, &["look_auto_reload", "look_backdrop", "look_backdrop_color", "look_close_on_lost_focus", "look_fit_each_file", "look_focus_on_open", "look_hold_to_close", "look_ignore_quicklook", "look_keys_from_list", "look_show_in_taskbar", "look_show_reload", "look_software_render", "look_svg_web", "look_system_wide", "look_text_detect_format", "look_topmost", "look_transition", "look_tray_icon"]),
    (Sub::LookContent, &["look_ext_allow_mode", "look_ext_allowlist", "look_ext_blocklist", "look_f3d", "look_image_theme", "look_loop", "look_muted", "look_pdf_borderless", "look_text_font", "look_text_font_size", "look_text_line_numbers", "look_text_wrap"]),
];

/// DirectLook's bookkeeping, which no reset touches: `look_topmost_settled`, the one-time turn of "Always on top" off was made
/// (`LookSettings::load`); a reset would make it again. And `look_volume`, the volume its player was left at. (Named for the coverage test, which holds the lists against the struct.)
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) const LOOK_KEEP: &[&str] = &["look_topmost_settled", "look_volume"];

/// The DirectLook fields a reset of `sub` puts back (none for a page that is not DirectLook's).
pub fn look_fields_on(sub: Sub) -> Vec<&'static str> {
    LOOK_FIELDS_ON.iter().find(|(s, _)| *s == sub).map(|(_, fields)| fields.to_vec()).unwrap_or_default()
}

/// The DirectLook fields of `look` that a reset of `sub` would put back (for the confirmation).
pub fn look_changed_on(look: &LookSettings, sub: Sub) -> Vec<&'static str> {
    let mine = toml::Table::try_from(look.clone()).unwrap_or_default();
    let theirs = toml::Table::try_from(LookSettings::default()).unwrap_or_default();
    look_fields_on(sub).into_iter().filter(|f| mine.get(*f) != theirs.get(*f)).collect()
}

/// Whether `field` is one of DirectLook's own file that a reset puts back (`look_pictures_open` is not: it is in `settings.toml`).
pub(crate) fn is_look_field(field: &str) -> bool {
    LOOK_FIELDS_ON.iter().any(|(_, fields)| fields.contains(&field))
}

/// Puts these DirectLook fields back to [`LookSettings::default`]'s values, leaving the rest of the file as it is.
pub fn reset_look_fields(look: &mut LookSettings, fields: &[&str]) {
    let defaults = toml::Table::try_from(LookSettings::default()).unwrap_or_default();
    let mut table = toml::Table::try_from(look.clone()).unwrap_or_default();
    for &field in fields {
        // (a field whose default writes no key, "no colour": its key goes)
        match defaults.get(field) {
            Some(value) => {
                table.insert(field.to_string(), value.clone());
            }
            None => {
                table.remove(field);
            }
        }
    }
    match toml::Value::Table(table).try_into::<LookSettings>() {
        Ok(back) => *look = back,
        Err(e) => log::warn!("directlook settings: the reset could not be read back: {e}"),
    }
}

/// Whether a page reset may touch a placed field: a setting of a page, not bookkeeping and not this PC's own history.
fn reset_by_a_page(place: &crate::settings_spec::Place) -> bool {
    place.role != crate::settings_spec::Role::Bookkeeping && !KEEP_PRIVATE.contains(&place.field)
}

/// The sub-page whose reset puts `field` back: the one that draws its home today. `None` for bookkeeping, this PC's own
/// history and a name that is no field.
pub(crate) fn sub_of_field(field: &str) -> Option<Sub> {
    let place = crate::settings_spec::place_of(field).filter(|p| reset_by_a_page(p))?;
    place.page.map(crate::settings_nav::drawn_on)
}

/// The fields drawn on a sub-page: resetting that page puts exactly these back to their defaults.
///
/// Read from the registry (each field's one home, on the sub-page that draws that page), so it is what the page draws, including
/// the settings kept there without a control of their own (the sidebar's pinned folders and hidden sections are set from the
/// sidebar itself, the bookmarks bar's height from its own menu). A link to another page's setting is not its field.
pub fn fields_on(sub: Sub) -> Vec<&'static str> {
    crate::settings_spec::PLACEMENT
        .iter()
        .filter(|p| reset_by_a_page(p) && p.page.map(crate::settings_nav::drawn_on) == Some(sub))
        .map(|p| p.field)
        .collect()
}

/// The fields a reset of `sub` puts back to their defaults in `settings`, leaving everything else as it is. `language` is kept
/// even on the language page (the issue asks for it).
pub fn reset_fields(settings: &mut Settings, sub: Sub) {
    let defaults = Settings::default();
    // (the pinned folders of an open project are the project's: it is put away first, so the reset does not empty it)
    if fields_on(sub).contains(&"pinned") {
        crate::projects::open(settings, None);
    }
    for field in fields_on(sub) {
        if field != "language" {
            copy_field(settings, &defaults, field);
        }
    }
    // (what a theme bundle replaced is put back when the theme goes: after a reset of the theme page it would bring old values back)
    if fields_on(sub).contains(&"theme_folder") {
        settings.before_bundle = None;
    }
}

/// The reset-all (issue 2143): every field that belongs to a page, plus the few that belong to none, back to its default —
/// except the language (kept, as the issue asks) and the [`KEEP_ALWAYS`] / [`KEEP_PRIVATE`] fields above.
pub fn reset_all_fields(settings: &mut Settings) {
    crate::projects::open(settings, None);
    let mut target = Settings::default();
    target.language = settings.language;
    for field in KEEP_ALWAYS.iter().chain(KEEP_PRIVATE.iter()) {
        copy_field(&mut target, settings, field);
    }
    *settings = target;
}

fn copy_field(to: &mut Settings, from: &Settings, field: &str) {
    let from_table = toml::Table::try_from(from.clone()).unwrap_or_default();
    let mut table = toml::Table::try_from(to.clone()).unwrap_or_default();
    match from_table.get(field) {
        Some(value) => {
            table.insert(field.to_string(), value.clone());
        }
        None => {
            table.remove(field);
        }
    }
    if let Ok(restored) = Settings::parse_lenient_pub(&toml::to_string(&table).unwrap_or_default()) {
        *to = restored;
    }
}

/// The fields of `settings` that a reset of `sub` would put back — shown in the confirmation, so the user sees what resets.
/// (The language is not among them even on its own page: it stays.)
pub fn changed_on(settings: &Settings, sub: Sub) -> Vec<&'static str> {
    let defaults = Settings::default();
    let mine = toml::Table::try_from(settings.clone()).unwrap_or_default();
    let theirs = toml::Table::try_from(&defaults).unwrap_or_default();
    fields_on(sub)
        .into_iter()
        .filter(|f| *f != "language" && mine.get(*f) != theirs.get(*f))
        .collect()
}

/// The fields the reset-all would put back in `settings` (for the confirmation).
pub fn changed_all(settings: &Settings) -> Vec<&'static str> {
    let defaults = Settings::default();
    let mine = toml::Table::try_from(settings.clone()).unwrap_or_default();
    let theirs = toml::Table::try_from(&defaults).unwrap_or_default();
    // (every field a page resets: since the resets come from the registry no setting is left to the reset-all alone)
    crate::settings_spec::PLACEMENT
        .iter()
        .filter(|p| reset_by_a_page(p) && p.field != "language" && mine.get(p.field) != theirs.get(p.field))
        .map(|p| p.field)
        .collect()
}
