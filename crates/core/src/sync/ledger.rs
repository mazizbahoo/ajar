use super::{Category, SourceId, Versions};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Pending {
    Save,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub source: SourceId,
    pub key: String,
    /// The version of what is here; none while this PC doesn't hold the item.
    #[serde(default)]
    pub version: Option<String>,
    /// When the content last changed anywhere, which decides who wins. Unix seconds.
    pub modified_at: f64,
    /// The version of the shared file; none until the folder has the item.
    #[serde(default)]
    pub tag: Option<String>,
    #[serde(default)]
    pub pending: Option<Pending>,
    /// The version on its way, so that a save confirmed after a newer edit can't clear that edit.
    #[serde(default)]
    pub sent: Option<String>,
}
impl Entry {
    fn new(source: SourceId, key: &str, modified_at: f64) -> Self {
        Self { source, key: key.into(), version: None, modified_at, tag: None, pending: None, sent: None }
    }
    pub fn category(&self) -> Option<Category> {
        self.source.category(&self.key)
    }
    pub fn is_settled(&self) -> bool {
        self.tag.is_some() && self.version.is_some() && self.pending.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Incoming {
    /// The shared copy wins: apply it, then tell `did_apply` what came of it.
    Apply,
    /// The newer edit here wins, and goes over the shared copy.
    KeepLocal,
    /// This very version is here already.
    Unchanged,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Deletion {
    Apply(Entry),
    KeepLocal,
    Ignore,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub local: usize,
    pub shared: usize,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overview {
    pub counts: BTreeMap<Category, Counts>,
    pub shared_sources: BTreeSet<SourceId>,
    pub synced_settings: BTreeSet<String>,
}

/// What this PC knows about every synced item: the one truth about what still has to be uploaded.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ledger {
    /// A kind of item a later version no longer has costs only its own entries.
    #[serde(deserialize_with = "readable_entries")]
    entries: BTreeMap<String, Entry>,
    /// Made anew at the same path, a missing library must never look like all its files were deleted.
    #[serde(rename = "folderIDs")]
    pub folder_ids: BTreeMap<SourceId, String>,
    /// Categories whose first full reading ended here. Only these upload what this PC had before.
    #[serde(deserialize_with = "readable_categories")]
    joined: BTreeSet<Category>,
}
fn readable_entries<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, Entry>, D::Error> {
    let all = BTreeMap::<String, serde_json::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|(name, v)| Some((name, serde_json::from_value(v).ok()?))).collect())
}
fn readable_categories<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeSet<Category>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(all.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// An edit is later than what it was made from, even if that came from a PC whose clock is ahead.
fn after(base: Option<f64>, at: f64) -> f64 {
    base.map_or(at, |b| at.max(b + 0.001))
}

impl Ledger {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.joined.is_empty()
    }
    pub fn entries(&self) -> &BTreeMap<String, Entry> {
        &self.entries
    }
    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.entries.get(name)
    }
    pub fn joined(&self) -> &BTreeSet<Category> {
        &self.joined
    }
    pub fn is_joined(&self, source: SourceId, key: &str) -> bool {
        source.category(key).is_none_or(|c| self.joined.contains(&c))
    }
    pub fn join(&mut self, categories: impl IntoIterator<Item = Category>) {
        self.joined.extend(categories);
    }
    /// Turned on again, it then merges rather than deletes.
    pub fn forget(&mut self, category: Category) {
        self.joined.remove(&category);
        match category {
            Category::Notes => drop(self.folder_ids.remove(&SourceId::Notes)),
            Category::Snippets => drop(self.folder_ids.remove(&SourceId::Snippets)),
            _ => {}
        }
        self.entries.retain(|_, e| e.category() != Some(category));
    }

    /// What changed here since last time, compared with a full list of what is here now.
    pub fn record(
        &mut self,
        snapshot: &Versions,
        source: SourceId,
        now: f64,
        is_deferred: impl Fn(&str) -> bool,
        includes: impl Fn(&str) -> bool,
    ) -> BTreeMap<String, Pending> {
        self.record_with(snapshot, source, now, |_| now, is_deferred, includes)
    }
    /// `changed_at` says when a changed item was, for a source that knows.
    pub fn record_with(
        &mut self,
        snapshot: &Versions,
        source: SourceId,
        now: f64,
        changed_at: impl Fn(&str) -> f64,
        is_deferred: impl Fn(&str) -> bool,
        includes: impl Fn(&str) -> bool,
    ) -> BTreeMap<String, Pending> {
        let mut changes = BTreeMap::new();
        for (key, version) in snapshot.iter().filter(|(k, _)| includes(k)) {
            let name = source.record_name(key);
            if self.entries.get(&name).is_some_and(|e| e.version.as_ref() == Some(version)) || is_deferred(&name) {
                continue;
            }
            let was = self.entries.get(&name).map(|e| e.modified_at);
            let entry = self.entries.entry(name.clone()).or_insert_with(|| Entry::new(source, key, now));
            (entry.version, entry.modified_at, entry.pending) = (Some(version.clone()), after(was, changed_at(key)), Some(Pending::Save));
            changes.insert(name, Pending::Save);
        }
        self.entries.retain(|name, e| {
            let is_gone = e.source == source && e.version.is_some() && !snapshot.contains_key(&e.key);
            if !is_gone || !includes(&e.key) || is_deferred(name) {
                return true;
            }
            // Never shared, so nobody has to hear of it.
            if e.tag.is_none() {
                return false;
            }
            (e.version, e.modified_at, e.pending) = (None, after(Some(e.modified_at), now), Some(Pending::Delete));
            changes.insert(name.clone(), Pending::Delete);
            true
        });
        changes
    }

