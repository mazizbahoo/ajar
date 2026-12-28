//! How much of a Claude or ChatGPT plan is used, as their own commands tell it.

use super::brand::Brand;
use super::installed::Account;
use crate::calc::date::Calendar;
use crate::volume::percentage;
use jiff::Timestamp;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

pub const FIVE_HOURS: f64 = 5.0 * 3600.0;
pub const WEEK: f64 = 7.0 * 86_400.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Provider {
    Claude,
    ChatGpt,
}
impl Provider {
    pub const ALL: [Self; 2] = [Self::Claude, Self::ChatGpt];
    pub fn raw(self) -> &'static str {
        if self == Self::Claude {
            "claude"
        } else {
            "chatGPT"
        }
    }
    pub fn title(self) -> &'static str {
        if self == Self::Claude {
            "Claude"
        } else {
            "ChatGPT"
        }
    }
    pub fn brand(self) -> Brand {
        if self == Self::Claude {
            Brand::Claude
        } else {
            Brand::OpenAi
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Usage(PlanUsage),
    Unavailable,
    Failed,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResetCredit {
    pub id: String,
    pub count: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Normal,
    High,
    Critical,
}
impl Level {
    /// Names its colour to the page.
    pub fn raw(self) -> &'static str {
        ["normal", "high", "critical"][self as usize]
    }
}

/// One limit: how much of it is used, and when it starts over.
#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub id: String,
    pub title: String,
    /// From 0 to 100.
    pub used: f64,
    pub duration: Option<f64>,
    pub resets_at: Option<f64>,
}
impl Window {
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        used: f64,
        duration: Option<f64>,
        resets_at: Option<f64>,
    ) -> Self {
        Self { id: id.into(), title: title.into(), used: used.clamp(0.0, 100.0), duration, resets_at }
    }
    pub fn level(&self) -> Level {
        match self.used {
            95.0.. => Level::Critical,
            80.0.. => Level::High,
            _ => Level::Normal,
        }
    }
    pub fn fraction(&self) -> f64 {
        self.used / 100.0
    }
    pub fn elapsed(&self, now: f64) -> Option<f64> {
        let duration = self.duration.filter(|d| *d > 0.0)?;
        Some(((duration - (self.resets_at? - now)) / duration).clamp(0.0, 1.0))
    }
    /// When it runs out at this pace, if that is before it starts over.
    pub fn exhaustion(&self, now: f64) -> Option<f64> {
        let (elapsed, duration) = (self.elapsed(now)?, self.duration?);
        // Early on, one burst would foretell an end that never comes.
        if elapsed < 0.1 || self.used <= 0.0 || self.used >= 100.0 {
            return None;
        }
        let at = now + (100.0 - self.used) / (self.used / (elapsed * duration));
        self.resets_at.filter(|resets| at < *resets).map(|_| at)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanUsage {
    pub plan: Option<String>,
    pub windows: Vec<Window>,
    pub reset_credit: Option<ResetCredit>,
}

fn window_title(minutes: i64) -> String {
    match minutes {
        10_080 => tr!("Weekly"),
        m if m % 1440 == 0 => tr!("%@-day", (m / 1440).to_string()),
        m if m % 60 == 0 => tr!("%@-hour", (m / 60).to_string()),
        m => tr!("%@-minute", m.to_string()),
    }
}
/// The one a card shows before there is a real one.
pub fn sample() -> Window {
    Window::new("five_hour", window_title(300), 38.0, Some(FIVE_HOURS), None)
}

// ---- What Claude says

const REQUEST: &str = "ajar-usage";
pub fn claude_request() -> String {
    format!("{}\n", json!({"type": "control_request", "request_id": REQUEST, "request": {"subtype": "get_usage"}}))
}
/// Whether a whole line carries the answer.
pub fn is_claude_answer(line: &str) -> bool {
    line.contains(REQUEST)
}
pub fn claude(output: &str) -> Reading {
    let answer = output.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).find_map(|mut v| {
        (v["type"] == "control_response" && v["response"]["request_id"] == REQUEST).then(|| v["response"]["response"].take())
    });
    let Some(answer) = answer.filter(Value::is_object) else { return Reading::Failed };
    if answer["rate_limits_available"] != true {
        return Reading::Unavailable;
    }
    let limits = &answer["rate_limits"];
    let window = |value: &Value, id: String, title: String, duration: f64| {
        let resets = value["resets_at"].as_str().and_then(|t| t.parse::<Timestamp>().ok());
        let resets = resets.map(|t| t.as_millisecond() as f64 / 1000.0);
        Some(Window::new(id, title, value["utilization"].as_f64()?, Some(duration), resets))
    };
    let both = [("five_hour", window_title(300), FIVE_HOURS), ("seven_day", tr!("Weekly"), WEEK)];
    let mut windows: Vec<Window> =
        both.into_iter().filter_map(|(id, title, length)| window(&limits[id], id.into(), title, length)).collect();
    let mut scoped = HashSet::new();
    for entry in limits["model_scoped"].as_array().into_iter().flatten() {
        let name = entry["display_name"].as_str().unwrap_or("").trim();
        let low = name.to_lowercase();
        let made = (!name.is_empty()).then(|| window(entry, format!("model:{low}"), tr!("%@ weekly", name), WEEK)).flatten();
        if let Some(made) = made {
            windows.push(made);
            scoped.insert(low);
        }
    }
    for (key, name) in [("seven_day_opus", "Opus"), ("seven_day_sonnet", "Sonnet")] {
        if !scoped.contains(&name.to_lowercase()) {
            windows.extend(window(&limits[key], key.into(), tr!("%@ weekly", name), WEEK));
        }
    }
    if windows.is_empty() {
        return Reading::Failed;
    }
    let plan = Account { email: None, plan: answer["subscription_type"].as_str().map(Into::into) }.plan_title();
    Reading::Usage(PlanUsage { plan, windows, reset_credit: None })
}

