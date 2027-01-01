//! What the DLL (inside the app that asks) and WRFE (the window) say to each other over a named pipe, each time a little-endian u32
//! length and that many bytes of JSON: one [`Request`], then the window's [`Msg`]s, each answered with a [`Reply`].

use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Open,
    Save,
    /// Pick a folder (FOS_PICKFOLDERS).
    Folder,
}

/// One entry of the "file type" list: "Text files" and "*.txt;*.md".
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    pub name: String,
    pub spec: String,
}

/// The number both sides must agree on. A program that still has an older DLL loaded after an update speaks another one: WRFE then
/// answers "use Windows' own window", which every version understands ([`Event::Windows`] and [`Msg`] keep their shape).
pub const PROTO: u32 = 1;

/// The options an app sets on the window (FILEOPENDIALOGOPTIONS), those WRFE acts on.
pub mod fos {
    pub const STRICTFILETYPES: u32 = 0x4;
    pub const NOCHANGEDIR: u32 = 0x8;
    pub const PICKFOLDERS: u32 = 0x20;
    pub const NOVALIDATE: u32 = 0x100;
    pub const ALLOWMULTISELECT: u32 = 0x200;
    pub const PATHMUSTEXIST: u32 = 0x800;
    pub const FILEMUSTEXIST: u32 = 0x1000;
    pub const CREATEPROMPT: u32 = 0x2000;
    pub const SHAREAWARE: u32 = 0x4000;
    pub const NOREADONLYRETURN: u32 = 0x8000;
    pub const NOTESTFILECREATE: u32 = 0x1_0000;
    pub const HIDEPINNEDPLACES: u32 = 0x4_0000;
    pub const NODEREFERENCELINKS: u32 = 0x10_0000;
    pub const OKBUTTONNEEDSINTERACTION: u32 = 0x20_0000;
    pub const DONTADDTORECENT: u32 = 0x200_0000;
    pub const FORCESHOWHIDDEN: u32 = 0x1000_0000;
    pub const FORCEPREVIEWPANEON: u32 = 0x4000_0000;
    pub const OVERWRITEPROMPT: u32 = 0x2;
}

/// What an app added to the window with IFileDialogCustomize.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Button,
    Check,
    Edit,
    Text,
    Separator,
    Combo,
    /// A list of round option buttons.
    Radio,
    Menu,
    /// The arrow beside the Open / Save button (EnableOpenDropDown).
    OpenDrop,
    /// A named group (StartVisualGroup); its members carry its id in [`Control::group`].
    Group,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Item {
    pub id: u32,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Control {
    pub id: u32,
    pub kind: Kind,
    pub label: String,
    pub enabled: bool,
    pub visible: bool,
    pub group: Option<u32>,
    /// Stands beside the Open / Save button instead of with the others.
    pub prominent: bool,
    pub items: Vec<Item>,
    /// A check box's tick.
    pub on: bool,
    /// The chosen item of a list, a radio group or the Open button's arrow.
    pub chosen: Option<u32>,
    /// What an edit box holds.
    pub text: String,
    /// Goes up each time the APP sets the value (tick, choice, text). The window keeps what the user did until it sees a higher one.
    pub rev: u32,
}

/// A folder the app added to the window's places (AddPlace).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Place {
    pub name: String,
    pub path: String,
}

/// A value the app may set again while the window is up. `rev` 0: not set since the window opened.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Set<T> {
    pub rev: u32,
    pub value: T,
}

impl<T> Set<T> {
    pub fn put(&mut self, value: T) {
        self.rev += 1;
        self.value = value;
    }
}

/// Everything about the window that the app can change while it is up. The DLL sends it whole after a change.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Look {
    pub title: String,
    pub ok_label: String,
    pub cancel_label: String,
    /// The words beside the name box (SetFileNameLabel).
    pub name_label: String,
    pub filters: Vec<Filter>,
    /// Without the dot ("txt"); added on save when the name has no extension.
    pub default_ext: String,
    pub controls: Vec<Control>,
    pub places: Vec<Place>,
    pub options: u32,
    /// Set while the window is up only (its first values are in [`Request`]).
    pub name: Set<String>,
    pub folder: Set<String>,
    pub filter_index: Set<u32>,
    /// The way of showing the files: FOLDERVIEWMODE and the icon size in pixels (0: the mode's own).
    pub view: Set<(u32, u32)>,
}

