//! Folders on this computer, for file search.

use ajar_core::files::crawl::{Disk, Found};
use ajar_core::files::{join, name_of, parent};
use std::path::Path;

pub struct LocalDisk;

/// With `/` throughout and without the prefix Windows puts on a resolved path.
pub fn slashed(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    if !cfg!(windows) {
        return Some(path.into());
    }
    let path = path.replace('\\', "/");
    Some(match path.strip_prefix("//?/UNC/") {
        Some(rest) => format!("//{rest}"),
        None => path.strip_prefix("//?/").map_or(path.clone(), str::to_owned),
    })
}

impl Disk for LocalDisk {
    fn list(&self, folder: &str, each: &mut dyn FnMut(&str, Found)) -> bool {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return false;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            // Windows hands all of this over with the listing; no file is opened.
            let (Some(name), Ok(meta)) = (name.to_str(), entry.metadata()) else { continue };
            let since = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            each(
                name,
                Found {
                    is_directory: meta.is_dir(),
                    is_hidden: is_hidden(&meta),
                    modified: since.map_or(0, |d| d.as_secs().min(u32::MAX as u64) as u32),
                },
            );
        }
        true
    }
    fn place(&self, path: &str) -> Option<(String, bool)> {
        let meta = std::fs::metadata(path).ok()?;
        let is_link = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink());
        let real = if is_link {
            join(&slashed(&std::fs::canonicalize(parent(path)).ok()?)?, name_of(path))
        } else {
            slashed(&std::fs::canonicalize(path).ok()?)?
        };
        Some((real, meta.is_dir()))
    }
}
#[cfg(windows)]
fn is_hidden(meta: &std::fs::Metadata) -> bool {
    std::os::windows::fs::MetadataExt::file_attributes(meta) & 2 != 0
}
#[cfg(not(windows))]
fn is_hidden(_: &std::fs::Metadata) -> bool {
    false
}
