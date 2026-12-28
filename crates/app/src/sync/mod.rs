//! Folder sync at work: one thread that sleeps until something changed here or in the shared folder.

mod sources;

use crate::{App, Core};
use ajar_core::backup::report::SetupFeature;
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::settings_file::FileKey;
use ajar_core::sync::*;
use ajar_core::{files, tr};
use ajar_platform::{Choose, DiskChange};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Changes come in bursts, so a run waits this long for the rest.
const CHANGE_DELAY: Duration = Duration::from_secs(1);
/// Not every shared folder tells of its changes.
const REFRESH: Duration = Duration::from_secs(15 * 60);
/// After a run that couldn't finish.
const RETRY: Duration = Duration::from_secs(60);

enum Ask {
    /// Something here may be new.
    Changed(SourceId),
    /// Something in the folder may be, or in what is to be synced.
    Fetch,
    Rename(String),
    Remove(String),
    DeleteAll,
    Stop,
}

/// What the page shows.
#[derive(Clone, Default)]
pub(crate) struct Shown {
    pub counts: BTreeMap<Category, Counts>,
    pub waiting: BTreeSet<Category>,
    pub setup: BTreeSet<SetupFeature>,
    pub devices: Vec<Device>,
    pub this_pc: String,
}
pub(crate) struct Sync {
    /// The first scan is over, so that shortcuts have rows to belong to.
    is_ready: bool,
    on: Option<Worker>,
    pub status: Status,
    pub shown: Shown,
    /// Why it last turned itself off, until the switch is used again.
    pub stop_reason: Option<StopReason>,
    pub setup_is_open: bool,
    /// Held by the thread that works, so a second one waits for the first to end.
    turn: Arc<Mutex<()>>,
    id: u64,
}
impl Default for Sync {
    fn default() -> Self {
        Self {
            is_ready: false,
            on: None,
            status: Status::Off,
            shown: Shown::default(),
            stop_reason: None,
            setup_is_open: false,
            turn: Default::default(),
            id: 0,
        }
    }
}
/// Core's end of the thread. Letting go of it ends the thread.
struct Worker {
    id: u64,
    ask: Sender<Ask>,
    wanted: Arc<AtomicBool>,
    /// How far each kind of item was when the thread last heard of it.
    marks: [u64; 9],
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.wanted.store(false, Ordering::SeqCst);
        let _ = self.ask.send(Ask::Stop);
    }
}

impl Core {
    pub(crate) fn sync_folder(&self) -> Option<PathBuf> {
        let chosen = self.defaults.opt_str(Key::FolderSyncPath)?;
        Some(match chosen.strip_prefix('~') {
            Some(rest) => PathBuf::from(self.cx.platform.home_folder()).join(rest.trim_start_matches(['/', '\\'])),
            None => chosen.into(),
        })
    }
    pub(crate) fn includes(&self, category: Category) -> bool {
        let lists = |key: Key| self.defaults.get(key).as_array().is_some_and(|a| a.iter().any(|v| v.as_str() == Some(&category.raw())));
        category.is_ready()
            && match category {
                c if !c.is_optional() => true,
                c if c.is_opt_in() => lists(Key::FolderSyncOptedInCategories),
                _ => !lists(Key::FolderSyncDisabledCategories),
            }
    }
    pub(crate) fn syncs_clipboard(&self) -> bool {
        self.defaults.bool(Key::FolderSyncEnabled) && (self.includes(Category::ClipboardText) || self.includes(Category::ClipboardImages))
    }

    // ---- The switch

