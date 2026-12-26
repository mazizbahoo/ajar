//! settings.json: the preferences as a file a person can read, edit and carry between computers.
//!
//! What it may hold is listed here once. A consent, content, and what only this computer knows never get a key.

mod keys;
mod launcher;
mod stores;
mod windows;

pub use keys::{FileKey, Rule};
pub use launcher::Record;
pub use stores::{Clash, Held, Stores};
pub use windows::*;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Something in the file that could not be used, said the way it is shown.
#[derive(Debug, Clone, PartialEq)]
pub enum Issue {
    InvalidJson(String),
    /// What had to be an object; none is the file itself.
    NotAnObject(Option<String>),
    UnknownSetting(String),
    InvalidValue(FileKey),
    InvalidEntry(FileKey, String),
    Unreadable,
    Unwritable,
}
impl Issue {
    pub fn message(&self) -> String {
        match self {
            Self::InvalidJson(detail) => tr!("not valid JSON — %@", detail),
            Self::NotAnObject(None) => tr!("the file must hold one JSON object"),
            Self::NotAnObject(Some(path)) => tr!("“%@” must be an object", path),
            Self::UnknownSetting(path) => tr!("unknown setting “%@”", path),
            Self::InvalidValue(key) => tr!("“%@” has a value %@ can't use", key.path(), crate::brand::NAME),
            Self::InvalidEntry(key, detail) => format!("“{}”: {detail}", key.path()),
            Self::Unreadable => tr!("couldn't be read"),
            Self::Unwritable => tr!("couldn't be saved"),
        }
    }
    /// The first, and how many more there are.
    pub fn summary(all: &[Issue]) -> Option<String> {
        let first = all.first()?.message();
        Some(match all.len() {
            1 => format!("settings.json: {first}"),
            n => tr!("settings.json: %@ (+%@ more)", first, (n - 1).to_string()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parsed {
    pub values: BTreeMap<FileKey, Value>,
    pub issues: Vec<Issue>,
}

/// Each value in its section, in the order of `FileKey`. One without a value is left out.
pub fn render(values: &BTreeMap<FileKey, Value>) -> String {
    let mut sections = Map::new();
    for (key, value) in values {
        let section = sections.entry(key.section()).or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(members) = section {
            members.insert(key.name().into(), plain(value));
        }
    }
    // Two spaces, one thing on a line, and only what JSON insists on is escaped.
    serde_json::to_string_pretty(&sections).unwrap_or_default() + "\n"
}
/// Whole numbers without a trailing `.0`.
pub fn plain(value: &Value) -> Value {
    match value {
        Value::Number(n) => match n.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e15) {
            Some(whole) => (whole as i64).into(),
            None => value.clone(),
        },
        Value::Array(all) => all.iter().map(plain).collect(),
        Value::Object(all) => Value::Object(all.iter().map(|(k, v)| (k.clone(), plain(v))).collect()),
        _ => value.clone(),
    }
}

/// Fails only when nothing in the file can be trusted; one bad key is an issue instead.
pub fn parse(text: &[u8]) -> Result<Parsed, Issue> {
    // Some editors of Windows put a mark in front.
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let all: Value = serde_json::from_slice(text).map_err(|e| Issue::InvalidJson(e.to_string()))?;
    let Value::Object(sections) = all else { return Err(Issue::NotAnObject(None)) };
    let mut parsed = Parsed::default();
    for (section, members) in sections {
        if !FileKey::ALL.iter().any(|k| k.section() == section) {
            parsed.issues.push(Issue::UnknownSetting(section));
            continue;
        }
        let Value::Object(members) = members else {
            parsed.issues.push(Issue::NotAnObject(Some(section)));
            continue;
        };
        for (name, value) in members {
            let path = format!("{section}.{name}");
            match FileKey::from_path(&path) {
                Some(key) => drop(parsed.values.insert(key, value)),
                None => parsed.issues.push(Issue::UnknownSetting(path)),
            }
        }
    }
    Ok(parsed)
}

/// An id the file left out, made from what it did say, so that every reading agrees on it.
pub fn derived_id(text: &str) -> Uuid {
    let hash = Sha256::digest(text.as_bytes());
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&hash[..16]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid()
}

/// A whole number: `1.5` is not what the file meant.
fn int(value: &Value) -> Option<i64> {
    value.as_f64().filter(|f| f.fract() == 0.0 && f.abs() < 9e15).map(|f| f as i64)
}
fn text_or_null(text: Option<&str>) -> Value {
    text.map_or(Value::Null, Value::from)
}
