//! What a shortcut recorder hears, and what it shows meanwhile. The clock is handed in; `deadline` says when to come
//! back with `tick`.

use super::{vk, HotKeyBinding, KeyNames, KeyShortcut, ModifierEvent, ModifierKey, ModifierKeyDetector, Modifiers, RESOLUTION_WINDOW};
use std::collections::BTreeSet;

/// How long a refused shortcut stays on show.
const CONFLICT_DWELL: f64 = 1.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Captured {
    Nothing,
    /// Escape: the recorder closes and nothing changes.
    Cancelled,
    /// Backspace or Delete: the shortcut goes.
    Cleared,
    Binding(HotKeyBinding),
}

#[derive(Debug, Default)]
pub struct Capture {
    /// Without a field: only a shortcut counts, and Escape and Backspace stay what they are.
    is_live: bool,
    /// The shortcut in force. A modifier alone sets nothing without a field, but where it is that one it is a try.
    pub tries: Option<HotKeyBinding>,
    held: BTreeSet<ModifierKey>,
    detector: ModifierKeyDetector,
    /// A single tap that waits to see whether it is half of a double one.
    awaiting: Option<(ModifierKey, f64)>,
    conflict: Option<(HotKeyBinding, String, f64)>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shown {
    pub caps: Vec<String>,
    pub prefix: Option<String>,
    pub label: String,
    pub is_example: bool,
    pub is_conflict: bool,
}

impl Capture {
    pub fn new(is_live: bool) -> Self {
        Self { is_live, ..Self::default() }
    }
    /// Any key that is no modifier.
    pub fn key(&mut self, key: u16, modifiers: Modifiers) -> Captured {
        self.detector.cancel();
        self.awaiting = None;
        if !self.is_live && modifiers == Modifiers::NONE {
            match key {
                vk::ESCAPE => return Captured::Cancelled,
                vk::BACKSPACE | vk::DELETE => return Captured::Cleared,
                _ => {}
            }
        }
        KeyShortcut::capture(key, modifiers).map_or(Captured::Nothing, |s| Captured::Binding(HotKeyBinding::Combo(s)))
    }
    /// The modifiers now held.
    pub fn modifiers(&mut self, held: BTreeSet<ModifierKey>, now: f64) -> Captured {
        self.held = held.clone();
        match self.detector.handle(held, now) {
            None => {}
            Some(ModifierEvent::Pressed(key)) => self.awaiting = self.awaiting.filter(|a| a.0 == key),
            Some(ModifierEvent::Cancelled) => self.awaiting = None,
            Some(ModifierEvent::Released { key, double_tap: true, .. }) => {
                self.awaiting = None;
                return Captured::Binding(HotKeyBinding::DoubleModifier(key));
            }
            Some(ModifierEvent::Released { key, .. }) if self.is_live && self.tries == Some(HotKeyBinding::Modifier(key)) => {
                self.awaiting = None;
                return Captured::Binding(HotKeyBinding::Modifier(key));
            }
            // Someone who types on would set a shortcut without wanting one.
            Some(ModifierEvent::Released { .. }) if self.is_live => self.awaiting = None,
            Some(ModifierEvent::Released { key, held: true, .. }) => {
                self.awaiting = None;
                return Captured::Binding(HotKeyBinding::Modifier(key));
            }
            Some(ModifierEvent::Released { key, .. }) => self.awaiting = Some((key, now + RESOLUTION_WINDOW)),
        }
        Captured::Nothing
    }
    /// Another owner has it: that is shown for a moment, and the recorder goes on.
    pub fn refuse(&mut self, binding: HotKeyBinding, owner: String, now: f64) {
        self.conflict = Some((binding, owner, now + CONFLICT_DWELL));
    }
    /// Without a field to click; see `new`.
    pub fn is_live(&self) -> bool {
        self.is_live
    }
    /// What was refused a moment ago, and who has it.
    pub fn conflict(&self) -> Option<(HotKeyBinding, &str)> {
        self.conflict.as_ref().map(|c| (c.0, c.1.as_str()))
    }
    pub fn held_caps(&self, names: &KeyNames) -> Vec<String> {
        self.held.iter().fold(Modifiers::NONE, |all, k| all | k.modifier().into()).caps(names.hyper)
    }
    pub fn deadline(&self) -> Option<f64> {
        let conflict = self.conflict.as_ref().map(|c| c.2);
        self.awaiting.map(|a| a.1).into_iter().chain(conflict).min_by(f64::total_cmp)
    }
    pub fn tick(&mut self, now: f64) -> Captured {
        self.conflict.take_if(|c| c.2 <= now);
        let is_held = |key| self.held.contains(&key);
        match self.awaiting.take_if(|a| a.1 <= now && !is_held(a.0)) {
            Some((key, _)) => Captured::Binding(HotKeyBinding::Modifier(key)),
            None => Captured::Nothing,
        }
    }
    pub fn shown(&self, names: &KeyNames) -> Shown {
        let binding = |b: HotKeyBinding, label| Shown { caps: b.recorder_caps(names), prefix: b.recorder_prefix(), label, ..Shown::default() };
        if let Some((b, owner, _)) = &self.conflict {
            return Shown { is_conflict: true, ..binding(*b, owner.clone()) };
        }
        let lone = self.held.first().copied().filter(|_| self.held.len() == 1);
        if let Some((key, _)) = self.awaiting {
            return if lone == Some(key) {
                binding(HotKeyBinding::DoubleModifier(key), tr!("Release to record"))
            } else {
                binding(HotKeyBinding::Modifier(key), tr!("Press again for a double press"))
            };
        }
        if let Some(key) = lone {
            return binding(HotKeyBinding::Modifier(key), tr!("Release or complete the shortcut"));
        }
        if !self.held.is_empty() {
            return Shown { caps: self.held_caps(names), label: tr!("Press another key"), ..Shown::default() };
        }
        Shown { caps: vec!["Alt".into(), "A".into()], label: tr!("Type a shortcut"), is_example: true, ..Shown::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ModifierKey::*;

    fn held<const N: usize>(keys: [ModifierKey; N]) -> BTreeSet<ModifierKey> {
        BTreeSet::from(keys)
    }
    fn shown(c: &Capture) -> (Vec<String>, String) {
        let s = c.shown(&KeyNames::default());
        (s.caps, s.label)
    }

    #[test]
    fn a_chord_is_taken_as_it_is_pressed() {
        let mut c = Capture::new(false);
        assert!(c.shown(&KeyNames::default()).is_example);
        c.modifiers(held([LeftControl]), 0.0);
        assert_eq!(shown(&c).1, "Release or complete the shortcut");
        c.modifiers(held([LeftControl, LeftShift]), 0.1);
        assert_eq!(shown(&c), (vec!["Ctrl".into(), "Shift".into()], "Press another key".into()));
        let combo = KeyShortcut::new(vk::SPACE, Modifiers::CTRL | Modifiers::SHIFT);
        assert_eq!(c.key(vk::SPACE, Modifiers::CTRL | Modifiers::SHIFT), Captured::Binding(HotKeyBinding::Combo(combo)));
        assert_eq!(c.key(0x41, Modifiers::SHIFT), Captured::Nothing, "a capital letter is no shortcut");
    }
    #[test]
    fn bare_keys_leave_or_clear_the_field_and_mean_nothing_outside_it() {
        let mut c = Capture::new(false);
        assert_eq!(c.key(vk::ESCAPE, Modifiers::NONE), Captured::Cancelled);
        assert_eq!(c.key(vk::BACKSPACE, Modifiers::NONE), Captured::Cleared);
        assert_eq!(c.key(vk::DELETE, Modifiers::NONE), Captured::Cleared);
        assert!(matches!(c.key(vk::ESCAPE, Modifiers::CTRL), Captured::Binding(_)));
        let mut live = Capture::new(true);
        assert_eq!(live.key(vk::ESCAPE, Modifiers::NONE), Captured::Nothing);
        assert_eq!(live.key(vk::BACKSPACE, Modifiers::NONE), Captured::Nothing);
    }
    #[test]
    fn one_tap_waits_for_a_second_and_a_long_hold_does_not() {
        let mut c = Capture::new(false);
        c.modifiers(held([RightControl]), 0.0);
        assert_eq!(c.modifiers(held([]), 0.1), Captured::Nothing);
        assert_eq!(shown(&c).1, "Press again for a double press");
        assert_eq!(c.tick(0.3), Captured::Nothing);
        assert_eq!(c.tick(c.deadline().unwrap()), Captured::Binding(HotKeyBinding::Modifier(RightControl)));
        // Twice.
        c.modifiers(held([RightControl]), 5.0);
        c.modifiers(held([]), 5.1);
        c.modifiers(held([RightControl]), 5.2);
        assert_eq!(shown(&c).1, "Release to record");
        assert_eq!(c.modifiers(held([]), 5.3), Captured::Binding(HotKeyBinding::DoubleModifier(RightControl)));
        // Held for long.
        c.modifiers(held([LeftAlt]), 9.0);
        assert_eq!(c.modifiers(held([]), 9.6), Captured::Binding(HotKeyBinding::Modifier(LeftAlt)));
    }
    #[test]
    fn outside_a_field_only_a_double_tap_counts() {
        let mut c = Capture::new(true);
        c.modifiers(held([LeftAlt]), 0.0);
        assert_eq!(c.modifiers(held([]), 0.6), Captured::Nothing);
        c.modifiers(held([LeftAlt]), 2.0);
        c.modifiers(held([]), 2.1);
        assert_eq!(c.deadline(), None);
        c.modifiers(held([LeftAlt]), 2.2);
        assert_eq!(c.modifiers(held([]), 2.3), Captured::Binding(HotKeyBinding::DoubleModifier(LeftAlt)));
    }
    #[test]
    fn a_refused_shortcut_is_shown_with_its_owner_for_a_moment() {
        let mut c = Capture::new(false);
        let b = HotKeyBinding::Combo(KeyShortcut::new(vk::SPACE, Modifiers::ALT));
        c.refuse(b, "App Launcher".into(), 1.0);
        let s = c.shown(&KeyNames::default());
        assert!(s.is_conflict && s.label == "App Launcher" && s.caps.len() == 2);
        assert_eq!(c.deadline(), Some(2.5));
        c.tick(2.5);
        assert!(!c.shown(&KeyNames::default()).is_conflict);
    }
}
