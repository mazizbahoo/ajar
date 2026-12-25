//! Exchange rates between downloads: when to ask again, and what may be shown meanwhile.

use super::currency::Snapshot;
use super::{Feed, Rates};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const LIFETIME: f64 = 24.0 * 3600.0;
const OFFLINE_DELAY: f64 = 60.0;
const RETRY_DELAY: f64 = 30.0 * 60.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Status {
    Loading,
    /// Every table is fresh; the oldest came down then.
    Updated(f64),
    /// A download failed, so an old table answers.
    Saved(f64),
    Unavailable,
}

/// Why a download gave nothing: no network at all is worth asking again soon.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Failure {
    Offline,
    Refused,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Entry {
    snapshot: Option<Snapshot>,
    retry_at: Option<f64>,
}
impl Entry {
    fn is_fresh(&self, now: f64) -> bool {
        self.snapshot.as_ref().is_some_and(|s| (0.0..LIFETIME).contains(&(now - s.fetched_at)))
    }
    fn is_cooling_down(&self, now: f64) -> bool {
        // Bounded, so a clock set back can't silence a feed for long.
        self.retry_at.is_some_and(|at| at - now > 0.0 && at - now <= RETRY_DELAY)
    }
}

#[derive(Default, Debug)]
pub struct RateStore {
    cache: BTreeMap<Feed, Entry>,
    requests: BTreeSet<Feed>,
    pub revision: u64,
}

impl RateStore {
    /// Reads the saved tables, or the single table older versions kept for both feeds.
    pub fn from_json(text: &str) -> Self {
        let cache = match serde_json::from_str::<Snapshot>(text) {
            Ok(both) => {
                let entry = |s: Snapshot| Entry { snapshot: Some(s), retry_at: None };
                let coins = both.prices_coins().then(|| (Feed::Crypto, entry(both.clone())));
                [(Feed::Fiat, entry(both))].into_iter().chain(coins).collect()
            }
            Err(_) => serde_json::from_str(text).unwrap_or_default(),
        };
        Self { cache, ..Self::default() }
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.cache).unwrap_or_default()
    }

    fn is_pending(&self, feed: Feed, now: f64) -> bool {
        let Some(entry) = self.cache.get(&feed) else { return true };
        !entry.is_fresh(now) && (self.requests.contains(&feed) || !entry.is_cooling_down(now))
    }
    /// An expired table is withheld until its replacement fails, so nobody copies an old price by accident.
    pub fn rates(&self, now: f64) -> Rates {
        let table =
            |feed| self.cache.get(&feed).filter(|_| !self.is_pending(feed, now)).and_then(|e| e.snapshot.clone());
        Rates { fiat: table(Feed::Fiat), crypto: table(Feed::Crypto) }
    }
    /// When the tables that may answer now came down: what a remembered answer depends on.
    pub fn dates(&self, now: f64) -> (Option<f64>, Option<f64>) {
        let date = |feed| self.cache.get(&feed).filter(|_| !self.is_pending(feed, now))?.snapshot.as_ref().map(|s| s.fetched_at);
        (date(Feed::Fiat), date(Feed::Crypto))
    }
    pub fn status(&self, feeds: &BTreeSet<Feed>, now: f64) -> Status {
        if feeds.iter().any(|f| self.is_pending(*f, now)) {
            return Status::Loading;
        }
        let (mut oldest, mut stale) = (f64::INFINITY, false);
        for feed in feeds {
            let Some(entry) = self.cache.get(feed) else { return Status::Unavailable };
            let Some(snapshot) = &entry.snapshot else { return Status::Unavailable };
            oldest = oldest.min(snapshot.fetched_at);
            stale |= !entry.is_fresh(now);
        }
        match (feeds.is_empty(), stale) {
            (true, _) => Status::Unavailable,
            (_, true) => Status::Saved(oldest),
            _ => Status::Updated(oldest),
        }
    }
    pub fn is_refreshing(&self, feeds: &BTreeSet<Feed>) -> bool {
        feeds.iter().any(|f| self.requests.contains(f))
    }

    /// The feeds to download now, marked as on their way. `force` is the refresh button.
    pub fn begin(&mut self, feeds: &BTreeSet<Feed>, now: f64, force: bool) -> Vec<Feed> {
        let due: Vec<Feed> = feeds
            .iter()
            .copied()
            .filter(|f| !self.requests.contains(f) && (force || self.is_pending(*f, now)))
            .collect();
        self.requests.extend(&due);
        self.revision += due.len() as u64;
        due
    }
    pub fn finish(&mut self, feed: Feed, reply: Result<&[u8], Failure>, now: f64) {
        self.requests.remove(&feed);
        self.revision += 1;
        let table = reply.and_then(|data| feed.snapshot(data, now).ok_or(Failure::Refused));
        match table {
            Ok(snapshot) => drop(self.cache.insert(feed, Entry { snapshot: Some(snapshot), retry_at: None })),
            Err(why) => {
                let wait = if why == Failure::Offline { OFFLINE_DELAY } else { RETRY_DELAY };
                self.cache.entry(feed).or_default().retry_at = Some(now + wait);
            }
        }
    }
}