    pub(crate) fn sync_scanned(&mut self) {
        if !std::mem::replace(&mut self.sync.is_ready, true) && self.defaults.bool(Key::FolderSyncEnabled) {
            self.start_sync(false);
        }
    }
    pub(crate) fn set_folder_sync(&mut self, on: bool) {
        self.sync.stop_reason = None;
        self.sync.setup_is_open = on;
        self.set_setting(Key::FolderSyncEnabled, on.into());
    }
    pub(crate) fn sync_setting_changed(&mut self, key: Key) {
        match key {
            Key::FolderSyncEnabled | Key::FolderSyncPath => {
                self.sync.on = None;
                (self.sync.status, self.sync.shown) = (Status::Off, Shown::default());
                if self.defaults.bool(Key::FolderSyncEnabled) {
                    // On again, it merges what is here with what is there instead of deleting.
                    self.start_sync(true);
                } else {
                    self.forget_sync();
                }
            }
            Key::FolderSyncDisabledCategories | Key::FolderSyncOptedInCategories => self.ask_sync(Ask::Fetch),
            _ => {}
        }
    }
    pub(crate) fn set_synced(&mut self, category: Category, on: bool) {
        if !category.is_optional() || on == self.includes(category) {
            return;
        }
        let (key, listed) = match category.is_opt_in() {
            true => (Key::FolderSyncOptedInCategories, on),
            false => (Key::FolderSyncDisabledCategories, !on),
        };
        let mut all: Vec<Value> = self.defaults.get(key).as_array().cloned().unwrap_or_default();
        all.retain(|v| v.as_str() != Some(&category.raw()));
        all.extend(listed.then(|| category.raw().into()));
        self.set_setting(key, all.into());
    }
    pub(crate) fn choose_sync_folder(&mut self) {
        self.choose_sync_folder_then(|_| {});
    }
    pub(crate) fn choose_sync_folder_then(&mut self, then: fn(&mut Core)) {
        let at = self.sync_folder().map(|f| f.to_string_lossy().into_owned());
        let text = tr!("Choose a folder your PCs share, such as one in OneDrive or Dropbox.");
        let how = Choose { at, ..Choose::folder(text, tr!("Choose")) };
        self.background(
            move |p| (p.choose_file(&how), p.home_folder()),
            move |c, (chosen, home)| {
                if let Some(path) = chosen {
                    c.set_setting(Key::FolderSyncPath, files::abbreviate(&path, &home).into());
                    then(c);
                }
            },
        );
    }

    // ---- The thread

    fn sync_state_folder(&self) -> PathBuf {
        self.data.join("Sync")
    }
    fn start_sync(&mut self, fresh: bool) {
        if !self.sync.is_ready || self.sync.on.is_some() {
            return;
        }
        let Some(folder) = self.sync_folder() else {
            self.sync.status = Status::Unavailable;
            return;
        };
        self.sync.id += 1;
        self.sync.status = Status::Syncing { initial: fresh };
        let (ask, asked) = channel();
        let work = Work {
            id: self.sync.id,
            app: self.cx.app.clone(),
            wanted: Arc::new(AtomicBool::new(true)),
            folder: Folder::new(&folder),
            ask: ask.clone(),
            watch: None,
        };
        self.sync.on = Some(Worker { id: work.id, ask, wanted: work.wanted.clone(), marks: self.sync_marks() });
        let (turn, state, version) = (self.sync.turn.clone(), self.sync_state_folder(), self.version.clone());
        std::thread::spawn(move || {
            let _turn = turn.lock().unwrap_or_else(|e| e.into_inner());
            work.run(&state, &version, fresh, &asked);
        });
    }
    /// Off means nothing is kept but who this PC is.
    fn forget_sync(&mut self) {
        let (turn, state) = (self.sync.turn.clone(), self.sync_state_folder());
        self.background(
            move |_| {
                let _turn = turn.lock().unwrap_or_else(|e| e.into_inner());
                if state.exists() {
                    let mut store = StateStore::open(&state);
                    store.reset();
                    let _ = store.save();
                }
            },
            |_, ()| {},
        );
    }
    fn ask_sync(&self, ask: Ask) {
        if let Some(on) = &self.sync.on {
            let _ = on.ask.send(ask);
        }
    }
    /// The page was opened, or Retry was clicked.
    pub(crate) fn refresh_sync(&mut self) {
        if self.sync.on.is_some() {
            self.ask_sync(Ask::Fetch);
        } else if self.defaults.bool(Key::FolderSyncEnabled) {
            self.start_sync(false);
        }
    }
    pub(crate) fn rename_this_pc(&mut self, name: &str) {
        self.ask_sync(Ask::Rename(name.trim().into()));
    }
    pub(crate) fn remove_pc(&mut self, id: String) {
        self.sync.shown.devices.retain(|d| d.id != id);
        self.ask_sync(Ask::Remove(id));
    }
    pub(crate) fn delete_synced_data(&mut self) {
        self.ask_sync(Ask::DeleteAll);
    }

