//! The original's history, search and recognised-text cases.

use ajar_core::clipboard::store::*;
use ajar_core::clipboard::*;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const DAY: f64 = 86_400.0;
const NOW: f64 = 1_800_000_000.0;

struct History {
    dir: tempfile::TempDir,
    store: ClipboardStore,
    clock: f64,
}
impl std::ops::Deref for History {
    type Target = ClipboardStore;
    fn deref(&self) -> &ClipboardStore {
        &self.store
    }
}
impl std::ops::DerefMut for History {
    fn deref_mut(&mut self) -> &mut ClipboardStore {
        &mut self.store
    }
}
impl History {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut store = ClipboardStore::new(&dir.path().join("history"), 90.0 * DAY);
        store.open();
        Self { dir, store, clock: NOW }
    }
    fn typed() -> Self {
        let mut h = Self::new();
        h.add(&["just some prose", "https://apple.com", "hi@apple.com", "second.link.dev", "#FF5733", "rgb(0 255 0 / 0.5)"]);
        h
    }
    fn tick(&mut self) -> f64 {
        self.clock += 0.01;
        self.clock
    }
    fn reopen(&self) -> ClipboardStore {
        let mut s = ClipboardStore::new(self.path().parent().unwrap(), self.max_age);
        s.open();
        s.load(self.clock);
        s
    }
    fn add(&mut self, texts: &[&str]) {
        for t in texts {
            let now = self.tick();
            self.add_text(t, None, now);
        }
    }
    fn files(&mut self, paths: &[&str]) {
        let now = self.tick();
        self.add_files(&paths.iter().map(|p| p.to_string()).collect::<Vec<_>>(), None, now);
    }
    fn row(&self, text: &str) -> Arc<ClipItem> {
        self.items().iter().find(|i| i.text.as_deref() == Some(text)).unwrap_or_else(|| panic!("no {text}")).clone()
    }
    fn pin(&mut self, texts: &[&str]) {
        for t in texts {
            let (row, now) = (self.row(t), self.tick());
            self.toggle_pinned(&row, now);
        }
    }
    fn promote_row(&mut self, item: &ClipItem) {
        let now = self.tick();
        self.promote(item, now);
    }
    fn import(&mut self, items: Vec<ClipItem>) -> usize {
        let count = ClipboardStore::import(self.path(), None, items).unwrap();
        let now = self.clock;
        self.load(now);
        count
    }
    fn adopt(&self, items: Vec<ClipItem>) -> Option<usize> {
        ClipboardStore::import(self.path(), Some(self.images_dir()), items)
    }
    fn blobs(&self) -> Vec<String> {
        let all = std::fs::read_dir(self.images_dir()).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned());
        let mut all: Vec<String> = all.collect();
        all.sort();
        all
    }
    /// Runs the lookup a search asked for, then searches again.
    fn settled(&mut self, query: &str, filter: ClipFilter) -> Rows {
        self.search(query, filter);
        if let Some(q) = self.take_text_query() {
            let found = q.run(|| true);
            self.finish_text_query(q.token, found);
        }
        self.search(query, filter)
    }
}
fn entry(text: &str, at: f64) -> ClipItem {
    ClipItem::text(text, at, None)
}
fn numbered(count: usize) -> Vec<ClipItem> {
    (0..count).map(|i| entry(&format!("entry {i}"), NOW + i as f64 - count as f64)).collect()
}
fn shown(s: &ClipboardStore, filter: ClipFilter) -> Vec<String> {
    s.search("", filter).iter().filter_map(|i| i.text.clone()).collect()
}
fn texts(s: &ClipboardStore) -> Vec<String> {
    shown(s, ClipFilter::All)
}
fn write(path: &Path, data: &[u8]) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, data).unwrap();
    path.to_owned()
}
fn picture(path: &Path, at: f64) -> ClipItem {
    ClipItem::image(path.to_str().unwrap(), at, None)
}
fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..500 {
        if done() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("never: {what}");
}

