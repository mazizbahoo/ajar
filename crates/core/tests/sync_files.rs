//! Libraries of files in a real folder: the original's file cases.
#![cfg(unix)]

use ajar_core::sync::*;
use ajar_core::{notes, snippets};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A library of either kind, kept by its own repository.
struct Shelf {
    id: SourceId,
    folder: Rc<RefCell<PathBuf>>,
    bin: PathBuf,
    /// Names that can't be moved out of the way.
    stuck: Vec<String>,
    /// The folder another one is chosen for, while the files are listed or while one is set aside.
    moves: Option<(PathBuf, bool)>,
    may_create: bool,
}
impl Shelf {
    fn new(id: SourceId, root: &Path) -> Self {
        let folder = root.join("Library");
        std::fs::create_dir_all(&folder).unwrap();
        let bin = root.join("Bin");
        std::fs::create_dir_all(&bin).unwrap();
        Self { id, folder: Rc::new(RefCell::new(folder)), bin, stuck: vec![], moves: None, may_create: false }
    }
    fn recycle(&self, path: &Path) -> Result<(), String> {
        std::fs::rename(path, self.bin.join(path.file_name().unwrap())).map_err(|e| e.to_string())
    }
    fn notes(&self) -> notes::Repository<'_> {
        notes::Repository::new(self.folder(), |p: &Path| self.recycle(p))
    }
    fn snippets(&self) -> snippets::repository::Repository {
        snippets::repository::Repository::new(&self.folder())
    }
}
impl FileStore for Shelf {
    fn id(&self) -> SourceId {
        self.id
    }
    fn folder(&self) -> PathBuf {
        self.folder.borrow().clone()
    }
    fn identity(&self, folder: &Path) -> Option<String> {
        std::fs::metadata(folder).ok().map(|m| format!("{}:{}", m.dev(), m.ino()))
    }
    fn files(&mut self, state: &State) -> Option<BTreeMap<String, Vec<u8>>> {
        if self.may_create && !state.ledger.has_local(self.id) {
            std::fs::create_dir_all(self.folder()).unwrap();
        }
        let files = if self.id == SourceId::Notes {
            self.notes().sources().ok()?.into_iter().map(|(n, s)| (n, s.into_bytes())).collect()
        } else {
            self.snippets().files().ok()?
        };
        if let Some((to, true)) = &self.moves {
            self.folder.replace(to.clone());
        }
        Some(files)
    }
    fn file(&mut self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.folder().join(name)).ok()
    }
    fn write(&mut self, files: &BTreeMap<String, Vec<u8>>, recycle: &BTreeSet<String>) -> bool {
        if self.id == SourceId::Notes {
            let all: Vec<_> = files.iter().map(|(n, d)| (n.clone(), String::from_utf8(d.clone()).unwrap())).collect();
            return self.notes().apply(&all, &recycle.iter().cloned().collect::<Vec<_>>()).is_ok();
        }
        let r = self.snippets();
        files.iter().all(|(n, d)| r.write(n, d).is_ok()) && recycle.iter().all(|n| r.recycle(n, |p| self.recycle(p)).is_ok())
    }
    fn set_aside(&mut self, name: &str) -> bool {
        if self.stuck.iter().any(|s| s == name) {
            return false;
        }
        let done = if self.id == SourceId::Notes { self.notes().set_aside(name).is_ok() } else { self.snippets().set_aside(name).is_ok() };
        if let Some((to, false)) = &self.moves {
            self.folder.replace(to.clone());
        }
        done
    }
}

