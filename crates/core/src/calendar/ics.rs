//! iCalendar (RFC 5545): the text every calendar is handed over in, and the occurrences it stands for.
//! A server or a file wrote it, so nothing here trusts it: what can't be read is left out, and a rule has an end.

use super::{mail_address, Attendee, Details, Event, Link, Response};
use crate::calc::date::Zone;
use crate::calc::{Calendar, Timestamp};
use jiff::civil::{Date, DateTime, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{Span, ToSpan};
use std::collections::{HashMap, HashSet};

/// More periods than any calendar's oldest daily event has.
const MOST_PERIODS: usize = 40_000;

/// One occurrence with all its invite says.
#[derive(Debug, Clone, PartialEq)]
pub struct Occurrence {
    pub event: Event,
    pub details: Details,
}

/// The calendar a text belongs to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    /// The user's own addresses there.
    pub me: Vec<String>,
}

// ---- Lines

#[derive(Debug, Clone, Default)]
struct Prop {
    name: String,
    params: Vec<(String, String)>,
    value: String,
}
impl Prop {
    fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
    fn text(&self) -> String {
        let (mut out, mut chars) = (String::new(), self.value.chars());
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('n' | 'N') => out.push('\n'),
                    Some(other) => out.push(other),
                    None => {}
                },
                c => out.push(c),
            }
        }
        out
    }
}
fn prop(line: &str) -> Option<Prop> {
    // A `:` or `;` between quotes belongs to a parameter.
    let mut quoted = false;
    let (mut cuts, mut colon) = (vec![], None);
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => cuts.push(i),
            ':' if !quoted => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    cuts.push(colon);
    let name = line[..cuts[0]].to_uppercase();
    let param = |w: &[usize]| {
        let (n, v) = line[w[0] + 1..w[1]].split_once('=')?;
        Some((n.to_uppercase(), v.trim_matches('"').to_owned()))
    };
    Some(Prop { name, params: cuts.windows(2).filter_map(param).collect(), value: line[colon + 1..].to_owned() })
}

#[derive(Debug, Clone, Default)]
struct Part {
    name: String,
    props: Vec<Prop>,
    parts: Vec<Part>,
}
impl Part {
    fn get(&self, name: &str) -> Option<&Prop> {
        self.props.iter().find(|p| p.name == name)
    }
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Prop> {
        self.props.iter().filter(move |p| p.name == name)
    }
    fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(Prop::text)
    }
}
fn parse(text: &str) -> Part {
    // A line goes on where the next one starts with a blank.
    let mut lines: Vec<String> = vec![];
    for line in text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)) {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(more), Some(last)) => last.push_str(more),
            _ => lines.push(line.to_owned()),
        }
    }
    let mut open = vec![Part::default()];
    for p in lines.iter().filter_map(|l| prop(l)) {
        match p.name.as_str() {
            "BEGIN" => open.push(Part { name: p.value.trim().to_uppercase(), ..Default::default() }),
            "END" if open.len() > 1 => {
                let done = open.pop().expect("one is open");
                open.last_mut().expect("the first stays").parts.push(done);
            }
            "END" => {}
            _ => open.last_mut().expect("the first stays").props.push(p),
        }
    }
    while open.len() > 1 {
        let done = open.pop().expect("one is open");
        open.last_mut().expect("the first stays").parts.push(done);
    }
    open.pop().unwrap_or_default()
}

// ---- Times

