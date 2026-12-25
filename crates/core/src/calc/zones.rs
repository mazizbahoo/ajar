//! Clocks around the world: `time in tokyo`, `5pm london in sf`, `9am-5pm et in cet`.

use super::date::{self, day_note, Calendar, Step, Zone};
use super::format::blank_words;
use super::{moment, zone_data, CalcResult, Env, Payload};
use jiff::Timestamp;
use std::collections::HashSet;
use std::sync::LazyLock;

type Clock = (i64, i64);
type Shift = (i64, Step);

fn zone(words: &[impl AsRef<str>]) -> Option<Zone> {
    Zone::named(&words.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(" "))
}
pub fn evaluate(raw: &str, env: &Env) -> Option<CalcResult> {
    if raw.chars().count() > 128 || !raw.contains(char::is_whitespace) {
        return None;
    }
    let lower = raw.to_lowercase();
    let typed: Vec<&str> = blank_words(&lower).collect();
    let words = without_fillers(&typed);
    if words != typed {
        return evaluate(&words.join(" "), env);
    }
    if let Some(query) = when_query(&words).or_else(|| current_time_query(&words)) {
        return evaluate(&query, env);
    }
    if let Some(date) = current_date(&words, env) {
        return Some(date);
    }
    if raw.contains(',') {
        if let Some(list) = world_clock(&lower, env) {
            return Some(list);
        }
    }
    if hints_at_clock(&lower) {
        if let Some(found) = clock_range(&lower, env).or_else(|| dated_moment(&lower, env)) {
            return Some(found);
        }
    }
    let starts_with_clock = || parse_clock(words[0]).is_some() || parse_clock(&words[..2].concat()).is_some();
    if words.len() < 2
        || !(words.iter().any(|w| matches!(*w, "in" | "to" | "at" | "diff" | "difference")) || starts_with_clock())
        // The last word decides: `10 km to mi` carries a connector too.
        || !ends_in_zone_or_duration(words[words.len() - 1])
    {
        return None;
    }
    let query = lower.trim();
    if let Some(difference) = offset_between(&words, env) {
        return Some(difference);
    }
    // A trailing shift moves the answer, so `5pm ldn in sf + 2h` is still one query.
    let (zone_query, offset) = split_offset(query);
    let words: Vec<&str> = blank_words(zone_query).collect();
    if words.len() < 2 {
        return None;
    }
    let calendar = env.calendar;
    let mut ahead: Option<Shift> = None;
    let (leading, target) = if let Some(at) = words.iter().rposition(|w| matches!(*w, "in" | "to" | "at")) {
        let name = &words[at + 1..];
        if name.is_empty() {
            return None;
        }
        // `time in 4 hours` names a duration where a zone would go, so the home zone answers.
        let target = zone(name).or_else(|| {
            ahead = parse_duration(&name.join(" "), false);
            ahead.map(|_| calendar.zone.clone())
        })?;
        (words[..at].iter().map(|w| w.to_string()).collect::<Vec<_>>(), target)
    } else {
        let mut source: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        if matches!(source[1].as_str(), "am" | "pm") {
            let half = source.remove(1);
            source[0] += &half;
        }
        parse_clock(&source[0])?;
        zone(&source[1..])?;
        (source, calendar.zone.clone())
    };
    let (mut at, source) = source_moment(&leading, ahead.is_none(), env)?;
    for (count, step) in ahead.into_iter().chain(offset) {
        at = calendar.add(at, count, step)?;
    }
    let note = day_note(at, &source, &target, calendar);
    let time = clock(at, &target, calendar);
    let payload = Payload::Value { display: format!("{time}{note}"), copy: time };
    Some(CalcResult::new(clock(at, &source, calendar), payload).badges(source.label(), target.label()))
}
fn clock(at: Timestamp, zone: &Zone, calendar: &Calendar) -> String {
    calendar.within(zone).clock(at, false)
}
fn current_time_query(words: &[&str]) -> Option<String> {
    if let [lead @ ("time" | "timezone"), place @ ..] = words {
        let place = if *lead == "timezone" && place.first() == Some(&"in") { &place[1..] } else { place };
        if zone(place).is_some() {
            return Some(format!("time in {}", place.join(" ")));
        }
    }
    let destination = words.iter().position(|w| *w == "to");
    let place = match &words[..destination.unwrap_or(words.len())] {
        [place @ .., "time", "zone"] | [place @ .., "time" | "timezone"] => place,
        _ => return None,
    };
    zone(place)?;
    let Some(to) = destination else { return Some(format!("time in {}", place.join(" "))) };
    let target = &words[to + 1..];
    zone(target)?;
    Some(format!("time {} to {}", place.join(" "), target.join(" ")))
}
/// A written clock has a colon, or am or pm after a digit; anything else skips the dated forms.
fn hints_at_clock(text: &str) -> bool {
    let b = text.as_bytes();
    b.contains(&b':')
        || b.windows(3).any(|w| (w[0].is_ascii_digit() || w[0] == b' ') && matches!(w[1], b'a' | b'p') && w[2] == b'm')
}
/// Splits a trailing `+ 2h` or `- 30 min` off the phrase it moves.
fn split_offset(query: &str) -> (&str, Option<Shift>) {
    for (separator, sign) in [(" + ", 1), (" - ", -1)] {
        if let Some((head, tail)) = query.rsplit_once(separator) {
            if let Some((count, step)) = parse_duration(tail, true) {
                return (head, Some((count * sign, step)));
            }
        }
    }
    (query, None)
}
/// `2h`, `90 min`, `2 hours`: under a day only, since a zone answers with a clock.
fn parse_duration(text: &str, implies_hours: bool) -> Option<Shift> {
    let compact = text.replace(' ', "");
    let unit = compact.trim_start_matches(char::is_numeric);
    let count: i64 = compact[..compact.len() - unit.len()].parse().ok().filter(|c| *c < 100_000)?;
    let step = match unit {
        // A clock answer makes hours the only sensible unit for a bare `+ 5`.
        "" if implies_hours => Step::Hour,
        _ => duration_unit(unit)?,
    };
    Some((count, step))
}
fn duration_unit(name: &str) -> Option<Step> {
    Some(match name {
        "h" | "hr" | "hrs" | "hour" | "hours" => Step::Hour,
        "m" | "min" | "mins" | "minute" | "minutes" => Step::Minute,
        "s" | "sec" | "secs" | "second" | "seconds" => Step::Second,
        _ => return None,
    })
}
fn ends_in_zone_or_duration(tail: &str) -> bool {
    /// The last word of every name of several words, so `in new york` still gets through.
    static SUFFIXES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
        let tables = [zone_data::ALIASES, zone_data::CITIES, zone_data::COUNTRIES];
        tables.into_iter().flatten().filter_map(|(name, _)| Some(name.rsplit_once(' ')?.1)).collect()
    });
    let folded = date::fold(tail);
    date::zone_id(&folded).is_some()
        || duration_unit(&folded).is_some()
        || parse_duration(&folded, true).is_some()
        || SUFFIXES.contains(folded.as_str())
}
/// `diff paris` runs from this computer's zone; `diff london and tokyo` from the first place named.
fn offset_between(words: &[&str], env: &Env) -> Option<CalcResult> {
    let words = if words[0] == "time" { &words[1..] } else { words };
    let [lead, rest @ ..] = words else { return None };
    if !matches!(*lead, "diff" | "difference") || rest.is_empty() {
        return None;
    }
    let rest = if rest[0] == "between" { &rest[1..] } else { rest };
    let calendar = env.calendar;
    let (home, target) = zone_pair(rest).or_else(|| zone(rest).map(|z| (calendar.zone.clone(), z)))?;
    let minutes = (target.offset(env.now) - home.offset(env.now)) / 60;
    let sign = if minutes < 0 { '-' } else { '+' };
    let (whole, part) = (minutes.abs() / 60, minutes.abs() % 60);
    let text = if part == 0 { format!("{sign}{whole}h") } else { format!("{sign}{whole}h {part}m") };
    let display = format!("{} ({text})", clock(env.now, &target, calendar));
    Some(
        CalcResult::new(clock(env.now, &home, calendar), Payload::Value { display, copy: text })
            .badges(home.label(), target.label()),
    )
}
/// Two places, split at `and`, or else wherever both halves name a zone.
fn zone_pair(words: &[&str]) -> Option<(Zone, Zone)> {
    if let Some(at) = words.iter().position(|w| matches!(*w, "and" | "&")) {
        return Some((zone(&words[..at])?, zone(&words[at + 1..])?));
    }
    (1..words.len()).find_map(|at| Some((zone(&words[..at])?, zone(&words[at..])?)))
}
fn without_fillers<'a>(words: &[&'a str]) -> Vec<&'a str> {
    let mut words = words.to_vec();
    if words.len() <= 2 {
        return words;
    }
    let n = words.len();
    if words[..2] == ["local", "time"] {
        words.remove(0);
    } else if words[n - 2..] == ["local", "time"] {
        words.remove(n - 2);
    }
    if words[0] == "time" && words.len() > 2 {
        if words[1] == "now" {
            words.remove(1);
        } else if words.last() == Some(&"now") {
            words.pop();
        }
    }
    words
}
/// `time in tokyo when it's 5pm in london` asks what `5pm london in tokyo` answers.
fn when_query(words: &[&str]) -> Option<String> {
    let when = words.iter().position(|w| *w == "when")?;
    let filler = |w: &&str| matches!(*w, "what" | "whats" | "is" | "it" | "its" | "it's" | "it’s");
    let asked: Vec<&str> = words[..when].iter().copied().filter(|w| !filler(w)).collect();
    let asked = asked.strip_prefix(&["time"])?;
    let asked = if asked.first().is_some_and(|w| matches!(*w, "in" | "at")) { &asked[1..] } else { asked };
    let given: Vec<&str> =
        words[when + 1..].iter().copied().filter(|w| !filler(w) && !matches!(*w, "in" | "at")).collect();
    zone(asked).filter(|_| given.len() >= 2)?;
    Some(format!("{} in {}", given.join(" "), asked.join(" ")))
}
fn current_date(words: &[&str], env: &Env) -> Option<CalcResult> {
    let place = match words {
        ["date", "in" | "at", place @ ..] | ["date", place @ ..] | [place @ .., "date"] => place,
        _ => return None,
    };
    let zone = zone(place)?;
    let text = env.calendar.within(&zone).text(env.now, "EEEE, d MMMM");
    Some(CalcResult::new(words.join(" "), Payload::text(&text)).badges(tr!("Date"), zone.label()))
}
fn source_moment(words: &[String], allow_connector: bool, env: &Env) -> Option<(Timestamp, Zone)> {
    let mut words: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|w| !matches!(*w, "what" | "whats" | "the" | "is" | "it" | "current"))
        .collect();
    // `time in 4 hours in sf`: the leading half carries its own `in` and duration.
    let mut ahead = None;
    if let Some(at) = words.iter().rposition(|w| matches!(*w, "in" | "at")) {
        ahead = parse_duration(&words[at + 1..].join(" "), false);
        if ahead.is_some() {
            words.truncate(at);
        }
    }
    let (head, mut rest) = words.split_first()?;
    let mut head = head.to_string();
    if let Some(half) = rest.first().filter(|w| matches!(**w, "am" | "pm")) {
        if head.ends_with("am") || head.ends_with("pm") {
            return None;
        }
        head += half;
        rest = &rest[1..];
    }
    let is_now = matches!(head.as_str(), "time" | "now" | "clock");
    if !is_now {
        parse_clock(&head)?;
    }
    if allow_connector && rest.first().is_some_and(|w| matches!(*w, "in" | "at")) {
        rest = &rest[1..];
        if rest.is_empty() {
            return None;
        }
    }
    let zone = if rest.is_empty() { env.calendar.zone.clone() } else { zone(rest)? };
    let wall = env.calendar.within(&zone);
    let mut at = if is_now { env.now } else { wall.at_clock(env.now, parse_clock(&head)?)? };
    if let Some((count, step)) = ahead {
        at = wall.add(at, count, step)?;
    }
    Some((at, zone))
}
pub fn parse_clock(word: &str) -> Option<Clock> {
    let (text, half) = ["am", "pm"]
        .iter()
        .find_map(|h| word.strip_suffix(h).map(|t| (t, Some(*h))))
        .unwrap_or((word, None));
    let (hour, minute) = match text.split_once(':') {
        Some((h, m)) => (h, m),
        None => (text, "0"),
    };
    let hour: i64 = hour.parse().ok()?;
    let minute = minute.parse().ok().filter(|m| (0..60).contains(m))?;
    match half {
        // A bare number is a search (`time in 5`), so only a written clock counts.
        None => (text.contains(':') && (0..24).contains(&hour)).then_some((hour, minute)),
        Some(half) => {
            (1..=12).contains(&hour).then(|| (hour % 12 + if half == "pm" { 12 } else { 0 }, minute))
        }
    }
}