#[test]
fn a_store_touches_nothing_until_it_is_opened() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = ClipboardStore::new(&dir.path().join("history"), DAY);
    assert!(!dir.path().join("history").exists());
    s.open();
    assert!(s.path().exists());
}
#[test]
fn clearing_and_closing_retire_an_image_on_its_way_and_a_fresh_one_stays() {
    let mut h = History::new();
    let late = |h: &mut History, retire: fn(&mut History)| {
        let (generation, blob) = (h.capture_generation(), h.new_blob());
        retire(h);
        std::fs::write(&blob, b"captured image").unwrap();
        h.add_image(&blob, None, generation, NOW);
    };
    late(&mut h, |h| h.clear());
    late(&mut h, |h| {
        h.close();
        h.open();
    });
    assert!(h.items().is_empty() && h.blobs().is_empty());
    late(&mut h, |_| {});
    assert_eq!((h.items().len(), h.reopen().items().len()), (1, 1));
}
#[test]
fn pins_append_in_the_order_they_were_made() {
    let mut h = History::new();
    h.add(&["oldest", "middle", "newest"]);
    h.pin(&["oldest"]);
    assert_eq!(texts(&h), ["oldest", "newest", "middle"]);
    h.pin(&["middle"]);
    assert_eq!(texts(&h), ["oldest", "middle", "newest"]);
    h.pin(&["newest"]);
    assert_eq!(texts(&h), ["oldest", "middle", "newest"]);
}
#[test]
fn pins_made_in_one_tick_keep_their_order() {
    let mut h = History::new();
    h.add(&["a", "b", "c"]);
    for t in ["b", "a", "c"] {
        let row = h.row(t);
        h.toggle_pinned(&row, NOW);
    }
    assert_eq!(texts(&h), ["b", "a", "c"]);
    assert_eq!(texts(&h.reopen()), ["b", "a", "c"]);
}
#[test]
fn unpinning_makes_the_row_the_newest() {
    let mut h = History::new();
    h.add(&["a", "b", "c"]);
    let before = h.row("a");
    h.pin(&["a", "a"]);
    assert_eq!(texts(&h), ["a", "c", "b"]);
    assert!(!h.row("a").is_pinned() && h.row("a").created_at > before.created_at);
}
#[test]
fn promotion_moves_loose_rows_and_leaves_pins() {
    let mut h = History::new();
    h.add(&["one", "two"]);
    h.pin(&["one", "two"]);
    let pinned = h.row("one");
    h.promote_row(&pinned);
    assert_eq!(texts(&h), ["one", "two"]);
    assert_eq!(h.row("one").created_at, pinned.created_at);
    h.add(&["three", "four"]);
    let three = h.row("three");
    h.promote_row(&three);
    assert_eq!(texts(&h), ["one", "two", "three", "four"]);
}
#[test]
fn an_edit_keeps_identity_place_and_pin() {
    let mut h = History::new();
    h.add(&["first draft", "pinned draft", "newest"]);
    h.pin(&["pinned draft"]);
    let first = h.row("first draft");
    assert_eq!(h.update_text("final copy", &first).unwrap().unwrap().id, first.id);
    assert_eq!(texts(&h), ["pinned draft", "newest", "final copy"]);
    let found: Vec<_> = h.search("draft", ClipFilter::All).iter().map(|i| i.text.clone().unwrap()).collect();
    assert_eq!(found, ["pinned draft"]);
    assert_eq!(h.search("final", ClipFilter::All)[0].id, first.id);
    let pinned = h.row("pinned draft");
    h.update_text("pinned final", &pinned).unwrap();
    assert!(h.row("pinned final").is_pinned());
    assert_eq!(texts(&h.reopen()), ["pinned final", "newest", "final copy"]);
}
#[test]
fn what_cannot_be_edited() {
    let mut h = History::new();
    h.add(&["first", "newest"]);
    let gone = h.row("newest");
    h.remove(&gone);
    assert_eq!(h.update_text("ghost", &gone), Ok(None));
    assert!(!texts(&h).contains(&"ghost".into()));
    assert_eq!(h.update_text("caption", &ClipItem::image("/tmp/shot.png", NOW, None)), Ok(None));
    let first = h.row("first");
    h.close();
    assert_eq!(h.update_text("x", &first), Err(UpdateError::WriteFailed));
}
#[test]
fn an_edit_honours_the_capture_limit() {
    let mut h = History::new();
    h.add(&["short"]);
    let longest = "a".repeat(MAX_TEXT);
    let row = h.row("short");
    assert!(h.update_text(&longest, &row).unwrap().is_some());
    let row = h.row(&longest);
    assert_eq!(h.update_text(&format!("{longest}a"), &row), Err(UpdateError::TooLong));
    assert_eq!(texts(&h), [longest]);
}
#[test]
fn an_edit_outside_the_window_reaches_the_last_search() {
    let mut h = History::new();
    h.import(numbered(1200));
    let oldest = h.search("entry 0", ClipFilter::All)[0].clone();
    assert!(!h.items().iter().any(|i| i.id == oldest.id));
    h.update_text("renamed oldest", &oldest).unwrap();
    assert!(h.search("entry 0", ClipFilter::All).is_empty());
    assert_eq!(h.search("renamed", ClipFilter::All)[0].id, oldest.id);
}
#[test]
fn retention_spares_pins() {
    let mut h = History::new();
    h.import(vec![entry("ancient-pinned", NOW - 2.0 * DAY), entry("ancient-loose", NOW - 2.0 * DAY + 1.0), entry("fresh", NOW)]);
    h.pin(&["ancient-pinned"]);
    h.max_age = DAY;
    h.prune(NOW);
    assert_eq!(texts(&h), ["ancient-pinned", "fresh"]);
    assert_eq!(texts(&h.reopen()), ["ancient-pinned", "fresh"]);
}
#[test]
fn a_pinned_match_leads_even_past_the_search_limit() {
    let mut h = History::new();
    let base = NOW - 10_000.0;
    let mut all = vec![entry("needle in the haystack", base)];
    all.extend((1..260).map(|i| entry(&format!("haystack filler {i}"), base + i as f64)));
    h.import(all);
    h.pin(&["needle in the haystack"]);
    let found = h.search("haystack", ClipFilter::All);
    assert!(found.len() > 200);
    assert_eq!(found[0].text.as_deref(), Some("needle in the haystack"));
    assert_eq!(found.iter().filter(|i| i.is_pinned()).count(), 1);
    assert_eq!(h.search("ne", ClipFilter::All)[0].text.as_deref(), Some("needle in the haystack"));
}
#[test]
fn pinned_slots_count_only_visible_pins() {
    let mut h = History::new();
    h.add(&["alpha one", "beta two", "beta three", "plain text"]);
    h.pin(&["alpha one", "beta two", "beta three"]);
    use ClipFilter::*;
    let rows = [
        (0, "", All, Some("alpha one")),
        (2, "", All, Some("beta three")),
        (3, "", All, None),
        (0, "beta", All, Some("beta two")),
        (1, "beta", All, Some("beta three")),
        (2, "beta", All, None),
        (0, "", Link, None),
    ];
    for (n, query, filter, text) in rows {
        assert_eq!(h.pinned(n, query, filter).and_then(|i| i.text.clone()).as_deref(), text, "{n} {query}");
    }
}
#[test]
fn landing_skips_pins_only_for_an_empty_query() {
    use ClipFilter::*;
    let rows = [(false, "", All, 0), (true, "", All, 2), (true, "  ", All, 2), (true, "beta", All, 0), (true, "", Text, 2), (true, "", Link, 0)];
    let all = ["alpha one", "beta two", "https://example.com", "beta three"];
    for (pins, query, filter, expected) in rows {
        let mut h = History::new();
        h.add(&all);
        if pins {
            h.pin(&["alpha one", "beta two"]);
        }
        assert_eq!(h.landing(query, filter), expected, "{pins} {query:?} {filter:?}");
        if expected == 2 {
            assert_eq!(h.search(query, filter)[2].text.as_deref(), Some("beta three"));
        }
    }
    let mut h = History::new();
    h.add(&all);
    h.pin(&all);
    assert_eq!(h.landing("", All), 0);
}
#[test]
fn type_filters_separate_the_history() {
    let mut h = History::typed();
    let rows: [(ClipFilter, &[&str]); 6] = [
        (ClipFilter::All, &["rgb(0 255 0 / 0.5)", "#FF5733", "second.link.dev", "hi@apple.com", "https://apple.com", "just some prose"]),
        (ClipFilter::Text, &["just some prose"]),
        (ClipFilter::Color, &["rgb(0 255 0 / 0.5)", "#FF5733"]),
        (ClipFilter::Link, &["second.link.dev", "https://apple.com"]),
        (ClipFilter::Email, &["hi@apple.com"]),
        (ClipFilter::Image, &[]),
    ];
    for (filter, expected) in rows {
        assert_eq!(shown(&h, filter), expected, "{filter:?}");
    }
    h.pin(&["https://apple.com"]);
    assert_eq!(shown(&h, ClipFilter::Link), ["https://apple.com", "second.link.dev"]);
}
#[test]
fn one_query_under_two_filters_is_two_searches() {
    let mut h = History::new();
    h.add(&["shared token prose", "shared-token.com"]);
    let found = |f| h.search("shared", f).iter().filter_map(|i| i.text.clone()).collect::<Vec<_>>();
    assert_eq!(found(ClipFilter::All).len(), 2);
    assert_eq!(found(ClipFilter::Link), ["shared-token.com"]);
    assert_eq!(found(ClipFilter::Text), ["shared token prose"]);
    assert_eq!(found(ClipFilter::All).len(), 2);
}
#[test]
fn pin_order_and_clearing_survive_reopening() {
    let mut h = History::new();
    h.add(&["first", "second", "third"]);
    h.pin(&["third", "first"]);
    let mut again = h.reopen();
    assert_eq!(texts(&again), ["third", "first", "second"]);
    let third = again.items().iter().find(|i| i.text.as_deref() == Some("third")).unwrap().clone();
    again.toggle_pinned(&third, NOW + 1.0);
    assert_eq!(texts(&again), ["first", "third", "second"]);
    again.clear();
    assert_eq!(texts(&again), ["first"]);
    assert_eq!(texts(&h.reopen()), ["first"]);
}
#[test]
fn synced_rows_fall_in_by_time_and_can_pin_and_remove() {
    let mut h = History::new();
    h.import(vec![entry("old", NOW - 300.0), entry("new", NOW - 100.0)]);
    let sync = |h: &History, rows: Vec<ClipItem>, gone: HashSet<String>| {
        ClipboardStore::apply_synced(h.path(), h.images_dir(), rows, &HashMap::new(), &gone)
    };
    assert!(sync(&h, vec![entry("middle", NOW - 200.0), entry("newest", NOW)], HashSet::new()).is_empty());
    h.load(NOW);
    assert_eq!(texts(&h), ["newest", "new", "middle", "old"]);
    h.add(&["copied"]);
    assert_eq!(texts(&h)[0], "copied");
    let (middle, old) = (h.row("middle"), h.row("old"));
    sync(&h, vec![ClipItem { pinned_at: Some(NOW), ..(*middle).clone() }], [old.id.clone()].into());
    h.load(NOW);
    assert_eq!(h.items().len(), 4);
    assert!(h.row("middle").is_pinned());
}
#[test]
fn an_unreadable_file_is_started_over_once() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("clipboard.sqlite3"), b"not a database");
    let open = || {
        let mut s = ClipboardStore::new(dir.path(), DAY);
        s.open();
        s
    };
    let first = open();
    assert!(first.is_open() && first.was_rebuilt);
    assert!(!open().was_rebuilt);
}
#[test]
fn an_export_sees_every_row_once() {
    let mut h = History::new();
    assert_eq!(h.import(numbered(1200)), 1200);
    assert_eq!(h.items()[0].text.as_deref(), Some("entry 1199"));
    assert_eq!(h.items().len(), 1000);
    let mut all = vec![];
    assert!(ClipboardStore::for_each_stored(h.path(), |i| all.push(i.text.unwrap())));
    assert_eq!((all.len(), all.iter().collect::<HashSet<_>>().len()), (1200, 1200));
}
#[test]
fn a_restore_keeps_the_images_already_there() {
    for identical in [true, false] {
        let mut h = History::new();
        let staged = h.dir.path().join("clip.png");
        let original: &[u8] = if identical { b"backup" } else { b"different" };
        let existing = write(&h.images_dir().join("clip.png"), original);
        h.close();
        std::fs::write(h.path(), b"broken").unwrap();
        h.open();
        assert!(h.was_rebuilt);
        let all = vec![entry("text", NOW), picture(&staged, NOW)];
        write(&staged, b"backup");
        assert_eq!(h.adopt(all.clone()), Some(2));
        h.load(NOW);
        assert_eq!(texts(&h), ["text"]);
        let path = PathBuf::from(h.items().iter().find_map(|i| i.image_path.clone()).unwrap());
        assert_eq!(path == existing, identical);
        assert_eq!(std::fs::read(&path).unwrap(), b"backup");
        assert_eq!(std::fs::read(&existing).unwrap(), original);
        write(&staged, b"backup");
        assert_eq!(h.adopt(all), Some(0));
    }
}
#[test]
fn a_refused_import_writes_nothing_and_takes_its_images_back() {
    let mut h = History::new();
    h.add(&["kept"]);
    let staged = write(&h.dir.path().join("new.png"), b"new");
    write(&h.images_dir().join("kept.png"), b"existing");
    let matching = write(&h.dir.path().join("kept.png"), b"existing");
    // The original refuses the commit through a hook; a trigger on the last row refuses the same batch.
    let db = rusqlite::Connection::open(h.path()).unwrap();
    db.execute_batch("CREATE TRIGGER refuse BEFORE INSERT ON items WHEN new.text = 'last' BEGIN SELECT RAISE(ABORT, 'no'); END").unwrap();
    assert_eq!(h.adopt(vec![picture(&matching, NOW), picture(&staged, NOW), entry("last", NOW)]), None);
    h.load(NOW);
    assert_eq!(texts(&h), ["kept"]);
    assert_eq!(h.blobs(), ["kept.png"]);
}
fn copies(blob: &Path) -> Vec<PathBuf> {
    COPY_SIZES.iter().map(|s| write(&copy_path(blob, *s), b"copy")).collect()
}
#[test]
fn an_owned_image_takes_its_smaller_copies_along() {
    let removals: [fn(&mut History); 3] = [
        |h| {
            let row = h.items()[0].clone();
            h.remove(&row);
        },
        |h| h.clear(),
        |h| {
            h.max_age = DAY;
            h.prune(NOW);
        },
    ];
    for remove in removals {
        let mut h = History::new();
        let staged = write(&h.dir.path().join("blob.png"), b"png");
        assert_eq!(h.adopt(vec![picture(&staged, NOW - 2.0 * DAY)]), Some(1));
        h.load(NOW);
        let blob = PathBuf::from(h.items()[0].image_path.clone().unwrap());
        assert!(h.owns(blob.to_str().unwrap()));
        let copies = copies(&blob);
        remove(&mut h);
        until("the copies are gone", || !blob.exists() && !copies.iter().any(|c| c.exists()));
    }
}
#[test]
fn loading_sweeps_only_copies_without_a_picture() {
    let mut h = History::new();
    let kept = write(&h.images_dir().join("kept.png"), b"png");
    let (kept, gone) = (copies(&kept), copies(&h.images_dir().join("gone.png")));
    h.load(NOW);
    until("the orphans are gone", || !gone.iter().any(|c| c.exists()));
    assert!(kept.iter().all(|c| c.exists()));
}
#[test]
fn importing_an_image_again_leaves_one_row_and_one_file() {
    let mut h = History::new();
    let blob = h.dir.path().join("staged/blob.png");
    let staged = picture(&blob, NOW);
    write(&blob, b"png");
    assert_eq!(h.adopt(vec![staged.clone()]), Some(1));
    write(&blob, b"png");
    assert_eq!(h.adopt(vec![staged]), Some(0));
    h.load(NOW);
    assert_eq!((h.items().len(), h.blobs()), (1, vec!["blob.png".to_string()]));
}
#[test]
fn several_files_make_one_row_each_and_a_repeat_makes_none() {
    let mut h = History::new();
    h.files(&["/tmp/a.png", "/tmp/b.mov", "/tmp/c.pdf"]);
    assert_eq!(h.items().iter().filter_map(|i| i.file_path()).collect::<Vec<_>>(), ["/tmp/c.pdf", "/tmp/b.mov", "/tmp/a.png"]);
    h.files(&["/tmp/c.pdf"]);
    assert_eq!(h.items().len(), 3);
}
#[test]
fn batches_of_files_keep_their_order_and_the_oldest_pin() {
    for last in 0..3 {
        let mut h = History::new();
        for i in 0..1000 {
            h.add(&[&format!("entry {i}")]);
        }
        let oldest = h.row("entry 0");
        h.pin(&["entry 0"]);
        let mut latest = vec![];
        for batch in 0..=last {
            latest = (0..32).map(|i| format!("/Users/me/batch-{batch}-{i}.txt")).collect();
            h.files(&latest.iter().map(String::as_str).collect::<Vec<_>>());
        }
        assert_eq!(h.items().len(), 1000);
        latest.reverse();
        assert_eq!(h.items()[..32].iter().filter_map(|i| i.file_path()).collect::<Vec<_>>(), latest);
        assert!(h.items().iter().any(|i| i.id == oldest.id && i.is_pinned()));
        if last == 2 {
            assert_eq!(h.items().iter().rfind(|i| !i.is_pinned()).unwrap().text.as_deref(), Some("entry 97"));
            assert!(h.search("entry 1", ClipFilter::Text).iter().any(|i| i.text.as_deref() == Some("entry 1")));
        }
    }
}
#[test]
fn dropping_a_files_row_never_deletes_the_file() {
    let mut h = History::new();
    let file = write(&h.dir.path().join("original.txt"), b"keep me");
    let path = file.to_str().unwrap();
    h.files(&[path]);
    let row = h.items()[0].clone();
    h.remove(&row);
    assert!(file.exists());
    h.files(&[path]);
    h.max_age = -1.0;
    h.prune(NOW);
    assert!(h.items().is_empty() && file.exists());
    h.max_age = DAY;
    h.files(&[path]);
    h.clear();
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(file.exists());
}
#[test]
fn files_are_found_by_name_and_folder_and_import_once() {
    let mut h = History::new();
    h.files(&["/Users/me/Downloads/Quarterly Report.pdf"]);
    for query in ["report", "downloads", "re"] {
        assert_eq!(h.search(query, ClipFilter::All).len(), 1, "{query}");
    }
    let (one, two) = (ClipItem::file("/tmp/one.pdf", NOW, None), ClipItem::file("/tmp/two.pdf", NOW, None));
    assert_eq!(h.import(vec![one.clone(), two]), 2);
    assert_eq!(h.import(vec![one]), 0);
    assert!(h.items().iter().all(|i| i.image_path.is_none()));
}
#[test]
fn a_failed_blob_defers_the_row() {
    let h = History::new();
    let nowhere = h.images_dir().join("missing-folder/x.png");
    let row = picture(&nowhere, NOW);
    let blobs = HashMap::from([(row.image_path.clone().unwrap(), b"png".to_vec())]);
    let failed = ClipboardStore::apply_synced(h.path(), h.images_dir(), vec![row.clone()], &blobs, &HashSet::new());
    assert_eq!(failed, HashSet::from([row.id]));
    assert!(h.reopen().items().is_empty());
}

