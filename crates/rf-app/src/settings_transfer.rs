//! Settings › Advanced › Export / Import settings: the settings file made to travel to another PC (issue 432).
//!
//! Two things a plain copy of `settings.toml` got wrong there:
//! - "rustyfiles in Open / Save dialogs" lives in Windows' registry, not in the file, so an export left it out and the other PC kept
//!   its own (on). The export writes it as `open_save_dialogs`, the import sets it.
//! - Paths of the user's own profile (`C:\Users\me\Downloads`, the pinned folders above all) named a folder only this PC has. The
//!   export writes them as `%USERPROFILE%\Downloads`, and the import puts the profile of the PC it runs on back in.


/// Settings that name a program rustyfiles starts, or a file or folder it loads from wherever the value points: a settings file from
/// someone else must not change them without the user saying so (a private security report: an imported file set the Git program,
/// which runs as soon as a Git folder is browsed). [`changed_programs`] finds them in a file; the import asks first.
///
/// The picture behind the window and the Dock's Start icon are files read from wherever their value points (a path on another
/// computer makes Windows sign in there), and Ferry's switches open a listener on the network and say whose files are taken without
/// asking: the same kind of setting, added after the list was made (a second private report, 2026-12-15).
pub const PROGRAM_KEYS: &[&str] = &[
    "git_path",
    "ide_path",
    "terminal_path",
    // (the profile names what the terminal starts)
    "terminal_profile",
    "terminal_arguments",
    "text_editor_path",
    "docx_template",
    "quicklook_path",
    "open_rules",
    "toolbar_commands",
    "app_icon",
    "theme_folder",
    "background_image",
    // (any program may then ask which folders are open)
    "state_api",
];

/// Settings that hold folders. One on another computer makes Windows sign in there as soon as the folder is looked at, so the import
/// asks first when the file brings an address this PC's settings do not have (reported privately). The folders of projects, of sidebar
/// groups and of the Drives section are folders of the sidebar like the pinned ones.
pub const FOLDER_KEYS: &[&str] = &[
    "pinned",
    "startup_pages",
    "new_tab_folder",
    "folder_aliases",
    "drive_places",
    "sidebar_groups",
    "projects",
    "projects_outside_pinned",
    "projects_outside_groups",
    "index_let_in",
    "index_drives",
];


/// What this PC keeps to itself: the history of searches and of the folders open, the sessions, the folders apps' dialogs start in,
/// the weather city, and Ferry's name and inbox. Left out of an export (a private security report: an exported file shared with others
/// carried them), and kept as they are at an import.
pub const PRIVATE_KEYS: &[&str] = &[
    "before_bundle",
    "search_history",
    "session_tabs",
    "session_panes",
    "session_tab_marks",
    "session_tab_used",
    "session_active",
    "saved_sessions",
    "dialog_folders",
    "dialog_last_folders",
    "recent_cleared_ms",
    "recent_hidden",
    "recent_removed",
    "window",
    // (Settings' own memory: what was changed on this PC and where Settings stood, design 6.8)
    "settings_recent",
    "settings_page",
];

/// The keys of [`PROGRAM_KEYS`] whose value in `imported` is another than in `current` (missing counts as empty), and those of
/// [`FOLDER_KEYS`] that bring an address on another computer.
pub fn changed_programs(imported: &toml::Table, current: &toml::Table) -> Vec<&'static str> {
    let programs = PROGRAM_KEYS.iter().copied().filter(|k| imported.get(*k).is_some_and(|v| Some(v) != current.get(*k)));
    let folders = FOLDER_KEYS.iter().copied().filter(|k| {
        let of = |t: &toml::Table| t.get(*k).map(network_addresses).unwrap_or_default();
        let ours = of(current);
        of(imported).iter().any(|a| !ours.contains(a))
    });
    programs.chain(folders).collect()
}

/// The texts in `v` that name a place on another computer (`\\server\share`, with either slash).
fn network_addresses(v: &toml::Value) -> Vec<String> {
    match v {
        toml::Value::String(s) => {
            let slash = |c: Option<char>| matches!(c, Some('\\' | '/'));
            let mut c = s.trim_start().chars();
            if slash(c.next()) && slash(c.next()) { vec![s.to_lowercase()] } else { Vec::new() }
        }
        toml::Value::Array(a) => a.iter().flat_map(network_addresses).collect(),
        toml::Value::Table(t) => t.values().flat_map(network_addresses).collect(),
        _ => Vec::new(),
    }
}
const PROFILE_VAR: &str = "%USERPROFILE%";

/// `value` with a leading `profile` (any letter case, followed by the end or a separator) written as `%USERPROFILE%`.
fn to_portable(value: &str, profile: &str) -> String {
    let p = profile.trim_end_matches(['\\', '/']);
    if p.is_empty() || value.len() < p.len() || !value.is_char_boundary(p.len()) {
        return value.to_string();
    }
    let (head, rest) = value.split_at(p.len());
    if head.eq_ignore_ascii_case(p) && (rest.is_empty() || rest.starts_with(['\\', '/'])) { format!("{PROFILE_VAR}{rest}") } else { value.to_string() }
}

