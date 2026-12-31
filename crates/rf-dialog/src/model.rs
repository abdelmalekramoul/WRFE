//! What the app asked of the window, and what the window holds now. No COM here: this part is tested on any system.

use crate::proto::{Control, Item, Kind, Look, Place, Set};

/// The app's own controls, as IFileDialogCustomize builds them up.
#[derive(Debug, Clone, Default)]
pub struct Controls {
    pub list: Vec<Control>,
    /// The group that is being filled (between StartVisualGroup and EndVisualGroup).
    open_group: Option<u32>,
}

/// CDCONTROLSTATEF: enabled 1, visible 2.
pub const ENABLED: u32 = 1;
pub const VISIBLE: u32 = 2;

fn state_of(enabled: bool, visible: bool) -> u32 {
    u32::from(enabled) * ENABLED + u32::from(visible) * VISIBLE
}

impl Controls {
    /// Adds a control. False: the id is taken.
    pub fn add(&mut self, id: u32, kind: Kind, label: &str) -> bool {
        if self.get(id).is_some() {
            return false;
        }
        let group = if kind == Kind::Group { None } else { self.open_group };
        self.list.push(Control { id, kind, label: label.to_string(), enabled: true, visible: true, group, ..Default::default() });
        if kind == Kind::Group {
            self.open_group = Some(id);
        }
        true
    }

    pub fn end_group(&mut self) {
        self.open_group = None;
    }

    pub fn get(&self, id: u32) -> Option<&Control> {
        self.list.iter().find(|c| c.id == id)
    }

    pub fn get_mut(&mut self, id: u32) -> Option<&mut Control> {
        self.list.iter_mut().find(|c| c.id == id)
    }

    /// Something changed in a control by the app's own call; whether the control is there.
    pub fn change(&mut self, id: u32, how: impl FnOnce(&mut Control)) -> bool {
        self.get_mut(id).map(how).is_some()
    }

    /// The app gives a control a new value: the window takes it over from what the user did.
    pub fn set_value(&mut self, id: u32, how: impl FnOnce(&mut Control)) -> bool {
        self.change(id, |c| {
            how(c);
            c.rev += 1;
        })
    }

    pub fn state(&self, id: u32) -> Option<u32> {
        self.get(id).map(|c| state_of(c.enabled, c.visible))
    }

    pub fn set_state(&mut self, id: u32, state: u32) -> bool {
        self.change(id, |c| {
            c.enabled = state & ENABLED != 0;
            c.visible = state & VISIBLE != 0;
        })
    }

    pub fn add_item(&mut self, id: u32, item: u32, label: &str) -> bool {
        let Some(c) = self.get_mut(id) else { return false };
        if c.items.iter().any(|i| i.id == item) {
            return false;
        }
        c.items.push(Item { id: item, label: label.to_string(), enabled: true, visible: true });
        true
    }

    pub fn item_mut(&mut self, id: u32, item: u32) -> Option<&mut Item> {
        self.get_mut(id)?.items.iter_mut().find(|i| i.id == item)
    }

    pub fn item_state(&self, id: u32, item: u32) -> Option<u32> {
        self.get(id)?.items.iter().find(|i| i.id == item).map(|i| state_of(i.enabled, i.visible))
    }

    pub fn set_item_state(&mut self, id: u32, item: u32, state: u32) -> bool {
        self.item_mut(id, item)
            .map(|i| {
                i.enabled = state & ENABLED != 0;
                i.visible = state & VISIBLE != 0;
            })
            .is_some()
    }

    pub fn remove_item(&mut self, id: u32, item: u32) -> bool {
        let Some(c) = self.get_mut(id) else { return false };
        let before = c.items.len();
        c.items.retain(|i| i.id != item);
        if c.chosen == Some(item) {
            c.chosen = None;
            c.rev += 1;
        }
        c.items.len() != before
    }

    pub fn remove_all_items(&mut self, id: u32) -> bool {
        self.set_value(id, |c| {
            c.items.clear();
            c.chosen = None;
        })
    }

    /// One control at most stands out; the last one asked for wins.
    pub fn make_prominent(&mut self, id: u32) -> bool {
        if self.get(id).is_none() {
            return false;
        }
        for c in &mut self.list {
            c.prominent = c.id == id;
        }
        true
    }

