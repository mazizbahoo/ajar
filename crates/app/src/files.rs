//! File search: keeping the index, running searches, and what can be done with a file.
//!
//! The index is a file of names made by a helper process. The disk is followed while the app runs; what
//! changed while it did not is found by listing the folders again in the background at each start.

use crate::dialog::{Dialog, Tone};
use crate::Core;
use ajar_core::files::crawl::Disk;
use ajar_core::files::session::{Job, Session};
use ajar_core::files::snapshot::Snapshot;
use ajar_core::files::{self, query, FileIndex, FileResult, Filter, IgnoreList, Policy, Request};
use ajar_core::launcher::stores::Favorites;
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::disk::LocalDisk;
use ajar_platform::{file_index, Clip, DiskChange, Error, Platform};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Off,
    Building { items: usize },
    Ready { items: usize, built_at: f64 },
    Failed,
}
impl Status {
    pub fn view(&self) -> Value {
        match self {
            Self::Off => json!({ "state": "off" }),
            Self::Building { items } => json!({ "state": "building", "items": items }),
            Self::Ready { items, built_at } => json!({ "state": "ready", "items": items, "builtAt": built_at }),
            Self::Failed => json!({ "state": "failed" }),
        }
    }
}

/// Waits between a change that needs a new index and the making of it.
const SETTLE: Duration = Duration::from_secs(1);
/// The disk asked for a new index by itself. A longer wait, or a busy disk would have us list it without end.
const CALM: Duration = Duration::from_secs(10);

type Turn = Arc<AtomicBool>;

pub struct Files {
    pub index: Arc<FileIndex>,
    pub session: Session,
    pub status: Status,
    /// An index is open, so searches answer even while a new one is made.
    pub has_index: bool,
    /// Moves with the results, for whoever keeps rows made from them.
    pub revision: u64,
    policy: Option<Arc<Policy>>,
    enabled: bool,
    folder: PathBuf,
    /// The index being made; set to true, it stops.
    build: Option<Turn>,
    watcher: Option<Box<dyn Send>>,
    /// Folders that changed while an index was made, which it may have missed.
    missed: Arc<Mutex<Option<HashMap<String, bool>>>>,
    refreshing: bool,
    recent_is_stale: bool,
}
impl Files {
    pub fn new(data: &Path) -> Self {
        Self {
            index: Arc::new(FileIndex::new(Arc::new(ajar_platform::disk::LocalDisk))),
            session: Session::default(),
            status: Status::Off,
            has_index: false,
            revision: 0,
            policy: None,
            enabled: false,
            folder: data.join("FileIndex"),
            build: None,
            watcher: None,
            missed: Default::default(),
            refreshing: false,
            recent_is_stale: false,
        }
    }
    fn is_building(&self, turn: &Turn) -> bool {
        self.build.as_ref().is_some_and(|b| Arc::ptr_eq(b, turn))
    }
    fn stop_build(&mut self) {
        if let Some(turn) = self.build.take() {
            turn.store(true, Ordering::SeqCst);
        }
        *self.missed.lock().unwrap() = None;
    }
}

/// The stored index that fits `policy`, newest first.
fn stored(folder: &Path, policy: &Policy) -> Option<Snapshot> {
    index_files(folder, None).into_iter().rev().find_map(|f| file_index::open(&f).filter(|s| s.fingerprint == policy.fingerprint))
}
/// Every index file but `keep`, oldest first.
fn index_files(folder: &Path, keep: Option<&Path>) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<PathBuf> = entries.map(|e| e.path()).filter(|p| Some(p.as_path()) != keep).collect();
    all.sort();
    all
}

impl Core {
    // ---- Settings

