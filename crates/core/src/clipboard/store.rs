//! The history on disk: SQLite rows with a trigram index, and image files beside them.

use super::{contains, ClipFilter, ClipItem, ClipKind, MAX_TEXT};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Row};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The newest entries held in memory; search reaches the rest on disk.
const WINDOW: usize = 1000;
/// The most unpinned rows one query answers with, ordinary and recognised alike.
const SEARCH_LIMIT: usize = 200;
/// Outlasts a sync's merge, which holds the write lock on a connection of its own.
const BUSY: Duration = Duration::from_secs(5);
const COLUMNS: &str = "id, kind, text, image_path, created_at, source_app, pinned_at";
const INSERT: &str =
    "INSERT INTO items(id, kind, text, image_path, created_at, source_app, pinned_at) VALUES(?,?,?,?,?,?,?)";
/// Above every row, which is what keeps rowid order the history's order.
const NEXT_ROW: &str = "(SELECT COALESCE(MAX(rowid), 0) + 1 FROM items)";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS items(
  id TEXT NOT NULL UNIQUE, kind TEXT NOT NULL, text TEXT, image_path TEXT,
  created_at REAL NOT NULL, source_app TEXT, pinned_at REAL
);
CREATE INDEX IF NOT EXISTS items_created_at ON items(created_at);
CREATE INDEX IF NOT EXISTS items_pinned_at ON items(pinned_at) WHERE pinned_at IS NOT NULL;
CREATE VIRTUAL TABLE IF NOT EXISTS items_fts USING fts5(
  text, content='items', content_rowid='rowid', tokenize='trigram'
);
CREATE TRIGGER IF NOT EXISTS items_ai AFTER INSERT ON items BEGIN
  INSERT INTO items_fts(rowid, text) VALUES(new.rowid, new.text);
END;
CREATE TRIGGER IF NOT EXISTS items_ad AFTER DELETE ON items BEGIN
  INSERT INTO items_fts(items_fts, rowid, text) VALUES('delete', old.rowid, old.text);
END;
CREATE TRIGGER IF NOT EXISTS items_au AFTER UPDATE OF rowid, text ON items BEGIN
  INSERT INTO items_fts(items_fts, rowid, text) VALUES('delete', old.rowid, old.text);
  INSERT INTO items_fts(rowid, text) VALUES(new.rowid, new.text);
END;";

