//! Root search: matching, ranking, naming, suggestions, categories and fallbacks.

pub mod fuzzy;
pub mod matching;
pub mod naming;
pub mod order;
pub mod ranking;
pub mod suggestions;

pub use fuzzy::{Candidate, FuzzyQuery, SearchAlias, SearchRelevance, Tier};
pub use matching::{Outcome, SearchSensitivity, SearchText};
pub use naming::{EntryNaming, SearchProfile};
pub use order::{CategoryQuery, OrderQuery, Signals};
pub use ranking::{LauncherRankingStore, LauncherUsage, LauncherVisit};
