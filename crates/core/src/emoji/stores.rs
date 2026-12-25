use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrequentEmoji {
    pub glyph: String,
    pub count: u64,
    pub last_used: f64,
}

/// What was used, newest first, and how often.
#[derive(Default)]
pub struct Frequent {
    pub records: Vec<FrequentEmoji>,
    pub revision: u64,
}
impl Frequent {
    const CAP: usize = 300;
    pub fn from_json(text: &str) -> Self {
        Self { records: tidy(serde_json::from_str(text).unwrap_or_default()), revision: 0 }
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.records).unwrap_or_default()
    }
    pub fn record(&mut self, glyph: &str, now: f64) {
        let at = self.records.iter().position(|r| r.glyph == glyph);
        let count = at.map_or(0, |i| self.records.remove(i).count);
        self.records.insert(0, FrequentEmoji { glyph: glyph.into(), count: count + 1, last_used: now });
        self.records.truncate(Self::CAP);
        self.revision += 1;
    }
    pub fn replace(&mut self, records: Vec<FrequentEmoji>) {
        self.records = tidy(records);
        self.revision += 1;
    }
    /// The most used first, the latest of equals before the others.
    pub fn top(&self, n: usize) -> Vec<String> {
        let mut all: Vec<_> = self.records.iter().collect();
        all.sort_by(|a, b| b.count.cmp(&a.count).then(b.last_used.total_cmp(&a.last_used)));
        all.into_iter().take(n).map(|r| r.glyph.clone()).collect()
    }
}
/// A backup can name a glyph twice; only its newest tally stays.
fn tidy(mut records: Vec<FrequentEmoji>) -> Vec<FrequentEmoji> {
    records.retain(|r| !r.glyph.is_empty() && r.count > 0);
    records.sort_by(|a, b| b.last_used.total_cmp(&a.last_used));
    let mut seen = HashSet::new();
    records.retain(|r| seen.insert(r.glyph.clone()));
    records.truncate(Frequent::CAP);
    records
}

/// Kept in the order the person chose, apart from usage so neither can rewrite the other.
#[derive(Default)]
pub struct Pinned {
    pub glyphs: Vec<String>,
    pub revision: u64,
}
impl Pinned {
    /// Only bounds a file somebody edited by hand.
    const CAP: usize = 3_000;
    pub fn from_json(text: &str) -> Self {
        let mut pins = Self::default();
        pins.replace(serde_json::from_str(text).unwrap_or_default());
        pins.revision = 0;
        pins
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.glyphs).unwrap_or_default()
    }
    pub fn toggle(&mut self, glyph: &str) {
        match self.glyphs.iter().position(|g| g == glyph) {
            _ if glyph.is_empty() => return,
            Some(i) => drop(self.glyphs.remove(i)),
            None => self.glyphs.push(glyph.into()),
        }
        self.revision += 1;
    }
    pub fn replace(&mut self, glyphs: Vec<String>) {
        let mut seen = HashSet::new();
        self.glyphs = glyphs.into_iter().filter(|g| !g.is_empty() && seen.insert(g.clone())).take(Self::CAP).collect();
        self.revision += 1;
    }
    pub fn swap(&mut self, glyph: &str, other: &str) {
        let at = |g: &str| self.glyphs.iter().position(|x| x == g);
        if let (Some(a), Some(b)) = (at(glyph), at(other)) {
            self.glyphs.swap(a, b);
            self.revision += 1;
        }
    }
}