#[derive(Debug, Clone)]
enum When {
    Day(Date),
    /// In its zone; none is the computer's own.
    Clock(DateTime, Option<TimeZone>),
}
struct Zones<'a> {
    own: &'a Calendar,
    named: HashMap<String, TimeZone>,
}
impl Zones<'_> {
    fn get(&self, id: &str) -> Option<TimeZone> {
        if let Some(zone) = self.named.get(id) {
            return Some(zone.clone());
        }
        // Some programs put a path of their own before the name.
        let starts = std::iter::once(0).chain(id.match_indices('/').map(|(i, _)| i + 1));
        starts.filter_map(|i| Zone::get(&id[i..])).map(|z| z.tz().clone()).next()
    }
    fn read(&self, value: &str, p: &Prop) -> Option<When> {
        let value = value.trim();
        let digits = |r: std::ops::Range<usize>| value.get(r)?.parse::<i16>().ok();
        let date = Date::new(digits(0..4)?, digits(4..6)? as i8, digits(6..8)? as i8).ok()?;
        if value.len() == 8 {
            return Some(When::Day(date));
        }
        let time = Time::new(digits(9..11)? as i8, digits(11..13)? as i8, digits(13..15).unwrap_or(0).min(59) as i8, 0).ok()?;
        let zone = if value.ends_with('Z') { Some(TimeZone::UTC) } else { p.param("TZID").and_then(|id| self.get(id)) };
        Some(When::Clock(date.to_datetime(time), zone))
    }
    fn instant(&self, at: DateTime, zone: Option<&TimeZone>) -> Option<Timestamp> {
        let zone = zone.cloned().unwrap_or_else(|| self.own.zone.tz().clone());
        Some(at.to_zoned_datetime(zone).ok()?.timestamp())
    }
    fn at(&self, when: &When) -> Option<Timestamp> {
        match when {
            When::Day(d) => self.own.start(*d),
            When::Clock(t, zone) => self.instant(*t, zone.as_ref()),
        }
    }
}
/// A zone the calendar explains itself: Exchange names it as Windows does, which no table of ours knows.
fn explained(zone: &Part) -> Option<TimeZone> {
    let latest = |name: &str| {
        let start = |p: &Part| p.get("DTSTART").map(|d| d.value.clone()).unwrap_or_default();
        zone.parts.iter().filter(|p| p.name == name).max_by_key(|p| start(p))
    };
    let offset = |p: &Part| {
        let v = p.get("TZOFFSETTO")?.value.trim().to_owned();
        let n = |r: std::ops::Range<usize>| v.get(r).and_then(|d| d.parse::<i32>().ok());
        let minutes = n(1..3)? * 60 + n(3..5)?;
        Some(if v.starts_with('-') { -minutes } else { minutes })
    };
    // POSIX counts west of Greenwich.
    let shift = |m: i32| format!("{}{}:{:02}", if m > 0 { "-" } else { "" }, m.abs() / 60, m.abs() % 60);
    let change = |p: &Part| {
        let rule = Rule::read(&p.get("RRULE")?.value)?;
        let (n, day) = *rule.by_day.first()?;
        let clock = p.get("DTSTART")?.value.get(9..13)?.to_owned();
        let week = if n < 0 { 5 } else { n.clamp(1, 5) };
        Some(format!(",M{}.{week}.{}/{}:{}", rule.by_month.first()?, day.to_sunday_zero_offset(), clock.get(..2)?, clock.get(2..)?))
    };
    let standard = latest("STANDARD").or_else(|| latest("DAYLIGHT"))?;
    let mut posix = format!("AAA{}", shift(offset(standard)?));
    if let Some(summer) = latest("DAYLIGHT") {
        if let (Some(o), Some(from), Some(to)) = (offset(summer), change(summer), change(standard)) {
            posix += &format!("BBB{}{from}{to}", shift(o));
        }
    }
    TimeZone::posix(&posix).ok()
}

// ---- Rules

