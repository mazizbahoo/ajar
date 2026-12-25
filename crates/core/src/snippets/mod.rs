//! Text someone keeps to use again, one Markdown file each.

pub mod arguments;
pub mod editor;
pub mod keywords;
pub mod markdown;
pub mod repository;
pub mod template;

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Snippet {
    pub name: String,
    pub text: String,
    pub keyword: Option<String>,
    pub is_enabled: bool,
    pub shows_confirmation: bool,
    pub is_pinned: bool,
}
impl Default for Snippet {
    fn default() -> Self {
        Self {
            name: String::new(),
            text: String::new(),
            keyword: None,
            is_enabled: true,
            shows_confirmation: false,
            is_pinned: false,
        }
    }
}
impl Snippet {
    pub fn new(name: &str, text: &str) -> Self {
        Self { name: name.into(), text: text.into(), ..Self::default() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultAction {
    Paste,
    Copy,
}
impl DefaultAction {
    pub fn from_raw(raw: &str) -> Self {
        if raw == "copy" {
            Self::Copy
        } else {
            Self::Paste
        }
    }
    pub fn alternate(self) -> Self {
        if self == Self::Paste {
            Self::Copy
        } else {
            Self::Paste
        }
    }
    pub fn menu_title(self) -> String {
        match self {
            Self::Paste => tr!("Paste Snippet"),
            Self::Copy => tr!("Copy Snippet"),
        }
    }
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Paste => "text.quote",
            Self::Copy => "doc.on.doc",
        }
    }
}

/// What a file held when it was read, to notice that someone else has written it since.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Revision(usize, u64);
impl Revision {
    pub fn of(content: &str) -> Self {
        let hash = content.bytes().fold(0xcbf2_9ce4_8422_2325, |h: u64, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        Self(content.len(), hash)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    /// Its file, which is also what tells it from every other.
    pub path: PathBuf,
    pub snippet: Snippet,
    pub revision: Revision,
}
impl Stored {
    pub const PREFIX: &'static str = "snippet:";
    pub fn id(&self) -> &str {
        self.path.to_str().unwrap_or_default()
    }
    pub fn entry_id(&self) -> String {
        format!("{}{}", Self::PREFIX, self.id())
    }
    pub fn from_entry_id(entry: &str) -> Option<&str> {
        entry.strip_prefix(Self::PREFIX)
    }
    pub fn file_name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// What the browser lists: enabled ones whose name or keyword holds `query`, pinned ones first.
pub fn browser_rows(all: &[Stored], query: &str) -> Vec<Stored> {
    let query = query.trim().to_lowercase();
    let holds = |s: &str| s.to_lowercase().contains(&query);
    let matches = |s: &&Stored| {
        s.snippet.is_enabled && (holds(&s.snippet.name) || s.snippet.keyword.as_deref().is_some_and(holds))
    };
    let (pinned, rest): (Vec<Stored>, Vec<Stored>) = all.iter().filter(matches).cloned().partition(|s| s.snippet.is_pinned);
    [pinned, rest].concat()
}

/// The snippets of a Raycast export. What can't be one is left out.
pub fn from_raycast(value: &serde_json::Value) -> Vec<Snippet> {
    let read = |entry: &serde_json::Value| {
        let name = entry["title"].as_str().filter(|n| !n.trim().is_empty())?;
        let keyword = entry["keyword"].as_str().map(str::trim).filter(|k| !k.is_empty()).map(str::to_owned);
        Some(Snippet { keyword, ..Snippet::new(name, entry["text"].as_str()?) })
    };
    value.as_array().into_iter().flatten().filter_map(read).collect()
}
