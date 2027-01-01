//! WRFE's changes to Windows, and the way back.
//!
//! Everything WRFE changes in Windows stands in this one crate, as a table of registry places ([`Feature::places`]). Nothing else in
//! the program writes to the registry outside WRFE's own settings. All of it is under `HKEY_CURRENT_USER`: no administrator rights,
//! no other user of the PC, no file of Windows.
//!
//! The order that keeps it reversible:
//!
//! 1. **Before the first change** [`Backup::take`] reads every place of the table as it is, byte for byte with its types, also "this
//!    key was not there". The copy is written to disk and read back ([`store::save_first`]) before anything is changed, and a copy
//!    that exists is never written over.
//! 2. A feature is written by [`apply`]; when one write fails, what was already written is put back.
//! 3. [`restore`] puts a place back from the copy, and [`differences`] compares the registry with the copy afterwards: "restored" is
//!    said only after it was read back and is the same.
//!
//! The rules are pure and work on the [`Hive`] trait, so the tests run them on a registry in memory.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[doc(hidden)]
pub mod mem;
pub mod store;
#[cfg(windows)]
pub mod win;

/// The DLL Windows loads into a program that opens a file window (the 64-bit one).
pub const DLL_NAME: &str = "wrfe_dialog.dll";
/// The same for 32-bit programs.
pub const DLL_NAME_32: &str = "wrfe_dialog32.dll";
/// The classes Windows makes its Open and Save windows from.
pub const OPEN_CLSID: &str = "{DC1C5A9C-E88A-4dde-A5A1-60F82A20AEF7}";
pub const SAVE_CLSID: &str = "{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}";

const CLASSES: &str = r"Software\Classes";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// The value under `Run` that starts WRFE at sign-in.
pub const RUN_VALUE: &str = "WRFE";
/// The value under `Run` that has the setup program look, at each sign-in, whether the DLLs are still there ([`Feature::Watch`]).
pub const WATCH_VALUE: &str = "WRFE check";
/// The setup program, beside the others.
pub const SETUP_EXE: &str = "WRFE-Setup.exe";

// ---------------------------------------------------------------- the registry, as the rules see it

/// A registry value: its type number and its bytes, exactly as they stand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Val {
    pub kind: u32,
    #[serde(with = "hex")]
    pub data: Vec<u8>,
}

/// `REG_SZ`
pub const SZ: u32 = 1;
/// `REG_EXPAND_SZ`
pub const EXPAND_SZ: u32 = 2;

impl Val {
    pub fn text(s: &str) -> Val {
        Val { kind: SZ, data: s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect() }
    }

    /// The text of a string value.
    pub fn as_text(&self) -> Option<String> {
        if !matches!(self.kind, SZ | EXPAND_SZ) {
            return None;
        }
        let units: Vec<u16> = self.data.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        let end = units.iter().position(|u| *u == 0).unwrap_or(units.len());
        Some(String::from_utf16_lossy(&units[..end]))
    }
}

mod hex {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&v.iter().map(|b| format!("{b:02x}")).collect::<String>())
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        if s.len() % 2 != 0 || !s.is_ascii() {
            return Err(D::Error::custom("bad hex"));
        }
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(D::Error::custom)).collect()
    }
}

/// A key with everything under it. Names keep their case; the registry itself does not tell cases apart, and [`Node::same`] neither.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, Val>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: BTreeMap<String, Node>,
}

impl Node {
    fn lower(&self) -> Node {
        Node {
            values: self.values.iter().map(|(n, v)| (n.to_lowercase(), v.clone())).collect(),
            keys: self.keys.iter().map(|(n, k)| (n.to_lowercase(), k.lower())).collect(),
        }
    }

    /// Whether two keys hold the same (names in any case).
    pub fn same(&self, other: &Node) -> bool {
        self.lower() == other.lower()
    }

