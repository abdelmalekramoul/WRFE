//! What the test program says, one JSON object on its standard output. Read by the setup window (`crates/wrfe-guard` has this file too).

use serde::{Deserialize, Serialize};

/// Who put a file window up.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum By {
    Wrfe,
    Windows,
    #[default]
    Nobody,
}

/// One thing that was checked.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Step {
    pub name: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// The answer to `--check`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Check {
    pub bits: u32,
    /// The file Windows loaded for the Open window, and for the Save window.
    pub open_from: String,
    pub save_from: String,
    /// Both are WRFE's.
    pub ours: bool,
    /// Every command an app can give the two windows, answered as Windows' own window answers it.
    pub commands: Vec<Step>,
    /// The whole way from a program to WRFE and back, without a window: every kind of event, then the answer.
    pub way: Vec<Step>,
    pub way_ms: u64,
}

impl Check {
    pub fn commands_ok(&self) -> usize {
        self.commands.iter().filter(|s| s.ok).count()
    }
    pub fn way_ok(&self) -> bool {
        !self.way.is_empty() && self.way.iter().all(|s| s.ok)
    }
    pub fn all_ok(&self) -> bool {
        self.ours && self.commands_ok() == self.commands.len() && self.way_ok()
    }
}

/// The answer to `--show` and `--old`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Default)]
pub struct Shown {
    pub bits: u32,
    pub by: By,
    pub cancelled: bool,
    pub paths: Vec<String>,
    /// What the program's own controls held at the end (the window with extra buttons).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub extra: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub error: String,
}
