//! The per-entry preferences, all keyed by `AppEntry::preference_key` and stored in `Defaults`.

use super::commands::CommandId;
use super::entry::{AppEntry, Kind};
use crate::settings::Defaults;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};

const FAVORITES: &str = "favoriteApps";
const HIDDEN_ITEMS: &str = "hiddenLauncherItems";
const HIDDEN_KINDS: &str = "hiddenLauncherKinds";
const ALIASES: &str = "launcherAliases";
const FALLBACK_ORDER: &str = "fallbackOrder";
const DISABLED_FALLBACKS: &str = "disabledFallbacks";

pub struct Favorites;
impl Favorites {
    pub fn keys(d: &Defaults) -> Vec<String> {
        d.raw_list(FAVORITES)
    }
    pub fn contains(d: &Defaults, key: &str) -> bool {
        Self::keys(d).iter().any(|k| k == key)
    }
    pub fn replace(d: &mut Defaults, keys: Vec<String>) {
        d.set_list(FAVORITES, keys);
    }
    pub fn toggle(d: &mut Defaults, key: &str) {
        let mut keys = Self::keys(d);
        match keys.iter().position(|k| k == key) {
            Some(i) => drop(keys.remove(i)),
            None => keys.push(key.to_owned()),
        }
        d.set_list(FAVORITES, keys);
    }
    pub fn remove(d: &mut Defaults, removed: &HashSet<String>) {
        let keys: Vec<_> = Self::keys(d).into_iter().filter(|k| !removed.contains(k)).collect();
        d.set_list(FAVORITES, keys);
    }
    /// The pair comes from the visible order, so hidden entries keep their slots.
    pub fn exchange(d: &mut Defaults, first: &str, second: &str) {
        let mut keys = Self::keys(d);
        let at = |k: &str| keys.iter().position(|x| x == k);
        if let (Some(a), Some(b)) = (at(first), at(second)) {
            if a != b {
                keys.swap(a, b);
                d.set_list(FAVORITES, keys);
            }
        }
    }
}

/// Ctrl 1…9 then Ctrl 0 for the tenth; favorites past it are listed but carry no chord.
pub fn favorite_digit(index: usize) -> Option<char> {
    "1234567890".chars().nth(index)
}

/// A category that is off runs nothing, so it gates shortcuts as well as the list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Visibility {
    pub hidden_items: BTreeSet<String>,
    pub disabled_kinds: BTreeSet<String>,
}
impl Visibility {
    pub fn load(d: &Defaults) -> Self {
        Self {
            hidden_items: d.raw_list(HIDDEN_ITEMS).into_iter().collect(),
            disabled_kinds: d.raw_list(HIDDEN_KINDS).into_iter().collect(),
        }
    }
    pub fn save(&self, d: &mut Defaults) {
        d.set_list(HIDDEN_ITEMS, self.hidden_items.iter().cloned());
        d.set_list(HIDDEN_KINDS, self.disabled_kinds.iter().cloned());
    }
    pub fn is_kind_enabled(&self, kind: Kind) -> bool {
        !self.disabled_kinds.contains(kind.raw())
    }
    pub fn is_item_visible(&self, key: &str) -> bool {
        !self.hidden_items.contains(key)
    }
    /// An entry a feature pane owns answers to that feature's switch, so no category gates it.
    pub fn is_visible(&self, e: &AppEntry) -> bool {
        (e.settings_owner.is_some() || self.is_kind_enabled(e.kind)) && self.is_item_visible(e.preference_key())
    }
    pub fn set_item_visible(d: &mut Defaults, key: &str, visible: bool) {
        let mut v = Self::load(d);
        if visible { v.hidden_items.remove(key) } else { v.hidden_items.insert(key.to_owned()) };
        v.save(d);
    }
    pub fn set_kind_enabled(d: &mut Defaults, kind: Kind, enabled: bool) {
        let mut v = Self::load(d);
        let raw = kind.raw().to_owned();
        if enabled { v.disabled_kinds.remove(&raw) } else { v.disabled_kinds.insert(raw) };
        v.save(d);
    }
}

