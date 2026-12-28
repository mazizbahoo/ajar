//! Files on disk. A write goes to a sibling first, so a crash leaves the old file, never half of one.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct DataDir {
    path: PathBuf,
    /// For what is large and can be had again.
    cache: PathBuf,
    /// A copy that leaves nothing outside its own folder.
    pub is_apart: bool,
    /// Set for a copy that was released, which can update itself.
    pub(crate) origin: Option<crate::updates::Origin>,
}

impl DataDir {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let _ = std::fs::create_dir_all(&path);
        Self { cache: path.clone(), path, is_apart: false, origin: None }
    }
    pub fn apart(path: impl Into<PathBuf>) -> Self {
        Self { is_apart: true, ..Self::new(path) }
    }
    pub fn with_cache(self, cache: impl Into<PathBuf>) -> Self {
        Self { cache: cache.into(), ..self }
    }
    pub fn released(self, origin: crate::updates::Origin) -> Self {
        Self { origin: Some(origin), ..self }
    }
    pub fn cache(&self) -> &Path {
        &self.cache
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path.join(name)).unwrap_or_default()
    }
    pub fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        replace(&self.path.join(name), text.as_bytes())
    }
}
/// The whole file or none of it, with its folder if that is missing.
pub fn replace(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let part = to.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, to).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}

#[derive(Default)]
struct Pending {
    files: BTreeMap<String, String>,
    writing: bool,
}

/// One thread that writes what changed, at most a few times a second, and sleeps otherwise.
pub struct Saver {
    pending: Arc<(Mutex<Pending>, Condvar)>,
}

impl Saver {
    pub fn start(dir: DataDir) -> Self {
        let pending: Arc<(Mutex<Pending>, Condvar)> = Default::default();
        let shared = pending.clone();
        std::thread::spawn(move || loop {
            {
                let (lock, wake) = &*shared;
                let mut p = lock.lock().unwrap();
                while p.files.is_empty() {
                    p = wake.wait(p).unwrap();
                }
            }
            std::thread::sleep(Duration::from_millis(250));
            let files = {
                let mut p = shared.0.lock().unwrap();
                p.writing = true;
                std::mem::take(&mut p.files)
            };
            for (name, text) in files {
                if let Err(e) = dir.write(&name, &text) {
                    eprintln!("could not save {name}: {e}");
                }
            }
            shared.0.lock().unwrap().writing = false;
            shared.1.notify_all();
        });
        Self { pending }
    }
    pub fn put(&self, name: &str, text: String) {
        self.pending.0.lock().unwrap().files.insert(name.into(), text);
        self.pending.1.notify_all();
    }
    /// What waits for a folder that goes must not bring it back.
    pub fn forget(&self, folder: &str) {
        self.pending.0.lock().unwrap().files.retain(|name, _| !name.starts_with(folder));
    }
    pub fn flush(&self) {
        let (lock, wake) = &*self.pending;
        let p = lock.lock().unwrap();
        let _ = wake.wait_timeout_while(p, Duration::from_secs(3), |p| p.writing || !p.files.is_empty());
    }
}
