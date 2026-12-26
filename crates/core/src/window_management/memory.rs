//! What is remembered of each window that was moved: where it came from, and how far its cycle is.

use super::Rect;
use crate::launcher::WindowCommand;
use std::collections::HashMap;
use std::hash::Hash;

/// Drift up to this is the app's own rounding; more is someone dragging it.
const TOLERANCE: f64 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    /// Where the window was before we first touched it.
    pub restore: Rect,
    /// Going back means fullscreen again, not that frame.
    pub restores_fullscreen: bool,
    /// Where it was seen after our last change, which need not be where it was sent.
    pub applied: Rect,
    pub applied_fullscreen: bool,
    /// None for a size of the user's own, which never cycles and is no tile.
    pub command: Option<WindowCommand>,
    pub tile: Option<WindowCommand>,
    pub step: usize,
    pub screen: i64,
    pub origin_screen: i64,
    pub at: f64,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decision {
    pub step: usize,
    /// Where the chain began, from which the walk over the displays counts.
    pub origin_screen: i64,
    pub restore: Rect,
    pub restores_fullscreen: bool,
    pub can_restore: bool,
    /// Only while the window still sits where a tile left it.
    pub last_tile: Option<WindowCommand>,
}
/// What is known of a window at the moment of a press.
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub frame: Rect,
    pub screen: i64,
    pub is_fullscreen: bool,
}

#[derive(Debug, Clone)]
pub struct WindowActionMemory<K> {
    pub capacity: usize,
    /// Seconds after which a cycle starts over; None never does.
    pub cycle_timeout: Option<f64>,
    records: HashMap<K, Record>,
    /// The longest unused first.
    order: Vec<K>,
}
impl<K> Default for WindowActionMemory<K> {
    fn default() -> Self {
        Self { capacity: 64, cycle_timeout: None, records: HashMap::new(), order: Vec::new() }
    }
}
impl<K: Hash + Eq + Clone> WindowActionMemory<K> {
    pub fn len(&self) -> usize {
        self.records.len()
    }
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
    pub fn record(&self, key: &K) -> Option<&Record> {
        self.records.get(key)
    }

    /// The step of the cycle and the way back. Nothing is kept until `commit` knows what came of it.
    pub fn decide(&self, key: &K, command: Option<WindowCommand>, seen: Seen, cycle_length: usize, now: f64) -> Decision {
        let fresh = Decision {
            step: 0,
            origin_screen: seen.screen,
            restore: seen.frame,
            restores_fullscreen: seen.is_fullscreen,
            can_restore: false,
            last_tile: None,
        };
        let Some(r) = self.records.get(key) else { return fresh };
        let untouched = if seen.is_fullscreen { r.applied_fullscreen } else { is_close(&seen.frame, &r.applied) };
        if !untouched {
            return Decision { can_restore: true, ..fresh };
        }
        let expired = self.cycle_timeout.is_some_and(|t| now - r.at > t);
        let continues = cycle_length > 1 && command == r.command && seen.screen == r.screen && !expired;
        Decision {
            step: if continues { (r.step + 1) % cycle_length } else { 0 },
            origin_screen: if continues { r.origin_screen } else { seen.screen },
            restore: r.restore,
            restores_fullscreen: r.restores_fullscreen,
            can_restore: true,
            last_tile: r.tile,
        }
    }

    /// `landed` has to be read back from the window, not assumed.
    pub fn commit(&mut self, key: K, command: Option<WindowCommand>, tile: Option<WindowCommand>, d: Decision, landed: Seen, now: f64) {
        let record = Record {
            restore: d.restore,
            restores_fullscreen: d.restores_fullscreen,
            applied: landed.frame,
            applied_fullscreen: landed.is_fullscreen,
            command,
            tile,
            step: d.step,
            screen: landed.screen,
            origin_screen: d.origin_screen,
            at: now,
        };
        self.records.insert(key.clone(), record);
        self.order.retain(|k| *k != key);
        self.order.push(key);
        while self.order.len() > self.capacity {
            let oldest = self.order.remove(0);
            self.records.remove(&oldest);
        }
    }
    /// Ends the chain but keeps the way back, as going fullscreen needs.
    pub fn forget_cycle(&mut self, key: &K, is_fullscreen: bool) {
        if let Some(r) = self.records.get_mut(key) {
            r.step = 0;
            r.origin_screen = r.screen;
            r.applied_fullscreen = is_fullscreen;
        }
    }
    pub fn forget_where(&mut self, gone: impl Fn(&K) -> bool) {
        self.records.retain(|k, _| !gone(k));
        self.order.retain(|k| !gone(k));
    }
}
fn is_close(a: &Rect, b: &Rect) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    near(a.x, b.x) && near(a.y, b.y) && near(a.width, b.width) && near(a.height, b.height)
}
