//! Questions about a date rather than sums with it: `week number`, `day of year`, `age 1990-05-03`.

use super::date::{Calendar, Step};
use super::format::squeeze;
use super::{moment, CalcResult, Env, Payload};
use jiff::Timestamp;

#[derive(Clone, Copy, PartialEq)]
enum Fact {
    Week,
    DayOfYear,
    Age,
    Weekday,
    WeekOfMonth,
    DayOfMonth,
}
/// Longest first, so that `what week number is it` is not read as `what week`.
#[rustfmt::skip]
const PHRASES: &[(&str, Fact)] = &[
    ("what day of the year is it", Fact::DayOfYear), ("what day of year is it", Fact::DayOfYear),
    ("what week number is it", Fact::Week), ("what week of the year is it", Fact::Week),
    ("what week is it", Fact::Week), ("current week number", Fact::Week), ("week of the year", Fact::Week),
    ("week of year", Fact::Week), ("week of the month", Fact::WeekOfMonth), ("week of month", Fact::WeekOfMonth),
    ("day of the month", Fact::DayOfMonth), ("day of month", Fact::DayOfMonth), ("day of the year", Fact::DayOfYear),
    ("day of the week", Fact::Weekday), ("week number", Fact::Week), ("day of year", Fact::DayOfYear),
    ("day number", Fact::DayOfYear), ("weekday", Fact::Weekday), ("born on", Fact::Age), ("born", Fact::Age),
    ("age of", Fact::Age), ("age", Fact::Age),
];
pub fn evaluate(raw: &str, env: &Env) -> Option<CalcResult> {
    // Every phrase is two words or more and starts with one of these letters.
    let first = raw.bytes().next()?.to_ascii_lowercase();
    if raw.len() > 64 || !b"wdabchms".contains(&first) || !raw.contains(' ') {
        return None;
    }
    let query = &squeeze(&raw.to_lowercase());
    let calendar = env.calendar;
    if let Some(count) = period_count(query, env) {
        return Some(count);
    }
    if query.starts_with("week ") {
        if let Some(week) = week_span(query, env) {
            return Some(week);
        }
    }
    let (rest, fact) = PHRASES.iter().find_map(|(phrase, fact)| {
        let rest = query.strip_prefix(phrase)?;
        (rest.is_empty() || rest.starts_with(' ')).then_some((rest.trim(), *fact))
    })?;
    let mut rest = rest;
    if fact != Fact::Age {
        for lead in ["of ", "for ", "on "] {
            rest = rest.strip_prefix(lead).unwrap_or(rest);
        }
    }
    let date = if rest.is_empty() {
        (fact != Fact::Age).then(|| calendar.start_of_day(env.now)).flatten()?
    } else {
        moment::day(rest, env)?
    };
    let day = calendar.text(date, "EEEE, d MMMM, yyyy");
    let card = |badge: String, value: i64| {
        Some(CalcResult::new(query, Payload::number(value as f64)).badges(day.clone(), badge))
    };
    match fact {
        Fact::Week => card(tr!("Week of the Year"), calendar.week(date)?.1),
        Fact::DayOfYear => card(tr!("Day of the Year"), calendar.date(date).day_of_year().into()),
        Fact::WeekOfMonth => card(tr!("Week of the Month"), calendar.week_of_month(date)?),
        Fact::DayOfMonth => card(tr!("Day of the Month"), calendar.date(date).day().into()),
        Fact::Weekday => {
            let name = calendar.text(date, "EEEE");
            let source = calendar.text(date, "d MMMM, yyyy");
            Some(CalcResult::new(query, Payload::text(&name)).badges(source, tr!("Day of the Week")))
        }
        // A year has to be written, because a bare `3 may` could be any birth year.
        Fact::Age => {
            let writes_year = rest.split(|c: char| !c.is_ascii_digit()).any(|run| run.len() >= 4);
            let years = calendar.years(date, env.now);
            let unit = if years == 1 { " year" } else { " years" };
            (writes_year && date <= env.now)
                .then(|| CalcResult::new(query, Payload::suffixed(years as f64, unit)).badges(day, tr!("Age")))
        }
    }
}
fn week_span(query: &str, env: &Env) -> Option<CalcResult> {
    let words: Vec<&str> = query.split(' ').collect();
    let calendar = env.calendar;
    let week: i64 = words[1].parse().ok().filter(|w| (1..=53).contains(w))?;
    let year = match words[2..] {
        [] => calendar.week(env.now)?.0,
        [year] => year.parse().ok()?,
        _ => return None,
    };
    let start = Some(year).filter(|y| (1..=9999).contains(y)).and_then(|y| calendar.week_start(y, week))?;
    if calendar.week(start)?.1 != week {
        return None;
    }
    let end = calendar.add(start, 6, Step::Day)?;
    let text = format!("{} – {}", calendar.text(start, "EEE, d MMM"), calendar.text(end, "EEE, d MMM, yyyy"));
    Some(CalcResult::new(query, Payload::text(&text)).badges(year.to_string(), tr!("Week of the Year")))
}

