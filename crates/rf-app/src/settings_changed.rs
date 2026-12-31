//! The Changed view and the search's filter chips (notes/settings-redesign/design.md 4.6 and 3.7, step M29).
//!
//! "Changed" lists every setting that differs from its default, grouped by page in the left list's order, each with its value now,
//! its default and a reset of that one row: the Overview's "Settings changed from their defaults" opens it, and a page's own
//! "Changed N" chip opens it for that page alone. The other chips narrow the search's results (or, with an empty box, list every
//! setting) to the new, the experimental and the ones that ask for administrator rights. Private and bookkeeping fields never
//! count: the list is `settings_reset::changed_all`, the reset-all's own list, plus DirectLook's own file
//! (`settings_reset::look_changed_on` for its two pages, issue 6082: its settings were counted nowhere here) and each
//! changed shortcut by its command (issue 6082: all of them together were one unnamed field).

use std::cell::RefCell;
use std::collections::HashSet;

use gpui::{AnyElement, InteractiveElement as _, IntoElement, ParentElement, StatefulInteractiveElement as _, Styled, div, px};
use rf_ui::tokens::{space, typography};
use rf_ui::{FluentBuilder as _, h_flex, v_flex};

use crate::look::config::LookSettings;
use crate::settings::{self, Settings};
use crate::settings_nav::Sub;
use crate::t;
use crate::theme::Palette;

/// A filter chip of the search (design 3.7, M29).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Filter {
    /// The settings that differ from their defaults.
    Changed,
    /// The settings the last update added or renamed (`settings_overview::NEW_IN`).
    New,
    /// The experimental ones: an experimental page's, or a row marked so.
    Experimental,
    /// The ones that ask Windows for administrator rights ([`NEEDS_ADMIN`]).
    Admin,
}

impl Filter {
    pub(crate) const ALL: [Filter; 4] = [Filter::Changed, Filter::New, Filter::Experimental, Filter::Admin];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Filter::Changed => t!("Değiştirilenler"),
            Filter::New => t!("Yeni"),
            Filter::Experimental => t!("Deneysel"),
            Filter::Admin => t!("Yönetici izni isteyenler"),
        }
    }

    /// The heading of the list a chip shows with an empty search box.
    pub(crate) fn heading(self) -> &'static str {
        match self {
            Filter::Changed => t!("Varsayılandan farklı ayarlar"),
            Filter::New => t!("Bu sürümde yeni"),
            Filter::Experimental => t!("Deneysel ayarlar"),
            Filter::Admin => t!("Yönetici izni isteyen ayarlar"),
        }
    }

    /// The view's title: the heading, and the page's name for one page's Changed view.
    pub(crate) fn heading_on(self, page: Option<Sub>) -> String {
        match page {
            Some(sub) => format!("{} · {}", self.heading(), crate::i18n::t(crate::settings_nav::info(sub).shown_name())),
            None => self.heading().to_string(),
        }
    }

    /// Whether the chip is offered: "New" only while the last update added something (a chip that always finds nothing is a
    /// question nobody can answer).
    pub(crate) fn offered(self) -> bool {
        self != Filter::New || !crate::settings_overview::NEW_IN.is_empty()
    }
}


/// The settings whose control does more than write the value: a theme puts back what it replaced (`theme_bundle`), the program's own
/// icon goes onto its shortcuts and windows (`app_icon`). A row's reset asks that code.
pub(crate) const MORE_THAN_A_VALUE: &[&str] = &["theme_folder", "app_icon"];

/// One row of the Changed view.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Changed {
    pub sub: Sub,
    /// The row's title as shown; `None` for a field no row names (it is counted under its page instead).
    pub title: Option<String>,
    /// The fields the row's reset puts back: one, or a merged choice's switches together (`dock_page::merged_row_of`).
    pub fields: Vec<&'static str>,
    /// Its value now and its default in words, where a short word says them.
    pub now: Option<String>,
    pub default: Option<String>,
    /// The command whose shortcut this row is (issue 6082): its reset takes only that command's entry out of
    /// `keybindings`, so the other changed shortcuts stay. `None` for a plain field row.
    pub action: Option<String>,
}

