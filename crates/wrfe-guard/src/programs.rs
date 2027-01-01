//! Which programs asked for a file window, and what they got: read from the log that the DLL (inside each program) and WRFE write.

use std::collections::HashMap;

/// What a program got the last time it asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Got {
    Wrfe,
    /// Windows' own window, and why, as the log says it.
    Windows(String),
    /// Asked, and not answered yet.
    Asking,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// Its file name, as Windows shows it.
    pub name: String,
    /// 64 or 32; 0: not known.
    pub bits: u32,
    pub got: Got,
    /// Seconds since 1970.
    pub at: u64,
    pub times: u32,
}

/// One line of the log: when, which program, which side wrote it, and what.
struct Line<'a> {
    at: u64,
    program: &'a str,
    /// The DLL's own kind (64 or 32); `None`: WRFE wrote the line.
    dll: Option<u32>,
    what: &'a str,
}

fn line(l: &str) -> Option<Line<'_>> {
    let (at, rest) = l.split_once(' ')?;
    let at = at.parse().ok()?;
    // `name[pid] dll64 1.0.0-abc1234 what` or `WRFE[pid] app 1.0.0 what`; a program's name may have spaces and brackets of its own
    let end = rest.find("] ")?;
    let open = rest[..end].rfind('[')?;
    let (side, tail) = rest[end + 2..].split_once(' ')?;
    let (_, what) = tail.split_once(' ')?;
    let dll = match side {
        "dll64" => Some(64),
        "dll32" => Some(32),
        "app" => None,
        _ => return None,
    };
    Some(Line { at, program: &rest[..open], dll, what })
}

/// The test programs of the setup window itself, and WRFE: not programs the user tried.
fn own(name: &str) -> bool {
    name.to_lowercase().starts_with("wrfe")
}

/// The programs in the log since `since`, the last one first.
pub fn read(log: &str, since: u64) -> Vec<Program> {
    let mut all: HashMap<String, Program> = HashMap::new();
    for l in log.lines().filter_map(line).filter(|l| l.at >= since) {
        // who, which kind, what it got, and whether this is a new question of it
        let (name, bits, got, asked) = match l.dll {
            Some(bits) => {
                let (got, asked) = if let Some(why) = l.what.strip_prefix("show: Windows' window: ") {
                    (Got::Windows(why.into()), true)
                } else if l.what == "show: Windows' window" {
                    (Got::Windows(String::new()), false)
                } else if let Some(why) = l.what.strip_prefix("create: ") {
                    (Got::Windows(why.split(", Windows'").next().unwrap_or(why).into()), true)
                } else if l.what.starts_with("show: ") && l.what.contains(", owner ") {
                    (Got::Asking, true)
                } else if l.what == "show: cancelled" || l.what.starts_with("show: ") && l.what.contains(" picked ") {
                    (Got::Wrfe, false)
                } else {
                    continue;
                };
                (l.program, bits, got, asked)
            }
            // (WRFE's own word: a program from the Store writes its log lines where nobody else sees them)
            None => {
                let Some(rest) = l.what.strip_prefix("app picker: a window for ") else { continue };
                let (name, bits) = rest.rsplit_once(" (").map_or((rest, 0), |(n, b)| (n, b.trim_end_matches(" bit)").parse().unwrap_or(0)));
                // (the DLL's line about the same window came a moment before: one question, not two)
                let told = all.get(&name.to_lowercase()).is_some_and(|p| p.got == Got::Asking);
                (name, bits, Got::Wrfe, !told)
            }
        };
        if own(name) || name.is_empty() {
            continue;
        }
        let p = all.entry(name.to_lowercase()).or_insert_with(|| Program { name: name.into(), bits, got: Got::Asking, at: l.at, times: 0 });
        p.at = l.at;
        p.got = got;
        p.times += u32::from(asked);
        if bits != 0 {
            p.bits = bits;
        }
    }
    let mut out: Vec<Program> = all.into_values().collect();
    out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
100 notepad.exe[11] dll64 1.0.0-abc show: Open, owner 0x1, 0 control(s) 
101 WRFE[5] app 1.0.0 app picker: a window for notepad.exe (64 bit)
105 notepad.exe[11] dll64 1.0.0-abc show: Open picked 1 item(s), 1 event sink(s)
110 firefox.exe[12] dll64 1.0.0-abc create: built in or listed by the user, Windows' dialog
120 My App [beta].exe[13] dll32 1.0.0-abc show: Save, owner 0x1, 2 control(s) Check \"x\"
121 My App [beta].exe[13] dll32 1.0.0-abc show: cancelled
130 old.exe[14] dll32 1.0.0-abc show: Save, owner 0x1, 0 control(s) 
131 old.exe[14] dll32 1.0.0-abc pick: can't start C:\\x\\WRFE.exe: gone
132 old.exe[14] dll32 1.0.0-abc show: Windows' window
140 WRFE[5] app 1.0.0 app picker: a window for Store App.exe (64 bit)
150 wrfe-test64.exe[15] dll64 1.0.0-abc show: Open, owner 0x1, 0 control(s) 
nonsense
160 broken[
170 off.exe[16] dll64 1.0.0-abc show: Windows' window: WRFE is switched off
";

    #[test]
    fn the_programs_that_asked_and_what_they_got() {
        let all = read(LOG, 0);
        let of = |n: &str| all.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("{n}"));
        assert_eq!((of("notepad.exe").got.clone(), of("notepad.exe").bits, of("notepad.exe").times), (Got::Wrfe, 64, 1), "asked once");
        assert_eq!(of("firefox.exe").got, Got::Windows("built in or listed by the user".into()));
        assert_eq!((of("My App [beta].exe").got.clone(), of("My App [beta].exe").bits), (Got::Wrfe, 32));
        assert_eq!(of("old.exe").got, Got::Windows(String::new()), "it broke off");
        assert_eq!((of("Store App.exe").got.clone(), of("Store App.exe").times), (Got::Wrfe, 1), "only WRFE's own word");
        assert_eq!(of("off.exe").got, Got::Windows("WRFE is switched off".into()));
        assert!(!all.iter().any(|p| p.name.starts_with("wrfe")), "the test program is not the user's");
        assert_eq!(all[0].name, "off.exe", "the last one first");
        assert_eq!(all.len(), 6);
    }

    #[test]
    fn only_what_came_after_a_moment() {
        assert_eq!(read(LOG, 135).len(), 2);
        assert!(read(LOG, 1000).is_empty() && read("", 0).is_empty());
    }
}