// Phrases that carry a day, a span or several places.

/// `oct 28 at 1pm et`, `tomorrow 3pm pst in tokyo`: a day and a clock in one zone.
fn dated_moment(query: &str, env: &Env) -> Option<CalcResult> {
    let calendar = env.calendar;
    let (zone_query, offset) = split_offset(query);
    let words: Vec<String> = blank_words(zone_query).map(str::to_owned).collect();
    let (head, target) = split_target(&words, &calendar.zone);
    let tokens = clock_tokens(head);
    if words.len() < 3 || tokens.len() < 3 || !tokens.iter().any(|t| parse_clock(t).is_some()) {
        return None;
    }
    extract_zone(&tokens, 2, |source, rest| {
        let mut at = moment::wall_moment(&day_and_clock(&rest)?, &env.with(&calendar.within(&source)))?;
        if let Some((count, step)) = offset {
            at = calendar.add(at, count, step)?;
        }
        let text = |zone: &Zone| tr!("%@ at %@", day_text(at, zone, env), clock(at, zone, calendar));
        Some(CalcResult::new(text(&source), Payload::text(&text(&target))).badges(source.label(), target.label()))
    })
}
/// `9am-5pm et in cet`: a span, with the day as spoken or today.
fn clock_range(query: &str, env: &Env) -> Option<CalcResult> {
    let calendar = env.calendar;
    let words: Vec<String> = blank_words(query).flat_map(split_hyphen).collect();
    if words.len() < 3 {
        return None;
    }
    let (head, target) = split_target(&words, &calendar.zone);
    let mut tokens = clock_tokens(head);
    let start = tokens.windows(3).position(|w| {
        parse_clock(&w[0]).is_some() && matches!(w[1].as_str(), "-" | "to" | "until") && parse_clock(&w[2]).is_some()
    })?;
    let ends: Vec<String> = tokens.drain(start..start + 3).collect();
    let span = |source: Zone, day: Vec<String>| {
        if source.id == target.id {
            return None;
        }
        let phrase = if day.is_empty() { "today".to_owned() } else { day.join(" ") };
        let wall = calendar.within(&source);
        let named = |clock: &str| moment::wall_moment(&format!("{phrase} at {clock}"), &env.with(&wall));
        let (begin, mut end) = (named(&ends[0])?, named(&ends[2])?);
        if end <= begin {
            // A day added across a daylight saving gap moves the clock to a time never written.
            let next = wall.add(end, 1, Step::Day)?;
            let time = wall.at(next).time();
            if parse_clock(&ends[2]) != Some((time.hour().into(), time.minute().into())) {
                return None;
            }
            end = next;
        }
        let text = |zone: &Zone| {
            let lead = if day.is_empty() { String::new() } else { day_text(begin, zone, env) + ", " };
            format!("{lead}{} – {}", clock(begin, zone, calendar), clock(end, zone, calendar))
        };
        let copy = text(&target);
        let note = if day.is_empty() { day_note(begin, &source, &target, calendar) } else { String::new() };
        let payload = Payload::Value { display: format!("{copy}{note}"), copy };
        Some(CalcResult::new(text(&source), payload).badges(source.label(), target.label()))
    };
    extract_zone(&tokens, 0, span).or_else(|| span(calendar.zone.clone(), tokens.clone()))
}
/// `1pm et in london, tokyo, sydney`: one card, the times in order and the places in the badge.
fn world_clock(query: &str, env: &Env) -> Option<CalcResult> {
    if query.chars().count() > 128 {
        return None;
    }
    let (at, connector) = [" in ", " to "].iter().filter_map(|c| Some((query.rfind(c)?, c))).max_by_key(|c| c.0)?;
    let places = query[at + connector.len()..].replace(" and ", ",");
    let places: Vec<&str> = places.split(',').filter(|p| !p.is_empty()).map(str::trim).collect();
    if !(2..=6).contains(&places.len()) {
        return None;
    }
    let mut first: Option<CalcResult> = None;
    let (mut shown, mut copied, mut labels) = (vec![], vec![], vec![]);
    for place in places.iter() {
        let answer = evaluate(&format!("{} in {place}", &query[..at]), env).filter(|_| !place.is_empty())?;
        let Payload::Value { display, copy } = &answer.payload else { return None };
        let label = answer.target_badge.clone().unwrap_or_default();
        shown.push(display.clone());
        copied.push(format!("{label} {copy}"));
        labels.push(label);
        first.get_or_insert(answer);
    }
    let payload = Payload::Value { display: shown.join(" · "), copy: copied.join(", ") };
    Some(CalcResult { target_badge: Some(labels.join(" · ")), payload, ..first? })
}
/// A trailing `in` or `to` names the destination; the home zone stands in otherwise.
fn split_target<'a>(words: &'a [String], home: &Zone) -> (&'a [String], Zone) {
    let at = words.iter().rposition(|w| matches!(w.as_str(), "in" | "to")).filter(|at| *at > 0);
    match at.and_then(|at| Some((&words[..at], zone(&words[at + 1..])?))) {
        Some(split) => split,
        None => (words, home.clone()),
    }
}
/// `1:30 pm` becomes `1:30pm`, and the words that only join a day to a clock go.
fn clock_tokens(words: &[String]) -> Vec<String> {
    let mut tokens: Vec<String> = vec![];
    for word in words.iter().filter(|w| !matches!(w.as_str(), "at" | "on")) {
        let half = matches!(word.as_str(), "am" | "pm");
        let joins = |last: &String| parse_clock(last).is_some() && parse_clock(&format!("{last}{word}")).is_some();
        match tokens.last_mut().filter(|last| half && joins(last)) {
            Some(last) => last.push_str(word),
            None => tokens.push(word.clone()),
        }
    }
    tokens
}
/// `9am-5pm` is three words, but `2026-10-28` stays one.
fn split_hyphen(word: &str) -> Vec<String> {
    let parts: Vec<&str> = word.split(['-', '–']).filter(|p| !p.is_empty()).collect();
    match parts[..] {
        [a, b] if parse_clock(a).is_some() && parse_clock(b).is_some() => vec![a.into(), "-".into(), b.into()],
        _ => vec![word.into()],
    }
}
fn extract_zone(
    tokens: &[String],
    minimum_rest: usize,
    accept: impl Fn(Zone, Vec<String>) -> Option<CalcResult>,
) -> Option<CalcResult> {
    let most = tokens.len().checked_sub(minimum_rest)?.min(3);
    (1..=most).rev().find_map(|n| {
        (0..=tokens.len() - n).rev().find_map(|start| {
            let zone = zone(&tokens[start..start + n])?;
            accept(zone, [&tokens[..start], &tokens[start + n..]].concat())
        })
    })
}
fn day_and_clock(words: &[String]) -> Option<String> {
    let (clock, day) = match words {
        [day @ .., last] if parse_clock(last).is_some() => (last, day),
        [first, day @ ..] if parse_clock(first).is_some() => (first, day),
        _ => return None,
    };
    (!day.is_empty()).then(|| format!("{} at {clock}", day.join(" ")))
}
fn day_text(at: Timestamp, zone: &Zone, env: &Env) -> String {
    let local = env.calendar.within(zone);
    let same_year = local.year(at) == local.year(env.now);
    local.text(at, if same_year { "EEEE, d MMMM" } else { "EEEE, d MMMM, yyyy" })
}