const TEXT_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS item_text(item_id TEXT NOT NULL UNIQUE, text TEXT NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS item_text_fts USING fts5(
  text, content='item_text', content_rowid='rowid', tokenize='trigram'
);
CREATE TRIGGER IF NOT EXISTS item_text_ai AFTER INSERT ON item_text BEGIN
  INSERT INTO item_text_fts(rowid, text) VALUES(new.rowid, new.text);
END;
CREATE TRIGGER IF NOT EXISTS item_text_ad AFTER DELETE ON item_text BEGIN
  INSERT INTO item_text_fts(item_text_fts, rowid, text) VALUES('delete', old.rowid, old.text);
END;
CREATE TRIGGER IF NOT EXISTS items_extract_ad AFTER DELETE ON items BEGIN
  DELETE FROM item_text WHERE item_id = old.id;
END;
CREATE TABLE IF NOT EXISTS item_text_failures(
  item_id TEXT NOT NULL UNIQUE, attempts INTEGER NOT NULL, retry_at REAL NOT NULL
);
CREATE TRIGGER IF NOT EXISTS items_extract_failure_ad AFTER DELETE ON items BEGIN
  DELETE FROM item_text_failures WHERE item_id = old.id;
END;
CREATE INDEX IF NOT EXISTS items_extract_candidates ON items(kind) WHERE kind IN ('image', 'file');
DELETE FROM item_text_failures;
DELETE FROM item_text WHERE text = '';";

pub type Rows = Arc<Vec<Arc<ClipItem>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateError {
    TooLong,
    WriteFailed,
}

/// Words read inside pictures and documents, as the current search asked for them.
#[derive(Default)]
struct TextSearch {
    enabled: bool,
    active: bool,
    asked: Option<(String, ClipFilter)>,
    stale: bool,
    /// Asked and not picked up yet, or being looked up.
    token: u64,
    waiting: bool,
    matches: Rows,
}

#[derive(Default)]
struct Memo {
    search: Option<(String, ClipFilter, Rows)>,
    ordered: Option<Rows>,
    text: TextSearch,
}

/// A search through recognised text, to run away from the lock on its own connection.
pub struct TextQuery {
    pub token: u64,
    db: PathBuf,
    query: String,
    filter: ClipFilter,
    residents: Option<HashSet<String>>,
}

pub struct ClipboardStore {
    images: PathBuf,
    path: PathBuf,
    db: Option<Connection>,
    items: Vec<Arc<ClipItem>>,
    memo: RefCell<Memo>,
    pub max_age: f64,
    /// Set when an unreadable file was thrown away; a sync clears it once it has merged again.
    pub was_rebuilt: bool,
    /// Moves when the list a reader sees may have.
    pub revision: u64,
    /// Moves whenever the history is replaced, so an answer from before lands on nothing.
    generation: u64,
    capture: u64,
}

fn row(r: &Row) -> rusqlite::Result<Option<ClipItem>> {
    let kind: String = r.get(1)?;
    let Some(kind) = ClipKind::from_raw(&kind) else { return Ok(None) };
    Ok(Some(ClipItem {
        id: r.get(0)?,
        kind,
        text: r.get(2)?,
        image_path: r.get(3)?,
        created_at: r.get(4)?,
        source: r.get(5)?,
        pinned_at: r.get(6)?,
    }))
}
fn insert_row(db: &Connection, sql: &str, i: &ClipItem) -> rusqlite::Result<usize> {
    db.prepare_cached(sql)?.execute(params![i.id, i.kind.raw(), i.text, i.image_path, i.created_at, i.source, i.pinned_at])
}
fn phrase(q: &str) -> String {
    format!("\"{}\"", q.replace('"', "\"\""))
}
fn connect(path: &Path) -> rusqlite::Result<Connection> {
    // Never read-only: a reader of a write-ahead database still has to make its index file.
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    db.busy_timeout(BUSY)?;
    Ok(db)
}

impl ClipboardStore {
    /// Touches nothing on disk until `open`.
    pub fn new(directory: &Path, max_age: f64) -> Self {
        Self {
            images: directory.join("images"),
            path: directory.join("clipboard.sqlite3"),
            db: None,
            items: vec![],
            memo: RefCell::new(Memo { text: TextSearch { active: true, ..Default::default() }, ..Default::default() }),
            max_age,
            was_rebuilt: false,
            revision: 0,
            generation: 0,
            capture: 0,
        }
    }
    pub fn items(&self) -> &[Arc<ClipItem>] {
        &self.items
    }
    pub fn images_dir(&self) -> &Path {
        &self.images
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn is_open(&self) -> bool {
        self.db.is_some()
    }
    /// An image capture carries this through its conversion, so clearing meanwhile retires it.
    pub fn capture_generation(&self) -> u64 {
        self.capture
    }
    pub fn extraction_generation(&self) -> u64 {
        self.generation
    }

    pub fn open(&mut self) {
        if self.db.is_some() {
            return;
        }
        let _ = std::fs::create_dir_all(&self.images);
        self.db = self.open_database().ok();
        if self.db.is_some() {
            return;
        }
        // Captured and not written by anyone, so a broken file is started over.
        for suffix in ["", "-wal", "-shm"] {
            let mut path = self.path.clone().into_os_string();
            path.push(suffix);
            let _ = std::fs::remove_file(path);
        }
        self.was_rebuilt = true;
        self.db = self.open_database().ok();
    }
    fn open_database(&self) -> rusqlite::Result<Connection> {
        let db = Connection::open(&self.path)?;
        db.busy_timeout(BUSY)?;
        db.set_prepared_statement_cache_capacity(32);
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
        db.execute_batch(SCHEMA)?;
        db.prepare_cached(&format!("SELECT {COLUMNS} FROM items LIMIT 1"))?;
        Ok(db)
    }
    /// A closed store answers as an empty history.
    pub fn close(&mut self) {
        self.set_text_search(false);
        self.generation += 1;
        self.capture += 1;
        self.db = None;
        self.items.clear();
        self.changed();
    }

    pub fn load(&mut self, now: f64) {
        self.forget_matches();
        self.generation += 1;
        let Some(db) = &self.db else { return };
        // Two indexed branches, since one OR would read the whole table.
        let read = || -> rusqlite::Result<Vec<Arc<ClipItem>>> {
            let floor: i64 = db
                .prepare_cached("SELECT rowid FROM items WHERE pinned_at IS NULL ORDER BY rowid DESC LIMIT 1 OFFSET ?")?
                .query_row([WINDOW - 1], |r| r.get(0))
                .optional()?
                .unwrap_or(0);
            db.prepare_cached(&format!(
                "SELECT {COLUMNS} FROM (
                   SELECT rowid AS rid, * FROM items WHERE rowid >= ?1
                   UNION ALL
                   SELECT rowid AS rid, * FROM items WHERE pinned_at IS NOT NULL AND rowid < ?1
                 ) ORDER BY rid DESC"
            ))?
            .query_map([floor], row)?
            .filter_map(|r| r.transpose())
            .map(|r| r.map(Arc::new))
            .collect()
        };
        self.items = read().unwrap_or_default();
        self.changed();
        self.sweep_copies();
        // Age passes while the app is closed.
        self.prune(now);
    }

    // ---- Adding

    pub fn add_text(&mut self, text: &str, source: Option<&str>, now: f64) {
        if self.items.first().is_some_and(|i| i.kind == ClipKind::Text && i.text.as_deref() == Some(text)) {
            return;
        }
        self.insert(ClipItem::text(text, now, source), now);
    }
    /// One row a file, pruned once for the batch.
    pub fn add_files(&mut self, paths: &[String], source: Option<&str>, now: f64) {
        let repeated = |i: &Arc<ClipItem>| i.kind == ClipKind::File && i.text.as_ref() == paths.first();
        if paths.len() == 1 && self.items.first().is_some_and(repeated) {
            return;
        }
        let batch = self.db.is_some() && paths.len() > 1;
        if batch {
            self.run("BEGIN");
        }
        for path in paths {
            self.put(ClipItem::file(path, now, source));
        }
        if batch {
            self.run("COMMIT");
        }
        self.prune(now);
    }
    /// Where a new image's file goes. Write it there, then call `add_image`.
    pub fn new_blob(&self) -> PathBuf {
        self.images.join(format!("{}.png", uuid::Uuid::new_v4()))
    }
    pub fn add_image(&mut self, blob: &Path, source: Option<&str>, capture: u64, now: f64) {
        if capture != self.capture {
            remove_blob(blob);
            return;
        }
        self.insert(ClipItem::image(&blob.to_string_lossy(), now, source), now);
    }
    fn insert(&mut self, item: ClipItem, now: f64) {
        self.put(item);
        self.prune(now);
    }
    fn put(&mut self, item: ClipItem) {
        if let Some(db) = &self.db {
            let _ = insert_row(db, INSERT, &item);
        }
        self.items.insert(0, Arc::new(item));
        self.trim();
        self.changed();
    }
    /// Pins stay in memory however old they are.
    fn trim(&mut self) {
        if self.items.len() > WINDOW {
            if let Some(i) = self.items.iter().rposition(|i| !i.is_pinned()) {
                self.items.remove(i);
            }
        }
    }
    fn run(&self, sql: &str) {
        if let Some(db) = &self.db {
            let _ = db.execute_batch(sql);
        }
    }

    // ---- Changing

    /// Used again, so it leads. A pinned entry holds its place.
    pub fn promote(&mut self, item: &ClipItem, now: f64) {
        if !item.is_pinned() && self.items.first().map(|i| &i.id) != Some(&item.id) {
            self.reinsert(item, now);
        }
    }
    pub fn toggle_pinned(&mut self, item: &ClipItem, now: f64) {
        if item.is_pinned() {
            // Back as the newest, since its old place would pull the list from under the highlight.
            self.reinsert(item, now);
        } else {
            self.pin(item, now);
        }
    }
    fn pin(&mut self, item: &ClipItem, now: f64) {
        // Two pins in one tick still keep their order.
        let last = self.items.iter().filter_map(|i| i.pinned_at).fold(0.0, f64::max);
        let stamp = if now > last { now } else { last + 1e-6 };
        let at = self.items.iter().position(|i| i.id == item.id);
        let pinned = ClipItem { pinned_at: Some(stamp), ..at.map_or(item, |i| &self.items[i]).clone() };
        if let Some(db) = &self.db {
            let _ = db.execute("UPDATE items SET pinned_at = ? WHERE id = ?", params![stamp, item.id]);
        }
        match at {
            Some(i) => self.items[i] = Arc::new(pinned),
            None => {
                let i = self.items.iter().position(|i| i.created_at < pinned.created_at).unwrap_or(self.items.len());
                self.items.insert(i, Arc::new(pinned));
            }
        }
        self.changed();
    }
    /// The same row moves up. Deleting it would take the text read from it along.
    fn reinsert(&mut self, item: &ClipItem, now: f64) {
        let updated = ClipItem { created_at: now.max(item.created_at + 1e-6), pinned_at: None, ..item.clone() };
        if let Some(db) = &self.db {
            let sql = format!("UPDATE items SET rowid = {NEXT_ROW}, created_at = ?, pinned_at = NULL WHERE id = ?");
            let _ = db.execute(&sql, params![updated.created_at, updated.id]);
        }
        self.items.retain(|i| i.id != updated.id);
        self.items.insert(0, Arc::new(updated));
        self.trim();
        self.changed();
    }
    /// None when the entry has gone meanwhile.
    pub fn update_text(&mut self, text: &str, item: &ClipItem) -> Result<Option<Arc<ClipItem>>, UpdateError> {
        if item.kind != ClipKind::Text {
            return Ok(None);
        }
        if text.chars().count() > MAX_TEXT {
            return Err(UpdateError::TooLong);
        }
        let db = self.db.as_ref().ok_or(UpdateError::WriteFailed)?;
        let moved =
            db.execute("UPDATE items SET text = ? WHERE id = ?", params![text, item.id]).map_err(|_| UpdateError::WriteFailed)?;
        if moved == 0 {
            return Ok(None);
        }
        let at = self.items.iter().position(|i| i.id == item.id);
        let edited = Arc::new(ClipItem { text: Some(text.into()), ..at.map_or(item, |i| &self.items[i]).clone() });
        match at {
            Some(i) => {
                self.items[i] = edited.clone();
                self.changed();
            }
            // Found on disk past the window, so only the last search still holds the old words.
            None => self.forget_matches(),
        }
        Ok(Some(edited))
    }
    pub fn remove(&mut self, item: &ClipItem) {
        if let Some(db) = &self.db {
            let _ = db.execute("DELETE FROM items WHERE id = ?", [&item.id]);
        }
        self.items.retain(|i| i.id != item.id);
        self.drop_matches(|i| i.id == item.id);
        self.changed();
        if let Some(path) = item.image_path.as_deref().filter(|p| self.owns(p)) {
            remove_blob(Path::new(path));
        }
    }
    /// A pin was kept on purpose, so it outlives this; `remove` is how to drop one.
    pub fn clear(&mut self) {
        self.generation += 1;
        self.capture += 1;
        self.delete("DELETE FROM items WHERE pinned_at IS NULL RETURNING image_path", &[]);
        self.items.retain(|i| i.is_pinned());
        self.forget_matches();
    }
    /// Runs a delete that hands back image paths, and removes the files we own away from the lock.
    fn delete(&self, sql: &str, args: &[&dyn rusqlite::ToSql]) -> usize {
        let Some(db) = &self.db else { return 0 };
        let gone = || -> rusqlite::Result<Vec<Option<String>>> {
            db.prepare_cached(sql)?.query_map(args, |r| r.get(0))?.collect()
        };
        let gone = gone().unwrap_or_default();
        let count = gone.len();
        let ours: Vec<String> = gone.into_iter().flatten().filter(|p| self.owns(p)).collect();
        if !ours.is_empty() {
            std::thread::spawn(move || ours.iter().for_each(|p| remove_blob(Path::new(p))));
        }
        count
    }
    pub fn prune(&mut self, now: f64) {
        let cutoff = now - self.max_age;
        if !cutoff.is_finite() {
            return;
        }
        let old = |i: &ClipItem| i.created_at < cutoff && !i.is_pinned();
        self.drop_matches(old);
        let gone = self.delete("DELETE FROM items WHERE created_at < ? AND pinned_at IS NULL RETURNING image_path", &[&cutoff]);
        let held = self.items.len();
        if self.items.iter().rfind(|i| !i.is_pinned()).is_some_and(|i| old(i)) {
            self.items.retain(|i| !old(i));
        }
        if gone > 0 || held != self.items.len() {
            self.changed();
        }
    }

    // ---- Reading

    pub fn item(&self, id: &str) -> Option<Arc<ClipItem>> {
        if let Some(i) = self.items.iter().find(|i| i.id == id) {
            return Some(i.clone());
        }
        let db = self.db.as_ref()?;
        let sql = format!("SELECT {COLUMNS} FROM items WHERE id = ?");
        db.query_row(&sql, [id], row).ok().flatten().map(Arc::new)
    }
    /// Whether a path lies in our own folder; only those files are ours to delete or copy.
    pub fn owns(&self, path: &str) -> bool {
        owns(&self.images, path)
    }

    /// Pinned entries first, then the rest, newest first.
    pub fn search(&self, query: &str, filter: ClipFilter) -> Rows {
        let q = query.trim();
        let mut memo = self.memo.borrow_mut();
        self.ask_for_text(&mut memo, q, filter);
        if let Some((mq, mf, rows)) = &memo.search {
            if mq == q && *mf == filter {
                return rows.clone();
            }
        }
        let all = self.unfiltered(&mut memo, q, filter);
        let rows = match filter {
            ClipFilter::All => all,
            _ => Arc::new(all.iter().filter(|i| filter.matches(i)).cloned().collect()),
        };
        memo.search = Some((q.into(), filter, rows.clone()));
        rows
    }
    pub fn index_of(&self, id: &str, query: &str, filter: ClipFilter) -> Option<usize> {
        self.search(query, filter).iter().position(|i| i.id == id)
    }
    /// The nth pinned entry on show.
    pub fn pinned(&self, n: usize, query: &str, filter: ClipFilter) -> Option<Arc<ClipItem>> {
        self.search(query, filter).get(n).filter(|i| i.is_pinned()).cloned()
    }
    /// Past the pins to the newest copy, or on the first match once something is typed.
    pub fn landing(&self, query: &str, filter: ClipFilter) -> usize {
        if !query.trim().is_empty() {
            return 0;
        }
        self.search(query, filter).iter().position(|i| !i.is_pinned()).unwrap_or(0)
    }

    fn unfiltered(&self, memo: &mut Memo, q: &str, filter: ClipFilter) -> Rows {
        if q.is_empty() {
            return memo.ordered.get_or_insert_with(|| Arc::new(self.pins().chain(self.loose()).collect())).clone();
        }
        // Pins are matched in memory: they are all here, and the limit could drop one.
        let mut pins: Vec<_> = self.pins().filter(|i| i.matches(q)).collect();
        let mut rest: Vec<_> = self.look_up(q).into_iter().filter(|i| !i.is_pinned()).collect();
        if !memo.text.matches.is_empty() {
            let seen: HashSet<&String> = pins.iter().chain(&rest).map(|i| &i.id).collect();
            let more: Vec<_> = memo.text.matches.iter().filter(|i| !seen.contains(&i.id)).cloned().collect();
            let (more_pins, more): (Vec<_>, Vec<_>) = more.into_iter().partition(|i| i.is_pinned());
            pins.extend(more_pins);
            pins.sort_by(|a, b| a.pinned_at.partial_cmp(&b.pinned_at).unwrap());
            // Recognised matches only fill what the ordinary ones leave of the limit.
            let left = SEARCH_LIMIT.saturating_sub(rest.iter().filter(|i| filter.matches(i)).count());
            rest.extend(more.into_iter().filter(|i| filter.matches(i)).take(left));
        }
        pins.extend(rest);
        Arc::new(pins)
    }
    fn pins(&self) -> impl Iterator<Item = Arc<ClipItem>> {
        let mut pins: Vec<_> = self.items.iter().filter(|i| i.is_pinned()).cloned().collect();
        pins.sort_by(|a, b| a.pinned_at.partial_cmp(&b.pinned_at).unwrap());
        pins.into_iter()
    }
    fn loose(&self) -> impl Iterator<Item = Arc<ClipItem>> + '_ {
        self.items.iter().filter(|i| !i.is_pinned()).cloned()
    }
    fn look_up(&self, q: &str) -> Vec<Arc<ClipItem>> {
        // The trigram index needs three characters.
        if let Some(db) = self.db.as_ref().filter(|_| q.chars().count() >= 3) {
            let found = || -> rusqlite::Result<Vec<Arc<ClipItem>>> {
                db.prepare_cached(&format!(
                    "SELECT i.id, i.kind, i.text, i.image_path, i.created_at, i.source_app, i.pinned_at FROM (
                       SELECT rowid FROM items_fts WHERE items_fts MATCH ? ORDER BY rowid DESC LIMIT {SEARCH_LIMIT}
                     ) f JOIN items i ON i.rowid = f.rowid ORDER BY f.rowid DESC"
                ))?
                .query_map([phrase(q)], row)?
                .filter_map(|r| r.transpose())
                .map(|r| r.map(Arc::new))
                .collect()
            };
            if let Ok(found) = found() {
                return found;
            }
        }
        self.items.iter().filter(|i| i.matches(q)).cloned().collect()
    }

    /// Something in the list moved; recognised matches stay on show while they are looked up again.
    fn changed(&mut self) {
        self.revision += 1;
        let memo = self.memo.get_mut();
        (memo.search, memo.ordered) = (None, None);
        let t = &mut memo.text;
        t.waiting = false;
        t.token += 1;
        t.stale = t.asked.is_some();
        if !t.matches.is_empty() {
            let current: HashMap<&str, &Arc<ClipItem>> = self.items.iter().map(|i| (i.id.as_str(), i)).collect();
            t.matches = Arc::new(t.matches.iter().map(|i| (*current.get(i.id.as_str()).unwrap_or(&i)).clone()).collect());
        }
    }
    fn forget_matches(&mut self) {
        self.revision += 1;
        let memo = self.memo.get_mut();
        (memo.search, memo.ordered) = (None, None);
        reset(&mut memo.text);
    }
    fn drop_matches(&mut self, gone: impl Fn(&ClipItem) -> bool) {
        let t = &mut self.memo.get_mut().text;
        if t.matches.iter().any(|i| gone(i)) {
            t.matches = Arc::new(t.matches.iter().filter(|i| !gone(i)).cloned().collect());
        }
    }

    // ---- Text in pictures and documents

    pub fn text_search_enabled(&self) -> bool {
        self.memo.borrow().text.enabled
    }
    /// False when the tables could not be made.
    pub fn set_text_search(&mut self, on: bool) -> bool {
        if on == self.text_search_enabled() {
            return true;
        }
        if on && !self.db.as_ref().is_some_and(|db| db.execute_batch(TEXT_SCHEMA).is_ok()) {
            return false;
        }
        self.memo.get_mut().text.enabled = on;
        self.generation += 1;
        self.forget_matches();
        true
    }
    /// Off while the palette is hidden, so nothing is looked up for nobody.
    pub fn set_text_search_active(&mut self, active: bool) {
        let t = &mut self.memo.get_mut().text;
        if std::mem::replace(&mut t.active, active) != active && t.enabled {
            self.forget_matches();
        }
    }
    fn ask_for_text(&self, memo: &mut Memo, q: &str, filter: ClipFilter) {
        let t = &mut memo.text;
        let reads = matches!(filter, ClipFilter::All | ClipFilter::Image | ClipFilter::File);
        if !t.enabled || !t.active || q.is_empty() || !reads {
            if t.asked.is_some() {
                reset(t);
                (memo.search, memo.ordered) = (None, None);
            }
            return;
        }
        let same = t.asked.as_ref().is_some_and(|(aq, af)| aq == q && *af == filter);
        if same && !t.stale {
            return;
        }
        if !same {
            t.matches = Default::default();
        }
        memo.search = None;
        (t.stale, t.waiting) = (false, true);
        t.asked = Some((q.into(), filter));
        t.token += 1;
    }
    /// The search the last list needs run, once.
    pub fn take_text_query(&mut self) -> Option<TextQuery> {
        let t = &mut self.memo.get_mut().text;
        if !std::mem::take(&mut t.waiting) {
            return None;
        }
        let (query, filter) = t.asked.clone()?;
        let short = query.chars().count() < 3;
        Some(TextQuery {
            token: t.token,
            db: self.path.clone(),
            residents: short.then(|| self.items.iter().map(|i| i.id.clone()).collect()),
            query,
            filter,
        })
    }
    /// Whether an answer to `token` is still wanted.
    pub fn wants(&self, token: u64) -> bool {
        self.memo.borrow().text.token == token
    }
    pub fn finish_text_query(&mut self, token: u64, matches: Vec<ClipItem>) -> bool {
        let memo = self.memo.get_mut();
        if memo.text.token != token {
            return false;
        }
        memo.text.matches = Arc::new(matches.into_iter().map(Arc::new).collect());
        memo.search = None;
        self.revision += 1;
        true
    }

    /// The newest picture or document nobody has read yet.
    pub fn next_extraction(&self, now: f64) -> Option<ClipItem> {
        let db = self.db.as_ref().filter(|_| self.text_search_enabled())?;
        let sql = format!(
            "SELECT {COLUMNS} FROM items WHERE kind IN ('image', 'file')
               AND id NOT IN (SELECT item_id FROM item_text)
               AND id NOT IN (SELECT item_id FROM item_text_failures WHERE attempts >= 3 OR retry_at > ?)
             ORDER BY rowid DESC LIMIT 1"
        );
        db.query_row(&sql, [now], row).ok().flatten()
    }
    pub fn next_retry(&self) -> Option<f64> {
        let db = self.db.as_ref().filter(|_| self.text_search_enabled())?;
        db.query_row("SELECT MIN(retry_at) FROM item_text_failures WHERE attempts < 3", [], |r| r.get(0)).ok().flatten()
    }
    pub fn extraction_failed(&mut self, id: &str, generation: u64, retry_at: f64) {
        if !self.text_search_enabled() || generation != self.generation {
            return;
        }
        if let Some(db) = &self.db {
            let _ = db.execute(
                "INSERT INTO item_text_failures(item_id, attempts, retry_at) SELECT id, 1, ?2 FROM items WHERE id = ?1
                 ON CONFLICT(item_id) DO UPDATE SET attempts = attempts + 1, retry_at = excluded.retry_at",
                params![id, retry_at],
            );
        }
    }
    /// Selects the row and doesn't name it, so an entry deleted meanwhile stays deleted.
    pub fn set_extracted_text(&mut self, text: &str, id: &str, generation: u64) -> bool {
        let Some(db) = self.db.as_ref().filter(|_| self.text_search_enabled() && generation == self.generation) else {
            return false;
        };
        let stored = db.execute(
            "INSERT OR IGNORE INTO item_text(item_id, text) SELECT id, ?2 FROM items WHERE id = ?1 AND kind IN ('image', 'file')",
            params![id, text],
        );
        if stored != Ok(1) {
            return false;
        }
        let _ = db.execute("DELETE FROM item_text_failures WHERE item_id = ?", [id]);
        self.changed();
        true
    }

    /// Smaller copies whose picture has gone.
    fn sweep_copies(&self) {
        let images = self.images.clone();
        std::thread::spawn(move || {
            for copy in std::fs::read_dir(copies_dir(&images)).into_iter().flatten().flatten() {
                let name = copy.file_name().to_string_lossy().into_owned();
                let blob = name.split_once('-').map_or(name.as_str(), |(_, blob)| blob);
                if !images.join(blob).exists() {
                    let _ = std::fs::remove_file(copy.path());
                }
            }
        });
    }

    // ---- Whole histories

    /// Every row, oldest first, on a connection of its own. False if it stopped early.
    pub fn for_each_stored(path: &Path, mut body: impl FnMut(ClipItem)) -> bool {
        connect(path).is_ok_and(|db| each(&db, &mut body).is_ok())
    }

    /// Adds rows not there yet and says how many, or none when nothing was written.
    /// With `adopt`, staged pictures move into that folder.
    pub fn import(path: &Path, adopt: Option<&Path>, items: impl IntoIterator<Item = ClipItem>) -> Option<usize> {
        let mut db = connect(path).ok()?;
        let mut adopted = vec![];
        let done = import(&mut db, adopt, items, &mut adopted);
        if done.is_none() {
            adopted.iter().for_each(|p| remove_blob(p));
        }
        done
    }

    /// Another computer's entries, merged by time. Hands back the ids that didn't land, to try again.
    pub fn apply_synced(
        path: &Path,
        images: &Path,
        arrivals: Vec<ClipItem>,
        blobs: &HashMap<String, Vec<u8>>,
        removed: &HashSet<String>,
    ) -> HashSet<String> {
        let (mut failed, mut written) = (HashSet::new(), vec![]);
        let arrivals: Vec<ClipItem> = arrivals
            .into_iter()
            .filter(|i| {
                let Some((path, data)) = i.image_path.as_ref().and_then(|p| Some((p, blobs.get(p)?))) else { return true };
                if std::fs::write(path, data).is_err() {
                    failed.insert(i.id.clone());
                    return false;
                }
                written.push(PathBuf::from(path));
                true
            })
            .collect();
        match connect(path).and_then(|mut db| merge(&mut db, images, &arrivals, removed)) {
            // A picture goes only once its row's delete is certain.
            Ok(orphans) => orphans.iter().for_each(|p| remove_blob(Path::new(p))),
            Err(_) => {
                written.iter().for_each(|p| remove_blob(p));
                failed.extend(arrivals.into_iter().map(|i| i.id));
                failed.extend(removed.iter().cloned());
            }
        }
        failed
    }
}

