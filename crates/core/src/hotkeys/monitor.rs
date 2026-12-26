//! Turns presses of lone modifiers into the shortcuts bound to them. Waiting is left to the caller: `deadline` says
//! when to come back with `tick`.

use super::{DoubleTapDetector, HotKeyBinding, Modifier, ModifierEvent, ModifierKey, ModifierKeyDetector, RESOLUTION_WINDOW};
use std::collections::BTreeSet;

#[derive(Debug, Default)]
pub struct TapMonitor {
    bound: BTreeSet<HotKeyBinding>,
    double_taps: DoubleTapDetector,
    keys: ModifierKeyDetector,
    /// A single tap that waits to see whether it is half of a double one.
    pending: Option<(ModifierKey, f64)>,
}
impl TapMonitor {
    pub fn bound(&self) -> &BTreeSet<HotKeyBinding> {
        &self.bound
    }
    pub fn update(&mut self, bound: BTreeSet<HotKeyBinding>) {
        if bound != self.bound {
            self.bound = bound;
            self.reset();
        }
    }
    pub fn reset(&mut self) {
        self.double_taps.reset();
        self.keys.reset();
        self.pending = None;
    }
    /// A key that is no modifier, or a click.
    pub fn other_input(&mut self) {
        self.double_taps.cancel();
        self.keys.cancel();
        self.pending = None;
    }
    pub fn deadline(&self) -> Option<f64> {
        self.pending.map(|p| p.1)
    }
    pub fn tick(&mut self, now: f64) -> Option<HotKeyBinding> {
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
            ModifierEvent::Pressed(key) => {
                self.pending = self.pending.filter(|p| p.0 == key);
                None
            }
            ModifierEvent::Released { held: true, .. } | ModifierEvent::Cancelled => {
                self.pending = None;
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