/// Every setting that differs from its default, one row per row of a page, in the left list's order of pages.
pub(crate) fn changed(s: &Settings) -> Vec<Changed> {
    let d = Settings::default();
    let labelled = |f: &str| crate::settings_spec::LABELS.iter().any(|(k, ..)| *k == f);
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out: Vec<Changed> = Vec::new();
    for f in crate::settings_reset::changed_all(s) {
        // (the shortcuts stand by command below, not as the one unnamed `keybindings` field)
        if f == "keybindings" {
            continue;
        }
        let (key, fields) = (f, vec![f]);
        if !seen.insert(key) {
            continue;
        }
        let Some((sub, title)) = crate::settings_view::row_of_id(key).or_else(|| crate::settings_reset::sub_of_field(key).map(|sub| (sub, None))) else {
            continue;
        };
        // (the fields of one row are listed as that row, with one reset for them all: "Toolbar buttons" five times over, each putting
        // back a part, would say less than the count did, issue 6082). The Dock's own rows are merged above
        if labelled(key) && let Some(row) = out.iter_mut().find(|c| c.sub == sub && c.title == title && labelled(c.fields[0])) {
            row.fields.extend(fields);
            continue;
        }
        out.push(Changed { sub, title, fields, now: crate::settings_spec::value_words(key, s), default: crate::settings_spec::value_words(key, &d), action: None });
    }
    out.extend(shortcut_rows(s));
    let order = |sub: Sub| crate::settings_nav::SUBS.iter().position(|i| i.sub == sub).unwrap_or(usize::MAX);
    out.sort_by_key(|c| order(c.sub));
    out
}

/// Each shortcut the user changed or cleared as its own row by command (issue 6082: `keybindings` is one field with no
/// title, so four changed shortcuts counted as one unnamed change and none of them was listed). The row shows the keys
/// now and the built in keys they replaced; a command with no built in keys shows only its keys now. A name no command
/// has still counts, under that name, and its reset takes the entry away.
fn shortcut_rows(s: &Settings) -> Vec<Changed> {
    let entries = crate::command_palette::shortcut_entries();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Changed> = Vec::new();
    for (keys, action) in s.keybindings.pairs() {
        let short = action.strip_prefix("rustyfiles::").unwrap_or(action);
        if !seen.insert(short.to_string()) {
            continue;
        }
        let found = entries.iter().find(|(_, _, a)| a == short);
        out.push(Changed {
            sub: Sub::Shortcuts,
            title: Some(found.map(|(label, _, _)| label.to_string()).unwrap_or_else(|| short.to_string())),
            fields: vec!["keybindings"],
            now: Some(crate::keymap_editor::pretty(keys)),
            default: found.and_then(|(_, built_in, _)| (!built_in.is_empty()).then(|| built_in.to_string())),
            action: Some(short.to_string()),
        });
    }
    out
}

thread_local! {
    /// [`changed`] at a change count (`settings::changes`): every page draws its Changed chip, and the list needs two serialisations
    /// of all the settings, which a draw with nothing changed since must not pay again (review of M26, finding 4).
    static CHANGED: RefCell<Option<(u64, Vec<Changed>)>> = const { RefCell::new(None) };
}

/// [`changed`] for these settings, worked out again only when they changed since.
pub(crate) fn changed_now(s: &Settings) -> Vec<Changed> {
    let n = settings::changes();
    CHANGED.with(|c| {
        let mut c = c.borrow_mut();
        if c.as_ref().is_none_or(|(at, _)| *at != n) {
            *c = Some((n, changed(s)));
        }
        c.as_ref().map(|(_, v)| v.clone()).unwrap_or_default()
    })
}

