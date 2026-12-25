//! Past calculations, kept as written in English separators and shown in the user's own.

use super::{CalcResult, Payload};
use serde::{Deserialize, Deserializer, Serialize};

const CAP: usize = 200;

#[derive(Clone, PartialEq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub expression: String,
    pub result: String,
    pub copy_text: String,
    /// Unix seconds.
    pub created_at: f64,
}
impl<'de> Deserialize<'de> for Entry {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Raw {
            id: String,
            expression: String,
            result: String,
            copy_text: Option<String>,
            created_at: f64,
        }
        let r = Raw::deserialize(d)?;
        // Older histories and backups have only the text that was shown.
        let copy_text = r.copy_text.unwrap_or_else(|| r.result.replace(',', ""));
        Ok(Self { id: r.id, expression: r.expression, result: r.result, copy_text, created_at: r.created_at })
    }
}

#[derive(Default, Debug)]
pub struct History {
    /// Newest first.
    entries: Vec<Entry>,
    pub revision: u64,
}
impl History {
    pub fn from_json(text: &str) -> Self {
        Self { entries: serde_json::from_str(text).unwrap_or_default(), revision: 0 }
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.entries).unwrap_or_default()
    }
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
    /// Remembers an answer; asking the same again adds nothing. None for a card that is not an answer.
    pub fn record(&mut self, answer: &CalcResult, id: String, now: f64) -> Option<Entry> {
        let Payload::Value { display, copy } = &answer.payload else { return None };
        if let Some(e) = self.entries.first() {
            if (&e.expression, &e.result, &e.copy_text) == (&answer.expression, display, copy) {
                return Some(e.clone());
            }
        }
        let entry = Entry {
            id,
            expression: answer.expression.clone(),
            result: display.clone(),
            copy_text: copy.clone(),
            created_at: now,
        };
        self.entries.insert(0, entry.clone());
        self.entries.truncate(CAP);
        self.revision += 1;
        Some(entry)
    }
    pub fn remove(&mut self, id: &str) {
        self.entries.retain(|e| e.id != id);
        self.revision += 1;
    }
    pub fn clear(&mut self) {
        self.replace(vec![]);
    }
    pub fn replace(&mut self, mut entries: Vec<Entry>) {
        entries.sort_by(|a, b| b.created_at.total_cmp(&a.created_at));
        entries.truncate(CAP);
        self.entries = entries;
        self.revision += 1;
    }
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        let q = query.trim().to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&q);
        self.entries.iter().filter(|e| q.is_empty() || has(&e.expression) || has(&e.result) || has(&e.copy_text)).collect()
    }
}
