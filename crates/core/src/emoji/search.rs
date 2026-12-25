use super::{Category, Entry, Frequent};
use crate::launcher::fuzzy::{match_candidate, Candidate, FuzzyQuery, Tier};
use crate::text::fold;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

/// Just under half a tier, so a name that matches as well always wins.
const KEYWORD_PENALTY: i64 = 500;
/// How many of the most used add to their score.
const USED: usize = 100;
/// A whole first word of a name: above an exact keyword, below the exact name.
const LEADING_WORD: i64 = 95_000;
/// Words found apart rank below every literal phrase, those in the name first.
const NAME_WORDS: i64 = 60_000;
const MIXED_WORDS: i64 = 50_000;

/// An entry's text folded once, so a keystroke folds only the query.
struct Folded {
    name: Candidate,
    keywords: Candidate,
    each: Vec<Candidate>,
}

/// The catalog as loaded for one person's languages.
pub struct Index {
    pub entries: Vec<Entry>,
    folded: Vec<Folded>,
    by_glyph: HashMap<String, usize>,
    sections: Vec<(Category, Range<usize>)>,
    order: Vec<usize>,
    /// The last search: query, whose usage and its revision, limit.
    memo: RefCell<Option<((String, usize, u64, usize), Vec<usize>)>>,
}
impl Index {
    pub fn new(entries: Vec<Entry>) -> Self {
        let folded = entries
            .iter()
            .map(|e| Folded {
                name: Candidate::new(&e.name),
                keywords: Candidate::new(&e.keywords),
                each: e.keywords.split(',').filter(|k| !k.is_empty()).map(Candidate::new).collect(),
            })
            .collect();
        let (mut order, mut sections) = (vec![], vec![]);
        for category in Category::ALL {
            let start = order.len();
            order.extend((0..entries.len()).filter(|i| entries[*i].category == category));
            if order.len() > start {
                sections.push((category, start..order.len()));
            }
        }
        let by_glyph = entries.iter().enumerate().rev().map(|(i, e)| (e.glyph.clone(), i)).collect();
        Self { entries, folded, by_glyph, sections, order, memo: RefCell::default() }
    }
    pub fn position(&self, glyph: &str) -> Option<usize> {
        self.by_glyph.get(glyph).copied()
    }
    /// Each category that has entries, with their places in `entries`.
    pub fn sections(&self) -> impl Iterator<Item = (Category, &[usize])> {
        self.sections.iter().map(|(c, r)| (*c, &self.order[r.clone()]))
    }

    /// The best matches first. Nothing typed finds nothing.
    pub fn search(&self, query: &str, frequent: &Frequent, limit: usize) -> Vec<usize> {
        let folded = fold(query);
        let trimmed = folded.trim();
        let inside = trimmed.strip_prefix(':').and_then(|t| t.strip_suffix(':')).filter(|t| !t.is_empty());
        let words: Vec<&str> = inside.unwrap_or(trimmed).split_whitespace().collect();
        let text = words.join(" ");
        if text.is_empty() || limit == 0 {
            return vec![];
        }
        let key = (text, std::ptr::from_ref(frequent).addr(), frequent.revision, limit);
        if let Some((_, found)) = self.memo.borrow().as_ref().filter(|m| m.0 == key) {
            return found.clone();
        }
        let query = FuzzyQuery::new(&key.0);
        let terms = if words.len() > 1 { &words[..] } else { &[] };
        let used: HashMap<String, i64> = frequent.top(USED).into_iter().zip((1..=USED as i64).rev()).collect();
        let score = |i: usize| {
            let used = used.get(&self.entries[i].glyph).copied().unwrap_or(0);
            Some((score(&query, terms, &self.folded[i])? + used, i))
        };
        let mut scored: Vec<(i64, usize)> = (0..self.entries.len()).filter_map(score).collect();
        scored.sort_by_key(|(score, i)| (-score, *i));
        let found: Vec<usize> = scored.into_iter().take(limit).map(|s| s.1).collect();
        *self.memo.borrow_mut() = Some((key, found.clone()));
        found
    }
}

fn score(query: &FuzzyQuery, terms: &[&str], entry: &Folded) -> Option<i64> {
    let mut in_name = true;
    for term in terms.iter().filter(|t| !starts_a_word(t, &entry.name.text)) {
        if term.contains(',') || !starts_a_word(term, &entry.keywords.text) {
            return None;
        }
        in_name = false;
    }
    let name = match_candidate(query, &entry.name);
    let mut best = name.map(|m| m.score());
    if let Some(m) = name {
        if m.tier == Tier::Exact {
            return best;
        }
        let next = entry.name.text.chars().nth(m.query_length);
        if m.tier == Tier::Prefix && next.is_some_and(|c| !c.is_alphanumeric()) {
            best = Some(LEADING_WORD - m.candidate_length as i64);
        }
    }
    if !terms.is_empty() {
        let ordered = name.filter(|m| m.tier == Tier::Subsequence).map_or(0, |m| m.score());
        best = best.max(Some(if in_name { NAME_WORDS } else { MIXED_WORDS } + ordered));
    }
    if entry.each.is_empty() || match_candidate(query, &entry.keywords).is_none() {
        return best;
    }
    for m in entry.each.iter().filter_map(|k| match_candidate(query, k)) {
        best = best.max(Some(m.score().min(LEADING_WORD) - KEYWORD_PENALTY));
        if m.tier == Tier::Exact {
            break;
        }
    }
    best
}
fn starts_a_word(term: &str, text: &str) -> bool {
    let word = |c: char| c.is_alphanumeric();
    text.char_indices().any(|(i, _)| text[i..].starts_with(term) && !text[..i].chars().next_back().is_some_and(word))
}
