//! The Overview (notes/settings-redesign/design.md 1.H and 4.10, step M26): the page Settings opens on the first time.
//!
//! No setting lives here. "Most asked" draws the settings people asked about most (the FAQ's order) as mirrors of their homes:
//! the same control, written through the same setter, so this is one of the three places that may draw a setting twice (design
//! 1.0, 6.10). "Features" are the hero switches of the big features as chips. "Recently changed" keeps the last changes, made
//! anywhere, with an Undo. Nothing here is reset, and the search does not note it (it finds each setting at its home only): the
//! rows are plain elements, not the cards that note themselves.

use std::cell::RefCell;

use gpui::{App, AnyElement, InteractiveElement as _, IntoElement, ParentElement, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px};
use rf_ui::tokens::{icon, space, typography};
use rf_ui::{FluentBuilder as _, Icon, IconName as L, h_flex, v_flex};

use crate::settings::{self, Settings};
use crate::settings_nav::{Place, Sub};
use crate::settings_view::{WORDS_MIN, button, mark_found, open_place, path_text, shell};
use crate::t;
use crate::theme::{self, Palette};

/// One tile of "Most asked": the spec it mirrors, its home's field or a preset of a page (design 4.1 ids).
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tile {
    pub id: &'static str,
    /// The title, where the home is not a row the registry names (a preset's card, a part that has no switch yet); else the
    /// row's own title is the tile's.
    pub title: Option<&'static str>,
    /// The page, where it is not the field's home (a preset's).
    pub home: Option<Sub>,
}

const fn tile(id: &'static str, title: Option<&'static str>, home: Option<Sub>) -> Tile {
    Tile { id, title, home }
}

/// The most asked ones: the Open and Save windows, glass, every command in the menu, where folders from other programs open.
pub(crate) const MOST_ASKED: [Tile; 4] = [
    tile("preset:dialogs", Some("Aç / Kaydet pencerelerinde WRFE"), Some(Sub::WindowsDialogs)),
    tile("preset:glass", Some("Cam"), Some(Sub::AppearanceGlass)),
    tile("menu_show_all", Some("Tüm komutları göster"), None),
    tile("launch_in_new_window", Some("Başka programlardan açılan klasörler şurada açılsın"), None),
];

/// The features' hero switches as chips (design 4.10): the field (or `org:` the organizer's own file), the name, the icon.
pub(crate) const FEATURES: [(&str, &str, L); 3] = [
    ("directlook_enabled", "DirectLook", L::Eye),
    ("quick_search", "HyperSearch", L::Search),
    ("org:auto_enabled", "Dosya düzenleyici", L::WandSparkles),
];

/// How many of the last changes are kept (design 6.8), and how many the page shows.
const RECENT_KEPT: usize = 20;
const RECENT_SHOWN: usize = 5;

/// The settings to new versions' settings: what the last update added or renamed, shown with a dot (design 4.10). Empty until a
/// release fills it (M31 draws the dots in the pages too); the part is left out while it is empty.
pub(crate) const NEW_IN: &[(&str, &str)] = &[];

/// Whether the row with this title (as shown) is a setting the running version added or renamed: its title gets the dot (design
/// 4.3, M31). Nothing to look up while the table is empty; else the titles are worked out once per language.
pub(crate) fn is_new_title(title: &str) -> bool {
    if NEW_IN.is_empty() {
        return false;
    }
    thread_local! {
        static NEW_TITLES: RefCell<Option<(crate::i18n::Lang, Vec<String>)>> = const { RefCell::new(None) };
    }
    let lang = crate::i18n::active();
    NEW_TITLES.with(|n| {
        let mut n = n.borrow_mut();
        if n.as_ref().is_none_or(|(l, _)| *l != lang) {
            let titles = NEW_IN
                .iter()
                .filter(|(_, v)| new_in_this_version(v, env!("CARGO_PKG_VERSION")))
                .filter_map(|(f, _)| crate::settings_view::row_of_id(f).and_then(|r| r.1))
                .collect();
            *n = Some((lang, titles));
        }
        n.as_ref().is_some_and(|(_, t)| t.iter().any(|x| x == title))
    })
}

/// Whether a `NEW_IN` version is the running one (a beta of it counts: "1.3.5-beta.1" is new in 1.3.5).
fn new_in_this_version(version: &str, running: &str) -> bool {
    let core = |v: &str| v.trim().trim_start_matches('v').split(['-', '+']).next().unwrap_or("").to_string();
    core(version) == core(running)
}

