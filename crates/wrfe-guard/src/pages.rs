//! What stands on each page, as a list of blocks; how it is drawn is in `layout` and `win`. Nothing of Windows here, so the pages are
//! tested as they are.

use std::collections::HashMap;

use wrfe_reg::Feature;

use crate::act::{Copy, Never, Status, Trouble};
use crate::programs::{Got, Program};
use crate::report::{By, Check, Shown};
use crate::words::{Lang, W, fill, in_order};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum Page {
    #[default]
    Start,
    Test,
    Programs,
    Help,
}

impl Page {
    pub const ALL: [Page; 4] = [Page::Start, Page::Test, Page::Programs, Page::Help];
    pub fn name(self) -> W {
        match self {
            Page::Start => W::NavStart,
            Page::Test => W::NavTest,
            Page::Programs => W::NavPrograms,
            Page::Help => W::NavHelp,
        }
    }
}

/// The windows the test page can open: what the test program is told, and the words for it.
pub const SHOWS: [(&str, &str, W); 6] = [
    ("--show", "open", W::RowOpen),
    ("--show", "many", W::RowMany),
    ("--show", "folder", W::RowFolder),
    ("--show", "save", W::RowSave),
    ("--show", "extra", W::RowExtra),
    ("--old", "open", W::RowOld),
];

pub const KINDS: [u32; 2] = [64, 32];

/// Everything that can be pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Id {
    Nav(Page),
    Lang,
    OpenWrfe,
    /// One of [`Feature::ALL`].
    Switch(usize),
    StartAgain,
    StopNow,
    TestNow,
    PutBack,
    Compare,
    OpenBackup,
    CheckNow,
    /// One of [`KINDS`] and one of [`SHOWS`].
    Show(usize, usize),
    NextPrograms,
    CopyResults,
    ClearList,
    /// One of the programs WRFE stepped back for.
    Forgive(usize),
    Licence,
}

impl Id {
    /// The number Windows knows the button by.
    pub fn code(self) -> u16 {
        match self {
            Id::Nav(p) => 100 + p as u16,
            Id::Lang => 110,
            Id::OpenWrfe => 111,
            Id::Switch(i) => 120 + i as u16,
            Id::StartAgain => 130,
            Id::StopNow => 131,
            Id::TestNow => 132,
            Id::PutBack => 133,
            Id::Compare => 134,
            Id::OpenBackup => 135,
            Id::CheckNow => 136,
            Id::NextPrograms => 137,
            Id::CopyResults => 138,
            Id::ClearList => 139,
            Id::Licence => 140,
            Id::Show(k, s) => 200 + (k * 20 + s) as u16,
            Id::Forgive(i) => 300 + i as u16,
        }
    }