// Counts over a period: `days left in the year`, `workdays in february`.

fn period_count(query: &str, env: &Env) -> Option<CalcResult> {
    let words: Vec<&str> = query.split(' ').collect();
    let unit = match words[0] {
        "seconds" | "second" => "second",
        "minutes" | "minute" | "mins" => "minute",
        "hours" | "hour" | "hrs" => "hour",
        "days" | "day" => "day",
        "weeks" | "week" => "week",
        "workdays" | "workday" | "weekdays" | "businessdays" => "workday",
        _ => return None,
    };
    let calendar = env.calendar;
    let remaining = words.get(1).is_some_and(|w| matches!(*w, "left" | "remaining"));
    let rest = &words[1 + usize::from(remaining)..];
    if rest.len() < 2 || rest[0] != "in" {
        return None;
    }
    let (mut start, end, label) = period(&rest[1..].join(" "), env)?;
    // Calendar units count whole days, so what remains of today is never part of them.
    if remaining && start < env.now {
        if env.now >= end {
            return None;
        }
        start = match unit {
            "day" | "week" | "workday" => calendar.add(calendar.start_of_day(env.now)?, 1, Step::Day)?,
            _ => env.now,
        };
    }
    let seconds = moment::seconds(start, end);
    let value = match unit {
        _ if start > end => 0.0,
        "second" => seconds,
        "minute" => seconds / 60.0,
        "hour" => seconds / 3600.0,
        "day" => calendar.days(start, end) as f64,
        "week" => calendar.days(start, end) as f64 / 7.0,
        _ => moment::business_days(start, end, calendar)? as f64,
    };
    let suffix = format!(" {unit}{}", if value == 1.0 { "" } else { "s" });
    let badge = if remaining { tr!("Remaining") } else { tr!("Total") };
    Some(CalcResult::new(query, Payload::suffixed(value, &suffix)).badges(label, badge))
}
fn period(phrase: &str, env: &Env) -> Option<(Timestamp, Timestamp, String)> {
    let calendar: &Calendar = env.calendar;
    let (step, date) = match phrase {
        "the year" | "this year" | "year" => (Step::Year, env.now),
        "the month" | "this month" | "month" => (Step::Month, env.now),
        "today" | "the day" => (Step::Day, env.now),
        _ => {
            let year = phrase.parse().ok().filter(|_| phrase.len() == 4);
            match year.and_then(|y| calendar.day(y, 1, 1)) {
                Some(first) => (Step::Year, first),
                // The month's first day names it, so a bare `february` takes the nearest year.
                None => (Step::Month, moment::day(&format!("1 {phrase}"), env)?),
            }
        }
    };
    let (start, end) = calendar.period(step, date)?;
    let pattern = match step {
        Step::Year => "yyyy",
        Step::Month => "MMMM yyyy",
        _ => "EEEE, d MMMM",
    };
    Some((start, end, calendar.text(start, pattern)))
}
