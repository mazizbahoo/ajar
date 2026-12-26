//! Recognises a modifier pressed on its own. The clock is handed in, so every boundary can be tested.

use super::{Modifier, ModifierKey};
use std::collections::BTreeSet;

pub const MAX_HOLD: f64 = 0.25;
/// Longest gap between the first tap's release and the second tap's press.
pub const MAX_GAP: f64 = 0.30;
/// How long a single tap waits for a second one.
pub const RESOLUTION_WINDOW: f64 = MAX_GAP + MAX_HOLD + 0.02;

/// Two taps of the same modifier, whichever side each was on.
#[derive(Debug, Default)]
pub struct DoubleTapDetector {
    held: BTreeSet<Modifier>,
    press: Option<(Modifier, f64)>,
    pending: Option<(Modifier, f64)>,
}
impl DoubleTapDetector {
    /// The modifiers now held. Answers on the second release, never the press.
    pub fn handle(&mut self, held: BTreeSet<Modifier>, now: f64) -> Option<Modifier> {
        let previous = std::mem::replace(&mut self.held, held);
        if self.held.is_empty() {
            return self.complete(now);
        }
        // A tap begins only from nothing held, so an unwinding chord isn't a fresh press.
        if previous.is_empty() && self.held.len() == 1 {
            self.press = self.held.first().map(|m| (*m, now));
        } else {
            self.cancel();
        }
        None
    }
    fn complete(&mut self, now: f64) -> Option<Modifier> {
        let Some((modifier, started)) = self.press.take().filter(|p| now - p.1 <= MAX_HOLD) else {
            self.cancel();
            return None;
        };
        if self.pending.take().is_some_and(|(m, released)| m == modifier && started - released <= MAX_GAP) {
            return Some(modifier);
        }
        self.pending = Some((modifier, now));
        None
    }
    /// A key or a click turns the press in flight into a chord.
    pub fn cancel(&mut self) {
        self.press = None;
        self.pending = None;
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ModifierEvent {
    Pressed(ModifierKey),
    Released { key: ModifierKey, double_tap: bool, held: bool },
    Cancelled,
}

/// One key pressed on its own, told apart from its twin on the other side.
#[derive(Debug, Default)]
pub struct ModifierKeyDetector {
    held: BTreeSet<ModifierKey>,
    press: Option<(ModifierKey, f64)>,
    pending: Option<(ModifierKey, f64)>,
}
impl ModifierKeyDetector {
    pub fn handle(&mut self, keys: BTreeSet<ModifierKey>, now: f64) -> Option<ModifierEvent> {
        if keys == self.held {
            return None;
        }
        let previous = std::mem::replace(&mut self.held, keys);
        if self.held.is_empty() {
            let (key, started) = self.press.take()?;
            let held = now - started > MAX_HOLD;
            let double_tap = !held && self.pending.is_some_and(|(k, released)| k == key && started - released <= MAX_GAP);
            self.pending = (!held && !double_tap).then_some((key, now));
            return Some(ModifierEvent::Released { key, double_tap, held });
        }
        let lone = self.held.first().copied().filter(|_| previous.is_empty() && self.held.len() == 1);
        let Some(key) = lone else {
            self.cancel();
            return Some(ModifierEvent::Cancelled);
        };
        self.pending = self.pending.filter(|p| p.0 == key);
        self.press = Some((key, now));
        Some(ModifierEvent::Pressed(key))
    }
    pub fn cancel(&mut self) {
        self.press = None;
        self.pending = None;
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
