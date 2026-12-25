//! Dates and clocks in words: `days until christmas`, `now + 90 min`, `next friday`, `5pm to 2am`.

use super::date::{add_days, days_apart, Calendar, Step};
use super::format::{self, squeeze};
use super::{holidays, units, CalcResult, Env, Payload};
use jiff::{civil, tz, Timestamp};

type Clock = (i64, i64);
#[derive(Clone, Copy, PartialEq)]
enum Bias {
    Future,
    Past,
    Nearest,
}
#[derive(Clone, Copy)]
struct Moment {
    at: Timestamp,
    /// Whether the phrase named a clock (`9am`, `now`), which the badges then show.
    clock: bool,
}
fn on(at: Timestamp) -> Moment {
    Moment { at, clock: false }
}
pub fn seconds(from: Timestamp, to: Timestamp) -> f64 {
    (to.as_nanosecond() - from.as_nanosecond()) as f64 / 1e9
}
fn split_once<'a>(text: &'a str, separator: &str) -> Option<(&'a str, &'a str)> {
    text.split_once(separator).filter(|(_, tail)| !tail.contains(separator))
}

/// What a query's words hint at, found in one pass, since every app search pays for this.
#[derive(Default)]
struct Signals {
    digit: bool,
    until: bool,
    since: bool,
    arithmetic: bool,
    from_ago: bool,
    in_word: bool,
    at: bool,
    next_or_last: bool,
    timestamp: bool,
    moment: bool,
    day_name: bool,
    span: bool,
    synonym: bool,
}
fn signals(query: &str) -> Signals {
    let mut s = Signals::default();
    let words: Vec<&str> = format::blank_words(query).collect();
    for (i, word) in words.iter().enumerate() {
        let (first, last) = (i == 0, i == words.len() - 1);
        let inner = !first && !last;
        match *word {
            "till" | "until" | "til" => s.until |= inner,
            "since" => s.since |= inner,
            "+" | "-" => s.arithmetic |= inner,
            "from" | "after" | "before" => s.from_ago |= inner,
            "to" | "through" | "between" => s.span |= !last,
            "ago" => s.from_ago |= !first,
            "in" => s.in_word |= inner,
            "at" => s.at |= inner,
            "new" => s.moment |= words.get(i + 1).is_some_and(|w| w.starts_with("year")),
            "next" | "last" | "this" => s.next_or_last |= first,
            "previous" => {
                s.synonym = true;
                s.next_or_last |= first;
            }
            "midday" => (s.synonym, s.moment) = (true, true),
            "unix" | "timestamp" => (s.timestamp, s.moment) = (true, true),
            "date" | "iso" | "iso8601" => s.timestamp |= last && i > 0 && words[i - 1] == "to",
            _ => {}
        }
        s.digit |= word.contains(|c: char| c.is_ascii_digit());
        s.moment |= word.contains([':', '/']) || word.matches('-').count() >= 2;
        if word.matches('.').count() >= 2 {
            (s.day_name, s.moment) = (true, true);
            s.synonym |= word.ends_with(".m.");
        }
        for name in word.split(|c: char| !c.is_ascii_lowercase()).filter(|n| !n.is_empty()) {
            if month(name).is_some() {
                (s.day_name, s.moment) = (true, true);
            }
            s.moment |= weekday(name).is_some()
                || matches!(name, "now" | "today" | "tomorrow" | "yesterday" | "noon" | "midnight" | "am" | "pm")
                || holidays::is_signal(name);
        }
    }
    s
}
pub fn evaluate(raw: &str, env: &Env) -> Option<CalcResult> {
    let echo = raw.trim();
    let mut lowered = from_now(&without_apostrophes(&echo.to_lowercase()));
    if lowered.is_empty() {
        return None;
    }
    let s = signals(&lowered);
    if s.synonym {
        let dotted = lowered.replace("a.m.", "am").replace("p.m.", "pm");
        let words: Vec<&str> = dotted
            .split(' ')
            .map(|w| match w {
                "previous" => "last",
                "midday" => "noon",
                w => w,
            })
            .collect();
        lowered = words.join(" ");
    }
    // A named moment needs a qualifier: a lone `tomorrow` is an app search.
    let bare = s.at
        || s.next_or_last
        || (s.digit && s.moment && holiday_year(&lowered).is_some())
        || (s.digit && s.day_name && names_a_day(&lowered))
        || looks_like_iso(&lowered)
        || boundary(&lowered).is_some();
    let query = &squeeze(&lowered);
    #[allow(clippy::type_complexity)]
    let attempts: [(bool, fn(&str, &str, &Env) -> Option<CalcResult>); 8] = [
        (s.timestamp || query.ends_with(" to date") && looks_like_iso(query), timestamp),
        (s.until, until),
        (s.since, |q, echo, env| interval(q, " since ", true, echo, env)),
        (s.arithmetic && s.moment, arithmetic),
        (s.span && s.moment, span),
        (s.from_ago, offset),
        (s.in_word, weekday_in),
        (bare, bare_moment),
    ];
    attempts.iter().filter(|(hinted, _)| *hinted).find_map(|(_, attempt)| attempt(query, echo, env))
}
/// The only lone words that answer: each names one moment, where `monday` or `july` comes round again.
pub fn named(word: &str, env: &Env) -> Option<CalcResult> {
    let lowered = word.to_lowercase();
    match lowered.as_str() {
        "now" | "today" | "tomorrow" | "yesterday" => bare_moment(&lowered, word, env),
        "time" => {
            let clock = env.calendar.clock(env.now, false);
            let zone = env.calendar.zone.label();
            Some(CalcResult::new(word, Payload::text(&clock)).badges(date_text(env.now, env), zone))
        }
        _ => None,
    }
}
/// `in 3 days` is `3 days from now`; an `in` before anything but a duration stays.
fn from_now(query: &str) -> String {
    match query.strip_prefix("in ").filter(|rest| durations(rest).is_some()) {
        Some(rest) => format!("{rest} from now"),
        None => query.to_owned(),
    }
}
fn without_apostrophes(phrase: &str) -> String {
    phrase.replace(['\'', '’'], "")
}
/// `end of month`, `start of next year`: at the end or the start, how far off, and of what.
fn boundary(query: &str) -> Option<(bool, i64, Step)> {
    let words: Vec<&str> = query.split(' ').filter(|w| !w.is_empty() && *w != "the").collect();
    let [edge, "of", rest @ ..] = &words[..] else { return None };
    let at_end = match *edge {
        "end" => true,
        "start" | "beginning" => false,
        _ => return None,
    };
    let (offset, rest) = match rest {
        ["next", rest @ ..] => (1, rest),
        ["last", rest @ ..] => (-1, rest),
        ["this", rest @ ..] => (0, rest),
        rest => (0, rest),
    };
    match rest {
        ["month"] => Some((at_end, offset, Step::Month)),
        ["year"] => Some((at_end, offset, Step::Year)),
        _ => None,
    }
}
/// A day number beside a month, which no app search looks like: `25. aug`, `aug 25`.
fn names_a_day(query: &str) -> bool {
    let atoms = atomize(query);
    match atoms.len() {
        1 => is_dotted_date(&atoms),
        2 | 3 => {
            atoms.iter().filter(|a| month(a).is_some()).count() == 1
                && atoms.iter().filter(|a| ordinal_day(a).is_some()).count() == atoms.len() - 1
        }
        _ => false,
    }
}
/// `25.8.27`: three dotted parts, which cannot be read as one number.
fn is_dotted_date(atoms: &[String]) -> bool {
    let Some(only) = atoms.first() else { return false };
    let parts: Vec<&str> = only.split('.').collect();
    parts.len() == 3 && matches!(parts[2].len(), 2 | 4) && parts.iter().all(|p| p.parse::<i64>().is_ok())
}
fn answer(echo: &str, source: String, result: Moment, env: &Env) -> CalcResult {
    let text = answer_text(result, env);
    CalcResult::new(echo, Payload::text(&text)).badges(source, env.calendar.text(result.at, "EEEE"))
}
/// `next monday`, `tomorrow at 9am`: a moment named without any sum.
fn bare_moment(query: &str, echo: &str, env: &Env) -> Option<CalcResult> {
    let moment = parse(query, env, Bias::Nearest)?;
    Some(answer(echo, date_text(env.now, env), moment, env))
}
/// `monday in 3 weeks`: that weekday, in the week the duration lands in.
fn weekday_in(query: &str, echo: &str, env: &Env) -> Option<CalcResult> {
    let (head, tail) = query.split_once(" in ")?;
    let weekday = weekday(head.trim())?;
    let durations = durations(tail)?;
    let [duration] = &durations[..] else { return None };
    if duration.sub_day || duration.business {
        return None;
    }
    let calendar = env.calendar;
    let landing = calendar.add(calendar.start_of_day(env.now)?, duration.count, duration.step)?;
    let (week, _) = calendar.period(Step::Week, landing)?;
    let day = calendar.add(week, (weekday - calendar.first_weekday).rem_euclid(7), Step::Day)?;
    Some(answer(echo, date_text(env.now, env), on(day), env))
}
/// `5 weekdays from now`, `3 days from today`, `2 weeks ago`: the duration leads.
fn offset(query: &str, echo: &str, env: &Env) -> Option<CalcResult> {
    let connectors = [(" from ", '+'), (" after ", '+'), (" before ", '-')];
    let found = connectors.iter().find_map(|(c, op)| query.split_once(c).map(|(d, anchor)| (d, anchor, *op)));
    let (duration, anchor, op) = match found {
        Some(found) => found,
        None => (query.strip_suffix(" ago")?, "", '-'),
    };
    let sub_day = durations(duration)?.iter().any(|d| d.sub_day);
    let anchor = match anchor {
        "" if sub_day => "now",
        "" => "today",
        anchor => anchor,
    };
    let from = parse(anchor, env, Bias::Future)?;
    let shifted = shift(from, duration, op, env)?;
    let clock = shifted.clock && (sub_day || anchor != "now");
    let source = moment_text(Moment { clock, ..from }, env);
    Some(answer(echo, source, Moment { clock, ..shifted }, env))
}
fn until(query: &str, echo: &str, env: &Env) -> Option<CalcResult> {
    let connector = [" until ", " till ", " til "].into_iter().find(|c| query.contains(c))?;
    interval(query, connector, false, echo, env)
}
fn interval(query: &str, connector: &str, past: bool, echo: &str, env: &Env) -> Option<CalcResult> {
    let (unit, phrase) = split_once(query, connector)?;
    let unit = duration_unit(unit)?;
    let bias = if past { Bias::Past } else { Bias::Future };
    let moment = parse(phrase, env, bias).or_else(|| day_and_month(phrase, env, bias))?;
    let (start, end) = if past { (moment.at, env.now) } else { (env.now, moment.at) };
    let value = measure(start, end, unit, env.calendar)?;
    let badge = |at| if unit.sub_day() { clock_text(at, env.calendar) } else { date_text(at, env) };
    Some(CalcResult::new(echo, unit.payload(value)).badges(badge(start), badge(end)))
}
/// `29.10` and `29/10` after `until`: no decimal follows that word, so a lone pair is a date.
fn day_and_month(phrase: &str, env: &Env, bias: Bias) -> Option<Moment> {
    let text = phrase.strip_suffix('.').unwrap_or(phrase);
    let (day, month) = split_once(text, if text.contains('/') { "/" } else { "." })?;
    let number = |t: &str| t.parse().ok().filter(|_| (1..=2).contains(&t.chars().count()));
    month_day(number(month)?, number(day)?, env, bias)
}