/// A tile's page, its title as shown, and the title its row is marked by there (`None`: a page with no row of it).
fn target(t: &Tile) -> (Sub, String, Option<String>) {
    if t.title.is_none() {
        if let Some((sub, Some(title))) = crate::settings_view::row_of_id(t.id) {
            return (sub, title.clone(), Some(title));
        }
    }
    let sub = t.home.or_else(|| crate::settings_reset::sub_of_field(t.id)).unwrap_or(Sub::Overview);
    let title = crate::i18n::t(t.title.unwrap_or(t.id)).to_string();
    (sub, title.clone(), Some(title))
}

fn on_off(on: bool) -> &'static str {
    if on { t!("Açık") } else { t!("Kapalı") }
}

/// A tile's value in words and its live control (`None`: the tile only goes to its home).
fn value_and_control(id: &'static str, p: &Palette, s: &Settings, cx: &mut App) -> (String, Option<AnyElement>) {
    use crate::settings_view::{glass_preset_name, glass_preset_select, launch_window_choices, launch_window_control, sw};
    match id {
        "preset:dialogs" => (on_off(crate::wrfe_link::state().dialogs64).to_string(), None),
        "preset:glass" => (glass_preset_name(crate::glass_preset::of(s)).to_string(), Some(glass_preset_select(p, s))),
        "menu_show_all" => (on_off(s.menu_show_all).to_string(), Some(sw("menu-all", p, s.menu_show_all, |s, v| s.menu_show_all = v))),
        "launch_in_new_window" => (launch_window_choices().into_iter().find(|(c, _)| *c == s.launch_in_new_window).map(|(_, l)| l).unwrap_or_default(), Some(launch_window_control(p, s))),
        _ => (String::new(), None),
    }
}

/// Opens a page and marks the row there, as a search result does.
fn go(sub: Sub, mark: Option<String>, window: &mut Window, cx: &mut App) {
    open_place(Place::sub(sub), cx);
    if let Some(m) = mark {
        mark_found(m, window, cx);
    }
    window.refresh();
}

/// The chevron that goes to a setting's home, with the home's path as its tip.
pub(crate) fn go_button(p: &Palette, id: (&'static str, usize), sub: Sub, mark: Option<String>) -> AnyElement {
    let pp = *p;
    rf_ui::a11y::button(div().id(id), path_text(sub))
        .flex_shrink_0()
        .p_1()
        .rounded(theme::RADIUS_SM)
        .cursor_pointer()
        .hover(move |d| d.bg(pp.pressed))
        .tooltip(move |_, cx| rf_ui::tooltip::text(path_text(sub), cx))
        .child(Icon::new(L::ChevronRight).size(icon::SM).text_color(p.text_secondary))
        .on_click(move |_, window, cx| go(sub, mark.clone(), window, cx))
        .into_any_element()
}

/// A row of the page: title, a line under it, what stands at the right.
fn row(p: &Palette, title: String, line: String, right: Vec<AnyElement>) -> AnyElement {
    shell(p)
        .child(
            h_flex()
                .min_h(px(56.))
                .pl_4()
                .pr_2()
                .py_2()
                .gap_x_3()
                .gap_y(space::SM)
                .items_center()
                // (as on the pages' cards, what stands at the right goes under the words when both don't fit: the taskbar layout's
                // long value left its title one letter wide in a tile of two columns)
                .flex_wrap()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(WORDS_MIN))
                        .child(div().text_sm().whitespace_normal().child(title))
                        .when(!line.is_empty(), |d| d.child(typography::CAPTION.apply(div()).whitespace_normal().text_color(p.text_secondary).child(line))),
                )
                .child(h_flex().flex_shrink_0().max_w_full().ml_auto().gap_3().items_center().children(right)),
        )
        .into_any_element()
}

fn heading(p: &Palette, title: &str) -> AnyElement {
    typography::LABEL.apply(div()).pt_5().pb(space::XS).text_color(p.text).child(title.to_string()).into_any_element()
}