// ---- Recognised text

fn invoice() -> (History, Arc<ClipItem>) {
    let mut h = History::new();
    h.max_age = f64::INFINITY;
    h.files(&["/tmp/invoice.pdf"]);
    let row = h.items()[0].clone();
    (h, row)
}
fn recognised() -> (History, Arc<ClipItem>) {
    let (mut h, row) = invoice();
    assert!(h.set_text_search(true));
    let g = h.extraction_generation();
    assert!(h.set_extracted_text("Receipt ZX https://example.com", &row.id, g));
    (h, row)
}
#[test]
fn a_store_with_text_search_off_reads_nothing() {
    let (h, row) = invoice();
    assert!(!h.text_search_enabled() && h.next_extraction(NOW).is_none());
    let db = rusqlite::Connection::open(h.path()).unwrap();
    let tables: i64 = db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'item_text'", [], |r| r.get(0)).unwrap();
    assert_eq!(tables, 0);
    assert_eq!(h.search("invoice", ClipFilter::All)[0].id, row.id);
}
#[test]
fn recognised_text_is_found_without_changing_the_entry() {
    let (mut h, row) = invoice();
    h.set_text_search(true);
    assert_eq!(h.next_extraction(NOW).unwrap().id, row.id);
    let g = h.extraction_generation();
    assert!(h.set_extracted_text("Receipt ZX https://example.com", &row.id, g));
    assert!(h.next_extraction(NOW).is_none());
    assert!(h.search("Receipt", ClipFilter::All).is_empty());
    assert_eq!(h.settled("Receipt", ClipFilter::All)[0].id, row.id);
    assert_eq!(h.items()[0].text, row.text);
    assert!(h.settled("Receipt", ClipFilter::Link).is_empty() && h.settled("Receipt", ClipFilter::Text).is_empty());
    assert_eq!(h.settled("zx", ClipFilter::File)[0].id, row.id);
}
#[test]
fn a_recognised_match_stays_through_pinning_and_promotion() {
    let (mut h, row) = recognised();
    assert_eq!(h.settled("Receipt", ClipFilter::All)[0].id, row.id);
    h.toggle_pinned(&row, NOW + 1.0);
    assert!(h.search("Receipt", ClipFilter::All)[0].is_pinned());
    assert!(h.settled("Receipt", ClipFilter::All)[0].is_pinned());
    let pinned = h.items()[0].clone();
    h.toggle_pinned(&pinned, NOW + 2.0);
    assert_eq!(h.search("Receipt", ClipFilter::All)[0].id, row.id);
    h.add(&["newest"]);
    h.promote_row(&row);
    assert_eq!(h.settled("Receipt", ClipFilter::All)[0].id, row.id);
}
#[test]
fn turning_text_search_off_keeps_only_ordinary_matches() {
    let (mut h, row) = recognised();
    assert_eq!(h.settled("Receipt", ClipFilter::All).len(), 1);
    h.set_text_search(false);
    assert!(h.search("Receipt", ClipFilter::All).is_empty());
    assert_eq!(h.search("invoice", ClipFilter::All)[0].id, row.id);
    h.add(&["new while off"]);
    let now = h.row("/tmp/invoice.pdf");
    h.promote_row(&now);
    h.close();
    h.open();
    h.load(NOW);
    assert!(!h.text_search_enabled() && h.next_extraction(NOW).is_none());
    h.set_text_search(true);
    assert!(h.next_extraction(NOW).is_none());
    assert_eq!(h.settled("Receipt", ClipFilter::All)[0].id, row.id);
}
#[test]
fn a_deleted_entry_takes_its_words_and_refuses_late_ones() {
    let (mut h, row) = recognised();
    assert_eq!(h.settled("Receipt", ClipFilter::All).len(), 1);
    h.remove(&row);
    assert!(h.search("Receipt", ClipFilter::All).is_empty());
    let g = h.extraction_generation();
    assert!(!h.set_extracted_text("late", &row.id, g));
}
#[test]
fn retention_drops_a_match_outside_the_window() {
    let (mut h, _) = recognised();
    let old = ClipItem::image("/tmp/old.png", NOW - 7.0 * DAY, None);
    let mut all = vec![old.clone()];
    all.extend((0..1005).map(|i| entry(&format!("new {i}"), NOW)));
    h.import(all);
    assert!(!h.items().iter().any(|i| i.id == old.id));
    let g = h.extraction_generation();
    assert!(h.set_extracted_text("archive document", &old.id, g));
    assert_eq!(h.settled("archive", ClipFilter::Image)[0].id, old.id);
    h.max_age = DAY;
    h.prune(NOW);
    assert!(h.search("archive", ClipFilter::Image).is_empty());
}
#[test]
fn clearing_discards_late_words_and_late_answers() {
    let (mut h, _) = recognised();
    h.files(&["/tmp/pinned.pdf"]);
    let pinned = h.items()[0].clone();
    h.toggle_pinned(&pinned, NOW + 1.0);
    h.search("Receipt", ClipFilter::All);
    let q = h.take_text_query().unwrap();
    let g = h.extraction_generation();
    h.clear();
    assert!(!h.set_extracted_text("late", &pinned.id, g));
    let found = q.run(|| true);
    assert!(!h.finish_text_query(q.token, found));
    let g = h.extraction_generation();
    assert!(h.set_extracted_text("late", &pinned.id, g));
}
#[test]
fn only_the_last_question_is_answered_and_hiding_ends_them_all() {
    let (mut h, _) = recognised();
    let mut ask = |filter| {
        h.search("Receipt", filter);
        h.take_text_query().unwrap()
    };
    let (all, images, files) = (ask(ClipFilter::All), ask(ClipFilter::Image), ask(ClipFilter::File));
    assert!(!h.finish_text_query(all.token, all.run(|| true)));
    assert!(!h.finish_text_query(images.token, images.run(|| true)));
    assert!(all.run(|| false).is_empty() || !h.wants(all.token));
    assert!(h.wants(files.token) && h.finish_text_query(files.token, files.run(|| true)));
    assert_eq!(h.search("Receipt", ClipFilter::File).len(), 1);
    h.search("never-there", ClipFilter::All);
    let pending = h.take_text_query().unwrap();
    h.set_text_search_active(false);
    assert!(!h.finish_text_query(pending.token, pending.run(|| true)));
    assert!(h.search("Receipt", ClipFilter::All).is_empty() && h.take_text_query().is_none());
}
#[test]
fn a_failed_reading_is_tried_three_times() {
    let (mut h, row) = invoice();
    h.set_text_search(true);
    let g = h.extraction_generation();
    for attempt in 1..=3 {
        let retry = NOW + attempt as f64 * 10.0;
        h.extraction_failed(&row.id, g, retry);
        assert!(h.next_extraction(retry - 1.0).is_none());
        assert_eq!(h.next_extraction(retry).is_some(), attempt < 3);
        assert_eq!(h.next_retry(), (attempt < 3).then_some(retry));
    }
    h.set_text_search(false);
    h.set_text_search(true);
    assert!(h.next_extraction(NOW).is_some());
}

