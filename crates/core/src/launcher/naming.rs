//! The one place an entry's searchable names are decided, for every kind alike.

use super::matching::SearchText;
use crate::text::fold;
use std::collections::HashSet;

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct EntryNaming {
    pub name: String,
    /// Ranked like the title: a translation, a renamed file, a snippet keyword.
    pub alternate_titles: Vec<String>,
    /// Shown beside the name, for an entry whose name alone can't say what it acts on.
    pub subtitle: Option<String>,
    /// Found by, never ranked by: the app's declared name.
    pub keywords: Vec<String>,
}

/// Built by `EntryNaming::profile` alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct SearchProfile {
    pub title: SearchText,
    pub alternate_titles: Vec<SearchText>,
    pub subtitle: Option<SearchText>,
    /// Match to appear, never to rank.
    pub keywords: Vec<SearchText>,
}

impl EntryNaming {
    pub fn new(name: &str) -> Self {
        Self { name: name.to_owned(), ..Default::default() }
    }

    pub fn profile(&self) -> SearchProfile {
        let title = SearchText::new(&self.name, true);
        // Folded, never transliterated: these compare against the query as typed.
        let alternate_titles = usable(&self.alternate_titles, &[self.name.as_str()])
            .iter()
            .map(|t| SearchText::new(t, false))
            .collect();
        let subtitle = self
            .subtitle
            .as_deref()
            .map(|s| SearchText::new(s, true))
            .filter(|s| !s.is_empty() && s.units != title.units);
        let mut existing = vec![self.name.as_str()];
        existing.extend(self.alternate_titles.iter().map(String::as_str));
        let mut keywords: Vec<SearchText> = usable(&self.keywords, &existing)
            .iter()
            .map(|k| SearchText::new(k, true))
            .collect();
        if let Some(subtitle) = &subtitle {
            keywords.push(title.joined(subtitle));
            keywords.push(subtitle.joined(&title));
        }
        SearchProfile { title, alternate_titles, subtitle, keywords }
    }
}

/// `.lnk` and `.exe` are what `.app` is on a Mac: never part of a name.
pub fn strip_app_extension(name: &str) -> &str {
    for ext in [".app", ".lnk", ".exe", ".appref-ms"] {
        if name.len() > ext.len()
            && name.is_char_boundary(name.len() - ext.len())
            && name[name.len() - ext.len()..].eq_ignore_ascii_case(ext)
        {
            return &name[..name.len() - ext.len()];
        }
    }
    name
}

/// Drops repeats of a name the entry already carries and `ALTERNATE_NAME_1` placeholders.
pub fn usable(raw: &[String], rejecting: &[&str]) -> Vec<String> {
    let mut seen: HashSet<String> =
        rejecting.iter().map(|n| fold(strip_app_extension(n))).collect();
    raw.iter()
        .filter_map(|candidate| {
            let name = candidate.trim();
            if name.is_empty() || is_placeholder(name) {
                return None;
            }
            let key = fold(strip_app_extension(name));
            (!key.is_empty() && seen.insert(key)).then(|| name.to_owned())
        })
        .collect()
}

/// A lone SCREAMING_SNAKE token is an untranslated placeholder, and several ship.
fn is_placeholder(name: &str) -> bool {
    name.contains('_') && !name.chars().any(|c| c.is_lowercase() || c.is_whitespace())
}