impl Look {
    pub fn has(&self, option: u32) -> bool {
        self.options & option != 0
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Request {
    pub proto: u32,
    pub mode: Mode,
    /// Several files may be picked (open only).
    pub multi: bool,
    /// Folder to start in (the app's choice, else its default).
    pub folder: Option<String>,
    pub file_name: String,
    /// 1-based, like the COM API.
    pub filter_index: u32,
    pub overwrite_prompt: bool,
    /// The calling app's window (the picker stays above it).
    pub owner: isize,
    /// The calling app's exe name, for the window title.
    pub app: String,
    /// The app is a 32-bit program.
    pub small: bool,
    /// Open only: the app takes a FOLDER as the answer too, and this is what its OK button says while a folder is the choice
    /// ("Select Folder"). Empty: files only, as an Open dialog is. See [`folder_label_from`].
    pub folder_label: String,
    /// Whether `folder` is the app's own choice (it called SetFolder, or named a file with its path), or only a default (its
    /// SetDefaultFolder, Windows' memory of the last folder, nothing). A default gives way to the folder last picked in for this app,
    /// as Windows' own dialog does with its memory.
    pub folder_from_app: Option<bool>,
    /// The app asked that its files stay out of the recent items (FOS_DONTADDTORECENT).
    pub not_recent: bool,
    /// The id the app gave this window (SetClientGuid), empty for none: each one remembers its own last folder.
    pub client: String,
    /// The app asked to forget what was remembered (ClearClientData).
    pub forget: bool,
    /// Answer at once, without a window, with this file: the setup program's own check of the whole way.
    pub probe: Option<String>,
    pub look: Look,
}

/// What happens in the window. Everything is told by the window and answered by the DLL with one [`Reply`], except the last word
/// ([`Event::Cancel`], [`Event::Windows`]), which gets none.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub enum Event {
    /// Nothing happened: asks whether the app changed something by itself. Sent a few times a second.
    #[default]
    Tick,
    /// The window is on screen.
    Ready { hwnd: isize },
    /// Another folder is shown. The app may refuse it: the window then goes back.
    Folder { path: String },
    Selection { paths: Vec<String> },
    /// Another file type was chosen (which one: [`Msg::filter_index`]).
    Type,
    Button { id: u32 },
    Check { id: u32, on: bool },
    Item { id: u32, item: u32 },
    /// A menu of the app's is about to open.
    Activating { id: u32 },
    Text { id: u32, text: String },
    /// The file to save is there already.
    Overwrite { path: String },
    /// The user pressed Open / Save. `drop`: with this item of the button's arrow.
    Accept { paths: Vec<String>, drop: Option<(u32, u32)> },
    Cancel,
    /// Use Windows' own window, now.
    Windows,
}

/// One line from the window: what happened, and what the window holds at that moment.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Msg {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub filter_index: u32,
    #[serde(default)]
    pub view: (u32, u32),
    /// How many things the folder shows.
    #[serde(default)]
    pub count: u32,
    pub ev: Event,
}

