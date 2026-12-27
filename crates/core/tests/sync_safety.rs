//! What folder sync must never do: lose something someone wrote.

use ajar_core::notes;
use ajar_core::sync::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// What happens on this PC at one moment of a run.
type Moment = Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

struct Shelf {
    folder: PathBuf,
    bin: PathBuf,
    /// Run right before the next write.
    meanwhile: Moment,
    fails: Rc<Cell<bool>>,
}
impl Shelf {
    fn notes(&self) -> notes::Repository<'_> {
        notes::Repository::new(self.folder.clone(), |p: &Path| {
            std::fs::rename(p, self.bin.join(p.file_name().unwrap())).map_err(|e| e.to_string())
        })
    }
}
impl FileStore for Shelf {
    fn id(&self) -> SourceId {
        SourceId::Notes
    }
    fn folder(&self) -> PathBuf {
        self.folder.clone()
    }
    fn identity(&self, folder: &Path) -> Option<String> {
        folder.exists().then(|| folder.to_string_lossy().into_owned())
    }
    fn files(&mut self, _: &State) -> Option<BTreeMap<String, Vec<u8>>> {
        Some(self.notes().readable().ok()?.0.into_iter().map(|(n, s)| (n, s.into_bytes())).collect())
    }
    fn unreadable(&mut self) -> BTreeSet<String> {
        self.notes().readable().map(|r| r.1).unwrap_or_default()
    }
    fn file(&mut self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.folder.join(name)).ok()
    }
    fn write(&mut self, files: &BTreeMap<String, Vec<u8>>, recycle: &BTreeSet<String>) -> bool {
        if self.fails.get() {
            return false;
        }
        let all: Vec<_> = files.iter().map(|(n, d)| (n.clone(), String::from_utf8(d.clone()).unwrap())).collect();
        self.notes().apply(&all, &recycle.iter().cloned().collect::<Vec<_>>()).is_ok()
    }
    fn set_aside(&mut self, name: &str) -> bool {
        self.notes().set_aside(name).is_ok()
    }
}
struct Pc {
    dir: tempfile::TempDir,
    store: StateStore,
    clock: Rc<Cell<f64>>,
    /// How far this PC's clock is off.
    skew: f64,
    shared: PathBuf,
    meanwhile: Moment,
    fails: Rc<Cell<bool>>,
    off: bool,
}
impl Pc {
    fn new(shared: &Path, clock: &Rc<Cell<f64>>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        ["Notes", "Bin"].iter().for_each(|n| std::fs::create_dir(dir.path().join(n)).unwrap());
        let store = StateStore::open(&dir.path().join("Sync"));
        Self { dir, store, clock: clock.clone(), skew: 0.0, shared: shared.into(), meanwhile: Moment::default(), fails: Rc::default(), off: false }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join("Notes").join(name)
    }
    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.path(name), text).unwrap();
        // A file's time comes from the same clock as everything else here.
        let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs_f64(self.clock.get() + self.skew);
        std::fs::File::options().write(true).open(self.path(name)).unwrap().set_modified(at).unwrap();
    }
    fn text(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.path(name)).ok()
    }
    fn texts(&self) -> BTreeSet<String> {
        let all = std::fs::read_dir(self.dir.path().join("Notes")).unwrap();
        all.map(|e| String::from_utf8_lossy(&std::fs::read(e.unwrap().path()).unwrap()).into_owned()).collect()
    }
    fn sync(&mut self) -> Outcome {
        self.clock.set(self.clock.get() + 60.0);
        let now = self.clock.get() + self.skew;
        let shelf = Shelf {
            folder: self.dir.path().join("Notes"),
            bin: self.dir.path().join("Bin"),
            meanwhile: self.meanwhile.clone(),
            fails: self.fails.clone(),
        };
        let device = DeviceSource { computer: "PC".into(), version: "1".into(), now };
        let (folder, meanwhile, off) = (Folder::new(&self.shared), shelf.meanwhile.clone(), self.off);
        let mut sources: Vec<Box<dyn Source>> = vec![Box::new(device), Box::new(Library::new(shelf))];
        let outcome = Session {
            store: &mut self.store,
            sources: &mut sources,
            folder: &folder,
            is_included: &|c| !(off && c == Category::Notes),
            is_wanted: &|| true,
            now: &|| now,
            // It says it is at work once something arrived and before anything is applied.
            told: &mut |_, _| {
                if let Some(run) = meanwhile.borrow_mut().take() {
                    run();
                }
            },
            is_joining: false,
        }
        .run(None, false);
        self.store = StateStore::open(&self.dir.path().join("Sync"));
        outcome
    }
}
struct Two {
    shared: tempfile::TempDir,
    a: Pc,
    b: Pc,
}
fn two() -> Two {
    let shared = tempfile::tempdir().unwrap();
    let clock = Rc::new(Cell::new(1_000_000.0));
    let (a, b) = (Pc::new(shared.path(), &clock), Pc::new(shared.path(), &clock));
    let mut t = Two { shared, a, b };
    t.settle();
    t
}
impl Two {
    fn settle(&mut self) {
        for _ in 0..3 {
            assert_eq!(self.a.sync(), Outcome::Done);
            assert_eq!(self.b.sync(), Outcome::Done);
        }
    }
    fn items(&self) -> PathBuf {
        self.shared.path().join("Ajar Sync/Items")
    }
    fn file(&self, name: &str) -> PathBuf {
        self.items().join(SourceId::Notes.record_name(name) + ".item")
    }
}
fn texts(all: &[&str]) -> BTreeSet<String> {
    all.iter().map(|t| t.to_string()).collect()
}

