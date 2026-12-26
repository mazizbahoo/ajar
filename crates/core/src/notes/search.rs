use super::{Repository, Summary};
use crate::launcher::fuzzy::{score, FuzzyQuery};
use crate::text::{fold, name_compare};

/// Words that must all be found, each in the title or in the text.
pub struct SearchQuery(Vec<FuzzyQuery>, Vec<String>);
impl SearchQuery {
    pub fn new(raw: &str) -> Self {
        let words: Vec<&str> = raw.split_whitespace().collect();
        Self(words.iter().map(|w| FuzzyQuery::new(w)).collect(), words.iter().map(|w| fold(w)).collect())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// All words in the title come before some, and some before none.
    fn score(&self, title: &str, source: impl FnOnce() -> Option<String>) -> Option<i64> {
        let hits: Vec<Option<i64>> = self.0.iter().map(|q| score(q, title)).collect();
        let in_title = hits.iter().flatten().count();
        if in_title < hits.len() {
            let text = fold(&source()?);
            if !hits.iter().zip(&self.1).all(|(hit, word)| hit.is_some() || text.contains(word)) {
                return None;
            }
        }
        let band = if in_title == hits.len() { 2_000_000 } else if in_title > 0 { 1_000_000 } else { 0 };
        Some(band + hits.iter().flatten().sum::<i64>())
    }
}

/// Reads one note after the other, and only those whose title doesn't settle it.
pub fn search(files: &Repository, query: &SearchQuery, notes: &[Summary], limit: usize) -> Vec<Summary> {
    if query.is_empty() {
        return vec![];
    }
    let found = notes.iter().filter_map(|n| {
        let title = n.display_title();
        let score = query.score(&title, || files.load(&n.id).ok().map(|d| d.source))?;
        Some((score, title, n))
    });
    let mut found: Vec<_> = found.collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(b.2.modified_at.cmp(&a.2.modified_at)).then_with(|| name_compare(&a.1, &b.1)));
    found.into_iter().take(limit).map(|(_, _, n)| n.clone()).collect()
}
