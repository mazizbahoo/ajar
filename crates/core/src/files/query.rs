//! What was typed, and how well a name answers it.

use super::{contains, drive_length, percent_decode, without_drive_slash, FileResult};
use crate::text::fold;

pub const RESULT_LIMIT: usize = 200;
/// A blank screen is a shortlist, not a browser.
pub const RECENT_LIMIT: usize = 20;
pub const LAUNCHER_LIMIT: usize = 5;
/// Below this a query matches too many names to be of use.
pub const LAUNCHER_MINIMUM: usize = 3;
pub const PRIOR_WEIGHT: i32 = 1_500;
pub const NON_ASCII: u64 = 1 << 40;

#[derive(Debug, Clone)]
pub struct Prepared {
    pub terms: Vec<Vec<u8>>,
    pub whole: Vec<u8>,
    pub mask: u64,
    term_masks: Vec<u64>,
    pub location: Option<String>,
}
impl Prepared {
    /// Each term owns one bit of a `u8`, so folders can stand in for at most eight.
    pub fn reaches_folders(&self) -> bool {
        (2..=8).contains(&self.terms.len())
    }
    pub fn every_term(&self) -> u8 {
        ((1u32 << self.terms.len()) - 1) as u8
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TermHits {
    pub held: u8,
    pub starting_words: u8,
}

pub fn answers_launcher(query: &str) -> bool {
    let query = query.trim();
    query.chars().count() >= LAUNCHER_MINIMUM || (location(query).is_some() && terms(query).is_empty())
}
pub fn launcher_results(query: &str, favorites: &[FileResult], indexed: &[FileResult]) -> Vec<FileResult> {
    let Some(p) = prepare(query) else { return vec![] };
    if p.terms.is_empty() {
        return indexed.iter().take(LAUNCHER_LIMIT).cloned().collect();
    }
    let mut out: Vec<FileResult> = favorites
        .iter()
        .filter(|f| {
            let name = fold(&f.name);
            p.terms.iter().all(|t| find(t, name.as_bytes()).is_some())
        })
        .cloned()
        .collect();
    if answers_launcher(query) {
        let more: Vec<_> = indexed.iter().filter(|r| !out.iter().any(|f| f.path == r.path)).cloned().collect();
        out.extend(more);
    }
    out.truncate(LAUNCHER_LIMIT);
    out
}

/// No name holds a slash, so a typed path looks for its parts through folders instead.
pub fn terms(query: &str) -> Vec<&str> {
    if query == "~" {
        return vec![];
    }
    let relative = query.strip_prefix("~/").or_else(|| query.strip_prefix("~\\")).unwrap_or(&query[drive_length(query)..]);
    relative.split(|c: char| c.is_whitespace() || c == '/' || c == '\\').filter(|t| !t.is_empty()).collect()
}
pub fn prepare(query: &str) -> Option<Prepared> {
    let query = query.trim();
    let location = location(query);
    let terms: Vec<Vec<u8>> = terms(query).into_iter().map(|t| fold(t).into_bytes()).collect();
    if terms.is_empty() && location.is_none() {
        return None;
    }
    let term_masks: Vec<u64> = terms.iter().map(|t| mask(t)).collect();
    // From the terms, not `whole`: its spaces are nothing a name has to contain.
    let mask = term_masks.iter().fold(0, |a, m| a | m);
    Some(Prepared { whole: terms.join(&b' '), mask, term_masks, location, terms })
}
/// A path on this computer. A server's is left alone, so typing never reaches for the network.
fn location(query: &str) -> Option<String> {
    let drive = drive_length(query);
    if drive > 0 && matches!(query.as_bytes().get(drive), None | Some(b'/' | b'\\')) {
        let path = query.replace('\\', "/");
        return Some(if path.len() == drive { path + "/" } else { path });
    }
    if (query.starts_with('/') && !query.starts_with("//")) || query == "~" || query.starts_with("~/") {
        return Some(query.into());
    }
    if query.starts_with("~\\") {
        return Some(query.replace('\\', "/"));
    }
    let rest = query.get(..5).filter(|s| s.eq_ignore_ascii_case("file:")).map(|_| &query[5..])?;
    if rest.contains(['?', '#']) {
        return None;
    }
    let path = match rest.strip_prefix("//") {
        Some(address) => {
            let slash = address.find('/')?;
            let host = &address[..slash];
            if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
                return None;
            }
            &address[slash..]
        }
        None => rest,
    };
    if !path.starts_with('/') || path.starts_with("//") || path.to_ascii_lowercase().contains("%2f") {
        return None;
    }
    percent_decode(path).map(|p| without_drive_slash(&p))
}

/// Covers the folded spelling too, so `resume` still passes for `Résumé`.
pub fn name_mask(name: &[u8]) -> u64 {
    let raw = mask(name);
    if raw & NON_ASCII == 0 {
        return raw;
    }
    raw | mask(fold(&String::from_utf8_lossy(name)).as_bytes())
}
fn mask(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |m, b| m | bit(*b))
}
#[inline(always)]
fn bit(b: u8) -> u64 {
    match b {
        b'a'..=b'z' => 1 << (b - b'a'),
        b'A'..=b'Z' => 1 << (b - b'A'),
        b'0'..=b'9' => 1 << (26 + b - b'0'),
        b'.' => 1 << 36,
        b'_' => 1 << 37,
        b'-' => 1 << 38,
        b' ' => 1 << 39,
        0x80.. => NON_ASCII,
        _ => 0,
    }
}