pub struct Aliases;
impl Aliases {
    pub fn all(d: &Defaults) -> BTreeMap<String, String> {
        let Some(Value::Object(map)) = d.raw(ALIASES) else { return BTreeMap::new() };
        map.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect()
    }
    pub fn get<'a>(d: &'a Defaults, key: &str) -> Option<&'a str> {
        d.raw(ALIASES)?.get(key)?.as_str()
    }
    /// Stored as typed (trimming here would eat the space mid-word), but blank still means none.
    pub fn set(d: &mut Defaults, key: &str, alias: &str) {
        let mut all = Self::all(d);
        if alias.trim().is_empty() {
            all.remove(key);
        } else {
            all.insert(key.to_owned(), alias.to_owned());
        }
        Self::replace(d, all);
    }
    /// An import obeys the same rule as typing: blank means none, or it lands unclearable.
    pub fn replace(d: &mut Defaults, aliases: BTreeMap<String, String>) {
        let map: Map<_, _> =
            aliases.into_iter().filter(|(_, v)| !v.trim().is_empty()).map(|(k, v)| (k, Value::String(v))).collect();
        d.set_raw(ALIASES, Value::Object(map));
    }
}

/// A launcher fallback: the typed query is its input, so it is offered whatever the query says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuiltinFallback {
    QuickAi,
    SearchFiles,
    RunShellCommand,
    Define,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Fallback {
    Builtin(BuiltinFallback),
    /// The quicklink's lowercase id.
    Quicklink(String),
}

impl BuiltinFallback {
    /// The shipped destinations, in the order a fresh install offers them.
    pub const ALL: [Self; 4] = [Self::QuickAi, Self::SearchFiles, Self::RunShellCommand, Self::Define];
    pub fn command(self) -> CommandId {
        match self {
            Self::QuickAi => CommandId::QuickAI,
            Self::SearchFiles => CommandId::SearchFiles,
            Self::RunShellCommand => CommandId::RunShellCommand,
            Self::Define => CommandId::Define,
        }
    }
}

pub const QUICKLINK_PREFIX: &str = "quicklink:";

impl Fallback {
    /// The row's entry id, so a stored order outlives a rename and survives a reinstall.
    pub fn id(&self) -> String {
        match self {
            Fallback::Builtin(b) => b.command().raw().to_owned(),
            Fallback::Quicklink(id) => format!("{QUICKLINK_PREFIX}{}", id.to_lowercase()),
        }
    }
    pub fn open_verb(&self) -> String {
        crate::l10n::tr(match self {
            Fallback::Builtin(BuiltinFallback::QuickAi) => "Ask Quick AI",
            Fallback::Builtin(BuiltinFallback::SearchFiles) => "Search Files",
            Fallback::Builtin(BuiltinFallback::RunShellCommand) => "Run Shell Command",
            Fallback::Builtin(BuiltinFallback::Define) => "Define Word",
            Fallback::Quicklink(_) => "Open Quicklink",
        })
    }
    /// Stored order first, then anything it has never seen: a quicklink added today lands last.
    pub fn ordered(available: &[Fallback], stored: &[String]) -> Vec<Fallback> {
        let mut out: Vec<Fallback> = vec![];
        for id in stored {
            if let Some(f) = available.iter().find(|f| &f.id() == id) {
                if !out.contains(f) {
                    out.push(f.clone());
                }
            }
        }
        for f in available {
            if !out.contains(f) {
                out.push(f.clone());
            }
        }
        out
    }
    /// The section header. A long query is elided in the middle, so “with…” always survives.
    pub fn section_title(query: &str, limit: usize) -> String {
        let chars: Vec<char> = query.chars().collect();
        if chars.len() <= limit {
            return crate::tr!("Use “%@” with…", query);
        }
        let head: String = chars[..limit / 2].iter().collect();
        let tail: String = chars[chars.len() - (limit - limit / 2 - 1)..].iter().collect();
        crate::tr!("Use “%@” with…", format!("{head}…{tail}"))
    }
    pub fn stored_order(d: &Defaults) -> Vec<String> {
        d.raw_list(FALLBACK_ORDER)
    }
    pub fn disabled(d: &Defaults) -> BTreeSet<String> {
        d.raw_list(DISABLED_FALLBACKS).into_iter().collect()
    }
    pub fn set_enabled(d: &mut Defaults, id: &str, enabled: bool) {
        let mut all = Self::disabled(d);
        if enabled { all.remove(id) } else { all.insert(id.to_owned()) };
        d.set_list(DISABLED_FALLBACKS, all);
    }
    pub fn set_order(d: &mut Defaults, order: Vec<String>) {
        d.set_list(FALLBACK_ORDER, order);
    }
}