#[derive(Debug, Clone, Copy, PartialEq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
#[derive(Debug, Clone)]
struct Rule {
    freq: Freq,
    interval: i64,
    count: Option<usize>,
    until: Option<String>,
    by_month: Vec<i8>,
    by_week: Vec<i64>,
    by_year_day: Vec<i64>,
    by_month_day: Vec<i64>,
    /// Which one in the period, 0 for every one.
    by_day: Vec<(i64, Weekday)>,
    by_hour: Vec<i8>,
    by_minute: Vec<i8>,
    by_position: Vec<i64>,
    week_start: Weekday,
}
fn weekday(code: &str) -> Option<Weekday> {
    Some(match code {
        "MO" => Weekday::Monday,
        "TU" => Weekday::Tuesday,
        "WE" => Weekday::Wednesday,
        "TH" => Weekday::Thursday,
        "FR" => Weekday::Friday,
        "SA" => Weekday::Saturday,
        "SU" => Weekday::Sunday,
        _ => return None,
    })
}
impl Rule {
    fn read(text: &str) -> Option<Self> {
        let upper = text.trim().to_uppercase();
        let parts: HashMap<&str, &str> = upper.split(';').filter_map(|p| p.split_once('=')).collect();
        fn list<T: std::str::FromStr>(parts: &HashMap<&str, &str>, name: &str) -> Vec<T> {
            parts.get(name).map(|v| v.split(',').filter_map(|n| n.trim_start_matches('+').parse().ok()).collect()).unwrap_or_default()
        }
        let day = |d: &str| {
            let cut = d.len().checked_sub(2)?;
            let n = d.get(..cut)?.trim_start_matches('+');
            Some((if n.is_empty() { 0 } else { n.parse().ok()? }, weekday(d.get(cut..)?)?))
        };
        Some(Self {
            freq: match *parts.get("FREQ")? {
                "DAILY" => Freq::Daily,
                "WEEKLY" => Freq::Weekly,
                "MONTHLY" => Freq::Monthly,
                "YEARLY" => Freq::Yearly,
                _ => return None,
            },
            interval: parts.get("INTERVAL").and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, 1000),
            count: parts.get("COUNT").and_then(|n| n.parse().ok()),
            until: parts.get("UNTIL").map(|u| (*u).to_owned()),
            by_month: list(&parts, "BYMONTH"),
            by_week: list(&parts, "BYWEEKNO"),
            by_year_day: list(&parts, "BYYEARDAY"),
            by_month_day: list(&parts, "BYMONTHDAY"),
            by_day: parts.get("BYDAY").map(|v| v.split(',').filter_map(day).collect()).unwrap_or_default(),
            by_hour: list(&parts, "BYHOUR"),
            by_minute: list(&parts, "BYMINUTE"),
            by_position: list(&parts, "BYSETPOS"),
            week_start: parts.get("WKST").and_then(|d| weekday(d)).unwrap_or(Weekday::Monday),
        })
    }
    /// What the rule leaves open, its first date fills in.
    fn completed(mut self, start: Date) -> Self {
        let no_days = self.by_day.is_empty() && self.by_month_day.is_empty() && self.by_year_day.is_empty();
        match self.freq {
            Freq::Yearly if no_days && !self.by_week.is_empty() => self.by_day.push((0, start.weekday())),
            Freq::Yearly if no_days => {
                self.by_month_day.push(start.day().into());
                if self.by_month.is_empty() {
                    self.by_month.push(start.month());
                }
            }
            Freq::Monthly if no_days => self.by_month_day.push(start.day().into()),
            Freq::Weekly if self.by_day.is_empty() => self.by_day.push((0, start.weekday())),
            _ => {}
        }
        self
    }
    /// The first day of a period, and how many it has.
    fn period(&self, start: Date, n: i64) -> Option<(Date, i64)> {
        let steps = n.checked_mul(self.interval)?;
        match self.freq {
            Freq::Daily => Some((start.checked_add(Span::new().try_days(steps).ok()?).ok()?, 1)),
            Freq::Weekly => {
                let first = start.checked_sub(i64::from(start.weekday().since(self.week_start)).days()).ok()?;
                Some((first.checked_add(Span::new().try_weeks(steps).ok()?).ok()?, 7))
            }
            Freq::Monthly => {
                let first = start.first_of_month().checked_add(Span::new().try_months(steps).ok()?).ok()?;
                Some((first, first.days_in_month().into()))
            }
            Freq::Yearly => {
                let first = start.first_of_year().checked_add(Span::new().try_years(steps).ok()?).ok()?;
                Some((first, first.days_in_year().into()))
            }
        }
    }
    fn takes(&self, d: Date) -> bool {
        let fits = |all: &[i64], at: i64, len: i64| all.is_empty() || all.iter().any(|n| *n == at || *n == at - len - 1);
        let is_nth = |(n, day): &(i64, Weekday)| {
            if *day != d.weekday() {
                return false;
            }
            if *n == 0 || matches!(self.freq, Freq::Daily | Freq::Weekly) {
                return true;
            }
            // Counted in the month, or in the year when no month is named.
            let in_year = self.freq == Freq::Yearly && self.by_month.is_empty();
            let (at, len) = if in_year { (d.day_of_year().into(), d.days_in_year().into()) } else { (i64::from(d.day()), i64::from(d.days_in_month())) };
            *n == (at - 1) / 7 + 1 || *n == -((len - at) / 7 + 1)
        };
        (self.by_month.is_empty() || self.by_month.contains(&d.month()))
            && fits(&self.by_month_day, d.day().into(), d.days_in_month().into())
            && fits(&self.by_year_day, d.day_of_year().into(), d.days_in_year().into())
            && (self.by_week.is_empty() || self.by_week.contains(&d.iso_week_date().week().into()))
            && (self.by_day.is_empty() || self.by_day.iter().any(is_nth))
    }
    /// Every occurrence from the first on, in order, until `heard` answers false.
    fn walk(self, start: DateTime, mut heard: impl FnMut(DateTime) -> bool) {
        let rule = self.completed(start.date());
        let mut left = rule.count.unwrap_or(usize::MAX);
        // The first date counts, whether the rule names it or not.
        if left == 0 || !heard(start) {
            return;
        }
        left -= 1;
        let hours = if rule.by_hour.is_empty() { vec![start.hour()] } else { rule.by_hour.clone() };
        let minutes = if rule.by_minute.is_empty() { vec![start.minute()] } else { rule.by_minute.clone() };
        for n in 0..MOST_PERIODS as i64 {
            let Some((first, days)) = rule.period(start.date(), n) else { return };
            let mut all: Vec<DateTime> = vec![];
            for d in (0..days).filter_map(|i| first.checked_add(i.days()).ok()).filter(|d| rule.takes(*d)) {
                let clocks = hours.iter().flat_map(|h| minutes.iter().map(move |m| (*h, *m)));
                all.extend(clocks.filter_map(|(h, m)| Some(d.to_datetime(Time::new(h, m, start.second(), 0).ok()?))));
            }
            all.sort();
            if !rule.by_position.is_empty() {
                let len = all.len() as i64;
                let place = |p: &i64| if *p < 0 { len + p } else { p - 1 };
                let kept: HashSet<i64> = rule.by_position.iter().map(place).collect();
                all = all.into_iter().enumerate().filter(|(i, _)| kept.contains(&(*i as i64))).map(|(_, t)| t).collect();
            }
            for t in all.into_iter().filter(|t| *t > start) {
                if left == 0 || !heard(t) {
                    return;
                }
                left -= 1;
            }
        }
    }
}

