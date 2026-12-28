//! Calendar arithmetic and date text in one time zone and one language, both injected.

use super::zone_data;
use jiff::civil::{self, Weekday};
use jiff::tz::{TimeZone, TimeZoneDatabase};
use jiff::{Timestamp, Unit as Precision, ZonedDateTime};
use std::sync::{Arc, LazyLock};

/// Time zones come with the app, so every computer answers alike.
static ZONES: LazyLock<TimeZoneDatabase> = LazyLock::new(TimeZoneDatabase::bundled);

#[derive(Clone, PartialEq, Debug)]
pub struct Zone {
    pub id: String,
    tz: TimeZone,
}
/// The places of the zone table, without its aliases by country and offset.
pub fn known_zones() -> Vec<Zone> {
    let regions = ["Africa", "America", "Antarctica", "Arctic", "Asia", "Atlantic", "Australia", "Europe", "Indian", "Pacific"];
    let mut all: Vec<Zone> = ZONES
        .available()
        .filter(|n| n.as_str().split_once('/').is_some_and(|(r, _)| regions.contains(&r)))
        .filter_map(|n| Zone::get(n.as_str()))
        .collect();
    all.sort_by_cached_key(|z| (z.id.split('/').next().unwrap_or_default().to_owned(), z.label().to_lowercase()));
    all.dedup_by_key(|z| (z.id.split('/').next().unwrap_or_default().to_owned(), z.label()));
    all
}
impl Zone {
    pub fn get(id: &str) -> Option<Self> {
        let tz = match id.strip_prefix("GMT").filter(|r| r.len() == 5) {
            // `GMT+0530`, as `utc+5:30` is named.
            Some(offset) => {
                let digits: i32 = offset[1..].parse().ok()?;
                let seconds = (digits / 100 * 60 + digits % 100) * 60;
                TimeZone::fixed(jiff::tz::Offset::from_seconds(if offset.starts_with('-') { -seconds } else { seconds }).ok()?)
            }
            None if matches!(id, "UTC" | "GMT") => TimeZone::UTC,
            None => ZONES.get(id).ok()?,
        };
        Some(Self { id: id.to_owned(), tz })
    }
    pub fn utc() -> Self {
        Self { id: "UTC".into(), tz: TimeZone::UTC }
    }
    pub fn offset(&self, at: Timestamp) -> i32 {
        self.tz.to_offset(at).seconds()
    }
    pub fn tz(&self) -> &TimeZone {
        &self.tz
    }
    /// The city people know the zone by.
    pub fn label(&self) -> String {
        if matches!(self.id.as_str(), "GMT" | "UTC") {
            return "UTC".into();
        }
        if self.id.starts_with("GMT+") || self.id.starts_with("GMT-") {
            let seconds = self.offset(Timestamp::UNIX_EPOCH);
            let (hours, minutes) = (seconds.abs() / 3600, seconds.abs() / 60 % 60);
            let sign = if seconds < 0 { '-' } else { '+' };
            return if minutes == 0 { format!("UTC{sign}{hours}") } else { format!("UTC{sign}{hours}:{minutes:02}") };
        }
        self.id.rsplit('/').next().unwrap_or(&self.id).replace('_', " ")
    }
    /// A place as people write it. An everyday name outranks a city, and a city outranks a country.
    pub fn named(phrase: &str) -> Option<Self> {
        zone_id(&fold(phrase)).and_then(|id| Self::get(&id))
    }
}
/// `são paulo` and `zürich` are how the cities are spelled; the tables carry no accents.
pub fn fold(text: &str) -> String {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    text.nfd().filter(|c| !is_combining_mark(*c)).collect()
}
pub fn zone_id(phrase: &str) -> Option<String> {
    let find = |table: &[(&str, &str)]| {
        table.binary_search_by(|(name, _)| (*name).cmp(phrase)).ok().map(|i| table[i].1.to_owned())
    };
    find(zone_data::ALIASES)
        .or_else(|| find(zone_data::CITIES))
        .or_else(|| find(zone_data::COUNTRIES))
        .or_else(|| offset_id(phrase))
}
/// `utc+5`, `gmt-5`, `utc+5:30`, attached, since a spaced `+` moves the time.
fn offset_id(phrase: &str) -> Option<String> {
    let body = phrase.strip_prefix("utc").or_else(|| phrase.strip_prefix("gmt")).filter(|b| b.len() > 1)?;
    let sign = body.chars().next().filter(|c| matches!(c, '+' | '-'))?;
    let (hours, minutes) = match body[1..].split_once(':') {
        Some((h, m)) => (h, Some(m).filter(|m| m.len() == 2)?),
        None => (&body[1..], "00"),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<u8>().ok()).flatten();
    let hours = digits(hours).filter(|h| *h <= 14 && hours.len() <= 2)?;
    let minutes = digits(minutes).filter(|m| *m < 60)?;
    Some(format!("GMT{sign}{hours:02}{minutes:02}"))
}