    fn sync_marks(&self) -> [u64; 9] {
        let rows = self.snippets.revision.wrapping_add(self.quicklinks.revision()).wrapping_add(self.quick.own.revision);
        [self.defaults.revision, rows, self.snippets.revision, self.notes.saves, self.quicklinks.revision(), self.clip.store.revision, self.ai.presets.revision, self.quick.own.revision, self.ai.history.revision]
    }
    /// After every change: something that is synced may be part of it.
    pub(crate) fn sync_changes(&mut self) {
        if self.sync.on.is_none() {
            return;
        }
        let now = self.sync_marks();
        let Some(on) = &mut self.sync.on else { return };
        let was = std::mem::replace(&mut on.marks, now);
        use SourceId::*;
        let of: [&[SourceId]; 9] = [
            &[Settings, LauncherShortcuts, LauncherLists, McpServers],
            &[LauncherShortcuts],
            &[Snippets],
            &[Notes],
            &[Quicklinks],
            &[ClipboardText, ClipboardImages],
            &[ChatPresets],
            &[QuickActions],
            &[Chats],
        ];
        for (sources, _) in of.iter().zip(was.iter().zip(now)).filter(|(_, (was, now))| *was != now) {
            for id in *sources {
                let _ = on.ask.send(Ask::Changed(*id));
            }
        }
    }

    fn is_syncing(&self, id: u64) -> bool {
        self.sync.on.as_ref().is_some_and(|on| on.id == id)
    }
    fn sync_told(&mut self, id: u64, status: Status, seen: Seen) {
        if !self.is_syncing(id) {
            return;
        }
        let mut setup: BTreeSet<SetupFeature> = seen.shortcuts.iter().filter_map(SetupFeature::owner).collect();
        for key in seen.overview.synced_settings.iter().filter_map(|k| FileKey::from_path(k)) {
            let value = self.with_stores(|s, held| s.read(key, held));
            setup.extend(setup_features(key, &value));
        }
        setup.extend(seen.overview.shared_sources.iter().filter_map(|s| {
            Some(SetupFeature::Pane(match s {
                SourceId::Notes => SettingsTab::Notes,
                SourceId::Snippets => SettingsTab::Snippets,
                SourceId::Quicklinks => SettingsTab::Quicklinks,
                SourceId::ClipboardText | SourceId::ClipboardImages => SettingsTab::Clipboard,
                SourceId::Chats | SourceId::ChatPresets | SourceId::McpServers => SettingsTab::Ai,
                SourceId::QuickActions => SettingsTab::QuickActions,
                _ => return None,
            }))
        }));
        let waiting = seen.waiting.into_iter().filter(|c| self.includes(*c)).collect();
        self.sync.shown = Shown { counts: seen.overview.counts, waiting, setup, devices: seen.devices, this_pc: seen.this_pc };
        if status == Status::NeedsUpdate {
            self.sync.on = None;
        }
        self.sync.status = status;
    }
    fn sync_stopped(&mut self, id: u64, reason: StopReason) {
        if !self.is_syncing(id) {
            return;
        }
        self.hud("neutral", &reason.message());
        self.sync.stop_reason = Some(reason);
        self.set_setting(Key::FolderSyncEnabled, false.into());
    }
}

/// What a run left, for the page.
struct Seen {
    overview: Overview,
    waiting: BTreeSet<Category>,
    devices: Vec<Device>,
    this_pc: String,
    /// Shortcuts whose rows aren't here, which may be because their feature is off.
    shortcuts: Vec<HotKeyAction>,
}
impl Seen {
    fn of(store: &StateStore, computer: &str) -> Self {
        let state = &store.state;
        let mut devices: Vec<Device> = state.devices.values().cloned().collect();
        devices.sort_by(|a, b| b.last_seen.total_cmp(&a.last_seen));
        let waits = |(name, d): (&String, &Deferred)| {
            let is_shortcut = !d.is_deletion && SourceId::of_record(name) == Some(SourceId::LauncherShortcuts);
            is_shortcut.then(|| HotKeyAction::from_entry_id(&d.key)).flatten()
        };
        Self {
            overview: state.ledger.overview(),
            waiting: state.waiting(),
            devices,
            this_pc: state.device_name.clone().unwrap_or_else(|| computer.into()),
            shortcuts: state.deferred.iter().filter_map(waits).collect(),
        }
    }
}

