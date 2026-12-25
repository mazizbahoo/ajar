//! Lists every folder under the chosen ones, on several threads.

use super::{join, Policy};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};

/// One thing in a folder, as the disk tells it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Found {
    pub is_directory: bool,
    /// Marked hidden; a name that starts with a dot counts as hidden either way.
    pub is_hidden: bool,
    /// Unix seconds.
    pub modified: u32,
}
/// The disk, as file search needs it.
pub trait Disk: Send + Sync {
    /// Calls `each` for everything in the folder. False when it can't be listed. Must never download a
    /// file kept online, and tells a link as a file, so nothing is listed twice.
    fn list(&self, folder: &str, each: &mut dyn FnMut(&str, Found)) -> bool;
    /// The true spelling of a path that exists, and whether it is a folder.
    fn place(&self, path: &str) -> Option<(String, bool)>;
}

pub const NONE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    name_start: u32,
    name_length: u16,
    pub is_directory: bool,
    pub prior: i8,
    pub mtime: u32,
    pub child: u32,
}
#[derive(Debug, Clone, Default)]
pub struct Listing {
    names: Vec<u8>,
    pub entries: Vec<Entry>,
}
impl Listing {
    pub fn name(&self, e: &Entry) -> &[u8] {
        &self.names[e.name_start as usize..][..e.name_length as usize]
    }
    pub fn text(&self, e: &Entry) -> &str {
        std::str::from_utf8(self.name(e)).unwrap_or_default()
    }
    /// By the names' bytes, which is the order the index keeps.
    pub fn sorted(mut self) -> Self {
        let names = std::mem::take(&mut self.names);
        let name = |e: &Entry| &names[e.name_start as usize..][..e.name_length as usize];
        self.entries.sort_unstable_by(|a, b| name(a).cmp(name(b)));
        self.names = names;
        self
    }
}

/// None when the folder won't open.
pub fn list(disk: &dyn Disk, folder: &str, prior: i8, policy: &Policy) -> Option<Listing> {
    let mut out = Listing::default();
    let listed = disk.list(folder, &mut |name, found| {
        let is_hidden = found.is_hidden || name.starts_with('.');
        if name.is_empty()
            || name.len() > u16::MAX as usize
            || (is_hidden && !policy.includes_hidden())
            || policy.ignore.excludes(name, || join(folder, name))
        {
            return;
        }
        let prior = if is_hidden { prior.min(1) } else { prior };
        out.entries.push(Entry {
            name_start: out.names.len() as u32,
            name_length: name.len() as u16,
            is_directory: found.is_directory,
            prior: if found.is_directory { policy.prior(&join(folder, name)) } else { prior },
            mtime: found.modified,
            child: NONE,
        });
        out.names.extend_from_slice(name.as_bytes());
    });
    listed.then_some(out)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    pub name: String,
    pub is_directory: bool,
    pub mtime: u32,
    pub prior: i8,
}
impl Child {
    pub fn new(listing: &Listing, e: &Entry) -> Self {
        Self { name: listing.text(e).into(), is_directory: e.is_directory, mtime: e.mtime, prior: e.prior }
    }
}
/// Everything beneath a folder.
pub fn walk(disk: &dyn Disk, root: &str, prior: i8, policy: &Policy) -> Vec<(String, Child)> {
    let mut found = vec![];
    let mut pending = vec![(root.to_owned(), prior)];
    while let Some((folder, prior)) = pending.pop() {
        let Some(listing) = list(disk, &folder, prior, policy) else { continue };
        for e in &listing.entries {
            let child = Child::new(&listing, e);
            let path = join(&folder, &child.name);
            if child.is_directory {
                pending.push((path.clone(), child.prior));
            }
            found.push((path, child));
        }
    }
    found
}

pub type Root = (String, i8);

#[derive(Default)]
struct Work {
    pending: Vec<(u32, String, i8)>,
    finished: Vec<(u32, Listing)>,
    unavailable: Vec<usize>,
    busy: usize,
    next: u32,
}
/// How far a crawl has come, and the way to stop it.
#[derive(Default)]
pub struct Progress {
    pub listed: AtomicU64,
    pub cancelled: AtomicBool,
}

/// Listing `i` below the number of roots is root `i`. None when no root could be listed.
pub fn crawl(disk: &dyn Disk, policy: &Policy, workers: usize, progress: &Progress) -> Option<(Vec<Root>, Vec<Listing>)> {
    let mut roots: Vec<Root> = vec![];
    for root in policy.roots.iter().filter_map(|r| disk.place(r)).filter(|r| r.1) {
        roots.push((root.0.clone(), policy.prior(&root.0)));
    }
    if roots.is_empty() {
        return None;
    }
    let work = Mutex::new(Work {
        pending: roots.iter().enumerate().rev().map(|(i, r)| (i as u32, r.0.clone(), r.1)).collect(),
        next: roots.len() as u32,
        ..Default::default()
    });
    let wake = Condvar::new();
    std::thread::scope(|s| {
        for _ in 0..workers.max(1) {
            s.spawn(|| run(disk, policy, roots.len(), &work, &wake, progress));
        }
    });
    let work = work.into_inner().unwrap();
    if progress.cancelled.load(Ordering::Relaxed) || work.unavailable.len() == roots.len() {
        return None;
    }
    let mut listings = vec![Listing::default(); work.next as usize];
    for (id, listing) in work.finished {
        listings[id as usize] = listing;
    }
    // Only root listings move: a folder's number still points at its own.
    let mut readable = vec![];
    for (i, root) in roots.into_iter().enumerate() {
        if !work.unavailable.contains(&i) {
            listings.swap(readable.len(), i);
            readable.push(root);
        }
    }
    Some((readable, listings))
}
fn run(disk: &dyn Disk, policy: &Policy, roots: usize, work: &Mutex<Work>, wake: &Condvar, progress: &Progress) {
    let mut w = work.lock().unwrap();
    loop {
        while w.pending.is_empty() && w.busy > 0 {
            w = wake.wait(w).unwrap();
        }
        if progress.cancelled.load(Ordering::Relaxed) {
            w.pending.clear();
        }
        let Some((id, path, prior)) = w.pending.pop() else { break };
        w.busy += 1;
        drop(w);

        let listed = list(disk, &path, prior, policy);
        let failed = listed.is_none();
        let mut listing = listed.unwrap_or_default();
        let folders: Vec<(usize, String)> = (0..listing.entries.len())
            .filter(|i| listing.entries[*i].is_directory)
            .map(|i| (i, join(&path, listing.text(&listing.entries[i]))))
            .collect();
        progress.listed.fetch_add(listing.entries.len() as u64, Ordering::Relaxed);

        w = work.lock().unwrap();
        if failed && (id as usize) < roots {
            w.unavailable.push(id as usize);
        }
        let more = !folders.is_empty();
        for (i, path) in folders {
            listing.entries[i].child = w.next;
            let child = (w.next, path, listing.entries[i].prior);
            w.pending.push(child);
            w.next += 1;
        }
        w.finished.push((id, listing));
        w.busy -= 1;
        if more || w.busy == 0 {
            wake.notify_all();
        }
    }
    drop(w);
    wake.notify_all();
}