fn reset(t: &mut TextSearch) {
    (t.asked, t.stale, t.waiting) = (None, false, false);
    t.token += 1;
    t.matches = Default::default();
}
fn owns(images: &Path, path: &str) -> bool {
    Path::new(path).parent() == Some(images)
}

// ---- Pictures and their smaller copies

/// A row's tile, and the preview.
pub const COPY_SIZES: [u32; 2] = [256, 1080];
fn copies_dir(images: &Path) -> PathBuf {
    images.join(".thumbnails")
}
pub fn copy_path(blob: &Path, size: u32) -> PathBuf {
    let name = blob.file_name().unwrap_or_default().to_string_lossy();
    copies_dir(blob.parent().unwrap_or(Path::new(""))).join(format!("{size}-{name}"))
}
fn remove_blob(blob: &Path) {
    let _ = std::fs::remove_file(blob);
    for size in COPY_SIZES {
        let _ = std::fs::remove_file(copy_path(blob, size));
    }
}

// ---- Bulk work

fn each(db: &Connection, body: &mut impl FnMut(ClipItem)) -> rusqlite::Result<()> {
    let mut stmt = db.prepare(&format!("SELECT {COLUMNS} FROM items ORDER BY rowid"))?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        if let Some(item) = row(r)? {
            body(item);
        }
    }
    Ok(())
}
/// Hashed and never held: a whole history's words must not sit in memory to find doubles.
fn key(i: &ClipItem) -> u64 {
    let mut h = DefaultHasher::new();
    i.kind.hash(&mut h);
    if i.kind == ClipKind::Image { &i.image_path } else { &i.text }.hash(&mut h);
    h.finish()
}
fn same_file(a: &Path, b: &Path) -> bool {
    let regular = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file());
    regular(a) && matches!((std::fs::read(a), std::fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

fn import(db: &mut Connection, adopt: Option<&Path>, items: impl IntoIterator<Item = ClipItem>, adopted: &mut Vec<PathBuf>) -> Option<usize> {
    let mut keys = HashSet::new();
    each(db, &mut |i| {
        keys.insert(key(&i));
    })
    .ok()?;
    let tx = db.transaction().ok()?;
    let mut inserted = 0;
    for mut item in items {
        let staged = item.image_path.clone().filter(|_| item.kind == ClipKind::Image).map(PathBuf::from);
        if let (Some(folder), Some(staged)) = (adopt, &staged) {
            item.image_path = Some(folder.join(staged.file_name()?).to_string_lossy().into_owned());
        }
        if !keys.insert(key(&item)) {
            continue;
        }
        if let (Some(folder), Some(staged)) = (adopt, &staged) {
            let mut to = PathBuf::from(item.image_path.as_ref()?);
            if to != *staged && !same_file(&to, staged) {
                if to.exists() {
                    if restored_before(&tx, folder, staged, item.created_at) {
                        continue;
                    }
                    to = folder.join(format!("{}.png", uuid::Uuid::new_v4()));
                    item.image_path = Some(to.to_string_lossy().into_owned());
                }
                if std::fs::rename(staged, &to).is_err() {
                    std::fs::copy(staged, &to).ok()?;
                }
                adopted.push(to);
            }
        }
        insert_row(&tx, INSERT, &item).ok().filter(|n| *n == 1)?;
        inserted += 1;
    }
    tx.commit().ok()?;
    Some(inserted)
}
fn restored_before(db: &Connection, images: &Path, staged: &Path, created_at: f64) -> bool {
    let paths = || -> rusqlite::Result<Vec<String>> {
        db.prepare("SELECT image_path FROM items WHERE created_at = ? AND kind = 'image'")?
            .query_map([created_at], |r| r.get(0))?
            .collect()
    };
    paths().unwrap_or_default().iter().any(|p| owns(images, p) && same_file(Path::new(p), staged))
}

fn merge(db: &mut Connection, images: &Path, arrivals: &[ClipItem], removed: &HashSet<String>) -> rusqlite::Result<Vec<String>> {
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut orphans = vec![];
    for id in removed {
        let path: Option<Option<String>> =
            tx.query_row("DELETE FROM items WHERE id = ? RETURNING image_path", [id], |r| r.get(0)).optional()?;
        orphans.extend(path.flatten().filter(|p| owns(images, p)));
    }
    let upsert =
        format!("{INSERT} ON CONFLICT(id) DO UPDATE SET created_at = excluded.created_at, pinned_at = excluded.pinned_at");
    for item in arrivals {
        insert_row(&tx, &upsert, item)?;
    }
    // Every row from the earliest arrival on moves to a fresh place, in the order of time.
    if let Some(since) = arrivals.iter().map(|i| i.created_at).reduce(f64::min) {
        let ids: Vec<String> = tx
            .prepare("SELECT id FROM items WHERE created_at >= ? ORDER BY created_at, rowid")?
            .query_map([since], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut place = tx.prepare(&format!("UPDATE items SET rowid = {NEXT_ROW} WHERE id = ?"))?;
        for id in ids {
            place.execute([id])?;
        }
    }
    tx.commit()?;
    Ok(orphans)
}

impl TextQuery {
    /// Newest first, pins leading in their order. `wanted` turning false ends it early.
    pub fn run(&self, wanted: impl Fn() -> bool + Send + 'static) -> Vec<ClipItem> {
        self.matches(wanted).unwrap_or_default()
    }
    fn matches(&self, wanted: impl Fn() -> bool + Send + 'static) -> rusqlite::Result<Vec<ClipItem>> {
        let db = connect(&self.db)?;
        db.execute_batch("PRAGMA cache_size=-2048")?;
        db.progress_handler(1000, Some(move || !wanted()));
        let kind = match self.filter {
            ClipFilter::Image => "i.kind = 'image'",
            ClipFilter::File => "i.kind = 'file'",
            _ => "1",
        };
        let columns = "i.id, i.kind, i.text, i.image_path, i.created_at, i.source_app, i.pinned_at";
        let short = self.residents.is_some();
        let sql = if short {
            format!(
                "SELECT {columns}, t.text FROM item_text t JOIN items i ON i.id = t.item_id WHERE {kind}
                 ORDER BY i.pinned_at IS NULL, i.pinned_at, i.rowid DESC"
            )
        } else {
            format!(
                "SELECT * FROM (
                   SELECT {columns}, NULL AS words, i.rowid AS rid FROM items i WHERE i.pinned_at IS NULL AND i.rowid IN (
                     SELECT i.rowid FROM item_text_fts f JOIN item_text t ON t.rowid = f.rowid JOIN items i ON i.id = t.item_id
                     WHERE item_text_fts MATCH ?1 AND {kind} ORDER BY i.rowid DESC
                     LIMIT {SEARCH_LIMIT} + (SELECT COUNT(*) FROM items WHERE pinned_at IS NOT NULL))
                   UNION ALL
                   SELECT {columns}, t.text AS words, i.rowid AS rid FROM items i JOIN item_text t ON t.item_id = i.id
                     WHERE i.pinned_at IS NOT NULL AND {kind}
                 ) ORDER BY pinned_at IS NULL, pinned_at, rid DESC"
            )
        };
        let mut stmt = db.prepare(&sql)?;
        let mut rows = if short { stmt.query([])? } else { stmt.query([phrase(&self.query)])? };
        let (mut out, mut loose) = (vec![], 0);
        while let Some(r) = rows.next()? {
            let Some(item) = row(r)? else { continue };
            if self.residents.as_ref().is_some_and(|ids| !ids.contains(&item.id)) {
                continue;
            }
            if short || item.is_pinned() {
                let words: Option<String> = r.get(7)?;
                if !words.is_some_and(|w| contains(&w, &self.query)) {
                    continue;
                }
            }
            loose += usize::from(!item.is_pinned());
            out.push(item);
            if loose == SEARCH_LIMIT {
                break;
            }
        }
        Ok(out)
    }
}