// ---- Events

/// The name a calendar gives itself.
pub fn name(text: &str) -> Option<String> {
    let all = parse(text);
    let first = all.parts.iter().find(|p| p.name == "VCALENDAR")?;
    first.text("X-WR-CALNAME").or_else(|| first.text("NAME")).map(|n| n.trim().to_owned()).filter(|n| !n.is_empty())
}
/// The colour a calendar gives itself, or one that always goes with this id.
pub fn color(text: &str, id: &str) -> String {
    let all = parse(text);
    let first = all.parts.iter().find(|p| p.name == "VCALENDAR");
    let own = first.and_then(|f| f.text("X-APPLE-CALENDAR-COLOR").or_else(|| f.text("COLOR")));
    own.and_then(|c| super::dav::color(&c)).unwrap_or_else(|| any_color(id))
}
pub fn any_color(id: &str) -> String {
    const ALL: [&str; 7] = ["#1badf8", "#ff9500", "#63da38", "#cc73e1", "#ff2968", "#ffcc00", "#a2845e"];
    ALL[id.bytes().fold(7usize, |n, b| n.wrapping_mul(31).wrapping_add(b.into())) % ALL.len()].into()
}
pub fn is_calendar(text: &str) -> bool {
    text.trim_start_matches('\u{feff}').trim_start().get(..15).is_some_and(|s| s.eq_ignore_ascii_case("BEGIN:VCALENDAR"))
}

