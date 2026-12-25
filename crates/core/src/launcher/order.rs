//! The launcher's two orderings, kept pure so a suite ranks the shipped code.

use super::fuzzy::{match_candidate, Candidate as FuzzyCandidate, FuzzyQuery, Tier};
use super::matching::{match_text, Outcome, SearchSensitivity, SearchText};
use super::naming::SearchProfile;
use super::ranking::LauncherUsage;
use crate::text::{fold, natural_compare};
use std::cmp::Ordering;

/// Folded once per pass, in both forms the fields compare against.
#[derive(Debug, Clone)]
pub struct OrderQuery {
    /// Titles, subtitles, keywords and search terms compare against the Latin reading.
    pub latin: SearchText,
    /// Alternate titles and aliases compare against the text as typed.
    pub typed: SearchText,
    pub term: String,
}

impl OrderQuery {
    pub fn new(raw: &str) -> Self {
        let trimmed = raw.trim();
        let typed = SearchText::new(trimmed, false);
        let term = typed.string();
        Self { latin: SearchText::new(trimmed, true), typed, term }
    }

    pub fn is_empty(&self) -> bool {
        self.typed.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct CategoryQuery {
    pub name: String,
    query: FuzzyQuery,
}

impl CategoryQuery {
    const PREFIX_LENGTH: usize = 3;

    pub fn new(raw: &str) -> Self {
        let name = fold(&raw.split_whitespace().collect::<Vec<_>>().join(" "));
        let query = FuzzyQuery::new(&name);
        Self { name, query }
    }

    pub fn matches(&self, candidate: &FuzzyCandidate) -> bool {
        if self.query.is_empty() {
            return false;
        }
        match match_candidate(&self.query, candidate) {
            Some(m) => match m.tier {
                Tier::Exact => true,
                Tier::Prefix | Tier::WordStart => m.query_length >= Self::PREFIX_LENGTH,
                Tier::Substring | Tier::Subsequence => false,
            },
            None => false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Signals {
    pub alias: Option<SearchText>,
    pub usage: LauncherUsage,
    /// Which kind wins a full tie; higher first.
    pub priority: i32,
    pub title: String,
    /// Queries this entry wins until the user opens a rival more.
    pub boosted_terms: &'static [&'static str],
}

/// Indices into `items`, best first.
pub fn ranked<T>(
    items: &[T],
    query: &OrderQuery,
    sensitivity: SearchSensitivity,
    limit: usize,
    profile: impl Fn(&T) -> &SearchProfile,
    signals: impl Fn(&T) -> Signals,
) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let mut scored: Vec<Ranked> = items
        .iter()
        .enumerate()
        .filter_map(|(position, item)| {
            let signals = signals(item);
            let facts = Facts::new(profile(item), &signals, query, sensitivity)?;
            Some(Ranked { facts: Some(facts), signals, position })
        })
        .collect();
    let length = query.latin.units.len();
    scored.sort_by(|a, b| compare(a, b, length).then(a.position.cmp(&b.position)));
    scored.into_iter().take(limit).map(|c| c.position).collect()
}

/// The empty list: most frecent first, then aliased entries, then by kind and name.
pub fn by_usage<T>(items: &[T], signals: impl Fn(&T) -> Signals) -> Vec<usize> {
    let mut all: Vec<Ranked> = items
        .iter()
        .enumerate()
        .map(|(position, item)| Ranked { facts: None, signals: signals(item), position })
        .collect();
    all.sort_by(|a, b| tiebreak(a, b).then(a.position.cmp(&b.position)));
    all.into_iter().map(|c| c.position).collect()
}

struct Ranked {
    facts: Option<Facts>,
    signals: Signals,
    position: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AliasHit {
    None,
    Prefix,
    Exact,
}

/// How a past search term relates to the query; the length is the stored term's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TermHit {
    None,
    Exact,
    Prefix,
    Overbounds(usize),
}

/// How many characters a query may run past a stored term and still be read as it.
const OVERBOUNDS_REACH: usize = 3;
const OVERBOUNDS_FLOOR: usize = 3;

impl TermHit {
    fn strength(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Overbounds(_) => 1,
            Self::Prefix => 2,
            Self::Exact => 3,
        }
    }

    /// A stored term this long or longer is specific enough to reorder a longer query.
    fn is_long_overbounds(self) -> bool {
        matches!(self, Self::Overbounds(length) if length >= OVERBOUNDS_FLOOR)
    }
}

struct Facts {
    alias: AliasHit,
    is_boosted: bool,
    title_exact: bool,
    /// The best of the title and alternate titles; an exact hit is the maximum.
    title: i64,
    title_prefix: bool,
    subtitle_exact: bool,
    subtitle: i64,
    term: TermHit,
}

fn value(outcome: Option<Outcome>) -> i64 {
    outcome.map_or(i64::MIN, Outcome::value)
}

impl Facts {
    /// `None` when the entry does not match at all.
    fn new(
        profile: &SearchProfile,
        signals: &Signals,
        query: &OrderQuery,
        sensitivity: SearchSensitivity,
    ) -> Option<Self> {
        let latin_length = query.latin.units.len();
        let typed_length = query.typed.units.len();
        let alias = signals.alias.as_ref().map_or(AliasHit::None, |a| alias_hit(a, &query.typed));
        let title_match = match_text(&query.latin, &profile.title);
        let extra = signals.alias.as_ref().filter(|_| alias == AliasHit::None);
        let alternates: Vec<Option<Outcome>> = profile
            .alternate_titles
            .iter()
            .chain(extra)
            .map(|t| match_text(&query.typed, t))
            .collect();
        let subtitle_match = profile.subtitle.as_ref().and_then(|s| match_text(&query.latin, s));
        let passes = |outcome: Option<Outcome>, length: usize| {
            outcome.is_some_and(|o| sensitivity.accepts(o, length))
        };
        let matching = alias != AliasHit::None
            || passes(title_match, latin_length)
            || alternates.iter().any(|o| passes(*o, typed_length))
            || passes(subtitle_match, latin_length)
            || profile.keywords.iter().any(|k| passes(match_text(&query.latin, k), latin_length));
        if !matching {
            return None;
        }
        Some(Self {
            alias,
            is_boosted: signals.boosted_terms.contains(&query.term.as_str()),
            title_exact: title_match == Some(Outcome::Exact)
                || alternates.contains(&Some(Outcome::Exact)),
            title: alternates.iter().fold(value(title_match), |best, o| best.max(value(*o))),
            title_prefix: profile.title.units.starts_with(&query.latin.units)
                || profile
                    .alternate_titles
                    .iter()
                    .chain(extra)
                    .any(|t| t.units.starts_with(&query.typed.units)),
            subtitle_exact: subtitle_match == Some(Outcome::Exact),
            subtitle: value(subtitle_match),
            term: term_hit(&signals.usage.search_terms, &query.latin.units),
        })
    }
}

/// A prefix hit must leave some of the alias still untyped.
fn alias_hit(alias: &SearchText, query: &SearchText) -> AliasHit {
    let (a, q) = (&alias.units, &query.units);
    if a.len() > q.len() {
        if a.starts_with(q) {
            AliasHit::Prefix
        } else {
            AliasHit::None
        }
    } else if a == q {
        AliasHit::Exact
    } else {
        AliasHit::None
    }
}

/// Newest term first: an exact one wins outright, then the newest prefix.
fn term_hit(terms: &[String], query: &[u16]) -> TermHit {
    let mut best = TermHit::None;
    for term in terms.iter().rev() {
        let stored: Vec<u16> = term.encode_utf16().collect();
        if stored.is_empty() {
            continue;
        }
        match stored.len().cmp(&query.len()) {
            Ordering::Greater => {
                if stored.starts_with(query) {
                    best = TermHit::Prefix;
                }
            }
            Ordering::Equal => {
                if stored == query {
                    return TermHit::Exact;
                }
            }
            Ordering::Less => {
                if query.starts_with(&stored) && query.len() - stored.len() <= OVERBOUNDS_REACH {
                    match best {
                        TermHit::None => best = TermHit::Overbounds(stored.len()),
                        TermHit::Overbounds(length) if stored.len() > length => {
                            best = TermHit::Overbounds(stored.len());
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    best
}

fn prefer(left: bool, right: bool) -> Ordering {
    right.cmp(&left)
}

fn descending<T: PartialOrd>(left: T, right: T) -> Ordering {
    right.partial_cmp(&left).unwrap_or(Ordering::Equal)
}

/// `Less` puts `a` first; the first rule that separates the two decides.
fn compare(a: &Ranked, b: &Ranked, length: usize) -> Ordering {
    let (Some(x), Some(y)) = (&a.facts, &b.facts) else { return tiebreak(a, b) };
    if x.alias != y.alias && (x.alias == AliasHit::Exact || y.alias == AliasHit::Exact) {
        return prefer(x.alias == AliasHit::Exact, y.alias == AliasHit::Exact);
    }
    if x.is_boosted != y.is_boosted {
        let (boosted, other) = if x.is_boosted { (a, b) } else { (b, a) };
        let used = other.signals.usage.frecency;
        if !(used > 1.0 && used > boosted.signals.usage.frecency) {
            return prefer(x.is_boosted, y.is_boosted);
        }
    }
    if length > 3 && (x.title_exact || y.title_exact) {
        if !(x.title_exact && y.title_exact) {
            return prefer(x.title_exact, y.title_exact);
        }
        return term_strength(x.term, y.term)
            .then_with(|| frecency(a, b))
            .then_with(|| tiebreak(a, b));
    }
    let (xe, ye) = (x.term == TermHit::Exact, y.term == TermHit::Exact);
    if xe || ye {
        if !(xe && ye) {
            return prefer(xe, ye);
        }
        return frecency(a, b).then_with(|| tiebreak(a, b));
    }
    if x.subtitle_exact || y.subtitle_exact {
        if !(x.subtitle_exact && y.subtitle_exact) {
            return prefer(x.subtitle_exact, y.subtitle_exact);
        }
        return frecency(a, b)
            .then_with(|| descending(x.title, y.title))
            .then_with(|| tiebreak(a, b));
    }
    let (xa, ya) = (x.alias == AliasHit::Prefix, y.alias == AliasHit::Prefix);
    if xa != ya {
        return prefer(xa, ya);
    }
    let (xp, yp) = (x.term == TermHit::Prefix, y.term == TermHit::Prefix);
    if xp != yp {
        return prefer(xp, yp);
    }
    if x.term != TermHit::None && y.term != TermHit::None {
        if xp && yp {
            let order = frecency(a, b);
            if order != Ordering::Equal {
                return order;
            }
        }
        if let (TermHit::Overbounds(left), TermHit::Overbounds(right)) = (x.term, y.term) {
            if left != right && (left >= OVERBOUNDS_FLOOR || right >= OVERBOUNDS_FLOOR) {
                return descending(left, right);
            }
        }
        if x.term.is_long_overbounds() != y.term.is_long_overbounds() {
            return prefer(x.term.is_long_overbounds(), y.term.is_long_overbounds());
        }
    }
    if x.term.is_long_overbounds() && y.term == TermHit::None {
        return Ordering::Less;
    }
    if y.term.is_long_overbounds() && x.term == TermHit::None {
        return Ordering::Greater;
    }
    descending(x.title.max(x.subtitle), y.title.max(y.subtitle))
        .then_with(|| frecency(a, b))
        .then_with(|| descending(x.title, y.title))
        .then_with(|| prefer(x.title_prefix, y.title_prefix))
        .then_with(|| descending(a.signals.priority, b.signals.priority))
        .then_with(|| natural_compare(&a.signals.title, &b.signals.title))
}

/// What decides two entries the query cannot tell apart.
fn tiebreak(a: &Ranked, b: &Ranked) -> Ordering {
    frecency(a, b)
        .then_with(|| prefer(a.signals.alias.is_some(), b.signals.alias.is_some()))
        .then_with(|| descending(a.signals.priority, b.signals.priority))
        .then_with(|| natural_compare(&a.signals.title, &b.signals.title))
}

fn term_strength(x: TermHit, y: TermHit) -> Ordering {
    if x.strength() != y.strength() {
        return descending(x.strength(), y.strength());
    }
    match (x, y) {
        (TermHit::Overbounds(left), TermHit::Overbounds(right)) => descending(left, right),
        _ => Ordering::Equal,
    }
}

fn frecency(a: &Ranked, b: &Ranked) -> Ordering {
    descending(a.signals.usage.frecency, b.signals.usage.frecency)
}
