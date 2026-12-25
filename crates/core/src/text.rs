//! Folding, romanization and comparison shared by every search surface.

use std::cmp::Ordering;
use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

fn is_format(c: char) -> bool {
    get_general_category(c) == GeneralCategory::Format
}

/// Case, accent and width folding that never depends on the system language.
pub fn fold(value: &str) -> String {
    if !value.chars().any(|c| c as u32 >= 0xAD) {
        return value.to_lowercase();
    }
    let composed: String = value.nfc().filter(|c| !is_format(*c)).collect();
    fold_marks(&composed)
}

/// Width and diacritics go, except where a mark is part of a letter (kana, Hangul).
fn fold_marks(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if is_hangul(c) {
            out.push(c);
            continue;
        }
        // Half and full width forms carry a compatibility mapping; other compatibility forms stay.
        if matches!(c as u32, 0xFF01..=0xFFEE | 0x3000) {
            for k in std::iter::once(c).nfkc() {
                push_unmarked(&mut out, k);
            }
        } else {
            push_unmarked(&mut out, c);
        }
    }
    let lowered = out.to_lowercase();
    if lowered.contains('\u{307}') || lowered.contains('ß') {
        return lowered.replace('\u{307}', "").replace('ß', "ss");
    }
    lowered
}

fn push_unmarked(out: &mut String, c: char) {
    for d in std::iter::once(c).nfd() {
        if !is_combining_mark(d) {
            out.push(d);
        }
    }
}

fn is_hangul(c: char) -> bool {
    in_ranges(HANGUL, c)
}

const HAN: &[(u32, u32)] = &[(0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0xF900, 0xFAFF)];
const KANA: &[(u32, u32)] = &[(0x3040, 0x309F), (0x30A0, 0x30FF), (0x31F0, 0x31FF)];
const HANGUL: &[(u32, u32)] = &[(0x1100, 0x11FF), (0x3130, 0x318F), (0xA960, 0xA97F), (0xAC00, 0xD7AF)];
const CYRILLIC: &[(u32, u32)] = &[(0x0400, 0x052F)];

fn in_ranges(ranges: &[(u32, u32)], c: char) -> bool {
    let v = c as u32;
    ranges.iter().any(|(a, b)| (*a..=*b).contains(&v))
}

/// The scripts worth their own rule; everything else a generic transliteration handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Han,
    Japanese,
    Hangul,
    Cyrillic,
    Other,
}

/// The first script with a rule of its own, kana before Han so a Japanese title routes right.
pub fn script_of(name: &str) -> Option<Script> {
    let (mut han, mut hangul, mut cyrillic, mut other) = (false, false, false, false);
    for c in name.chars() {
        if in_ranges(KANA, c) {
            return Some(Script::Japanese);
        }
        if in_ranges(HAN, c) {
            han = true;
        } else if in_ranges(HANGUL, c) {
            hangul = true;
        } else if in_ranges(CYRILLIC, c) {
            cyrillic = true;
        } else if c as u32 > 0x24F && c.is_alphabetic() {
            other = true;
        }
    }
    if han {
        Some(Script::Han)
    } else if hangul {
        Some(Script::Hangul)
    } else if cyrillic {
        Some(Script::Cyrillic)
    } else if other {
        Some(Script::Other)
    } else {
        None
    }
}

/// What a name in another script gets typed as: words one space apart, folded.
/// `None` when the name is Latin already.
pub fn romanize(name: &str) -> Option<String> {
    let reading = match script_of(name)? {
        Script::Han => han_reading(name),
        Script::Japanese => {
            let kana: String = name.chars().filter(|c| !in_ranges(HAN, *c)).collect();
            any_ascii::any_ascii(&kana)
        }
        Script::Hangul | Script::Other => {
            let composed: String = name.nfc().collect();
            any_ascii::any_ascii(&composed)
        }
        Script::Cyrillic => cyrillic_reading(name),
    };
    let spaced = reading.split_whitespace().collect::<Vec<_>>().join(" ");
    let folded = fold(&spaced);
    (!folded.is_empty() && folded != fold(name)).then_some(folded)
}

