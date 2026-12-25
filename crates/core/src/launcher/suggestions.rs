//! What the user reaches for, offered while the search field is empty.

use super::order::{by_usage, Signals};
use super::ranking::Timestamp;

pub const LIMIT: usize = 5;
/// A just-installed app is offered before it has ever been opened.
pub const RECENT_INSTALL_LIMIT: usize = 2;
pub const RECENT_INSTALL_WINDOW: f64 = 5.0 * 60.0;

#[derive(Debug, Clone, Default)]
pub struct Traits {
    pub signals: Signals,
    pub installed_at: Option<Timestamp>,
    /// A bound shortcut is already a faster way in than this section.
    pub has_hot_key: bool,
    /// A built-in command worth offering someone with no history yet; higher first.
    pub priority: Option<i32>,
}

/// Indices into `all`, which holds only what may be suggested.
pub fn select(all: &[Traits], now: Timestamp) -> Vec<usize> {
    let order = |indices: Vec<usize>| -> Vec<usize> {
        by_usage(&indices, |i| all[*i].signals.clone()).into_iter().map(|p| indices[p]).collect()
    };
    let is_fresh = |t: &Traits| {
        t.signals.usage.frecency <= 1.0
            && t.installed_at.is_some_and(|i| now - i < RECENT_INSTALL_WINDOW)
    };
    let mut picked = order((0..all.len()).filter(|i| is_fresh(&all[*i])).collect());
    picked.truncate(RECENT_INSTALL_LIMIT);
    let used = order(
        (0..all.len())
            .filter(|i| {
                !picked.contains(i)
                    && all[*i].signals.usage.frecency > 1.0
                    && !all[*i].has_hot_key
            })
            .collect(),
    );
    picked.extend(used);
    if picked.len() < LIMIT {
        let mut fill: Vec<(usize, i32)> = (0..all.len())
            .filter(|i| {
                !picked.contains(i) && all[*i].signals.alias.is_none() && !all[*i].has_hot_key
            })
            .filter_map(|i| all[i].priority.map(|p| (i, p)))
            .collect();
        fill.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        picked.extend(fill.into_iter().map(|(i, _)| i));
    }
    picked.truncate(LIMIT);
    picked
}
