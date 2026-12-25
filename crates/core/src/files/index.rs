//! The search itself: the index file, and over it what has changed on disk since.

use super::crawl::{list, walk, Child, Disk, Entry, Listing};
use super::query::{self, folder_terms, hits, name_mask, score, score_holding, Prepared, PRIOR_WEIGHT};
use super::snapshot::{Snapshot, View};
use super::{join, name_of, parent, FileResult, Filter, Policy};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, Mutex};

/// Past this many changes a fresh index costs less than carrying them.
const REBUILD_THRESHOLD: usize = 100_000;

#[derive(Clone)]
struct Added {
    child: Child,
    mask: u64,
}
impl Added {
    fn is_recent(&self) -> bool {
        self.child.prior == 2 && !self.child.is_directory
    }
}

#[derive(Clone, Default)]
struct State {
    snapshot: Option<Arc<Snapshot>>,
    policy: Option<Arc<Policy>>,
    dead: Vec<u64>,
    dead_count: usize,
    added: HashMap<String, Added>,
    added_children: HashMap<String, HashSet<String>>,
    recent_revision: u64,
}
impl State {
    fn is_dead(&self, i: usize) -> bool {
        self.dead[i >> 6] & (1 << (i & 63)) != 0
    }
    fn kill(&mut self, i: usize, v: &View) {
        for i in std::iter::once(i).chain(v.subtree(i)) {
            if !self.is_dead(i) {
                self.dead[i >> 6] |= 1 << (i & 63);
                self.dead_count += 1;
                self.recent_revision += (v.prior(i) == 2 && !v.is_directory(i)) as u64;
            }
        }
    }
    fn add(&mut self, path: String, child: Child) {
        let entry = Added { mask: name_mask(child.name.as_bytes()), child };
        self.recent_revision += entry.is_recent() as u64;
        self.added_children.entry(parent(&path).into()).or_default().insert(entry.child.name.clone());
        self.added.insert(path, entry);
    }
    fn remove(&mut self, path: &str, is_directory: bool) {
        if let Some(e) = self.added.remove(path) {
            if let Some(names) = self.added_children.get_mut(parent(path)) {
                names.remove(&e.child.name);
            }
            self.recent_revision += e.is_recent() as u64;
        }
        if is_directory {
            let prefix = join(path, "");
            let mut recent = 0;
            self.added.retain(|k, e| {
                let gone = k.starts_with(&prefix);
                recent += (gone && e.is_recent()) as u64;
                !gone
            });
            self.added_children.retain(|k, _| k != path && !k.starts_with(&prefix));
            self.recent_revision += recent;
        }
    }
}

#[derive(Default)]
struct Changes {
    kills: Vec<usize>,
    removals: Vec<(String, bool)>,
    additions: Vec<(String, Child)>,
}

/// Shared between the app, the search threads and the one that follows the disk.
pub struct FileIndex {
    state: Mutex<Arc<State>>,
    disk: Arc<dyn Disk>,
}

struct Ranked {
    score: i64,
    path: String,
    is_directory: bool,
}

impl FileIndex {
    pub fn new(disk: Arc<dyn Disk>) -> Self {
        Self { state: Default::default(), disk }
    }
    fn state(&self) -> Arc<State> {
        self.state.lock().unwrap().clone()
    }
    pub fn snapshot(&self) -> Option<Arc<Snapshot>> {
        self.state().snapshot.clone()
    }
    pub fn item_count(&self) -> usize {
        let s = self.state();
        s.snapshot.as_ref().map_or(0, |n| n.entry_count - n.root_count - s.dead_count + s.added.len())
    }
    /// Moves only when a file that Recent can list comes, goes or is saved.
    pub fn recent_revision(&self) -> u64 {
        self.state().recent_revision
    }
    pub fn replace(&self, snapshot: Option<Arc<Snapshot>>, policy: Option<Arc<Policy>>) {
        let words = snapshot.as_ref().map_or(0, |s| s.entry_count.div_ceil(64));
        *self.state.lock().unwrap() = Arc::new(State { snapshot, policy, dead: vec![0; words], ..Default::default() });
    }

