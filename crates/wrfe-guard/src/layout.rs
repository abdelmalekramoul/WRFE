//! Where everything of a page stands. All in pixels of the window; for Arabic the result is mirrored as a whole.

use crate::pages::{Block, Btn, Id, Tone};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Title,
    Section,
    Strong,
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
}

/// How a button looks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Look {
    Primary,
    Plain,
    /// A whole panel with a name, a line of text and the switch.
    Switch { on: bool, text: String },
    Cell(Option<Tone>),
    Nav(bool),
    /// Only words (the other language).
    Quiet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Text { at: Rect, text: String, font: Font, soft: bool },
    Panel { at: Rect, tone: Option<Tone> },
    Mark { at: Rect, tone: Tone },
    Dot { at: Rect },
    Button { at: Rect, id: Id, label: String, look: Look, enabled: bool },
}

impl Item {
    fn rect_mut(&mut self) -> &mut Rect {
        match self {
            Item::Text { at, .. } | Item::Panel { at, .. } | Item::Mark { at, .. } | Item::Dot { at } | Item::Button { at, .. } => at,
        }
    }
    pub fn rect(&self) -> Rect {
        match self {
            Item::Text { at, .. } | Item::Panel { at, .. } | Item::Mark { at, .. } | Item::Dot { at } | Item::Button { at, .. } => *at,
        }
    }
}

/// Sizes at 100 %, turned into pixels by `px`.
pub struct Metrics<'a> {
    pub scale: f32,
    /// How large a text is when it may be this wide: (width, height).
    pub measure: &'a dyn Fn(Font, &str, i32) -> (i32, i32),
}

impl Metrics<'_> {
    pub fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }
}

/// Turns left into right inside `width`.
pub fn mirror(items: &mut [Item], width: i32) {
    for i in items {
        let r = i.rect_mut();
        r.x = width - r.x - r.w;
    }
}

struct Placer<'a> {
    m: &'a Metrics<'a>,
    x: i32,
    w: i32,
    y: i32,
    out: Vec<Item>,
}

impl Placer<'_> {
    fn text(&mut self, x: i32, y: i32, w: i32, font: Font, soft: bool, text: &str) -> i32 {
        if text.is_empty() {
            return 0;
        }
        let (_, h) = (self.m.measure)(font, text, w);
        self.out.push(Item::Text { at: Rect { x, y, w, h }, text: text.into(), font, soft });
        h
    }

    fn button_size(&self, label: &str) -> (i32, i32) {
        let (w, _) = (self.m.measure)(Font::Body, label, i32::MAX / 4);
        ((w + self.m.px(32)).max(self.m.px(88)), self.m.px(34))
    }

    fn button(&mut self, x: i32, y: i32, b: &Btn) -> i32 {
        let (w, h) = self.button_size(&b.label);
        let w = w.min(self.w);
        self.out.push(Item::Button { at: Rect { x, y, w, h }, id: b.id, label: b.label.clone(), look: if b.primary { Look::Primary } else { Look::Plain }, enabled: b.enabled });
        w
    }

    /// A panel with a mark, a name, a text and maybe a button at its end.
    fn panel(&mut self, tone: Tone, tinted: bool, title: &str, text: &str, button: Option<&Btn>) {
        let px = |v| self.m.px(v);
        let (pad, mark) = (px(14), px(20));
        let at = self.out.len();
        self.out.push(Item::Panel { at: Rect::default(), tone: tinted.then_some(tone) });
        let bw = button.map_or(0, |b| self.button_size(&b.label).0 + px(16));
        let (tx, tw) = (self.x + pad + mark + px(12), self.w - 2 * pad - mark - px(12) - bw);
        let mut y = self.y + pad;
        self.out.push(Item::Mark { at: Rect { x: self.x + pad, y, w: mark, h: mark }, tone });
        y += self.text(tx, y, tw, Font::Strong, false, title);
        if !text.is_empty() {
            y += px(2);
            y += self.text(tx, y, tw, Font::Body, true, text);
        }
        let mut h = (y - self.y + pad).max(2 * pad + mark);
        if let Some(b) = button {
            let (w, bh) = self.button_size(&b.label);
            h = h.max(bh + 2 * px(10));
            let y = self.y + (h - bh) / 2;
            self.button(self.x + self.w - pad - w, y, b);
        }
        self.out[at] = Item::Panel { at: Rect { x: self.x, y: self.y, w: self.w, h }, tone: tinted.then_some(tone) };
        self.y += h + px(8);
    }

    fn put(&mut self, b: &Block) {
        let px = |v| self.m.px(v);
        match b {
            Block::Title(t) => {
                self.y += self.text(self.x, self.y, self.w, Font::Title, false, t) + px(8);
            }
            Block::Section(t) => {
                self.y += px(14);
                self.y += self.text(self.x, self.y, self.w, Font::Section, false, t) + px(8);
            }
            Block::Text(t) => {
                // (long lines are hard to read: not wider than a page of a book)
                let w = self.w.min(px(660));
                self.y += self.text(self.x, self.y, w, Font::Body, true, t) + px(12);
            }
            Block::Bullet(t) => {
                let d = px(5);
                let (_, line) = (self.m.measure)(Font::Body, "X", px(400));
                self.out.push(Item::Dot { at: Rect { x: self.x + px(6), y: self.y + (line - d) / 2, w: d, h: d } });
                self.y += self.text(self.x + px(22), self.y, self.w.min(px(660)) - px(22), Font::Body, false, t) + px(8);
            }
            Block::Banner(tone, title, text, button) => {
                self.panel(*tone, true, title, text, button.as_ref());
                self.y += px(4);
            }
            Block::Row(tone, title, text, button) => self.panel(*tone, false, title, text, button.as_ref()),
            Block::Switch { id, title, text, on, enabled } => {
                let pad = px(14);
                let tw = self.w - 2 * pad - px(64);
                let (_, a) = (self.m.measure)(Font::Strong, title, tw);
                let (_, b) = (self.m.measure)(Font::Body, text, tw);
                let h = 2 * pad + a + px(2) + b;
                let at = Rect { x: self.x, y: self.y, w: self.w, h };
                self.out.push(Item::Button { at, id: *id, label: title.clone(), look: Look::Switch { on: *on, text: text.clone() }, enabled: *enabled });
                self.y += h + px(8);
            }
            Block::Buttons(list) => {
                let (mut x, mut row_h) = (self.x, 0);
                for b in list {
                    let (w, h) = self.button_size(&b.label);
                    if x > self.x && x + w > self.x + self.w {
                        x = self.x;
                        self.y += row_h + px(8);
                    }
                    let w = self.button(x, self.y, b);
                    x += w + px(8);
                    row_h = row_h.max(h);
                }
                self.y += row_h + px(12);
            }
            Block::Grid(heads, rows) => {
                let col = px(104);
                let gap = px(8);
                let name_w = (self.w - (heads.len() as i32) * (col + gap)).min(px(360));
                let first = self.x + name_w + gap;
                let mut head_h = 0;
                for (i, h) in heads.iter().enumerate() {
                    head_h = head_h.max(self.text(first + i as i32 * (col + gap), self.y, col, Font::Body, true, h));
                }
                self.y += head_h + px(6);
                for (name, cells) in rows {
                    let bh = px(34);
                    let (_, th) = (self.m.measure)(Font::Body, name, name_w);
                    let h = bh.max(th);
                    self.text(self.x, self.y + (h - th) / 2, name_w, Font::Body, false, name);
                    for (i, c) in cells.iter().enumerate() {
                        let at = Rect { x: first + i as i32 * (col + gap), y: self.y + (h - bh) / 2, w: col, h: bh };
                        // (read out loud, "WRFE" alone says nothing: the row and the column go along)
                        let label = c.label.clone();
                        self.out.push(Item::Button { at, id: c.id, label, look: Look::Cell(c.tone), enabled: c.enabled });
                    }
                    self.y += h + px(6);
                }
                self.y += px(10);
            }
        }
    }
}

