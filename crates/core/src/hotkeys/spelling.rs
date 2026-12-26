//! Shortcuts as words, for the settings file: `ctrl+alt+left`, `double-tap win`, `left ctrl`.

use super::{vk, HotKeyBinding, KeyNames, KeyShortcut, Modifier, ModifierKey, Modifiers};
use std::collections::BTreeMap;

pub struct HotKeySpelling {
    /// The Hyper chord while there is a Hyper Key, so it is written `hyper` again.
    hyper: Option<Modifiers>,
    by_key: BTreeMap<u16, String>,
    by_character: BTreeMap<String, u16>,
}
const HYPER: &str = "hyper";
const DOUBLE_TAP: &str = "double-tap ";
const RAW: &str = "key-";

/// Keys whose character is invisible, or shared with a key the file must tell apart.
const NAMED: [(u16, &str); 31] = [
    (vk::SPACE, "space"),
    (vk::RETURN, "return"),
    (vk::TAB, "tab"),
    (vk::BACKSPACE, "backspace"),
    (vk::DELETE, "delete"),
    (vk::INSERT, "insert"),
    (vk::ESCAPE, "escape"),
    (vk::LEFT, "left"),
    (vk::RIGHT, "right"),
    (vk::UP, "up"),
    (vk::DOWN, "down"),
    (vk::HOME, "home"),
    (vk::END, "end"),
    (vk::PAGE_UP, "page-up"),
    (vk::PAGE_DOWN, "page-down"),
    (vk::PRINT_SCREEN, "print-screen"),
    (vk::PAUSE, "pause"),
    (vk::KEYPAD_0, "keypad-0"),
    (vk::KEYPAD_0 + 1, "keypad-1"),
    (vk::KEYPAD_0 + 2, "keypad-2"),
    (vk::KEYPAD_0 + 3, "keypad-3"),
    (vk::KEYPAD_0 + 4, "keypad-4"),
    (vk::KEYPAD_0 + 5, "keypad-5"),
    (vk::KEYPAD_0 + 6, "keypad-6"),
    (vk::KEYPAD_0 + 7, "keypad-7"),
    (vk::KEYPAD_0 + 8, "keypad-8"),
    (vk::KEYPAD_0 + 9, "keypad-9"),
    (0x6A, "keypad-multiply"),
    (0x6B, "keypad-plus"),
    (0x6D, "keypad-minus"),
    (0x6F, "keypad-divide"),
];
/// Read as well, never written.
const ALIASES: [(&str, u16); 4] = [("enter", vk::RETURN), ("esc", vk::ESCAPE), ("forward-delete", vk::DELETE), ("keypad-decimal", 0x6E)];

fn name(key: u16) -> Option<String> {
    if super::is_function_key(key) {
        return Some(format!("f{}", key - vk::F1 + 1));
    }
    NAMED.iter().find(|n| n.0 == key).map(|n| n.1.to_owned())
}
fn named(text: &str) -> Option<u16> {
    let number = text.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()).filter(|n| (1..=24).contains(n));
    let plain = || NAMED.iter().find(|n| n.1 == text).map(|n| n.0);
    let alias = || ALIASES.iter().find(|a| a.0 == text).map(|a| a.1);
    number.map(|n| vk::F1 + n - 1).or_else(plain).or_else(alias)
}
fn word(m: Modifier) -> &'static str {
    match m {
        Modifier::Control => "ctrl",
        Modifier::Alt => "alt",
        Modifier::Shift => "shift",
        Modifier::Win => "win",
    }
}
fn modifier(text: &str) -> Option<Modifier> {
    Some(match text {
        "ctrl" | "control" => Modifier::Control,
        "alt" | "option" | "opt" => Modifier::Alt,
        "shift" => Modifier::Shift,
        "win" | "windows" | "super" => Modifier::Win,
        _ => return None,
    })
}
fn side(key: ModifierKey) -> String {
    format!("{} {}", if key.is_left() { "left" } else { "right" }, word(key.modifier()))
}
fn sided(text: &str) -> Option<ModifierKey> {
    let (side, rest) = text.split_once(' ')?;
    let m = modifier(rest)?;
    let is_left = match side {
        "left" => true,
        "right" => false,
        _ => return None,
    };
    ModifierKey::ALL.into_iter().find(|k| k.modifier() == m && k.is_left() == is_left)
}

impl HotKeySpelling {
    pub fn new(names: &KeyNames) -> Self {
        let (mut by_key, mut by_character) = (BTreeMap::new(), BTreeMap::new());
        // Ascending, so a character two keys type is spelled by the lower one both ways.
        for (key, character) in &names.characters {
            let text = character.to_lowercase();
            let spellable = !text.is_empty() && text.chars().all(|c| !c.is_whitespace() && !c.is_control());
            if name(*key).is_none() && spellable && !by_character.contains_key(&text) {
                by_key.insert(*key, text.clone());
                by_character.insert(text, *key);
            }
        }
        Self { hyper: names.hyper, by_key, by_character }
    }

    pub fn text(&self, binding: HotKeyBinding) -> String {
        match binding {
            HotKeyBinding::Combo(s) => self.combo(s),
            HotKeyBinding::DoubleTap(m) => format!("{DOUBLE_TAP}{}", word(m)),
            HotKeyBinding::Modifier(key) => side(key),
            HotKeyBinding::DoubleModifier(key) => format!("{DOUBLE_TAP}{}", side(key)),
        }
    }
    fn combo(&self, s: KeyShortcut) -> String {
        let hyper = self.hyper.filter(|h| s.modifiers.has(*h));
        let rest = s.modifiers.without(hyper.unwrap_or_default());
        let mut parts: Vec<String> = hyper.map(|_| HYPER.to_owned()).into_iter().collect();
        parts.extend(rest.iter().map(|m| word(m).to_owned()));
        parts.push(name(s.key).or_else(|| self.by_key.get(&s.key).cloned()).unwrap_or_else(|| format!("{RAW}{}", s.key)));
        parts.join("+")
    }

    /// None for anything the recorder would refuse, so the file can't bind what the app can't.
    pub fn binding(&self, text: &str) -> Option<HotKeyBinding> {
        let text = text.trim().to_lowercase();
        if let Some(rest) = text.strip_prefix(DOUBLE_TAP) {
            let one = sided(rest).map(HotKeyBinding::DoubleModifier);
            return one.or_else(|| modifier(rest).map(HotKeyBinding::DoubleTap));
        }
        sided(&text).map(HotKeyBinding::Modifier).or_else(|| self.shortcut(&text).map(HotKeyBinding::Combo))
    }
    fn shortcut(&self, text: &str) -> Option<KeyShortcut> {
        let mut words: Vec<&str> = text.split('+').map(str::trim).collect();
        // `ctrl++` names the plus key itself, which the split leaves as two empty words.
        if words.len() > 2 && words[words.len() - 2..] == ["", ""] {
            words.truncate(words.len() - 2);
            words.push("+");
        }
        let key = self.key(words.pop()?)?;
        let modifiers = words.iter().try_fold(Modifiers::NONE, |all, w| {
            let one = if *w == HYPER { self.hyper } else { modifier(w).map(Modifiers::from) };
            one.map(|m| all | m)
        })?;
        KeyShortcut::capture(key, modifiers)
    }
    fn key(&self, text: &str) -> Option<u16> {
        let raw = || text.strip_prefix(RAW)?.parse().ok().filter(|k| (1..255).contains(k));
        named(text).or_else(|| self.by_character.get(text).copied()).or_else(raw)
    }
}