    /// The text of the value `name` of the subkey `path` ("" for this key).
    pub fn text_at(&self, path: &str, name: &str) -> Option<String> {
        let mut at = self;
        for part in path.split('\\').filter(|p| !p.is_empty()) {
            at = at.keys.iter().find(|(n, _)| n.eq_ignore_ascii_case(part)).map(|(_, k)| k)?;
        }
        at.values.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).and_then(|(_, v)| v.as_text())
    }
}

pub type Res<T> = Result<T, String>;

/// The current user's part of the registry. Paths are below `HKEY_CURRENT_USER`.
pub trait Hive {
    /// The key and everything under it; `None`: there is no such key.
    fn read(&self, path: &str) -> Res<Option<Node>>;
    fn exists(&self, path: &str) -> Res<bool>;
    /// Makes a key (and the ones above it).
    fn create(&self, path: &str) -> Res<()>;
    fn set(&self, path: &str, name: &str, val: &Val) -> Res<()>;
    fn get(&self, path: &str, name: &str) -> Res<Option<Val>>;
    /// Takes a value away; one that is not there is no error.
    fn remove_value(&self, path: &str, name: &str) -> Res<()>;
    /// Takes a key and everything under it away; one that is not there is no error.
    fn remove_tree(&self, path: &str) -> Res<()>;
    /// Whether the key has neither values nor subkeys (`false` when it is not there).
    fn is_empty(&self, path: &str) -> Res<bool>;
}

// ---------------------------------------------------------------- what WRFE changes

/// One thing that can be switched on and off by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Feature {
    /// Open and Save windows of 64-bit programs.
    Dialogs64,
    /// Open and Save windows of 32-bit programs.
    Dialogs32,
    /// Folders, Win+E, This PC and the Recycle Bin open in WRFE.
    Folders,
    /// WRFE waits in the background from sign-in on.
    Startup,
    /// A look at each sign-in whether the DLLs can still be loaded; on as long as one of the file windows is. Windows opens no file window
    /// at all where a DLL is registered that is gone (an antivirus program may take it away): then the registration has to go too.
    Watch,
}

impl Feature {
    pub const ALL: [Feature; 5] = [Feature::Dialogs64, Feature::Dialogs32, Feature::Folders, Feature::Startup, Feature::Watch];

    /// Every place this feature may touch. The backup holds all of them, for every feature, from before the first change.
    pub fn places(self) -> Vec<Place> {
        match self {
            Feature::Dialogs64 => [OPEN_CLSID, SAVE_CLSID].map(|c| Place::tree(format!(r"{CLASSES}\CLSID\{c}"))).to_vec(),
            Feature::Dialogs32 => [OPEN_CLSID, SAVE_CLSID].map(|c| Place::tree(format!(r"{CLASSES}\WOW6432Node\CLSID\{c}"))).to_vec(),
            Feature::Folders => FOLDER_VERBS.iter().map(|(verb, _)| Place::tree(format!(r"{CLASSES}\{verb}"))).collect(),
            Feature::Startup => vec![Place { path: RUN.into(), value: Some(RUN_VALUE.into()) }],
            Feature::Watch => vec![Place { path: RUN.into(), value: Some(WATCH_VALUE.into()) }],
        }
    }
}

/// The open verbs of folders, Win+E, the Recycle Bin and This PC, with what is started for each (`None`: the folder clicked).
const FOLDER_VERBS: &[(&str, Option<&str>)] = &[
    (r"Folder\shell\open", None),
    (r"Folder\shell\explore", None),
    (r"CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow", Some("")),
    (r"CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\shell\open", Some("shell:RecycleBinFolder")),
    (r"CLSID\{20D04FE0-3AEA-1069-A2D8-08002B30309D}\shell\open", Some("shell:MyComputerFolder")),
];

/// A place in the registry that is one piece of a feature: a key with everything under it, or one value of a shared key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

impl Place {
    fn tree(path: String) -> Place {
        Place { path, value: None }
    }

