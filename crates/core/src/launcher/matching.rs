//! The scorer: the best alignment of a query over a text, where a word start outscores any letter.

use crate::text;
use serde::{Deserialize, Serialize};

pub const SPACE: u16 = 0x20;

/// Folded once per index change, never per keystroke.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct SearchText {
    /// UTF-16, so scores and lengths equal the original's for every script.
    pub units: Vec<u16>,
    /// Word starts no separator marks, such as a capital after a lowercase letter.
    pub humps: Vec<usize>,
}

impl SearchText {
    /// `transliterated` reads another script the way it is typed: `微信` as `wei xin`.
    pub fn new(raw: &str, transliterated: bool) -> Self {
        let latin = if transliterated { text::romanize(raw) } else { None };
        let humps = if latin.is_none() { humps(raw) } else { Vec::new() };
        let folded = latin.unwrap_or_else(|| text::fold(raw));
        Self { units: folded.encode_utf16().collect(), humps }
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    pub fn string(&self) -> String {
        String::from_utf16_lossy(&self.units)
    }

    /// Two texts as one phrase, so `brew search` reaches `Search` under `Brew`.
    pub fn joined(&self, other: &SearchText) -> SearchText {
        let mut units = self.units.clone();
        units.push(SPACE);
        units.extend_from_slice(&other.units);
        let shift = self.units.len() + 1;
        let mut humps = self.humps.clone();
        humps.extend(other.humps.iter().map(|h| h + shift));
        SearchText { units, humps }
    }
}

/// ASCII only: its fold keeps every index, where a non-ASCII fold can shift them.
fn humps(raw: &str) -> Vec<usize> {
    let mut out = Vec::new();
    let (mut before, mut previous) = (0u8, 0u8);
    for (offset, byte) in raw.bytes().enumerate() {
        if byte >= 0x80 {
            return Vec::new();
        }
        let starts = (previous.is_ascii_lowercase() && byte.is_ascii_uppercase())
            || (previous.is_ascii_digit() && byte.is_ascii_alphabetic());
        if starts {
            out.push(offset);
        } else if before.is_ascii_uppercase()
            && previous.is_ascii_uppercase()
            && byte.is_ascii_lowercase()
        {
            // The capital before this lowercase letter ends an acronym and starts a word.
            out.push(offset - 1);
        }
        (before, previous) = (previous, byte);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Exact,
    /// `skipped` counts query separators with nothing to land on.
    Scored { score: i64, skipped: i64 },
}

impl Outcome {
    pub fn value(self) -> i64 {
        match self {
            Outcome::Exact => i64::MAX,
            Outcome::Scored { score, .. } => score,
        }
    }
}

/// Below this many letters the pre-check costs more than the alignment it would skip.
const PRECHECK_THRESHOLD: usize = 2;
const NONE: i64 = i64::MIN;

pub fn is_separator(unit: u16) -> bool {
    matches!(unit, 0x09 | 0x0A | 0x20 | 0x28 | 0x29 | 0x2D | 0x2E | 0x2F | 0x5B | 0x5D)
}

pub fn match_text(query: &SearchText, target: &SearchText) -> Option<Outcome> {
    let (q, t) = (&query.units, &target.units);
    if q.is_empty() {
        return None;
    }
    if q == t {
        return Some(Outcome::Exact);
    }
    let letters = q.iter().filter(|u| !is_separator(**u)).count();
    if letters > t.len() {
        return None;
    }
    if letters > PRECHECK_THRESHOLD && !is_rough_subsequence(q, t) {
        return None;
    }
    align(q, t, &target.humps, letters)
}

/// A query separator may skip ahead, so this only rules out a letter the text lacks.
fn is_rough_subsequence(q: &[u16], t: &[u16]) -> bool {
    let mut position = 0;
    for &unit in q {
        if is_separator(unit) {
            if position < t.len() && is_separator(t[position]) {
                position += 1;
            }
            continue;
        }
        match t[position..].iter().position(|u| *u == unit) {
            Some(found) => position += found + 1,
            None => return false,
        }
    }
    true
}

/// One row per query character; a running maximum keeps a row linear in the text.
fn align(q: &[u16], t: &[u16], humps: &[usize], letters: usize) -> Option<Outcome> {
    let width = t.len() as i64;
    let mut previous = vec![NONE; t.len()];
    let mut current = vec![NONE; t.len()];
    // The first column the last kept row matched at; the next row starts after it.
    let mut anchor: i64 = -1;
    let (mut row_start, mut row_end) = (0i64, 0i64);
    let mut matched: i64 = 0;
    let mut skipped: i64 = 0;

    for &unit in q {
        let unit_is_separator = is_separator(unit);
        let lower = anchor + 1;
        // Matched separators count against letters still owed, so the bound can pass the end.
        let upper = width.min(width - (letters as i64 - 1 - matched));
        let mut first: i64 = -1;
        let mut gap_best = NONE;
        for column in lower..upper.max(lower) {
            let c = column as usize;
            if anchor >= 0 && column - 2 >= anchor {
                gap_best = gap_best.max(previous[c - 2]);
            }
            let candidate = t[c];
            let same = candidate == unit;
            let both_separators = !same && unit_is_separator && is_separator(candidate);
            if !same && !both_separators {
                current[c] = NONE;
                continue;
            }
            let points = if both_separators {
                1
            } else if anchor < 0 && column == 0 {
                4
            } else {
                word_points(t, c, humps)
            };
            if anchor < 0 {
                current[c] = points;
            } else {
                let mut best = NONE;
                let adjacent = previous[c - 1];
                if adjacent != NONE {
                    best = adjacent + points;
                }
                if gap_best != NONE {
                    best = best.max(gap_best + points - 1);
                }
                current[c] = best;
            }
            if first < 0 {
                first = column;
            }
        }
        if first >= 0 {
            anchor = first;
            matched += 1;
            row_start = lower;
            row_end = upper;
            std::mem::swap(&mut previous, &mut current);
        } else if unit_is_separator {
            skipped += 1;
        } else {
            return None;
        }
    }
    if anchor < 0 {
        return None;
    }
    let best = previous[row_start as usize..row_end as usize].iter().copied().max()?;
    (best != NONE).then_some(Outcome::Scored { score: best, skipped })
}

fn word_points(t: &[u16], column: usize, humps: &[usize]) -> i64 {
    let starts = column > 0 && is_separator(t[column - 1]) && !is_separator(t[column]);
    if starts || humps.contains(&column) {
        3
    } else {
        2
    }
}

/// How loose a fuzzy hit may be and still show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchSensitivity {
    Low,
    #[default]
    Medium,
    High,
}

impl SearchSensitivity {
    /// `query_length` is in the units the outcome was scored against.
    pub fn accepts(self, outcome: Outcome, query_length: usize) -> bool {
        let Outcome::Scored { score, skipped } = outcome else { return true };
        let length = query_length as i64 - skipped;
        match self {
            Self::Low => true,
            Self::Medium => score as f64 >= 1.5 * (length - 2) as f64 + 4.0,
            Self::High => score > 2 * length,
        }
    }
}
