//! Learns what the user opens, and by which query, as bounded on-device frecency data.

use super::matching::SearchText;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Seconds since the Unix epoch.
pub type Timestamp = f64;

pub const DAY: f64 = 86_400.0;
/// Each visit adds 100 to a score that halves every ten days and never drops below 1.
pub const HALF_LIFE: f64 = 10.0 * DAY;
pub const VISIT_WEIGHT: f64 = 100.0;
/// Past this since the last open, an entry's search terms stop steering the ranking.
pub const TERM_WINDOW: f64 = 408.0 * 3_600.0;
pub const TERM_LIMIT: usize = 3;
/// `exp` overflows a double just past this.
const EXPONENT_CEILING: f64 = 709.78;
/// Caps pasted input, so one visit cannot store a paragraph as a term.
const QUERY_LIMIT: usize = 64;

/// One entry's usage: a decaying score, and the terms it was last opened by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherVisit {
    /// When the decayed score falls back to 1, so a later anchor is always the higher score.
    pub anchor: Timestamp,
    pub opened_at: Timestamp,
    /// Distinct and folded, most recent last, at most `TERM_LIMIT`.
    pub search_terms: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LauncherUsage {
    /// 1 for an entry never opened, or opened too long ago to count.
    pub frecency: f64,
    /// Empty unless the entry was opened recently enough for its terms to steer a query.
    pub search_terms: Vec<String>,
}

impl Default for LauncherUsage {
    fn default() -> Self {
        Self { frecency: 1.0, search_terms: Vec::new() }
    }
}

fn decay() -> f64 {
    std::f64::consts::LN_2 / HALF_LIFE
}

pub fn frecency(anchor: Timestamp, at: Timestamp) -> f64 {
    (decay() * (anchor - at)).min(EXPONENT_CEILING).exp().max(1.0)
}

/// The anchor that puts the score at `score + VISIT_WEIGHT` right now.
pub fn anchor_for(score: f64, at: Timestamp) -> Timestamp {
    at + (score + VISIT_WEIGHT).ln() / decay()
}

/// The form a query is matched in, so a term is stored as the ranking will compare it.
pub fn normalize(query: &str) -> String {
    SearchText::new(query.trim(), true).string()
}

pub fn usage_of(visit: Option<&LauncherVisit>, at: Timestamp) -> LauncherUsage {
    let Some(visit) = visit else { return LauncherUsage::default() };
    let frecency = frecency(visit.anchor, at);
    let recent = frecency > 1.0 && at - visit.opened_at < TERM_WINDOW;
    LauncherUsage {
        frecency,
        search_terms: if recent { visit.search_terms.clone() } else { Vec::new() },
    }
}

/// The table itself. Persistence is the caller's: every mutation bumps `revision`.
#[derive(Debug, Clone, Default)]
pub struct LauncherRankingStore {
    pub visits: BTreeMap<String, LauncherVisit>,
    pub revision: u64,
}

impl LauncherRankingStore {
    pub fn new(stored: BTreeMap<String, LauncherVisit>, now: Timestamp) -> Self {
        Self { visits: live(stored, now), revision: 0 }
    }

    pub fn from_json(json: &str, now: Timestamp) -> Self {
        Self::new(serde_json::from_str(json).unwrap_or_default(), now)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.visits).unwrap_or_else(|_| "{}".into())
    }

    /// `query` is `None` when the text was no search for the entry, like a category word.
    pub fn visit(&mut self, key: &str, query: Option<&str>, now: Timestamp) {
        if key.is_empty() {
            return;
        }
        let previous = self.visits.get(key);
        let score = previous.map_or(1.0, |v| frecency(v.anchor, now));
        let mut terms = previous.map(|v| v.search_terms.clone()).unwrap_or_default();
        if let Some(term) = query.map(normalize) {
            if !term.is_empty() && term.chars().count() <= QUERY_LIMIT {
                terms.retain(|t| *t != term);
                terms.push(term);
                let extra = terms.len().saturating_sub(TERM_LIMIT);
                terms.drain(..extra);
            }
        }
        self.visits.insert(
            key.to_owned(),
            LauncherVisit { anchor: anchor_for(score, now), opened_at: now, search_terms: terms },
        );
        self.revision += 1;
    }

    pub fn usage(&self, key: &str, now: Timestamp) -> LauncherUsage {
        usage_of(self.visits.get(key), now)
    }

    pub fn has_ranking(&self, key: &str) -> bool {
        self.visits.contains_key(key)
    }

    pub fn is_empty(&self) -> bool {
        self.visits.is_empty()
    }
    pub fn reset(&mut self, key: &str) {
        if self.visits.remove(key).is_some() {
            self.revision += 1;
        }
    }

    pub fn reset_all(&mut self) {
        if !self.visits.is_empty() {
            self.visits.clear();
            self.revision += 1;
        }
    }

    /// Replaces the table wholesale from a backup, dropping what loading would.
    pub fn replace(&mut self, imported: BTreeMap<String, LauncherVisit>, now: Timestamp) {
        self.visits = live(imported, now);
        self.revision += 1;
    }
}

/// A passed anchor scores 1 with its terms gated off, which is exactly an entry never opened.
fn live(table: BTreeMap<String, LauncherVisit>, now: Timestamp) -> BTreeMap<String, LauncherVisit> {
    table.into_iter().filter(|(key, visit)| !key.is_empty() && visit.anchor > now).collect()
}
