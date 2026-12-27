//! When a command runs again by itself.

use serde::{Deserialize, Serialize};

const DAY: f64 = 86400.0;

/// What is remembered of a command between two runs of the app.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Refresh {
    /// None until the user ran it or decided.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_on: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// How many runs failed one after the other.
    pub failures: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
}
impl Refresh {
    pub fn is_on(&self) -> bool {
        self.is_on == Some(true)
    }
    /// The user ran it: it goes on from here, unless they said no once.
    pub fn ran_by_hand(&mut self) {
        self.is_on.get_or_insert(true);
    }
    pub fn finished(&mut self, now: f64, error: Option<String>) {
        self.last = Some(now);
        self.failures = if error.is_some() { self.failures.saturating_add(1) } else { 0 };
        self.error = error;
    }
    /// Twice as long after every failure, up to a day.
    pub fn wait(&self, interval: u64) -> f64 {
        let once = (interval as f64).max(60.0);
        (once * 2f64.powi(self.failures.min(20) as i32)).min(DAY.max(once))
    }
    /// The moment of the next run. A clock that was set back doesn't put it off for longer than one wait.
    pub fn due(&self, interval: u64, now: f64) -> f64 {
        self.last.filter(|l| *l <= now).map_or(now, |l| l + self.wait(interval))
    }
}