/// A moment plus or minus durations, or minus another moment.
fn arithmetic(query: &str, echo: &str, env: &Env) -> Option<CalcResult> {
    let mut expression = query;
    let mut target = None;
    for connector in [" to ", " in "] {
        if let Some((head, name)) = expression.rsplit_once(connector) {
            if let Some(unit) = units::by_name(name).filter(|u| u.category == units::Category::Time) {
                (target, expression) = (Some(unit), head);
                break;
            }
        }
    }
    let (left, rest) = split_term(expression);
    let (op, tail) = rest?;
    let (first, trailing) = split_term(tail);
    let shifts = durations(first).is_some() || first.parse::<f64>().is_ok();
    let mut base = parse(left, env, if shifts { Bias::Nearest } else { Bias::Future })?;
    if !shifts && base.clock {
        base = parse(left, env, Bias::Nearest)?;
    }
    if target.is_none() {
        if let Some(shifted) = apply_shifts(op, tail, base, env) {
            return Some(answer(echo, moment_text(base, env), shifted, env));
        }
    }
    // Two operands without letters (`5/2 - 1/2`) belong to the calculator.
    let lettered = |t: &str| t.contains(char::is_alphabetic);
    let is_date = target.is_some()
        || base.clock
        || lettered(left)
        || lettered(tail)
        || left.contains('-')
        || is_dotted_date(&atomize(left));
    if op != '-' || !is_date {
        return None;
    }
    let other = parse(first, env, if base.clock { Bias::Nearest } else { Bias::Future })?;
    let end = match trailing {
        Some((op, rest)) => apply_shifts(op, rest, base, env)?,
        None => base,
    };
    let payload = match target {
        Some(unit) => Payload::measurement(seconds(other.at, end.at) / unit.factor, unit),
        None => difference(other, end, env.calendar)?,
    };
    let badge = target.map_or_else(|| moment_text(other, env), |u| u.name.clone());
    Some(CalcResult::new(echo, payload).badges(moment_text(base, env), badge))
}