#[test]
fn two_new_notes_of_one_name_are_both_kept() {
    let mut t = two();
    t.a.write("Untitled.md", "written on a");
    t.b.write("Untitled.md", "written on b");
    t.settle();
    for pc in [&t.a, &t.b] {
        assert_eq!(pc.texts(), texts(&["written on a", "written on b"]));
    }
}
#[test]
fn the_loser_of_a_conflict_copy_stays_as_a_note_of_its_own() {
    for is_later in [true, false] {
        let mut t = two();
        t.a.write("Plan.md", "first");
        t.settle();
        let time = if is_later { 2_000_000.0 } else { 5.0 };
        let head = format!("{{\"schemaVersion\":1,\"source\":\"notes\",\"key\":\"Plan.md\",\"modifiedAt\":{time}}}\nthe copy");
        std::fs::write(t.items().join(SourceId::Notes.record_name("Plan.md") + " (Bo's PC).item"), head).unwrap();
        t.settle();
        for pc in [&t.a, &t.b] {
            assert_eq!(pc.texts(), texts(&["first", "the copy"]));
            assert_eq!(pc.text("Plan.md").unwrap(), if is_later { "the copy" } else { "first" });
        }
        assert_eq!(std::fs::read_dir(t.items()).unwrap().count(), 4);
    }
}
#[test]
fn an_edit_made_during_a_run_is_not_written_over() {
    let mut t = two();
    t.a.write("Plan.md", "first");
    t.settle();
    t.a.write("Plan.md", "from a");
    t.a.sync();
    let path = t.b.path("Plan.md");
    t.b.meanwhile.replace(Some(Box::new(move || std::fs::write(path, "typed just now").unwrap())));
    t.b.sync();
    assert!(t.b.meanwhile.borrow().is_none());
    assert_eq!(t.b.text("Plan.md").unwrap(), "typed just now");
}
#[test]
fn an_edit_is_seen_even_when_a_category_joins_in_the_same_run() {
    let mut t = two();
    t.a.write("Plan.md", "first");
    t.settle();
    t.a.write("Plan.md", "from a");
    t.a.sync();
    t.b.write("Plan.md", "later on b");
    // As if another kind of item had just been ticked.
    t.b.store.state.ledger.forget(Category::Quicklinks);
    t.b.store.save().unwrap();
    t.settle();
    assert_eq!((t.a.text("Plan.md").unwrap(), t.b.text("Plan.md").unwrap()), ("later on b".into(), "later on b".into()));
}
#[test]
fn an_edit_made_while_the_folder_was_away_keeps_the_time_it_was_made() {
    for app_ran in [true, false] {
        let mut t = two();
        t.a.write("Plan.md", "first");
        t.settle();
        t.a.write("Plan.md", "monday");
        let there = std::mem::replace(&mut t.a.shared, t.shared.path().join("nowhere"));
        if app_ran {
            assert_eq!(t.a.sync(), Outcome::Offline(Problem::Missing));
        }
        t.b.clock.set(t.b.clock.get() + 1000.0);
        t.b.write("Plan.md", "tuesday");
        t.b.sync();
        t.a.shared = there;
        t.settle();
        assert_eq!((t.a.text("Plan.md").unwrap(), t.b.text("Plan.md").unwrap()), ("tuesday".into(), "tuesday".into()));
    }
}
#[test]
fn a_file_that_is_not_whole_yet_waits_and_the_rest_goes_on() {
    let mut t = two();
    t.a.write("Plan.md", "first");
    t.settle();
    t.a.write("Plan.md", "a much longer second version");
    t.a.sync();
    let whole = std::fs::read(t.file("Plan.md")).unwrap();
    std::fs::write(t.file("Plan.md"), &whole[..whole.len() - 8]).unwrap();
    t.b.write("Other.md", "from b");
    assert_eq!(t.b.sync(), Outcome::Offline(Problem::Busy));
    assert_eq!(t.b.text("Plan.md").unwrap(), "first");
    assert!(t.file("Other.md").exists());
    std::fs::write(t.file("Plan.md"), &whole).unwrap();
    t.settle();
    assert_eq!(t.b.text("Plan.md").unwrap(), "a much longer second version");
}
#[cfg(unix)]
#[test]
fn a_conflict_copy_never_replaces_an_item_that_cannot_be_read_now() {
    let mut t = two();
    t.a.write("Plan.md", "first");
    t.settle();
    let (file, copy) = (t.file("Plan.md"), t.items().join(SourceId::Notes.record_name("Plan.md") + "-LAPTOP.item"));
    let whole = std::fs::read(&file).unwrap();
    std::fs::write(&copy, "{\"schemaVersion\":1,\"source\":\"notes\",\"key\":\"Plan.md\",\"modifiedAt\":2000000.0}\nthe copy").unwrap();
    // Nothing reads a folder as a file, whoever asks.
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert_eq!(t.a.sync(), Outcome::Offline(Problem::Busy));
    assert!(copy.exists() && file.is_dir());
    std::fs::remove_dir(&file).unwrap();
    std::fs::write(&file, whole).unwrap();
    t.settle();
    assert_eq!(t.b.texts(), texts(&["first", "the copy"]));
}
#[test]
fn an_edit_wins_over_the_version_it_was_made_from_whatever_the_clocks_say() {
    let mut t = two();
    t.b.skew = 300.0;
    t.b.write("Plan.md", "first");
    t.settle();
    t.a.write("Plan.md", "edited on a");
    // The sync tool touched the file, so it is read again.
    t.a.store.state.seen.clear();
    t.a.store.save().unwrap();
    t.a.sync();
    assert_eq!(t.a.text("Plan.md").unwrap(), "edited on a");
    t.settle();
    assert_eq!(t.b.text("Plan.md").unwrap(), "edited on a");
}
#[test]
fn what_could_not_be_kept_for_later_is_read_again() {
    let mut t = two();
    t.a.write("Plan.md", "first");
    t.settle();
    t.a.write("Plan.md", "second");
    t.a.sync();
    t.b.fails.set(true);
    t.b.sync();
    assert_eq!(t.b.store.state.deferred.len(), 1);
    // Lost to a full disk or a crash.
    std::fs::remove_dir_all(t.b.dir.path().join("Sync/Deferred")).unwrap();
    t.b.fails.set(false);
    t.settle();
    assert_eq!(t.b.text("Plan.md").unwrap(), "second");
    assert!(t.b.store.state.deferred.is_empty());
}
#[test]
fn an_edit_of_a_note_whose_arrival_waits_is_not_written_over() {
    let mut t = two();
    t.a.write("Plan.md", "first");
    t.settle();
    t.a.write("Plan.md", "second");
    t.a.sync();
    t.b.fails.set(true);
    t.b.sync();
    t.b.write("Plan.md", "typed on b");
    t.b.fails.set(false);
    t.settle();
    assert_eq!((t.a.text("Plan.md").unwrap(), t.b.text("Plan.md").unwrap()), ("typed on b".into(), "typed on b".into()));
}
#[test]
fn a_source_that_is_not_ours_never_names_a_place_on_the_disk() {
    let mut t = two();
    let outside = t.shared.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    for source in ["../../outside/x", "/tmp/x", "\\\\host\\share\\x"] {
        let source = source.replace('\\', "\\\\");
        let text = format!("{{\"schemaVersion\":1,\"source\":\"{source}\",\"key\":\"k\",\"modifiedAt\":1.0}}\nx");
        std::fs::write(t.items().join("notes.evil.item"), text).unwrap();
        assert_eq!(t.a.sync(), Outcome::Done);
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
        assert_eq!(std::fs::read_dir(t.items()).unwrap().count(), 3);
    }
}
#[test]
fn a_note_that_is_no_text_neither_stops_the_others_nor_looks_deleted() {
    let mut t = two();
    t.a.write("Known.md", "known");
    t.settle();
    std::fs::write(t.a.path("Known.md"), [0xff, 0xfe, 0x00]).unwrap();
    std::fs::write(t.a.path("Never.md"), [0xff, 0xfe, 0x00]).unwrap();
    t.a.write("New.md", "new");
    t.settle();
    assert_eq!(t.b.texts(), texts(&["known", "new"]));
    assert_eq!(std::fs::read(t.a.path("Known.md")).unwrap(), [0xff, 0xfe, 0x00]);
}
#[test]
fn a_deletion_is_told_even_if_the_file_is_away_for_a_moment() {
    let mut t = two();
    t.a.write("Plan.md", "first");
    t.settle();
    let (file, away) = (t.file("Plan.md"), t.shared.path().join("away"));
    std::fs::remove_file(t.a.path("Plan.md")).unwrap();
    std::fs::rename(&file, &away).unwrap();
    t.a.sync();
    if !file.exists() {
        std::fs::rename(&away, &file).unwrap();
    }
    t.settle();
    assert_eq!((t.a.text("Plan.md"), t.b.text("Plan.md")), (None, None));
}
#[test]
fn turning_notes_off_and_on_keeps_what_was_written_in_between() {
    let mut t = two();
    t.a.write("Plan.md", "first");
    t.settle();
    t.b.off = true;
    t.b.sync();
    t.b.write("Plan.md", "written while off");
    t.b.off = false;
    t.settle();
    assert_eq!(t.b.texts(), texts(&["first", "written while off"]));
}