/// Why an event was turned down.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Why {
    /// The app said no (and tells the user itself).
    #[default]
    App,
    /// Another program has the file open.
    InUse,
    /// No right to write in that folder.
    NoPermission,
    WriteProtected,
    ReadOnly,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Answer {
    #[default]
    Go,
    /// Overwriting only: put the usual question to the user.
    Ask,
    No(Why),
    /// The app closed the window (IFileDialog::Close).
    Close,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Reply {
    pub answer: Answer,
    /// The window as the app wants it now, when that changed since the last reply.
    pub look: Option<Look>,
}

/// Whether an app that showed an Open dialog also takes a folder from it, from what its OK button says for each kind of selection.
///
/// Windows' Open dialog never answers with a folder: OK on a folder goes into it. Some programs make it answer with one anyway, by
/// hooking the dialog's window: the JetBrains runtime does (IntelliJ IDEA's "Open File or Project": a project is a folder), and it
/// renames the OK button to "Select Folder" while a folder is selected and back to "Open" for a file. The hook cannot work on our
/// window, but the renaming goes through the dialog object, which is ours: an app that gives the button ANOTHER label for a folder
/// than for a file means that OK chooses that folder. The result is the folder's label, or nothing when the app makes no difference
/// (it names the button once, or not at all). Pure.
pub fn folder_label_from(for_folder: &str, for_file: &str) -> String {
    let (folder, file) = (for_folder.trim(), for_file.trim());
    if folder.is_empty() || folder == file { String::new() } else { folder.to_string() }
}

/// The programs whose Open / Save windows stay Windows' own (issue 371: "a per-app blacklist ... One incompatible app wouldn't
/// force the feature off for everyone"): one program name per line ("myapp.exe"), in `%LOCALAPPDATA%\WRFE`. WRFE
/// writes it from its settings (`Settings::dialog_windows_apps`); the DLL, loaded in the app that asks, only reads it. A test
/// copy (`WRFE_CONFIG_DIR`) keeps its own.
pub fn windows_apps_path() -> Option<std::path::PathBuf> {
    if let Some(dir) = std::env::var_os("WRFE_CONFIG_DIR") {
        return Some(std::path::PathBuf::from(dir).join(WINDOWS_APPS_FILE));
    }
    std::env::var_os("LOCALAPPDATA").map(|base| std::path::PathBuf::from(base).join("WRFE").join(WINDOWS_APPS_FILE))
}

pub const WINDOWS_APPS_FILE: &str = "dialog-windows-apps.txt";

/// Programs that get Windows' own dialog object untouched, from the factory's side (issue 3325): beside PickerHost.exe, which drives
/// the dialog through a private interface, these are apps whose picker failed with the wrapper in between and kept Windows' dialog
/// until why is found (SolidWorks, Terminal, Dia, REAPER, Firefox). QQ never asks the dialog for its result: it takes the files from
/// Windows' own controls in it, so a file chosen in our window was never sent (issue 8109). SQL Server
/// Management Studio saved no file after our window, only an error about a cast (issue 8168). The names are the exe names the factory compares, as they were
/// written beside each report; the comparison ignores case. Built in is only the default: a line "!name" in the file below, written by
/// WRFE for a program the user switched off, gives that program the WRFE picker back.
pub const BUILT_IN_WINDOWS_APPS: [&str; 8] = ["PickerHost.exe", "SLDWORKS.exe", "WindowsTerminal.exe", "dia.exe", "reaper.exe", "firefox.exe", "QQ.exe", "Ssms.exe"];

/// Whether `exe` keeps Windows' dialog: a built-in program that the file does not switch off, or one the file lists. With no file
/// (`text` empty) the built-in ones do. Pure.
pub fn keeps_windows_dialog(text: &str, exe: &str) -> bool {
    let exe = exe.trim();
    (BUILT_IN_WINDOWS_APPS.iter().any(|a| a.eq_ignore_ascii_case(exe)) && !windows_app_listed(text, &format!("!{exe}"))) || windows_app_listed(text, exe)
}

/// Whether the list file's text names `exe` (any case; blank lines and lines starting with '#' are not names). Pure.
pub fn windows_app_listed(text: &str, exe: &str) -> bool {
    let exe = exe.trim();
    !exe.is_empty() && text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).any(|l| l.eq_ignore_ascii_case(exe))
}

/// The list file's text for these programs.
pub fn windows_apps_text(apps: &[String]) -> String {
    let mut out = String::from("# Programs whose Open / Save windows stay Windows' own. Written by WRFE from Settings > Advanced.\n");
    for a in apps {
        out.push_str(a.trim());
        out.push('\n');
    }
    out
}

pub fn write_msg<T: Serialize>(w: &mut impl Write, msg: &T) -> std::io::Result<()> {
    let body = serde_json::to_vec(msg)?;
    w.write_all(&(body.len() as u32).to_le_bytes())?;
    w.write_all(&body)?;
    w.flush()
}