    /// A shared copy was read. One of the same moment as the edit here wins.
    pub fn receive(&mut self, name: &str, source: SourceId, key: &str, modified_at: f64, tag: &str) -> Incoming {
        let entry = self.entries.entry(name.into()).or_insert_with(|| Entry::new(source, key, modified_at));
        if entry.tag.as_deref() == Some(tag) && entry.pending.is_none() && entry.version.is_some() {
            return Incoming::Unchanged;
        }
        entry.tag = Some(tag.into());
        if entry.pending.is_some() && entry.modified_at > modified_at {
            return Incoming::KeepLocal;
        }
        (entry.modified_at, entry.pending, entry.sent) = (modified_at, None, None);
        Incoming::Apply
    }
    /// Made here and never shared, it only happens to have the name of what arrives. It makes way instead of being compared.
    pub fn is_unshared(&self, name: &str) -> bool {
        self.entries.get(name).is_some_and(|e| e.tag.is_none() && e.version.is_some() && e.pending == Some(Pending::Save))
    }
    pub fn make_way(&mut self, name: &str) {
        if let Some(e) = self.entries.get_mut(name) {
            (e.version, e.pending, e.sent) = (None, None, None);
        }
    }
    /// An edit nobody had recorded yet, found right before something was to be written over it.
    pub fn found_edit(&mut self, name: &str, version: &str, now: f64) {
        if let Some(e) = self.entries.get_mut(name) {
            (e.version, e.modified_at, e.pending) = (Some(version.into()), after(Some(e.modified_at), now), Some(Pending::Save));
        }
    }
    /// What arrived was lost before it was taken in, so its file has to be read once more.
    pub fn read_again(&mut self, name: &str) {
        if let Some(e) = self.entries.get_mut(name) {
            e.tag = None;
        }
    }
    /// What the source itself says after an apply, so the change is never sent back.
    pub fn did_apply(&mut self, name: &str, version: Option<String>) {
        if let Some(e) = self.entries.get_mut(name) {
            e.version = version;
        }
    }
    /// Deleted on another PC. An edit here that wasn't uploaded yet outlives that.
    pub fn receive_deletion(&mut self, name: &str) -> Deletion {
        let Some(e) = self.entries.get_mut(name) else { return Deletion::Ignore };
        if e.pending == Some(Pending::Save) {
            e.tag = None;
            return Deletion::KeepLocal;
        }
        self.entries.remove(name).map_or(Deletion::Ignore, Deletion::Apply)
    }

    pub fn will_send(&mut self, name: &str) -> Option<Entry> {
        let e = self.entries.get_mut(name).filter(|e| e.pending.is_some())?;
        e.sent = e.version.clone();
        Some(e.clone())
    }
    pub fn did_save(&mut self, name: &str, tag: &str) {
        let Some(e) = self.entries.get_mut(name) else { return };
        e.tag = Some(tag.into());
        if e.pending == Some(Pending::Save) && e.sent == e.version {
            e.pending = None;
        }
        e.sent = None;
    }
    pub(super) fn drop_entries(&mut self, of: impl Fn(&Entry) -> bool) {
        self.entries.retain(|_, e| !of(e));
    }
    pub fn did_delete(&mut self, name: &str) {
        if self.entries.get(name).is_some_and(|e| e.pending == Some(Pending::Delete)) {
            self.entries.remove(name);
        }
    }
    /// The shared file is gone without a word. Only a written deletion deletes, so what is here goes up again.
    pub fn did_lose(&mut self, name: &str) {
        let Some(e) = self.entries.get_mut(name) else { return };
        if e.pending == Some(Pending::Delete) {
            // Still to be told: the file may only be on its way.
            e.tag = None;
            return;
        }
        if e.version.is_none() {
            self.entries.remove(name);
            return;
        }
        (e.tag, e.sent, e.pending) = (None, None, Some(Pending::Save));
    }
    /// Asks for the deletion of something this PC may never have held, such as another PC.
    pub fn request_delete(&mut self, name: &str, now: f64) -> bool {
        let Some(e) = self.entries.get_mut(name).filter(|e| e.tag.is_some()) else { return false };
        (e.version, e.modified_at, e.pending) = (None, now, Some(Pending::Delete));
        true
    }
    pub fn pending(&self) -> BTreeMap<String, Pending> {
        self.entries.iter().filter_map(|(name, e)| Some((name.clone(), e.pending?))).collect()
    }

    pub fn overview(&self) -> Overview {
        let counted = Category::ALL.into_iter().filter(|c| c.is_counted());
        let mut o = Overview { counts: counted.map(|c| (c, Counts::default())).collect(), ..Overview::default() };
        for e in self.entries.values() {
            if e.source == SourceId::Settings && e.is_settled() {
                o.synced_settings.insert(e.key.clone());
                continue;
            }
            let Some(count) = e.category().and_then(|c| o.counts.get_mut(&c)) else { continue };
            count.local += e.version.is_some() as usize;
            if e.tag.is_some() && e.pending != Some(Pending::Delete) {
                count.shared += 1;
                o.shared_sources.insert(e.source);
            }
        }
        o
    }
    pub fn has_local(&self, source: SourceId) -> bool {
        self.entries.values().any(|e| e.source == source && e.version.is_some())
    }
}
