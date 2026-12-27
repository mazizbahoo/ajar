//! The pictures of extensions. Only what a running command draws, or a listed extension shows, is ever read or fetched.

use crate::{App, Core};
use ajar_core::extensions::library::asset;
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

/// Only what lies on a drive of this PC. A path to another one, as anyone's text can hold, would have Windows sign in there.
fn on_this_pc(path: String) -> Option<String> {
    let is_slash = |b: Option<&u8>| matches!(b, Some(b'/' | b'\\'));
    let bytes = path.as_bytes();
    (Path::new(&path).is_absolute() && !(is_slash(bytes.first()) && is_slash(bytes.get(1)))).then_some(path)
}

impl Core {
    /// The file behind what a text names: an address of one, a path, or a picture among the extension's own.
    fn extension_file(&self, source: &str) -> Option<String> {
        if Path::new(source).is_absolute() {
            return on_this_pc(source.into());
        }
        let plain = source.split(['?', '#']).next().and_then(ajar_core::deeplink::decoded)?;
        if let Some(path) = plain.strip_prefix("file://") {
            // `/C:/…` is how an address writes a drive.
            let is_drive = path.as_bytes().get(2) == Some(&b':');
            return on_this_pc(if is_drive { path[1..].into() } else { path.into() });
        }
        let assets = self.extensions.installed.get(&self.shown_extension()?.command.extension)?.assets();
        Some(asset(&assets, plain.trim_start_matches("./"), self.look().dark)?.to_string_lossy().into_owned())
    }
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
            self.with_state(|c| {
                let source = c.draws_in_extension(source).then(|| match source.contains("://") && !source.starts_with("file:") {
                    true => Some(source.to_owned()),
                    false => c.extension_file(source),
                });
                (source.flatten(), c.extensions.pictures.clone())
            })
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
