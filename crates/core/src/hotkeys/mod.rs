//! What a global shortcut is bound to and what it is made of. Which program holds which key is the platform's part.

mod action;
mod capture;
pub mod conflicts;
mod hyper;
mod monitor;
mod spelling;
mod store;
mod taps;

pub use action::HotKeyAction;
pub use capture::{Capture, Captured, Shown};
pub use hyper::{HyperEngine, HyperKey, HyperSetup, HyperStep, QuickPress, QuickPressEffect};
pub use monitor::{Hold, TapMonitor};
pub use spelling::HotKeySpelling;
pub use store::HotKeys;
pub use taps::{DoubleTapDetector, ModifierEvent, ModifierKeyDetector, MAX_GAP, MAX_HOLD, RESOLUTION_WINDOW};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Windows' own numbers for the keys that have a name here.
pub mod vk {
    pub const BACKSPACE: u16 = 0x08;
    pub const TAB: u16 = 0x09;
    pub const RETURN: u16 = 0x0D;
    pub const PAUSE: u16 = 0x13;
    pub const CAPS_LOCK: u16 = 0x14;
    pub const ESCAPE: u16 = 0x1B;
    pub const SPACE: u16 = 0x20;
    pub const PAGE_UP: u16 = 0x21;
    pub const PAGE_DOWN: u16 = 0x22;
    pub const END: u16 = 0x23;
    pub const HOME: u16 = 0x24;
    pub const LEFT: u16 = 0x25;
    pub const UP: u16 = 0x26;
    pub const RIGHT: u16 = 0x27;
    pub const DOWN: u16 = 0x28;
    pub const PRINT_SCREEN: u16 = 0x2C;
    pub const INSERT: u16 = 0x2D;
    pub const DELETE: u16 = 0x2E;
    pub const KEYPAD_0: u16 = 0x60;
    pub const F1: u16 = 0x70;
    pub const F24: u16 = 0x87;
}

/// Ctrl, Alt, Shift and Win, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Modifier {
    Control,
    Alt,
    Shift,
    Win,
}
impl Modifier {
    pub const ALL: [Modifier; 4] = [Modifier::Control, Modifier::Alt, Modifier::Shift, Modifier::Win];
    pub fn cap(self) -> &'static str {
        match self {
            Modifier::Control => "Ctrl",
            Modifier::Alt => "Alt",
            Modifier::Shift => "Shift",
            Modifier::Win => "Win",
        }
    }
}

/// A set of modifiers. Any other bit is dropped on the way in, so none can throw equality off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub struct Modifiers(u8);
impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const CTRL: Self = Self(1);
    pub const ALT: Self = Self(2);
    pub const SHIFT: Self = Self(4);
    pub const WIN: Self = Self(8);
    pub fn has(self, all: Self) -> bool {
        self.0 & all.0 == all.0
    }
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
    pub fn iter(self) -> impl Iterator<Item = Modifier> {
        Modifier::ALL.into_iter().filter(move |m| self.has((*m).into()))
    }
    /// What the Hyper Key stands for: Ctrl, Alt and Win, and Shift when it is included.
    pub fn hyper(includes_shift: bool) -> Self {
        let narrow = Self::CTRL | Self::ALT | Self::WIN;
        if includes_shift { narrow | Self::SHIFT } else { narrow }
    }
    /// One cap each, the whole Hyper chord as a single ✦ while there is a Hyper Key.
    pub fn caps(self, hyper: Option<Self>) -> Vec<String> {
        let (star, rest) = match hyper {
            Some(chord) if self.has(chord) => (Some(HYPER_CAP.to_owned()), self.without(chord)),
            _ => (None, self),
        };
        star.into_iter().chain(rest.iter().map(|m| m.cap().to_owned())).collect()
    }
}
pub const HYPER_CAP: &str = "✦";
impl From<u8> for Modifiers {
    fn from(bits: u8) -> Self {
        Self(bits & 0xF)
    }
}
impl From<Modifiers> for u8 {
    fn from(m: Modifiers) -> u8 {
        m.0
    }
}
impl From<Modifier> for Modifiers {
    fn from(m: Modifier) -> Self {
        Self(1 << m as u8)
    }
}
impl std::ops::BitOr for Modifiers {
    type Output = Self;
    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// One of the eight keys, for a shortcut that is a modifier alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModifierKey {
    LeftControl,
    RightControl,
    LeftAlt,
    RightAlt,
    LeftShift,
    RightShift,
    LeftWin,
    RightWin,
}
impl ModifierKey {
    pub const ALL: [ModifierKey; 8] = {
        use ModifierKey::*;
        [LeftControl, RightControl, LeftAlt, RightAlt, LeftShift, RightShift, LeftWin, RightWin]
    };
    pub fn modifier(self) -> Modifier {
        Modifier::ALL[self as usize / 2]
    }
    pub fn is_left(self) -> bool {
        self as usize % 2 == 0
    }
    pub fn from_vk(code: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.vk() == code)
    }
    pub fn vk(self) -> u16 {
        [0xA2, 0xA3, 0xA4, 0xA5, 0xA0, 0xA1, 0x5B, 0x5C][self as usize]
    }
}

