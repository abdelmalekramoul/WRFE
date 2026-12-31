//! The buttons, boxes and lists an app adds to its Open / Save window (Windows calls them "customizations"): an encoding list, "Open as
//! read-only", an "Options…" button. They stand in the strip under the list, drawn by WRFE; what the user does with them is told to
//! the app, and what the app changes is shown.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::*;
use rf_ui::input::{InputEvent, InputState};
use rf_ui::tokens::icon;
use rf_ui::{FluentBuilder as _, Icon, IconName as L, h_flex};
use wrfe_dialog::model::Controls;
use wrfe_dialog::proto::{Control, Event, Item, Kind};

use crate::picker::PickSession;
use crate::theme::{self, Palette};
use crate::workspace::Workspace;

/// What the user did with a control since the app last set its value (`rev`: see `wrfe_dialog::proto::Control::rev`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Done {
    rev: u32,
    on: bool,
    chosen: Option<u32>,
}

struct Edit {
    input: Entity<InputState>,
    rev: u32,
    _sub: Subscription,
}

/// The state of the app's controls in the window.
#[derive(Default)]
pub struct Values {
    done: RefCell<HashMap<u32, Done>>,
    edits: RefCell<HashMap<u32, Edit>>,
}

impl Values {
    /// The tick and the choice a control shows: the user's, until the app sets another one.
    fn of(&self, c: &Control) -> (bool, Option<u32>) {
        match self.done.borrow().get(&c.id).filter(|d| d.rev >= c.rev) {
            Some(d) => (d.on, d.chosen),
            None => (c.on, c.chosen),
        }
    }

    fn set(&self, c: &Control, on: bool, chosen: Option<u32>) {
        self.done.borrow_mut().insert(c.id, Done { rev: c.rev, on, chosen });
    }

    /// Whether the keyboard is in one of the app's edit boxes.
    pub fn focused(&self, window: &Window, cx: &App) -> bool {
        self.edits.borrow().values().any(|e| e.input.read(cx).focus_handle(cx).is_focused(window))
    }
}

/// A label without the marks of its access key: "&Read only" is "Read only", "Save && close" is "Save & close".
pub fn plain(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.peek() == Some(&'&') {
                chars.next();
                out.push('&');
            }
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// The items of the Open / Save button's arrow, with the control's id. None: the button has no arrow.
pub fn arrow(list: &[Control]) -> Option<(u32, Vec<Item>)> {
    let c = list.iter().find(|c| c.kind == Kind::OpenDrop && c.visible)?;
    let items: Vec<Item> = c.items.iter().filter(|i| i.visible).cloned().collect();
    (!items.is_empty()).then_some((c.id, items))
}

/// Makes the text boxes the app added, and puts in what it wrote to them since.
pub fn sync(s: &Rc<PickSession>, window: &mut Window, cx: &mut Context<Workspace>) {
    let boxes: Vec<Control> = s.look.borrow().controls.iter().filter(|c| c.kind == Kind::Edit).cloned().collect();
    for c in boxes {
        let known = s.values.edits.borrow().get(&c.id).map(|e| (e.input.clone(), e.rev));
        match known {
            None => {
                let label = plain(&c.label);
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(label).default_value(c.text.clone()));
                let id = c.id;
                let _sub = cx.subscribe_in(&input, window, move |ws: &mut Workspace, input, ev: &InputEvent, window, cx| match ev {
                    InputEvent::Change => {
                        if let Some(s) = ws.picker() {
                            s.say(Event::Text { id, text: input.read(cx).value().to_string() }, ws, cx);
                        }
                    }
                    InputEvent::PressEnter { .. } => crate::picker::accept(ws, window, cx),
                    _ => {}
                });
                s.values.edits.borrow_mut().insert(c.id, Edit { input, rev: c.rev, _sub });
            }
            Some((input, rev)) if rev < c.rev => {
                if let Some(e) = s.values.edits.borrow_mut().get_mut(&c.id) {
                    e.rev = c.rev;
                }
                if input.read(cx).value() != c.text.as_str() {
                    input.update(cx, |st, cx| st.set_value(c.text.clone(), window, cx));
                }
            }
            Some(_) => {}
        }
    }
}

fn choice(s: &Rc<PickSession>, c: &Control, item: u32, cx: &mut Context<Workspace>, ws: &mut Workspace) {
    if c.kind != Kind::Menu {
        s.values.set(c, false, Some(item));
    }
    s.say(Event::Item { id: c.id, item }, ws, cx);
    cx.notify();
}

