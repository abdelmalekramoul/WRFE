//! Type-to-select for the desktop. Pure; the clock is a parameter.
//!
//! The same rules as the file list (`folder_view::on_typeahead`): typing keeps extending one text for 900 ms after the last key; the
//! first item whose folded name starts with it is selected, searching from the cursor; the same letter typed again and again cycles
//! through the items that start with it. The items are taken in column-major order (down the first column, then the next), the order
//! the desktop reads in. Names are folded with `rf_core::entry::fold_case` so that `I`, `i`, `İ` and `ı` meet.

use rf_core::entry::fold_case;

pub const WINDOW_MS: u64 = 900;

#[derive(Debug, Clone, Default)]
pub struct TypeSelect {
    text: String,
    last_ms: Option<u64>,
}

impl TypeSelect {
    /// A typed character (`ch` is the key's text). `items`: id and shown name in reading order; `cursor`: the item the keyboard is on.
    /// Returns the item to select, or `None` when nothing matches (the typed text is still kept, as it is in the file list).
    /// (Generic over the id: the sidebar's folder tree uses the same rules with its node ids, Discord 2026-12-09.)
    pub fn key<T: PartialEq + Clone>(&mut self, ch: &str, now_ms: u64, items: &[(T, String)], cursor: Option<&T>) -> Option<T> {
        if ch.is_empty() || ch.chars().any(char::is_control) || items.is_empty() {
            return None;
        }
        let fresh = self.last_ms.is_none_or(|t| now_ms.saturating_sub(t) > WINDOW_MS);
        if fresh {
            self.text.clear();
        }
        self.text.push_str(&fold_case(ch));
        self.last_ms = Some(now_ms);
        let first = self.text.chars().next()?;
        // one letter typed again and again cycles
        let single_repeat = self.text.chars().count() > 1 && self.text.chars().all(|c| c == first);
        let needle = if single_repeat { first.to_string() } else { self.text.clone() };
        let at = cursor.and_then(|c| items.iter().position(|(id, _)| id == c));
        let n = items.len();
        let start = match at {
            Some(c) if fresh || single_repeat => c + 1,
            Some(c) => c,
            None => 0,
        };
        (0..n).map(|k| &items[(start + k) % n]).find(|(_, name)| fold_case(name).starts_with(&needle)).map(|(id, _)| id.clone())
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(names: &[&str]) -> Vec<(String, String)> {
        names.iter().map(|n| (n.to_string(), n.to_string())).collect()
    }

    #[test]
    fn typing_finds_the_first_name_that_starts_with_the_text_and_keeps_extending() {
        let it = items(&["Alpha", "Beta", "Bravo", "Brave new.txt"]);
        let mut t = TypeSelect::default();
        assert_eq!(t.key("b", 0, &it, None), Some("Beta".to_string()));
        // "br" within the window: from the cursor (on Beta) the first that starts with "br"
        assert_eq!(t.key("r", 300, &it, Some(&"Beta".to_string())), Some("Bravo".to_string()));
        assert_eq!(t.key("a", 500, &it, Some(&"Bravo".to_string())), Some("Bravo".to_string()), "\"bra\" still matches the cursor item");
        assert_eq!(t.key("v", 600, &it, Some(&"Bravo".to_string())), Some("Bravo".to_string()));
        assert_eq!(t.key("e", 700, &it, Some(&"Bravo".to_string())), Some("Brave new.txt".to_string()));
        // nothing matches
        assert_eq!(t.key("z", 800, &it, Some(&"Brave new.txt".to_string())), None);
    }

}
