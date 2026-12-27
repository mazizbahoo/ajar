use super::{version_of, Device, SourceId, State};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Every item's key and its version.
pub type Versions = BTreeMap<String, String>;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    pub upserts: BTreeMap<String, Vec<u8>>,
    pub deletions: BTreeSet<String>,
}
impl Changes {
    pub fn is_empty(&self) -> bool {
        self.upserts.is_empty() && self.deletions.is_empty()
    }
    pub fn keys(&self) -> BTreeSet<String> {
        self.upserts.keys().chain(&self.deletions).cloned().collect()
    }
}

/// One feature's items. A call may wait for the disk.
pub trait Source {
    fn id(&self) -> SourceId;
    /// None while it can't speak for its items, which must never look like there are none.
    fn snapshot(&mut self, state: &mut State) -> Option<Versions>;
    fn payload(&mut self, state: &State, key: &str) -> Option<Vec<u8>>;
    /// Hands back the keys to try again later.
    fn apply(&mut self, state: &mut State, changes: &Changes) -> BTreeSet<String>;
    /// Those of `candidates` that hold the same as an item that arrives.
    fn duplicates(&mut self, _incoming: &BTreeMap<String, Vec<u8>>, _candidates: &BTreeSet<String>) -> BTreeSet<String> {
        BTreeSet::new()
    }

    /// When a changed item was changed, as Unix seconds, if anything says so.
    fn changed_at(&mut self, _key: &str) -> Option<f64> {
        None
    }

    // ---- For those whose items are files in a folder

    fn folder(&self) -> Option<PathBuf> {
        None
    }
    fn is_current(&self, _state: &State, _folder: &Path) -> bool {
        true
    }
    /// Makes way for files that arrive under these names. Hands back those that have to wait, or none if the folder changed.
    fn preserve(&mut self, _state: &State, _names: &[String], _local_only: &BTreeSet<String>) -> Option<BTreeSet<String>> {
        Some(BTreeSet::new())
    }
}

impl<S: Source + ?Sized> Source for &mut S {
    fn id(&self) -> SourceId {
        (**self).id()
    }
    fn snapshot(&mut self, state: &mut State) -> Option<Versions> {
        (**self).snapshot(state)
    }
    fn payload(&mut self, state: &State, key: &str) -> Option<Vec<u8>> {
        (**self).payload(state, key)
    }
    fn apply(&mut self, state: &mut State, changes: &Changes) -> BTreeSet<String> {
        (**self).apply(state, changes)
    }
    fn duplicates(&mut self, incoming: &BTreeMap<String, Vec<u8>>, candidates: &BTreeSet<String>) -> BTreeSet<String> {
        (**self).duplicates(incoming, candidates)
    }
    fn changed_at(&mut self, key: &str) -> Option<f64> {
        (**self).changed_at(key)
    }
    fn folder(&self) -> Option<PathBuf> {
        (**self).folder()
    }
    fn is_current(&self, state: &State, folder: &Path) -> bool {
        (**self).is_current(state, folder)
    }
    fn preserve(&mut self, state: &State, names: &[String], local_only: &BTreeSet<String>) -> Option<BTreeSet<String>> {
        (**self).preserve(state, names, local_only)
    }
}

/// The PCs that share the folder, this one among them.
pub struct DeviceSource {
    pub computer: String,
    pub version: String,
    pub now: f64,
}
impl DeviceSource {
    pub fn name(&self, state: &State) -> String {
        state.device_name.clone().unwrap_or_else(|| self.computer.clone())
    }
    fn device(&self, state: &State) -> Vec<u8> {
        let device = Device {
            id: state.device_id.clone(),
            name: self.name(state),
            app_version: self.version.clone(),
            last_seen: Device::seen(self.now),
        };
        serde_json::to_vec(&device).unwrap_or_default()
    }
}
impl Source for DeviceSource {
    fn id(&self) -> SourceId {
        SourceId::Device
    }
    fn snapshot(&mut self, state: &mut State) -> Option<Versions> {
        Some([(state.device_id.clone(), version_of(&self.device(state)))].into())
    }
    fn payload(&mut self, state: &State, key: &str) -> Option<Vec<u8>> {
        (key == state.device_id).then(|| self.device(state))
    }
    fn apply(&mut self, state: &mut State, changes: &Changes) -> BTreeSet<String> {
        for (key, payload) in &changes.upserts {
            let Ok(device) = serde_json::from_slice::<Device>(payload) else { continue };
            if *key != state.device_id {
                state.devices.insert(key.clone(), device);
            } else if device.name != self.name(state) {
                state.device_name = Some(device.name);
            }
        }
        for key in &changes.deletions {
            state.devices.remove(key);
        }
        BTreeSet::new()
    }
}