/// A key with its modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct KeyShortcut {
    pub key: u16,
    pub modifiers: Modifiers,
}
impl KeyShortcut {
    pub fn new(key: u16, modifiers: Modifiers) -> Self {
        Self { key, modifiers }
    }
    /// From a key press, or none: Ctrl, Alt or Win is required, except with a function key.
    pub fn capture(key: u16, modifiers: Modifiers) -> Option<Self> {
        let commands = modifiers.without(Modifiers::SHIFT) != Modifiers::NONE;
        (commands || is_function_key(key)).then_some(Self { key, modifiers })
    }
    /// Moves a chord recorded with the other Hyper set to the one in force.
    pub fn retargeting_hyper(self, includes_shift: bool) -> Self {
        let stale = Modifiers::hyper(!includes_shift);
        if !self.modifiers.has(stale) {
            return self;
        }
        Self { modifiers: self.modifiers.without(stale) | Modifiers::hyper(includes_shift), ..self }
    }
    pub fn caps(self, names: &KeyNames) -> Vec<String> {
        let mut caps = self.modifiers.caps(names.hyper);
        caps.push(names.cap(self.key));
        caps
    }
}
pub fn is_function_key(key: u16) -> bool {
    (vk::F1..=vk::F24).contains(&key)
}

/// How keys are called on this keyboard, and what the Hyper Key stands for while there is one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyNames {
    /// Each key's own character in the layout.
    pub characters: BTreeMap<u16, String>,
    pub hyper: Option<Modifiers>,
}
impl KeyNames {
    fn cap(&self, key: u16) -> String {
        let fixed = match key {
            vk::RETURN => "↵",
            vk::TAB => "⇥",
            vk::SPACE => return tr!("Space"),
            vk::BACKSPACE => "Backspace",
            vk::DELETE => "Del",
            vk::INSERT => "Ins",
            vk::ESCAPE => "Esc",
            vk::LEFT => "←",
            vk::RIGHT => "→",
            vk::UP => "↑",
            vk::DOWN => "↓",
            vk::HOME => "Home",
            vk::END => "End",
            vk::PAGE_UP => "PgUp",
            vk::PAGE_DOWN => "PgDn",
            vk::PRINT_SCREEN => "PrtSc",
            vk::PAUSE => "Pause",
            f if is_function_key(f) => return format!("F{}", f - vk::F1 + 1),
            _ => return self.characters.get(&key).map_or("?".into(), |c| c.to_uppercase()),
        };
        fixed.into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HotKeyBinding {
    Combo(KeyShortcut),
    /// Either side, as a settings file may ask for.
    DoubleTap(Modifier),
    Modifier(ModifierKey),
    DoubleModifier(ModifierKey),
}
impl HotKeyBinding {
    pub fn caps(self, names: &KeyNames) -> Vec<String> {
        match self {
            Self::Combo(s) => s.caps(names),
            Self::Modifier(key) => vec![if key.is_left() { tr!("Left") } else { tr!("Right") }, key.modifier().cap().into()],
            Self::DoubleTap(m) => vec![m.cap().into(); 2],
            Self::DoubleModifier(key) => vec![key.modifier().cap().into(); 2],
        }
    }
    /// The small letter a recorder draws inside the cap of one side's key.
    pub fn recorder_prefix(self) -> Option<String> {
        match self {
            Self::Modifier(key) => (if key.is_left() { tr!("Left") } else { tr!("Right") }).chars().next().map(String::from),
            _ => None,
        }
    }
    pub fn recorder_caps(self, names: &KeyNames) -> Vec<String> {
        let skipped = self.recorder_prefix().is_some() as usize;
        self.caps(names).split_off(skipped)
    }
    pub fn shortcut(self) -> Option<KeyShortcut> {
        match self {
            Self::Combo(s) => Some(s),
            _ => None,
        }
    }
    /// Windows registers no modifier alone, so these are listened for.
    pub fn is_tap(self) -> bool {
        self.shortcut().is_none()
    }
    pub fn hold_key(self) -> Option<ModifierKey> {
        match self {
            Self::Modifier(key) => Some(key),
            _ => None,
        }
    }
    /// The keys on the keyboard that take part in it.
    pub fn modifier_keys(self) -> Vec<ModifierKey> {
        match self {
            Self::Modifier(key) | Self::DoubleModifier(key) => vec![key],
            Self::DoubleTap(m) => ModifierKey::ALL.into_iter().filter(|k| k.modifier() == m).collect(),
            Self::Combo(_) => vec![],
        }
    }
    pub fn conflicts(self, other: Self, holds_modifier: bool) -> bool {
        if self == other {
            return true;
        }
        let theirs = other.modifier_keys();
        if !self.modifier_keys().iter().any(|k| theirs.contains(k)) {
            return false;
        }
        let overlap = matches!(
            (self, other),
            (Self::DoubleTap(_), Self::DoubleModifier(_)) | (Self::DoubleModifier(_), Self::DoubleTap(_))
        );
        holds_modifier || overlap
    }
}
