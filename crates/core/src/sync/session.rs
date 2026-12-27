//! One run of the sync: what others changed comes in, what changed here goes out.

use super::folder::{catalog, Folder, Item, Problem, Zone, SCHEMA};
use super::state::Seen;
use super::{version_of, Category, Changes, Deletion, Incoming, Ledger, Pending, Source, SourceId, StateStore, Versions};
use std::collections::{BTreeMap, BTreeSet};

/// Pictures of a whole history would not fit in memory at once.
const BATCH: usize = 32 * 1024 * 1024;
/// Someone else wrote in between: read theirs and try again, but not forever.
const ROUNDS: usize = 3;
/// How long a deletion is told to PCs that were away.
const TOMBSTONE: f64 = 365.0 * 86_400.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Off,
    /// No folder chosen.
    Unavailable,
    Syncing { initial: bool },
    UpToDate(f64),
    Offline(Problem),
    /// Another PC wrote a newer format. Nothing is rewritten until this one updates.
    NeedsUpdate,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    RemovedElsewhere,
    DataDeleted,
}
impl StopReason {
    pub fn message(self) -> String {
        match self {
            Self::RemovedElsewhere => tr!("This PC was removed from Folder Sync on another PC."),
            Self::DataDeleted => tr!("Folder Sync was turned off because its data in the folder was deleted."),
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Done,
    Offline(Problem),
    NeedsUpdate,
    /// Sync ends here and forgets what it knew. What is on this PC stays.
    Stopped(StopReason),
    Cancelled,
}
enum End {
    Problem(Problem),
    NeedsUpdate,
    Stopped(StopReason),
    Cancelled,
}
impl From<Problem> for End {
    fn from(p: Problem) -> Self {
        Self::Problem(p)
    }
}
type Step<T = ()> = Result<T, End>;

/// One shared file as it was read.
pub struct Arrival {
    pub name: String,
    pub item: Item,
    pub tag: String,
}

pub struct Session<'a, 's> {
    pub store: &'a mut StateStore,
    pub sources: &'a mut [Box<dyn Source + 's>],
    pub folder: &'a Folder,
    pub is_included: &'a dyn Fn(Category) -> bool,
    /// False once this run is no longer wanted.
    pub is_wanted: &'a dyn Fn() -> bool,
    pub now: &'a dyn Fn() -> f64,
    pub told: &'a mut dyn FnMut(Status, &StateStore),
    pub is_joining: bool,
}

/// The name of the file a note lost to another PC's goes on under.
fn copy_name(key: &str, n: usize) -> String {
    let stem = tr!("%@ (Conflict)", super::conflict_stem(key));
    if n == 1 { format!("{stem}.md") } else { format!("{stem} {n}.md") }
}

impl Session<'_, '_> {
    /// `changed` are the sources that may have something new; none means all of them.
    pub fn run(&mut self, changed: Option<&BTreeSet<SourceId>>, rejoin: bool) -> Outcome {
        let done = self.pass(changed, rejoin);
        let _ = self.store.save();
        match done {
            Ok(()) => Outcome::Done,
            Err(End::Problem(p)) => Outcome::Offline(p),
            Err(End::NeedsUpdate) => Outcome::NeedsUpdate,
            Err(End::Stopped(reason)) => Outcome::Stopped(reason),
            Err(End::Cancelled) => Outcome::Cancelled,
        }
    }