/// Everything that touches the time between two moments. `texts` are one calendar's, a file or an event each.
pub fn occurrences<'a>(texts: impl IntoIterator<Item = &'a str>, source: &Source, (from, to): (Timestamp, Timestamp), own: &Calendar) -> Vec<Occurrence> {
    let mut out = vec![];
    for text in texts {
        let all = parse(text.trim_start_matches('\u{feff}'));
        for calendar in all.parts.iter().filter(|p| p.name == "VCALENDAR") {
            let known = calendar.parts.iter().filter(|p| p.name == "VTIMEZONE");
            let named = known.filter_map(|z| {
                let id = z.get("TZID")?.value.trim().to_owned();
                // A name everybody knows is worth more than its explanation, which may be cut to one year.
                Some((id.clone(), Zone::get(&id).map(|z| z.tz().clone()).or_else(|| explained(z))?))
            });
            let zones = Zones { own, named: named.collect() };
            // A series and its changed occurrences share a name.
            let mut series: Vec<(String, Vec<&Part>)> = vec![];
            for e in calendar.parts.iter().filter(|p| p.name == "VEVENT") {
                let uid = e.get("UID").map(|p| p.value.trim().to_owned()).unwrap_or_default();
                match series.iter_mut().rev().find(|(id, _)| *id == uid && !uid.is_empty()) {
                    Some((_, all)) => all.push(e),
                    None => series.push((uid, vec![e])),
                }
            }
            for (uid, parts) in &series {
                expand(uid, parts, source, (from, to), &zones, &mut out);
            }
        }
    }
    out.sort_by_key(|o| o.event.start);
    out
}