    /// Which control stands beside the Open / Save button: the one the app named, or the only one it added when that is of a kind
    /// that can stand there (Windows' rule).
    pub fn beside_the_button(list: &[Control]) -> Option<u32> {
        let can = |c: &Control| matches!(c.kind, Kind::Button | Kind::Check | Kind::Combo | Kind::Menu);
        if let Some(c) = list.iter().find(|c| c.prominent && can(c)) {
            return Some(c.id);
        }
        let mut real = list.iter().filter(|c| !matches!(c.kind, Kind::Group | Kind::OpenDrop));
        match (real.next(), real.next()) {
            (Some(only), None) if can(only) && only.group.is_none() => Some(only.id),
            _ => None,
        }
    }
}

/// The part of the window the app may set and read, and what the window told us it holds.
#[derive(Debug, Clone, Default)]
pub struct Model {
    /// As the app wants it. (Its `controls` are filled in from [`Model::controls`] when it is sent.)
    pub look: Look,
    pub controls: Controls,
    /// Something in it changed since it was last sent.
    pub dirty: bool,
    pub live: Option<Live>,
}

/// The window while it is up.
#[derive(Debug, Clone, Default)]
pub struct Live {
    pub hwnd: isize,
    pub folder: Option<String>,
    pub selection: Vec<String>,
    pub name: String,
    pub filter_index: u32,
    pub view: (u32, u32),
    pub count: u32,
}

impl Model {
    /// The app changed something: `how` does it, and the window hears of it with the next reply.
    pub fn touch<R>(&mut self, how: impl FnOnce(&mut Model) -> R) -> R {
        self.dirty = true;
        how(self)
    }

    /// The look to send, when the app changed something since the last time.
    pub fn news(&mut self) -> Option<Look> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        Some(self.whole_look())
    }

    pub fn whole_look(&self) -> Look {
        Look { controls: self.controls.list.clone(), ..self.look.clone() }
    }

    /// The window goes up: values set from now on are news to it, those before went with the request.
    pub fn begin(&mut self) {
        self.look.name = Set::default();
        self.look.folder = Set::default();
        self.look.filter_index = Set::default();
        self.dirty = false;
        self.live = Some(Live::default());
    }

    pub fn add_place(&mut self, place: Place, on_top: bool) {
        self.look.places.retain(|p| !p.path.eq_ignore_ascii_case(&place.path));
        if on_top {
            self.look.places.insert(0, place);
        } else {
            self.look.places.push(place);
        }
    }
}

/// Whether `folder` is `root` or below it (SetNavigationRoot: the user cannot go above).
pub fn within(root: &str, folder: &str) -> bool {
    let plain = |p: &str| p.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let (root, folder) = (plain(root), plain(folder));
    folder == root || folder.strip_prefix(&root).is_some_and(|rest| rest.starts_with('\\'))
}

