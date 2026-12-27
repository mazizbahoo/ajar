//! The folder of snippet files. Every change to it goes through one lock per folder, and a file someone
//! else has written since it was read is never written over.

use super::markdown::{self, slug};
use super::{Revision, Snippet, Stored};
use crate::text::fold;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

static LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Default::default);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Conflict { path: PathBuf, expected: Revision, actual: Revision },
    NotFound(PathBuf),
    Outside(PathBuf),
    Io { path: PathBuf, message: String },
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        f.write_str(&match self {
            Self::Conflict { path, .. } => {
                tr!("The snippet changed on disk. Reload it before saving or deleting. (%@)", name(path))
            }
            Self::NotFound(path) => tr!("The snippet file no longer exists. (%@)", name(path)),
            Self::Outside(path) => tr!("The snippet file is outside the snippets folder. (%@)", path.to_string_lossy()),
            Self::Io { path, message } => tr!("Could not access %@: %@", path.to_string_lossy(), message),
        })
    }
}
type Result<T> = std::result::Result<T, Failure>;

/// A file that is there and can't be read as a snippet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub path: PathBuf,
    pub message: String,
}
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Library {
    /// By name.
    pub snippets: Vec<Stored>,
    pub issues: Vec<Issue>,
}
impl Library {
    /// Every file there is: one that can't be read is being edited, not deleted.
    pub fn ids(&self) -> HashSet<PathBuf> {
        self.snippets.iter().map(|s| &s.path).chain(self.issues.iter().map(|i| &i.path)).cloned().collect()
    }
    pub fn sort(&mut self) {
        self.snippets.sort_by_cached_key(|s| (fold(&s.snippet.name), s.path.clone()));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Save,
    Delete,
}
type Hook = Arc<dyn Fn(Change, &Path) + Send + Sync>;

#[derive(Clone)]
pub struct Repository {
    pub folder: PathBuf,
    lock: Arc<Mutex<()>>,
    /// Tests write a file here, in the last moment before it is checked.
    before_check: Option<Hook>,
}
impl Repository {
    pub fn new(folder: &Path) -> Self {
        let lock = LOCKS.lock().unwrap().entry(identity(folder)).or_default().clone();
        Self { folder: folder.into(), lock, before_check: None }
    }
    pub fn with_hook(folder: &Path, hook: Hook) -> Self {
        Self { before_check: Some(hook), ..Self::new(folder) }
    }