    pub fn from(code: u16) -> Option<Id> {
        Some(match code {
            100..=103 => Id::Nav(Page::ALL[(code - 100) as usize]),
            110 => Id::Lang,
            111 => Id::OpenWrfe,
            120..=123 => Id::Switch((code - 120) as usize),
            130 => Id::StartAgain,
            131 => Id::StopNow,
            132 => Id::TestNow,
            133 => Id::PutBack,
            134 => Id::Compare,
            135 => Id::OpenBackup,
            136 => Id::CheckNow,
            137 => Id::NextPrograms,
            138 => Id::CopyResults,
            139 => Id::ClearList,
            140 => Id::Licence,
            200..=239 => {
                let (k, s) = ((code - 200) as usize / 20, (code - 200) as usize % 20);
                if s >= SHOWS.len() {
                    return None;
                }
                Id::Show(k, s)
            }
            300..=399 => Id::Forgive((code - 300) as usize),
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Bad,
    Warn,
    Info,
    /// Not known yet.
    Wait,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Btn {
    pub id: Id,
    pub label: String,
    pub primary: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub id: Id,
    pub label: String,
    pub tone: Option<Tone>,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Title(String),
    Section(String),
    Text(String),
    /// A colored panel that says how things stand.
    Banner(Tone, String, String, Option<Btn>),
    Switch { id: Id, title: String, text: String, on: bool, enabled: bool },
    Row(Tone, String, String, Option<Btn>),
    Bullet(String),
    Buttons(Vec<Btn>),
    /// Column heads, then rows of a name and one button per column.
    Grid(Vec<String>, Vec<(String, Vec<Cell>)>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum CheckState {
    #[default]
    Not,
    Running,
    Done(Check),
    NoProgram(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub tone: Tone,
    pub title: String,
    pub text: String,
}

/// Everything the pages are made from.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub lang: Lang,
    pub page: Page,
    /// Why this PC cannot use WRFE for file windows at all.
    pub never: Option<Never>,
    pub status: Status,
    /// For [`KINDS`].
    pub checks: [CheckState; 2],
    pub shows: HashMap<(usize, usize), By>,
    pub last_show: Option<Shown>,
    /// A test window is open.
    pub showing: bool,
    pub programs: Vec<Program>,
    /// Programs WRFE stepped back for.
    pub fell: Vec<String>,
    /// What the last press came to; on top of the page it was pressed on.
    pub note: Option<(Page, Note)>,
}

impl View {
    pub fn w(&self, w: W) -> String {
        in_order(w.of(self.lang))
    }

    fn f(&self, w: W, with: &[&str]) -> String {
        fill(w.of(self.lang), with)
    }

    fn btn(&self, id: Id, w: W, primary: bool) -> Btn {
        Btn { id, label: self.w(w), primary, enabled: true }
    }

    pub fn note(&mut self, tone: Tone, title: String, text: String) {
        self.note = Some((self.page, Note { tone, title, text }));
    }

    /// What went wrong, as a heading and a text.
    pub fn trouble(&self, t: &Trouble) -> (String, String) {
        match t {
            Trouble::Never(n) => (self.w(W::NeverTitle), self.w(if *n == Never::Arm { W::NeverArm } else { W::NeverSmart })),
            Trouble::MissingFile(f) => (self.w(W::FileMissing), self.f(W::FileMissingText, &[f])),
            Trouble::NotLoaded(bits, e) => (self.f(W::NotLoaded, &[&bits.to_string()]), self.f(W::NotLoadedText, &[e])),
            Trouble::Other(e) => (self.w(W::ChangeFailed), e.clone()),
        }
    }

    /// Several of them as one text, for a message box.
    pub fn troubles(&self, all: &[Trouble]) -> String {
        all.iter().map(|t| self.trouble(t)).map(|(a, b)| format!("{a}\n{b}")).collect::<Vec<_>>().join("\n\n")
    }

    /// The kinds of programs that got Windows' own window back because WRFE's DLL could not be loaded there any more.
    pub fn gave_back(&self, what: &[(Feature, String)]) -> String {
        let mark = if self.lang.rtl() { "\u{200E}" } else { "" };
        let kinds: Vec<String> = what
            .iter()
            .filter_map(|(f, e)| {
                let bits = match f {
                    Feature::Dialogs64 => 64,
                    Feature::Dialogs32 => 32,
                    _ => return None,
                };
                Some(format!("{mark}{bits}-bit{mark} ({e})"))
            })
            .collect();
        self.f(W::GaveBack, &[&kinds.join(", ")])
    }

    fn checking(&self) -> bool {
        self.checks.contains(&CheckState::Running)
    }

    pub fn blocks(&self) -> Vec<Block> {
        let mut out = match self.page {
            Page::Start => self.start(),
            Page::Test => self.test(),
            Page::Programs => self.programs(),
            Page::Help => self.help(),
        };
        if let Some((page, n)) = &self.note
            && *page == self.page
        {
            out.insert(1, Block::Banner(n.tone, n.title.clone(), n.text.clone(), None));
        }
        out
    }

    fn state_banner(&self) -> Block {
        let s = &self.status;
        let (a, b) = (s.on[0], s.on[1]);
        if s.stopped {
            return Block::Banner(Tone::Warn, self.w(W::Stopped), self.w(W::StoppedText), Some(self.btn(Id::StartAgain, W::StartAgain, true)));
        }
        if let Some(f) = &s.missing {
            return Block::Banner(Tone::Bad, self.w(W::FileMissing), self.f(W::FileMissingText, &[f]), None);
        }
        if let Some(n) = self.never.filter(|_| !a && !b) {
            let (title, text) = self.trouble(&Trouble::Never(n));
            return Block::Banner(Tone::Warn, title, text, None);
        }
        match (a, b) {
            (true, true) => Block::Banner(Tone::Good, self.w(W::BothOn), self.w(W::BothOnText), Some(self.btn(Id::TestNow, W::TestNow, true))),
            (false, false) => Block::Banner(Tone::Info, self.w(W::AllOff), self.w(W::AllOffText), None),
            _ => Block::Banner(Tone::Warn, self.f(W::OneOn, &[if a { "64" } else { "32" }]), self.w(W::OneOnText), None),
        }
    }

    fn start(&self) -> Vec<Block> {
        let s = &self.status;
        let mut out = vec![Block::Title(self.w(W::StartTitle)), Block::Text(self.w(W::StartIntro)), self.state_banner()];
        let broken = matches!(s.copy, Copy::Broken(_));
        for (i, (title, text)) in
            [(W::Sw64, W::Sw64Text), (W::Sw32, W::Sw32Text), (W::SwFolders, W::SwFoldersText), (W::SwStartup, W::SwStartupText)].into_iter().enumerate()
        {
            let text = match &s.another[i] {
                Some(t) => self.f(W::TakenOver, &[t]),
                None => self.w(text),
            };
            out.push(Block::Switch { id: Id::Switch(i), title: self.w(title), text, on: s.on[i], enabled: !broken && (i > 1 || s.on[i] || self.never.is_none()) });
        }
        out.push(Block::Section(self.w(W::WayBack)));
        match &s.copy {
            Copy::None => out.push(Block::Row(Tone::Info, self.w(W::NotSavedRow), self.w(W::NotSavedRowText), None)),
            Copy::Saved(at) => {
                out.push(Block::Row(Tone::Good, self.w(W::SavedRow), self.f(W::SavedRowText, &[at]), None));
                out.push(Block::Buttons(vec![
                    self.btn(Id::PutBack, W::PutBack, false),
                    self.btn(Id::Compare, W::Compare, false),
                    self.btn(Id::OpenBackup, W::OpenBackup, false),
                ]));
            }
            Copy::Broken(e) => out.push(Block::Row(Tone::Bad, self.w(W::BackupBroken), self.f(W::BackupBrokenText, &[e]), Some(self.btn(Id::OpenBackup, W::OpenBackup, false)))),
        }
        out
    }

    /// What the automatic check says about one kind of program.
    fn check_row(&self, k: usize) -> Block {
        let kind = self.f(W::Kind, &[&KINDS[k].to_string()]);
        let (tone, text) = match &self.checks[k] {
            CheckState::Not => (Tone::Wait, self.w(W::NotChecked)),
            CheckState::Running => (Tone::Wait, self.w(W::Checking)),
            CheckState::NoProgram(e) => (Tone::Bad, self.f(W::CheckNoProgram, &[e])),
            CheckState::Done(c) if !c.ours && self.status.stopped => (Tone::Warn, self.w(W::StoppedText)),
            CheckState::Done(c) if !c.ours && !self.status.on[k] => (Tone::Warn, self.w(W::CheckOffState)),
            CheckState::Done(c) if !c.ours => (Tone::Bad, self.f(W::CheckOther, &[&c.open_from])),
            CheckState::Done(c) if !c.way_ok() => {
                // (nothing came through: the answer's own error says more than every event that is missing with it)
                let bad: Vec<String> = c.way.iter().filter(|s| !s.ok).take(3).map(|s| if s.note.is_empty() { s.name.clone() } else { format!("{} ({})", s.name, s.note) }).collect();
                (if self.status.stopped { Tone::Warn } else { Tone::Bad }, self.f(W::CheckWay, &[&bad.join(", ")]))
            }
            CheckState::Done(c) if c.commands_ok() < c.commands.len() => {
                let bad: Vec<String> = c.commands.iter().filter(|s| !s.ok).take(4).map(|s| s.name.clone()).collect();
                let (n, of) = ((c.commands.len() - c.commands_ok()).to_string(), c.commands.len().to_string());
                (Tone::Warn, self.f(W::CheckCommands, &[&n, &of, &bad.join(", ")]))
            }
            CheckState::Done(c) => (Tone::Good, self.f(W::CheckGood, &[&c.commands.len().to_string(), &c.way_ms.to_string()])),
        };
        Block::Row(tone, kind, text, None)
    }

    fn test(&self) -> Vec<Block> {
        let mut out = vec![Block::Title(self.w(W::TestTitle)), Block::Text(self.w(W::TestIntro)), Block::Section(self.w(W::Step1)), Block::Text(self.w(W::Step1Text))];
        let go = Btn { id: Id::CheckNow, label: self.w(if self.checking() { W::Checking } else { W::CheckNow }), primary: true, enabled: !self.checking() };
        out.push(Block::Buttons(vec![go]));
        out.push(self.check_row(0));
        out.push(self.check_row(1));
        out.push(Block::Section(self.w(W::Step2)));
        out.push(Block::Text(self.w(W::Step2Text)));
        if self.showing {
            out.push(Block::Banner(Tone::Info, self.w(W::Checking), self.w(W::WindowOpen), None));
        } else if let Some(s) = &self.last_show {
            let bits = s.bits.to_string();
            let (tone, title) = match s.by {
                By::Wrfe => (Tone::Good, W::ResultWrfe),
                By::Windows => (Tone::Warn, W::ResultWindows),
                By::Nobody => (Tone::Bad, W::ResultNobody),
            };
            let mut text = if s.cancelled { self.w(W::Cancelled) } else { self.f(W::Picked, &[&s.paths.join("  |  ")]) };
            if !s.error.is_empty() {
                text = s.error.clone();
            }
            if !s.extra.is_empty() {
                text = format!("{text}\n{}", s.extra);
            }
            out.push(Block::Banner(tone, self.f(title, &[&bits]), text, None));
        }
        let rows = |which: std::ops::Range<usize>| -> Vec<(String, Vec<Cell>)> {
            which
                .map(|s| {
                    let cells = (0..KINDS.len())
                        .map(|k| {
                            let by = self.shows.get(&(k, s));
                            Cell {
                                id: Id::Show(k, s),
                                label: self.w(match by {
                                    Some(By::Wrfe) => W::WasWrfe,
                                    Some(By::Windows) => W::WasWindows,
                                    _ => W::TryIt,
                                }),
                                tone: match by {
                                    Some(By::Wrfe) => Some(Tone::Good),
                                    // (the old kind is Windows' own by design: no warning there)
                                    Some(By::Windows) if s == 5 => Some(Tone::Info),
                                    Some(By::Windows) => Some(Tone::Warn),
                                    _ => None,
                                },
                                enabled: !self.showing,
                            }
                        })
                        .collect();
                    (self.w(SHOWS[s].2), cells)
                })
                .collect()
        };
        let mark = if self.lang.rtl() { "\u{200E}" } else { "" };
        let heads: Vec<String> = KINDS.iter().map(|k| format!("{mark}{k}-bit{mark}")).collect();
        out.push(Block::Grid(heads.clone(), rows(0..5)));
        out.push(Block::Buttons(vec![self.btn(Id::NextPrograms, W::NextPrograms, true)]));
        out.push(Block::Section(self.w(W::OldKind)));
        out.push(Block::Text(self.w(W::OldKindText)));
        out.push(Block::Grid(heads, rows(5..6)));
        out
    }

    /// Why a program got Windows' own window, in words.
    fn why(&self, log: &str) -> String {
        self.w(if log.contains("listed") || log.contains("WRFE_WINDOWS_DIALOG") {
            W::WhyListed
        } else if log.contains("switched off") || log.contains("WRFE_DIALOG_OFF") {
            W::WhyOff
        } else if log.contains("ended in the middle") {
            W::WhyFell
        } else {
            W::WhyNoAnswer
        })
    }

    /// One program of the list: how it went, and the words for it.
    pub fn program(&self, p: &Program) -> (Tone, String) {
        let (tone, mut text) = match &p.got {
            Got::Wrfe => (Tone::Good, self.w(W::GotWrfe)),
            Got::Asking => (Tone::Wait, self.w(W::GotAsking)),
            Got::Windows(why) => (Tone::Warn, format!("{}: {}", self.w(W::GotWindows), self.why(why))),
        };
        if p.bits != 0 {
            let mark = if self.lang.rtl() { "\u{200E}" } else { "" };
            text.push_str(&format!(" · {mark}{}-bit{mark}", p.bits));
        }
        text.push_str(" · ");
        text.push_str(&if p.times == 1 { self.w(W::Once) } else { self.f(W::Times, &[&p.times.to_string()]) });
        (tone, text)
    }

    fn programs(&self) -> Vec<Block> {
        let mut out = vec![Block::Title(self.w(W::ProgramsTitle)), Block::Text(self.w(W::ProgramsIntro)), Block::Section(self.w(W::Tried))];
        if self.programs.is_empty() {
            out.push(Block::Row(Tone::Wait, self.w(W::NoneYet), String::new(), None));
        }
        for p in self.programs.iter().take(40) {
            let (tone, text) = self.program(p);
            let fell = self.fell.iter().position(|f| f.eq_ignore_ascii_case(&p.name)).filter(|i| *i < 100);
            out.push(Block::Row(tone, p.name.clone(), text, fell.map(|i| self.btn(Id::Forgive(i), W::TryAgain, false))));
        }
        if !self.programs.is_empty() {
            out.push(Block::Buttons(vec![self.btn(Id::CopyResults, W::CopyResults, false), self.btn(Id::ClearList, W::ClearList, false)]));
        }
        out.push(Block::Section(self.w(W::Ideas)));
        out.extend([W::Idea1, W::Idea2, W::Idea3, W::Idea4, W::Idea5].map(|i| Block::Bullet(self.w(i))));
        out
    }

    fn help(&self) -> Vec<Block> {
        let kept = wrfe_dialog::proto::BUILT_IN_WINDOWS_APPS.iter().filter(|a| **a != "PickerHost.exe").copied().collect::<Vec<_>>().join(", ");
        let stop = if self.status.stopped { self.btn(Id::StartAgain, W::StartAgain, true) } else { self.btn(Id::StopNow, W::StopNow, false) };
        vec![
            Block::Title(self.w(W::HelpTitle)),
            Block::Section(self.w(W::IfProblem)),
            Block::Text(self.w(if self.status.stopped { W::StoppedText } else { W::StopText })),
            Block::Buttons(vec![stop]),
            Block::Section(self.w(W::ByHand)),
            Block::Text(self.w(W::ByHandText)),
            Block::Buttons(vec![self.btn(Id::OpenBackup, W::OpenBackup, false)]),
            Block::Section(self.w(W::KeepsTitle)),
            Block::Bullet(self.w(W::Keeps1)),
            Block::Bullet(self.w(W::Keeps2)),
            Block::Bullet(self.w(W::Keeps3)),
            Block::Bullet(self.f(W::Keeps4, &[&kept])),
            Block::Section(self.w(W::WhatChanges)),
            Block::Text(self.w(W::WhatChangesText)),
            Block::Section(self.w(W::Removing)),
            Block::Text(self.w(W::RemovingText)),
            Block::Text(self.f(W::About, &[env!("CARGO_PKG_VERSION")])),
            Block::Buttons(vec![self.btn(Id::Licence, W::ShowLicence, false)]),
        ]
    }

    /// The results as text, to send to somebody. Always in English: whoever helps reads that.
    pub fn as_text(&self, windows: &str) -> String {
        let mut out = format!("WRFE {} on {windows}\n", env!("CARGO_PKG_VERSION"));
        let s = &self.status;
        for (i, f) in Feature::ALL.iter().enumerate() {
            let other = s.another[i].as_deref().map(|t| format!(" (another program: {t})")).unwrap_or_default();
            out.push_str(&format!("{f:?}: {}{other}\n", if s.on[i] { "on" } else { "off" }));
        }
        if s.stopped {
            out.push_str("stopped everywhere\n");
        }
        for (k, c) in self.checks.iter().enumerate() {
            let bits = KINDS[k];
            match c {
                CheckState::Done(c) => {
                    out.push_str(&format!("check {bits}-bit: from {}; commands {}/{}; way {} ({} ms)\n", c.open_from, c.commands_ok(), c.commands.len(), if c.way_ok() { "ok" } else { "NOT ok" }, c.way_ms));
                    for s in c.commands.iter().chain(&c.way).filter(|s| !s.ok) {
                        out.push_str(&format!("  not ok: {} {}\n", s.name, s.note));
                    }
                }
                CheckState::NoProgram(e) => out.push_str(&format!("check {bits}-bit: did not run: {e}\n")),
                _ => out.push_str(&format!("check {bits}-bit: not done\n")),
            }
        }
        let mut shown: Vec<_> = self.shows.iter().collect();
        shown.sort_by_key(|(k, _)| **k);
        for ((k, s), by) in shown {
            out.push_str(&format!("{} {}, {}-bit: {by:?}\n", SHOWS[*s].0.trim_start_matches('-'), SHOWS[*s].1, KINDS[*k]));
        }
        for p in &self.programs {
            let got = match &p.got {
                Got::Wrfe => "WRFE".to_string(),
                Got::Asking => "asking".to_string(),
                Got::Windows(w) if w.is_empty() => "Windows (no answer from WRFE)".to_string(),
                Got::Windows(w) => format!("Windows ({w})"),
            };
            out.push_str(&format!("{} ({}-bit, {}x): {got}\n", p.name, p.bits, p.times));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::Step;

    fn ids(blocks: &[Block]) -> Vec<Id> {
        blocks
            .iter()
            .flat_map(|b| match b {
                Block::Banner(_, _, _, Some(b)) | Block::Row(_, _, _, Some(b)) => vec![b.id],
                Block::Switch { id, .. } => vec![*id],
                Block::Buttons(b) => b.iter().map(|b| b.id).collect(),
                Block::Grid(_, rows) => rows.iter().flat_map(|(_, c)| c.iter().map(|c| c.id)).collect(),
                _ => vec![],
            })
            .collect()
    }

    fn view(lang: Lang) -> View {
        let mut v = View { lang, ..Default::default() };
        v.status.on = [true, true, false, false, true];
        v.status.copy = Copy::Saved("31 December".into());
        v.programs = vec![
            Program { name: "a.exe".into(), bits: 64, got: Got::Wrfe, at: 1, times: 2 },
            Program { name: "B.exe".into(), bits: 32, got: Got::Windows("this program ended in the middle of a WRFE window before".into()), at: 1, times: 1 },
        ];
        v.fell = vec!["b.exe".into()];
        v
    }

    #[test]
    fn every_button_has_a_number_of_its_own_that_leads_back_to_it() {
        for lang in [Lang::En, Lang::Ar] {
            for page in Page::ALL {
                let mut v = view(lang);
                v.page = page;
                let mut seen = std::collections::HashSet::new();
                for id in ids(&v.blocks()) {
                    assert_eq!(Id::from(id.code()), Some(id));
                    assert!(seen.insert(id.code()), "{id:?} twice on {page:?}");
                }
            }
        }
        for id in [Id::Lang, Id::OpenWrfe].into_iter().chain(Page::ALL.map(Id::Nav)) {
            assert_eq!(Id::from(id.code()), Some(id));
        }
    }

    #[test]
    fn the_start_page_says_how_things_stand() {
        let mut v = view(Lang::En);
        let banner = |v: &View| match &v.blocks()[2] {
            Block::Banner(t, title, _, b) => (*t, title.clone(), b.as_ref().map(|b| b.id)),
            other => panic!("{other:?}"),
        };
        assert_eq!(banner(&v), (Tone::Good, W::BothOn.of(Lang::En).into(), Some(Id::TestNow)));
        v.status.on = [false, true, false, false, true];
        assert!(banner(&v).1.contains("32-bit programs only"));
        v.status.on = [false; 5];
        assert_eq!(banner(&v).0, Tone::Info);
        v.status.missing = Some(r"C:\x\WRFE.exe".into());
        assert_eq!(banner(&v).0, Tone::Bad);
        v.status.stopped = true;
        assert_eq!(banner(&v).2, Some(Id::StartAgain));
        // a copy that cannot be read: nothing can be switched
        v.status.copy = Copy::Broken("x".into());
        assert!(v.blocks().iter().all(|b| !matches!(b, Block::Switch { enabled: true, .. })));
        assert!(!ids(&v.blocks()).contains(&Id::PutBack));
    }

    #[test]
    fn a_pc_that_cannot_is_told_so_and_its_switches_stay_off() {
        for lang in [Lang::En, Lang::Ar] {
            for n in [Never::Arm, Never::SmartAppControl] {
                let mut v = view(lang);
                (v.never, v.status.on) = (Some(n), [false; 5]);
                let on: Vec<bool> = v.blocks().iter().filter_map(|b| if let Block::Switch { enabled, .. } = b { Some(*enabled) } else { None }).collect();
                assert_eq!(on, [false, false, true, true]);
                assert!(matches!(&v.blocks()[2], Block::Banner(Tone::Warn, t, ..) if *t == v.w(W::NeverTitle)));
            }
        }
    }

    #[test]
    fn trouble_is_said_in_words() {
        let v = view(Lang::En);
        let all = [Trouble::NotLoaded(32, "0x800711C7".into()), Trouble::MissingFile(r"C:\x.dll".into()), Trouble::Never(Never::Arm), Trouble::Other("why".into())];
        let text = v.troubles(&all);
        for part in ["32-bit", "0x800711C7", r"C:\x.dll", "ARM", "why"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        let back = v.gave_back(&[(Feature::Dialogs32, "gone".into()), (Feature::Folders, "x".into())]);
        assert!(back.contains("32-bit (gone)") && !back.contains("64-bit"), "{back}");
    }

    #[test]
    fn the_check_says_what_is_wrong() {
        let mut v = view(Lang::En);
        let step = |ok| Step { name: "Open: X".into(), ok, note: String::new() };
        let good = Check { bits: 64, open_from: r"C:\wrfe_dialog.dll".into(), ours: true, commands: vec![step(true)], way: vec![step(true)], way_ms: 90, ..Default::default() };
        let tone = |v: &View, k: usize| match v.check_row(k) {
            Block::Row(t, _, text, _) => (t, text),
            other => panic!("{other:?}"),
        };
        v.checks[0] = CheckState::Done(good.clone());
        assert_eq!(tone(&v, 0).0, Tone::Good);
        v.checks[0] = CheckState::Done(Check { way: vec![step(false)], ..good.clone() });
        assert_eq!(tone(&v, 0).0, Tone::Bad);
        v.checks[0] = CheckState::Done(Check { commands: vec![step(true), step(false)], ..good.clone() });
        let (t, text) = tone(&v, 0);
        assert!(t == Tone::Warn && text.contains("1 of 2"), "{text}");
        v.checks[1] = CheckState::Done(Check { ours: false, open_from: "comdlg32.dll".into(), ..good });
        assert_eq!(tone(&v, 1).0, Tone::Bad, "it is on, and Windows answers all the same");
        v.status.on[1] = false;
        assert_eq!(tone(&v, 1).0, Tone::Warn, "it is off: that is why");
    }

    #[test]
    fn a_program_that_fell_can_be_given_back() {
        let mut v = view(Lang::En);
        v.page = Page::Programs;
        let b = v.blocks();
        assert!(ids(&b).contains(&Id::Forgive(0)));
        assert!(b.iter().any(|b| matches!(b, Block::Row(Tone::Warn, n, t, _) if n == "B.exe" && t.contains("closed by itself") && t.contains("32-bit"))));
        let text = v.as_text("Windows 11");
        assert!(text.contains("a.exe (64-bit, 2x): WRFE") && text.contains("Dialogs64: on") && text.contains("check 32-bit: not done"));
    }

    #[test]
    fn a_note_stands_on_its_page_only() {
        let mut v = view(Lang::Ar);
        v.note(Tone::Good, "done".into(), "x".into());
        assert!(matches!(&v.blocks()[1], Block::Banner(Tone::Good, t, ..) if t == "done"));
        v.page = Page::Help;
        assert!(!v.blocks().iter().any(|b| matches!(b, Block::Banner(_, t, ..) if t == "done")));
    }
}