    pub fn search(&self, q: &Prepared, filter: Filter) -> Vec<FileResult> {
        let s = self.state();
        let Some(policy) = &s.policy else { return vec![] };
        let place = q.location.as_ref().and_then(|l| self.place(l, filter, &policy.home));
        let Some(snapshot) = s.snapshot.as_ref().filter(|_| !q.terms.is_empty()) else {
            return place.into_iter().collect();
        };
        let v = snapshot.view();
        let mut found = results(named(q, filter, &s, &v, snapshot.name_count), query::RESULT_LIMIT, &policy.home);
        if q.reaches_folders() && found.len() < query::RESULT_LIMIT {
            let limit = query::RESULT_LIMIT - found.len();
            found.extend(results(through_folders(q, filter, &s, &v, snapshot, limit), limit, &policy.home));
        }
        if let Some(place) = place {
            found.retain(|r| r.path != place.path);
            found.truncate(query::RESULT_LIMIT - 1);
            found.insert(0, place);
        }
        found
    }
    /// A typed path answers from the disk, listed or not.
    fn place(&self, location: &str, filter: Filter, home: &str) -> Option<FileResult> {
        let path = match location.strip_prefix('~') {
            Some(rest) => format!("{home}{rest}"),
            None => location.to_owned(),
        };
        if path.contains('\0') {
            return None;
        }
        let (path, is_directory) = self.disk.place(&path).filter(|(_, d)| *d || !path.ends_with('/'))?;
        filter.accepts(name_of(&path), is_directory).then(|| FileResult::new(&path, is_directory, home))
    }

    /// The newest of the person's own files.
    pub fn recent(&self, filter: Filter) -> Vec<FileResult> {
        let s = self.state();
        let (Some(snapshot), Some(policy)) = (&s.snapshot, &s.policy) else { return vec![] };
        let v = snapshot.view();
        let limit = query::RECENT_LIMIT;
        let base = collect(v.root_count..v.entry_count, limit, |range, top| {
            for i in range {
                if v.prior(i) == 2 && !v.is_directory(i) && top.wants(v.mtime(i) as i64) && !s.is_dead(i) && filter.accepts(v.text(i), false)
                {
                    top.insert(v.mtime(i) as i64, i);
                }
            }
        });
        let mut found = ranked(base, &v);
        for (path, e) in s.added.iter().filter(|(_, e)| e.is_recent() && filter.accepts(&e.child.name, false)) {
            found.push(Ranked { score: e.child.mtime as i64, path: path.clone(), is_directory: false });
        }
        results(found, limit, &policy.home)
    }

    /// Lists a folder again and takes in what changed. Harmless to repeat; true asks for a new index.
    pub fn apply(&self, folder: &str, recursive: bool) -> bool {
        let current = self.state();
        let Some((snapshot, changes)) = self.diff(&current, folder, recursive) else {
            return false;
        };
        drop(current);
        let mut state = self.state.lock().unwrap();
        // A new index landed meanwhile, and it is newer than this change.
        if !state.snapshot.as_ref().is_some_and(|s| Arc::ptr_eq(s, &snapshot)) {
            return false;
        }
        let state = Arc::make_mut(&mut state);
        let v = snapshot.view();
        changes.kills.into_iter().for_each(|i| state.kill(i, &v));
        changes.removals.iter().for_each(|(path, is_directory)| state.remove(path, *is_directory));
        changes.additions.into_iter().for_each(|(path, child)| state.add(path, child));
        state.dead_count + state.added.len() > REBUILD_THRESHOLD
    }
    fn diff(&self, s: &State, folder: &str, recursive: bool) -> Option<(Arc<Snapshot>, Changes)> {
        let (snapshot, policy) = (s.snapshot.clone()?, s.policy.clone()?);
        let v = snapshot.view();
        let overlay = s.added.get(folder);
        let base = if overlay.is_none() { v.lookup(folder).filter(|i| v.is_directory(*i) && !s.is_dead(*i)) } else { None };
        let prior = match overlay {
            Some(o) => o.child.is_directory.then_some(o.child.prior)?,
            None => v.prior(base?),
        };
        let listing = list(&*self.disk, folder, prior, &policy)?.sorted();
        let mut d = Diff { folder, s, v: &v, listing: &listing, changes: Changes::default() };
        if recursive {
            d.start_over(base);
        } else {
            d.compare(base);
        }
        let mut changes = d.changes;
        let new_folders: Vec<_> =
            changes.additions.iter().filter(|(_, c)| c.is_directory).map(|(p, c)| (p.clone(), c.prior)).collect();
        for (path, prior) in new_folders {
            changes.additions.extend(walk(&*self.disk, &path, prior, &policy));
        }
        let is_empty = changes.kills.is_empty() && changes.removals.is_empty() && changes.additions.is_empty();
        (!is_empty).then_some((snapshot, changes))
    }
}

