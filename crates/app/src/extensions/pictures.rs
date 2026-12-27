//! The pictures of extensions. Only what a running command draws, or a listed extension shows, is ever read or fetched.

use crate::App;
use ajar_platform::Platform;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

const MOST: u64 = 20 << 20;
/// All that is kept of what came from the network.
const KEPT: usize = 48 << 20;

#[derive(Default)]
pub(super) struct Pictures(Mutex<HashMap<String, Arc<Vec<u8>>>>);
impl Pictures {
    pub fn forget(&self) {
        self.0.lock().unwrap().clear();
    }
    fn get(&self, p: &dyn Platform, url: &str) -> Option<Vec<u8>> {
        if let Some(known) = self.0.lock().unwrap().get(url) {
            return Some(known.to_vec());
        }
        let bytes = p.fetch_file(url, MOST, &AtomicBool::new(false)).ok()?;
        let mut all = self.0.lock().unwrap();
        if all.values().map(|b| b.len()).sum::<usize>() + bytes.len() > KEPT {
            all.clear();
        }
        all.insert(url.into(), Arc::new(bytes.clone()));
        Some(bytes)
    }
}
fn read(path: &Path) -> Option<Vec<u8>> {
    let size = std::fs::metadata(path).ok().filter(|m| m.is_file())?.len();
    (size <= MOST).then(|| std::fs::read(path).ok()).flatten()
}

impl App {
    /// `ext:` and what the extension named, `ext-icon:` and a command, or `ext-store:` and an address of the store.
    /// The outer None is a key of someone else's.
    pub(crate) fn extension_picture(&self, key: &str, pixels: u32) -> Option<Option<Vec<u8>>> {
        if let Some(command) = key.strip_prefix("ext-icon:") {
            let (id, name) = command.split('?').next()?.split_once('/')?;
            let file = self.with_state(|c| c.extensions.installed.get(id)?.icon_file(Some(name).filter(|n| !n.is_empty()), c.look().dark));
            return Some(file.and_then(|f| read(&f)));
        }
        let (source, pictures) = if let Some(url) = key.strip_prefix("ext-store:") {
            self.with_state(|c| (c.store_shows(url).then(|| url.to_owned()), c.extensions.pictures.clone()))
        } else if let Some(source) = key.strip_prefix("ext:") {
            self.with_state(|c| (c.draws_in_extension(source).then(|| source.to_owned()), c.extensions.pictures.clone()))
        } else {
            return None;
        };
        let Some(source) = source else { return Some(None) };
        let p = self.platform();
        if source.starts_with("https://") {
            return Some(pictures.get(&*p, &source));
        }
        let path = Path::new(&source);
        // A picture as it is; of any other file, the icon Windows shows for it.
        let is_picture = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ["png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "bmp", "avif"].contains(&e.to_lowercase().as_str())
        });
        Some(if is_picture { read(path) } else { p.icon(&source, pixels) })
    }
}