#[derive(Clone, Copy)]
enum SpanUnit {
    Duration(DurationUnit),
    Workdays,
}
/// The span between two moments: `march 5 to april 9`, `hours between 9am and 5pm`, `halfway between …`.
fn span(query: &str, echo: &str, env: &Env) -> Option<CalcResult> {
    let calendar = env.calendar;
    let middle = query.strip_prefix("halfway ").or_else(|| query.strip_prefix("midpoint "));
    let midpoint = middle.is_some();
    let phrase = middle.unwrap_or(query);
    let (whole, mut phrase) = match phrase.strip_prefix("whole ").filter(|_| !midpoint) {
        Some(rest) => (true, rest),
        None => (false, phrase),
    };
    let mut unit = None;
    if let Some((head, name)) = phrase.rsplit_once(" in ") {
        if let Some(named) = span_unit(name) {
            (unit, phrase) = (Some(named), head);
        }
    }
    let mut led = false;
    if let (None, Some((name, rest))) = (unit, phrase.split_once(' ')) {
        if let Some(named) = span_unit(name) {
            (unit, phrase, led) = (Some(named), rest, true);
        }
    }
    let (from, to, inclusive) = span_ends(phrase, led)?;
    let (mut start, mut end) = (parse(from, env, Bias::Nearest)?, parse(to, env, Bias::Nearest)?);
    let both = [from, to].concat();
    let is_date = unit.is_some()
        || start.clock
        || end.clock
        || both.contains(char::is_alphabetic)
        || both.contains('-')
        || is_dotted_date(&atomize(from));
    if !is_date {
        return None;
    }
    let dates = !start.clock && !end.clock;
    if is_bare_clock(from) && is_bare_clock(to) {
        // A bare clock is read today, so that `4pm to 3am` runs on into tomorrow.
        let today = |m: Moment| {
            let time = calendar.at(m.at).time();
            calendar.at_clock(env.now, (time.hour().into(), time.minute().into()))
        };
        (start.at, end.at) = (today(start)?, today(end)?);
        if end.at <= start.at {
            end.at = calendar.add(end.at, 1, Step::Day)?;
        }
    }
    let badges = (moment_text(start, env), moment_text(end, env));
    if midpoint {
        if unit.is_some() || inclusive {
            return None;
        }
        let at = if dates {
            // Between two days, the day nearest the middle.
            calendar.add(start.at, (calendar.days(start.at, end.at) as f64 / 2.0).round() as i64, Step::Day)?
        } else {
            let nanoseconds = start.at.as_nanosecond() + (end.at.as_nanosecond() - start.at.as_nanosecond()) / 2;
            Timestamp::from_nanosecond(nanoseconds).ok()?
        };
        return Some(answer(echo, tr!("Midpoint"), Moment { at, clock: !dates }, env));
    }
    if inclusive && dates {
        end.at = calendar.add(end.at, 1, Step::Day)?;
    }
    if whole && unit.is_none() {
        return None;
    }
    let payload = match unit {
        None => difference(start, end, calendar)?,
        Some(SpanUnit::Workdays) => {
            let count = business_days(start.at, end.at, calendar)?;
            Payload::suffixed(count as f64, if count.abs() == 1 { " workday" } else { " workdays" })
        }
        Some(SpanUnit::Duration(unit)) => {
            let value = measure(start.at, end.at, unit, calendar)?;
            unit.payload(if whole { value.trunc() } else { value })
        }
    };
    Some(CalcResult::new(echo, payload).badges(badges.0, badges.1))
}
fn span_unit(name: &str) -> Option<SpanUnit> {
    if is_business_day(&name.replace(' ', "")) {
        return Some(SpanUnit::Workdays);
    }
    if name.contains(' ') { None } else { duration_unit(name).map(SpanUnit::Duration) }
}
/// A leading unit needs `between` or `from`, so that `days march 5` is not read as a span.
fn span_ends(phrase: &str, led: bool) -> Option<(&str, &str, bool)> {
    let split = |text, separator, inclusive| split_once(text, separator).map(|(a, b)| (a, b, inclusive));
    if let Some(found) = phrase.strip_prefix("between ").and_then(|rest| split(rest, " and ", false)) {
        return Some(found);
    }
    if let Some(rest) = phrase.strip_prefix("from ") {
        if let Some(found) = split(rest, " to ", false).or_else(|| split(rest, " through ", true)) {
            return Some(found);
        }
    }
    if led { None } else { split(phrase, " through ", true).or_else(|| split(phrase, " to ", false)) }
}
fn is_bare_clock(phrase: &str) -> bool {
    match &atomize(phrase)[..] {
        [only] => matches!(only.as_str(), "noon" | "midnight") || (only.contains(':') && parse_clock(only).is_some()),
        [clock, half] => matches!(half.as_str(), "am" | "pm") && parse_clock(clock).is_some(),
        _ => false,
    }
}
/// A clock on either side measures time gone by; two dates count calendar days.
fn difference(start: Moment, end: Moment, calendar: &Calendar) -> Option<Payload> {
    if start.clock || end.clock {
        return Some(Payload::text(&format::timespan(seconds(start.at, end.at))));
    }
    let days = days_apart(calendar.date(start.at), calendar.date(end.at));
    Some(Payload::text(&format!("{days} {}", if days.abs() == 1 { "day" } else { "days" })))
}
fn measure(start: Timestamp, end: Timestamp, unit: DurationUnit, calendar: &Calendar) -> Option<f64> {
    if unit.sub_day() {
        return Some(seconds(start, end) / unit.seconds);
    }
    let days = days_apart(calendar.date(start), calendar.date(end)) as f64;
    Some(days / (unit.seconds / 86400.0))
}
/// None unless every term is a duration, so that a moment after a minus is still seen.
fn apply_shifts(op: char, tail: &str, base: Moment, env: &Env) -> Option<Moment> {
    let (mut moment, mut op, mut rest) = (base, op, tail);
    loop {
        let (term, next) = split_term(rest);
        moment = shift(moment, term, op, env)?;
        match next {
            Some(next) => (op, rest) = next,
            None => return Some(moment),
        }
    }
}
/// The text up to the next spaced `+` or `-`, then that sign with whatever follows.
fn split_term(text: &str) -> (&str, Option<(char, &str)>) {
    let next = [(" + ", '+'), (" - ", '-')].into_iter().filter_map(|(s, op)| Some((text.find(s)?, op))).min();
    match next {
        Some((at, op)) => (&text[..at], Some((op, &text[at + 3..]))),
        None => (text, None),
    }
}
/// One term against a moment: a duration in words, or a bare number in the moment's own unit.
fn shift(moment: Moment, term: &str, op: char, env: &Env) -> Option<Moment> {
    let term = term.trim();
    let unit = if moment.clock { "hours" } else { "days" };
    let phrase = if term.parse::<f64>().is_ok() { format!("{term} {unit}") } else { term.to_owned() };
    let mut result = moment;
    for duration in durations(&phrase)? {
        let count = if op == '-' { -duration.count } else { duration.count };
        let at = if duration.business {
            add_business_days(count, result.at, env.calendar)?
        } else {
            env.calendar.add(result.at, count, duration.step)?
        };
        if !(1..=9999).contains(&env.calendar.year(at)) {
            return None;
        }
        result = Moment { at, clock: result.clock || duration.sub_day };
    }
    Some(result)
}

