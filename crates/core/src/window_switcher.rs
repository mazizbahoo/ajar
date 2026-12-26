//! Every open window as a list, the one used last on top.

use crate::launcher::fuzzy::{FuzzyQuery, SearchAlias, SearchRelevance};

pub const RESULT_LIMIT: usize = 200;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    /// Its place in the sweep, which reads the windows of an app from front to back.
    pub handle: usize,
    pub window: isize,
    pub app: String,
    pub app_name: String,
    pub title: String,
    pub is_minimized: bool,
    /// Lower is nearer the front. None for an app with nothing on the screen to rank it by.
    pub app_rank: Option<usize>,
}
impl Entry {
    /// A document without a name yet reads as its app and not as an empty row.
    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() { &self.app_name } else { &self.title }
    }
    /// The app is the owner and not a name, for all its windows share it.
    pub fn aliases(&self) -> [SearchAlias; 2] {
        [SearchAlias::name(self.display_title()), SearchAlias::owner(&self.app_name)]
    }
}

/// Used last first, and what is minimized at the end. A total order, however the sweep went.
pub fn sort(entries: &mut [Entry]) {
    entries.sort_by_cached_key(|e| {
        (e.is_minimized, e.app_rank.unwrap_or(usize::MAX), e.app_name.to_lowercase(), e.app_name.clone(), e.handle)
    });
}
/// Some apps relabel a window that is minimized. That it can be is what tells it from a dialog.
pub fn is_switchable(is_standard: bool, is_minimized: bool, can_minimize: bool) -> bool {
    is_standard || is_minimized && can_minimize
}
/// Equally good matches keep the order they came in.
pub fn rank<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let query = FuzzyQuery::new(query);
    if query.is_empty() {
        return entries.iter().take(RESULT_LIMIT).collect();
    }
    let mut found: Vec<_> = entries.iter().filter_map(|e| Some((SearchRelevance::quality(&query, &e.aliases())?, e))).collect();
    found.sort_by_key(|(quality, _)| std::cmp::Reverse(*quality));
    found.into_iter().take(RESULT_LIMIT).map(|(_, e)| e).collect()
}
