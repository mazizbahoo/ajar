//! Meetings: which one is worth showing, whether it is time, and how it is told. Every clock read is brought in.
//! `ics` reads what calendars are written in, `dav` asks servers for them.

pub mod dav;
pub mod ics;
mod link;

pub use link::{mail_address, Link, Provider};

use crate::calc::date::Step;
use crate::calc::{Calendar, Timestamp};
use std::collections::HashSet;

/// One occurrence.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Unique per occurrence: a series shares one name across all of them.
    pub id: String,
    pub title: String,
    pub start: Timestamp,
    pub end: Timestamp,
    pub is_all_day: bool,
    pub is_declined: bool,
    pub calendar_id: String,
    pub calendar_name: String,
    /// `#rrggbb`.
    pub color: Option<String>,
    pub link: Option<Link>,
}

const ENTRY: &str = "meeting:";

impl Event {
    pub fn entry_id(&self) -> String {
        format!("{ENTRY}{}", self.id)
    }
    pub fn id_of_entry(entry: &str) -> Option<&str> {
        entry.strip_prefix(ENTRY)
    }
    pub fn is_in_progress(&self, now: Timestamp) -> bool {
        self.start <= now && now < self.end
    }
    pub fn symbol(&self) -> &'static str {
        self.link.as_ref().map_or("calendar", |l| l.provider.symbol())
    }
    /// Two clocks, for a shared AM or PM must not go missing.
    pub fn range(&self, calendar: &Calendar) -> String {
        format!("{} – {}", calendar.clock(self.start, false), calendar.clock(self.end, false))
    }
}

fn seconds(from: Timestamp, to: Timestamp) -> f64 {
    (to.as_microsecond() - from.as_microsecond()) as f64 / 1e6
}
fn later(at: Timestamp, seconds: i64) -> Timestamp {
    Timestamp::from_microsecond(at.as_microsecond().saturating_add(seconds.saturating_mul(1_000_000))).unwrap_or(at)
}

/// The events that count: timed, not declined, not over, by their start. Every surface goes through here.
pub fn agenda(events: &[Event], now: Timestamp) -> Vec<&Event> {
    let mut all: Vec<&Event> = events.iter().filter(|e| !e.is_all_day && !e.is_declined && e.end > now).collect();
    all.sort_by_key(|e| e.start);
    all
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub lead_minutes: i64,
}

impl Window {
    /// The grace never outlives the meeting, so a stand-up clears at its end.
    pub fn carded<'a>(&self, events: &'a [Event], now: Timestamp) -> Option<&'a Event> {
        self.first(agenda(events, now).into_iter(), now)
    }
    fn first<'a>(&self, mut agenda: impl Iterator<Item = &'a Event>, now: Timestamp) -> Option<&'a Event> {
        let lead = self.lead_minutes * 60;
        agenda.find(|e| e.link.is_some() && now >= later(e.start, -lead) && now < later(e.start, lead).min(e.end))
    }
    /// The card first, so the shortcut joins what is on screen; then what runs, then what comes.
    pub fn joinable<'a>(&self, events: &'a [Event], now: Timestamp) -> Option<&'a Event> {
        let linked = || agenda(events, now).into_iter().filter(|e| e.link.is_some());
        self.carded(events, now).or_else(|| linked().find(|e| e.is_in_progress(now))).or_else(|| linked().find(|e| e.start > now))
    }
}

