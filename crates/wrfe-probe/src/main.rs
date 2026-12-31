//! A small program that opens file windows the way any program does. WRFE's setup window starts it, once as a 64-bit and once as a
//! 32-bit program, because Windows keeps the two apart: each has its own registration and its own DLL.
//!
//! * `--check`: without a window: whose DLL answers, whether every command is answered as Windows' own window answers it, and
//!   whether the whole way to WRFE and back works.
//! * `--show open|many|folder|save|extra [--owner <window>]`: a real window, and who put it up.
//! * `--old open|save|folder [--owner <window>]`: the same through the functions programs used before Windows Vista.
//!
//! The answer is one JSON object (see `report`).

#![cfg_attr(windows, windows_subsystem = "windows")]

mod report;

#[cfg(windows)]
mod check;
#[cfg(windows)]
mod show;

#[cfg(windows)]
fn main() {
    use std::io::Write;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let owner = after("--owner").and_then(|o| o.parse::<isize>().ok()).unwrap_or(0);
    let json = if args.iter().any(|a| a == "--check") {
        serde_json::to_string(&check::run())
    } else if let Some(kind) = after("--show") {
        serde_json::to_string(&show::new_kind(&kind, owner))
    } else if let Some(kind) = after("--old") {
        serde_json::to_string(&show::old_kind(&kind, owner))
    } else {
        Ok(String::new())
    };
    let _ = std::io::stdout().write_all(json.unwrap_or_default().as_bytes());
    let _ = std::io::stdout().flush();
}

#[cfg(not(windows))]
fn main() {
    let _ = (report::Check::default().all_ok(), report::Shown::default());
}
