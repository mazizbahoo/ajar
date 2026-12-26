//! The Hyper Key: one physical key that holds Ctrl, Alt, Win and, if wanted, Shift.
//!
//! The key itself never gets through. In its place the chord goes down and up, so whatever is pressed meanwhile arrives
//! with it. The hook only carries out what is decided here.

use super::{vk, Modifier, ModifierKey, Modifiers};
use std::collections::BTreeSet;

/// Windows repeats a held key at least this often, and says nothing about it being a repeat.
const REPEATS_WITHIN: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HyperKey {
    CapsLock,
    Modifier(ModifierKey),
}
impl HyperKey {
    pub fn all() -> impl Iterator<Item = Self> {
        [Self::CapsLock].into_iter().chain(ModifierKey::ALL.map(Self::Modifier))
    }
    /// As the setting spells it. The original's names for Alt and Win mean the same keys.
    pub fn from_raw(raw: &str) -> Option<Self> {
        let raw = raw.replace("Option", "Alt").replace("Command", "Win");
        Self::all().find(|k| k.raw() == raw)
    }
    pub fn raw(self) -> &'static str {
        match self {
            Self::CapsLock => "capsLock",
            Self::Modifier(key) => {
                let all = ["leftControl", "rightControl", "leftAlt", "rightAlt", "leftShift", "rightShift", "leftWin", "rightWin"];
                all[key as usize]
            }
        }
    }
    pub fn vk(self) -> u16 {
        match self {
            Self::CapsLock => vk::CAPS_LOCK,
            Self::Modifier(key) => key.vk(),
        }
    }
    /// Whether it does something when pressed alone, which a quick press can then stand for.
    pub fn has_original_function(self) -> bool {
        self == Self::CapsLock
    }
}

/// What a press of the Hyper Key alone does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum QuickPress {
    #[default]
    Nothing,
    OriginalKey,
    Escape,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickPressEffect {
    Escape,
    SetCapsLock(bool),
}
impl QuickPress {
    pub fn raw(self) -> &'static str {
        ["none", "originalKey", "escape"][self as usize]
    }
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "originalKey" => Self::OriginalKey,
            "escape" => Self::Escape,
            _ => Self::Nothing,
        }
    }
    /// Only turning Caps Lock on takes a deliberate hold; any press turns it off.
    pub fn effect(self, held_for: f64, caps_lock_on: bool) -> Option<QuickPressEffect> {
        match self {
            Self::Nothing => None,
            Self::Escape => Some(QuickPressEffect::Escape),
            Self::OriginalKey if caps_lock_on => Some(QuickPressEffect::SetCapsLock(false)),
            Self::OriginalKey => (held_for >= 0.075).then_some(QuickPressEffect::SetCapsLock(true)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HyperSetup {
    pub key: HyperKey,
    pub includes_shift: bool,
    pub quick_press: QuickPress,
}

/// What is to be done about one key event.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HyperStep {
    /// Nobody else hears of the event.
    pub swallows: bool,
    pub presses: Vec<ModifierKey>,
    pub releases: Vec<ModifierKey>,
    /// It was pressed for so long, and nothing else meanwhile.
    pub unused: Option<f64>,
}
impl HyperStep {
    fn swallow() -> Self {
        Self { swallows: true, ..Self::default() }
    }
}

#[derive(Debug, Clone)]
pub struct HyperEngine {
    setup: HyperSetup,
    is_active: bool,
    /// Its press was swallowed, so its release is too.
    owns_release: bool,
    down_at: f64,
    last_down: f64,
    was_used: bool,
    /// The other modifiers under someone's fingers.
    others: BTreeSet<ModifierKey>,
}
impl HyperEngine {
    pub fn new(setup: HyperSetup) -> Self {
        Self { setup, is_active: false, owns_release: false, down_at: 0.0, last_down: 0.0, was_used: false, others: BTreeSet::new() }
    }
    pub fn setup(&self) -> HyperSetup {
        self.setup
    }
    pub fn is_active(&self) -> bool {
        self.is_active
    }
    /// The left ones, without those that someone holds anyway.
    fn chord(&self) -> Vec<ModifierKey> {
        ModifierKey::ALL.into_iter().filter(|k| self.is_of_chord(*k) && !self.others.contains(k)).collect()
    }
    fn is_of_chord(&self, key: ModifierKey) -> bool {
        key.is_left() && (key.modifier() != Modifier::Shift || self.setup.includes_shift)
    }
    pub fn modifiers(&self) -> Modifiers {
        Modifiers::hyper(self.setup.includes_shift)
    }
    pub fn handle(&mut self, code: u16, is_down: bool, at: f64) -> HyperStep {
        if code == self.setup.key.vk() {
            return if is_down { self.press(at) } else { self.release(at) };
        }
        let Some(key) = ModifierKey::from_vk(code) else {
            self.was_used |= is_down;
            return HyperStep::default();
        };
        if is_down { self.others.insert(key) } else { self.others.remove(&key) };
        self.was_used = true;
        // While the chord is held this one is down already and stays so.
        HyperStep { swallows: self.is_active && self.is_of_chord(key), ..HyperStep::default() }
    }
    fn press(&mut self, at: f64) -> HyperStep {
        let repeats = self.is_active || self.owns_release && at - self.last_down <= REPEATS_WITHIN;
        self.last_down = at;
        if repeats {
            return HyperStep::swallow();
        }
        (self.is_active, self.owns_release, self.was_used, self.down_at) = (true, true, false, at);
        HyperStep { presses: self.chord(), ..HyperStep::swallow() }
    }
    fn release(&mut self, at: f64) -> HyperStep {
        // One that was down before we listened has to come up again.
        let swallows = std::mem::take(&mut self.owns_release);
        if !self.is_active {
            return HyperStep { swallows, ..HyperStep::default() };
        }
        self.is_active = false;
        let unused = (!self.was_used && self.setup.key.has_original_function()).then_some(at - self.down_at);
        HyperStep { swallows, releases: self.chord(), unused, ..HyperStep::default() }
    }
    /// Gives up a hold whose end may never be heard. What it answers has to be let go of.
    pub fn reset(&mut self) -> Vec<ModifierKey> {
        self.others.clear();
        if std::mem::take(&mut self.is_active) { self.chord() } else { vec![] }
    }
}