    pub fn load(&self) -> Result<Library> {
        let _held = self.lock.lock().unwrap();
        self.read_all()
    }
    fn read_all(&self) -> Result<Library> {
        std::fs::create_dir_all(&self.folder).map_err(at(&self.folder))?;
        let mut library = Library::default();
        for path in self.markdown_files()? {
            let read = std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|content| Ok((markdown::parse(&content, &path).map_err(|e| e.0)?, Revision::of(&content))));
            match read {
                Ok((snippet, revision)) => library.snippets.push(Stored { path, snippet, revision }),
                Err(message) => library.issues.push(Issue { path, message }),
            }
        }
        library.sort();
        Ok(library)
    }
    fn markdown_files(&self) -> Result<Vec<PathBuf>> {
        let entries = std::fs::read_dir(&self.folder).map_err(at(&self.folder))?;
        let is_ours = |p: &PathBuf| {
            let hidden = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
            // Follows a link, and leaves out a folder that has such a name.
            !hidden && is_markdown(p) && p.is_file()
        };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).filter(is_ours).collect();
        files.sort();
        Ok(files)
    }

    pub fn create(&self, snippet: &Snippet) -> Result<Stored> {
        let _held = self.lock.lock().unwrap();
        std::fs::create_dir_all(&self.folder).map_err(at(&self.folder))?;
        self.create_held(snippet)
    }
    fn create_held(&self, snippet: &Snippet) -> Result<Stored> {
        let (content, base) = (markdown::serialize(snippet), slug(&snippet.name));
        for n in 1.. {
            let path = self.folder.join(if n == 1 { format!("{base}.md") } else { format!("{base}-{n}.md") });
            // Takes the name first, so no other program's file can be written over.
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists || path.exists() => continue,
                taken => taken.map_err(at(&path))?,
            };
            if let Err(e) = write_whole(&path, content.as_bytes()) {
                let _ = std::fs::remove_file(&path);
                return Err(at(&path)(e));
            }
            return Ok(Stored { path, snippet: snippet.clone(), revision: Revision::of(&content) });
        }
        unreachable!("there is always another number")
    }

    /// Adds what the folder does not hold yet, all of it or nothing.
    pub fn import(&self, snippets: &[Snippet]) -> Result<Vec<Stored>> {
        let _held = self.lock.lock().unwrap();
        let key = |s: &Snippet| (s.name.clone(), s.text.clone(), s.keyword.clone());
        let mut seen: HashSet<_> = self.read_all()?.snippets.iter().map(|s| key(&s.snippet)).collect();
        let mut made: Vec<Stored> = vec![];
        for snippet in snippets {
            if !seen.insert(key(snippet)) {
                continue;
            }
            match self.create_held(snippet) {
                Ok(s) => made.push(s),
                Err(e) => {
                    made.iter().for_each(|s| drop(std::fs::remove_file(&s.path)));
                    return Err(e);
                }
            }
        }
        Ok(made)
    }

    pub fn save(&self, snippet: &Snippet, path: &Path, expected: Revision) -> Result<Stored> {
        let _held = self.lock.lock().unwrap();
        self.check(Change::Save, path, expected)?;
        let content = markdown::serialize(snippet);
        write_whole(path, content.as_bytes()).map_err(at(path))?;
        Ok(Stored { path: path.into(), snippet: snippet.clone(), revision: Revision::of(&content) })
    }
    pub fn delete(&self, path: &Path, expected: Revision) -> Result<()> {
        let _held = self.lock.lock().unwrap();
        self.check(Change::Delete, path, expected)?;
        std::fs::remove_file(path).map_err(at(path))
    }
    fn check(&self, change: Change, path: &Path, expected: Revision) -> Result<()> {
        self.belongs(path)?;
        if let Some(hook) = &self.before_check {
            hook(change, path);
        }
        if !path.exists() {
            return Err(Failure::NotFound(path.into()));
        }
        let actual = Revision::of(&std::fs::read_to_string(path).map_err(at(path))?);
        if actual != expected {
            return Err(Failure::Conflict { path: path.into(), expected, actual });
        }
        Ok(())
    }
    fn belongs(&self, path: &Path) -> Result<()> {
        let same = path.parent().is_some_and(|p| identity(p) == identity(&self.folder));
        if same && is_markdown(path) {
            Ok(())
        } else {
            Err(Failure::Outside(path.into()))
        }
    }

    // ---- For syncing, where a snippet is known by its file name alone

    pub fn files(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        let _held = self.lock.lock().unwrap();
        let read = |p: PathBuf| {
            let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
            Ok((name, std::fs::read(&p).map_err(at(&p))?))
        };
        self.markdown_files()?.into_iter().map(read).collect()
    }
    pub fn write(&self, name: &str, contents: &[u8]) -> Result<()> {
        let _held = self.lock.lock().unwrap();
        let path = self.folder.join(name);
        std::fs::create_dir_all(&self.folder).map_err(at(&self.folder))?;
        self.belongs(&path)?;
        write_whole(&path, contents).map_err(at(&path))
    }
    /// Another PC deleted it, so here it goes to the Recycle Bin rather than for good.
    pub fn recycle(&self, name: &str, recycle: impl FnOnce(&Path) -> std::result::Result<(), String>) -> Result<()> {
        let _held = self.lock.lock().unwrap();
        let path = self.folder.join(name);
        self.belongs(&path)?;
        if !path.exists() {
            return Ok(());
        }
        recycle(&path).map_err(|message| Failure::Io { path: path.clone(), message })
    }
    /// Moves a file to the next free name beside it, so that another one can have its name.
    pub fn set_aside(&self, name: &str) -> Result<()> {
        let _held = self.lock.lock().unwrap();
        let path = self.folder.join(name);
        self.belongs(&path)?;
        let base = crate::sync::conflict_stem(name);
        let free = (2..).map(|n| self.folder.join(format!("{base}-{n}.md"))).find(|p| !p.exists()).expect("there is always another number");
        std::fs::rename(&path, free).map_err(at(&path))
    }
}

fn at(path: &Path) -> impl Fn(io::Error) -> Failure + '_ {
    move |e| Failure::Io { path: path.into(), message: e.to_string() }
}
fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"))
}
/// The folder itself, however it is reached. Part of it may not be there yet.
fn identity(folder: &Path) -> PathBuf {
    let there = folder.ancestors().find_map(|a| Some((a, a.canonicalize().ok()?)));
    match there {
        Some((ancestor, real)) => real.join(folder.strip_prefix(ancestor).unwrap_or(Path::new(""))),
        None => folder.into(),
    }
}
/// Nobody ever reads half of it. A link stays a link to the file it names.
fn write_whole(path: &Path, contents: &[u8]) -> io::Result<()> {
    let path = if path.is_symlink() { path.canonicalize()? } else { path.to_owned() };
    let part = path.with_file_name(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let done = std::fs::write(&part, contents).and_then(|()| std::fs::rename(&part, &path));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}
