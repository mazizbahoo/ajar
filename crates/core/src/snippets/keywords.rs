//! Keywords typed in other apps. Only the last few characters are kept, in memory, and only until a pause.

use super::Stored;
use unicode_segmentation::UnicodeSegmentation;

pub const TIMEOUT: f64 = 15.0;
pub const MAXIMUM_LENGTH: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyword {
    pub id: String,
    pub value: String,
    /// How many characters have to go before the snippet takes their place.
    pub length: usize,
}
impl Keyword {
    pub fn new(id: &str, value: &str) -> Self {
        let value = value.trim();
        Self { id: id.into(), value: value.to_lowercase(), length: value.graphemes(true).count() }
    }
    pub fn all(snippets: &[Stored]) -> Vec<Self> {
        let enabled = snippets.iter().filter(|s| s.snippet.is_enabled);
        enabled.filter_map(|s| Some(Self::new(s.id(), s.snippet.keyword.as_ref()?))).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    Text(String),
    Backspace,
    /// The caret may stand anywhere now.
    Reset,
    Ignored,
}
/// What the keyboard told about one key.
#[derive(Debug, Clone, Default)]
pub struct Key {
    pub text: Option<String>,
    /// Sent by us or by another program.
    pub is_synthetic: bool,
    /// The focus is in a password field.
    pub is_secret: bool,
    pub is_modifier: bool,
    pub is_down: bool,
    /// Ctrl or Win is held, and not as part of AltGr.
    pub has_command: bool,
    pub moves_caret: bool,
    pub is_backspace: bool,
}
impl Key {
    pub fn input(self) -> Input {
        if self.is_synthetic {
            return Input::Ignored;
        }
        if self.is_secret || self.has_command || self.moves_caret {
            return Input::Reset;
        }
        if self.is_modifier || !self.is_down {
            return Input::Ignored;
        }
        if self.is_backspace {
            return Input::Backspace;
        }
        self.text.map_or(Input::Reset, Input::Text)
    }
}

#[derive(Default)]
pub struct Matcher {
    keywords: Vec<Keyword>,
    buffer: String,
    last: Option<f64>,
}
impl Matcher {
    pub fn new(keywords: Vec<Keyword>) -> Self {
        let mut made = Self::default();
        made.update(keywords);
        made
    }
    /// The longest come first, then by file.
    pub fn update(&mut self, mut keywords: Vec<Keyword>) {
        keywords.retain(|k| !k.value.is_empty() && k.length <= MAXIMUM_LENGTH);
        keywords.sort_by_cached_key(|k| (std::cmp::Reverse(k.value.graphemes(true).count()), k.id.clone()));
        self.keywords = keywords;
        self.reset();
    }
    pub fn keywords(&self) -> &[Keyword] {
        &self.keywords
    }
    pub fn buffer(&self) -> &str {
        &self.buffer
    }
    pub fn reset(&mut self) {
        self.buffer.clear();
        self.last = None;
    }
    pub fn process(&mut self, input: Input, now: f64) -> Option<Keyword> {
        if input == Input::Ignored {
            return None;
        }
        if self.last.is_some_and(|last| now - last > TIMEOUT) {
            self.reset();
        }
        self.last = Some(now);
        match input {
            Input::Text(text) => self.buffer += &text,
            Input::Backspace => {
                let last = self.buffer.graphemes(true).next_back().map_or(0, str::len);
                self.buffer.truncate(self.buffer.len() - last);
                return None;
            }
            _ => {
                self.reset();
                return None;
            }
        }
        let extra = self.buffer.graphemes(true).count().saturating_sub(MAXIMUM_LENGTH);
        let cut = self.buffer.grapheme_indices(true).nth(extra).map_or(0, |(i, _)| i);
        self.buffer.drain(..cut);
        let typed = self.buffer.to_lowercase();
        let found = self.keywords.iter().find(|k| typed.ends_with(&k.value))?.clone();
        self.reset();
        Some(found)
    }
}

/// Whether the text in front of the caret really is the keyword that was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Matched,
    /// There is less text than the keyword: the app has not caught up with the keyboard yet.
    Pending,
    /// There is other text, so nothing may be deleted.
    Rejected,
}
pub fn standing(before_caret: &str, keyword: &str) -> Standing {
    let (text, keyword) = (before_caret.to_lowercase(), keyword.to_lowercase());
    if text.ends_with(&keyword) {
        Standing::Matched
    } else if text.graphemes(true).count() < keyword.graphemes(true).count() {
        Standing::Pending
    } else {
        Standing::Rejected
    }
}
