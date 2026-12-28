//! Turns presses of lone modifiers into the shortcuts bound to them. Waiting is left to the caller: `deadline` says
//! when to come back with `tick`.

use super::taps::MAX_HOLD;
use super::{DoubleTapDetector, HotKeyBinding, Modifier, ModifierEvent, ModifierKey, ModifierKeyDetector, RESOLUTION_WINDOW};
use std::collections::BTreeSet;

/// What became of the key that is held to talk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    Pressed,
    Released,
    Cancelled,
}
#[derive(Debug, Default)]
pub struct TapMonitor {
    bound: BTreeSet<HotKeyBinding>,
    double_taps: DoubleTapDetector,
    keys: ModifierKeyDetector,
    /// A single tap that waits to see whether it is half of a double one.
    pending: Option<(ModifierKey, f64)>,
    hold_key: Option<ModifierKey>,
    /// When the key that is down counts as held.
    hold_due: Option<f64>,
    is_holding: bool,
    hold: Option<Hold>,
}
impl TapMonitor {
    pub fn bound(&self) -> &BTreeSet<HotKeyBinding> {
        &self.bound
    }
    /// `hold_key` works by being held instead of tapped.
    pub fn update(&mut self, bound: BTreeSet<HotKeyBinding>, hold_key: Option<ModifierKey>) {
        if bound != self.bound || hold_key != self.hold_key {
            (self.bound, self.hold_key) = (bound, hold_key);
            self.reset();
        }
    }
    pub fn reset(&mut self) {
        self.double_taps.reset();
        self.keys.reset();
        self.pending = None;
        self.cancel_hold();
    }
    pub fn holds(&self) -> Option<ModifierKey> {
        self.hold_key
    }
    /// What happened to the held key since the last look.
    pub fn take_hold(&mut self) -> Option<Hold> {
        self.hold.take()
    }
    fn cancel_hold(&mut self) {
        self.hold_due = None;
        if std::mem::take(&mut self.is_holding) {
            self.hold = Some(Hold::Cancelled);
        }
    }
    /// Return and Escape end a dictation, so they don't break off the key that is held for it.
    pub fn end_key(&mut self) {
        if !self.is_holding {
            self.other_input();
        }
    }
    /// A key that is no modifier, or a click.
    pub fn other_input(&mut self) {
        self.double_taps.cancel();
        self.keys.cancel();
        self.pending = None;
        self.cancel_hold();
    }
    pub fn deadline(&self) -> Option<f64> {
        self.pending.map(|p| p.1).into_iter().chain(self.hold_due).min_by(f64::total_cmp)
    }
    pub fn tick(&mut self, now: f64) -> Option<HotKeyBinding> {
        if self.hold_due.take_if(|due| *due <= now).is_some() {
            (self.is_holding, self.hold) = (true, Some(Hold::Pressed));
        }
        let (key, _) = self.pending.take_if(|p| p.1 <= now)?;
        Some(HotKeyBinding::Modifier(key))
    }
    /// The modifiers now held. A shortcut runs on the last release, so its key is up by then.
    pub fn modifiers(&mut self, held: BTreeSet<ModifierKey>, now: f64) -> Option<HotKeyBinding> {
        let either: BTreeSet<Modifier> = held.iter().map(|k| k.modifier()).collect();
        let sided = self.keys.handle(held, now).and_then(|event| self.sided(event, now));
        let double = self.double_taps.handle(either, now).map(HotKeyBinding::DoubleTap);
        match double.filter(|b| self.bound.contains(b)) {
            Some(b) => {
                self.pending = None;
                Some(b)
            }
            None => sided,
        }
    }
    fn sided(&mut self, event: ModifierEvent, now: f64) -> Option<HotKeyBinding> {
        match event {
            ModifierEvent::Pressed(key) if self.hold_key == Some(key) => {
                self.hold_due = Some(now + MAX_HOLD);
                None
            }
            ModifierEvent::Released { key, .. } if self.hold_key == Some(key) => {
                self.hold_due = None;
                if std::mem::take(&mut self.is_holding) {
                    self.hold = Some(Hold::Released);
                }
                None
            }
            ModifierEvent::Pressed(key) => {
                self.pending = self.pending.filter(|p| p.0 == key);
                None
            }
            ModifierEvent::Released { held: true, .. } => {
                self.pending = None;
                None
            }
            ModifierEvent::Cancelled => {
                self.pending = None;
                self.cancel_hold();
                None
            }
            ModifierEvent::Released { key, double_tap, .. } => {
                let (single, double) = (HotKeyBinding::Modifier(key), HotKeyBinding::DoubleModifier(key));
                if double_tap && self.bound.contains(&double) {
                    self.pending = None;
                    return Some(double);
                }
                if !self.bound.contains(&single) {
                    return None;
                }
                self.pending = None;
                let has_double =
                    self.bound.contains(&double) || self.bound.contains(&HotKeyBinding::DoubleTap(key.modifier()));
                if has_double {
                    self.pending = Some((key, now + RESOLUTION_WINDOW));
                    return None;
                }
                self.keys.cancel();
                Some(single)
            }
        }
    }
}