fn expand(uid: &str, parts: &[&Part], source: &Source, (from, to): (Timestamp, Timestamp), zones: &Zones, out: &mut Vec<Occurrence>) {
    let when = |p: &Part, name: &str| p.get(name).and_then(|x| zones.read(&x.value, x));
    let mut changed: HashMap<Timestamp, &Part> = HashMap::new();
    for p in parts {
        if let Some(at) = when(p, "RECURRENCE-ID").and_then(|w| zones.at(&w)) {
            changed.insert(at, p);
        }
    }
    let mut add = |p: &Part, start: Timestamp, was: Timestamp| {
        let Some(first) = when(p, "DTSTART") else { return };
        let end = ends(p, &first, start, zones);
        // A moment that lasts nothing still belongs to its day.
        if start < to && (end > from || (end == start && start >= from)) {
            out.extend(occurrence(uid, p, source, (start, end), was, matches!(first, When::Day(_))));
        }
    };
    let mut seen = HashSet::new();
    for master in parts.iter().filter(|p| p.get("RECURRENCE-ID").is_none()) {
        let Some(first) = when(master, "DTSTART") else { continue };
        let (start, zone) = match &first {
            When::Day(d) => (d.to_datetime(Time::midnight()), None),
            When::Clock(t, zone) => (*t, zone.clone()),
        };
        let mut gone: HashSet<Timestamp> = HashSet::new();
        let mut gone_days: HashSet<Date> = HashSet::new();
        for p in master.all("EXDATE") {
            for w in p.value.split(',').filter_map(|v| zones.read(v, p)) {
                if let When::Day(d) = w {
                    gone_days.insert(d);
                }
                gone.extend(zones.at(&w));
            }
        }
        let mut visit = |t: DateTime| {
            let Some(at) = zones.instant(t, zone.as_ref()) else { return true };
            if at >= to {
                return false;
            }
            if !gone.contains(&at) && !gone_days.contains(&t.date()) && seen.insert(at) && !changed.contains_key(&at) {
                add(master, at, at);
            }
            true
        };
        match master.get("RRULE").and_then(|r| Rule::read(&r.value)) {
            Some(rule) => {
                let until = rule.until.as_ref().and_then(|u| zones.read(u, &Prop::default()));
                rule.walk(start, |t| {
                    let is_over = match &until {
                        Some(When::Day(d)) => t.date() > *d,
                        // An end in UTC names a moment; one without a zone, a clock like the event's own.
                        Some(When::Clock(u, Some(z))) => zones.instant(t, zone.as_ref()) > zones.instant(*u, Some(z)),
                        Some(When::Clock(u, None)) => t > *u,
                        None => false,
                    };
                    !is_over && visit(t)
                });
            }
            None => {
                visit(start);
            }
        }
        for p in master.all("RDATE") {
            for w in p.value.split(',').filter_map(|v| zones.read(v.split('/').next().unwrap_or(v), p)) {
                let at = zones.at(&w);
                if let Some(at) = at.filter(|at| !gone.contains(at) && seen.insert(*at) && !changed.contains_key(at)) {
                    add(master, at, at);
                }
            }
        }
    }
    for (was, p) in changed {
        if let Some(start) = when(p, "DTSTART").and_then(|w| zones.at(&w)) {
            add(p, start, was);
        }
    }
}

/// An occurrence lasts as long as the first one, in days for whole days and in time for the rest.
fn ends(p: &Part, first: &When, start: Timestamp, zones: &Zones) -> Timestamp {
    let end = p.get("DTEND").and_then(|x| zones.read(&x.value, x));
    let shift = |days: i64| {
        let day = zones.own.date(start).checked_add(Span::new().try_days(days).ok()?).ok()?;
        zones.own.start(day)
    };
    let ends = match (first, end) {
        (When::Day(a), Some(When::Day(b))) => shift(i64::from(a.until(b).map_or(1, |s| s.get_days())).max(1)),
        (When::Clock(..), Some(end)) => (|| {
            let long = zones.at(&end)?.as_second() - zones.at(first)?.as_second();
            Some(super::later(start, long.max(0)))
        })(),
        _ => None,
    };
    let lasts = || {
        let (days, seconds) = lasting(&p.get("DURATION")?.value)?;
        if matches!(first, When::Day(_)) { shift(days.max(1)) } else { Some(super::later(start, days * 86400 + seconds)) }
    };
    let usual = if matches!(first, When::Day(_)) { shift(1) } else { None };
    ends.or_else(lasts).or(usual).unwrap_or(start)
}
/// `P1DT2H30M`: days, and seconds beside them.
fn lasting(text: &str) -> Option<(i64, i64)> {
    let mut rest = text.trim().trim_start_matches('+').strip_prefix('P')?;
    let (mut days, mut seconds) = (0i64, 0i64);
    while !rest.is_empty() {
        rest = rest.trim_start_matches('T');
        let cut = rest.find(|c: char| !c.is_ascii_digit())?;
        let n: i64 = rest[..cut].parse::<i32>().ok()?.into();
        match rest.as_bytes()[cut] {
            b'W' => days += n * 7,
            b'D' => days += n,
            b'H' => seconds += n * 3600,
            b'M' => seconds += n * 60,
            b'S' => seconds += n,
            _ => return None,
        }
        rest = &rest[cut + 1..];
    }
    Some((days, seconds))
}

