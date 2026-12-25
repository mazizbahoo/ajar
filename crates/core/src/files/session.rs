//! What the open screen shows: one search at a time, and of those that wait only the newest.

use super::{FileResult, Filter};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Searching,
    Ready,
}
type Words = (String, Filter);

/// A search for someone to run and hand back to `finish`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub query: String,
    pub filter: Filter,
    /// Set for the screen's own search, absent for one that only renews Recent.
    revision: Option<u64>,
    stamp: Option<u64>,
}

#[derive(Default)]
pub struct Session {
    pub results: Vec<FileResult>,
    pub phase: Phase,
    /// The filter belongs to it, so narrowing runs the same words again.
    request: Option<Words>,
    revision: u64,
    pending: Option<(Words, u64)>,
    running: bool,
    /// Kept while closed, so the blank screen opens on its rows.
    recent: Option<Vec<FileResult>>,
    stamp: u64,
}
fn is_recent(w: &Words) -> bool {
    w.0.is_empty() && w.1 == Filter::All
}

impl Session {
    /// An empty query is a request too: it lists what changed recently.
    pub fn search(&mut self, query: &str, filter: Filter) -> Option<Job> {
        let request = (query.trim().to_owned(), filter);
        if self.request.as_ref() == Some(&request) {
            return None;
        }
        let blank = is_recent(&request);
        let job = self.enqueue(request);
        if let (true, Some(recent)) = (blank, &self.recent) {
            self.results = recent.clone();
            self.phase = Phase::Ready;
        }
        job
    }
    /// Runs the shown search again; Recent's rows follow even behind a typed query.
    pub fn refresh(&mut self, clear: bool) -> Vec<Job> {
        if clear {
            self.stamp += 1;
            self.recent = None;
            self.results.clear();
        }
        match self.request.clone() {
            None => vec![self.refresh_recent()],
            Some(r) if is_recent(&r) => self.enqueue(r).into_iter().collect(),
            Some(r) => {
                let mut jobs: Vec<Job> = self.enqueue(r).into_iter().collect();
                jobs.push(self.refresh_recent());
                jobs
            }
        }
    }
    /// Only the kept rows move, so a list on screen never shifts under the pointer.
    pub fn refresh_recent(&mut self) -> Job {
        self.stamp += 1;
        Job { query: String::new(), filter: Filter::All, revision: None, stamp: Some(self.stamp) }
    }
    pub fn cancel(&mut self) {
        if self.request.take().is_some() {
            self.revision += 1;
            self.pending = None;
            self.results.clear();
            self.phase = Phase::Idle;
        }
    }
    /// A file in the Recycle Bin leaves the rows with it.
    pub fn remove(&mut self, path: &str) {
        self.results.retain(|r| r.path != path);
        if let Some(recent) = &mut self.recent {
            recent.retain(|r| r.path != path);
        }
    }
    /// Takes what a job found, and gives the search that waited behind it.
    pub fn finish(&mut self, job: &Job, found: Vec<FileResult>) -> Option<Job> {
        if job.stamp == Some(self.stamp) {
            self.recent = Some(found.clone());
        }
        let revision = job.revision?;
        if revision == self.revision && self.request.is_some() {
            self.results = found;
            self.phase = Phase::Ready;
        }
        self.running = false;
        self.next()
    }
    fn enqueue(&mut self, request: Words) -> Option<Job> {
        self.revision += 1;
        self.pending = Some((request.clone(), self.revision));
        self.request = Some(request);
        self.phase = Phase::Searching;
        if self.running {
            return None;
        }
        self.next()
    }
    fn next(&mut self) -> Option<Job> {
        let (request, revision) = self.pending.take()?;
        self.running = true;
        let stamp = is_recent(&request).then(|| {
            self.stamp += 1;
            self.stamp
        });
        Some(Job { query: request.0, filter: request.1, revision: Some(revision), stamp })
    }
}