// ---- Search against a plain model of what it should answer

struct Model {
    h: History,
    entries: Vec<ClipItem>,
    words: HashMap<String, String>,
}
fn suffix(i: usize) -> String {
    format!(" {i} café 日本語 say \"yes\"{}", if i % 401 == 0 { " rare" } else { "" })
}
type Shown = Vec<(String, bool)>;
fn shown_rows<'a>(rows: impl Iterator<Item = &'a Arc<ClipItem>>) -> Shown {
    rows.map(|i| (i.id.clone(), i.is_pinned())).collect()
}
impl Model {
    fn new() -> Self {
        let mut h = History::new();
        h.max_age = f64::INFINITY;
        // The rare hit at 1604 must be fetched from beyond the window.
        let entries: Vec<ClipItem> = (0..1650)
            .map(|i| {
                let at = NOW - i as f64;
                let mut e = match i % 3 {
                    0 => entry(&format!("Common alphabet{}", suffix(i)), at),
                    1 => ClipItem::file(&format!("/fixture/common{i}.pdf"), at, None),
                    _ => ClipItem::image(&format!("/fixture/{i}.png"), at, None),
                };
                e.pinned_at = (i < 220).then_some(at);
                e
            })
            .collect();
        assert_eq!(h.import(entries.clone()), entries.len());
        Self { h, entries, words: HashMap::new() }
    }
    fn recognise(&mut self, i: usize, words: &str) {
        let (id, g) = (self.entries[i].id.clone(), self.h.extraction_generation());
        assert!(self.h.set_extracted_text(words, &id, g));
        self.words.insert(id, words.into());
    }
    fn advance(&mut self, stage: usize) {
        let (e400, e401) = (self.entries[400].clone(), self.entries[401].clone());
        match stage {
            1 => {
                self.h.set_text_search(true);
                for i in (0..1650).filter(|i| i % 3 != 0 && i % 7 != 0) {
                    self.recognise(i, &format!("Common invoice{}", suffix(i)));
                }
            }
            2 => self.recognise(224, "common invoice rare"),
            3 => {
                self.h.promote_row(&e400);
                let now = self.h.tick();
                self.h.toggle_pinned(&e401, now);
            }
            4 => {
                self.h.set_text_search(false);
                self.h.promote_row(&e401);
                let pinned = self.h.items().iter().find(|i| i.id == e401.id).unwrap().clone();
                let now = self.h.tick();
                self.h.toggle_pinned(&pinned, now);
                self.h.promote_row(&e400);
            }
            5 | 8 => drop(self.h.set_text_search(true)),
            6 => {
                self.h.remove(&e400);
                self.words.remove(&e400.id);
            }
            7 => {
                self.h.close();
                self.h.open();
                self.h.load(NOW);
            }
            9 => {
                self.h.set_text_search_active(false);
                self.h.set_text_search_active(true);
                self.h.clear();
                let left: HashSet<&String> = self.h.store.items().iter().map(|i| &i.id).collect();
                self.words.retain(|id, _| left.contains(id));
            }
            _ => {}
        }
    }
    /// What each filter shows at once, and once the recognised text was looked up.
    fn expected(&self, term: &str) -> Vec<(ClipFilter, Shown, Option<Shown>)> {
        let mut pins: Vec<_> = self.h.items().iter().filter(|i| i.is_pinned()).cloned().collect();
        pins.sort_by(|a, b| a.pinned_at.partial_cmp(&b.pinned_at).unwrap());
        if term.is_empty() {
            let mut all = pins;
            all.extend(self.h.items().iter().filter(|i| !i.is_pinned()).cloned());
            return ClipFilter::ALL.map(|f| (f, shown_rows(all.iter().filter(|i| f.matches(i))), None)).into();
        }
        let short = term.chars().count() < 3;
        let mut candidates: Vec<Arc<ClipItem>> = self.h.items().to_vec();
        if !short {
            candidates.clear();
            ClipboardStore::for_each_stored(self.h.path(), |i| candidates.push(Arc::new(i)));
            candidates.reverse();
        }
        let limit = if short { usize::MAX } else { 200 };
        let loose: Vec<_> = candidates.iter().filter(|i| i.matches(term)).take(limit).filter(|i| !i.is_pinned()).cloned().collect();
        let on = self.h.text_search_enabled();
        let lower = term.to_lowercase();
        let recognised: Vec<_> = candidates
            .iter()
            .filter(|i| on && self.words.get(&i.id).is_some_and(|w| w.to_lowercase().contains(&lower)))
            .cloned()
            .collect();
        let known: HashSet<&String> = recognised.iter().map(|i| &i.id).collect();
        let plain: HashSet<&String> = loose.iter().map(|i| &i.id).collect();
        ClipFilter::ALL
            .map(|f| {
                let fits = |i: &&Arc<ClipItem>| f.matches(i);
                let now = shown_rows(pins.iter().filter(|i| i.matches(term)).chain(&loose).filter(fits));
                if !on || !matches!(f, ClipFilter::All | ClipFilter::Image | ClipFilter::File) {
                    return (f, now, None);
                }
                let left = 200usize.saturating_sub(loose.iter().filter(fits).count());
                let extra = recognised.iter().filter(fits).filter(|i| !i.is_pinned()).take(200).filter(|i| !plain.contains(&i.id)).take(left);
                let pinned = pins.iter().filter(|i| i.matches(term) || known.contains(&i.id));
                (f, now, Some(shown_rows(pinned.chain(&loose).filter(fits).chain(extra))))
            })
            .into()
    }
}