struct Work {
    id: u64,
    app: Weak<App>,
    wanted: Arc<AtomicBool>,
    folder: Folder,
    ask: Sender<Ask>,
    watch: Option<Box<dyn Send>>,
}
impl Work {
    fn run(mut self, state: &Path, version: &str, fresh: bool, asked: &Receiver<Ask>) {
        let mut store = StateStore::open(state);
        if fresh {
            store.reset();
        }
        let mut changed: Option<BTreeSet<SourceId>> = None;
        loop {
            let Some(app) = self.app.upgrade().filter(|_| self.is_wanted()) else { return };
            let outcome = self.pass(&app, &mut store, version, changed.as_ref());
            let computer = app.platform().computer_name();
            let seen = Seen::of(&store, &computer);
            let mut wait = REFRESH;
            match outcome {
                Outcome::Done => {
                    if self.follow(&app) {
                        // Something may have come between the reading and the watching.
                        let _ = self.ask.send(Ask::Fetch);
                    }
                    app.with(|c| c.sync_told(self.id, Status::UpToDate(c.now()), seen));
                }
                Outcome::Offline(problem) => {
                    wait = RETRY;
                    app.with(|c| c.sync_told(self.id, Status::Offline(problem), seen));
                }
                Outcome::NeedsUpdate => return app.with(|c| c.sync_told(self.id, Status::NeedsUpdate, seen)),
                Outcome::Stopped(reason) => return app.with(|c| c.sync_stopped(self.id, reason)),
                Outcome::Cancelled => return,
            }
            drop(app);
            changed = Some(BTreeSet::new());
            let mut next = match asked.recv_timeout(wait) {
                Err(RecvTimeoutError::Timeout) => {
                    changed = None;
                    continue;
                }
                next => next,
            };
            let until = Instant::now() + CHANGE_DELAY;
            loop {
                match next {
                    Ok(Ask::Changed(id)) => drop(changed.as_mut().map(|c| c.insert(id))),
                    Ok(Ask::Fetch) => {}
                    Ok(Ask::Rename(name)) => {
                        store.state.device_name = Some(name).filter(|n| !n.is_empty());
                        changed.as_mut().map(|c| c.insert(SourceId::Device));
                    }
                    Ok(Ask::Remove(id)) => {
                        let Some(app) = self.app.upgrade() else { return };
                        store.state.ledger.request_delete(&SourceId::Device.record_name(&id), app.platform().now());
                        store.state.devices.remove(&id);
                    }
                    Ok(Ask::DeleteAll) => {
                        let Some(app) = self.app.upgrade() else { return };
                        if self.delete_all(&app, &store) {
                            return;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Ok(Ask::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                }
                next = asked.recv_timeout(until.saturating_duration_since(Instant::now()));
            }
        }
    }
    fn is_wanted(&self) -> bool {
        self.wanted.load(Ordering::SeqCst)
    }

    fn pass(&self, app: &Arc<App>, store: &mut StateStore, version: &str, changed: Option<&BTreeSet<SourceId>>) -> Outcome {
        let platform = app.platform();
        let (included, rebuilt): (BTreeSet<Category>, bool) = app.with(|c| {
            let rebuilt = std::mem::take(&mut c.clip.store.was_rebuilt);
            (Category::ALL.into_iter().filter(|t| c.includes(*t)).collect(), rebuilt)
        });
        // Another history, which is merged rather than taken for one where everything was deleted.
        if rebuilt {
            store.forget(Category::ClipboardText);
            store.forget(Category::ClipboardImages);
        }
        let computer = platform.computer_name();
        let mut sources = sources::all(app, DeviceSource { computer: computer.clone(), version: version.into(), now: platform.now() });
        let told = &mut |status: Status, store: &StateStore| {
            let seen = Seen::of(store, &computer);
            app.with(|c| c.sync_told(self.id, status, seen));
        };
        Session {
            store,
            sources: &mut sources,
            folder: &self.folder,
            is_included: &|c| included.contains(&c),
            is_wanted: &|| self.is_wanted(),
            now: &|| platform.now(),
            told,
            is_joining: false,
        }
        .run(changed, false)
    }
    fn delete_all(&self, app: &Arc<App>, store: &StateStore) -> bool {
        let zone = store.state.zone.clone().unwrap_or_default();
        let done = self.folder.delete_all(&zone, app.platform().now()).is_ok();
        app.with(|c| {
            if !c.is_syncing(self.id) {
                return;
            }
            if done {
                c.set_folder_sync(false);
            } else {
                c.report(&tr!("Couldn't delete the synced data. Try again later."));
            }
        });
        done
    }
    /// Hears of what other PCs put into the folder.
    fn follow(&mut self, app: &Arc<App>) -> bool {
        if self.watch.is_some() {
            return false;
        }
        let (ask, wanted) = (self.ask.clone(), self.wanted.clone());
        let root = self.folder.path().to_string_lossy().replace('\\', "/");
        let heard = move |_: Vec<DiskChange>| {
            if wanted.load(Ordering::SeqCst) {
                let _ = ask.send(Ask::Fetch);
            }
        };
        self.watch = Some(app.platform().watch_folders(&[root], Arc::new(heard)));
        true
    }
}
