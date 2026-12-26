//! Paste Sequentially's walk down the history, newest first, frozen when the walk begins.

use super::ClipItem;
use std::sync::Arc;

pub const IDLE_TIMEOUT: f64 = 60.0;
/// Outlasts the key press's delay and the target's read, so the next write can't beat that read.
pub const SETTLE_INTERVAL: f64 = 0.25;

#[derive(Debug, Clone)]
pub struct PasteSequence {
    /// Ids and not items, so an entry deleted on the way is passed over instead of pasted.
    ids: Vec<String>,
    next: usize,
    /// The clipboard as our last write left it; any other number is a copy made since.
    change: u32,
    last_paste: f64,
}
impl PasteSequence {
    pub fn new(history: &[Arc<ClipItem>], change: u32, now: f64) -> Self {
        Self { ids: history.iter().map(|i| i.id.clone()).collect(), next: 0, change, last_paste: now }
    }
    pub fn continues(&self, change: u32, now: f64) -> bool {
        change == self.change && now - self.last_paste < IDLE_TIMEOUT
    }
    pub fn is_settling(&self, now: f64) -> bool {
        now - self.last_paste < SETTLE_INTERVAL
    }
    /// None at the end, where the walk stops and does not wrap.
    pub fn next(&mut self, history: &[Arc<ClipItem>]) -> Option<Arc<ClipItem>> {
        while let Some(id) = self.ids.get(self.next) {
            self.next += 1;
            if let Some(item) = history.iter().find(|i| i.id == *id) {
                return Some(item.clone());
            }
        }
        None
    }
    pub fn record_paste(&mut self, change: u32, now: f64) {
        (self.change, self.last_paste) = (change, now);
    }
    pub fn retry_last(&mut self, change: u32) {
        if self.change == change {
            self.step_back();
        }
    }
    /// The last one never got out.
    pub fn step_back(&mut self) {
        self.next = self.next.saturating_sub(1);
    }
}