/// DirectLook's settings that differ from their defaults, one row each on the page that draws it (issue 6082), named by
/// `settings_spec::LOOK_LABELS`. Its bookkeeping never counts: `look_changed_on` names only the fields a page reset touches.
pub(crate) fn look_changed(look: &LookSettings) -> Vec<Changed> {
    use crate::settings_spec::{LOOK_LABELS, look_value_words};
    let d = LookSettings::default();
    let row = |sub: Sub, f: &'static str| Changed {
        sub,
        title: LOOK_LABELS.iter().find(|(k, _)| *k == f).map(|(_, title)| crate::i18n::t(title).to_string()),
        fields: vec![f],
        now: look_value_words(f, look),
        default: look_value_words(f, &d),
        action: None,
    };
    [Sub::LookWindow, Sub::LookContent].into_iter().flat_map(|sub| crate::settings_reset::look_changed_on(look, sub).into_iter().map(move |f| (sub, f))).map(|(sub, f)| row(sub, f)).collect()
}

/// Every changed setting of both files, in the left list's order of pages. DirectLook's rows are worked out fresh: its file
/// has no change count of its own, and its switches update this process's copy as they are used.
pub(crate) fn changed_all_now(s: &Settings, look: &LookSettings) -> Vec<Changed> {
    let mut out = changed_now(s);
    out.extend(look_changed(look));
    let order = |sub: Sub| crate::settings_nav::SUBS.iter().position(|i| i.sub == sub).unwrap_or(usize::MAX);
    out.sort_by_key(|c| order(c.sub));
    out
}