struct Desk {
    dir: tempfile::TempDir,
    id: SourceId,
    store: StateStore,
    shelf: Library<Shelf>,
}
impl Desk {
    fn new(id: SourceId) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(&dir.path().join("Sync"));
        let shelf = Library::new(Shelf::new(id, dir.path()));
        Self { dir, id, store, shelf }
    }
    fn folder(&self) -> PathBuf {
        self.dir.path().join("Library")
    }
    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.folder().join(name), text).unwrap();
    }
    fn text(&self, name: &str) -> String {
        std::fs::read_to_string(self.folder().join(name)).unwrap_or_else(|_| panic!("{name} is not there"))
    }
    fn names(&self) -> Vec<String> {
        let all = std::fs::read_dir(self.folder()).unwrap();
        let mut all: Vec<_> = all.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }
    fn library(&mut self) -> &mut Library<Shelf> {
        &mut self.shelf
    }
    fn snapshot(&mut self) -> Option<Versions> {
        self.shelf.snapshot(&mut self.store.state)
    }
    fn replace_folder(&self) {
        std::fs::rename(self.folder(), self.dir.path().join("Away")).unwrap();
        std::fs::create_dir(self.folder()).unwrap();
    }
    fn receive(&mut self, incoming: &[(&str, &str)], deleting: &[&str]) {
        let item = |key: &str, text: &str, is_deleted| {
            let item = Item { schema_version: SCHEMA, source: self.id.raw().into(), key: key.into(), modified_at: 0.0, is_deleted, holds: None, payload: text.into() };
            Arrival { name: item.record_name(), tag: version_of(format!("{key}{text}").as_bytes()), item }
        };
        let saves = incoming.iter().map(|(k, t)| item(k, t, false));
        let all = saves.chain(deleting.iter().map(|k| item(k, "", true))).collect();
        let shared = Folder::new(self.dir.path());
        let mut sources: Vec<Box<dyn Source + '_>> = vec![Box::new(&mut self.shelf)];
        let mut session = Session {
            store: &mut self.store,
            sources: &mut sources,
            folder: &shared,
            is_included: &|_| true,
            is_wanted: &|| true,
            now: &|| 0.0,
            told: &mut |_, _| {},
            is_joining: false,
        };
        assert_eq!(session.receive_all(all), Outcome::Done);
        drop(sources);
        let category = if self.id == SourceId::Notes { Category::Notes } else { Category::Snippets };
        self.store.state.ledger.join([category]);
    }
    fn waiting(&self, key: &str) -> Option<(String, Option<Vec<u8>>)> {
        self.store.deferred(self.id).get(&self.id.record_name(key)).cloned()
    }
}
const BOTH: [SourceId; 2] = [SourceId::Notes, SourceId::Snippets];