    pub(crate) fn apply_files_enabled(&mut self) {
        let on = self.defaults.bool(Key::FileSearchEnabled);
        if on == self.files.enabled {
            return;
        }
        self.files.enabled = on;
        if on {
            return self.activate_index();
        }
        self.reset_index(None);
        self.files.session.cancel();
        self.set_index_status(Status::Off);
        if self.palette.mode() == PaletteMode::FileSearch {
            self.palette.prepare(PaletteMode::Launcher);
        }
        // An index of every file name is not something to leave behind once it is unused.
        let folder = self.files.folder.clone();
        std::thread::spawn(move || {
            for _ in 0..20 {
                // Windows keeps a file that a search still has open.
                if !folder.exists() || std::fs::remove_dir_all(&folder).is_ok() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        });
    }
    pub(crate) fn apply_files_policy(&mut self) {
        let scopes = if self.defaults.get(Key::FileSearchScopes).is_array() {
            self.defaults.list(Key::FileSearchScopes)
        } else {
            files::DEFAULT_SCOPES.map(String::from).to_vec()
        };
        let policy = Policy::new(Request {
            scopes,
            ignore_patterns: IgnoreList::patterns(
                &self.defaults.list(Key::FileSearchIgnorePatterns),
                &self.defaults.list(Key::FileSearchRemovedDefaultPatterns),
            ),
            includes_hidden_files: self.defaults.bool(Key::FileSearchIncludesHiddenFiles),
            home_directory: files::standardize(&self.cx.platform.home_folder()),
        });
        if self.files.policy.as_deref() == Some(&policy) {
            return;
        }
        let previous = self.files.policy.replace(Arc::new(policy));
        if !self.files.enabled {
            return;
        }
        let policy = self.files.policy.clone().unwrap_or_else(|| unreachable!("just set"));
        let Some(previous) = previous.filter(|_| !policy.roots.is_empty()) else {
            return self.activate_index();
        };
        if previous.roots != policy.roots {
            // What is no longer searched must not be found, not even until the new index is there.
            self.reset_index(Some(policy));
        }
        self.build_index(SETTLE);
    }
    pub(crate) fn files_setting_changed(&mut self, key: Key) {
        match key {
            Key::FileSearchEnabled => self.apply_files_enabled(),
            Key::FileSearchScopes
            | Key::FileSearchIgnorePatterns
            | Key::FileSearchRemovedDefaultPatterns
            | Key::FileSearchIncludesHiddenFiles => self.apply_files_policy(),
            Key::FileSearchShowInLauncher if self.palette.mode() == PaletteMode::Launcher => self.search_files_from_launcher(),
            _ => {}
        }
    }

    // ---- The index

    fn set_index_status(&mut self, status: Status) {
        if self.files.status != status {
            self.files.status = status;
            self.cx.host.emit("settings", "fileIndex", self.files.status.view());
        }
    }
    fn activate_index(&mut self) {
        let Some(policy) = self.files.policy.clone().filter(|_| self.files.enabled) else { return };
        if policy.roots.is_empty() {
            self.reset_index(Some(policy));
            let built_at = self.now();
            return self.set_index_status(Status::Ready { items: 0, built_at });
        }
        if self.files.index.snapshot().is_some_and(|s| s.fingerprint == policy.fingerprint) {
            return;
        }
        match stored(&self.files.folder, &policy) {
            Some(snapshot) => {
                self.take_index(snapshot);
                let roots = self.files.index.snapshot().map(|s| s.view().roots()).unwrap_or_default();
                self.watch_index(roots);
                // Catches up with what changed while the app was closed, once Windows has settled.
                self.build_index(CALM);
            }
            None => {
                self.files.index.replace(None, Some(policy));
                self.index_changed();
                self.build_index(Duration::ZERO);
            }
        }
    }
    pub fn rebuild_index(&mut self) {
        if self.files.enabled && self.files.policy.as_ref().is_some_and(|p| !p.roots.is_empty()) {
            self.build_index(Duration::ZERO);
        }
    }
    fn reset_index(&mut self, policy: Option<Arc<Policy>>) {
        self.files.stop_build();
        self.files.watcher = None;
        self.files.recent_is_stale = false;
        self.files.index.replace(None, policy);
        self.files.has_index = false;
        self.index_changed();
    }
    fn take_index(&mut self, snapshot: Snapshot) {
        let built_at = snapshot.built_at;
        self.files.index.replace(Some(Arc::new(snapshot)), self.files.policy.clone());
        self.files.has_index = true;
        self.set_index_status(Status::Ready { items: self.files.index.item_count(), built_at });
        self.index_changed();
    }
    fn index_changed(&mut self) {
        let jobs = self.files.session.refresh(!self.files.has_index);
        self.files.revision += 1;
        jobs.into_iter().for_each(|j| self.run_search(Some(j)));
    }

    /// Follows the folders from now on, by the names the index has for them: only those are found in it again.
    /// A newer index replaces the watcher with the folders it covers.
    fn watch_index(&mut self, roots: Vec<String>) {
        self.files.watcher = None;
        let (index, missed, app) = (self.files.index.clone(), self.files.missed.clone(), self.cx.app.clone());
        let watched = roots.clone();
        let changed = move |changes: Vec<DiskChange>| {
            if let Some(missed) = &mut *missed.lock().unwrap() {
                for change in &changes {
                    if let DiskChange::Folder { path, recursive } = change {
                        *missed.entry(path.clone()).or_default() |= recursive;
                    }
                }
            }
            let before = (index.item_count(), index.recent_revision());
            let rebuild = changes.iter().fold(false, |rebuild, change| rebuild | must_rebuild(&index, &roots, change));
            let after = (index.item_count(), index.recent_revision());
            // Most changes touch neither the count nor Recent, and nobody needs to hear of them.
            if !rebuild && before == after {
                return;
            }
            if let Some(app) = app.upgrade() {
                app.with(|c| {
                    if rebuild && c.files.build.is_none() {
                        c.build_index(CALM);
                    }
                    c.refresh_live(before.1 != after.1);
                });
            }
        };
        self.files.watcher = Some(self.cx.platform.watch_folders(&watched, Arc::new(changed)));
    }
    /// At most once a second, so a burst of changes redraws the count and Recent once.
    fn refresh_live(&mut self, recent_changed: bool) {
        self.files.recent_is_stale |= recent_changed;
        if std::mem::replace(&mut self.files.refreshing, true) {
            return;
        }
        self.later(Duration::from_secs(1), |c| {
            c.files.refreshing = false;
            if std::mem::take(&mut c.files.recent_is_stale) {
                let job = c.files.session.refresh_recent();
                c.run_search(Some(job));
            }
            if let Status::Ready { built_at, .. } = c.files.status {
                c.set_index_status(Status::Ready { items: c.files.index.item_count(), built_at });
            }
        });
    }

    /// A newer request stops the one before it.
    fn build_index(&mut self, wait: Duration) {
        let Some(policy) = self.files.policy.clone() else { return };
        self.files.stop_build();
        let turn = Turn::default();
        self.files.build = Some(turn.clone());
        let name = format!("index-{:016x}-{}.bin", (self.now() * 1000.0) as u64, self.new_id());
        let out = self.files.folder.join(name);
        let (app, platform) = (self.cx.app.clone(), self.cx.platform.clone());
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            // Answers only while this is still the index wanted.
            let tell = |f: &mut dyn FnMut(&mut Core)| -> bool {
                let Some(app) = app.upgrade() else { return false };
                app.with(|c| {
                    let wanted = c.files.is_building(&turn);
                    if wanted {
                        f(c);
                    }
                    wanted
                })
            };
            // A drive letter may stand for a share, and a folder for another one.
            let place = |r: &String| LocalDisk.place(r).map_or_else(|| r.clone(), |p| p.0);
            let roots: Vec<String> = policy.roots.iter().map(place).collect();
            let begin = &mut |c: &mut Core| {
                c.set_index_status(Status::Building { items: 0 });
                *c.files.missed.lock().unwrap() = Some(HashMap::new());
                c.watch_index(roots.clone());
            };
            if !tell(begin) {
                return;
            }
            let progress = |items| {
                tell(&mut |c| c.set_index_status(Status::Building { items }));
            };
            let outcome = platform.build_index(&policy.request, &out, &progress, &turn);
            let mut made = match outcome {
                file_index::Outcome::Built => file_index::open(&out).filter(|s| s.fingerprint == policy.fingerprint),
                _ => None,
            };
            let mut missed = HashMap::new();
            let finish = &mut |c: &mut Core| {
                missed = c.files.missed.lock().unwrap().take().unwrap_or_default();
                c.files.build = None;
                match made.take() {
                    Some(snapshot) => c.take_index(snapshot),
                    None => {
                        if outcome == file_index::Outcome::Unavailable {
                            c.reset_index(c.files.policy.clone());
                        }
                        c.set_index_status(Status::Failed);
                    }
                }
            };
            if !tell(finish) {
                let _ = std::fs::remove_file(&out);
                return;
            }
            if outcome == file_index::Outcome::Built {
                // One still in use stays until the next time.
                index_files(&out.with_file_name(""), Some(&out)).iter().for_each(|f| drop(std::fs::remove_file(f)));
            }
            if let Some(app) = app.upgrade() {
                let index = app.with(|c| c.files.index.clone());
                let before = index.recent_revision();
                // Whatever the listing had already seen is not taken in twice.
                for (path, recursive) in &missed {
                    index.apply(path, *recursive);
                }
                app.with(|c| c.refresh_live(index.recent_revision() != before));
            }
        });
    }

    // ---- Searching

    pub(crate) fn run_search(&mut self, job: Option<Job>) {
        let Some(job) = job else { return };
        let index = self.files.index.clone();
        self.background(
            move |_| {
                let found = if job.query.is_empty() {
                    index.recent(job.filter)
                } else {
                    query::prepare(&job.query).map_or(vec![], |q| index.search(&q, job.filter))
                };
                (job, found)
            },
            |c, (job, found)| {
                let next = c.files.session.finish(&job, found);
                c.files.revision += 1;
                c.run_search(next);
            },
        );
    }
    pub fn file_filter(&self) -> Filter {
        Filter::from_raw(self.palette.filter())
    }
    pub(crate) fn search_files(&mut self) {
        let job = self.files.session.search(self.palette.query(), self.file_filter());
        self.files.revision += 1;
        self.run_search(job);
    }
    fn shows_files_in_launcher(&self) -> bool {
        self.defaults.bool(Key::FileSearchEnabled) && self.defaults.bool(Key::FileSearchShowInLauncher)
    }
    /// Borrows the screen's own session, so Search Files then opens on what is already answered.
    pub(crate) fn search_files_from_launcher(&mut self) {
        self.files.revision += 1;
        if self.shows_files_in_launcher() && query::answers_launcher(self.palette.query()) {
            let job = self.files.session.search(self.palette.query(), Filter::All);
            self.run_search(job);
        } else {
            self.files.session.cancel();
        }
    }
    pub fn favorite_files(&self) -> Vec<FileResult> {
        if !self.defaults.bool(Key::FileSearchEnabled) {
            return vec![];
        }
        let home = files::standardize(&self.cx.platform.home_folder());
        Favorites::keys(&self.defaults).iter().filter_map(|k| FileResult::from_favorite_key(k, &home)).collect()
    }
    pub fn launcher_files(&self, text: &str) -> Vec<FileResult> {
        if !self.defaults.bool(Key::FileSearchEnabled) || text.trim().is_empty() {
            return vec![];
        }
        let indexed: &[FileResult] =
            if self.shows_files_in_launcher() && query::answers_launcher(text) { &self.files.session.results } else { &[] };
        query::launcher_results(text, &self.favorite_files(), indexed)
    }

    // ---- What can be done with a file

    pub fn open_file(&mut self, f: &FileResult) {
        self.hide_palette(false);
        let (path, name, symbol) = (f.native(), f.name.clone(), if f.is_directory { "folder" } else { "doc" });
        self.background(move |p| p.open(&path), move |c, done| c.notice_failure(done, tr!("Couldn’t Open %@", name), symbol));
    }
    fn notice_failure(&mut self, done: Result<(), Error>, title: String, symbol: &str) {
        if let Err(e) = done {
            self.ask(Dialog::notice(title, e.0, symbol, Tone::Danger), |_, _, _| {});
        }
    }
    /// The palette stays, and says what it did.
    fn copy_staying(&mut self, clip: Clip, done: String) {
        self.background(
            move |p| p.write_clipboard(&clip, false),
            move |c, written| match written {
                Ok(_) => c.hud("success", &done),
                Err(e) => c.report(&e.0),
            },
        );
    }
    pub fn copy_file_path(&mut self, f: &FileResult) {
        self.copy_staying(Clip::Text(f.native()), tr!("Copied path"));
    }
    pub fn copy_file_name(&mut self, f: &FileResult) {
        self.copy_staying(Clip::Text(f.name.clone()), tr!("Copied name"));
    }
    /// The file itself and not its path, so Explorer and mail apps paste a copy of it.
    pub fn copy_file(&mut self, f: &FileResult) {
        self.copy_staying(Clip::File(f.native()), tr!("Copied file"));
    }
    pub fn paste_file(&mut self, f: &FileResult) {
        let (path, target) = (f.native(), self.paste_target());
        self.hide_palette(true);
        self.act(move |p: &dyn Platform| {
            let change = p.write_clipboard(&Clip::File(path), true)?;
            target.map_or(Ok(()), |t| p.paste(&t, change))
        });
    }
    pub fn recycle_file(&mut self, f: &FileResult) {
        let (native, f) = (f.native(), f.clone());
        self.background(
            move |p| p.recycle(&native),
            move |c, done| {
                if done.is_ok() {
                    c.files.session.remove(&f.path);
                    c.files.revision += 1;
                    c.hud("success", &tr!("Moved to Recycle Bin"));
                }
                c.notice_failure(done, tr!("Couldn’t Move %@ to Recycle Bin", f.name), "trash");
            },
        );
    }
    pub fn share_file(&mut self, f: &FileResult) {
        self.lend_focus();
        self.cx.host.share(f.native());
    }
}

/// Takes one change into the index, or tells that only a new index will do.
fn must_rebuild(index: &FileIndex, roots: &[String], change: &DiskChange) -> bool {
    match change {
        DiskChange::RootGone => true,
        DiskChange::Folder { path, recursive: true } if roots.iter().any(|r| files::contains(path, r)) => true,
        DiskChange::Folder { path, recursive } => index.apply(path, *recursive),
    }
}
