use super::{is_file_name, version_of, Changes, Source, SourceId, State, Versions};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A folder of Markdown files as its feature keeps it. None and false both mean: not now.
pub trait FileStore {
    fn id(&self) -> SourceId;
    fn folder(&self) -> PathBuf;
    /// Something that tells this folder from another one at the same path.
    fn identity(&self, folder: &Path) -> Option<String>;
    fn files(&mut self, state: &State) -> Option<BTreeMap<String, Vec<u8>>>;
    /// Files that are there and hold nothing anyone could sync.
    fn unreadable(&mut self) -> BTreeSet<String> {
        BTreeSet::new()
    }
    fn file(&mut self, name: &str) -> Option<Vec<u8>>;
    /// Writes these and puts those in the Recycle Bin.
    fn write(&mut self, files: &BTreeMap<String, Vec<u8>>, recycle: &BTreeSet<String>) -> bool;
    /// Renames a file so that another can have its name.
    fn set_aside(&mut self, name: &str) -> bool;
}

/// What keeps such a folder safe while it syncs, whatever feature it belongs to.
pub struct Library<F> {
    pub store: F,
    /// Whether the disk takes `Plan.md` and `plan.md` for one file.
    pub folds_case: bool,
}
impl<F: FileStore> Library<F> {
    pub fn new(store: F) -> Self {
        Self { store, folds_case: cfg!(windows) }
    }
    /// The file that is there for each of these names, as the disk spells it, and the names that fall on another one's.
    fn taken(&self, names: &[String]) -> (BTreeMap<String, String>, BTreeSet<String>) {
        let folded = |n: &str| if self.folds_case { n.to_lowercase() } else { n.into() };
        let entries = std::fs::read_dir(self.store.folder()).into_iter().flatten().flatten();
        let there: BTreeMap<String, String> =
            entries.map(|e| e.file_name().to_string_lossy().into_owned()).map(|n| (folded(&n), n)).collect();
        let (mut existing, mut aliases, mut reserved) = (BTreeMap::new(), BTreeSet::new(), BTreeSet::new());
        for name in names.iter().collect::<BTreeSet<_>>() {
            if !is_file_name(name) {
                continue;
            }
            if !reserved.insert(folded(name)) {
                aliases.insert(name.clone());
            } else if let Some(file) = there.get(&folded(name)) {
                existing.insert(name.clone(), file.clone());
            }
        }
        (existing, aliases)
    }
}
impl<F: FileStore> Source for Library<F> {
    fn id(&self) -> SourceId {
        self.store.id()
    }
    fn snapshot(&mut self, state: &mut State) -> Option<Versions> {
        let folder = self.store.folder();
        let files = self.store.files(state)?;
        let identity = self.store.identity(&folder).filter(|_| self.store.folder() == folder)?;
        let mut versions: Versions = files.iter().map(|(name, data)| (name.clone(), version_of(data))).collect();
        // One that was known counts as unchanged, for to leave it out would mean that it was deleted.
        for name in self.store.unreadable() {
            let known = state.ledger.entry(&self.id().record_name(&name)).and_then(|e| e.version.clone());
            versions.extend(known.map(|v| (name, v)));
        }
        match state.ledger.folder_ids.get(&self.id()) {
            Some(known) if *known == identity => {}
            Some(_) => return None,
            None => {
                // Nothing says yet that this is the folder. One file known from before does.
                let knows = |name: &String| state.ledger.entry(&self.id().record_name(name)).is_some_and(|e| e.version.is_some());
                if state.ledger.has_local(self.id()) && !versions.keys().any(knows) {
                    return None;
                }
                state.ledger.folder_ids.insert(self.id(), identity);
            }
        }
        Some(versions)
    }
    fn payload(&mut self, state: &State, key: &str) -> Option<Vec<u8>> {
        let folder = self.store.folder();
        if !is_file_name(key) || !self.is_current(state, &folder) {
            return None;
        }
        let data = self.store.file(key)?;
        self.is_current(state, &folder).then_some(data)
    }
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        let upserts = changes.upserts.iter().filter(|(name, _)| is_file_name(name));
        let files: BTreeMap<_, _> = upserts.map(|(k, v)| (k.clone(), v.clone())).collect();
        let recycle: BTreeSet<_> = changes.deletions.iter().filter(|n| is_file_name(n)).cloned().collect();
        // What someone put there in place of the known file has nowhere else to be.
        let kept = self.store.unreadable();
        let (held, files): (BTreeMap<_, _>, BTreeMap<_, _>) = files.into_iter().partition(|(n, _)| kept.contains(n));
        let (spared, recycle): (BTreeSet<_>, BTreeSet<_>) = recycle.into_iter().partition(|n| kept.contains(n));
        let waiting = held.into_keys().chain(spared);
        if files.is_empty() && recycle.is_empty() || self.store.write(&files, &recycle) {
            return waiting.collect();
        }
        waiting.chain(files.into_keys()).chain(recycle).collect()
    }
    fn changed_at(&mut self, key: &str) -> Option<f64> {
        let time = std::fs::metadata(self.store.folder().join(key)).ok()?.modified().ok()?;
        Some(time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64())
    }
    fn folder(&self) -> Option<PathBuf> {
        Some(self.store.folder())
    }
    fn is_current(&self, state: &State, folder: &Path) -> bool {
        let identity = self.store.identity(folder);
        identity.is_some() && self.store.folder() == folder && state.ledger.folder_ids.get(&self.id()) == identity.as_ref()
    }
    fn preserve(&mut self, state: &State, names: &[String], local_only: &BTreeSet<String>) -> Option<BTreeSet<String>> {
        let folder = self.store.folder();
        let (existing, mut deferred) = self.taken(names);
        if existing.is_empty() {
            return Some(deferred);
        }
        for (name, file) in existing {
            if !local_only.contains(&file) {
                deferred.insert(name);
                continue;
            }
            if !self.is_current(state, &folder) {
                return None;
            }
            if !self.store.set_aside(&file) {
                deferred.insert(name);
            }
            if self.store.folder() != folder {
                return None;
            }
        }
        // A copy made just now can stand where another one was to go.
        deferred.extend(self.taken(names).0.into_keys());
        Some(deferred)
    }
}