#[test]
fn first_sync_keeps_both_files() {
    let long = "a".repeat(245) + ".md";
    for id in BOTH {
        for (local, incoming) in [("Short.md", "Short.md"), (&*long, &*long), ("Case.md", "case.md"), ("A.md", "B.md")] {
            let mut d = Desk::new(id);
            d.write(local, "local");
            d.receive(&[(incoming, "remote")], &[]);
            let files = d.names();
            assert_eq!(files.len(), 2, "{files:?}");
            assert!(files.iter().all(|f| is_file_name(f)));
            let saved = files.iter().find(|f| *f != incoming).unwrap();
            assert_eq!((d.text(saved), d.text(incoming)), ("local".into(), "remote".into()));
            assert!(d.store.state.deferred.is_empty());
        }
    }
}
#[test]
fn failed_preservation_defers_only_the_conflicting_arrival() {
    let mut d = Desk::new(SourceId::Notes);
    d.library().store.stuck = vec!["Plan.md".into()];
    d.write("Plan.md", "local");
    d.receive(&[("Plan.md", "remote"), ("Other.md", "new")], &[]);
    assert_eq!((d.text("Plan.md"), d.text("Other.md")), ("local".into(), "new".into()));
    assert_eq!(d.store.deferred(SourceId::Notes).len(), 1);
    assert_eq!(d.waiting("Plan.md").unwrap().1.unwrap(), b"remote");
}
#[test]
fn one_arrival_cannot_overwrite_the_copy_saved_for_another() {
    let mut d = Desk::new(SourceId::Notes);
    d.write("Plan.md", "local");
    let copy = "Plan (This PC).md";
    d.receive(&[("Plan.md", "remote"), (copy, "other")], &[]);
    assert_eq!((d.text("Plan.md"), d.text(copy)), ("remote".into(), "local".into()));
    assert_eq!(d.waiting(copy).unwrap().1.unwrap(), b"other");
}
#[test]
fn incoming_case_variants_keep_both_payloads() {
    for id in BOTH {
        for folds in [false, true] {
            let mut d = Desk::new(id);
            d.library().folds_case = folds;
            d.receive(&[("Case.md", "first"), ("case.md", "second")], &[]);
            assert_eq!(d.text("Case.md"), "first");
            if folds {
                assert_eq!(d.names(), ["Case.md"]);
                assert_eq!(d.waiting("case.md").unwrap().1.unwrap(), b"second");
            } else {
                assert_eq!(d.text("case.md"), "second");
                assert!(d.store.state.deferred.is_empty());
            }
        }
    }
}
#[test]
fn deleting_the_last_synced_note_cannot_recycle_a_replacement() {
    let mut d = Desk::new(SourceId::Notes);
    d.receive(&[("Work.md", "synced")], &[]);
    d.replace_folder();
    d.write("Work.md", "unrelated");
    d.receive(&[], &["Work.md"]);
    assert_eq!(d.text("Work.md"), "unrelated");
    assert!(d.snapshot().is_none());
    assert!(d.store.state.deferred[&SourceId::Notes.record_name("Work.md")].is_deletion);
}
#[test]
fn a_case_only_rename_never_recycles_the_incoming_note() {
    for old_file_exists in [true, false] {
        for folds in [true, false] {
            let mut d = Desk::new(SourceId::Notes);
            d.library().folds_case = folds;
            d.receive(&[("Work.md", "old")], &[]);
            if !old_file_exists {
                std::fs::remove_file(d.folder().join("Work.md")).unwrap();
            }
            d.receive(&[("work.md", "new")], &["Work.md"]);
            if let Some(waiting) = d.waiting("work.md") {
                assert_eq!(waiting.1.unwrap(), b"new");
                d.receive(&[("work.md", "new")], &[]);
            }
            assert_eq!(d.text("work.md"), "new");
            assert!(d.store.state.deferred.is_empty());
        }
    }
}
#[test]
fn queued_saves_cannot_read_from_a_replacement_folder() {
    for id in BOTH {
        let mut d = Desk::new(id);
        d.write("Work.md", "original");
        let snapshot = d.snapshot().unwrap();
        d.store.state.ledger.record(&snapshot, id, 0.0, |_| false, |_| true);
        let read = |d: &mut Desk| d.shelf.payload(&d.store.state, "Work.md");
        assert_eq!(read(&mut d).unwrap(), b"original");
        d.replace_folder();
        d.write("Work.md", "unrelated");
        assert_eq!(read(&mut d), None);
        assert_eq!(d.store.state.ledger.pending()[&id.record_name("Work.md")], Pending::Save);
    }
}
#[test]
fn changing_folders_stops_the_whole_batch() {
    for during_snapshot in [true, false] {
        let mut d = Desk::new(SourceId::Notes);
        d.receive(&[("Work.md", "original")], &[]);
        d.write("Plan.md", "local");
        let next = d.dir.path().join("Next");
        std::fs::create_dir(&next).unwrap();
        std::fs::write(next.join("Work.md"), "unrelated").unwrap();
        d.library().store.moves = Some((next.clone(), during_snapshot));
        d.receive(&[("Plan.md", "incoming"), ("Work.md", "update")], &[]);
        assert_eq!(d.library().store.folder(), next);
        assert_eq!(std::fs::read_to_string(next.join("Work.md")).unwrap(), "unrelated");
        assert_eq!(std::fs::read_dir(&next).unwrap().count(), 1);
        assert!(d.store.state.deferred.is_empty());
    }
}
#[test]
fn reopening_a_moved_library_pauses_until_recovery() {
    for id in BOTH {
        for legacy in [false, true] {
            let mut d = Desk::new(id);
            d.receive(&[("First.md", "one"), ("Second.md", "two")], &[]);
            if legacy {
                d.store.state.ledger.folder_ids.clear();
            }
            d.store.save().unwrap();
            d.replace_folder();
            d.store = StateStore::open(&d.dir.path().join("Sync"));
            assert!(d.snapshot().is_none());
            d.write("New.md", "other");
            assert!(d.snapshot().is_none());
            std::fs::rename(d.folder(), d.dir.path().join("New")).unwrap();
            std::fs::rename(d.dir.path().join("Away"), d.folder()).unwrap();
            let back = d.snapshot().unwrap();
            assert_eq!(back.keys().collect::<Vec<_>>(), ["First.md", "Second.md"]);
            assert!(d.store.state.ledger.record(&back, id, 0.0, |_| false, |_| true).is_empty());
        }
    }
}
#[test]
fn a_fresh_library_allows_deleting_its_last_file_and_rejoining_after_replacement() {
    for id in BOTH {
        let mut d = Desk::new(id);
        assert_eq!(d.snapshot().unwrap(), Versions::new());
        d.receive(&[("Last.md", "last")], &[]);
        std::fs::remove_file(d.folder().join("Last.md")).unwrap();
        let empty = d.snapshot().unwrap();
        let changes = d.store.state.ledger.clone().record(&empty, id, 0.0, |_| false, |_| true);
        assert_eq!(changes, [(id.record_name("Last.md"), Pending::Delete)].into());
        d.replace_folder();
        assert!(d.snapshot().is_none());
        d.store.forget(if id == SourceId::Notes { Category::Notes } else { Category::Snippets });
        d.receive(&[("Last.md", "restored")], &[]);
        assert_eq!(d.text("Last.md"), "restored");
    }
}
#[test]
fn incoming_notes_can_initialize_only_a_new_default_folder() {
    let mut d = Desk::new(SourceId::Notes);
    std::fs::remove_dir(d.folder()).unwrap();
    let name = SourceId::Notes.record_name("Work.md");
    d.store.state.ledger.receive(&name, SourceId::Notes, "Work.md", 0.0, "tag");
    assert!(d.snapshot().is_none());
    assert!(!d.folder().exists());
    d.library().store.may_create = true;
    assert_eq!(d.snapshot().unwrap(), Versions::new());
    d.receive(&[("Work.md", "Draft")], &[]);
    assert!(d.store.state.ledger.has_local(SourceId::Notes));
    std::fs::rename(d.folder(), d.dir.path().join("Away")).unwrap();
    assert!(d.snapshot().is_none());
    assert!(!d.folder().exists());
    std::fs::create_dir(d.folder()).unwrap();
    assert!(d.snapshot().is_none());
}