/// A GUID the way it is written in the registry, for remembering a folder by it.
pub fn guid_text(d1: u32, d2: u16, d3: u16, d4: [u8; 8]) -> String {
    let tail: String = d4[2..].iter().map(|b| format!("{b:02x}")).collect();
    format!("{d1:08x}-{d2:04x}-{d3:04x}-{:02x}{:02x}-{tail}", d4[0], d4[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controls_are_built_as_the_app_adds_them() {
        let mut c = Controls::default();
        assert!(c.add(1, Kind::Group, "Encoding"));
        assert!(c.add(2, Kind::Combo, ""));
        assert!(c.add_item(2, 0, "UTF-8") && c.add_item(2, 1, "ANSI"));
        assert!(!c.add_item(2, 1, "again"), "an item's id is its own");
        c.end_group();
        assert!(c.add(3, Kind::Check, "&Read only"));
        assert!(!c.add(3, Kind::Edit, ""), "a control's id is its own");
        assert!(!c.add_item(9, 0, "x"), "no such control");
        assert_eq!(c.get(2).unwrap().group, Some(1));
        assert_eq!(c.get(3).unwrap().group, None);
        assert_eq!(c.state(3), Some(ENABLED | VISIBLE));
        assert!(c.set_state(3, VISIBLE));
        assert_eq!((c.state(3), c.state(77)), (Some(VISIBLE), None));
        assert!(c.set_item_state(2, 1, 0));
        assert_eq!(c.item_state(2, 1), Some(0));
        assert_eq!(c.item_state(2, 5), None);
    }

    #[test]
    fn a_value_the_app_sets_counts_up_and_a_state_does_not() {
        let mut c = Controls::default();
        c.add(5, Kind::Check, "x");
        c.set_state(5, ENABLED);
        c.change(5, |c| c.on = true);
        assert_eq!(c.get(5).unwrap().rev, 0, "what the user did is no news to the window");
        c.set_value(5, |c| c.on = false);
        assert_eq!(c.get(5).unwrap().rev, 1);
    }

    #[test]
    fn removing_the_chosen_item_leaves_nothing_chosen() {
        let mut c = Controls::default();
        c.add(1, Kind::Combo, "");
        c.add_item(1, 10, "a");
        c.add_item(1, 11, "b");
        c.set_value(1, |c| c.chosen = Some(11));
        assert!(c.remove_item(1, 10) && c.get(1).unwrap().chosen == Some(11));
        assert!(c.remove_item(1, 11) && c.get(1).unwrap().chosen.is_none());
        assert!(!c.remove_item(1, 11));
        c.add_item(1, 12, "c");
        assert!(c.remove_all_items(1) && c.get(1).unwrap().items.is_empty());
    }

    #[test]
    fn the_only_control_stands_beside_the_button() {
        let mut c = Controls::default();
        c.add(1, Kind::Check, "x");
        assert_eq!(Controls::beside_the_button(&c.list), Some(1));
        c.add(2, Kind::Button, "y");
        assert_eq!(Controls::beside_the_button(&c.list), None, "two of them: neither, unless the app says so");
        assert!(c.make_prominent(2) && !c.make_prominent(9));
        assert_eq!(Controls::beside_the_button(&c.list), Some(2));
        assert!(c.make_prominent(1));
        assert_eq!(Controls::beside_the_button(&c.list), Some(1), "only one at a time");
        let mut text = Controls::default();
        text.add(1, Kind::Text, "only words");
        assert_eq!(Controls::beside_the_button(&text.list), None);
        let mut drop = Controls::default();
        drop.add(1, Kind::OpenDrop, "");
        drop.add(2, Kind::Menu, "Tools");
        assert_eq!(Controls::beside_the_button(&drop.list), Some(2), "the button's own arrow does not count");
    }

    #[test]
    fn the_window_hears_of_a_change_once() {
        let mut m = Model::default();
        m.touch(|m| m.look.title = "before".into());
        m.begin();
        assert_eq!(m.news(), None, "what was set before went with the request");
        m.touch(|m| m.look.name.put("a.txt".into()));
        let look = m.news().unwrap();
        assert_eq!((look.name.rev, look.name.value.as_str(), look.title.as_str()), (1, "a.txt", "before"));
        assert_eq!(m.news(), None);
        m.touch(|m| m.look.name.put("a.txt".into()));
        assert_eq!(m.news().unwrap().name.rev, 2, "the same name set again is news too");
    }

    #[test]
    fn a_place_is_listed_once_and_where_the_app_wants_it() {
        let mut m = Model::default();
        let place = |n: &str, p: &str| Place { name: n.into(), path: p.into() };
        m.add_place(place("A", r"C:\a"), false);
        m.add_place(place("B", r"C:\b"), true);
        m.add_place(place("A2", r"c:\A"), false);
        assert_eq!(m.look.places.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["B", "A2"]);
    }

    #[test]
    fn a_folder_is_within_its_root() {
        assert!(within(r"C:\Work", r"c:\work"));
        assert!(within(r"C:\Work\", r"C:\Work\a\b"));
        assert!(!within(r"C:\Work", r"C:\Workshop"));
        assert!(!within(r"C:\Work", r"C:\"));
        assert!(within(r"C:\", r"C:\anything"));
        assert!(within(r"\\server\share", r"\\server\share\x"));
    }

    #[test]
    fn a_guid_is_written_as_everywhere() {
        assert_eq!(guid_text(0xDC1C5A9C, 0xE88A, 0x4DDE, [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7]), "dc1c5a9c-e88a-4dde-a5a1-60f82a20aef7");
    }
}