/// How the computer writes dates and clocks.
#[derive(Clone, PartialEq, Debug)]
pub struct DateStyle {
    pub months: [String; 12],
    pub short_months: [String; 12],
    /// From Sunday.
    pub weekdays: [String; 7],
    pub short_weekdays: [String; 7],
    pub am: String,
    pub pm: String,
    /// A clock in Windows' own notation: `h:mm tt` or `HH:mm`.
    pub clock: String,
    /// A date with a short month, in Unicode's letters.
    pub medium: String,
    /// What stands between a date and a clock.
    pub join: String,
}
impl Default for DateStyle {
    fn default() -> Self {
        let months = [
            "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
            "November", "December",
        ];
        let weekdays = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        Self {
            months: months.map(str::to_owned),
            short_months: months.map(|m| m[..3].to_owned()),
            weekdays: weekdays.map(str::to_owned),
            short_weekdays: weekdays.map(|d| d[..3].to_owned()),
            am: "AM".into(),
            pm: "PM".into(),
            clock: "h:mm tt".into(),
            medium: "MMM d, yyyy".into(),
            join: " at ".into(),
        }
    }
}

impl DateStyle {
    pub fn joined(&self, date: &str, clock: &str) -> String {
        format!("{date}{}{clock}", self.join)
    }
    /// Windows knows a long date only, `dddd, MMMM d, yyyy`: this drops the weekday and shortens the month.
    pub fn medium_of(long: &str) -> String {
        let (mut out, mut rest) = (String::new(), long);
        while let Some(c) = rest.chars().next() {
            let run = match c {
                '\'' => rest[1..].find('\'').map_or(rest.len(), |i| i + 2),
                c => rest.len() - rest.trim_start_matches(c).len(),
            };
            match &rest[..run] {
                "ddd" | "dddd" => {}
                "MMMM" => out += "MMM",
                part => out += part,
            }
            rest = &rest[run..];
        }
        let is_edge = |c: char| c.is_whitespace() || c == ',' || c == '،';
        out.trim_start_matches(is_edge).trim_end_matches(is_edge).to_owned()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Calendar {
    pub zone: Zone,
    pub style: Arc<DateStyle>,
    /// 1 is Sunday.
    pub first_weekday: i64,
    /// The days of a year its first week needs: 1 in America, 4 in ISO 8601.
    pub first_week_days: i64,
}
impl Default for Calendar {
    fn default() -> Self {
        Self { zone: Zone::utc(), style: Arc::default(), first_weekday: 1, first_week_days: 1 }
    }
}
impl Calendar {
    pub fn within(&self, zone: &Zone) -> Self {
        Self { zone: zone.clone(), ..self.clone() }
    }
    pub fn at(&self, date: Timestamp) -> ZonedDateTime {
        date.to_zoned_datetime(self.zone.tz.clone())
    }
    pub fn date(&self, at: Timestamp) -> civil::Date {
        self.at(at).date()
    }
    pub fn start(&self, date: civil::Date) -> Option<Timestamp> {
        Some(date.to_zoned_datetime(self.zone.tz.clone()).ok()?.start_of_day().ok()?.timestamp())
    }
    pub fn start_of_day(&self, at: Timestamp) -> Option<Timestamp> {
        self.start(self.date(at))
    }
    /// The start of a day that exists.
    pub fn day(&self, year: i64, month: i64, day: i64) -> Option<Timestamp> {
        let (y, m, d) = (year.try_into().ok()?, month.try_into().ok()?, day.try_into().ok()?);
        self.start(civil::Date::new(y, m, d).ok()?)
    }
    pub fn add(&self, at: Timestamp, count: i64, step: Step) -> Option<Timestamp> {
        let span = jiff::Span::new();
        let span = match step {
            Step::Second => span.try_seconds(count),
            Step::Minute => span.try_minutes(count),
            Step::Hour => span.try_hours(count),
            Step::Day => span.try_days(count),
            Step::Week => span.try_weeks(count),
            Step::Month => span.try_months(count),
            Step::Year => span.try_years(count),
        };
        Some(self.at(at).checked_add(span.ok()?).ok()?.timestamp())
    }
    /// That clock on the same day, or nothing when the day skips it for daylight saving.
    pub fn at_clock(&self, at: Timestamp, (hour, minute): (i64, i64)) -> Option<Timestamp> {
        let time = civil::Time::new(hour.try_into().ok()?, minute.try_into().ok()?, 0, 0).ok()?;
        let wall = self.date(at).to_datetime(time);
        let zoned = wall.to_zoned_datetime(self.zone.tz.clone()).ok()?;
        (zoned.datetime() == wall).then(|| zoned.timestamp())
    }
    /// Whole calendar days from one moment to another.
    pub fn days(&self, from: Timestamp, to: Timestamp) -> i64 {
        let span = self.at(from).until((Precision::Day, &self.at(to)));
        span.map_or(0, |s| i64::from(s.get_days()))
    }
    pub fn years(&self, from: Timestamp, to: Timestamp) -> i64 {
        let span = self.at(from).until((Precision::Year, &self.at(to)));
        span.map_or(0, |s| i64::from(s.get_years()))
    }
    pub fn year(&self, at: Timestamp) -> i64 {
        self.date(at).year().into()
    }
    /// 1 is Sunday.
    pub fn weekday(&self, at: Timestamp) -> i64 {
        self.date(at).weekday().to_sunday_one_offset().into()
    }
    pub fn is_weekend(&self, at: Timestamp) -> bool {
        matches!(self.date(at).weekday(), Weekday::Saturday | Weekday::Sunday)
    }
    /// Where the year, month, week or day around a moment starts and ends.
    pub fn period(&self, step: Step, at: Timestamp) -> Option<(Timestamp, Timestamp)> {
        let date = self.date(at);
        let first = match step {
            Step::Year => date.first_of_year(),
            Step::Month => date.first_of_month(),
            Step::Week => add_days(date, -((self.weekday(at) - self.first_weekday).rem_euclid(7)))?,
            _ => date,
        };
        let start = self.start(first)?;
        Some((start, self.add(start, 1, step)?))
    }
    /// The first day of week one, which may stand in the year before.
    fn first_week(&self, year: i64) -> Option<civil::Date> {
        let first = civil::Date::new(year.try_into().ok()?, 1, 1).ok()?;
        self.first_week_from(first)
    }
    fn first_week_from(&self, first: civil::Date) -> Option<civil::Date> {
        let before = (i64::from(first.weekday().to_sunday_one_offset()) - self.first_weekday).rem_euclid(7);
        let days = if 7 - before < self.first_week_days { 7 - before } else { -before };
        add_days(first, days)
    }
    /// The week's own year, and its number there.
    pub fn week(&self, at: Timestamp) -> Option<(i64, i64)> {
        let date = self.date(at);
        let year = i64::from(date.year());
        let year = [year + 1, year].into_iter().find(|y| self.first_week(*y).is_some_and(|w| w <= date)).unwrap_or(year - 1);
        Some((year, days_apart(self.first_week(year)?, date) / 7 + 1))
    }
    pub fn week_start(&self, year: i64, week: i64) -> Option<Timestamp> {
        self.start(add_days(self.first_week(year)?, (week - 1) * 7)?)
    }
    pub fn week_of_month(&self, at: Timestamp) -> Option<i64> {
        let date = self.date(at);
        Some(days_apart(self.first_week_from(date.first_of_month())?, date).div_euclid(7) + 1)
    }

    /// `EEEE, d MMMM, yyyy` and the like.
    pub fn text(&self, at: Timestamp, pattern: &str) -> String {
        let (date, style) = (self.date(at), &self.style);
        let (month, weekday) = (date.month() as usize - 1, self.weekday(at) as usize - 1);
        fields(pattern, |field| {
            Some(match field {
                "EEEE" => style.weekdays[weekday].clone(),
                "EEE" => style.short_weekdays[weekday].clone(),
                "MMMM" => style.months[month].clone(),
                "MMM" => style.short_months[month].clone(),
                "d" => date.day().to_string(),
                "yyyy" => format!("{:04}", date.year()),
                _ => return None,
            })
        })
    }
    /// The clock as the computer writes it, with seconds only when there are some.
    pub fn clock(&self, at: Timestamp, seconds: bool) -> String {
        let (time, style) = (self.at(at).time(), &self.style);
        let half = if time.hour() < 12 { &style.am } else { &style.pm };
        let twelve = (time.hour() + 11) % 12 + 1;
        fields(&style.clock, |field| {
            Some(match field {
                "h" => twelve.to_string(),
                "hh" => format!("{twelve:02}"),
                "H" => time.hour().to_string(),
                "HH" => format!("{:02}", time.hour()),
                "mm" if seconds => format!("{:02}:{:02}", time.minute(), time.second()),
                "mm" => format!("{:02}", time.minute()),
                "tt" => half.clone(),
                "t" => half.chars().take(1).collect(),
                _ => return None,
            })
        })
    }
    pub fn iso(&self, at: Timestamp) -> String {
        let (z, offset) = (self.at(at), self.zone.offset(at));
        let (sign, offset) = (if offset < 0 { '-' } else { '+' }, offset.abs() / 60);
        format!("{}{sign}{:02}:{:02}", z.datetime().strftime("%Y-%m-%dT%H:%M:%S"), offset / 60, offset % 60)
    }
}
/// Replaces each run of one letter that names a field; the rest stays as written.
fn fields(pattern: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let (mut out, mut rest) = (String::new(), pattern);
    while let Some(c) = rest.chars().next() {
        let run = rest.len() - rest.trim_start_matches(c).len();
        match value(&rest[..run]) {
            Some(text) => out.push_str(&text),
            // Windows quotes literal text in its patterns.
            None => out.push_str(rest[..run].trim_matches('\'')),
        }
        rest = &rest[run..];
    }
    out
}
pub fn add_days(date: civil::Date, days: i64) -> Option<civil::Date> {
    date.checked_add(jiff::Span::new().try_days(days).ok()?).ok()
}
pub fn days_apart(from: civil::Date, to: civil::Date) -> i64 {
    from.until(to).map_or(0, |s| i64::from(s.get_days()))
}
/// ` (tomorrow)`, ` (2 days ago)`, or nothing when both places are on the same day.
pub fn day_note(at: Timestamp, from: &Zone, to: &Zone, calendar: &Calendar) -> String {
    match days_apart(calendar.within(from).date(at), calendar.within(to).date(at)) {
        0 => String::new(),
        1 => format!(" ({})", tr!("tomorrow")),
        -1 => format!(" ({})", tr!("yesterday")),
        n if n > 0 => format!(" ({})", tr!("in %@ days", n.to_string())),
        n => format!(" ({})", tr!("%@ days ago", (-n).to_string())),
    }
}