// Timestamps.

fn looks_like_iso(text: &str) -> bool {
    text.len() >= 20 && matches!(text.as_bytes()[10], b't' | b'T')
}
/// `2026-07-24T00:18:00.5+02:00`, and nothing looser.
fn iso_date(text: &str) -> Option<Timestamp> {
    if !looks_like_iso(text) || !text.is_ascii() {
        return None;
    }
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit()).then(|| s.parse::<i32>().ok()).flatten();
    let shape: String = text[..19].chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    if shape.to_lowercase() != "0000-00-00t00:00:00" {
        return None;
    }
    let part = |from: usize, to: usize| digits(&text[from..to]);
    let rest = &text[19..];
    let (fraction, zone) = match rest.strip_prefix('.') {
        Some(tail) => {
            let end = tail.find(|c: char| !c.is_ascii_digit()).filter(|n| (1..=9).contains(n))?;
            (format!("{:0<9}", &tail[..end]).parse().ok()?, &tail[end..])
        }
        None => (0, rest),
    };
    let offset = if zone.eq_ignore_ascii_case("z") {
        0
    } else {
        let sign = if zone.starts_with('-') { -1 } else { 1 };
        let (hours, minutes) = zone.strip_prefix(['+', '-'])?.split_once(':').filter(|(h, m)| h.len() == 2 && m.len() == 2)?;
        let (hours, minutes) = (digits(hours).filter(|h| *h <= 23)?, digits(minutes).filter(|m| *m <= 59)?);
        sign * (hours * 3600 + minutes * 60)
    };
    let small = |v: i32| i8::try_from(v).ok();
    let date = civil::Date::new(part(0, 4).filter(|y| *y > 0)? as i16, small(part(5, 7)?)?, small(part(8, 10)?)?).ok()?;
    let second = part(17, 19).filter(|s| *s <= 59)?;
    let time = civil::Time::new(small(part(11, 13)?)?, small(part(14, 16)?)?, small(second)?, fraction).ok()?;
    tz::Offset::from_seconds(offset).ok()?.to_timestamp(date.to_datetime(time)).ok()
}
fn epoch_date(text: &str) -> Option<Timestamp> {
    let is_epoch = |w: &str| matches!(w, "unix" | "timestamp");
    let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
    let (number, unit) = match words[..] {
        [a, b] if is_epoch(a) => (b, None),
        [a, b] if is_epoch(b) => (a, None),
        [a, b, unit] if is_epoch(a) => (b, Some(unit)),
        [a, b, unit] if is_epoch(b) => (a, Some(unit)),
        _ => return None,
    };
    let scale = match unit {
        None | Some("s" | "seconds") => 1.0,
        Some("ms" | "milliseconds") => 1000.0,
        _ => return None,
    };
    let seconds = number.parse::<f64>().ok()? / scale;
    if !(-62_135_596_800.0..253_402_300_800.0).contains(&seconds) {
        return None;
    }
    Timestamp::from_nanosecond((seconds.floor() as i128) * 1_000_000_000 + (seconds.rem_euclid(1.0) * 1e9).round() as i128).ok()
}
fn timestamp(phrase: &str, echo: &str, env: &Env) -> Option<CalcResult> {
    let current = matches!(phrase, "current timestamp" | "current unix timestamp" | "new timestamp");
    let query = if current { "now to unix" } else { phrase };
    if let Some((source, target)) = query.rsplit_once(" to ") {
        let moment = || {
            let (term, rest) = split_term(source);
            let moment = parse(term, env, Bias::Nearest)?;
            rest.map_or(Some(moment), |(op, tail)| apply_shifts(op, tail, moment, env))
        };
        let milliseconds = match target {
            "iso" | "iso8601" => {
                let text = env.calendar.iso(moment()?.at);
                return Some(CalcResult::new(echo, Payload::text(&text)).badges(tr!("Date"), "ISO 8601"));
            }
            "unix" | "timestamp" | "unix timestamp" | "unix s" | "unix seconds" => Some(false),
            "unix ms" | "unix milliseconds" | "timestamp ms" | "timestamp milliseconds" => Some(true),
            _ => None,
        };
        if let Some(milliseconds) = milliseconds {
            let scale = if milliseconds { 1_000_000 } else { 1_000_000_000 };
            let copy = moment()?.at.as_nanosecond().div_euclid(scale).to_string();
            let badge = if milliseconds { tr!("Unix Milliseconds") } else { tr!("Unix Seconds") };
            let payload = Payload::Value { display: format::grouped(&copy), copy };
            return Some(CalcResult::new(echo, payload).badges(tr!("Date"), badge));
        }
    }
    let mut source = query.to_owned();
    if let Some(head) = query.strip_suffix(" to date") {
        source = match head.parse::<f64>() {
            // Past the year 5138 in seconds, so a stamp of thirteen digits is in milliseconds.
            Ok(stamp) if stamp.abs() >= 1e11 => format!("unix {head} ms"),
            Ok(_) => format!("unix {head}"),
            Err(_) => head.to_owned(),
        };
    }
    iso_date(&source).or_else(|| epoch_date(&source))?;
    bare_moment(&source, echo, env)
}

