//! The tiered matcher for menus, windows, categories and settings search.

use crate::text::fold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Exact,
    Prefix,
    WordStart,
    Substring,
    Subsequence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub tier: Tier,
    /// Characters into the candidate the hit begins; 0 for both anchored tiers.
    pub offset: usize,
    pub query_length: usize,
    pub candidate_length: usize,
    /// The subsequence walk's raw bonus total, and 0 for every literal tier.
    pub spread: i64,
}

impl Match {
    /// One ordering for a caller ranking a single field, with no role to weigh.
    pub fn score(&self) -> i64 {
        let length = self.candidate_length as i64;
        match self.tier {
            Tier::Exact => 100_000,
            Tier::Prefix => 90_000 - length,
            Tier::WordStart => 80_000 - length,
            Tier::Substring => 70_000 - length,
            Tier::Subsequence => self.spread,
        }
    }
}

/// A query folded once, so ranking doesn't re-fold it for every candidate field.
#[derive(Debug, Clone)]
pub struct FuzzyQuery {
    text: String,
    characters: Vec<char>,
}

impl FuzzyQuery {
    pub fn new(raw: &str) -> Self {
        let text = fold(raw);
        let characters = text.chars().collect();
        Self { text, characters }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}

/// A candidate folded once, for an index that matches the same text against every query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub text: String,
    length: usize,
}

impl Candidate {
    pub fn new(raw: &str) -> Self {
        let text = fold(raw);
        let length = text.chars().count();
        Self { text, length }
    }
}

pub fn match_candidate(query: &FuzzyQuery, candidate: &Candidate) -> Option<Match> {
    let (q, c) = (query.text.as_str(), candidate.text.as_str());
    let hit = |tier, offset, spread| Match {
        tier,
        offset,
        query_length: query.characters.len(),
        candidate_length: candidate.length,
        spread,
    };
    if q.is_empty() || c == q {
        return Some(hit(Tier::Exact, 0, 0));
    }
    if c.starts_with(q) {
        return Some(hit(Tier::Prefix, 0, 0));
    }
    if let Some(index) = c.find(q) {
        let offset = c[..index].chars().count();
        let starts = c[..index].chars().next_back().is_none_or(|b| !b.is_alphanumeric());
        return Some(hit(if starts { Tier::WordStart } else { Tier::Substring }, offset, 0));
    }
    subsequence(&query.characters, c).map(|spread| hit(Tier::Subsequence, 0, spread))
}

pub fn match_str(query: &str, candidate: &str) -> Option<Match> {
    match_candidate(&FuzzyQuery::new(query), &Candidate::new(candidate))
}

pub fn score(query: &FuzzyQuery, candidate: &str) -> Option<i64> {
    match_candidate(query, &Candidate::new(candidate)).map(|m| m.score())
}

fn subsequence(q: &[char], c: &str) -> Option<i64> {
    let (mut qi, mut score, mut run, mut prev) = (0usize, 0i64, 0i64, -2i64);
    let mut previous: Option<char> = None;
    for (ci, ch) in c.chars().enumerate() {
        let ci = ci as i64;
        if qi < q.len() && ch == q[qi] {
            let mut bonus = 1;
            if ci == prev + 1 {
                run += 1;
                bonus += run * 3;
            } else {
                run = 0;
            }
            if ci == 0 {
                bonus += 12;
            } else if previous.is_some_and(|p| !p.is_alphanumeric()) {
                bonus += 8;
            }
            score += bonus;
            prev = ci;
            qi += 1;
            if qi == q.len() {
                break;
            }
        }
        previous = Some(ch);
    }
    (qi == q.len()).then_some(score)
}

/// What a contiguous run from index 0 would score, so `spread` normalizes to a fraction.
pub fn reference_spread(query_length: usize) -> i64 {
    if query_length == 0 {
        return 1;
    }
    let n = query_length as i64;
    13 + (n - 1) + 3 * n * (n - 1) / 2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// What provides the entry rather than what it is: a menu's path, a window's app.
    Owner,
    /// The name the entry is presented under.
    Name,
}

/// One string an entry can be found by; ranking reads `role` and nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SearchAlias {
    pub text: String,
    pub role: Role,
}

impl SearchAlias {
    pub fn name(text: &str) -> Self {
        Self { text: text.to_owned(), role: Role::Name }
    }
    pub fn owner(text: &str) -> Self {
        Self { text: text.to_owned(), role: Role::Owner }
    }
}

/// How well a query fits a menu item or a window: the strongest field's cell, ordered by shape.
pub struct SearchRelevance;

impl SearchRelevance {
    /// `shape` orders inside one cell and can never leave it.
    pub const SHAPE_SPAN: i64 = 99;

    pub fn cell(role: Role, tier: Tier) -> Option<i64> {
        Some(match (role, tier) {
            (Role::Name, Tier::Exact) => 6_500,
            (Role::Name, Tier::Prefix) => 3_000,
            (Role::Owner, Tier::Exact) => 2_500,
            (Role::Name, Tier::WordStart) => 2_400,
            (Role::Owner, Tier::Prefix) => 2_000,
            (Role::Name, Tier::Substring) => 1_800,
            (Role::Owner, Tier::WordStart) => 1_500,
            (Role::Owner, Tier::Substring) => 1_100,
            (Role::Name, Tier::Subsequence) => 1_000,
            // Every entry an owner provides shares its text, so a subsequence hit would flood.
            (Role::Owner, Tier::Subsequence) => return None,
        })
    }

    /// How much of the name the query covered, and how early.
    pub fn shape(m: &Match) -> i64 {
        if m.candidate_length == 0 {
            return 0;
        }
        let coverage = (m.query_length as f64 / m.candidate_length as f64).min(1.0);
        let positional = if m.tier == Tier::Subsequence {
            (m.spread as f64 / reference_spread(m.query_length) as f64).min(1.0)
        } else {
            1.0 / (1.0 + m.offset as f64 / 4.0)
        };
        (Self::SHAPE_SPAN as f64 * (0.6 * coverage + 0.4 * positional)).round() as i64
    }

    /// Base relevance from the strongest matching alias, or `None` when none matches.
    pub fn quality(query: &FuzzyQuery, fields: &[SearchAlias]) -> Option<i64> {
        if query.is_empty() {
            return Some(0);
        }
        fields
            .iter()
            .filter_map(|alias| {
                let m = match_candidate(query, &Candidate::new(&alias.text))?;
                Some(Self::cell(alias.role, m.tier)? + Self::shape(&m))
            })
            .max()
    }
}