    /// As people read it, and as regedit's address bar takes it.
    pub fn shown(&self) -> String {
        match &self.value {
            Some(v) => format!(r"HKEY_CURRENT_USER\{} → {v}", self.path),
            None => format!(r"HKEY_CURRENT_USER\{}", self.path),
        }
    }
}

/// Where the files of this installation are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    pub exe: String,
    pub dll64: String,
    pub dll32: String,
    pub setup: String,
}

impl Files {
    pub fn in_dir(dir: &Path) -> Files {
        let f = |n: &str| dir.join(n).to_string_lossy().into_owned();
        Files { exe: f("WRFE.exe"), dll64: f(DLL_NAME), dll32: f(DLL_NAME_32), setup: f(SETUP_EXE) }
    }

    /// The file a feature cannot do without.
    pub fn needed(&self, feature: Feature) -> &str {
        match feature {
            Feature::Dialogs64 => &self.dll64,
            Feature::Dialogs32 => &self.dll32,
            Feature::Folders | Feature::Startup => &self.exe,
            Feature::Watch => &self.setup,
        }
    }
}

/// What a feature writes: key, value name, text.
fn writes(feature: Feature, files: &Files) -> Vec<(String, String, String)> {
    let dialogs = |dll: &str| {
        feature
            .places()
            .into_iter()
            .flat_map(|p| {
                let key = format!(r"{}\InprocServer32", p.path);
                [(key.clone(), String::new(), dll.to_string()), (key, "ThreadingModel".to_string(), "Apartment".to_string())]
            })
            .collect()
    };
    match feature {
        Feature::Dialogs64 => dialogs(&files.dll64),
        Feature::Dialogs32 => dialogs(&files.dll32),
        Feature::Folders => FOLDER_VERBS
            .iter()
            .flat_map(|(verb, fixed)| {
                let key = format!(r"{CLASSES}\{verb}\command");
                let command = match fixed {
                    None => format!("\"{}\" \"%1\"", files.exe),
                    Some("") => format!("\"{}\"", files.exe),
                    Some(place) => format!("\"{}\" \"{place}\"", files.exe),
                };
                // (an empty DelegateExecute here outranks the machine's own, which hands the verb to Explorer whatever the command says)
                [(key.clone(), String::new(), command), (key, "DelegateExecute".to_string(), String::new())]
            })
            .collect(),
        Feature::Startup => vec![(RUN.to_string(), RUN_VALUE.to_string(), format!("\"{}\" --background", files.exe))],
        Feature::Watch => vec![(RUN.to_string(), WATCH_VALUE.to_string(), format!("\"{}\" --watch", files.setup))],
    }
}

/// Whether what stands at a place was written by WRFE. We write a DLL's path as it is and a command with its program in quotes, so
/// that is all that counts: `explorer.exe C:\WRFE.exe` is somebody else's.
fn is_ours(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    let named = |path: &str, names: &[&str]| names.contains(&path.rsplit(['\\', '/']).next().unwrap_or(""));
    match t.strip_prefix('"') {
        Some(rest) => named(rest.split('"').next().unwrap_or(""), &["wrfe.exe", "wrfe-setup.exe"]),
        None => named(&t, &[DLL_NAME, DLL_NAME_32]),
    }
}

/// How a place stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Now {
    /// Nothing is registered there: Windows uses its own.
    Windows,
    /// WRFE.
    Ours,
    /// Another program took it over (its text is kept in the backup, and it is never thrown away unasked).
    Another,
}

fn main_text(hive: &dyn Hive, place: &Place) -> Res<Option<String>> {
    if let Some(name) = &place.value {
        return Ok(hive.get(&place.path, name)?.and_then(|v| v.as_text()));
    }
    let Some(node) = hive.read(&place.path)? else { return Ok(None) };
    for sub in ["InprocServer32", "command"] {
        if let Some(t) = node.text_at(sub, "") {
            return Ok(Some(t));
        }
    }
    Ok(None)
}

