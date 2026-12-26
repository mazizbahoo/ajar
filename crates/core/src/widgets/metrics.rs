//! The graphs: counters that only grow, the rates between two readings, and the last minute of those.

use super::Widget;
use std::collections::{BTreeMap, BTreeSet};

/// Time spent since Windows started, in any unit that is the same for all three. It may wrap around.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuTicks {
    pub user: u32,
    pub system: u32,
    pub idle: u32,
}
impl CpuTicks {
    pub fn usage(&self, old: &Self) -> Option<Cpu> {
        let since = |now: u32, then: u32| f64::from(now.wrapping_sub(then));
        let (user, system) = (since(self.user, old.user), since(self.system, old.system));
        let total = user + system + since(self.idle, old.idle);
        (total > 0.0).then(|| Cpu { user: user / total, system: system / total })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cpu {
    pub user: f64,
    pub system: f64,
}
impl Cpu {
    pub fn total(&self) -> f64 {
        self.user + self.system
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Memory {
    pub used: u64,
    pub total: u64,
}
impl Memory {
    pub fn fraction(&self) -> f64 {
        self.used as f64 / self.total as f64
    }
}
/// Bytes a second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rates {
    pub down: f64,
    pub up: f64,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    pub received: u64,
    pub sent: u64,
}

/// One reading.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Counters {
    /// Seconds on a clock that is never set back.
    pub time: f64,
    pub cpu: Option<CpuTicks>,
    pub memory: Option<Memory>,
    /// By network interface.
    pub links: Option<BTreeMap<u32, Link>>,
}
impl Counters {
    fn rates(&self, old: &Self, seconds: f64) -> Option<Rates> {
        let (links, previous) = (self.links.as_ref()?, old.links.as_ref()?);
        let mut sum = None;
        for (id, link) in links {
            let Some(last) = previous.get(id).filter(|l| link.received >= l.received && link.sent >= l.sent) else { continue };
            let (down, up) = sum.get_or_insert((0.0, 0.0));
            *down += (link.received - last.received) as f64;
            *up += (link.sent - last.sent) as f64;
        }
        sum.filter(|_| seconds > 0.0).map(|(down, up)| Rates { down: down / seconds, up: up / seconds })
    }
}

/// One point of the graphs.
#[derive(Debug, Clone, PartialEq)]
pub struct Metrics {
    pub time: f64,
    pub cpu: Option<Cpu>,
    pub memory: Option<Memory>,
    pub rates: Option<Rates>,
    /// Nothing leads up to it: the line begins here.
    pub starts_segment: bool,
}
impl Metrics {
    pub fn new(now: &Counters, old: Option<&Counters>) -> Self {
        let old = old.filter(|o| now.time > o.time && now.time - o.time < 3.0);
        Self {
            time: now.time,
            memory: now.memory,
            cpu: old.and_then(|o| now.cpu?.usage(o.cpu.as_ref()?)),
            rates: old.and_then(|o| now.rates(o, now.time - o.time)),
            starts_segment: old.is_none(),
        }
    }
}

pub const SECONDS: f64 = 60.0;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct History {
    pub points: Vec<Metrics>,
}
impl History {
    /// Lets go of what no card shows any more.
    pub fn retain(&mut self, kinds: &BTreeSet<Widget>) {
        if !kinds.iter().any(Widget::is_graph) {
            self.points.clear();
        }
        for p in &mut self.points {
            p.cpu = p.cpu.filter(|_| kinds.contains(&Widget::Cpu));
            p.memory = p.memory.filter(|_| kinds.contains(&Widget::Memory));
            p.rates = p.rates.filter(|_| kinds.contains(&Widget::Network));
        }
    }
    pub fn append(&mut self, sample: Metrics) {
        let start = sample.time - SECONDS;
        self.points.retain(|p| p.time >= start);
        self.points.push(sample);
        if self.points.len() > SECONDS as usize + 1 {
            self.points.remove(0);
        }
    }
}