#[test]
fn search_keeps_ordinary_and_recognised_rows_in_order_through_every_change() {
    let queries =
        ["", " ", "a", "al", "common", "invoice", "rare", "absent-value", "COMMON", "café", "日本語", "say \"yes\"", "  common  ", "pdf"];
    let mut m = Model::new();
    for stage in 0..10 {
        m.advance(stage);
        for query in queries {
            for (filter, now, settled) in m.expected(query.trim()) {
                let context = format!("stage {stage}, {query:?}, {filter:?}");
                m.h.search("", ClipFilter::All);
                assert_eq!(shown_rows(m.h.search(query, filter).iter()), now, "at once: {context}");
                let expected = match settled {
                    Some(s) => {
                        let q = m.h.take_text_query().expect(&context);
                        let found = q.run(|| true);
                        assert!(m.h.finish_text_query(q.token, found), "{context}");
                        s
                    }
                    None => now,
                };
                let rows = m.h.search(query, filter);
                assert_eq!(shown_rows(rows.iter()), expected, "settled: {context}");
                assert_eq!(rows.iter().map(|i| &i.id).collect::<HashSet<_>>().len(), rows.len(), "{context}");
            }
        }
    }
}
#[test]
fn a_closed_history_answers_nothing() {
    let mut h = History::new();
    h.add(&["Common invoice"]);
    assert_eq!(h.search("invoice", ClipFilter::All).len(), 1);
    h.close();
    for q in ["", "a", "common", "invoice"] {
        assert!(h.search(q, ClipFilter::All).is_empty());
    }
}

#[test]
fn five_thousand_copies_answer_well_inside_a_frame() {
    let mut h = History::new();
    for i in 0..5000 {
        let now = h.tick();
        h.add_text(&format!("Copy {i}: {}", "some words that were copied from somewhere ".repeat(5)), None, now);
    }
    let start = std::time::Instant::now();
    for q in ["c", "co", "cop", "copy 4", "copy 49", "somewhere", "zz"] {
        h.search(q, ClipFilter::All);
    }
    let each = start.elapsed().as_secs_f64() * 1000.0 / 7.0;
    println!("average keystroke over 5,000 copies: {each:.2} ms");
    if !cfg!(debug_assertions) {
        assert!(each < 16.0, "{each} ms");
    }
}
