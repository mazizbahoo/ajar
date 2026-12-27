//! The calculator's place in the app: the region it answers in, its rates, its history and its card.

use crate::dialog::{Dialog, Role, Tone};
use crate::menu::{Menu, MenuItem};
use crate::Core;
use ajar_core::calc::history::{Entry, History};
use ajar_core::calc::store::{Failure, RateStore, Status};
use ajar_core::calc::{evaluate, CalcResult, Calendar, DateStyle, Env, Feed, NumberFormat, Payload, Timestamp, Zone};
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::{NetError, Region};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

/// A public price list that needs no key. The original's own server is not ours to use.
pub const RATES_URL: &str = "https://api.coinbase.com/v2/exchange-rates?currency=USD";
const PAUSE: Duration = Duration::from_millis(200);

#[derive(PartialEq)]
struct Key_ {
    query: String,
    rates: (Option<f64>, Option<f64>),
    region: u64,
    english: bool,
}

pub struct Calculator {
    pub rates: RateStore,
    pub history: History,
    pub calendar: Calendar,
    pub(crate) region: Region,
    pub(crate) region_revision: u64,
    pub(crate) system: NumberFormat,
    /// The interface's names of months and days.
    words: DateStyle,
    memo: RefCell<Option<(Key_, Option<CalcResult>)>>,
    /// The query whose missing rates were asked for, and a number that moves when that changes.
    waiting: (Option<String>, u64),
}

impl Calculator {
    pub fn new(rates: &str, history: &str, region: Region, words: DateStyle) -> Self {
        let mut c = Self {
            rates: RateStore::from_json(rates),
            history: History::from_json(history),
            calendar: Calendar::default(),
            region: Region::default(),
            words,
            region_revision: 0,
            system: NumberFormat::ENGLISH,
            memo: RefCell::default(),
            waiting: (None, 0),
        };
        c.set_region(region);
        c
    }
    pub fn set_region(&mut self, r: Region) {
        self.system =
            NumberFormat::new(&r.decimal, r.grouping.as_deref(), r.primary, r.secondary).unwrap_or(NumberFormat::ENGLISH);
        self.calendar = Calendar {
            zone: Zone::get(&r.zone).unwrap_or_else(Zone::utc),
            style: Arc::new(DateStyle { clock: r.clock.clone(), am: r.am.clone(), pm: r.pm.clone(), ..self.words.clone() }),
            first_weekday: r.first_weekday,
            first_week_days: r.first_week_days,
        };
        self.region = r;
        self.region_revision += 1;
    }
}