pub fn countdown(start: Timestamp, now: Timestamp) -> String {
    let left = seconds(now, start);
    if left > 0.0 {
        return tr!("in %@", duration((left / 60.0).ceil()));
    }
    tr!("Now")
}
/// The tray names the time left once a meeting has been under way for five minutes.
pub fn tray_countdown(e: &Event, now: Timestamp) -> String {
    if now >= later(e.start, 300) && now < e.end {
        return tr!("%@ left", duration((seconds(now, e.end) / 60.0).floor()));
    }
    countdown(e.start, now)
}
fn duration(minutes: f64) -> String {
    let minutes = minutes.max(1.0);
    if minutes <= 60.0 {
        return tr!("%@ min", minutes.to_string());
    }
    tr!("%@ hr", (minutes / 60.0).round().max(1.0).to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pill {
    pub text: String,
    pub is_imminent: bool,
}
/// A countdown until midnight, then the date, so tomorrow never passes for today.
pub fn row_pill(e: &Event, now: Timestamp, calendar: &Calendar) -> Option<Pill> {
    if e.is_in_progress(now) {
        return Some(Pill { text: tr!("Now"), is_imminent: true });
    }
    let left = seconds(now, e.start);
    if left <= 0.0 {
        return None;
    }
    let is_imminent = left <= 3600.0;
    let is_today = calendar.date(e.start) == calendar.date(now);
    let text = if is_imminent || is_today { countdown(e.start, now) } else { day_label(e.start, calendar) };
    Some(Pill { text, is_imminent })
}

/// `Aug 23`, in the order the computer writes dates.
fn month_day(at: Timestamp, calendar: &Calendar) -> String {
    calendar.text(at, crate::ai::plan_usage::day_pattern(&calendar.style.medium))
}
pub fn day_label(at: Timestamp, calendar: &Calendar) -> String {
    format!("{}, {}", calendar.text(at, "EEE"), month_day(at, calendar))
}

/// The day a meeting falls on, counted from today.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Day {
    pub start: Timestamp,
    /// Whole days after today. What still runs from before midnight is happening today.
    pub offset: i64,
}
impl Day {
    pub fn of(at: Timestamp, now: Timestamp, calendar: &Calendar) -> Self {
        let today = calendar.start_of_day(now).unwrap_or(now);
        let day = calendar.start_of_day(at).unwrap_or(at);
        let offset = calendar.days(today, day).max(0);
        Self { start: if offset == 0 { today } else { day }, offset }
    }
    pub fn title(&self, calendar: &Calendar) -> String {
        let date = month_day(self.start, calendar);
        match self.offset {
            0 => tr!("Today, %@", date),
            1 => tr!("Tomorrow, %@", date),
            _ => format!("{}, {date}", calendar.text(self.start, "EEEE")),
        }
    }
}
pub fn by_day<'a>(agenda: &[&'a Event], now: Timestamp, calendar: &Calendar) -> Vec<(Day, Vec<&'a Event>)> {
    let mut days: Vec<(Day, Vec<&Event>)> = vec![];
    for e in agenda {
        let day = Day::of(e.start, now, calendar);
        match days.last_mut() {
            Some((d, all)) if *d == day => all.push(e),
            _ => days.push((day, vec![e])),
        }
    }
    days
}

/// The days that are read, today included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    Today = 1,
    TodayAndTomorrow = 2,
    NextSevenDays = 7,
}
impl Span {
    pub const ALL: [Self; 3] = [Self::Today, Self::TodayAndTomorrow, Self::NextSevenDays];
    pub fn of(raw: i64) -> Self {
        Self::ALL.into_iter().find(|s| *s as i64 == raw).unwrap_or(Self::TodayAndTomorrow)
    }
    pub fn title(self) -> String {
        match self {
            Self::Today => tr!("Today"),
            Self::TodayAndTomorrow => tr!("Today and Tomorrow"),
            Self::NextSevenDays => tr!("Next 7 Days"),
        }
    }
    pub fn nothing_scheduled(self) -> String {
        match self {
            Self::Today => tr!("Nothing scheduled today"),
            Self::TodayAndTomorrow => tr!("Nothing scheduled today or tomorrow"),
            Self::NextSevenDays => tr!("Nothing scheduled in the next 7 days"),
        }
    }
    /// From midnight today to midnight at its end.
    pub fn interval(self, now: Timestamp, calendar: &Calendar) -> (Timestamp, Timestamp) {
        let start = calendar.start_of_day(now).unwrap_or(now);
        (start, calendar.add(start, self as i64, Step::Day).unwrap_or(start))
    }
}