    fn pass(&mut self, changed: Option<&BTreeSet<SourceId>>, rejoin: bool) -> Step {
        self.forget_left();
        self.is_joining = rejoin || self.needs_join();
        // First of all, and even while the folder is away: an edit made here has its own time before the others' are
        // compared with it.
        for id in SourceId::ALL.iter().copied() {
            if (self.is_joining || changed.is_none_or(|c| c.contains(&id))) && self.is_comparable(id) {
                self.record(id)?;
            }
        }
        let _ = self.store.save();
        self.enter()?;
        // Another folder than the known one begins anew.
        self.is_joining |= self.needs_join();
        if self.is_joining {
            self.tell(true);
            self.store.state.seen.clear();
        }
        for round in 1.. {
            let is_whole = self.fetch()?;
            if std::mem::take(&mut self.is_joining) {
                let included: Vec<Category> = Category::ALL.into_iter().filter(|c| (self.is_included)(*c)).collect();
                self.store.state.ledger.join(included);
                self.store.state.catalog = Some(catalog());
                for id in SourceId::ALL {
                    self.record(*id)?;
                }
            } else {
                for id in SourceId::ALL {
                    self.apply_deferred(*id)?;
                }
            }
            let is_sent = self.send()?;
            if !is_whole {
                return Err(Problem::Busy.into());
            }
            if is_sent || round == ROUNDS {
                return Ok(());
            }
        }
        Ok(())
    }
    fn wanted(&self) -> Step {
        if (self.is_wanted)() { Ok(()) } else { Err(End::Cancelled) }
    }
    fn tell(&mut self, initial: bool) {
        (self.told)(Status::Syncing { initial }, self.store);
    }

    /// Makes sure this is the folder this PC knows, or makes it known.
    fn enter(&mut self) -> Step {
        let known = self.store.state.zone.clone();
        let id = match (self.folder.zone()?, &known) {
            (Zone::Newer, _) => return Err(End::NeedsUpdate),
            (Zone::Deleted, Some(_)) => return Err(End::Stopped(StopReason::DataDeleted)),
            // Never a reason to delete or to start over: it may be a drive that isn't there.
            (Zone::None, Some(_)) => return Err(Problem::Missing.into()),
            (Zone::None | Zone::Deleted, None) => self.folder.create()?,
            (Zone::Open(id), _) => id,
        };
        if known.is_some_and(|k| k != id) {
            self.store.reset();
        }
        self.store.state.zone = Some(id);
        Ok(())
    }
    /// What was turned off meanwhile, or lies in another folder now, starts from nothing when it is read next.
    fn forget_left(&mut self) {
        let off: Vec<Category> = self.store.state.ledger.joined().iter().copied().filter(|c| !(self.is_included)(*c)).collect();
        off.into_iter().for_each(|c| self.store.forget(c));
        for source in self.sources.iter() {
            let (id, Some(folder)) = (source.id(), source.folder()) else { continue };
            let known = self.store.state.folders.insert(id, folder.clone());
            if let Some(category) = id.category("").filter(|_| known.is_some_and(|k| k != folder)) {
                self.store.forget(category);
                if id == SourceId::Snippets {
                    self.store.forget_snippet_shortcuts();
                }
            }
        }
    }
    fn needs_join(&self) -> bool {
        let state = &self.store.state;
        state.catalog != Some(catalog()) || Category::ALL.into_iter().any(|c| (self.is_included)(c) && !state.ledger.joined().contains(&c))
    }

    /// After an update an item may be spelled anew without anyone having changed it. A file is never.
    fn is_comparable(&self, id: SourceId) -> bool {
        matches!(id, SourceId::Notes | SourceId::Snippets) || self.store.state.catalog == Some(catalog())
    }

    // ---- What changed here

    fn source(&self, id: SourceId) -> Option<usize> {
        self.sources.iter().position(|s| s.id() == id)
    }
    fn snapshot(&mut self, at: usize) -> Option<Versions> {
        self.sources[at].snapshot(&mut self.store.state)
    }
    fn record(&mut self, id: SourceId) -> Step {
        self.wanted()?;
        let Some(at) = self.source(id) else { return Ok(()) };
        self.apply_deferred(id)?;
        self.note_edits(id, at)
    }
    fn note_edits(&mut self, id: SourceId, at: usize) -> Step {
        let Some(snapshot) = self.snapshot(at) else { return Ok(()) };
        self.wanted()?;
        let now = (self.now)();
        // A file knows when it was written, which may be long before anyone looked. It can't be in the future.
        let known = |k: &String, v: &String| self.store.state.ledger.entry(&id.record_name(k)).is_some_and(|e| e.version.as_ref() == Some(v));
        let changed: Vec<String> = snapshot.iter().filter(|(k, v)| !known(k, v)).map(|(k, _)| k.clone()).collect();
        let times: BTreeMap<String, f64> = changed.into_iter().filter_map(|k| Some((k.clone(), self.sources[at].changed_at(&k)?.min(now)))).collect();
        let state = &mut self.store.state;
        let (joined, deferred) = (state.ledger.joined().clone(), &state.deferred);
        let includes = |key: &str| match id.category(key) {
            Some(c) => (self.is_included)(c) && joined.contains(&c),
            None => id == SourceId::Device,
        };
        let changed_at = |key: &str| times.get(key).copied().unwrap_or(now);
        state.ledger.record_with(&snapshot, id, now, changed_at, |name| deferred.contains_key(name), includes);
        Ok(())
    }