pub fn instant(now: f64) -> Timestamp {
    Timestamp::from_microsecond((now * 1e6) as i64).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// A list's date headers, newest first.
pub fn date_bucket(calendar: &Calendar, at: f64, now: f64) -> String {
    let (at, now) = (instant(at), instant(now));
    let (day, today) = (calendar.date(at), calendar.date(now));
    if day == today {
        tr!("Today")
    } else if day.tomorrow().is_ok_and(|d| d == today) {
        tr!("Yesterday")
    } else if calendar.week(at) == calendar.week(now) {
        tr!("This Week")
    } else if (day.year(), day.month()) == (today.year(), today.month()) {
        tr!("This Month")
    } else {
        tr!("Earlier")
    }
}
/// A moment in the middle of a sentence: `today at 3:04 PM`, `Dec 24, 2026 at 3:04 PM`.
pub fn relative_moment(calendar: &Calendar, at: f64, now: f64) -> String {
    let (at, now) = (instant(at), instant(now));
    let (day, today) = (calendar.date(at), calendar.date(now));
    let clock = calendar.clock(at, false);
    if day == today {
        tr!("today at %@", clock)
    } else if day.tomorrow().is_ok_and(|d| d == today) {
        tr!("yesterday at %@", clock)
    } else {
        tr!("%@ at %@", calendar.text(at, &calendar.style.medium), clock)
    }
}

/// Splits text into plain and dimmed runs: the words that join values step back so the values read first.
fn syntax(text: &str) -> Value {
    const CONNECTORS: &[&str] = &[
        "to", "of", "off", "on", "as", "from", "ago", "at", "tip", "ratio", "average", "avg", "mean", "sum", "total",
        "round", "nearest", "and", "is", "what", "the", "next", "last", "+", "-", "×", "÷", "^", "→", "->", "mod",
    ];
    let mut runs: Vec<(String, bool)> = vec![];
    let mut add = |text: &str, dim: bool| match runs.last_mut() {
        Some(last) if last.1 == dim || text == " " => last.0.push_str(text),
        _ => runs.push((text.into(), dim)),
    };
    let words: Vec<&str> = text.split(' ').collect();
    for (i, word) in words.iter().enumerate() {
        if i > 0 {
            add(" ", false);
        }
        let lower = word.to_lowercase();
        // `in` is also an inch, so only its place tells: in `10 in in cm` the second one joins.
        let joins = lower == "in" && i > 0 && words.get(i + 1).is_some_and(|w| w.to_lowercase() != "in");
        if joins || CONNECTORS.contains(&lower.as_str()) {
            add(word, true);
        } else {
            word.chars().for_each(|c| add(c.encode_utf8(&mut [0; 4]), matches!(c, '(' | ')')));
        }
    }
    json!(runs)
}

impl Core {
    /// A moment on its own: `Today at 3:04 PM`, `Dec 24, 2026 at 3:04 PM`.
    pub fn stamp(&self, at: f64, seconds: bool) -> String {
        let (at, now) = (instant(at), instant(self.now()));
        let calendar = &self.calc.calendar;
        let clock = calendar.clock(at, seconds);
        let (day, today) = (calendar.date(at), calendar.date(now));
        if day == today {
            tr!("Today at %@", clock)
        } else if day.tomorrow().is_ok_and(|d| d == today) {
            tr!("Yesterday at %@", clock)
        } else {
            tr!("%@ at %@", calendar.text(at, &calendar.style.medium), clock)
        }
    }
    pub fn number_format(&self) -> NumberFormat {
        if self.defaults.str(Key::CalcNumberStyle) == "english" { NumberFormat::ENGLISH } else { self.calc.system }
    }
    /// The query's answer in English separators, remembered until something it depends on moves.
    pub fn answer(&self, query: &str) -> Option<CalcResult> {
        let (now, format) = (self.now(), self.number_format());
        let key = Key_ {
            query: query.into(),
            rates: self.calc.rates.dates(now),
            region: self.calc.region_revision,
            english: format == NumberFormat::ENGLISH,
        };
        if let Some((k, result)) = &*self.calc.memo.borrow() {
            if *k == key {
                return result.clone();
            }
        }
        let rates = self.calc.rates.rates(now);
        let env =
            Env { now: instant(now), calendar: &self.calc.calendar, rates: &rates, region: self.calc.region.currency.as_deref() };
        let result = evaluate(query, &env, &format);
        let keep = !result.as_ref().is_some_and(|r| r.uses_calendar);
        *self.calc.memo.borrow_mut() = keep.then(|| (key, result.clone()));
        result
    }

    /// The card both the launcher and the history lead with.
    pub fn calc_card(&self, answer: &CalcResult) -> Value {
        let (result, now) = (self.number_format().localize(answer.clone()), self.now());
        let feeds = &result.rate_feeds;
        let status = (!feeds.is_empty()).then(|| self.calc.rates.status(feeds, now));
        let moment = |at| relative_moment(&self.calc.calendar, at, now);
        let (note, dated) = match status {
            Some(Status::Updated(at)) => (Some(tr!("Updated %@", moment(at))), false),
            Some(Status::Saved(at)) => (Some(tr!("Using rates from %@", moment(at))), true),
            Some(Status::Unavailable) => (Some(String::new()), false),
            _ => (None, false),
        };
        let mut card = json!({ "kind": "calc" });
        match &result.payload {
            Payload::Value { display, .. } => {
                card["left"] = syntax(&result.expression);
                card["right"] = syntax(display);
                card["leftBadge"] = json!(result.source_badge);
                card["rightBadge"] = json!(result.target_badge);
            }
            Payload::Error(_) if status == Some(Status::Loading) => {
                card["loading"] = true.into();
                card["message"] = tr!("Fetching exchange rates…").into();
            }
            Payload::Error(message) => card["message"] = message.clone().into(),
        }
        if let Some(note) = note {
            card["rates"] = json!({ "note": note, "dated": dated, "refreshing": self.calc.rates.is_refreshing(feeds),
                                    "help": tr!("Refresh Exchange Rates") });
        }
        card
    }
    pub fn calc_menu(&self, answer: &CalcResult) -> Menu {
        let copy = |r: &CalcResult| r.clone();
        let (a, b, c) = (copy(answer), copy(answer), copy(answer));
        let mut items = vec![MenuItem::new(tr!("Copy Answer"), "doc.on.doc", move |c| c.copy_answer(&a)).caps(&["↵"])];
        if answer.can_chain {
            items.push(
                MenuItem::new(tr!("Put Answer in Search Bar"), "text.cursor", move |c| {
                    c.chain_answer(&b);
                })
                    .caps(&["Ctrl", "↵"]),
            );
        }
        items.push(
            MenuItem::new(tr!("Copy Calculation"), "doc.on.doc.fill", move |core| core.copy_calculation(&c))
                .caps(&["Ctrl", "Shift", "↵"]),
        );
        Menu::new(self.number_format().localized_expression(&answer.expression), items)
    }

    fn record(&mut self, answer: &CalcResult) -> Option<Entry> {
        let (id, now) = (self.new_id(), self.now());
        self.calc.history.record(answer, id, now)
    }
    pub fn copy_answer(&mut self, answer: &CalcResult) {
        if let Some(entry) = self.record(answer) {
            self.copy_entry(&entry);
        }
    }
    /// The answer becomes the query, so the next step chains onto it.
    pub fn chain_answer(&mut self, answer: &CalcResult) -> bool {
        if !answer.can_chain {
            return false;
        }
        let Some(entry) = self.record(answer) else { return false };
        let text = self.number_format().localized(&entry.copy_text);
        self.palette.rewrite_query(&text);
        true
    }
    pub fn copy_calculation(&mut self, answer: &CalcResult) {
        let Some(e) = self.record(answer) else { return };
        let f = self.number_format();
        self.copy(&format!("{} = {}", f.localized_expression(&e.expression), f.localized(&e.copy_text)));
    }
    pub fn copy_entry(&mut self, entry: &Entry) {
        self.copy(&self.number_format().localized(&entry.copy_text));
    }
    pub fn copy_expression(&mut self, entry: &Entry) {
        self.copy(&self.number_format().localized_expression(&entry.expression));
    }
    pub fn clear_calculations(&mut self) {
        let dialog = Dialog::confirm(tr!("Clear calculation history?"), tr!("Clear History"), Role::Destructive)
            .message(tr!("Every past calculation goes. This can't be undone."))
            .symbol(ajar_core::palette::PaletteMode::CalculatorHistory.symbol(), Tone::Danger);
        self.confirm(dialog, |c| c.calc.history.clear());
    }

    // ---- Exchange rates

    /// A card that waits for rates asks for them, after a pause that typing on cancels.
    pub(crate) fn sync_rates(&mut self, card: Option<&CalcResult>) {
        let wanted = card.filter(|r| {
            self.palette.is_visible()
                && !r.is_actionable()
                && !r.rate_feeds.is_empty()
                && self.calc.rates.status(&r.rate_feeds, self.now()) == Status::Loading
        });
        let query = wanted.map(|_| self.palette.query().to_owned());
        if self.calc.waiting.0 == query {
            return;
        }
        self.calc.waiting = (query, self.calc.waiting.1 + 1);
        let Some(feeds) = wanted.map(|r| r.rate_feeds.clone()) else { return };
        let token = self.calc.waiting.1;
        self.later(PAUSE, move |c| {
            if c.calc.waiting.1 == token {
                c.refresh_rates(&feeds, false);
            }
        });
    }
    pub fn refresh_rates(&mut self, feeds: &BTreeSet<Feed>, force: bool) {
        for feed in self.calc.rates.begin(feeds, self.now(), force) {
            self.background(
                |p| p.download(RATES_URL, Duration::from_secs(5)),
                move |c, reply| {
                    let reply = reply.as_deref().map_err(|e| match e {
                        NetError::Offline => Failure::Offline,
                        _ => Failure::Refused,
                    });
                    c.calc.rates.finish(feed, reply, c.now());
                },
            );
        }
    }
    pub fn region_is(&mut self, region: Region) {
        if self.calc.region != region {
            self.calc.set_region(region);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connectors_step_back_and_units_do_not() {
        let dim = |text: &str| {
            let runs = syntax(text);
            let runs = runs.as_array().unwrap().iter().filter(|r| r[1] == true);
            runs.map(|r| r[0].as_str().unwrap().trim().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(dim("10 in in cm"), ["in"]);
        assert_eq!(dim("5 min to s"), ["to"]);
        assert_eq!(dim("(2 + 3) × 4"), ["(", "+", ") ×"]);
        assert_eq!(dim("10 in"), Vec::<String>::new());
    }
    #[test]
    fn a_list_groups_by_day_then_week_then_month() {
        let calendar = Calendar::default();
        // Friday 25 December 2026, noon.
        let now = 1_798_200_000.0;
        let day = 86_400.0;
        let bucket = |days: f64| date_bucket(&calendar, now - days * day, now);
        assert_eq!([bucket(0.0), bucket(1.0), bucket(3.0), bucket(10.0), bucket(40.0)], ["Today", "Yesterday", "This Week", "This Month", "Earlier"]);
        assert_eq!(relative_moment(&calendar, now - day, now), "yesterday at 12:00 PM");
        assert_eq!(relative_moment(&calendar, now - 40.0 * day, now), "Nov 15, 2026 at 12:00 PM");
    }
}