struct Diff<'a> {
    folder: &'a str,
    s: &'a State,
    v: &'a View<'a>,
    listing: &'a Listing,
    changes: Changes,
}
impl Diff<'_> {
    /// Both sides are sorted by name, so one pass over the two finds every difference.
    fn compare(&mut self, base: Option<usize>) {
        let none = HashSet::new();
        let overlay = self.s.added_children.get(self.folder).unwrap_or(&none);
        let rows = base.map_or(0..0, |b| self.v.children(b));
        let (mut row, mut seen) = (rows.start, 0);
        for e in &self.listing.entries {
            let name = self.listing.name(e);
            while row < rows.end && self.v.name(row) < name {
                self.kill(row);
                row += 1;
            }
            if row < rows.end && self.v.name(row) == name {
                let same = row;
                row += 1;
                if !self.s.is_dead(same) {
                    if self.has_changed(same, e) {
                        self.kill(same);
                        self.add(e);
                    }
                    continue;
                }
            }
            if overlay.contains(self.listing.text(e)) {
                seen += 1;
                self.update(e);
            } else {
                self.add(e);
            }
        }
        (row..rows.end).for_each(|r| self.kill(r));
        if seen < overlay.len() {
            let on_disk: HashSet<&str> = self.listing.entries.iter().map(|e| self.listing.text(e)).collect();
            overlay.iter().filter(|n| !on_disk.contains(n.as_str())).for_each(|n| self.remove_added(n));
        }
    }
    /// For a change that lost its detail: everything beneath the folder is listed afresh.
    fn start_over(&mut self, base: Option<usize>) {
        base.map_or(0..0, |b| self.v.children(b)).for_each(|r| self.kill(r));
        self.s.added_children.get(self.folder).into_iter().flatten().for_each(|n| self.remove_added(n));
        self.listing.entries.iter().for_each(|e| self.add(e));
    }
    /// Only Recent reads a date, and it lists the person's own files alone.
    fn has_changed(&self, row: usize, e: &Entry) -> bool {
        self.v.is_directory(row) != e.is_directory
            || (!e.is_directory && self.v.prior(row) == 2 && self.v.mtime(row) != e.mtime)
    }
    fn update(&mut self, e: &Entry) {
        let path = join(self.folder, self.listing.text(e));
        match self.s.added.get(&path).map(|a| &a.child) {
            Some(old) if old.is_directory != e.is_directory => {
                self.changes.removals.push((path, old.is_directory));
                self.add(e);
            }
            Some(old) if e.is_directory || old.prior != 2 || old.mtime == e.mtime => {}
            _ => self.add(e),
        }
    }
    /// A folder that has gone takes along whatever was added beneath it.
    fn kill(&mut self, row: usize) {
        if !self.s.is_dead(row) {
            self.changes.kills.push(row);
            if self.v.is_directory(row) {
                self.changes.removals.push((join(self.folder, self.v.text(row)), true));
            }
        }
    }
    fn remove_added(&mut self, name: &str) {
        let path = join(self.folder, name);
        let is_directory = self.s.added.get(&path).is_some_and(|a| a.child.is_directory);
        self.changes.removals.push((path, is_directory));
    }
    fn add(&mut self, e: &Entry) {
        let child = Child::new(self.listing, e);
        self.changes.additions.push((join(self.folder, &child.name), child));
    }
}

/// Names that hold every term.
fn named(q: &Prepared, filter: Filter, s: &State, v: &View, name_count: usize) -> Vec<Ranked> {
    const NO: i32 = i32::MIN;
    let scores = fill(name_count, NO, |id| {
        let mask = v.mask(id);
        if mask & q.mask == q.mask {
            score(q, v.name_of_id(id), mask, 0).unwrap_or(NO)
        } else {
            NO
        }
    });
    let mut found = vec![];
    if scores.iter().any(|n| *n != NO) {
        let base = collect(v.root_count..v.entry_count, query::RESULT_LIMIT, |range, top| {
            for i in range {
                let score = scores[v.name_id(i)];
                if score == NO {
                    continue;
                }
                let score = (score + PRIOR_WEIGHT * v.prior(i) as i32) as i64;
                if top.wants(score) && !s.is_dead(i) && filter.accepts(v.text(i), v.is_directory(i)) {
                    top.insert(score, i);
                }
            }
        });
        found = ranked(base, v);
    }
    for (path, e) in s.added.iter().filter(|(_, e)| e.mask & q.mask == q.mask) {
        let Some(score) = score(q, e.child.name.as_bytes(), e.mask, e.child.prior) else { continue };
        if filter.accepts(&e.child.name, e.child.is_directory) {
            found.push(Ranked { score: score as i64, path: path.clone(), is_directory: e.child.is_directory });
        }
    }
    found
}
/// Names that hold some of the terms, in folders that hold the rest.
fn through_folders(q: &Prepared, filter: Filter, s: &State, v: &View, snapshot: &Snapshot, limit: usize) -> Vec<Ranked> {
    let every = q.every_term();
    let names = fill(snapshot.name_count, Default::default(), |id| hits(q, v.name_of_id(id), v.mask(id)));
    // A folder is numbered before those inside it, so one pass forward completes them all.
    let mut folders = vec![0u8; snapshot.folder_count];
    v.each_folder(v.root_count..v.entry_count, |i, f| folders[f] = names[v.name_id(i)].starting_words);
    for f in 0..folders.len() {
        if folders[f] != 0 {
            let inherited = folders[f];
            v.folders(v.children_of_folder(f)).for_each(|child| folders[child] |= inherited);
        }
    }
    let base = collect(0..snapshot.folder_count, limit, |range, top| {
        for f in range.filter(|f| folders[*f] != 0) {
            for i in v.children_of_folder(f) {
                let id = v.name_id(i);
                let held = names[id].held;
                if held == 0 || held == every || held | folders[f] != every || s.is_dead(i) {
                    continue;
                }
                let score = score_holding(q, v.name(i), v.mask(id), held, v.prior(i));
                if let Some(score) = score.filter(|_| filter.accepts(v.text(i), v.is_directory(i))) {
                    top.insert(score as i64, i);
                }
            }
        }
    });
    let mut found = ranked(base, v);
    let roots = v.roots();
    for (path, e) in &s.added {
        let name = e.child.name.as_bytes();
        let held = hits(q, name, e.mask).held;
        if held == 0 || held == every || held | folder_terms(path, &roots, q) != every {
            continue;
        }
        let score = score_holding(q, name, e.mask, held, e.child.prior);
        if let Some(score) = score.filter(|_| filter.accepts(&e.child.name, e.child.is_directory)) {
            found.push(Ranked { score: score as i64, path: path.clone(), is_directory: e.child.is_directory });
        }
    }
    found
}