    // ---- What others changed

    /// False if something in the folder couldn't be read yet. The rest was.
    fn fetch(&mut self) -> Step<bool> {
        let listed = self.folder.list()?;
        let there: BTreeSet<&str> = listed.iter().map(|l| &*l.file).collect();
        let state = &mut self.store.state;
        state.seen.retain(|file, _| there.contains(&**file));
        let lost = |(name, e): (&String, &super::Entry)| (e.tag.is_some() && !there.contains(&*Folder::file(name))).then(|| name.clone());
        for name in state.ledger.entries().iter().filter_map(lost).collect::<Vec<_>>() {
            state.ledger.did_lose(&name);
        }
        let fresh = |l: &&super::folder::Listed| state.seen.get(&l.file).is_none_or(|s| (s.len, s.time) != (l.len, l.time));
        let fresh: Vec<_> = listed.iter().filter(fresh).collect();

        let (mut arrivals, mut size, mut unread) = (vec![], 0, false);
        let mut batch: Vec<(String, Seen)> = vec![];
        for l in fresh {
            self.wanted()?;
            let Ok((item, tag)) = self.folder.read(&l.file) else {
                unread = true;
                continue;
            };
            let seen = Seen { len: l.len, time: l.time, tag: tag.clone() };
            // None of ours, or damaged. The next save of that item writes over it.
            let Some(item) = item else {
                self.store.state.seen.insert(l.file.clone(), seen);
                continue;
            };
            if item.schema_version > SCHEMA {
                return Err(End::NeedsUpdate);
            }
            let name = item.record_name();
            let one = Arrival { name, item, tag };
            if l.file != Folder::file(&one.name) {
                // What a newer version syncs is its to settle, and a kind nobody knows may name any place on this PC.
                if SourceId::from_raw(&one.item.source).is_none() {
                    self.store.state.seen.insert(l.file.clone(), seen);
                    continue;
                }
                let Some(settled) = self.settle_copy(&l.file, one)? else {
                    unread = true;
                    continue;
                };
                for (winner, seen) in settled {
                    arrivals.retain(|a: &Arrival| a.name != winner.name);
                    batch.push((Folder::file(&winner.name), seen));
                    size += winner.item.payload.len();
                    arrivals.push(winner);
                }
                continue;
            } else {
                if one.item.is_deleted && (self.now)() - one.item.modified_at > TOMBSTONE {
                    self.folder.remove(&l.file);
                }
                batch.push((l.file.clone(), seen));
            }
            size += one.item.payload.len();
            arrivals.push(one);
            if size > BATCH {
                self.take(&mut arrivals, &mut batch)?;
                size = 0;
            }
        }
        self.take(&mut arrivals, &mut batch)?;
        Ok(!unread)
    }
    fn take(&mut self, arrivals: &mut Vec<Arrival>, batch: &mut Vec<(String, Seen)>) -> Step {
        if !arrivals.is_empty() && !self.is_joining {
            self.tell(false);
        }
        self.receive(std::mem::take(arrivals))?;
        self.store.state.seen.extend(std::mem::take(batch));
        for name in std::mem::take(&mut self.store.again) {
            self.store.state.seen.remove(&Folder::file(&name));
        }
        // What was just written here must not look like an edit after a crash.
        let _ = self.store.save();
        Ok(())
    }
    /// Two PCs saved one item at once, and the sync tool kept both. The later one stays, and a file that loses goes on
    /// under a name of its own. None while the other one can't be read.
    fn settle_copy(&mut self, file: &str, copy: Arrival) -> Step<Option<Vec<(Arrival, Seen)>>> {
        let there = match self.folder.read(&Folder::file(&copy.name)) {
            Ok((item, tag)) => item.map(|item| (item, tag)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Ok(None),
        };
        let is_file = matches!(SourceId::from_raw(&copy.item.source), Some(SourceId::Notes | SourceId::Snippets));
        let differs = there.as_ref().is_some_and(|(item, _)| item.payload != copy.item.payload);
        let (winner, loser) = match there {
            None => (Some(copy.item), None),
            Some((item, tag)) if (copy.item.modified_at, &copy.tag) > (item.modified_at, &tag) => (Some(copy.item), Some(item)),
            Some(_) => (None, Some(copy.item)),
        };
        let mut settled = vec![];
        if let Some(loser) = loser.filter(|l| is_file && differs && !l.is_deleted) {
            let Some(kept) = self.keep_loser(loser)? else { return Ok(None) };
            settled.extend(kept);
        }
        if let Some(winner) = winner {
            settled.push(self.put(winner)?);
        }
        self.folder.remove(file);
        Ok(Some(settled))
    }
    fn put(&mut self, item: Item) -> Step<(Arrival, Seen)> {
        let seen = self.folder.put(&item)?;
        Ok((Arrival { name: item.record_name(), item, tag: seen.tag.clone() }, seen))
    }
    /// Every PC finds the same name for the same text, so that two of them don't make two copies.
    fn keep_loser(&mut self, loser: Item) -> Step<Option<Option<(Arrival, Seen)>>> {
        for n in 1.. {
            let key = copy_name(&loser.key, n);
            let name = super::record_name(&loser.source, &key);
            match self.folder.read(&Folder::file(&name)) {
                Ok((Some(there), _)) if there.payload == loser.payload && !there.is_deleted => return Ok(Some(None)),
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Ok(None),
            }
            return self.put(Item { key, ..loser }).map(|p| Some(Some(p)));
        }
        Ok(None)
    }

    /// Takes in what was read, and applies what wins over what is here.
    pub fn receive_all(&mut self, arrivals: Vec<Arrival>) -> Outcome {
        match self.receive(arrivals) {
            Ok(()) => Outcome::Done,
            Err(End::Stopped(reason)) => Outcome::Stopped(reason),
            Err(_) => Outcome::Cancelled,
        }
    }
    fn receive(&mut self, all: Vec<Arrival>) -> Step {
        let mut arrivals: BTreeMap<SourceId, Changes> = BTreeMap::new();
        let mut superseded = vec![];
        let own = SourceId::Device.record_name(&self.store.state.device_id);
        // Someone may have typed since this run began.
        let touched: BTreeSet<SourceId> = all.iter().filter_map(|a| SourceId::from_raw(&a.item.source)).filter(|id| *id != SourceId::Device).collect();
        let mut moved = BTreeSet::new();
        for id in touched {
            let Some(at) = self.source(id).filter(|_| self.is_comparable(id)) else { continue };
            let folder = self.sources[at].folder();
            self.note_edits(id, at)?;
            if self.sources[at].folder() != folder {
                moved.insert(id);
            }
        }
        let (deletions, saves): (Vec<_>, Vec<_>) = all.into_iter().partition(|a| a.item.is_deleted);
        for a in saves {
            let Some(id) = SourceId::from_raw(&a.item.source).filter(|id| self.accepts(*id, &a.item.key)) else { continue };
            let state = &mut self.store.state;
            if matches!(id, SourceId::Notes | SourceId::Snippets) && state.ledger.is_unshared(&a.name) {
                state.ledger.make_way(&a.name);
            }
            let outcome = state.ledger.receive(&a.name, id, &a.item.key, a.item.modified_at, &a.tag);
            if outcome != Incoming::Unchanged && state.deferred.contains_key(&a.name) {
                superseded.push(a.name);
            }
            if outcome == Incoming::Apply {
                arrivals.entry(id).or_default().upserts.insert(a.item.key, a.item.payload);
            }
        }
        for a in deletions {
            let Some(id) = SourceId::from_raw(&a.item.source) else { continue };
            if a.name == own {
                // Turned on here again after that, so it no longer counts.
                if self.is_joining {
                    continue;
                }
                return Err(End::Stopped(StopReason::RemovedElsewhere));
            }
            let state = &mut self.store.state;
            let outcome = state.ledger.receive_deletion(&a.name);
            if state.deferred.get(&a.name).is_some_and(|d| outcome != Deletion::Ignore || !d.is_deletion) {
                superseded.push(a.name);
            }
            if let Deletion::Apply(entry) = outcome {
                let changes = arrivals.entry(id).or_default();
                changes.upserts.remove(&entry.key);
                if entry.version.is_some() || id == SourceId::Device {
                    changes.deletions.insert(entry.key);
                }
            }
        }
        self.store.clear_deferred(&superseded);
        for (id, changes) in arrivals {
            if !changes.is_empty() && !moved.contains(&id) {
                self.apply(id, changes)?;
            }
        }
        Ok(())
    }
    /// What this PC takes in. An unknown setting of a newer version stays in the folder as it is.
    fn accepts(&self, id: SourceId, key: &str) -> bool {
        id.category(key).map_or(id == SourceId::Device, |c| (self.is_included)(c))
    }

    fn apply(&mut self, id: SourceId, arrivals: Changes) -> Step {
        self.wanted()?;
        let Some(at) = self.source(id) else { return Ok(()) };
        let folder = self.sources[at].folder();
        let local = self.snapshot(at);
        if self.sources[at].folder() != folder {
            return Ok(());
        }
        match local {
            Some(local) => self.merge(at, arrivals, local),
            None => self.defer(id, arrivals),
        }
        Ok(())
    }
    /// Where it meets an item that was here before, one that differs is set aside and a duplicate goes.
    fn merge(&mut self, at: usize, arrivals: Changes, local: Versions) {
        let id = self.sources[at].id();
        let mut changes = arrivals.clone();
        let identical: BTreeSet<String> =
            changes.upserts.iter().filter(|(k, v)| local.get(*k) == Some(&version_of(v))).map(|(k, _)| k.clone()).collect();
        changes.upserts.retain(|k, _| !identical.contains(k));
        let ledger = &self.store.state.ledger;
        let is_new = |k: &&String| ledger.entry(&id.record_name(k)).is_none_or(|e| e.version.is_none());
        let unrecorded: BTreeSet<String> = local.keys().filter(is_new).cloned().collect();
        let folder = self.sources[at].folder();
        let mut deferred = BTreeSet::new();
        if let Some(folder) = &folder {
            changes.deletions.retain(|k| local.contains_key(k));
            let local_only: BTreeSet<String> =
                unrecorded.iter().filter(|k| !identical.contains(*k) && !changes.deletions.contains(*k)).cloned().collect();
            let names: Vec<String> =
                changes.upserts.keys().filter(|k| !local.contains_key(*k) || local_only.contains(*k)).cloned().collect();
            let made_way = self.sources[at].preserve(&self.store.state, &names, &local_only);
            match made_way.filter(|_| self.sources[at].is_current(&self.store.state, folder)) {
                Some(waiting) => deferred = waiting,
                None => {
                    if self.sources[at].folder().as_ref() == Some(folder) {
                        self.defer(id, arrivals);
                    }
                    return;
                }
            }
            changes.upserts.retain(|k, _| !deferred.contains(k));
        } else if !changes.upserts.is_empty() {
            let candidates: BTreeSet<String> = unrecorded.into_iter().filter(|k| !arrivals.upserts.contains_key(k)).collect();
            if !candidates.is_empty() {
                changes.deletions.extend(self.sources[at].duplicates(&changes.upserts, &candidates));
            }
        }
        let mut now = Some(local.clone());
        if !changes.is_empty() {
            deferred.extend(self.sources[at].apply(&mut self.store.state, &changes));
            now = self.snapshot(at);
        }
        if self.sources[at].folder() != folder {
            return;
        }
        let state = &mut self.store.state;
        let is_open = |name: &String| !state.deferred.contains_key(name);
        let settled = identical.iter().map(|k| (k, local.get(k)));
        let applied = changes.upserts.keys().filter(|k| !deferred.contains(*k)).map(|k| (k, now.as_ref().and_then(|n| n.get(k))));
        for (key, version) in settled.chain(applied) {
            let name = id.record_name(key);
            if is_open(&name) {
                state.ledger.did_apply(&name, version.cloned());
            }
        }
        let waiting = Changes {
            upserts: arrivals.upserts.into_iter().filter(|(k, _)| deferred.contains(k)).collect(),
            deletions: arrivals.deletions.into_iter().filter(|k| deferred.contains(k)).collect(),
        };
        self.defer(id, waiting);
    }
    fn apply_deferred(&mut self, id: SourceId) -> Step {
        let Some(at) = self.source(id).filter(|_| self.store.has_deferred(id)) else { return Ok(()) };
        let Some(local) = self.snapshot(at) else { return Ok(()) };
        self.wanted()?;
        let waiting = self.store.take_deferred(id);
        let names: Vec<String> = waiting.keys().cloned().collect();
        let mut changes = Changes::default();
        for (name, (key, payload)) in waiting {
            if !self.accepts(id, &key) {
                continue;
            }
            // It was edited here while the arrival waited, and nobody was told of that edit yet.
            let known = self.store.state.ledger.entry(&name).and_then(|e| e.version.clone());
            if let (Some(now), Some(known), Some(_)) = (local.get(&key), known, &payload) {
                if *now != known && *now != version_of(payload.as_deref().unwrap_or_default()) {
                    let time = (self.now)();
                    self.store.state.ledger.found_edit(&name, now, time);
                    continue;
                }
            }
            match payload {
                Some(payload) => drop(changes.upserts.insert(key, payload)),
                None => drop(changes.deletions.insert(key)),
            }
        }
        if !changes.is_empty() {
            self.merge(at, changes, local);
        }
        self.store.tidy(&names);
        Ok(())
    }
    fn defer(&mut self, id: SourceId, changes: Changes) {
        let deletions = changes.deletions.iter().map(|k| (k, None));
        for (key, payload) in changes.upserts.iter().map(|(k, v)| (k, Some(&v[..]))).chain(deletions) {
            let name = id.record_name(key);
            if self.accepts(id, key) && !self.store.state.deferred.contains_key(&name) {
                self.store.defer(&name, key, payload);
            }
        }
    }

    // ---- Out

    /// False if another PC was quicker with one of them, which has to be read first.
    fn send(&mut self) -> Step<bool> {
        let pending = self.store.state.ledger.pending();
        let mut is_all = true;
        for (n, (name, pending)) in pending.into_iter().enumerate() {
            self.wanted()?;
            if n == 0 {
                self.tell(false);
            }
            let file = Folder::file(&name);
            let expected = self.store.state.seen.get(&file).map(|s| s.tag.clone());
            // One that is there and can't be read waits, and the others go.
            let Ok(there) = self.folder.tag(&name) else { continue };
            if there.is_some() && there != expected {
                is_all = false;
                continue;
            }
            let Some(entry) = self.store.state.ledger.will_send(&name) else { continue };
            let payload = match pending {
                Pending::Delete => vec![],
                Pending::Save => {
                    let Some(at) = self.source(entry.source) else { continue };
                    let Some(payload) = self.sources[at].payload(&self.store.state, &entry.key) else { continue };
                    payload
                }
            };
            self.wanted()?;
            let item = Item {
                schema_version: SCHEMA,
                source: entry.source.raw().into(),
                key: entry.key,
                modified_at: entry.modified_at,
                is_deleted: pending == Pending::Delete,
                holds: None,
                payload,
            };
            let seen = self.folder.put(&item)?;
            let ledger: &mut Ledger = &mut self.store.state.ledger;
            match pending {
                Pending::Save => ledger.did_save(&name, &seen.tag),
                Pending::Delete => ledger.did_delete(&name),
            }
            self.store.state.seen.insert(file, seen);
        }
        Ok(is_all)
    }
}