fn folded<T>(name: &[u8], mask: u64, f: impl FnOnce(&[u8]) -> T) -> T {
    if mask & NON_ASCII == 0 {
        f(name)
    } else {
        f(fold(&String::from_utf8_lossy(name)).as_bytes())
    }
}
/// None unless every term is in the name.
pub fn score(q: &Prepared, name: &[u8], mask: u64, prior: i8) -> Option<i32> {
    folded(name, mask, |name| {
        let mut first = 0;
        for (i, term) in q.terms.iter().enumerate() {
            let at = find(term, name)?;
            if i == 0 {
                first = at;
            }
        }
        let whole = if q.terms.len() == 1 { Some(first) } else { find(&q.whole, name) };
        let mut score = prior as i32 * PRIOR_WEIGHT - 4 * name.len() as i32 + lead_score(&q.terms[0], first, name);
        if whole == Some(0) && name.len() == q.whole.len() {
            score += 4_000;
        } else if q.terms.len() > 1 && whole.is_some() {
            score += 1_500;
        }
        Some(score)
    })
}
/// For a name that has only the `held` terms, its folders having the rest.
pub fn score_holding(q: &Prepared, name: &[u8], mask: u64, held: u8, prior: i8) -> Option<i32> {
    folded(name, mask, |name| {
        let lead = &q.terms[held.trailing_zeros() as usize];
        let first = find(lead, name)?;
        let mut score = prior as i32 * PRIOR_WEIGHT - 4 * name.len() as i32 + lead_score(lead, first, name);
        if first == 0 && name.len() == lead.len() {
            score += 4_000;
        }
        Some(score)
    })
}
pub fn hits(q: &Prepared, name: &[u8], mask: u64) -> TermHits {
    let candidates: Vec<usize> = (0..q.terms.len()).filter(|i| mask & q.term_masks[*i] == q.term_masks[*i]).collect();
    if candidates.is_empty() {
        return TermHits::default();
    }
    folded(name, mask, |name| {
        let mut out = TermHits::default();
        for i in candidates {
            let term = &q.terms[i];
            if let Some(first) = find(term, name) {
                out.held |= 1 << i;
                if starts_word(term, name, first) {
                    out.starting_words |= 1 << i;
                }
            }
        }
        out
    })
}
/// What the folders between a root and `path` hold.
pub fn folder_terms(path: &str, roots: &[String], q: &Prepared) -> u8 {
    let Some(root) = roots.iter().find(|r| contains(r, path)) else {
        return 0;
    };
    let mut parts: Vec<&str> = path[root.len()..].split('/').filter(|p| !p.is_empty()).collect();
    parts.pop();
    parts.iter().fold(0, |a, p| a | hits(q, p.as_bytes(), name_mask(p.as_bytes())).starting_words)
}

fn lead_score(lead: &[u8], first: usize, name: &[u8]) -> i32 {
    let mut score = if first == 0 {
        2_000
    } else if is_boundary(name, first) {
        1_000
    } else {
        0
    };
    // `report` should find `report.pdf` ahead of `reporting.pdf`.
    let end = first + lead.len();
    if end == name.len() || !is_alphanumeric(name[end]) {
        score += 500;
    }
    score
}
fn starts_word(term: &[u8], name: &[u8], first: usize) -> bool {
    let mut at = first;
    while at > 0 && !is_boundary(name, at) {
        match find(term, &name[at + 1..]) {
            Some(next) => at += 1 + next,
            None => return false,
        }
    }
    true
}
/// The first place `needle` (already lower case) is in `haystack`, whatever its case.
pub fn find(needle: &[u8], haystack: &[u8]) -> Option<usize> {
    let Some((head, tail)) = needle.split_first() else { return Some(0) };
    if needle.len() > haystack.len() {
        return None;
    }
    (0..=haystack.len() - needle.len()).find(|&at| {
        haystack[at].to_ascii_lowercase() == *head
            && haystack[at + 1..at + needle.len()].iter().zip(tail).all(|(h, n)| h.to_ascii_lowercase() == *n)
    })
}
fn is_alphanumeric(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b >= 0x80
}
fn is_boundary(name: &[u8], i: usize) -> bool {
    let before = name[i - 1];
    !is_alphanumeric(before) || (before.is_ascii_lowercase() && name[i].is_ascii_uppercase())
}