/// `value` with a leading `%USERPROFILE%` (any letter case) replaced by `profile`.
fn from_portable(value: &str, profile: &str) -> String {
    let n = PROFILE_VAR.len();
    // (the variable as a whole path part: "%USERPROFILE%x" is no profile path)
    if value.len() >= n && value.is_char_boundary(n) && value[..n].eq_ignore_ascii_case(PROFILE_VAR) && (value.len() == n || value[n..].starts_with(['\\', '/'])) {
        format!("{}{}", profile.trim_end_matches(['\\', '/']), &value[n..])
    } else {
        value.to_string()
    }
}

/// Every string in `v`, at any depth, passed through `f`.
fn map_strings(v: &mut toml::Value, f: &dyn Fn(&str) -> String) {
    match v {
        toml::Value::String(s) => *s = f(s),
        toml::Value::Array(a) => a.iter_mut().for_each(|x| map_strings(x, f)),
        toml::Value::Table(t) => t.iter_mut().for_each(|(_, x)| map_strings(x, f)),
        _ => {}
    }
}

/// The text of an exported settings file: the settings with the profile's paths made portable.
pub fn export_text(settings: &toml::Table, profile: &str) -> Result<String, toml::ser::Error> {
    let mut t = settings.clone();
    for k in PRIVATE_KEYS {
        t.remove(*k);
    }
    let mut v = toml::Value::Table(t);
    map_strings(&mut v, &|s| to_portable(s, profile));
    let toml::Value::Table(t) = v else { unreachable!() };
    toml::to_string_pretty(&t)
}

/// An exported file read back: the settings text with this PC's profile put in.
pub fn import_text(text: &str, profile: &str) -> Result<String, String> {
    let mut t: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    // (what an older program wrote beside the settings: whether its Open and Save windows were on)
    t.remove("open_save_dialogs");
    for k in PRIVATE_KEYS {
        t.remove(*k);
    }
    let mut v = toml::Value::Table(t);
    map_strings(&mut v, &|s| from_portable(s, profile));
    // (a file that cannot be written back is an error the user hears about and not an empty text that imports as defaults: issue 2635)
    toml::to_string(&v).map_err(|e| e.to_string())
}

/// This PC's profile folder (`%USERPROFILE%`, `$HOME` on Linux and macOS), or nothing to replace when it is not set.
pub fn profile() -> String {
    std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()
}

/// Puts an imported settings text in place. `take_programs` false keeps this PC's programs ([`PROGRAM_KEYS`]). This PC's window, session and private things always stay.
///
/// [`PROGRAM_KEYS`]: crate::settings_transfer::PROGRAM_KEYS
/// False when the text could not be read as settings at all so the caller can say so instead of leaving the old settings in
/// place without a word (issue 2635).
pub fn apply_import(text: String, take_programs: bool, cx: &mut gpui::App) -> bool {
    match crate::settings::Settings::parse_lenient_pub(&text) {
        Err(e) => {
            log::warn!("import settings: the file could not be read as settings: {e}");
            false
        }
        Ok(new) => {
            crate::settings::update(cx, |s| {
                let old = s.clone();
                *s = new;
                // this machine's window placement, session and private things
                s.window = old.window;
                s.session_tabs = old.session_tabs.clone();
                s.session_panes = old.session_panes.clone();
                s.session_tab_marks = old.session_tab_marks.clone();
                s.session_tab_used = old.session_tab_used.clone();
                s.session_active = old.session_active;
                s.saved_sessions = old.saved_sessions.clone();
                s.search_history = old.search_history.clone();
                s.dialog_folders = old.dialog_folders.clone();
                s.dialog_last_folders = old.dialog_last_folders.clone();
                s.recent_cleared_ms = old.recent_cleared_ms;
                s.recent_removed = old.recent_removed.clone();
                s.settings_recent = old.settings_recent.clone();
                s.settings_page = old.settings_page.clone();
s.recent_hidden = old.recent_hidden.clone();
                if !take_programs {
                    s.git_path = old.git_path.clone();
                    s.ide_path = old.ide_path.clone();
                    s.terminal_path = old.terminal_path.clone();
                    // (the profile goes with its terminal)
                    s.terminal_profile = old.terminal_profile.clone();
                    s.terminal_arguments = old.terminal_arguments.clone();
                    s.text_editor_path = old.text_editor_path.clone();
                    s.docx_template = old.docx_template.clone();
                    s.quicklook_path = old.quicklook_path.clone();
                    s.open_rules = old.open_rules.clone();
                    s.toolbar_commands = old.toolbar_commands.clone();
                    s.app_icon = old.app_icon.clone();
                    s.theme_folder = old.theme_folder.clone();
                    s.before_bundle = old.before_bundle.clone();
                    s.background_image = old.background_image.clone();
                    s.state_api = old.state_api;
                    s.pinned = old.pinned.clone();
                    s.startup_pages = old.startup_pages.clone();
                    s.new_tab_folder = old.new_tab_folder.clone();
                    s.folder_aliases = old.folder_aliases.clone();
                    s.drive_places = old.drive_places.clone();
                    s.sidebar_groups = old.sidebar_groups.clone();
                    s.projects = old.projects.clone();
                    s.projects_outside_pinned = old.projects_outside_pinned.clone();
                    s.projects_outside_groups = old.projects_outside_groups.clone();
                    // (which of these projects the pinned folders belong to)
                    s.project_open = old.project_open.clone();
                    s.index_let_in = old.index_let_in.clone();
                    s.index_drives = old.index_drives.clone();
                }
            });
            true
        }
    }
}
