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
        self.enter()?;
        self.forget_left();
        self.is_joining = rejoin || self.needs_join();
        if self.is_joining {
            self.tell(true);
            self.store.state.seen.clear();
        } else {
            // First of all, so that an edit made here meanwhile has its time before the others' are compared with it.
            for id in SourceId::ALL.iter().filter(|id| changed.is_none_or(|c| c.contains(id))) {
                self.record(*id)?;
            }
        }
        for round in 1.. {
            self.fetch()?;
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
            if self.send()? || round == ROUNDS {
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
            }
        }
    }
    fn needs_join(&self) -> bool {
        let state = &self.store.state;
        state.catalog != Some(catalog()) || Category::ALL.into_iter().any(|c| (self.is_included)(c) && !state.ledger.joined().contains(&c))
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
        let Some(snapshot) = self.snapshot(at) else { return Ok(()) };
        self.wanted()?;
        let now = (self.now)();
        let state = &mut self.store.state;
        let (joined, deferred) = (state.ledger.joined().clone(), &state.deferred);
        let includes = |key: &str| match id.category(key) {
            Some(c) => (self.is_included)(c) && joined.contains(&c),
            None => id == SourceId::Device,
        };
        state.ledger.record(&snapshot, id, now, |name| deferred.contains_key(name), includes);
        Ok(())
    }

    // ---- What others changed

    fn fetch(&mut self) -> Step {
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
            let mut one = Arrival { name, item, tag };
            if l.file != Folder::file(&one.name) {
                match self.settle_copy(&l.file, one)? {
                    Some((winner, seen)) => {
                        arrivals.retain(|a: &Arrival| a.name != winner.name);
                        batch.push((Folder::file(&winner.name), seen));
                        one = winner;
                    }
                    None => continue,
                }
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
        if unread { Err(Problem::Busy.into()) } else { Ok(()) }
    }
    fn take(&mut self, arrivals: &mut Vec<Arrival>, batch: &mut Vec<(String, Seen)>) -> Step {
        if !arrivals.is_empty() && !self.is_joining {
            self.tell(false);
        }
        self.receive(std::mem::take(arrivals))?;
        self.store.state.seen.extend(std::mem::take(batch));
        Ok(())
    }
    /// Two PCs saved one item at once, and the sync tool kept both. The later one stays.
    fn settle_copy(&mut self, file: &str, copy: Arrival) -> Step<Option<(Arrival, Seen)>> {
        let there = self.folder.read(&Folder::file(&copy.name)).ok();
        let wins = match &there {
            Some((Some(item), tag)) => (copy.item.modified_at, &copy.tag) > (item.modified_at, tag),
            _ => true,
        };
        let mut won = None;
        if wins {
            let seen = self.folder.put(&copy.item)?;
            won = Some((copy, seen));
        }
        self.folder.remove(file);
        Ok(won)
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
        let (deletions, saves): (Vec<_>, Vec<_>) = all.into_iter().partition(|a| a.item.is_deleted);
        for a in saves {
            let Some(id) = SourceId::from_raw(&a.item.source).filter(|id| self.accepts(*id, &a.item.key)) else { continue };
            let state = &mut self.store.state;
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
            if !changes.is_empty() {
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
        let waiting = self.store.deferred(id);
        self.store.clear_deferred(waiting.keys());
        let mut changes = Changes::default();
        for (key, payload) in waiting.into_values().filter(|(key, _)| self.accepts(id, key)) {
            match payload {
                Some(payload) => drop(changes.upserts.insert(key, payload)),
                None => drop(changes.deletions.insert(key)),
            }
        }
        if !changes.is_empty() {
            self.merge(at, changes, local);
        }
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
            let there = self.folder.tag(&name).map_err(Problem::from)?;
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
