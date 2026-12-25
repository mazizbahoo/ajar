//! Root search: matching, ranking, naming, suggestions, categories and fallbacks.

pub mod actions;
pub mod commands;
pub mod entry;
pub mod fuzzy;
pub mod index;
pub mod matching;
pub mod naming;
pub mod order;
pub mod ranking;
pub mod scopes;
pub mod stores;
pub mod suggestions;
pub mod tint;

pub use fuzzy::{Candidate, FuzzyQuery, SearchAlias, SearchRelevance, Tier};
pub use matching::{Outcome, SearchSensitivity, SearchText};
pub use naming::{EntryNaming, SearchProfile};
pub use order::{CategoryQuery, OrderQuery, Signals};
pub use ranking::{LauncherRankingStore, LauncherUsage, LauncherVisit};
pub use actions::{Confirmation, SystemAction, WindowCommand, WindowGroup};
pub use commands::CommandId;
pub use entry::{AppEntry, Icon, Kind};
pub use index::{AppIndex, Results};
pub use stores::{Aliases, BuiltinFallback, Fallback, Favorites, Visibility};
pub use tint::IconTint;
