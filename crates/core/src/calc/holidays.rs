//! Named days that fall on one date everywhere, fixed or worked out. A country's own stay out.

use super::date::{add_days, Calendar};
use icu_calendar::cal::{Hebrew, Hijri};
use icu_calendar::{types::Month, AsCalendar, Date};
use jiff::{civil, Timestamp};
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Clone, Copy)]
enum Holiday {
    Fixed(i8, i8),
    Easter(i64),
    OrthodoxEaster(i64),
    ChineseNewYear(i64),
    /// Months begin at a sighted crescent, so the computed day can be a day off locally.
    Islamic(u8, u8, i64),
    Hanukkah(i64),
}
use Holiday::*;
#[rustfmt::skip]
const NAMES: &[(&str, Holiday)] = &[
    ("christmas", Fixed(12, 25)), ("christmas day", Fixed(12, 25)), ("xmas", Fixed(12, 25)),
    ("christmas eve", Fixed(12, 24)), ("boxing day", Fixed(12, 26)), ("new year", Fixed(1, 1)),
    ("new years", Fixed(1, 1)), ("new years day", Fixed(1, 1)), ("new years eve", Fixed(12, 31)),
    ("nye", Fixed(12, 31)), ("halloween", Fixed(10, 31)), ("valentines", Fixed(2, 14)),
    ("valentines day", Fixed(2, 14)), ("saint valentines day", Fixed(2, 14)),
    ("orthodox christmas", Fixed(1, 7)), ("orthodox christmas day", Fixed(1, 7)),
    ("easter", Easter(0)), ("easter sunday", Easter(0)), ("good friday", Easter(-2)), ("holy friday", Easter(-2)),
    ("holy saturday", Easter(-1)), ("easter saturday", Easter(-1)), ("easter eve", Easter(-1)),
    ("easter monday", Easter(1)),
    ("orthodox easter", OrthodoxEaster(0)), ("orthodox easter sunday", OrthodoxEaster(0)),
    ("orthodox pascha", OrthodoxEaster(0)), ("orthodox good friday", OrthodoxEaster(-2)),
    ("chinese new year", ChineseNewYear(0)), ("lunar new year", ChineseNewYear(0)),
    ("spring festival", ChineseNewYear(0)), ("chinese new years eve", ChineseNewYear(-1)),
    ("lunar new years eve", ChineseNewYear(-1)),
    ("ramadan", Islamic(9, 1, 0)), ("ramadan start", Islamic(9, 1, 0)), ("start of ramadan", Islamic(9, 1, 0)),
    ("ramadan end", Islamic(10, 1, -1)), ("end of ramadan", Islamic(10, 1, -1)),
    ("eid al fitr", Islamic(10, 1, 0)), ("eid al-fitr", Islamic(10, 1, 0)), ("eid ul fitr", Islamic(10, 1, 0)),
    ("eid ul-fitr", Islamic(10, 1, 0)), ("eid-ul-fitr", Islamic(10, 1, 0)),
    ("eid al adha", Islamic(12, 10, 0)), ("eid al-adha", Islamic(12, 10, 0)), ("eid ul adha", Islamic(12, 10, 0)),
    ("eid ul-adha", Islamic(12, 10, 0)), ("eid-ul-adha", Islamic(12, 10, 0)), ("eid ul azha", Islamic(12, 10, 0)),
    ("eid ul-azha", Islamic(12, 10, 0)), ("eid-ul-azha", Islamic(12, 10, 0)),
    ("hanukkah", Hanukkah(0)), ("chanukah", Hanukkah(0)), ("hanukah", Hanukkah(0)),
    ("start of hanukkah", Hanukkah(0)), ("hanukkah start", Hanukkah(0)), ("end of hanukkah", Hanukkah(8)),
    ("hanukkah end", Hanukkah(8)),
];
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty())
}
static SIGNALS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    #[rustfmt::skip]
    const COMMON: &[&str] = &[
        "of", "day", "start", "end", "new", "year", "years", "eve", "good", "holy", "saint", "sunday", "friday",
        "saturday", "monday", "festival", "al", "ul",
    ];
    NAMES.iter().flat_map(|(name, _)| words(name)).filter(|w| !COMMON.contains(w)).collect()
});
/// Whether a word marks a holiday, so that the date grammar notices one without trying every name.
pub fn is_signal(word: &str) -> bool {
    SIGNALS.contains(word)
}
pub fn mentions_sighted_day(query: &str) -> bool {
    let query = query.to_lowercase();
    let sighted = words(&query).any(|w| matches!(w, "ramadan" | "eid" | "fitr" | "adha" | "azha"));
    sighted
}
fn named(phrase: &str) -> Option<Holiday> {
    NAMES.iter().find(|(name, _)| *name == phrase).map(|(_, h)| *h)
}
pub fn is_holiday(phrase: &str) -> bool {
    named(phrase).is_some()
}
/// The day in that Gregorian year; the first when it falls twice.
pub fn date(phrase: &str, year: i64, calendar: &Calendar) -> Option<Timestamp> {
    let holiday = named(phrase)?;
    let y = i16::try_from(year).ok().filter(|y| (1583..=9999).contains(y))?;
    let day = |month, day| civil::Date::new(y, month, day).ok();
    let (date, offset) = match holiday {
        Fixed(month, d) => (day(month, d)?, 0),
        Easter(offset) => {
            let (month, d) = gregorian_easter(y.into());
            (day(month, d)?, offset)
        }
        OrthodoxEaster(offset) => {
            let (month, d) = julian_easter(y.into());
            // The Julian calendar runs this many days behind the Gregorian one in that century.
            (day(month, d)?, year / 100 - year / 400 - 2 + offset)
        }
        ChineseNewYear(offset) => {
            let march = add_days(day(3, 1)?, 1)?;
            let cal = icu_calendar::cal::ChineseTraditional::new();
            (first(march, -400, |d| falls(d, cal, 1, 1))?, offset)
        }
        Islamic(month, d, offset) => {
            // An Islamic year is eleven days shorter, so scan for the first such day.
            let from = add_days(day(1, 1)?, -offset)?;
            (first(from, 366, |date| falls(date, Hijri::new_umm_al_qura(), month, d)).filter(|date| {
                add_days(*date, offset).is_some_and(|d| d.year() == y)
            })?, offset)
        }
        // The first candle is lit on the evening of 24 Kislev, the third month from Tishri.
        Hanukkah(offset) => (first(day(11, 1)?, 90, |d| falls(d, Hebrew::new(), 3, 24))?, offset),
    };
    calendar.start(add_days(date, offset)?)
}
fn first(from: civil::Date, days: i64, found: impl Fn(civil::Date) -> bool) -> Option<civil::Date> {
    (0..days.abs()).filter_map(|n| add_days(from, n * days.signum())).find(|d| found(*d))
}
fn falls(date: civil::Date, calendar: impl AsCalendar, month: u8, day: u8) -> bool {
    let Ok(iso) = Date::try_new_iso(date.year().into(), date.month() as u8, date.day() as u8) else { return false };
    let date = iso.to_calendar(calendar);
    date.day_of_month().0 == day && date.month().to_input() == Month::new(month)
}
/// The anonymous Gregorian algorithm (Meeus, Jones, Butcher).
fn gregorian_easter(year: i64) -> (i8, i8) {
    let a = year % 19;
    let (b, c) = (year / 100, year % 100);
    let (d, e) = (b / 4, b % 4);
    let g = (b - (b + 8) / 25 + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let (i, k) = (c / 4, c % 4);
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let f = h + l - 7 * m + 114;
    ((f / 31) as i8, (f % 31 + 1) as i8)
}
/// Meeus's Julian algorithm: Orthodox Easter, still written in the Julian calendar.
fn julian_easter(year: i64) -> (i8, i8) {
    let d = (19 * (year % 19) + 15) % 30;
    let e = (2 * (year % 4) + 4 * (year % 7) - d + 34) % 7;
    let f = d + e + 114;
    ((f / 31) as i8, (f % 31 + 1) as i8)
}