// Moments.

/// `easter 2027`: a holiday in the year written.
fn holiday_year(phrase: &str) -> Option<(&str, i64)> {
    let (name, year) = phrase.rsplit_once(' ')?;
    let year = year.parse().ok().filter(|y| (1000..=9999).contains(y))?;
    holidays::is_holiday(name).then_some((name, year))
}
/// The day that a phrase names, the nearest first.
pub fn day(phrase: &str, env: &Env) -> Option<Timestamp> {
    parse(phrase, env, Bias::Nearest).map(|m| m.at)
}
/// A day and a clock read in the calendar's own zone.
pub fn wall_moment(phrase: &str, env: &Env) -> Option<Timestamp> {
    parse(phrase, env, Bias::Nearest).filter(|m| m.clock).map(|m| m.at)
}
fn parse(phrase: &str, env: &Env, bias: Bias) -> Option<Moment> {
    let calendar = env.calendar;
    if let Some(at) = iso_date(phrase).or_else(|| epoch_date(phrase)) {
        return Some(Moment { at, clock: true });
    }
    if let Some((at_end, offset, step)) = boundary(phrase) {
        let anchor = calendar.add(calendar.start_of_day(env.now)?, offset, step)?;
        let (start, end) = calendar.period(step, anchor)?;
        return Some(on(if at_end { calendar.add(end, -1, Step::Day)? } else { start }));
    }
    let name = &without_apostrophes(phrase);
    if holidays::is_holiday(name) {
        let year = calendar.year(env.now);
        return in_year(|y| holidays::date(name, y, calendar), year, env, bias);
    }
    if let Some((holiday, year)) = holiday_year(name) {
        return holidays::date(holiday, year, calendar).map(on);
    }
    if let Some((day, clock)) = phrase.split_once(" at ") {
        return day_at_clock(day, clock, env, bias);
    }
    match &atomize(phrase)[..] {
        [a] => single(a, env, bias),
        [a, b] => pair(a, b, env, bias),
        // `august 26 2026` or `26 august 2026`.
        [a, b, c] => {
            let year = c.parse().ok()?;
            let (month, day) = month(a)
                .zip(ordinal_day(b))
                .or_else(|| month(b).zip(ordinal_day(a)))?;
            calendar.day(full_year(year), month, day).map(on)
        }
        _ => None,
    }
}
/// A day that comes round every year, in the year the bias asks for.
fn in_year(day: impl Fn(i64) -> Option<Timestamp>, year: i64, env: &Env, bias: Bias) -> Option<Moment> {
    let (this, today) = (day(year)?, env.calendar.start_of_day(env.now)?);
    let at = match bias {
        Bias::Future if this < today => day(year + 1)?,
        Bias::Past if this > today => day(year - 1)?,
        // A date a few days back is likelier meant than the same date a year away.
        _ => this,
    };
    Some(on(at))
}
fn day_at_clock(day_phrase: &str, clock: &str, env: &Env, bias: Bias) -> Option<Moment> {
    let calendar = env.calendar;
    let atoms = atomize(day_phrase);
    let recurring = weekday(day_phrase).is_some()
        || month(day_phrase).is_some()
        || holidays::is_holiday(&without_apostrophes(day_phrase))
        || (atoms.len() == 2 && names_a_day(day_phrase))
        || (atoms.len() == 1 && day_phrase.split('/').filter(|p| !p.is_empty()).count() == 2);
    let clock = meridiem_clock(clock)?;
    let biased = recurring && bias != Bias::Nearest;
    let mut anchor = parse(day_phrase, env, if biased { Bias::Future } else { bias })?.at;
    if biased {
        if let Some(at) = calendar.at_clock(anchor, clock) {
            let future = bias == Bias::Future;
            if if future { at <= env.now } else { at > env.now } {
                let now = calendar.add(env.now, if future { 1 } else { -1 }, Step::Day)?;
                anchor = parse(day_phrase, &Env { now, ..*env }, bias)?.at;
            }
        }
    }
    Some(Moment { at: calendar.at_clock(anchor, clock)?, clock: true })
}
fn single(atom: &str, env: &Env, bias: Bias) -> Option<Moment> {
    let calendar = env.calendar;
    let today = calendar.start_of_day(env.now)?;
    match atom {
        "now" => return Some(Moment { at: env.now, clock: true }),
        "today" => return Some(on(today)),
        "tomorrow" => return calendar.add(today, 1, Step::Day).map(on),
        "yesterday" => return calendar.add(today, -1, Step::Day).map(on),
        "noon" => return clock_moment((12, 0), env, bias),
        "midnight" => return clock_moment((0, 0), env, bias),
        _ => {}
    }
    if let Some(weekday) = weekday(atom) {
        return next_weekday(weekday, false, bias == Bias::Past, env);
    }
    if let Some(month) = month(atom) {
        return month_day(month, 1, env, bias);
    }
    date_atom(atom, env, bias)
}
fn pair(a: &str, b: &str, env: &Env, bias: Bias) -> Option<Moment> {
    if let Some((month, day)) = month(b).zip(ordinal_day(a)).or_else(|| month(a).zip(ordinal_day(b))) {
        return month_day(month, day, env, bias);
    }
    if matches!(b, "am" | "pm") {
        if let Some((hour, minute)) = parse_clock(a) {
            let hour = Some(hour).filter(|h| (1..=12).contains(h))? % 12 + if b == "pm" { 12 } else { 0 };
            return clock_moment((hour, minute), env, bias);
        }
    }
    match a {
        "this" => match weekday(b) {
            Some(weekday) => next_weekday(weekday, false, false, env),
            None => month_day(month(b)?, 1, env, Bias::Nearest),
        },
        "next" | "last" => {
            let next = a == "next";
            let step = match b {
                "week" => Some(Step::Week),
                "month" => Some(Step::Month),
                "year" => Some(Step::Year),
                _ => None,
            };
            if let Some(step) = step {
                let today = env.calendar.start_of_day(env.now)?;
                return env.calendar.add(today, if next { 1 } else { -1 }, step).map(on);
            }
            match weekday(b) {
                Some(weekday) => next_weekday(weekday, next, !next, env),
                None => month_day(month(b)?, 1, env, if next { Bias::Future } else { Bias::Past }),
            }
        }
        _ => None,
    }
}
/// A number that carries its own separators: `14:00`, `2027-04-09`, `9/4`, `9/4/2027`, `9.4.27`.
fn date_atom(atom: &str, env: &Env, bias: Bias) -> Option<Moment> {
    if atom.contains(':') {
        return clock_moment(parse_clock(atom)?, env, bias);
    }
    let separator = ['-', '/'].into_iter().find(|s| atom.contains(*s)).unwrap_or('.');
    let parts: Vec<&str> = atom.split(separator).filter(|p| !p.is_empty()).collect();
    let number = |i: usize| parts.get(i).and_then(|p| p.parse::<i64>().ok());
    let (first, second) = (number(0)?, number(1)?);
    if separator == '/' && parts.len() == 2 {
        return month_day(first, second, env, bias);
    }
    let third = number(2).filter(|_| parts.len() == 3)?;
    let (year, month, day) = match separator {
        '-' if first > 31 => (first, second, third),
        '-' => return None,
        '/' => (full_year(third), first, second),
        _ if matches!(parts[2].len(), 2 | 4) => (full_year(third), second, first),
        _ => return None,
    };
    env.calendar.day(year, month, day).map(on)
}
fn clock_moment(clock: Clock, env: &Env, bias: Bias) -> Option<Moment> {
    let calendar = env.calendar;
    let mut at = calendar.at_clock(env.now, clock)?;
    match bias {
        Bias::Future if at <= env.now => at = calendar.add(at, 1, Step::Day)?,
        Bias::Past if at > env.now => at = calendar.add(at, -1, Step::Day)?,
        _ => {}
    }
    Some(Moment { at, clock: true })
}
fn month_day(month: i64, day: i64, env: &Env, bias: Bias) -> Option<Moment> {
    in_year(|year| env.calendar.day(year, month, day), env.calendar.year(env.now), env, bias)
}
fn next_weekday(weekday: i64, after_today: bool, past: bool, env: &Env) -> Option<Moment> {
    let calendar = env.calendar;
    let today = calendar.start_of_day(env.now)?;
    let ahead = (weekday - calendar.weekday(today)).rem_euclid(7);
    let days = match ahead {
        ahead if past => ahead - 7,
        0 if after_today => 7,
        ahead => ahead,
    };
    calendar.add(today, days, Step::Day).map(on)
}

