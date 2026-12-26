//! Everything the launcher can list, and the order it lists it in.

use super::commands::CommandId;
use super::entry::{AppEntry, Kind};
use super::matching::{SearchSensitivity, SearchText};
use super::order::{self, CategoryQuery, OrderQuery, Signals};
use super::ranking::{LauncherRankingStore, Timestamp};
use super::stores::{Aliases, Favorites, Visibility};
use super::suggestions::{self, Traits};
use crate::settings::{Defaults, Key, SettingsTab};
use crate::text::fold;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The launcher's rows in order, with the size of each leading section at their head.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Results {
    pub entries: Vec<AppEntry>,
    pub favorites: usize,
    pub meetings: usize,
    pub suggestions: usize,
    pub matches: usize,
}

#[derive(Default)]
pub struct AppIndex {
    slices: BTreeMap<usize, Vec<AppEntry>>,
    entries: Vec<AppEntry>,
    pub revision: u64,
}

/// What the ordering reads besides the entries themselves.
pub struct Context<'a> {
    pub defaults: &'a Defaults,
    pub ranking: &'a LauncherRankingStore,
    pub now: Timestamp,
    /// Entry ids that already have a global shortcut, which is a faster way in than a suggestion.
    pub has_hot_key: &'a dyn Fn(&AppEntry) -> bool,
}

pub const MATCH_LIMIT: usize = 200;

impl AppIndex {
    /// Replaces one section's entries; each arrives in its own display order.
    pub fn set(&mut self, kind: Kind, mut entries: Vec<AppEntry>) {
        let at = Kind::SECTION_ORDER.iter().position(|k| *k == kind).unwrap_or(0);
        if self.slices.get(&at) == Some(&entries) {
            return;
        }
        for e in &mut entries {
            e.build_search_profile();
        }
        self.slices.insert(at, entries);
        self.entries = self.slices.values().flatten().cloned().collect();
        self.revision += 1;
    }

    pub fn entries(&self) -> &[AppEntry] {
        &self.entries
    }
    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &AppEntry> {
        self.entries.iter().filter(move |e| e.kind == kind)
    }
    pub fn get(&self, id: &str) -> Option<&AppEntry> {
        self.entries.iter().find(|e| e.id == id)
    }
    pub fn by_key(&self, key: &str) -> Option<&AppEntry> {
        self.entries.iter().find(|e| e.preference_key() == key)
    }

    /// Ranked matches lead so Return still opens the best one; a started category only appends.
    pub fn ordered(&self, query: &str, cx: &Context) -> Results {
        let visibility = Visibility::load(cx.defaults);
        self.results(query, cx, |i| visibility.is_visible(&self.entries[*i]))
    }
    /// What the launcher would find, hidden or not: Settings lists those too.
    pub fn matching(&self, query: &str, cx: &Context) -> HashSet<String> {
        self.results(query, cx, |_| true).entries.into_iter().map(|e| e.id).collect()
    }
    fn results(&self, query: &str, cx: &Context, visible: impl Fn(&usize) -> bool) -> Results {
        let q = query.trim();
        let signals = |i: &usize| self.signals(&self.entries[*i], cx);
        if q.is_empty() {
            return self.at_rest((0..self.entries.len()).filter(&visible).collect(), cx);
        }
        let category = CategoryQuery::new(q);
        if let Some(kind) = Kind::named_by(&category) {
            let listed = (0..self.entries.len())
                .filter(|i| self.entries[*i].kind == kind || fold(&self.entries[*i].name) == category.name)
                .collect();
            let entries = self.by_usage(listed, &signals).into_iter().filter(&visible);
            return Results { entries: self.take(entries), ..Default::default() };
        }
        let sensitivity = match cx.defaults.str(Key::RootSearchSensitivity) {
            "low" => SearchSensitivity::Low,
            "high" => SearchSensitivity::High,
            _ => SearchSensitivity::Medium,
        };
        let ranked = order::ranked(
            &self.entries,
            &OrderQuery::new(q),
            sensitivity,
            MATCH_LIMIT,
            |e| &e.search,
            |e| self.signals(e, cx),
        );
        let kinds: BTreeSet<Kind> = Kind::matching(&category);
        let found: HashSet<usize> = ranked.iter().copied().collect();
        let rest = (0..self.entries.len())
            .filter(|i| kinds.contains(&self.entries[*i].kind) && !found.contains(i))
            .collect();
        let ranked: Vec<usize> = ranked.into_iter().filter(|i| visible(i)).collect();
        let matches = ranked.len();
        let rest = self.by_usage(rest, &signals).into_iter().filter(&visible);
        Results { entries: self.take(ranked.into_iter().chain(rest)), matches, ..Default::default() }
    }