/// Which event the tray carries, and for how long.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    /// None keeps the next event up for the rest of today.
    pub lead_minutes: Option<i64>,
    /// None keeps it until it ends, 0 hides it as it starts.
    pub hide_after_minutes: Option<i64>,
    pub linked_only: bool,
}
impl Summary {
    pub const TITLE_CAP: usize = 24;
    /// The earliest inside its window and not dismissed, so one that hides hands over to the next.
    pub fn event<'a>(&self, events: &'a [Event], now: Timestamp, dismissed: &HashSet<String>, calendar: &Calendar) -> Option<&'a Event> {
        let is_due = |e: &Event| match self.lead_minutes {
            None => is_soon(e, now, calendar),
            Some(lead) => now >= later(e.start, -lead * 60),
        };
        let hides_at = |e: &Event| self.hide_after_minutes.map_or(e.end, |m| later(e.start, m * 60).min(e.end));
        let is_in = |e: &Event| !dismissed.contains(&e.id) && (!self.linked_only || e.link.is_some()) && is_due(e) && now < hides_at(e);
        agenda(events, now).into_iter().find(|e| is_in(e))
    }
    /// A hard cap is the only thing that bounds what stands in the tray.
    pub fn title(title: &str) -> String {
        if title.chars().count() <= Self::TITLE_CAP {
            return title.into();
        }
        format!("{}…", title.chars().take(Self::TITLE_CAP - 1).collect::<String>().trim())
    }
}
/// A meeting after midnight shows as it nears, but must not hold today's tray for hours.
fn is_soon(e: &Event, now: Timestamp, calendar: &Calendar) -> bool {
    calendar.date(e.start) == calendar.date(now) || e.start <= later(now, 30 * 60)
}
pub fn has_upcoming(events: &[Event], now: Timestamp, calendar: &Calendar) -> bool {
    agenda(events, now).into_iter().any(|e| is_soon(e, now, calendar))
}

/// Which meeting opens itself: never early, never one already under way when armed, never the same twice.
pub fn auto_join<'a>(events: &'a [Event], now: Timestamp, window: Window, armed_at: Timestamp, named_only: bool, joined: &HashSet<String>) -> Option<&'a Event> {
    // Left out before the pick, so a bare link can't stand in front of a call that starts beside it.
    let is_open = |e: &&Event| !named_only || e.link.as_ref().is_none_or(|l| l.provider != Provider::Generic);
    let pick = window.first(agenda(events, now).into_iter().filter(is_open), now)?;
    (pick.start >= armed_at && now >= pick.start && !joined.contains(&pick.id)).then_some(pick)
}

/// What Create Event collects.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub title: String,
    pub start_offset: i64,
    pub duration: i64,
}
impl Default for Draft {
    fn default() -> Self {
        Self { title: String::new(), start_offset: 0, duration: 30 }
    }
}
impl Draft {
    pub const START_OFFSETS: [i64; 4] = [0, 15, 30, 60];
    pub const DURATIONS: [i64; 4] = [15, 30, 45, 60];
    pub fn is_valid(&self) -> bool {
        !self.title.trim().is_empty()
    }
    pub fn start(&self, now: Timestamp) -> Timestamp {
        later(now, self.start_offset * 60)
    }
    pub fn end(&self, now: Timestamp) -> Timestamp {
        later(self.start(now), self.duration * 60)
    }
    pub fn offset_label(minutes: i64) -> String {
        if minutes == 0 { tr!("Now") } else { Self::duration_label(minutes) }
    }
    pub fn duration_label(minutes: i64) -> String {
        if minutes % 60 == 0 { tr!("%@ hr", (minutes / 60).to_string()) } else { tr!("%@ min", minutes.to_string()) }
    }
}

/// What only a meeting's page shows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Details {
    pub location: Option<String>,
    pub notes: Option<String>,
    pub attendees: Vec<Attendee>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    Accepted,
    Tentative,
    Declined,
    Pending,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Attendee {
    pub name: String,
    pub response: Response,
    pub is_organizer: bool,
}
impl Details {
    pub fn new(location: Option<&str>, notes: Option<&str>, attendees: Vec<Attendee>) -> Self {
        let (mut all, guests): (Vec<_>, Vec<_>) = attendees.into_iter().partition(|a| a.is_organizer);
        all.extend(guests);
        Self { location: location.and_then(not_blank), notes: notes.and_then(plain_notes), attendees: all }
    }
}
fn not_blank(text: &str) -> Option<String> {
    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}
/// Some servers keep a description as HTML. The page shows its text, never its markup.
pub fn plain_notes(notes: &str) -> Option<String> {
    let re = |pattern: &str| regex_lite::Regex::new(pattern).expect("a pattern of ours");
    if !re(r"(?i)</?(?:a|b|i|u|p|br|div|span|strong|em|ul|ol|li)\b[^>]*>").is_match(notes) {
        return not_blank(notes);
    }
    let text = re(r"(?i)(?:<br\s*/?>|</(?:p|div|li)>)").replace_all(notes, "\n");
    let text = re(r"(?i)<li\b[^>]*>").replace_all(&text, "• ");
    let text = re(r"<[^>]+>").replace_all(&text, "");
    let text = [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")]
        .iter()
        .fold(text.into_owned(), |t, (code, sign)| t.replace(code, sign));
    not_blank(&re(r"\n{3,}").replace_all(&text, "\n\n"))
}
