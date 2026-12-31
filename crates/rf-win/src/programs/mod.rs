//! Starting programs, finding their icons, and bringing their windows forward.

use std::path::PathBuf;

pub mod activate;
pub mod alphabet;
pub mod app_paths;
pub mod iconload;
pub mod iconpick;
pub mod icons;
pub mod identity;
pub mod launch;
pub mod recent;
pub mod resample;
pub mod source;
pub mod start;

/// How to start an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launch {
    /// Open this shortcut (`.lnk`) like Explorer does: its arguments, working directory and "run as" come along.
    Link(PathBuf),
    /// Start this program.
    Exe { path: PathBuf, args: String },
    /// A packaged (Store) app by its AppUserModelID.
    Packaged(String),
}
