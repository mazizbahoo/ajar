//! A snippet being written. No file is made or changed before it is saved.

use super::{Snippet, Stored};

#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    /// As it was read, so a file changed meanwhile is noticed when saving.
    pub record: Option<Stored>,
    pub name: String,
    pub keyword: String,
    pub text: String,
    pub is_enabled: bool,
    pub shows_confirmation: bool,
    pub error: Option<String>,
    pub is_saving: bool,
}
impl Draft {
    pub fn new(record: Option<Stored>) -> Self {
        let s = record.as_ref().map_or_else(Snippet::default, |r| r.snippet.clone());
        Self {
            record,
            name: s.name,
            keyword: s.keyword.unwrap_or_default(),
            text: s.text,
            is_enabled: s.is_enabled,
            shows_confirmation: s.shows_confirmation,
            error: None,
            is_saving: false,
        }
    }
    pub fn can_save(&self) -> bool {
        !self.is_saving && !self.name.trim().is_empty()
    }
    pub fn snippet(&self) -> Snippet {
        Snippet {
            name: self.name.trim().into(),
            text: self.text.clone(),
            keyword: Some(self.keyword.trim()).filter(|k| !k.is_empty()).map(str::to_owned),
            is_enabled: self.is_enabled,
            shows_confirmation: self.shows_confirmation,
            is_pinned: self.record.as_ref().is_some_and(|r| r.snippet.is_pinned),
        }
    }
}
