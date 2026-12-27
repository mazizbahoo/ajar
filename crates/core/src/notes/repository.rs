use super::title::{first_line, is_unnamed, HEAD};
use super::{Document, Summary};
use crate::text::{fold, name_compare};
use std::collections::{BTreeSet, HashSet};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{fmt, fs, io};

#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    InvalidTitle(String),
    Unreadable(PathBuf),
    /// Not a plain file right in the notes folder.
    InvalidLocation(PathBuf),
    Io(PathBuf, String),
}
impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        f.write_str(&match self {
            Self::InvalidTitle(title) => tr!("“%@” can't be used as a note title.", title),
            Self::Unreadable(path) => tr!("The note isn't valid UTF-8. (%@)", name(path)),
            Self::InvalidLocation(path) => tr!("The note file is outside the notes folder. (%@)", path.to_string_lossy()),
            Self::Io(path, message) => tr!("Could not access %@: %@", path.to_string_lossy(), message),
        })
    }
}
type Result<T> = std::result::Result<T, Failure>;
type Recycled = std::result::Result<(), String>;

/// Lists, reads and writes the notes of one folder. Every call waits for the disk.
pub struct Repository<'a> {
    folder: PathBuf,
    recycle: Box<dyn Fn(&Path) -> Recycled + 'a>,
}
impl<'a> Repository<'a> {
    pub fn new(folder: impl Into<PathBuf>, recycle: impl Fn(&Path) -> Recycled + 'a) -> Self {
        Self { folder: folder.into(), recycle: Box::new(recycle) }
    }
    pub fn path(&self, id: &str) -> PathBuf {
        self.folder.join(id)
    }
    fn io<T>(&self, path: &Path, r: io::Result<T>) -> Result<T> {
        r.map_err(|e| Failure::Io(path.into(), e.to_string()))
    }