/// `s` with `fields` back at their defaults: through the Dock's own setter where the row is the Dock's (its style keeps the backdrop
/// it needs), else by the default's value as the file would hold it.
pub(crate) fn reset_row(s: &Settings, fields: &[&'static str]) -> Option<Settings> {
    let mut table = toml::Table::try_from(s).ok()?;
    let defaults = toml::Table::try_from(Settings::default()).ok()?;
    for f in fields {
        match defaults.get(*f) {
            Some(v) => {
                table.insert(f.to_string(), v.clone());
            }
            None => {
                table.remove(*f);
            }
        }
    }
    Settings::parse_lenient_pub(&toml::to_string(&table).ok()?).ok()
}

/// `s` with one command's shortcut back at its built in keys: only its entry goes, the other changed shortcuts stay.
pub(crate) fn reset_shortcut(s: &Settings, action: &str) -> Settings {
    let mut back = s.clone();
    back.keybindings.remove(action);
    back
}

/// The pages and titles a chip keeps among the settings found (`None`: the chip keeps by a mark of the row, not by a list).
pub(crate) fn titled(filter: Filter, s: &Settings, look: &LookSettings, page: Option<Sub>) -> Option<HashSet<(Sub, String)>> {
    match filter {
        Filter::Changed => Some(changed_all_now(s, look).into_iter().filter(|c| page.is_none_or(|p| p == c.sub)).filter_map(|c| Some((c.sub, c.title?))).collect()),
        Filter::New => Some(crate::settings_overview::NEW_IN.iter().filter_map(|(f, _)| crate::settings_view::row_of_id(f)).filter_map(|(sub, t)| Some((sub, t?))).collect()),
        Filter::Experimental | Filter::Admin => None,
    }
}

/// Whether a chip keeps a setting found on `sub` with this title. `experimental`: the row or its page is marked so; `titled`: what
/// [`titled`] gave for the chip.
pub(crate) fn keeps(filter: Filter, sub: Sub, title: &str, experimental: bool, titled: Option<&HashSet<(Sub, String)>>) -> bool {
    match filter {
        Filter::Changed | Filter::New => titled.is_some_and(|t| t.contains(&(sub, title.to_string()))),
        Filter::Experimental => experimental || title.contains(&format!("({})", t!("deneysel"))),
        Filter::Admin => false,
    }
}

/// The chips, the active one filled (a click on it again takes it off).
pub(crate) fn chips(p: &Palette, active: Option<Filter>, page: Option<Sub>) -> AnyElement {
    let pp = *p;
    h_flex()
        .flex_wrap()
        .gap_2()
        .pt(space::SM)
        .pb(space::XS)
        .children(Filter::ALL.into_iter().enumerate().filter(|(_, f)| f.offered()).map(|(i, f)| {
            let on = active == Some(f);
            rf_ui::a11y::toggle_button(div().id(("set-filter", i)), f.label(), on)
                .h(px(28.))
                .px_3()
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(if on { p.accent } else { p.border })
                .when(on, |d| d.bg(p.accent.opacity(0.14)))
                .text_sm()
                .cursor_pointer()
                .hover(move |d| d.bg(pp.pressed))
                .child(f.label())
                .on_click(move |_, window, cx| {
                    crate::settings_view::set_filter((!on).then_some(f), if on { None } else { page }, cx);
                    window.refresh();
                })
        }))
        .into_any_element()
}

/// The page's own "Changed N" chip, placed at the right of its title (issue 6083) so appearing never shifts rows down.
/// When `active` is true it shows the filled state and clicking it returns to the full page.
pub(crate) fn page_chip(p: &Palette, s: &Settings, look: &LookSettings, sub: Sub, active: bool) -> Option<AnyElement> {
    let n = changed_all_now(s, look).iter().filter(|c| c.sub == sub).count();
    if n == 0 && !active {
        return None;
    }
    let pp = *p;
    Some(
        rf_ui::a11y::toggle_button(div().id("set-page-changed"), t!("Değiştirilenler: {n}").replace("{n}", &n.to_string()), active)
            .flex_shrink_0()
            .h(px(26.))
            .px_3()
            .flex()
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(p.accent)
            .when(active, |d| d.bg(p.accent.opacity(0.14)))
            .text_xs()
            .text_color(p.accent)
            .cursor_pointer()
            .hover(move |d| d.bg(pp.pressed))
            .child(t!("Değiştirilenler: {n}").replace("{n}", &n.to_string()))
            .on_click(move |_, window, cx| {
                if active {
                    crate::settings_view::set_filter(None, None, cx);
                } else {
                    crate::settings_view::set_filter(Some(Filter::Changed), Some(sub), cx);
                }
                window.refresh();
            })
            .into_any_element(),
    )
}

/// The Changed view (design 4.6): the rows that differ, grouped by page, each with its value now and its default, a reset, and a
/// way to its page. `page`: only that page's (its "Changed N" chip), with a line that says so and leads back. A field no row names
/// (a width that was dragged) is counted under its page.
pub(crate) fn view(p: &Palette, s: &Settings, look: &LookSettings, page: Option<Sub>) -> Vec<AnyElement> {
    let rows: Vec<Changed> = changed_all_now(s, look).into_iter().filter(|c| page.is_none_or(|x| x == c.sub)).collect();
    let mut out: Vec<AnyElement> = Vec::new();
    // (the rest of the page is gone at a click on a small chip, and only that chip, now filled, brought it back)
    if page.is_some() {
        out.push(
            h_flex()
                .gap_3()
                .items_center()
                .pb_1()
                .child(typography::CAPTION.apply(div()).flex_1().min_w_0().px_1().whitespace_normal().text_color(p.text_secondary).child(t!("Yalnızca bu sayfada değiştirdiğiniz ayarlar gösteriliyor.")))
                .child(crate::settings_view::button("set-changed-back", p, t!("Sayfanın tümünü göster"), |window, cx| {
                    crate::settings_view::set_filter(None, None, cx);
                    window.refresh();
                }))
                .into_any_element(),
        );
    }
    if rows.is_empty() {
        out.push(typography::BODY.apply(div()).pt_4().px_1().text_color(p.text_secondary).child(t!("Varsayılanından farklı bir ayar yok.")).into_any_element());
        return out;
    }
    let mut i = 0;
    let mut subs: Vec<Sub> = rows.iter().map(|c| c.sub).collect();
    subs.dedup();
    for (gi, sub) in subs.into_iter().enumerate() {
        // (one page's own list stands under that page's path and title already)
        if page.is_none() {
            out.push(typography::CAPTION.apply(div()).pt_2().px_1().text_color(p.text_secondary).child(crate::settings_view::path_text(sub)).into_any_element());
        }
        let here: Vec<&Changed> = rows.iter().filter(|c| c.sub == sub).collect();
        let unnamed = here.iter().filter(|c| c.title.is_none()).count();
        for c in here.into_iter().filter(|c| c.title.is_some()) {
            let title = c.title.clone().unwrap_or_default();
            let line = match (&c.now, &c.default) {
                // (not "now → default": it read as the change that was made, turned round)
                (Some(now), Some(d)) => format!("{now} · {} {d}", t!("varsayılan:")),
                (Some(now), None) => now.clone(),
                (_, Some(d)) => format!("{} {d}", t!("varsayılan:")),
                _ => String::new(),
            };
            let fields = c.fields.clone();
            let action = c.action.clone();
            let reset = crate::settings_view::button(("set-changed-reset", i), p, t!("Varsayılana döndür"), move |window, cx| {
                match fields.first() {
                    Some(&"theme_folder") => return crate::theme_bundle::select(String::new(), cx),
                    Some(&"app_icon") => return crate::app_icon::set(None, cx),
                    Some(f) if crate::settings_reset::is_look_field(f) => {
                        crate::settings_view::reset_look_rows(&fields, cx);
                        return window.refresh();
                    }
                    _ => {}
                }
                let back = match &action {
                    Some(a) => Some(reset_shortcut(cx.global::<Settings>(), a)),
                    None => reset_row(cx.global::<Settings>(), &fields),
                };
                if let Some(back) = back {
                    settings::update(cx, move |s| *s = back);
                }
                // (a shortcut put back is bound anew at once, as its own row's reset in Settings does)
                if action.is_some() {
                    crate::actions::rebind(cx);
                }
                window.refresh();
            });
            out.push(
                crate::settings_view::shell(p)
                    .child(
                        h_flex()
                            .min_h(px(52.))
                            .pl_4()
                            .pr_2()
                            .py_2()
                            .gap_3()
                            .items_center()
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_sm().whitespace_normal().child(crate::settings_keys::title_now(&title, s)))
                                    .when(!line.is_empty(), |d| d.child(typography::CAPTION.apply(div()).whitespace_normal().text_color(p.text_secondary).child(line))),
                            )
                            .child(reset)
                            .child(crate::settings_overview::go_button(p, ("set-changed-go", i), sub, Some(title))),
                    )
                    .into_any_element(),
            );
            i += 1;
        }
        // (on the page's own list a click could only lead to a page that has no row for them)
        if unnamed > 0 && page.is_some() {
            out.push(
                typography::CAPTION
                    .apply(div())
                    .px_1()
                    .py_1()
                    .whitespace_normal()
                    .text_color(p.text_secondary)
                    .child(crate::organizer::plural(
                        unnamed,
                        t!("Satırı olmayan 1 değişiklik daha var, örneğin sürüklenen bir genişlik ya da sabitlenen bir klasör. Sayfayı sıfırlamak onu da geri alır."),
                        t!("Satırı olmayan {n} değişiklik daha var, örneğin sürüklenen bir genişlik ya da sabitlenen bir klasör. Sayfayı sıfırlamak onları da geri alır."),
                    ))
                    .into_any_element(),
            );
        } else if unnamed > 0 {
            out.push(
                rf_ui::a11y::button(div().id(("set-changed-more", gi)), crate::organizer::plural(unnamed, t!("Bu sayfada 1 değişiklik daha"), t!("Bu sayfada {n} değişiklik daha")))
                    .px_1()
                    .py_1()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(p.text_secondary)
                    .hover(|s| s.text_color(p.text))
                    .on_click(move |_, window, cx| {
                        crate::settings_view::open_place(crate::settings_nav::Place::sub(sub), cx);
                        window.refresh();
                    })
                    .child(crate::organizer::plural(unnamed, t!("Bu sayfada 1 değişiklik daha"), t!("Bu sayfada {n} değişiklik daha")))
                    .into_any_element(),
            );
        }
    }
    out
}