// Durations.

#[derive(Clone, Copy)]
struct DurationUnit {
    seconds: f64,
    name: &'static str,
}
impl DurationUnit {
    fn sub_day(self) -> bool {
        self.seconds < 86400.0
    }
    fn payload(self, value: f64) -> Payload {
        Payload::suffixed(value, &format!(" {}{}", self.name, if value.abs() == 1.0 { "" } else { "s" }))
    }
}
fn duration_unit(phrase: &str) -> Option<DurationUnit> {
    let (seconds, name) = match phrase.split(' ').rfind(|w| !w.is_empty())? {
        "s" | "sec" | "secs" | "second" | "seconds" => (1.0, "second"),
        "min" | "mins" | "minute" | "minutes" => (60.0, "minute"),
        "h" | "hr" | "hrs" | "hour" | "hours" => (3600.0, "hour"),
        "d" | "day" | "days" => (86400.0, "day"),
        "wk" | "week" | "weeks" => (604800.0, "week"),
        _ => return None,
    };
    Some(DurationUnit { seconds, name })
}
struct Duration {
    count: i64,
    step: Step,
    sub_day: bool,
    /// Weekends are skipped rather than counted.
    business: bool,
}
fn durations(phrase: &str) -> Option<Vec<Duration>> {
    let atoms = atomize(phrase);
    let (mut out, mut i) = (vec![], 0);
    while i + 1 < atoms.len() {
        let amount: f64 = atoms[i].parse().ok().filter(|a: &f64| a.is_finite())?;
        let mut name = atoms[i + 1].clone();
        i += 2;
        if let Some(joined) = atoms.get(i).map(|next| name.clone() + next).filter(|n| is_business_day(n)) {
            name = joined;
            i += 1;
        }
        let business = is_business_day(&name);
        let (count, step, sub_day) = match name.as_str() {
            _ if business => (amount, Step::Day, false),
            "mo" | "month" | "months" => (amount, Step::Month, false),
            "yr" | "year" | "years" => (amount, Step::Year, false),
            _ => {
                let unit = duration_unit(&name).filter(|u| u.sub_day() || amount.fract() == 0.0)?;
                if unit.sub_day() {
                    (amount * unit.seconds, Step::Second, true)
                } else {
                    (amount * (unit.seconds / 86400.0), Step::Day, false)
                }
            }
        };
        let whole = count.fract() == 0.0 && count.abs() < 9.2e18;
        out.push(Duration { count: whole.then_some(count as i64)?, step, sub_day, business });
    }
    (i == atoms.len() && !out.is_empty()).then_some(out)
}
fn is_business_day(name: &str) -> bool {
    matches!(
        name,
        "businessday" | "businessdays" | "workday" | "workdays" | "workingday" | "workingdays" | "weekday" | "weekdays"
    )
}
/// Whole weeks jump at once; only the weekend and the remainder walk day by day.
fn add_business_days(count: i64, at: Timestamp, calendar: &Calendar) -> Option<Timestamp> {
    if !(-10_000..=10_000).contains(&count) {
        return None;
    }
    let step = if count < 0 { -1 } else { 1 };
    let (mut left, mut cursor) = (count.abs(), at);
    while left > 0 && calendar.is_weekend(cursor) {
        cursor = calendar.add(cursor, step, Step::Day)?;
        left -= i64::from(!calendar.is_weekend(cursor));
    }
    cursor = calendar.add(cursor, left / 5 * 7 * step, Step::Day)?;
    left %= 5;
    while left > 0 {
        cursor = calendar.add(cursor, step, Step::Day)?;
        left -= i64::from(!calendar.is_weekend(cursor));
    }
    Some(cursor)
}
/// Weekdays from one day up to another, whole weeks at once so that a long span stays cheap.
pub fn business_days(from: Timestamp, to: Timestamp, calendar: &Calendar) -> Option<i64> {
    let (first, last) = (calendar.date(from.min(to)), calendar.date(from.max(to)));
    let length = Some(days_apart(first, last)).filter(|l| *l <= 10_000)?;
    let mut count = length / 7 * 5;
    for n in length / 7 * 7..length {
        let day = add_days(first, n)?.weekday();
        count += i64::from(!matches!(day, civil::Weekday::Saturday | civil::Weekday::Sunday));
    }
    Some(if from <= to { count } else { -count })
}