/// What stands at a place now: the DLL's file, or the command. `None`: nothing.
pub fn text_now(hive: &dyn Hive, place: &Place) -> Res<Option<String>> {
    Ok(main_text(hive, place)?.filter(|t| !t.trim().is_empty()))
}

pub fn place_now(hive: &dyn Hive, place: &Place) -> Res<Now> {
    Ok(match main_text(hive, place)? {
        None => Now::Windows,
        Some(t) if t.trim().is_empty() => Now::Windows,
        Some(t) if is_ours(&t) => Now::Ours,
        Some(_) => Now::Another,
    })
}

/// Whether a feature is on: every place of it is ours. `Err`: the registry could not be read.
pub fn is_on(hive: &dyn Hive, feature: Feature) -> Res<bool> {
    for p in feature.places() {
        if place_now(hive, &p)? != Now::Ours {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether anything of ours stands at any place of a feature (half a registration counts).
pub fn any_ours(hive: &dyn Hive, feature: Feature) -> Res<bool> {
    for p in feature.places() {
        if place_now(hive, &p)? == Now::Ours {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The file a feature is registered with now, when it is ours (to notice one that is no longer there).
pub fn registered_file(hive: &dyn Hive, feature: Feature) -> Res<Option<String>> {
    for p in feature.places() {
        if let Some(t) = main_text(hive, &p)?.filter(|t| is_ours(t)) {
            let t = t.trim_start();
            return Ok(Some(match t.strip_prefix('"') {
                Some(rest) => rest.split('"').next().unwrap_or("").to_string(),
                None => t.trim_end().to_string(),
            }));
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------- the copy of what was there

/// One place as it stood before WRFE.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub feature: Feature,
    pub place: Place,
    /// A key: everything it held; `None`: there was no such key. (For one value of a shared key: always `None`.)
    #[serde(default)]
    pub node: Option<Node>,
    /// One value of a shared key: what it was; `None`: there was no such value.
    #[serde(default)]
    pub val: Option<Val>,
    /// The key closest above that existed. What is under it down to the place was made by us, and goes again when it is empty.
    pub parent_there: String,
}

/// Windows' settings as they were before WRFE changed anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub format: u32,
    /// When it was taken, as text for people.
    pub taken: String,
    /// The Windows it was taken on.
    pub windows: String,
    pub wrfe: String,
    pub places: Vec<Saved>,
}

pub const FORMAT: u32 = 1;

impl Backup {
    /// Reads every place of every feature. A place that holds something of ours already (a copy of WRFE that was here before and whose
    /// backup is gone) is saved as "nothing was there": bringing ours back later would not be a restore.
    pub fn take(hive: &dyn Hive, taken: &str, windows: &str, wrfe: &str) -> Res<Backup> {
        let mut places = Vec::new();
        for feature in Feature::ALL {
            for place in feature.places() {
                let ours = place_now(hive, &place)? == Now::Ours;
                let (node, val) = if ours {
                    (None, None)
                } else if let Some(name) = &place.value {
                    (None, hive.get(&place.path, name)?)
                } else {
                    (hive.read(&place.path)?, None)
                };
                let parent_there = nearest(hive, &place)?;
                places.push(Saved { feature, place, node, val, parent_there });
            }
        }
        Ok(Backup { format: FORMAT, taken: taken.into(), windows: windows.into(), wrfe: wrfe.into(), places })
    }

    /// Whether this copy covers every place this version can touch (an older one may lack places that were added since).
    pub fn covers_all(&self) -> bool {
        Feature::ALL.iter().flat_map(|f| f.places()).all(|p| self.of(&p).is_some())
    }

    /// Adds the places an older copy does not have, as they are now. What is there stays as it was saved.
    pub fn complete(&mut self, hive: &dyn Hive) -> Res<bool> {
        let fresh = Backup::take(hive, "", "", "")?;
        let missing: Vec<Saved> = fresh.places.into_iter().filter(|s| self.of(&s.place).is_none()).collect();
        let any = !missing.is_empty();
        self.places.extend(missing);
        Ok(any)
    }

    pub fn of(&self, place: &Place) -> Option<&Saved> {
        self.places.iter().find(|s| s.place.path.eq_ignore_ascii_case(&place.path) && s.place.value == place.value)
    }

    /// The places where a program (not Windows itself) was registered before.
    pub fn others(&self) -> Vec<(&Saved, String)> {
        self.places
            .iter()
            .filter_map(|s| {
                let text = match (&s.node, &s.val) {
                    (Some(n), _) => n.text_at("InprocServer32", "").or_else(|| n.text_at("command", "")),
                    (None, Some(v)) => v.as_text(),
                    (None, None) => None,
                }?;
                (!text.trim().is_empty()).then_some((s, text))
            })
            .collect()
    }
}

/// The key closest above `place` that exists (for a value of a shared key: the key itself, if it is there).
fn nearest(hive: &dyn Hive, place: &Place) -> Res<String> {
    let mut at = place.path.as_str();
    if place.value.is_none() {
        at = at.rsplit_once('\\').map_or("", |x| x.0);
    }
    while !at.is_empty() && !hive.exists(at)? {
        at = at.rsplit_once('\\').map_or("", |x| x.0);
    }
    Ok(at.to_string())
}

// ---------------------------------------------------------------- changing and putting back

/// Switches a feature on. The caller has saved the backup first: a feature whose places it does not hold is refused.
///
/// What another program had registered goes out of the way whole (its key is in the backup): a leftover value of it beside ours, a
/// `TreatAs` for example, would send Windows there and not to us.
pub fn apply(hive: &dyn Hive, feature: Feature, files: &Files, backup: &Backup) -> Res<()> {
    for p in feature.places() {
        if backup.of(&p).is_none() {
            return Err(format!("not in the backup: {}", p.shown()));
        }
    }
    let before: Vec<(Place, Option<Node>, Option<Val>, String)> = feature
        .places()
        .into_iter()
        .map(|p| {
            let node = if p.value.is_none() { hive.read(&p.path)? } else { None };
            let val = match &p.value {
                Some(n) => hive.get(&p.path, n)?,
                None => None,
            };
            let parent = nearest(hive, &p)?;
            Ok((p, node, val, parent))
        })
        .collect::<Res<_>>()?;
    let done = (|| {
        for (p, node, ..) in &before {
            if p.value.is_none() && node.is_some() {
                hive.remove_tree(&p.path)?;
            }
        }
        for (key, name, text) in writes(feature, files) {
            hive.create(&key)?;
            hive.set(&key, &name, &Val::text(&text))?;
        }
        if is_on(hive, feature)? { Ok(()) } else { Err("the registry does not show the change that was just written".to_string()) }
    })();
    if let Err(e) = done {
        // all or nothing: what this call changed goes back to what it was a moment ago
        for (p, node, val, parent) in &before {
            let saved = Saved { feature, place: p.clone(), node: node.clone(), val: val.clone(), parent_there: parent.clone() };
            let _ = put_back(hive, &saved);
        }
        return Err(e);
    }
    Ok(())
}

/// What a restore does with a place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Only where WRFE still stands: a place another program has taken since is its own now (switching off, removing WRFE).
    Ours,
    /// Every place exactly as in the backup, whoever stands there now ("Put Windows back as it was").
    Exact,
}

/// What became of one place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// It is as it was before WRFE (read back and compared).
    Restored,
    /// It already was.
    Unchanged,
    /// Another program has registered itself there since; left to it.
    LeftToAnother(String),
    /// A program was registered there before WRFE, and its file is gone now. Registering it again would leave Windows without any
    /// window at that place, so Windows' own is used.
    WindowsInstead(String),
    Failed(String),
}

/// Puts the places of `features` back. `file_there`: whether a file of the backup still exists.
pub fn restore(hive: &dyn Hive, backup: &Backup, features: &[Feature], mode: Mode, file_there: &dyn Fn(&str) -> bool) -> Vec<(Place, Outcome)> {
    backup.places.iter().filter(|s| features.contains(&s.feature)).map(|s| (s.place.clone(), restore_place(hive, s, mode, file_there).unwrap_or_else(Outcome::Failed))).collect()
}

fn restore_place(hive: &dyn Hive, saved: &Saved, mode: Mode, file_there: &dyn Fn(&str) -> bool) -> Res<Outcome> {
    if same_as_saved(hive, saved)? {
        return Ok(Outcome::Unchanged);
    }
    if mode == Mode::Ours && place_now(hive, &saved.place)? == Now::Another {
        return Ok(Outcome::LeftToAnother(main_text(hive, &saved.place)?.unwrap_or_default()));
    }
    // (an Open window whose DLL is gone does not open at all, in every program: never put such a registration back)
    if let Some(gone) = saved.node.as_ref().and_then(|n| n.text_at("InprocServer32", "")).filter(|f| !f.trim().is_empty() && !file_there(f)) {
        let empty = Saved { node: None, val: None, ..saved.clone() };
        put_back(hive, &empty)?;
        return Ok(Outcome::WindowsInstead(gone));
    }
    put_back(hive, saved)?;
    if same_as_saved(hive, saved)? { Ok(Outcome::Restored) } else { Err("the registry still differs from the backup".into()) }
}

fn same_as_saved(hive: &dyn Hive, saved: &Saved) -> Res<bool> {
    if let Some(name) = &saved.place.value {
        return Ok(hive.get(&saved.place.path, name)? == saved.val);
    }
    let now = hive.read(&saved.place.path)?;
    Ok(match (&now, &saved.node) {
        (None, None) => true,
        (Some(a), Some(b)) => a.same(b),
        _ => false,
    })
}

fn put_back(hive: &dyn Hive, saved: &Saved) -> Res<()> {
    let p = &saved.place;
    match (&p.value, &saved.node, &saved.val) {
        (Some(name), _, Some(v)) => {
            hive.create(&p.path)?;
            hive.set(&p.path, name, v)?;
        }
        (Some(name), _, None) => hive.remove_value(&p.path, name)?,
        (None, Some(node), _) => {
            hive.remove_tree(&p.path)?;
            write_node(hive, &p.path, node)?;
        }
        (None, None, _) => hive.remove_tree(&p.path)?,
    }
    // the keys above that were not there before go again, the emptied ones only
    let mut at = if p.value.is_some() { p.path.as_str() } else { p.path.rsplit_once('\\').map_or("", |x| x.0) };
    while at.len() > saved.parent_there.len() && hive.is_empty(at)? {
        hive.remove_tree(at)?;
        at = at.rsplit_once('\\').map_or("", |x| x.0);
    }
    Ok(())
}

fn write_node(hive: &dyn Hive, path: &str, node: &Node) -> Res<()> {
    hive.create(path)?;
    for (name, v) in &node.values {
        hive.set(path, name, v)?;
    }
    for (name, sub) in &node.keys {
        write_node(hive, &format!(r"{path}\{name}"), sub)?;
    }
    Ok(())
}

/// The places that are not as the backup says, for "Compare with the backup": the place and how it stands now.
pub fn differences(hive: &dyn Hive, backup: &Backup) -> Res<Vec<(Place, Now)>> {
    let mut out = Vec::new();
    for s in &backup.places {
        if !same_as_saved(hive, s)? {
            out.push((s.place.clone(), place_now(hive, &s.place)?));
        }
    }
    Ok(out)
}

/// Takes registrations of ours away whose file is gone, so that Windows uses its own again. Gives the features and the files that were
/// missing. This is the one change that WRFE itself makes too, not only the setup program: with such a registration left behind, no
/// program can open a file window at all.
pub fn rescue(hive: &dyn Hive, copy: Option<&Backup>, file_there: &dyn Fn(&str) -> bool) -> Res<Vec<(Feature, String)>> {
    let mut out = Vec::new();
    for f in [Feature::Dialogs64, Feature::Dialogs32, Feature::Folders] {
        let Some(file) = registered_file(hive, f)?.filter(|p| !file_there(p)) else { continue };
        let fresh;
        let copy = match copy {
            Some(c) => c,
            None => {
                fresh = Backup::take(hive, "", "", "")?;
                &fresh
            }
        };
        restore(hive, copy, &[f], Mode::Ours, file_there);
        if !any_ours(hive, f)? {
            out.push((f, file));
        }
    }
    Ok(out)
}

/// [`rescue`] on this user's Windows, with the copy that is on the disk.
#[cfg(windows)]
pub fn rescue_now() -> Vec<(Feature, String)> {
    let copy = store::dir().and_then(|d| store::load(&d).ok().flatten());
    rescue(&win::User, copy.as_ref(), &|f| Path::new(f).is_file()).unwrap_or_default()
}

// ---------------------------------------------------------------- the .reg file

/// The backup as a file Windows itself can read: a double click on it puts everything back without WRFE. (Text; written as UTF-16
/// with a byte order mark, which is what regedit writes.)
pub fn reg_file(backup: &Backup) -> String {
    let mut out = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    out.push_str(&format!("; Windows' settings before WRFE changed them, saved {}.\r\n", backup.taken));
    out.push_str("; Double-click this file and answer Yes to put them back without WRFE.\r\n\r\n");
    for s in &backup.places {
        let key = format!(r"HKEY_CURRENT_USER\{}", s.place.path);
        if let Some(name) = &s.place.value {
            out.push_str(&format!("[{key}]\r\n{}={}\r\n\r\n", reg_name(name), s.val.as_ref().map_or("-".to_string(), reg_value)));
            continue;
        }
        // (first away with what is there, then what was)
        out.push_str(&format!("[-{key}]\r\n\r\n"));
        if let Some(n) = &s.node {
            reg_node(&mut out, &key, n);
        }
    }
    out
}

fn reg_node(out: &mut String, key: &str, node: &Node) {
    out.push_str(&format!("[{key}]\r\n"));
    for (name, v) in &node.values {
        out.push_str(&format!("{}={}\r\n", reg_name(name), reg_value(v)));
    }
    out.push_str("\r\n");
    for (name, sub) in &node.keys {
        reg_node(out, &format!(r"{key}\{name}"), sub);
    }
}

fn reg_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', r"\\").replace('"', "\\\""))
}

fn reg_name(name: &str) -> String {
    if name.is_empty() { "@".into() } else { reg_quote(name) }
}

fn reg_value(v: &Val) -> String {
    // (a plain text that ends where it should is written as text, everything else as its bytes, which loses nothing)
    if v.kind == SZ
        && let Some(t) = v.as_text()
        && Val::text(&t) == *v
        && !t.contains(['\r', '\n'])
    {
        return reg_quote(&t);
    }
    let bytes = v.data.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(",");
    if v.kind == 3 { format!("hex:{bytes}") } else { format!("hex({:x}):{bytes}", v.kind) }
}

// ---------------------------------------------------------------- short questions for the explorer itself

/// Whether the Open and Save windows of 64-bit and of 32-bit programs are ours now.
#[cfg(windows)]
pub fn dialogs_on() -> (bool, bool) {
    let on = |f| is_on(&win::User, f).unwrap_or(false);
    (on(Feature::Dialogs64), on(Feature::Dialogs32))
}

#[cfg(windows)]
pub fn default_fm_on() -> bool {
    is_on(&win::User, Feature::Folders).unwrap_or(false)
}

#[cfg(not(windows))]
pub fn dialogs_on() -> (bool, bool) {
    (false, false)
}

#[cfg(not(windows))]
pub fn default_fm_on() -> bool {
    false
}

#[cfg(test)]
mod tests;