fn occurrence(uid: &str, p: &Part, source: &Source, (start, end): (Timestamp, Timestamp), was: Timestamp, is_all_day: bool) -> Option<Occurrence> {
    // What is cancelled does not happen.
    if p.get("STATUS").is_some_and(|s| s.value.trim().eq_ignore_ascii_case("CANCELLED")) {
        return None;
    }
    let is_me = |a: &str| source.me.iter().any(|m| m.eq_ignore_ascii_case(a));
    let organizer = p.get("ORGANIZER").and_then(|o| mail_address(o.value.trim()));
    let (mut attendees, mut mine) = (vec![], None);
    for a in p.all("ATTENDEE") {
        let address = mail_address(a.value.trim());
        let response = match a.param("PARTSTAT").map(str::to_uppercase).as_deref() {
            Some("ACCEPTED") => Response::Accepted,
            Some("TENTATIVE") => Response::Tentative,
            Some("DECLINED") => Response::Declined,
            _ => Response::Pending,
        };
        if let Some(address) = address.as_ref().filter(|a| is_me(a)) {
            mine = Some((address.clone(), response));
        }
        let is_organizer = address.is_some() && address == organizer;
        let name = a.param("CN").map(str::to_owned).filter(|n| !n.trim().is_empty()).or(address);
        attendees.extend(name.map(|name| Attendee { name, response, is_organizer }));
    }
    // The organizer covers an event booked with no guests, and so with no list of them.
    let account = mine.as_ref().map(|m| m.0.clone()).or(organizer.filter(|o| is_me(o)));
    let (location, notes) = (p.text("LOCATION"), p.text("DESCRIPTION"));
    let carried = ["URL", "X-GOOGLE-CONFERENCE", "X-MICROSOFT-SKYPETEAMSMEETINGURL", "CONFERENCE"].map(|n| p.text(n));
    let fields: Vec<Option<&str>> = carried.iter().chain([&location, &notes]).map(|f| f.as_deref()).collect();
    let title = p.text("SUMMARY").map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    let event = Event {
        id: format!("{}|{uid}|{}", source.id, was.as_second()),
        title: title.unwrap_or_else(|| tr!("(No Title)")),
        start,
        end,
        is_all_day,
        is_declined: mine.is_some_and(|m| m.1 == Response::Declined),
        calendar_id: source.id.clone(),
        calendar_name: source.name.clone(),
        color: source.color.clone(),
        link: Link::detect(&fields, account.as_deref()),
    };
    Some(Occurrence { event, details: Details::new(location.as_deref(), notes.as_deref(), attendees) })
}

// ---- Writing

/// One event of our own, in UTC, for a server or for the program that opens such files.
pub fn write(uid: &str, title: &str, (start, end): (Timestamp, Timestamp), now: Timestamp) -> String {
    let utc = |t: Timestamp| t.strftime("%Y%m%dT%H%M%SZ").to_string();
    let title = title.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', "").replace(';', "\\;").replace(',', "\\,");
    let lines = [
        "BEGIN:VCALENDAR".into(),
        "VERSION:2.0".into(),
        format!("PRODID:-//{0}//{0}//EN", crate::brand::NAME),
        "BEGIN:VEVENT".into(),
        format!("UID:{uid}"),
        format!("DTSTAMP:{}", utc(now)),
        format!("DTSTART:{}", utc(start)),
        format!("DTEND:{}", utc(end)),
        format!("SUMMARY:{title}"),
        "END:VEVENT".into(),
        "END:VCALENDAR".to_owned(),
    ];
    lines.iter().map(|l| folded(l)).collect()
}
/// No line longer than 75 bytes, and no letter cut in two.
fn folded(line: &str) -> String {
    let (mut out, mut len) = (String::new(), 0);
    for c in line.chars() {
        if len + c.len_utf8() > 74 {
            out += "\r\n ";
            len = 1;
        }
        out.push(c);
        len += c.len_utf8();
    }
    out + "\r\n"
}