fn han_reading(name: &str) -> String {
    use pinyin::ToPinyin;
    let mut out = String::new();
    for c in name.chars() {
        if let Some(p) = c.to_pinyin() {
            out.push(' ');
            // `ü` is typed as `u`, the way the original's diacritic fold leaves it.
            out.push_str(&p.plain().replace('ü', "u"));
            out.push(' ');
        } else if in_ranges(HAN, c) {
            out.push(' ');
            out.push_str(any_ascii::any_ascii_char(c));
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

fn cyrillic_reading(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().nfc() {
        let latin = match c {
            'а' => "a",
            'б' => "b",
            'в' => "v",
            'г' | 'ґ' => "g",
            'д' => "d",
            'е' | 'э' => "e",
            'ё' => "yo",
            'є' => "ye",
            'ж' => "zh",
            'з' => "z",
            'и' | 'і' => "i",
            'ї' => "yi",
            'й' | 'ы' => "y",
            'к' => "k",
            'л' => "l",
            'м' => "m",
            'н' => "n",
            'о' => "o",
            'п' => "p",
            'р' => "r",
            'с' => "s",
            'т' => "t",
            'у' | 'ў' => "u",
            'ф' => "f",
            'х' => "kh",
            'ц' => "ts",
            'ч' => "ch",
            'ш' => "sh",
            'щ' => "shch",
            'ъ' | 'ь' => "",
            'ю' => "yu",
            'я' => "ya",
            other if other.is_alphanumeric() => {
                out.push(other);
                continue;
            }
            _ => " ",
        };
        out.push_str(latin);
    }
    out
}

/// Numeric, case-blind and accent-aware last: `Item 2` before `Item 10`.
pub fn natural_compare(a: &str, b: &str) -> Ordering {
    natural_folded(&fold(a), &fold(b)).then_with(|| a.to_lowercase().cmp(&b.to_lowercase())).then_with(|| b.cmp(a))
}

fn natural_folded(a: &str, b: &str) -> Ordering {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let trim = |s: &[char]| -> Vec<char> {
                let z = s.iter().take_while(|c| **c == '0').count();
                s[z..].to_vec()
            };
            let (na, nb) = (trim(&a[si..i]), trim(&b[sj..j]));
            let order = na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb));
            if order != Ordering::Equal {
                return order;
            }
        } else {
            let order = collation_class(a[i]).cmp(&collation_class(b[j])).then_with(|| a[i].cmp(&b[j]));
            if order != Ordering::Equal {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Space, punctuation, digits, then letters, the order a dictionary collation gives.
fn collation_class(c: char) -> u8 {
    if c.is_whitespace() {
        0
    } else if c.is_ascii_digit() || c.is_numeric() {
        2
    } else if c.is_alphabetic() {
        3
    } else {
        1
    }
}

/// Case-insensitive ordering for lists that sort by display name.
pub fn name_compare(a: &str, b: &str) -> Ordering {
    natural_compare(a, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shared_fold_ignores_width_and_language() {
        assert_eq!(fold("ｃａｆｅ"), "cafe");
        assert_eq!(fold("I"), "i");
        assert_eq!(fold("\u{200E}Safari"), "safari");
        assert_eq!(fold("Café Noir"), "cafe noir");
        assert_eq!(fold("İstanbul"), "istanbul");
    }

    #[test]
    fn hangul_folds_the_same_composed_or_decomposed() {
        let composed = "한글";
        let decomposed: String = composed.nfd().collect();
        assert_eq!(fold(composed), fold(&decomposed));
    }

    #[test]
    fn natural_order_is_numeric() {
        assert_eq!(natural_compare("Item 2", "Item 10"), Ordering::Less);
        assert_eq!(natural_compare("alpha", "Beta"), Ordering::Less);
    }
}

/// A file's size as Explorer writes it: steps of 1,024 and three digits.
pub fn file_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let (mut n, mut unit) = (bytes as f64 / 1024.0, 0);
    while n >= 1000.0 && unit < 3 {
        n /= 1024.0;
        unit += 1;
    }
    let places = if n < 10.0 { 2 } else { (n < 100.0) as usize };
    // Cut, not rounded, as Explorer does.
    let step = 10f64.powi(places as i32);
    format!("{:.places$} {}", (n * step).floor() / step, ["KB", "MB", "GB", "TB"][unit])
}

#[cfg(test)]
mod size_tests {
    #[test]
    fn sizes_read_as_explorer_writes_them() {
        for (bytes, text) in [
            (0, "0 bytes"),
            (532, "532 bytes"),
            (1340, "1.30 KB"),
            (23506, "22.9 KB"),
            (2400016, "2.28 MB"),
            (2400000000, "2.23 GB"),
        ] {
            assert_eq!(super::file_size(bytes), text);
        }
    }
}