/// The Overview's rows (its title and line are drawn by `settings_view::render`; the search box is at the top of the list of pages,
/// above them only when that list is a strip of icons).
pub(crate) fn page(p: &Palette, s: &Settings, cx: &mut App) -> Vec<AnyElement> {
    let mut out = Vec::new();
    // Most asked: two columns, one in a narrow pane (design 4.10)
    out.push(heading(p, t!("En çok sorulanlar")));
    let cols = if crate::settings_view::content_width(cx) < 720. { 1 } else { 2 };
    let targets = drawn(s, |d| d.tiles.clone());
    let tiles: Vec<AnyElement> = MOST_ASKED
        .iter()
        .zip(targets)
        .enumerate()
        .filter_map(|(i, (t, (sub, title, mark)))| {
            // (a home this system leaves out: the Dock's tiles on Linux)
            if !crate::settings_nav::on_this_system(sub) {
                return None;
            }
            let (value, control) = value_and_control(t.id, p, s, cx);
            let mut right: Vec<AnyElement> = control.into_iter().map(|c| div().min_w_0().child(c).into_any_element()).collect();
            right.push(go_button(p, ("ov-go", i), sub, mark));
            Some(row(p, title, value, right))
        })
        .collect();
    out.push(div().grid().grid_cols(cols).gap_2().children(tiles).into_any_element());
    // Features: the hero switches as chips
    out.push(heading(p, t!("Ana özellikler")));
    out.push(h_flex().flex_wrap().gap_2().children(FEATURES.iter().enumerate().map(|(i, &(id, name, ic))| feature_chip(p, s, i, id, name, ic, cx))).into_any_element());
    // Recently changed, with Undo; then how many settings differ from their defaults
    out.push(heading(p, t!("Son değiştirilenler")));
    let rows = drawn(s, |d| d.recent.clone());
    let shown: Vec<(usize, Sub, String, Option<String>, String, i64)> = s
        .settings_recent
        .iter()
        .zip(rows)
        .enumerate()
        .filter_map(|(i, ((_, old, at), row))| {
            let (sub, title, words) = row?;
            Some((i, sub, title?, words, old.clone(), *at))
        })
        .take(RECENT_SHOWN)
        .collect();
    if shown.is_empty() {
        out.push(typography::BODY.apply(div()).px_1().text_color(p.text_secondary).child(t!("Henüz bir ayar değiştirilmedi.")).into_any_element());
    }
    for (i, sub, title, words, old, at) in shown {
        let field = s.settings_recent[i].0.clone();
        // (time, old value and Undo, design 4.6; a value no short word says, a list or a text, is left out as the reset's list does)
        let was = words.map(|w| format!(" · {}", t!("Önceki değer: {v}").replace("{v}", &w))).unwrap_or_default();
        let line = format!("{}{was} · {}", rf_core::format::datetime(at), path_text(sub));
        let undo = button(("ov-undo", i), p, t!("Geri al"), move |window, cx| {
            undo(&field, &old, cx);
            window.refresh();
        });
        out.push(row(p, crate::settings_keys::title_now(&title, s), line, vec![undo, go_button(p, ("ov-recent", i), sub, Some(title))]));
    }
    // (DirectLook's own file counts too, issue 6082: worked out fresh, as it has no change count of its own)
    let changed = drawn(s, |d| d.differ) + crate::settings_changed::look_changed(&crate::look::config::get(cx).clone()).len();
    if changed > 0 {
        // (the Changed view, design 4.6, M29: grouped by page, each with its own reset; the reset-all stays on Backup and reset)
        let title = t!("Varsayılandan farklı ayarlar: {n}").replace("{n}", &changed.to_string());
        let pp = *p;
        let open = rf_ui::a11y::button(div().id(("ov-changed", 0usize)), title.clone())
            .flex_shrink_0()
            .p_1()
            .rounded(theme::RADIUS_SM)
            .cursor_pointer()
            .hover(move |d| d.bg(pp.pressed))
            .child(Icon::new(L::ChevronRight).size(icon::SM).text_color(p.text_secondary))
            .on_click(|_, window, cx| {
                crate::settings_view::set_filter(Some(crate::settings_changed::Filter::Changed), None, cx);
                window.refresh();
            })
            .into_any_element();
        out.push(row(p, title, t!("Her biri şimdiki değeri, varsayılanı ve kendi sıfırlamasıyla").to_string(), vec![open]));
    }
    // New in this version (left out while the table is empty)
    if !NEW_IN.is_empty() {
        out.push(heading(p, t!("Bu sürümde yeni")));
        for (i, (field, _)) in NEW_IN.iter().enumerate() {
            if let Some((sub, Some(title))) = crate::settings_view::row_of_id(field) {
                out.push(row(p, crate::settings_keys::title_now(&title, s), path_text(sub), vec![go_button(p, ("ov-new", i), sub, Some(title))]));
            }
        }
    }
    out
}