// Text.

fn moment_text(moment: Moment, env: &Env) -> String {
    with_clock(date_text(moment.at, env), moment, env)
}
/// The weekday moves to the badge, so an answer leads with the date itself.
fn answer_text(moment: Moment, env: &Env) -> String {
    let calendar = env.calendar;
    let same_year = calendar.year(moment.at) == calendar.year(env.now);
    with_clock(calendar.text(moment.at, if same_year { "d MMMM" } else { "d MMMM, yyyy" }), moment, env)
}
fn with_clock(day: String, moment: Moment, env: &Env) -> String {
    if moment.clock { tr!("%@ at %@", day, clock_text(moment.at, env.calendar)) } else { day }
}
fn date_text(at: Timestamp, env: &Env) -> String {
    let same_year = env.calendar.year(at) == env.calendar.year(env.now);
    env.calendar.text(at, if same_year { "EEEE, d MMMM" } else { "EEEE, d MMMM, yyyy" })
}
fn clock_text(at: Timestamp, calendar: &Calendar) -> String {
    calendar.clock(at, calendar.at(at).second() != 0)
}

// Words.

/// Runs of letters and runs of numbers; `:`, `/`, `-` and `.` stay inside a number.
fn atomize(text: &str) -> Vec<String> {
    let mut atoms: Vec<String> = vec![];
    let (mut open, mut in_number) = (false, false);
    for c in text.chars() {
        if c == ' ' {
            open = false;
            continue;
        }
        let letter = c.is_alphabetic();
        let numeric = !letter && (c.is_numeric() || matches!(c, ':' | '/' | '-' | '.'));
        if !open || (letter && in_number) || (numeric && !in_number) {
            atoms.push(String::new());
            (open, in_number) = (true, numeric);
        }
        atoms.last_mut().unwrap().push(c);
    }
    // `the 29th of october` reads as `29 october`: the suffix, the `the` and the `of` say nothing.
    let mut folded: Vec<String> = vec![];
    for (i, atom) in atoms.iter().enumerate() {
        let next = atoms.get(i + 1);
        let after_day = folded.last().is_some_and(|a| a.chars().all(char::is_numeric));
        let silent = match atom.as_str() {
            "st" | "nd" | "rd" | "th" => after_day,
            "of" => after_day && next.is_some_and(|n| month(n).is_some()),
            "the" => next.is_some_and(|n| n.starts_with(char::is_numeric)),
            _ => false,
        };
        if !silent {
            folded.push(atom.clone());
        }
    }
    folded
}
/// A day number, with the dot that German and Austrian dates write: `28. aug`.
fn ordinal_day(atom: &str) -> Option<i64> {
    atom.strip_suffix('.').unwrap_or(atom).parse().ok()
}
fn parse_clock(atom: &str) -> Option<Clock> {
    match atom.split_once(':') {
        Some((hour, minute)) => {
            Some((hour.parse().ok()?, minute.parse().ok().filter(|m| (0..60).contains(m))?))
        }
        None => Some((atom.parse().ok()?, 0)),
    }
}
fn meridiem_clock(text: &str) -> Option<Clock> {
    match text {
        "noon" => return Some((12, 0)),
        "midnight" => return Some((0, 0)),
        _ => {}
    }
    let half = ["am", "pm"].into_iter().find(|h| text.ends_with(h));
    let (hour, minute) = parse_clock(text[..text.len() - half.map_or(0, str::len)].trim())?;
    match half {
        None => (0..24).contains(&hour).then_some((hour, minute)),
        Some(half) => (1..=12).contains(&hour).then(|| (hour % 12 + if half == "pm" { 12 } else { 0 }, minute)),
    }
}
/// A year of two digits the way date pickers read it.
fn full_year(year: i64) -> i64 {
    match year {
        100.. => year,
        ..=68 => 2000 + year,
        _ => 1900 + year,
    }
}
fn month(name: &str) -> Option<i64> {
    #[rustfmt::skip]
    const NAMES: [&str; 12] = [
        "january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november",
        "december",
    ];
    if name == "sept" {
        return Some(9);
    }
    NAMES.iter().position(|n| *n == name || &n[..3] == name).map(|i| i as i64 + 1)
}
/// 1 is Sunday.
fn weekday(name: &str) -> Option<i64> {
    Some(match name {
        "sunday" | "sun" => 1,
        "monday" | "mon" => 2,
        "tuesday" | "tue" | "tues" => 3,
        "wednesday" | "wed" => 4,
        "thursday" | "thu" | "thurs" => 5,
        "friday" | "fri" => 6,
        "saturday" | "sat" => 7,
        _ => return None,
    })
}
