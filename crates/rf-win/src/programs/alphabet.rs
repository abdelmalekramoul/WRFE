//! The order of names in a list, by the Turkish or the plain alphabet.

use std::cmp::Ordering;

/// Turkish alphabet order, with Q, W and X so Latin and pinyin names beginning with them still have their own headings.
const TURKISH: &str = "abcçdefgğhıijklmnoöpqrsştuüvwxyz";

/// What a character sorts as, ahead of letters: symbols, then digits, then letters in the alphabet's order.
fn rank(c: char, turkish: bool) -> u32 {
    let lower = fold_case(c, turkish);
    if let Some(i) = if turkish { TURKISH.chars().position(|a| a == lower) } else { None } {
        return 1_000 + i as u32;
    }
    if lower.is_ascii_digit() {
        return 500 + lower as u32 - '0' as u32;
    }
    if lower.is_alphabetic() {
        let base = strip_accent(lower);
        if base.is_ascii_lowercase() {
            // the same slots as the Turkish letters of the same name, so a Turkish `c` and a Turkish `ç` are neighbours too
            let i = if turkish { TURKISH.chars().position(|a| a == base).unwrap_or(0) } else { base as usize - 'a' as usize };
            return 1_000 + i as u32;
        }
        // another alphabet: after the Latin letters, by code point
        return 2_000 + lower as u32;
    }
    // spaces and punctuation, by code point, before the digits
    (lower as u32).min(499)
}

/// Lower case by the language's rules: in Turkish `I` is the dotless `ı` and `İ` is the dotted `i`.
fn fold_case(c: char, turkish: bool) -> char {
    match (c, turkish) {
        ('I', true) => 'ı',
        ('İ', _) => 'i',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

/// A letter without its mark, for languages without that letter in their alphabet.
fn strip_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'ı' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'ş' => 's',
        'ğ' => 'g',
        other => other,
    }
}

/// The sort key of a name: one rank per character. Names are compared by this first, so `Çalış` comes after `Cep` and before `Dosya`
/// in Turkish, and `ı` before `i`.
pub fn key(name: &str, turkish: bool) -> Vec<u32> {
    name.trim().chars().map(|c| rank(c, turkish)).collect()
}

/// The order of two names.
pub fn compare(a: &str, b: &str, turkish: bool) -> Ordering {
    key(a, turkish)
        .cmp(&key(b, turkish))
        // the same letters in a different case or with different marks: a stable, deterministic order
        .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
        .then_with(|| a.cmp(b))
}

