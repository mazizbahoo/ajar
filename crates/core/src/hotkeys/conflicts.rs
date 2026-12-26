//! What else on this PC may take the Hyper Key first.

use serde_json::Value;

/// Programs known to remap keys, by how their files start. They may do so or not; they are named and never acted on.
const REMAPPERS: [(&str, &str); 5] = [
    ("autohotkey", "AutoHotkey"),
    ("powertoys.keyboardmanagerengine", "PowerToys Keyboard Manager"),
    ("raycast", "Raycast"),
    ("kanata", "Kanata"),
    ("keytweak", "KeyTweak"),
];

/// Those among the running programs, each once.
pub fn remappers<'a>(programs: impl IntoIterator<Item = &'a str>) -> Vec<&'static str> {
    let programs: Vec<String> = programs.into_iter().map(str::to_lowercase).collect();
    REMAPPERS.iter().filter(|r| programs.iter().any(|p| p.starts_with(r.0))).map(|r| r.1).collect()
}

/// A key as the keyboard itself numbers it, with 0xE0 above for the second of a pair.
fn scan_code(vk: u16) -> Option<u16> {
    Some(match vk {
        0x14 => 0x3A,
        0xA0 => 0x2A,
        0xA1 => 0x36,
        0xA2 => 0x1D,
        0xA3 => 0xE01D,
        0xA4 => 0x38,
        0xA5 => 0xE038,
        0x5B => 0xE05B,
        0x5C => 0xE05C,
        _ => return None,
    })
}
/// Whether Windows' own `Scancode Map` turns the key into another one, or into none.
/// Two empty words, the number of pairs with the closing one, then for each what comes out and what is pressed.
pub fn is_in_scancode_map(map: &[u8], vk: u16) -> bool {
    let words: Vec<u16> = map.chunks_exact(2).map(|w| u16::from_le_bytes([w[0], w[1]])).collect();
    let count = words.get(4).map_or(0, |n| *n as usize);
    let Some(code) = scan_code(vk) else { return false };
    words.get(6..).unwrap_or_default().chunks_exact(2).take(count.saturating_sub(1)).any(|p| p[1] == code && p[0] != code)
}

/// Whether PowerToys' Keyboard Manager turns the key into something else, by its `default.json`.
pub fn is_in_keyboard_manager(settings: &str, vk: u16) -> bool {
    let Ok(all) = serde_json::from_str::<Value>(settings) else { return false };
    let lists = ["remapKeys", "remapKeysToText"].map(|k| all[k]["inProcess"].as_array().cloned().unwrap_or_default());
    // It also has one number for either key of a pair.
    let either = match vk {
        0xA0 | 0xA1 => 0x10,
        0xA2 | 0xA3 => 0x11,
        0xA4 | 0xA5 => 0x12,
        0x5B | 0x5C => 0x104,
        _ => vk,
    };
    let is_ours = |r: &Value| r["originalKeys"].as_str().and_then(|k| k.parse().ok()).is_some_and(|k: u16| k == vk || k == either);
    lists.iter().flatten().any(|r| is_ours(r) && r["newRemapKeys"] != r["originalKeys"])
}