/// A feature's state: on, and whether its switch can be used now (the Dock's, while the shell holds it on, cannot).
fn feature_state(id: &str, s: &Settings, cx: &mut App) -> (bool, bool) {
    match id {
        "directlook_enabled" => (s.directlook_enabled, true),
        "quick_search" => (s.quick_search, true),
        "org:auto_enabled" => (crate::organizer::state(cx).file.auto_enabled, true),
        _ => (false, false),
    }
}

/// Turns a feature on or off through its hero switch's own path (DirectLook's wakes or ends its process, the organizer writes its
/// own file).
fn set_feature(id: &'static str, on: bool, window: &mut Window, cx: &mut App) {
    match id {
        "directlook_enabled" => crate::settings_view::set_directlook(on, window, cx),
        "quick_search" => settings::update(cx, |s| s.quick_search = on),
        "org:auto_enabled" => crate::organizer::update(cx, |f| f.auto_enabled = on),
        _ => {}
    }
    window.refresh();
}

fn feature_chip(p: &Palette, s: &Settings, i: usize, id: &'static str, name: &'static str, ic: L, cx: &mut App) -> AnyElement {
    let (on, usable) = feature_state(id, s, cx);
    let pp = *p;
    let label: SharedString = format!("{}: {}", crate::i18n::t(name), on_off(on)).into();
    rf_ui::a11y::toggle_button(h_flex().id(("ov-feature", i)), label.clone(), on)
        .h(px(32.))
        .px_3()
        .gap_2()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(if on { p.accent } else { p.border })
        .when(on, |d| d.bg(p.accent.opacity(0.14)))
        .child(Icon::new(ic).size(icon::SM).text_color(if on { p.accent } else { p.text_secondary }))
        .child(div().text_sm().child(label))
        .when(usable, |d| d.cursor_pointer().hover(move |st| st.bg(pp.pressed)).on_click(move |_, window, cx| set_feature(id, !on, window, cx)))
        .when(!usable, |d| d.opacity(0.55))
        .into_any_element()
}

thread_local! {
    /// The settings as Settings last drew them, as a table, with the change count they had (`settings::changes`): what the next draw
    /// compares with to see what changed. A draw with the same count changed nothing and serialises nothing.
    static SEEN: RefCell<Option<(u64, toml::Table)>> = const { RefCell::new(None) };
    /// What the page drew from the settings at a change count, so that a draw with no change since does not work it out again: how many
    /// settings differ from their defaults (two serialisations of all of them), and the pages and titles of the tiles and of the last
    /// changes (each a walk of the Dock's, the desktop's and the labels' tables). The language is a setting, so its change is counted.
    static DRAWN: RefCell<Option<Drawn>> = const { RefCell::new(None) };
}

struct Drawn {
    changes: u64,
    differ: usize,
    tiles: Vec<(Sub, String, Option<String>)>,
    /// Each last change's page, title and old value in words (worked out for the rows shown only).
    recent: Vec<Option<(Sub, Option<String>, Option<String>)>>,
}

/// The page, the title and the old value in words of each of the last changes, in the list's order (`None`: no row names it now).
/// The old value is worked out for the rows the page shows, the first [`RECENT_SHOWN`] with a title: the settings as they were, with
/// that change put back, said as the row says its value.
fn recent_rows(s: &Settings) -> Vec<Option<(Sub, Option<String>, Option<String>)>> {
    let mut titled = 0;
    s.settings_recent
        .iter()
        .map(|(field, old, _)| {
            let (sub, title) = crate::settings_view::row_of_id(field)?;
            let words = if title.is_some() && titled < RECENT_SHOWN {
                titled += 1;
                with_old_value(s, field, old).and_then(|then| crate::settings_spec::value_words(field, &then))
            } else {
                None
            };
            Some((sub, title, words))
        })
        .collect()
}

/// [`Drawn`] for these settings, worked out again only when they changed since.
fn drawn<T>(s: &Settings, read: impl FnOnce(&Drawn) -> T) -> T {
    let changes = settings::changes();
    DRAWN.with(|d| {
        let mut d = d.borrow_mut();
        if d.as_ref().is_none_or(|d| d.changes != changes) {
            *d = Some(Drawn {
                changes,
                // (the Changed view's rows: a merged choice is one, M29)
                // (the Changed view's cached list: worked out once per change for both)
                differ: crate::settings_changed::changed_now(s).len(),
                tiles: MOST_ASKED.iter().map(target).collect(),
                recent: recent_rows(s),
            });
        }
        read(d.as_ref().expect("just set"))
    })
}