/// Places `blocks` in a column of width `w` that begins at (`x`, `y`). Gives the items and where they end.
pub fn place(blocks: &[Block], x: i32, y: i32, w: i32, m: &Metrics) -> (Vec<Item>, i32) {
    let mut p = Placer { m, x, w, y, out: Vec::new() };
    for b in blocks {
        p.put(b);
    }
    (p.out, p.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pages::{Page, View};
    use crate::words::Lang;

    /// Letters of 7 x 18 pixels.
    fn measure(font: Font, text: &str, w: i32) -> (i32, i32) {
        let k = if font == Font::Title { 2 } else { 1 };
        let (mut lines, mut widest) = (0, 0);
        for l in text.split('\n') {
            let len = l.chars().count() as i32 * 7 * k;
            lines += (len / w.max(1)) + 1;
            widest = widest.max(len.min(w));
        }
        (widest, lines * 18 * k)
    }

    fn all_pages() -> Vec<View> {
        let mut out = Vec::new();
        for lang in [Lang::En, Lang::Ar] {
            for page in Page::ALL {
                let mut v = View { lang, page, ..Default::default() };
                v.status.copy = crate::act::Copy::Saved("today".into());
                v.last_show = Some(Default::default());
                out.push(v);
            }
        }
        out
    }

    #[test]
    fn nothing_lies_over_anything_else_or_outside() {
        for scale in [1.0, 1.5, 2.25] {
            let m = Metrics { scale, measure: &measure };
            for w in [420, 700, 1100] {
                let w = m.px(w);
                for v in all_pages() {
                    let (items, end) = place(&v.blocks(), 30, 20, w, &m);
                    let mut solid: Vec<Rect> = Vec::new();
                    for i in &items {
                        let r = i.rect();
                        assert!(r.x >= 30 && r.x + r.w <= 30 + w, "{i:?} in {w}");
                        assert!(r.y >= 20 && r.bottom() <= end, "{i:?} ends at {end}");
                        if matches!(i, Item::Button { .. } | Item::Text { .. }) {
                            for s in &solid {
                                let apart = r.x >= s.x + s.w || s.x >= r.x + r.w || r.y >= s.bottom() || s.y >= r.bottom();
                                assert!(apart, "{i:?} over {s:?} on {:?}", v.page);
                            }
                            solid.push(r);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn mirroring_twice_changes_nothing() {
        let m = Metrics { scale: 1.0, measure: &measure };
        let v = View::default();
        let (items, _) = place(&v.blocks(), 230, 20, 600, &m);
        let mut twice = items.clone();
        mirror(&mut twice, 860);
        assert_ne!(items, twice);
        assert!(twice.iter().all(|i| i.rect().x >= 30));
        mirror(&mut twice, 860);
        assert_eq!(items, twice);
    }
}