pub fn read_msg<T: for<'a> Deserialize<'a>>(r: &mut impl Read) -> std::io::Result<T> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len > 16 << 20 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "message too large"));
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body)?;
    serde_json::from_slice(&body).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

/// Does `name` match one of the patterns of `spec` ("*.txt;*.md", "*.*", "*")?
pub fn matches(spec: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    spec.split(';').map(|p| p.trim().to_lowercase()).filter(|p| !p.is_empty()).any(|p| glob(&p, &name))
}

fn glob(p: &str, s: &str) -> bool {
    if p == "*" || p == "*.*" {
        return true;
    }
    // '*' any run, '?' one char
    let (p, s): (Vec<char>, Vec<char>) = (p.chars().collect(), s.chars().collect());
    let (mut pi, mut si, mut star, mut mark) = (0, 0, None, 0);
    while si < s.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = si;
            pi += 1;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// The first concrete extension of a spec ("*.txt;*.md" -> "txt"), for adding to saved names.
pub fn first_ext(spec: &str) -> Option<String> {
    spec.split(';').map(str::trim).find_map(|p| p.strip_prefix("*.").filter(|e| !e.is_empty() && !e.contains(['*', '?'])).map(str::to_string))
}

/// The nearest folder at or above `folder` that exists, `None` when none of them does: what a dialog starts in when the app asks
/// for a folder that has gone (a drive that is not connected, a folder deleted since the app remembered it) instead of failing to
/// open. Windows' own dialog does the same (issue 589). `is_dir` is the disk's answer, given as an argument so that a test needs no
/// real folders.
pub fn nearest_existing_folder(folder: &std::path::Path, is_dir: &dyn Fn(&std::path::Path) -> bool) -> Option<std::path::PathBuf> {
    folder.ancestors().find(|a| !a.as_os_str().is_empty() && is_dir(a)).map(std::path::Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    /// Issue 371: the per-app list, as the DLL reads it.
    #[test]
    fn the_windows_dialog_list_names_programs_in_any_case() {
        let text = super::windows_apps_text(&["MyApp.exe".into(), "other.exe".into()]);
        assert!(super::windows_app_listed(&text, "myapp.exe"));
        assert!(super::windows_app_listed(&text, "OTHER.EXE"));
        assert!(!super::windows_app_listed(&text, "notepad.exe"));
        assert!(!super::windows_app_listed(&text, ""), "an app that did not say its name is never listed");
        assert!(!super::windows_app_listed("# myapp.exe\n", "myapp.exe"), "a comment is not a name");
    }

    /// Issue 3325: the built-in programs keep Windows' dialog with no file at all, and one line gives a single one ours back.
    #[test]
    fn built_in_programs_need_no_file_and_can_be_switched_off() {
        for a in super::BUILT_IN_WINDOWS_APPS {
            assert!(super::keeps_windows_dialog("", &a.to_uppercase()), "{a}");
        }
        assert!(!super::keeps_windows_dialog("", "myapp.exe") && !super::keeps_windows_dialog("", ""));
        let text = super::windows_apps_text(&["myapp.exe".into(), "!firefox.exe".into()]);
        assert!(!super::keeps_windows_dialog(&text, "firefox.exe"));
        assert!(super::keeps_windows_dialog(&text, "myapp.exe") && super::keeps_windows_dialog(&text, "PickerHost.exe"));
    }

    use super::*;

    #[test]
    fn an_app_takes_folders_when_its_button_says_something_else_for_a_folder() {
        // the JetBrains runtime: "Select Folder" while a folder is selected, "Open" for a file
        assert_eq!(folder_label_from("Select Folder", "Open"), "Select Folder");
        assert_eq!(folder_label_from(" Klasör Seç ", "Aç"), "Klasör Seç");
        // only the folder gets a label
        assert_eq!(folder_label_from("Choose", ""), "Choose");
        // no difference, or no label at all: an ordinary Open dialog
        assert_eq!(folder_label_from("Open", "Open"), "");
        assert_eq!(folder_label_from("", ""), "");
        assert_eq!(folder_label_from("", "Open"), "");
        assert_eq!(folder_label_from("Import", " Import "), "");
    }

    /// The DLL lives inside other programs, where a panic ends the program: whatever comes down the pipe (cut short, a wild length,
    /// bytes that are not JSON, JSON of the wrong shape) is an error, never a panic.
    #[test]
    fn garbage_on_the_pipe_is_an_error_not_a_panic() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..2000 {
            let n = (next() % 64) as usize;
            let mut bytes: Vec<u8> = (0..n).map(|_| next() as u8).collect();
            if round % 3 == 0 && bytes.len() >= 4 {
                // a believable length in front of the garbage
                let len = (bytes.len() - 4) as u32;
                bytes[..4].copy_from_slice(&len.to_le_bytes());
            }
            let _ = super::read_msg::<Request>(&mut bytes.as_slice());
            let _ = super::read_msg::<Msg>(&mut bytes.as_slice());
            let _ = super::read_msg::<Reply>(&mut bytes.as_slice());
        }
        let mut wrong_shape = Vec::new();
        super::write_msg(&mut wrong_shape, &serde_json::json!({ "answer": 7, "look": "x" })).unwrap();
        assert!(super::read_msg::<Reply>(&mut wrong_shape.as_slice()).is_err());
        let huge = (u32::MAX).to_le_bytes();
        assert!(super::read_msg::<Request>(&mut huge.as_slice()).is_err());
    }

    #[test]
    fn round_trip() {
        let r = Request {
            mode: Mode::Save,
            look: Look { title: "Kaydet".into(), filters: vec![Filter { name: "Metin".into(), spec: "*.txt".into() }], ..Default::default() },
            filter_index: 1,
            ..Default::default()
        };
        let mut buf = Vec::new();
        write_msg(&mut buf, &r).unwrap();
        assert_eq!(read_msg::<Request>(&mut buf.as_slice()).unwrap(), r);
    }

    /// Whatever version the other side has, it understands "use Windows' own window".
    #[test]
    fn the_way_out_is_the_same_line_in_every_version() {
        let line = serde_json::to_string(&Msg { ev: Event::Windows, ..Default::default() }).unwrap();
        assert!(line.contains(r#""ev":"Windows""#), "{line}");
        assert_eq!(serde_json::from_str::<Msg>(r#"{"ev":"Windows"}"#).unwrap().ev, Event::Windows);
        assert_eq!(serde_json::from_str::<Msg>(r#"{"ev":"Cancel","later":1}"#).unwrap().ev, Event::Cancel);
    }

    #[test]
    fn patterns() {
        assert!(matches("*.txt;*.md", "Notlar.MD"));
        assert!(!matches("*.txt;*.md", "a.rs"));
        assert!(matches("*.*", "README"));
        assert!(matches("rapor-??.pdf", "rapor-01.pdf"));
        assert!(!matches("rapor-??.pdf", "rapor-1.pdf"));
        assert_eq!(first_ext("*.jpg;*.jpeg"), Some("jpg".into()));
        assert_eq!(first_ext("*.*"), None);
    }

    /// Issue 589: the app asks for a folder on a drive that is not connected, and the picker failed to open instead of starting
    /// somewhere that exists, as Windows' own dialog does.
    #[test]
    fn a_folder_that_is_gone_starts_in_the_nearest_one_that_exists() {
        use std::path::{Path, PathBuf};
        let existing = |p: &Path| matches!(p.to_str(), Some("a") | Some("a/b"));
        assert_eq!(nearest_existing_folder(Path::new("a/b/c/d"), &existing), Some(PathBuf::from("a/b")));
        assert_eq!(nearest_existing_folder(Path::new("a/b"), &existing), Some(PathBuf::from("a/b")));
        assert_eq!(nearest_existing_folder(Path::new("x/y"), &existing), None, "nothing above it exists");
        assert_eq!(nearest_existing_folder(Path::new(""), &existing), None);
    }
}