/// One control.
fn draw(s: &Rc<PickSession>, c: &Control, height: f32, p: &Palette, cx: &mut Context<Workspace>) -> Option<AnyElement> {
    if !c.visible {
        return None;
    }
    let id = c.id;
    let label: SharedString = plain(&c.label).into();
    let (on, chosen) = s.values.of(c);
    let on_enabled = c.enabled;
    let dim = move |d: Stateful<Div>| if on_enabled { d.cursor_pointer() } else { d.opacity(0.45) };
    Some(match c.kind {
        Kind::Group | Kind::OpenDrop => return None,
        Kind::Separator => div().w(px(1.)).h(px(20.)).flex_shrink_0().bg(p.divider).into_any_element(),
        Kind::Text => div().text_sm().text_color(p.text_secondary).child(label).into_any_element(),
        Kind::Button => {
            let b = dim(rf_ui::a11y::button(div().id(("pick-button", id)), label.clone()))
                .h(px(height))
                .px_3()
                .flex()
                .items_center()
                .rounded(theme::RADIUS_SM)
                .border_1()
                .border_color(p.border)
                .bg(p.card_bg)
                .text_sm()
                .tab_index(0)
                .child(label);
            let hover = p.hover;
            b.when(c.enabled, |d| {
                d.hover(move |d| d.bg(hover)).on_click(cx.listener(move |ws, _, _, cx| {
                    if let Some(s) = ws.picker() {
                        s.say(Event::Button { id }, ws, cx);
                    }
                }))
            })
            .into_any_element()
        }
        Kind::Check => {
            let c = c.clone();
            dim(rf_ui::a11y::checkbox(h_flex().id(("pick-check", id)), label.clone(), on))
                .gap_2()
                .items_center()
                .min_h(px(28.))
                .text_sm()
                .tab_index(0)
                .child(
                    div()
                        .size(px(16.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if on { p.accent } else { p.text_tertiary })
                        .when(on, |d| d.bg(p.accent).child(Icon::new(L::Check).size(icon::XS).text_color(p.accent_text))),
                )
                .child(label)
                .when(c.enabled, |d| {
                    d.on_click(cx.listener(move |ws, _, _, cx| {
                        if let Some(s) = ws.picker() {
                            let on = !s.values.of(&c).0;
                            s.values.set(&c, on, None);
                            s.say(Event::Check { id, on }, ws, cx);
                            cx.notify();
                        }
                    }))
                })
                .into_any_element()
        }
        Kind::Radio => {
            let mut group = h_flex().gap_4().flex_wrap().items_center();
            for i in c.items.iter().filter(|i| i.visible) {
                let (picked, words) = (chosen == Some(i.id), SharedString::from(plain(&i.label)));
                let live = c.enabled && i.enabled;
                let (c2, item) = (c.clone(), i.id);
                group = group.child(
                    rf_ui::a11y::radio(h_flex().id(SharedString::from(format!("pick-radio-{id}-{item}"))), words.clone(), picked)
                        .gap_2()
                        .items_center()
                        .min_h(px(28.))
                        .text_sm()
                        .tab_index(0)
                        .when(live, |d| d.cursor_pointer())
                        .when(!live, |d| d.opacity(0.45))
                        .child(
                            div()
                                .size(px(16.))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .border_1()
                                .border_color(if picked { p.accent } else { p.text_secondary })
                                .when(picked, |d| d.child(div().size(px(8.)).rounded_full().bg(p.accent))),
                        )
                        .child(words)
                        .when(live, |d| {
                            d.on_click(cx.listener(move |ws, _, _, cx| {
                                if let Some(s) = ws.picker() {
                                    choice(&s, &c2, item, cx, ws);
                                }
                            }))
                        }),
                );
            }
            group.into_any_element()
        }
        Kind::Combo | Kind::Menu => {
            let menu = c.kind == Kind::Menu;
            let shown: SharedString = if menu {
                label
            } else {
                chosen.and_then(|i| c.items.iter().find(|x| x.id == i)).map(|i| plain(&i.label)).unwrap_or_default().into()
            };
            let me = cx.entity().downgrade();
            let c = c.clone();
            let field = crate::select_box::select_box_h(format!("pick-list-{id}"), p, shown, height, move |_| {
                c.items
                    .iter()
                    .filter(|i| i.visible)
                    .map(|i| {
                        let (me, c, item) = (me.clone(), c.clone(), i.id);
                        crate::select_box::Choice::new(plain(&i.label), !menu && chosen == Some(item), move |_, cx| {
                            let _ = me.update(cx, |ws, cx| {
                                if let Some(s) = ws.picker() {
                                    choice(&s, &c, item, cx, ws);
                                }
                            });
                        })
                        .disabled(!i.enabled)
                    })
                    .collect()
            });
            // (a menu may be filled by the app when it is about to open: it is told as soon as the pointer is on it)
            let held = div().id(("pick-list-host", id)).child(field).when(menu, |d| {
                d.on_hover(cx.listener(move |ws, over: &bool, _, cx| {
                    if *over && let Some(s) = ws.picker() {
                        s.say(Event::Activating { id }, ws, cx);
                    }
                }))
            });
            // (a list that is off is seen, but the pointer does not reach it)
            if on_enabled {
                held.into_any_element()
            } else {
                div().relative().opacity(0.45).child(held).child(div().id(("pick-list-off", id)).absolute().top_0().left_0().size_full().occlude()).into_any_element()
            }
        }
        Kind::Edit => {
            let input = s.values.edits.borrow().get(&id).map(|e| e.input.clone())?;
            h_flex()
                .relative()
                .gap_2()
                .items_center()
                .when(!label.is_empty(), |d| d.child(div().text_sm().text_color(p.text_secondary).child(label)))
                .child(
                    h_flex()
                        .w(px(200.))
                        .h(px(height))
                        .px_2()
                        .items_center()
                        .rounded(theme::RADIUS_SM)
                        .bg(p.hover)
                        .border_1()
                        .border_color(p.border)
                        .when(!c.enabled, |d| d.opacity(0.45))
                        .child(div().flex_1().min_w_0().child(crate::text_menu::input(&input).appearance(false))),
                )
                .when(!c.enabled, |d| d.child(div().id(("pick-edit-off", id)).absolute().top_0().left_0().size_full().occlude()))
                .into_any_element()
        }
    })
}

/// The app's controls, in the order it added them, a group's behind its name. None: it added none, or the only one stands beside the
/// button ([`beside`]).
pub fn row(s: &Rc<PickSession>, p: &Palette, cx: &mut Context<Workspace>) -> Option<AnyElement> {
    let list = s.look.borrow().controls.clone();
    let apart = Controls::beside_the_button(&list);
    let mut out: Vec<AnyElement> = Vec::new();
    for c in list.iter().filter(|c| Some(c.id) != apart && c.group.is_none()) {
        if c.kind != Kind::Group {
            out.extend(draw(s, c, 30., p, cx));
            continue;
        }
        let inside: Vec<AnyElement> = list.iter().filter(|m| m.group == Some(c.id) && Some(m.id) != apart).filter_map(|m| draw(s, m, 30., p, cx)).collect();
        if c.visible && !inside.is_empty() {
            let label: SharedString = plain(&c.label).into();
            out.push(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .when(!label.is_empty(), |d| d.child(div().text_sm().text_color(p.text_secondary).child(label)))
                    .children(inside)
                    .into_any_element(),
            );
        }
    }
    if out.is_empty() {
        return None;
    }
    // (an app may add very many: they scroll then, so that the list of files keeps its room)
    Some(h_flex().id("pick-app-controls").w_full().max_h(px(150.)).overflow_y_scroll().flex_wrap().gap_x_4().gap_y_2().items_center().children(out).into_any_element())
}

/// The control that stands beside the Open / Save button.
pub fn beside(s: &Rc<PickSession>, p: &Palette, cx: &mut Context<Workspace>) -> Option<AnyElement> {
    let list = s.look.borrow().controls.clone();
    let c = list.iter().find(|c| Some(c.id) == Controls::beside_the_button(&list))?.clone();
    draw(s, &c, 36., p, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_loses_only_its_access_key() {
        assert_eq!(plain("&Read only"), "Read only");
        assert_eq!(plain("Save && close"), "Save & close");
        assert_eq!(plain("End &"), "End");
        assert_eq!(plain("خيارات"), "خيارات");
    }

    #[test]
    fn the_users_choice_stands_until_the_app_sets_another() {
        let v = Values::default();
        let mut c = Control { id: 3, kind: Kind::Check, on: false, rev: 1, ..Default::default() };
        assert_eq!(v.of(&c), (false, None));
        v.set(&c, true, Some(9));
        assert_eq!(v.of(&c), (true, Some(9)));
        // the app changed something else in the meantime: the value it knows is older than the user's
        c.enabled = true;
        assert_eq!(v.of(&c), (true, Some(9)));
        c.rev = 2;
        assert_eq!(v.of(&c), (false, None), "the app set it itself");
    }

    #[test]
    fn the_buttons_arrow_has_only_what_can_be_seen() {
        let item = |id, visible| Item { id, label: "x".into(), enabled: true, visible };
        let mut c = Control { id: 1, kind: Kind::OpenDrop, visible: true, items: vec![item(1, true), item(2, false)], ..Default::default() };
        assert_eq!(arrow(std::slice::from_ref(&c)).map(|(id, i)| (id, i.len())), Some((1, 1)));
        c.items.clear();
        assert_eq!(arrow(&[c]), None);
    }
}