    /// The latest first. A file that can't be read is left out, so that it doesn't hide the others.
    pub fn list(&self) -> Result<Vec<Summary>> {
        self.io(&self.folder, fs::create_dir_all(&self.folder))?;
        let entries = self.io(&self.folder, fs::read_dir(&self.folder))?;
        let mut all: Vec<Summary> = entries.filter_map(|e| summary(&e.ok()?.path())).collect();
        all.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then_with(|| name_compare(&a.display_title(), &b.display_title())));
        Ok(all)
    }
    pub fn load(&self, id: &str) -> Result<Document> {
        let path = self.checked(id)?;
        let bytes = self.io(&path, fs::read(&path))?;
        let source = String::from_utf8(bytes).map_err(|_| Failure::Unreadable(path))?;
        Ok(Document { id: id.into(), source })
    }
    /// The list, and the note that was wanted or else the first. An empty folder has none.
    pub fn open(&self, wanted: Option<&str>) -> Result<(Vec<Summary>, Option<Document>)> {
        let all = self.list()?;
        let id = wanted.filter(|w| all.iter().any(|s| s.id == *w)).or(all.first().map(|s| &*s.id));
        let document = id.map(|id| self.load(id)).transpose()?;
        Ok((all, document))
    }
    pub fn create(&self, title: &str, source: &str) -> Result<Document> {
        let base = valid_title(title)?;
        let path = self.claim(&base, None, |path| {
            fs::File::create_new(path)?;
            replace(path, source)
        })?;
        Ok(Document { id: path.file_name().unwrap_or_default().to_string_lossy().into_owned(), source: source.into() })
    }
    /// Beside the notes that are here, never over them. One whose title can't be a file's is left out.
    pub fn import(&self, notes: &[(String, String)]) -> Result<usize> {
        let usable = notes.iter().filter(|n| valid_title(&n.0).is_ok());
        usable.map(|(title, source)| self.create(title, source)).try_fold(0, |n, made| made.map(|_| n + 1))
    }
    // ---- For syncing, where nothing may make the folder but `create`

    /// Every note there is. One that can't be read fails them all, as it would look deleted.
    pub fn sources(&self) -> Result<Vec<(String, String)>> {
        self.io(&self.folder, fs::metadata(&self.folder))?;
        self.list()?.into_iter().map(|s| Ok((s.id.clone(), self.load(&s.id)?.source))).collect()
    }
    /// The same, with the names of those that are no text apart. One that is only locked still fails them all.
    pub fn readable(&self) -> Result<(Vec<(String, String)>, BTreeSet<String>)> {
        self.io(&self.folder, fs::metadata(&self.folder))?;
        let (mut notes, mut not_text) = (vec![], BTreeSet::new());
        for s in self.list()? {
            match self.load(&s.id) {
                Ok(note) => notes.push((s.id, note.source)),
                Err(Failure::Unreadable(_)) => drop(not_text.insert(s.id)),
                Err(e) => return Err(e),
            }
        }
        Ok((notes, not_text))
    }
    /// Another PC's copy of the name comes; this one goes on as `Plan (This PC).md`.
    pub fn set_aside(&self, id: &str) -> Result<String> {
        self.rename(id, &tr!("%@ (This PC)", crate::sync::conflict_stem(id)))
    }
    /// Writes these and recycles those that are still there.
    pub fn apply(&self, notes: &[(String, String)], recycled: &[String]) -> Result<()> {
        notes.iter().try_for_each(|(id, source)| self.save(id, source))?;
        recycled.iter().filter(|id| self.path(id).exists()).try_for_each(|id| self.recycle(id))
    }

    pub fn save(&self, id: &str, source: &str) -> Result<()> {
        let path = self.checked(id)?;
        self.io(&path, replace(&path, source))
    }
    /// A change of case or accents alone is a rename too.
    pub fn rename(&self, id: &str, title: &str) -> Result<String> {
        let from = self.checked(id)?;
        let base = valid_title(title)?;
        if format!("{base}.md") == id {
            return Ok(id.into());
        }
        let to = self.claim(&base, Some(id), |to| fs::rename(&from, to))?;
        Ok(to.file_name().unwrap_or_default().to_string_lossy().into_owned())
    }
    pub fn recycle(&self, id: &str) -> Result<()> {
        let path = self.checked(id)?;
        (self.recycle)(&path).map_err(|e| Failure::Io(path, e))
    }

    /// The first free name: `Plan.md`, then `Plan 2.md`. A note is never in its own way.
    fn claim(&self, base: &str, renaming: Option<&str>, take: impl Fn(&Path) -> io::Result<()>) -> Result<PathBuf> {
        let others: HashSet<String> = self.list()?.iter().filter(|s| Some(&*s.id) != renaming).map(|s| fold(&s.id)).collect();
        for n in 1.. {
            let name = if n == 1 { format!("{base}.md") } else { format!("{base} {n}.md") };
            let (path, folded) = (self.path(&name), fold(&name));
            let is_own = renaming.is_some_and(|id| fold(id) == folded);
            if others.contains(&folded) || (!is_own && path.symlink_metadata().is_ok()) {
                continue;
            }
            match take(&path) {
                // Someone was quicker.
                Err(e) if e.kind() == ErrorKind::AlreadyExists && !is_own => {}
                done => return self.io(&path, done).map(|()| path),
            }
        }
        unreachable!("one name is always free")
    }
    /// Only a file of its own right in the folder: a link could lead anywhere.
    fn checked(&self, id: &str) -> Result<PathBuf> {
        let path = self.path(id);
        let is_name = !id.contains(['/', '\\', ':', '\0']) && is_markdown(Path::new(id));
        if !is_name || path.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return Err(Failure::InvalidLocation(path));
        }
        Ok(path)
    }
}
fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
}
#[cfg(windows)]
fn is_hidden(meta: &fs::Metadata) -> bool {
    std::os::windows::fs::MetadataExt::file_attributes(meta) & 2 != 0
}
#[cfg(not(windows))]
fn is_hidden(_: &fs::Metadata) -> bool {
    false
}
fn summary(path: &Path) -> Option<Summary> {
    let meta = path.symlink_metadata().ok()?;
    let id = path.file_name()?.to_str()?.to_owned();
    if !is_markdown(path) || !meta.is_file() || id.starts_with('.') || is_hidden(&meta) {
        return None;
    }
    let title = path.file_stem()?.to_str()?.to_owned();
    // Only a note without a name costs a look inside.
    let first_line = if is_unnamed(&title) { head(path).as_deref().and_then(first_line) } else { None };
    Some(Summary { id, title, first_line, modified_at: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH) })
}
fn head(path: &Path) -> Option<String> {
    let mut bytes = Vec::with_capacity(HEAD);
    fs::File::open(path).ok()?.take(HEAD as u64).read_to_end(&mut bytes).ok()?;
    match std::str::from_utf8(&bytes) {
        Ok(_) => {}
        // The cut may go through a letter.
        Err(e) if e.error_len().is_none() => bytes.truncate(e.valid_up_to()),
        Err(_) => return None,
    }
    String::from_utf8(bytes).ok()
}
/// Goes to a file beside it first, so a crash leaves the old note whole.
fn replace(path: &Path, source: &str) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let part = path.with_file_name(format!(".{name}.part"));
    fs::write(&part, source).and_then(|()| fs::rename(&part, path)).inspect_err(|_| drop(fs::remove_file(&part)))
}
/// What Windows can keep a file under.
fn valid_title(raw: &str) -> Result<String> {
    let mut title = raw.trim();
    if title.len() >= 3 && title.is_char_boundary(title.len() - 3) && title[title.len() - 3..].eq_ignore_ascii_case(".md") {
        title = title[..title.len() - 3].trim();
    }
    let device = title.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let is_device = matches!(&*device, "CON" | "PRN" | "AUX" | "NUL")
        || (device.len() == 4 && (device.starts_with("COM") || device.starts_with("LPT")) && device.ends_with(|c: char| c.is_ascii_digit()));
    let is_bad = |c: char| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
    if title.is_empty() || title.starts_with('.') || title.contains(is_bad) || is_device {
        return Err(Failure::InvalidTitle(raw.into()));
    }
    Ok(title.into())
}