// ---- What Codex says

const GENERAL: &str = "codex";
pub fn codex(answer: &Value) -> Option<PlanUsage> {
    let all = answer["rateLimitsByLimitId"].as_object();
    let mut limits: Vec<(&str, &Value)> =
        all.into_iter().flatten().filter(|(_, v)| v.is_object()).map(|(id, v)| (id.as_str(), v)).collect();
    if limits.is_empty() && answer["rateLimits"].is_object() {
        limits.push((GENERAL, &answer["rateLimits"]));
    }
    limits.sort_by_key(|(id, _)| (*id != GENERAL, *id));
    let mut windows = vec![];
    for (id, limit) in &limits {
        let name = (*id != GENERAL).then(|| limit["limitName"].as_str().unwrap_or(id));
        for slot in ["primary", "secondary"] {
            let value = &limit[slot];
            let Some(used) = value["usedPercent"].as_f64() else { continue };
            let minutes = value["windowDurationMins"].as_i64().filter(|m| *m > 0);
            let title = match minutes {
                Some(m) => window_title(m),
                None if slot == "primary" => tr!("Primary window"),
                None => tr!("Secondary window"),
            };
            let title = name.map_or(title.clone(), |name| format!("{name} · {title}"));
            let resets = value["resetsAt"].as_f64().filter(|t| *t > 0.0);
            windows.push(Window::new(format!("{id}/{slot}"), title, used, minutes.map(|m| m as f64 * 60.0), resets));
        }
    }
    if windows.is_empty() {
        return None;
    }
    let plan = limits[0].1["planType"].as_str();
    let plan = plan.map(|p| Account { email: None, plan: Some(p.into()) }.codex_plan());
    Some(PlanUsage { plan, windows, reset_credit: available_credit(answer, None) })
}
pub fn available_credit(answer: &Value, wanted: Option<&str>) -> Option<ResetCredit> {
    let summary = &answer["rateLimitResetCredits"];
    let count = summary["availableCount"].as_f64().filter(|n| n.fract() == 0.0 && *n > 0.0)?;
    summary["credits"].as_array()?.iter().find_map(|credit| {
        let id = credit["id"].as_str().filter(|id| !id.is_empty() && wanted.is_none_or(|w| w == *id))?;
        let is_it = credit["status"] == "available" && credit["resetType"] == "codexRateLimits";
        is_it.then(|| ResetCredit { id: id.into(), count: count as usize })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetOutcome {
    Reset,
    AlreadyRedeemed,
    NothingToReset,
    NoCredit,
}
impl ResetOutcome {
    pub fn from_raw(raw: &str) -> Option<Self> {
        Some(match raw {
            "reset" => Self::Reset,
            "alreadyRedeemed" => Self::AlreadyRedeemed,
            "nothingToReset" => Self::NothingToReset,
            "noCredit" => Self::NoCredit,
            _ => return None,
        })
    }
    pub fn message(self) -> String {
        match self {
            Self::Reset | Self::AlreadyRedeemed => tr!("ChatGPT limits reset"),
            Self::NothingToReset => tr!("Nothing to reset yet"),
            Self::NoCredit => tr!("No resets available"),
        }
    }
    /// As a readout names it.
    pub fn tone(self) -> &'static str {
        match self {
            Self::Reset | Self::AlreadyRedeemed => "success",
            Self::NothingToReset => "neutral",
            Self::NoCredit => "danger",
        }
    }
}

impl PlanUsage {
    pub fn window(&self, id: &str) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }
}

// ---- What the tray shows

pub type All = BTreeMap<Provider, PlanUsage>;

/// The limit the tray's gauge follows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Pin {
    /// Whichever is used most.
    #[default]
    Automatic,
    Window(Provider, String),
}
impl Pin {
    pub fn from_raw(raw: Option<&str>) -> Self {
        let parts = raw.and_then(|r| r.split_once(':'));
        let known = parts.and_then(|(p, id)| Some((Provider::ALL.into_iter().find(|x| x.raw() == p)?, id)));
        known.map_or(Self::Automatic, |(p, id)| Self::Window(p, id.into()))
    }
    pub fn raw(&self) -> Option<String> {
        match self {
            Self::Automatic => None,
            Self::Window(p, id) => Some(format!("{}:{id}", p.raw())),
        }
    }
    fn pinned<'a>(&self, all: &'a All) -> Option<(Provider, &'a Window)> {
        let Self::Window(p, id) = self else { return None };
        Some((*p, all.get(p)?.window(id)?))
    }
    pub fn effective(&self, all: &All) -> Self {
        if self.pinned(all).is_some() {
            self.clone()
        } else {
            Self::Automatic
        }
    }
    pub fn target<'a>(&self, all: &'a All) -> Option<(Provider, &'a Window)> {
        self.pinned(all).or_else(|| {
            let every = all.iter().flat_map(|(p, u)| u.windows.iter().map(|w| (*p, w)));
            // The first of equals.
            every.reduce(|a, b| if b.1.used > a.1.used { b } else { a })
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertKind {
    Reached(Level),
    Reset,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub kind: AlertKind,
    pub message: String,
}
/// The first reading has nothing to compare with, so a limit already high stays quiet.
pub fn alert(provider: Provider, old: Option<&PlanUsage>, new: &PlanUsage) -> Option<Alert> {
    let mut reached: Option<&Window> = None;
    let mut reset: Option<&Window> = None;
    for window in &new.windows {
        let Some(before) = old?.window(&window.id) else { continue };
        if window.level() > before.level() && window.level() > reached.map_or(Level::Normal, Window::level) {
            reached = Some(window);
        } else if before.level() > Level::Normal && window.used < before.used / 2.0 {
            reset = reset.or(Some(window));
        }
    }
    if let Some(w) = reached {
        let message = tr!("%@ %@ limit at %@%", provider.title(), w.title, (w.used.round() as i64).to_string());
        return Some(Alert { kind: AlertKind::Reached(w.level()), message });
    }
    reset.map(|w| Alert { kind: AlertKind::Reset, message: tr!("%@ %@ limit reset", provider.title(), w.title) })
}

// ---- Reading again and again

const MINIMUM_GAP: f64 = 30.0;
const STALE_AFTER: f64 = 15.0 * 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    RefreshFailed,
    Updated { ago: f64 },
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub usage: Option<PlanUsage>,
    pub updated_at: Option<f64>,
    pub is_refreshing: bool,
    pub failed: bool,
}
impl Entry {
    pub fn note(&self, now: f64) -> Option<Note> {
        let at = self.updated_at.filter(|_| self.usage.is_some())?;
        if self.failed {
            return Some(Note::RefreshFailed);
        }
        (now - at >= STALE_AFTER).then_some(Note::Updated { ago: now - at })
    }
}

/// Where a reading stands among all others, by when it was begun.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Begun(u64);

/// Keeps the newest reading of each, whichever way it came and however late an older one arrives.
#[derive(Debug, Default)]
pub struct Monitor {
    pub entries: BTreeMap<Provider, Entry>,
    begun: u64,
    /// The reading under way, and whether another one is wanted right after it.
    under_way: BTreeMap<Provider, (Begun, bool)>,
    last_read: BTreeMap<Provider, f64>,
    latest: BTreeMap<Provider, Begun>,
}
/// What came of a reading.
#[derive(Debug, PartialEq)]
pub enum Finished {
    /// Nothing anyone has to hear of.
    Quiet,
    /// It is the newest; this was there before.
    Published { before: Option<PlanUsage> },
    /// It was asked for anew meanwhile.
    Again(Begun),
}
impl Monitor {
    pub fn usage(&self) -> All {
        self.entries.iter().filter_map(|(p, e)| Some((*p, e.usage.clone()?))).collect()
    }
    pub fn begin(&mut self) -> Begun {
        self.begun += 1;
        Begun(self.begun)
    }
    /// Starts a reading unless one is under way or was made just now.
    pub fn read(&mut self, p: Provider, force: bool, now: f64) -> Option<Begun> {
        if let Some((_, again)) = self.under_way.get_mut(&p) {
            *again |= force;
            return None;
        }
        if !force && self.last_read.get(&p).is_some_and(|last| (0.0..MINIMUM_GAP).contains(&(now - last))) {
            return None;
        }
        let begun = self.begin();
        self.last_read.insert(p, now);
        self.under_way.insert(p, (begun, false));
        self.entries.entry(p).or_default().is_refreshing = true;
        Some(begun)
    }
    pub fn finish(&mut self, p: Provider, begun: Begun, reading: Reading, now: f64) -> Finished {
        let Some((_, again)) = self.under_way.get(&p).copied().filter(|(b, _)| *b == begun) else { return Finished::Quiet };
        self.under_way.remove(&p);
        if again {
            return self.read(p, true, now).map_or(Finished::Quiet, Finished::Again);
        }
        let is_current = self.is_current(p, begun);
        let entry = self.entries.entry(p).or_default();
        entry.is_refreshing = false;
        if !is_current {
            return Finished::Quiet;
        }
        match reading {
            Reading::Usage(usage) => return self.store(p, usage, begun, now),
            Reading::Unavailable => {
                self.latest.insert(p, begun);
                self.entries.remove(&p);
            }
            Reading::Failed => entry.failed = true,
        }
        Finished::Quiet
    }
    /// A chat's own process told it.
    pub fn apply(&mut self, p: Provider, usage: PlanUsage, begun: Begun, now: f64) -> Finished {
        if !self.is_current(p, begun) {
            return Finished::Quiet;
        }
        self.last_read.insert(p, now);
        self.store(p, usage, begun, now)
    }
    fn is_current(&self, p: Provider, begun: Begun) -> bool {
        self.latest.get(&p).is_none_or(|latest| begun >= *latest)
    }
    fn store(&mut self, p: Provider, usage: PlanUsage, begun: Begun, now: f64) -> Finished {
        self.latest.insert(p, begun);
        let is_refreshing = self.under_way.contains_key(&p);
        let new = Entry { usage: Some(usage), updated_at: Some(now), is_refreshing, failed: false };
        Finished::Published { before: self.entries.insert(p, new).and_then(|e| e.usage) }
    }
    /// Forgets one whose account went or changed.
    pub fn forget(&mut self, p: Provider) {
        self.under_way.remove(&p);
        self.last_read.remove(&p);
        self.latest.remove(&p);
        self.entries.remove(&p);
    }
    /// Lets go of what is under way and keeps what is known.
    pub fn pause(&mut self) {
        self.under_way.clear();
        for p in Provider::ALL {
            match self.entries.get_mut(&p) {
                Some(e) if e.usage.is_some() => e.is_refreshing = false,
                _ => self.forget(p),
            }
        }
    }
    pub fn clear(&mut self) {
        Provider::ALL.into_iter().for_each(|p| self.forget(p));
    }
}

// ---- In words

/// "3d 1h" or "2h 14m", never "0m": what starts over in less than a minute is still ahead.
pub fn duration_text(seconds: f64) -> String {
    let minutes = (seconds.max(60.0) / 60.0) as i64;
    let parts = [
        (minutes / 1440, tr!("%@d", (minutes / 1440).to_string())),
        (minutes / 60 % 24, tr!("%@h", (minutes / 60 % 24).to_string())),
        (minutes % 60, tr!("%@m", (minutes % 60).to_string())),
    ];
    let some: Vec<String> = parts.into_iter().filter(|(n, _)| *n > 0).take(2).map(|p| p.1).collect();
    some.join(" ")
}
/// The clock, with the day where that is another one.
pub fn reset_text(at: f64, now: f64, calendar: &Calendar) -> String {
    let instant = |t: f64| Timestamp::from_second(t as i64).unwrap_or_default();
    let (date, today) = (instant(at), instant(now));
    if calendar.date(date) == calendar.date(today) {
        return calendar.clock(date, false);
    }
    if at - now < WEEK {
        return format!("{} {}", calendar.text(date, "EEE"), calendar.clock(date, false));
    }
    calendar.text(date, day_pattern(&calendar.style.medium))
}
/// A date's pattern without its year and what set that apart.
pub(crate) fn day_pattern(medium: &str) -> &str {
    let Some((start, end)) = medium.find('y').zip(medium.rfind('y')) else { return medium };
    let around = |c: char| c.is_whitespace() || matches!(c, ',' | '/' | '-' | '.');
    let (before, after) = (medium[..start].trim_end_matches(around), medium[end + 1..].trim_start_matches(around));
    // A word such as `'de'` or `'年'` belongs to the year it touches.
    if before.contains('d') {
        let word = before.strip_suffix('\'').and_then(|b| b.rfind('\''));
        word.map_or(before, |at| before[..at].trim_end())
    } else {
        let word = after.strip_prefix('\'').and_then(|a| a.find('\''));
        word.map_or(after, |at| after[at + 2..].trim_start())
    }
}
pub fn percent_text(used: f64, pattern: u8) -> String {
    percentage(used / 100.0, pattern)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_date_goes_without_its_year() {
        for (medium, day) in [
            ("MMM d, yyyy", "MMM d"),
            ("d. MMM yyyy", "d. MMM"),
            ("d MMM yyyy", "d MMM"),
            ("d 'de' MMM 'de' yyyy", "d 'de' MMM"),
            ("d MMM yyyy 'г.'", "d MMM"),
            ("yyyy'年'M'月'd'日'", "M'月'd'日'"),
            ("yyyy-MM-dd", "MM-dd"),
        ] {
            assert_eq!(super::day_pattern(medium), day, "{medium}");
        }
    }
}
