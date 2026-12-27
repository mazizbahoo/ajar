use super::{Category, Device, Ledger, SourceId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Something that arrived and has to wait. What it holds is in a file of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deferred {
    pub key: String,
    pub is_deletion: bool,
}
/// A shared file as it was last read, so that only what changed is read again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    pub len: u64,
    pub time: u64,
    pub tag: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    /// The shared folder this PC joined, by the id in it.
    pub zone: Option<String>,
    pub seen: BTreeMap<String, Seen>,
    pub ledger: Ledger,
    /// Where the notes and snippets were. Another place holds other files, which are merged, never taken for deleted ones.
    pub folders: BTreeMap<SourceId, PathBuf>,
    #[serde(rename = "deviceID")]
    pub device_id: String,
    pub device_name: Option<String>,
    /// The other PCs as they were last read.
    pub devices: BTreeMap<String, Device>,
    /// Everything this version syncs. When it grows, what an older one passed over is read again.
    pub catalog: Option<String>,
    pub deferred: BTreeMap<String, Deferred>,
}
impl Default for State {
    fn default() -> Self {
        Self {
            zone: None,
            seen: Default::default(),
            ledger: Default::default(),
            folders: Default::default(),
            device_id: uuid::Uuid::new_v4().to_string(),
            device_name: None,
            devices: Default::default(),
            catalog: None,
            deferred: Default::default(),
        }
    }
}
impl State {
    pub fn waiting(&self) -> BTreeSet<Category> {
        self.deferred.iter().filter_map(|(name, d)| SourceId::of_record(name)?.category(&d.key)).collect()
    }
}

/// What sync remembers, in a folder of its own.
pub struct StateStore {
    pub state: State,
    folder: PathBuf,
    /// Records that were read and then lost, which count as unread.
    pub(super) again: BTreeSet<String>,
}
impl StateStore {
    pub fn open(folder: &Path) -> Self {
        let read = std::fs::read(folder.join("state.json")).ok();
        let state = read.and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        Self { state, folder: folder.into(), again: BTreeSet::new() }
    }
    pub fn save(&self) -> std::io::Result<()> {
        write_whole(&self.folder.join("state.json"), &serde_json::to_vec(&self.state)?)
    }
    /// Everything but who this PC is.
    pub fn reset(&mut self) {
        let old = std::mem::take(&mut self.state);
        (self.state.device_id, self.state.device_name) = (old.device_id, old.device_name);
        let _ = std::fs::remove_dir_all(self.waiting_room());
    }
    pub fn forget(&mut self, category: Category) {
        let of = |(name, d): (&String, &Deferred)| {
            (SourceId::of_record(name)?.category(&d.key) == Some(category)).then(|| name.clone())
        };
        let names: Vec<String> = self.state.deferred.iter().filter_map(of).collect();
        self.clear_deferred(&names);
        self.state.ledger.forget(category);
    }
    /// Another folder of snippets has other rows, so the shortcuts of the old ones are nobody's to delete.
    pub(super) fn forget_snippet_shortcuts(&mut self) {
        let of = |key: &str| key.starts_with(super::SNIPPET_KEY);
        let names: Vec<String> = self.state.deferred.iter().filter(|(_, d)| of(&d.key)).map(|(n, _)| n.clone()).collect();
        self.clear_deferred(&names);
        self.state.ledger.drop_entries(|e| e.source == SourceId::LauncherShortcuts && of(&e.key));
    }

    fn waiting_room(&self) -> PathBuf {
        self.folder.join("Deferred")
    }
    pub fn defer(&mut self, name: &str, key: &str, payload: Option<&[u8]>) {
        if payload.is_some_and(|p| write_whole(&self.waiting_room().join(name), p).is_err()) {
            self.lost(name);
            return;
        }
        self.state.deferred.insert(name.into(), Deferred { key: key.into(), is_deletion: payload.is_none() });
    }
    pub fn has_deferred(&self, source: SourceId) -> bool {
        self.state.deferred.keys().any(|n| SourceId::of_record(n) == Some(source))
    }
    fn lost(&mut self, name: &str) {
        self.state.deferred.remove(name);
        self.state.ledger.read_again(name);
        self.state.seen.remove(&super::Folder::file(name));
        self.again.insert(name.into());
    }
    /// Takes what waits for a source out of the list. The files stay until `tidy`, so that a crash in between loses nothing.
    pub(super) fn take_deferred(&mut self, source: SourceId) -> BTreeMap<String, (String, Option<Vec<u8>>)> {
        let taken = self.deferred(source);
        let of: Vec<String> = self.state.deferred.keys().filter(|n| SourceId::of_record(n) == Some(source)).cloned().collect();
        for name in of {
            if taken.contains_key(&name) { drop(self.state.deferred.remove(&name)) } else { self.lost(&name) }
        }
        taken
    }
    /// Saves, and then drops the files of those that no longer wait.
    pub(super) fn tidy<'a>(&mut self, names: impl IntoIterator<Item = &'a String>) {
        if self.save().is_ok() {
            for name in names.into_iter().filter(|n| !self.state.deferred.contains_key(*n)) {
                let _ = std::fs::remove_file(self.waiting_room().join(name));
            }
        }
    }
    /// What waits for a source, by record: its key, and the payload or none for a deletion.
    pub fn deferred(&self, source: SourceId) -> BTreeMap<String, (String, Option<Vec<u8>>)> {
        let mut all = BTreeMap::new();
        for (name, d) in self.state.deferred.iter().filter(|(n, _)| SourceId::of_record(n) == Some(source)) {
            let payload = if d.is_deletion { None } else { std::fs::read(self.waiting_room().join(name)).ok() };
            if d.is_deletion || payload.is_some() {
                all.insert(name.clone(), (d.key.clone(), payload));
            }
        }
        all
    }
    pub fn clear_deferred<'a>(&mut self, names: impl IntoIterator<Item = &'a String>) {
        for name in names {
            if self.state.deferred.remove(name).is_some_and(|d| !d.is_deletion) {
                let _ = std::fs::remove_file(self.waiting_room().join(name));
            }
        }
    }
}

/// The whole file or none of it. The name in between is one that sync tools pass over.
pub(super) fn write_whole(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let part = to.with_file_name(format!("~{name}.{}.tmp", uuid::Uuid::new_v4().simple()));
    std::fs::write(&part, bytes).and_then(|()| std::fs::rename(&part, to)).inspect_err(|_| drop(std::fs::remove_file(&part)))
}