/// Whether a changed field goes into "Recently changed": a setting with a row and a title (not state that the sidebar or a dialog
/// sets, nor bookkeeping or this PC's history, which no Undo should bring back).
fn recordable(field: &str) -> bool {
    use crate::settings_spec::Role;
    crate::settings_spec::place_of(field).is_some_and(|p| matches!(p.role, Role::Hero | Role::Top | Role::Child))
        && !crate::settings_reset::KEEP_PRIVATE.contains(&field)
        // (its Undo writes the old value and nothing else, which leaves these two half put back)
        && !crate::settings_changed::MORE_THAN_A_VALUE.contains(&field)
        && crate::settings_view::row_of_id(field).is_some_and(|r| r.1.is_some())
}

/// The record a changed field is kept under and the fields that record holds: the field alone.
fn record_of(field: &str) -> (String, Vec<String>) {
    (field.to_string(), vec![field.to_string()])
}

/// The list of last changes after `before` became `after` (`None`: nothing worth keeping changed): each changed record once, the
/// newest first with the values of its fields before the change as TOML lines (empty: the file had no key for them), at most
/// [`RECENT_KEPT`].
fn recorded(before: &toml::Table, after: &toml::Table, list: &[(String, String, i64)], now_ms: i64, keep: impl Fn(&str) -> bool) -> Option<Vec<(String, String, i64)>> {
    let mut changed: Vec<(String, Vec<String>)> =
        after.keys().chain(before.keys()).filter(|k| before.get(*k) != after.get(*k)).map(|k| record_of(k)).filter(|(key, _)| keep(key)).collect();
    changed.sort_unstable();
    changed.dedup();
    if changed.is_empty() {
        return None;
    }
    let mut out = list.to_vec();
    for (key, fields) in changed {
        out.retain(|(g, ..)| *g != key);
        let mut olds = toml::Table::new();
        for f in &fields {
            if let Some(v) = before.get(f) {
                olds.insert(f.clone(), v.clone());
            }
        }
        let old = if olds.is_empty() { String::new() } else { toml::to_string(&olds).unwrap_or_default() };
        out.insert(0, (key, old, now_ms));
    }
    out.truncate(RECENT_KEPT);
    Some(out)
}

/// `s` with the fields of `field`'s record back at the values a [`recorded`] line holds (a field the line has no value for loses
/// its key, as the file had none).
fn with_old_value(s: &Settings, field: &str, old: &str) -> Option<Settings> {
    let mut table = toml::Table::try_from(s).ok()?;
    let olds = toml::from_str::<toml::Table>(old).ok().unwrap_or_default();
    for f in record_of(field).1 {
        match olds.get(&f) {
            Some(v) => {
                table.insert(f, v.clone());
            }
            None => {
                table.remove(&f);
            }
        }
    }
    let mut back = Settings::parse_lenient_pub(&toml::to_string(&table).ok()?).ok()?;
    back.settings_recent.retain(|(f, ..)| f != field);
    Some(back)
}

fn undo(field: &str, old: &str, cx: &mut App) {
    let Some(back) = with_old_value(cx.global::<Settings>(), field, old) else {
        log::warn!("settings: the old value of {field} could not be put back");
        return;
    };
    settings::update(cx, move |s| *s = back);
    // (the undo is no change of its own to remember)
    let now = toml::Table::try_from(cx.global::<Settings>()).ok().map(|t| (settings::changes(), t));
    SEEN.with(|x| *x.borrow_mut() = now);
}

/// Called at each draw of Settings: what changed since the last draw goes into "Recently changed" (written after this draw). The
/// first draw only takes the settings as they are; a draw with no change since the last one does nothing.
pub(crate) fn note_changes(s: &Settings, cx: &mut App) {
    let changes = settings::changes();
    if SEEN.with(|x| x.borrow().as_ref().is_some_and(|(c, _)| *c == changes)) {
        return;
    }
    let Ok(now) = toml::Table::try_from(s) else { return };
    let Some((_, before)) = SEEN.with(|x| x.borrow_mut().replace((changes, now.clone()))) else { return };
    let at = chrono::Local::now().timestamp_millis();
    if let Some(list) = recorded(&before, &now, &s.settings_recent, at, recordable) {
        cx.defer(move |cx| settings::update(cx, |s| s.settings_recent = list));
    }
}
