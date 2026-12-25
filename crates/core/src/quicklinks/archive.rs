//! Quicklinks as a file someone can read and edit.

use super::Quicklink;
use crate::brand;
use crate::text::fold;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

const VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    quicklinks: Vec<Quicklink>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Merged {
    pub additions: Vec<Quicklink>,
    pub skipped: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveError {
    Unreadable,
    Empty,
}
impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::Unreadable => tr!("This file isn't a %@ quicklinks export.", brand::NAME),
            Self::Empty => tr!("This file contains no quicklinks."),
        })
    }
}

pub fn encode(all: &[Quicklink]) -> String {
    serde_json::to_string_pretty(&Document { version: VERSION, quicklinks: all.to_vec() }).unwrap_or_default()
}
/// A bare list does as well, so one written by hand still imports.
pub fn decode(text: &str) -> Result<Vec<Quicklink>, ArchiveError> {
    let all = serde_json::from_str::<Document>(text)
        .map(|d| d.quicklinks)
        .or_else(|_| serde_json::from_str::<Vec<Quicklink>>(text))
        .map_err(|_| ArchiveError::Unreadable)?;
    if all.is_empty() {
        return Err(ArchiveError::Empty);
    }
    Ok(all)
}
/// The same name or the same link means it is here already. What is new gets an identity of its own.
pub fn merge(incoming: &[Quicklink], existing: &[Quicklink], now: f64) -> Merged {
    let mut names: HashSet<String> = existing.iter().map(|q| fold(q.name.trim())).collect();
    let mut links: HashSet<String> = existing.iter().map(|q| q.link.trim().to_owned()).collect();
    let mut additions = vec![];
    for q in incoming {
        let (name, link) = (q.name.trim(), q.link.trim());
        if name.is_empty() || link.is_empty() || !names.insert(fold(name)) || !links.insert(link.into()) {
            continue;
        }
        let created_at = q.created_at.or(Some(now));
        additions.push(Quicklink { id: Uuid::new_v4(), name: name.into(), link: link.into(), created_at, ..q.clone() });
    }
    let skipped = incoming.len() - additions.len();
    Merged { additions, skipped }
}

/// Unix seconds, written as people write them: `2026-06-03T14:32:00Z`.
pub mod moment {
    use jiff::Timestamp;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn parse(text: &str) -> Option<f64> {
        text.parse::<Timestamp>().ok().map(|t| t.as_duration().as_secs_f64())
    }
    pub fn serialize<S: Serializer>(at: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
        match at.and_then(|at| Timestamp::from_second(at.floor() as i64).ok()) {
            Some(t) => s.serialize_str(&t.to_string()),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Option<f64>, D::Error> {
        let Some(text) = Option::<String>::deserialize(d)? else { return Ok(None) };
        parse(&text).map(Some).ok_or_else(|| serde::de::Error::custom("not a date"))
    }
}
