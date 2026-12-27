//! Two PCs and the folder between them.

use ajar_core::sync::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Clone, Default)]
struct Items(Rc<RefCell<BTreeMap<String, String>>>);
struct Clips(SourceId, Items);
impl Source for Clips {
    fn id(&self) -> SourceId {
        self.0
    }
    fn snapshot(&mut self, _: &mut State) -> Option<Versions> {
        Some(self.1 .0.borrow().iter().map(|(k, v)| (k.clone(), version_of(v.as_bytes()))).collect())
    }
    fn payload(&mut self, _: &State, key: &str) -> Option<Vec<u8>> {
        self.1 .0.borrow().get(key).map(|v| v.clone().into_bytes())
    }
    fn apply(&mut self, _: &mut State, changes: &Changes) -> BTreeSet<String> {
        let mut all = self.1 .0.borrow_mut();
        all.retain(|k, _| !changes.deletions.contains(k));
        all.extend(changes.upserts.iter().map(|(k, v)| (k.clone(), String::from_utf8(v.clone()).unwrap())));
        BTreeSet::new()
    }
}
struct Pc {
    dir: tempfile::TempDir,
    store: StateStore,
    items: Items,
    excluded: Vec<Category>,
    clock: Rc<Cell<f64>>,
    shared: PathBuf,
    told: Vec<Status>,
}
impl Pc {
    fn new(shared: &Path, clock: &Rc<Cell<f64>>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = StateStore::open(dir.path());
        Self { dir, store, items: Items::default(), excluded: vec![], clock: clock.clone(), shared: shared.into(), told: vec![] }
    }
    fn set(&self, key: &str, value: &str) {
        self.items.0.borrow_mut().insert(key.into(), value.into());
    }
    fn remove(&self, key: &str) {
        self.items.0.borrow_mut().remove(key);
    }
    fn get(&self, key: &str) -> Option<String> {
        self.items.0.borrow().get(key).cloned()
    }
    fn sync(&mut self) -> Outcome {
        self.clock.set(self.clock.get() + 60.0);
        let device = DeviceSource { computer: format!("PC {}", self.dir.path().display()), version: "1".into(), now: self.clock.get() };
        let mut sources: Vec<Box<dyn Source>> = vec![Box::new(device), Box::new(Clips(SourceId::Quicklinks, self.items.clone()))];
        let folder = Folder::new(&self.shared);
        let (excluded, clock) = (self.excluded.clone(), self.clock.clone());
        let mut told = vec![];
        let outcome = Session {
            store: &mut self.store,
            sources: &mut sources,
            folder: &folder,
            is_included: &|c| !excluded.contains(&c),
            is_wanted: &|| true,
            now: &|| clock.get(),
            told: &mut |s, _| told.push(s),
            is_joining: false,
        }
        .run(None, false);
        self.told = told;
        self.store = StateStore::open(self.dir.path());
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
    Two { shared, a, b }
}
impl Two {
    fn settle(&mut self) {
        for _ in 0..2 {
            assert_eq!(self.a.sync(), Outcome::Done);
            assert_eq!(self.b.sync(), Outcome::Done);
        }
    }
    fn items(&self) -> PathBuf {
        self.shared.path().join("Ajar Sync/Items")
    }
    fn file(&self, key: &str) -> PathBuf {
        self.items().join(SourceId::Quicklinks.record_name(key) + ".item")
    }
}

#[test]
fn what_both_had_is_merged_and_then_follows_every_change() {
    let mut t = two();
    t.a.set("one", "a");
    t.a.set("both", "from a");
    t.b.set("two", "b");
    t.b.set("both", "from b");
    t.settle();
    assert_eq!(*t.a.items.0.borrow(), *t.b.items.0.borrow());
    // The folder had it first, so a PC that joins takes it.
    assert_eq!(t.b.get("both").unwrap(), "from a");
    assert_eq!((t.a.store.state.devices.len(), t.b.store.state.devices.len()), (1, 1));

    t.a.set("one", "changed");
    t.b.remove("two");
    t.settle();
    assert_eq!(t.b.get("one").unwrap(), "changed");
    assert_eq!(t.a.get("two"), None);
    // Nothing changed, so nothing is written and nothing said.
    t.a.sync();
    assert_eq!(t.a.told, []);
    assert!(t.a.store.state.ledger.pending().is_empty());
}
#[test]
fn a_missing_file_goes_up_again_and_never_deletes() {
    let mut t = two();
    t.a.set("one", "a");
    t.settle();
    std::fs::remove_file(t.file("one")).unwrap();
    t.settle();
    assert_eq!((t.a.get("one").as_deref(), t.b.get("one").as_deref()), (Some("a"), Some("a")));
    assert!(t.file("one").exists());
}
#[test]
fn a_folder_that_went_away_deletes_nothing_and_is_not_made_anew() {
    let mut t = two();
    t.a.set("one", "a");
    t.settle();
    let ours = t.shared.path().join("Ajar Sync");
    let away = t.shared.path().join("away");
    std::fs::rename(&ours, &away).unwrap();
    assert_eq!(t.a.sync(), Outcome::Offline(Problem::Missing));
    assert!(!ours.exists());
    t.a.set("one", "edited offline");
    t.a.sync();
    std::fs::rename(&away, &ours).unwrap();
    t.settle();
    assert_eq!(t.b.get("one").unwrap(), "edited offline");
}
#[test]
fn the_later_of_two_edits_wins_on_both() {
    let mut t = two();
    t.a.set("one", "first");
    t.settle();
    t.a.set("one", "earlier");
    t.b.set("one", "later");
    t.a.sync();
    t.b.sync();
    t.settle();
    assert_eq!((t.a.get("one").unwrap(), t.b.get("one").unwrap()), ("later".into(), "later".into()));
}
#[test]
fn an_edit_outlives_a_deletion_elsewhere() {
    let mut t = two();
    t.a.set("one", "first");
    t.settle();
    t.a.remove("one");
    t.a.sync();
    t.b.set("one", "edited");
    t.settle();
    assert_eq!((t.a.get("one").as_deref(), t.b.get("one").as_deref()), (Some("edited"), Some("edited")));
}
#[test]
fn a_copy_the_sync_tool_kept_of_a_conflict_is_settled_by_time() {
    for is_later in [true, false] {
        let mut t = two();
        t.a.set("one", "first");
        t.settle();
        let (old, copy) = (std::fs::read(t.file("one")).unwrap(), t.items().join(SourceId::Quicklinks.record_name("one") + "-LAPTOP.item"));
        if is_later {
            let head = format!("{{\"schemaVersion\":1,\"source\":\"quicklinks\",\"key\":\"one\",\"modifiedAt\":{}}}\nkept", 2_000_000.0);
            std::fs::write(&copy, head).unwrap();
        } else {
            t.a.set("one", "second");
            t.a.sync();
            std::fs::write(&copy, old).unwrap();
        }
        t.settle();
        let want = if is_later { "kept" } else { "second" };
        assert_eq!((t.a.get("one").as_deref(), t.b.get("one").as_deref()), (Some(want), Some(want)));
        assert!(!copy.exists());
    }
}
#[test]
fn a_category_that_is_off_neither_sends_nor_takes_and_merges_when_it_is_on_again() {
    let mut t = two();
    t.b.excluded = vec![Category::Quicklinks];
    t.a.set("one", "a");
    t.b.set("mine", "b");
    t.settle();
    assert_eq!((t.b.get("one"), t.a.get("mine")), (None, None));
    t.b.excluded.clear();
    t.settle();
    // Off again, one goes here and comes back with the merge instead of going everywhere.
    t.b.excluded = vec![Category::Quicklinks];
    t.settle();
    t.b.remove("one");
    t.b.excluded.clear();
    t.settle();
    assert_eq!(t.b.get("one").unwrap(), "a");
    assert_eq!(*t.a.items.0.borrow(), *t.b.items.0.borrow());
    assert_eq!(t.a.items.0.borrow().len(), 2);
}
#[test]
fn deleting_the_data_stops_every_other_pc_and_a_new_start_is_a_new_folder() {
    let mut t = two();
    t.a.set("one", "a");
    t.settle();
    let zone = t.a.store.state.zone.clone().unwrap();
    Folder::new(t.shared.path()).delete_all(&zone, 0.0).unwrap();
    assert_eq!(std::fs::read_dir(t.items()).unwrap().count(), 0);
    assert_eq!(t.b.sync(), Outcome::Stopped(StopReason::DataDeleted));
    assert_eq!(t.b.get("one").unwrap(), "a");
    t.a.store.reset();
    t.a.store.save().unwrap();
    assert_eq!(t.a.sync(), Outcome::Done);
    assert_ne!(t.a.store.state.zone.clone().unwrap(), zone);
    // One that slept through it finds another folder and merges.
    t.settle();
    assert_eq!(t.b.get("one").unwrap(), "a");
}
#[test]
fn a_pc_removed_elsewhere_stops_until_it_is_turned_on_again() {
    let mut t = two();
    t.settle();
    let b = t.b.store.state.device_id.clone();
    assert!(t.a.store.state.ledger.request_delete(&SourceId::Device.record_name(&b), 5_000_000.0));
    t.a.store.save().unwrap();
    t.a.sync();
    assert_eq!(t.b.sync(), Outcome::Stopped(StopReason::RemovedElsewhere));
    t.b.store.reset();
    t.b.store.save().unwrap();
    t.settle();
    assert_eq!(t.a.store.state.devices.keys().collect::<Vec<_>>(), [&b]);
}
#[test]
fn a_newer_format_pauses_and_what_is_unknown_is_left_alone() {
    let mut t = two();
    t.a.set("one", "a");
    t.settle();
    let other = t.items().join("extensions.0123.item");
    std::fs::write(&other, "{\"schemaVersion\":1,\"source\":\"extensions\",\"key\":\"x\",\"modifiedAt\":1.0}\nx").unwrap();
    // It has the wrong name for its key, so it is put right, but never read as one of ours.
    assert_eq!(t.a.sync(), Outcome::Done);
    assert_eq!(std::fs::read_dir(t.items()).unwrap().count(), 4);
    std::fs::write(t.file("new"), "{\"schemaVersion\":2,\"source\":\"quicklinks\",\"key\":\"new\",\"modifiedAt\":1.0}\nx").unwrap();
    assert_eq!(t.a.sync(), Outcome::NeedsUpdate);
    assert_eq!(t.a.get("new"), None);
}
#[test]
fn a_damaged_file_is_written_over_by_the_next_edit() {
    let mut t = two();
    t.a.set("one", "a");
    t.settle();
    std::fs::write(t.file("one"), "{\"sche").unwrap();
    t.settle();
    assert_eq!(t.b.get("one").unwrap(), "a");
    t.b.set("one", "b");
    t.settle();
    assert_eq!(t.a.get("one").unwrap(), "b");
}
#[test]
fn a_run_that_is_no_longer_wanted_ends_at_once() {
    let t = two();
    let mut store = StateStore::open(t.a.dir.path());
    let folder = Folder::new(t.shared.path());
    let mut session = Session {
        store: &mut store, sources: &mut [], folder: &folder, is_included: &|_| true, is_wanted: &|| false,
        now: &|| 0.0, told: &mut |_, _| {}, is_joining: false,
    };
    assert_eq!(session.run(None, false), Outcome::Cancelled);
}