fn ranked(hits: Vec<(i64, usize)>, v: &View) -> Vec<Ranked> {
    hits.into_iter().map(|(score, i)| Ranked { score, path: v.path(i), is_directory: v.is_directory(i) }).collect()
}
/// Best first, then the shorter path, then by the alphabet.
fn results(mut found: Vec<Ranked>, limit: usize, home: &str) -> Vec<FileResult> {
    found.sort_by_cached_key(|r| (std::cmp::Reverse(r.score), r.path.chars().count(), r.path.clone()));
    found.iter().take(limit).map(|r| FileResult::new(&r.path, r.is_directory, home)).collect()
}

fn chunk_size(length: usize) -> usize {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    length.div_ceil((length / 32_768).clamp(1, cores)).max(1)
}
/// One value for each number below `length`, worked out on every core.
fn fill<T: Copy + Send>(length: usize, empty: T, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = vec![empty; length];
    let size = chunk_size(length);
    let work = |(n, part): (usize, &mut [T])| part.iter_mut().enumerate().for_each(|(i, slot)| *slot = f(n * size + i));
    if size >= length {
        out.chunks_mut(size).enumerate().for_each(work);
    } else {
        std::thread::scope(|s| {
            for part in out.chunks_mut(size).enumerate() {
                s.spawn(|| work(part));
            }
        });
    }
    out
}
/// Only the best overall come back, so no more paths are put together than can be shown.
fn collect(range: Range<usize>, limit: usize, scan: impl Fn(Range<usize>, &mut Top) + Sync) -> Vec<(i64, usize)> {
    let size = chunk_size(range.len());
    let one = |start: usize| {
        let mut top = Top { limit, hits: vec![], floor: i64::MIN };
        scan(start..(start + size).min(range.end), &mut top);
        top.trim();
        top.hits
    };
    let starts = range.clone().step_by(size);
    let mut hits: Vec<(i64, usize)> = if size >= range.len() {
        starts.flat_map(one).collect()
    } else {
        std::thread::scope(|s| {
            let one = &one;
            let running: Vec<_> = starts.map(|start| s.spawn(move || one(start))).collect();
            running.into_iter().flat_map(|t| t.join().unwrap()).collect()
        })
    };
    hits.sort_by_key(|(score, i)| (std::cmp::Reverse(*score), *i));
    hits.truncate(limit);
    hits
}
struct Top {
    limit: usize,
    hits: Vec<(i64, usize)>,
    floor: i64,
}
impl Top {
    fn wants(&self, score: i64) -> bool {
        score > self.floor
    }
    fn insert(&mut self, score: i64, i: usize) {
        if self.wants(score) {
            self.hits.push((score, i));
            if self.hits.len() >= self.limit * 4 {
                self.trim();
                self.floor = self.hits[self.limit - 1].0;
            }
        }
    }
    fn trim(&mut self) {
        self.hits.sort_by_key(|h| std::cmp::Reverse(h.0));
        self.hits.truncate(self.limit);
    }
}