    /// The empty field: favorites, meetings, suggestions, then every kind by usage.
    fn at_rest(&self, visible: Vec<usize>, cx: &Context) -> Results {
        let signals = |i: &usize| self.signals(&self.entries[*i], cx);
        let key = |i: usize| self.entries[i].preference_key();
        let keys = Favorites::keys(cx.defaults);
        let favorites: Vec<usize> =
            keys.iter().filter_map(|k| visible.iter().copied().find(|i| key(*i) == k)).collect();
        let pinned: HashSet<&str> = keys.iter().map(String::as_str).collect();
        let mut suggested = vec![];
        if cx.defaults.bool(Key::LauncherShowsSuggestions) {
            // Meetings keep their own card, AI is never pushed.
            let eligible: Vec<usize> = visible
                .iter()
                .copied()
                .filter(|i| {
                    let e = &self.entries[*i];
                    !pinned.contains(key(*i)) && e.kind != Kind::Meeting && e.settings_owner != Some(SettingsTab::Ai)
                })
                .collect();
            let traits: Vec<Traits> = eligible
                .iter()
                .map(|i| {
                    let e = &self.entries[*i];
                    Traits {
                        signals: signals(i),
                        installed_at: e.installed_at,
                        has_hot_key: (cx.has_hot_key)(e),
                        priority: CommandId::from_raw(&e.id).and_then(CommandId::suggestion_priority),
                    }
                })
                .collect();
            suggested = suggestions::select(&traits, cx.now).into_iter().map(|p| eligible[p]).collect();
        }
        let shown: HashSet<usize> = favorites.iter().chain(&suggested).copied().collect();
        let rest = self.by_usage(visible.into_iter().filter(|i| !shown.contains(i)).collect(), &signals);
        // Above Suggestions: a meeting is worth opening only until it ends.
        let (meetings, rest): (Vec<usize>, Vec<usize>) =
            rest.into_iter().partition(|i| self.entries[*i].kind == Kind::Meeting);
        Results {
            favorites: favorites.len(),
            meetings: meetings.len(),
            suggestions: suggested.len(),
            matches: 0,
            entries: self.take(favorites.into_iter().chain(meetings).chain(suggested).chain(rest)),
        }
    }

    fn take(&self, indices: impl Iterator<Item = usize>) -> Vec<AppEntry> {
        indices.map(|i| self.entries[i].clone()).collect()
    }

    /// Orders each run of one kind; meetings keep the clock's order.
    fn by_usage(&self, items: Vec<usize>, signals: &dyn Fn(&usize) -> Signals) -> Vec<usize> {
        let mut out = Vec::with_capacity(items.len());
        for run in items.chunk_by(|a, b| self.entries[*a].kind == self.entries[*b].kind) {
            if self.entries[run[0]].kind == Kind::Meeting {
                out.extend_from_slice(run);
            } else {
                out.extend(order::by_usage(run, signals).into_iter().map(|p| run[p]));
            }
        }
        out
    }

    fn signals(&self, e: &AppEntry, cx: &Context) -> Signals {
        Signals {
            alias: Aliases::get(cx.defaults, e.preference_key()).map(|a| SearchText::new(a, false)),
            usage: cx.ranking.usage(e.preference_key(), cx.now),
            priority: e.kind.descriptor().rank_priority,
            title: e.name.clone(),
            boosted_terms: CommandId::from_raw(&e.id).map_or(&[], CommandId::boosted_terms),
        }
    }
}
