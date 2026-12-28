//! Tinycast's calculator tests: the same queries, the same answers. `calc_cases.json` holds its case tables.

use ajar_core::calc::currency::{crypto_codes, Snapshot};
use ajar_core::calc::*;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

const NOW: &str = "2026-07-24T00:18:00Z";
const SEPTEMBER_NOON: &str = "2026-09-15T12:00:00Z";

/// NPR is absent on purpose: a known code must reach "no exchange rate", not no card.
fn rates() -> Rates {
    let snapshot = |rates: &[(&str, f64)]| Snapshot {
        base: "USD".into(),
        rates: rates.iter().map(|(code, rate)| (code.to_string(), *rate)).collect(),
        fetched_at: 1_785_000_000.0,
    };
    #[rustfmt::skip]
    let fiat = snapshot(&[
        ("USD", 1.0), ("EUR", 0.92), ("GBP", 0.79), ("JPY", 157.0), ("INR", 83.5), ("CAD", 1.36), ("KRW", 1330.0),
        ("IDR", 18053.0), ("CHF", 0.81), ("AED", 3.6725), ("SGD", 1.35), ("XOF", 603.48),
    ]);
    #[rustfmt::skip]
    let crypto = snapshot(&[
        ("XRP", 2.0), ("BTC", 1.0 / 60_000.0), ("ETH", 1.0 / 2_000.0), ("SOL", 1.0 / 100.0), ("DOGE", 10.0),
    ]);
    Rates { fiat: Some(fiat), crypto: Some(crypto) }
}
fn calendar(zone: &str, locale: &str) -> Calendar {
    let style = |clock: &str, am: &str, pm: &str| DateStyle { clock: clock.into(), am: am.into(), pm: pm.into(), ..DateStyle::default() };
    let style = match locale {
        "en_US" => DateStyle::default(),
        "en_US@hours=h23" | "en_GB" => style("HH:mm", "AM", "PM"),
        "en_GB@hours=h12" => style("h:mm tt", "am", "pm"),
        other => panic!("no style for {other}"),
    };
    Calendar { zone: Zone::get(zone).unwrap(), style: Arc::new(style), ..Calendar::default() }
}
fn separators(name: &str) -> NumberFormat {
    let (decimal, grouping, secondary) = match name {
        "english" => return NumberFormat::ENGLISH,
        "italian" => (",", Some("."), None),
        "french" => (",", Some("\u{202F}"), None),
        "swiss" => (".", Some("\u{2019}"), None),
        "ungrouped" => (",", None, None),
        "indian" => (".", Some(","), Some(2)),
        "indianComma" => (",", Some("."), Some(2)),
        other => panic!("no format for {other}"),
    };
    NumberFormat::new(decimal, grouping, 3, secondary).unwrap()
}
#[derive(Clone)]
struct Ask {
    now: String,
    calendar: Calendar,
    rates: Rates,
    region: Option<String>,
    format: NumberFormat,
}
impl Default for Ask {
    fn default() -> Self {
        let calendar = calendar("UTC", "en_US");
        Self { now: NOW.into(), calendar, rates: Rates::default(), region: None, format: NumberFormat::ENGLISH }
    }
}
impl Ask {
    fn priced() -> Self {
        Self { rates: rates(), ..Self::default() }
    }
    fn at(now: &str, zone: &str) -> Self {
        Self { now: now.into(), calendar: calendar(zone, "en_US"), ..Self::default() }
    }
    fn ask(&self, query: &str) -> Option<CalcResult> {
        let now = self.now.parse().unwrap();
        let env = Env { now, calendar: &self.calendar, rates: &self.rates, region: self.region.as_deref() };
        evaluate(query, &env, &self.format)
    }
}
fn display(result: &CalcResult) -> &str {
    match &result.payload {
        Payload::Value { display, .. } => display,
        Payload::Error(message) => message,
    }
}

#[derive(Deserialize)]
struct Case {
    query: String,
    kind: String,
    expected: Option<String>,
    source: Option<String>,
    target: Option<String>,
    region: Option<String>,
    #[serde(default)]
    offline: bool,
    now: Option<String>,
    zone: Option<String>,
    locale: Option<String>,
    separators: Option<String>,
}
impl Case {
    fn failure(&self) -> Option<String> {
        let ask = Ask {
            now: self.now.clone().unwrap_or(NOW.into()),
            calendar: calendar(self.zone.as_deref().unwrap_or("UTC"), self.locale.as_deref().unwrap_or("en_US")),
            rates: if self.offline { Rates::default() } else { rates() },
            region: self.region.clone(),
            format: self.separators.as_deref().map_or(NumberFormat::ENGLISH, separators),
        };
        let result = ask.ask(&self.query).map(|r| ask.format.localize(r));
        let expected = self.expected.clone().unwrap_or_default();
        let matches = match (&result, self.kind.as_str()) {
            (None, kind) => kind == "noResult",
            (Some(_), "noResult") => false,
            (Some(r), "expression") => r.expression == expected,
            (Some(r), "badges") => r.source_badge == self.source && r.target_badge == self.target,
            (Some(CalcResult { payload: Payload::Error(message), .. }), "error") => *message == expected,
            (Some(CalcResult { payload: Payload::Value { display, .. }, .. }), "display") => *display == expected,
            (Some(CalcResult { payload: Payload::Value { copy, .. }, .. }), "copy") => *copy == expected,
            _ => false,
        };
        let wanted = self.expected.clone().or(self.source.clone().zip(self.target.clone()).map(|(a, b)| format!("{a} | {b}")));
        let got = result.map(|r| {
            let badges = [r.source_badge.clone(), r.target_badge.clone()].map(Option::unwrap_or_default).join(" | ");
            format!("{:?} · {} · {badges}", r.payload, r.expression)
        });
        (!matches).then(|| {
            format!("`{}` {} {}\n      got {}", self.query, self.kind, wanted.unwrap_or_default(), got.unwrap_or("nothing".into()))
        })
    }
}
#[test]
fn every_case_answers_as_the_original_does() {
    let tests: BTreeMap<String, Vec<Case>> = serde_json::from_str(include_str!("calc_cases.json")).unwrap();
    let (mut count, mut failures) = (0, vec![]);
    for (name, cases) in &tests {
        count += cases.len();
        // A crash in one case must not hide the others.
        failures.extend(cases.iter().filter_map(|c| {
            let failure = std::panic::catch_unwind(|| c.failure()).unwrap_or_else(|_| Some(format!("`{}` crashed", c.query)));
            failure.map(|f| format!("{name}: {f}"))
        }));
    }
    assert_eq!(count, 1946);
    assert!(failures.is_empty(), "{} of {count} cases differ:\n{}", failures.len(), failures.join("\n"));
}

// Arithmetic.

#[test]
fn a_hundred_term_sum_still_answers() {
    assert_eq!(display(&Ask::priced().ask(&("1+".repeat(100) + "1")).unwrap()), "101");
}
#[test]
fn too_deep_an_expression_has_no_result() {
    assert_eq!(Ask::priced().ask(&("1+".repeat(128) + "1")), None);
}
#[test]
fn what_chains_into_the_next_query() {
    #[rustfmt::skip]
    let chains = [
        "2^10", "1/3", "100 usd to eur", "10 km to mi", "1m", "255 to hex", "145 mins to timespan", "20% off 500",
        "2^10 +",
    ];
    #[rustfmt::skip]
    let does_not = [
        "now + 90 min", "now + 90 min +", "today", "time", "time in Tokyo", "3pm London in Tokyo", "5 > 3",
        "ratio of 1920 to 1080",
    ];
    for query in chains {
        assert!(Ask::priced().ask(query).unwrap().can_chain, "{query}");
    }
    for query in does_not {
        assert!(!Ask::priced().ask(query).unwrap().can_chain, "{query}");
    }
    let italian = Ask { format: separators("italian"), ..Ask::priced() };
    assert!(!italian.format.localize(italian.ask("now + 90 min").unwrap()).can_chain);
}

// Dates.

#[test]
fn a_malformed_moment_has_no_result() {
    #[rustfmt::skip]
    let queries = [
        "tomorrow at 7:99", "tomorrow at 7::30", "today + 1.5 months", "today + 1h 30",
        "today + -9223372036854775808 weekdays", "today + 9223372036854775807 weeks",
    ];
    for query in queries {
        assert_eq!(Ask::default().ask(query), None, "{query}");
    }
}

// Number formats.

#[test]
fn formats_take_only_what_a_query_can_express() {
    let format = |d, g, primary, secondary| NumberFormat::new(d, g, primary, secondary);
    assert_eq!(format(".", Some(","), 3, None), Some(NumberFormat::ENGLISH));
    assert_eq!(format("\u{066B}", Some("\u{066C}"), 3, None), None);
    for clash in [",", " "] {
        assert_eq!(format(",", Some(clash), 3, None).unwrap().grouping, None);
    }
    assert_eq!(separators("italian").argument_separator(), ';');
    assert_eq!(separators("swiss").argument_separator(), ',');
    for (d, g, primary, secondary) in [(".", Some(","), 3, 3), (",", None, 3, 2), (",", Some("."), 3, 2), (".", Some("'"), 3, 2)] {
        assert_eq!(format(d, g, primary, Some(secondary)).unwrap().secondary, None);
    }
    for (d, g, width) in [(".", ",", 2), (",", "\u{A0}", 3)] {
        assert_eq!(format(d, Some(g), 2, None).unwrap().primary, width);
    }
}
#[test]
fn text_with_no_decimal_in_it_answers_as_in_english() {
    #[rustfmt::skip]
    let rows = [
        ("italian", "17.2.26 + 100 weekdays"), ("italian", "25.8.27"), ("italian", "25. aug"),
        ("italian", "25. aug + 3"), ("italian", "time in Tokyo"), ("italian", "1970-01-01T00:00:00.125Z to unix ms"),
        ("italian", "1.2.3 + 1"), ("italian", "7:30 - 13:30"), ("italian", "days until 29.10"),
        ("italian", "days since 20.7."), ("swiss", "19.2.27"), ("swiss", "1.2.3 + 1"),
    ];
    for (name, query) in rows {
        let ask = Ask { format: separators(name), ..Ask::priced() };
        assert_eq!(ask.ask(query).map(|r| ask.format.localize(r)), Ask::priced().ask(query), "{query}");
    }
}
#[test]
fn history_redraws_in_the_format() {
    #[rustfmt::skip]
    let answers = [
        ("italian", "1,234.5 kg", "1.234,5 kg"), ("italian", "19.2.27", "19.2.27"),
        ("italian", "00:18:00.123", "00:18:00.123"), ("italian", "Friday, 24 July 2026", "Friday, 24 July 2026"),
        ("italian", "1.524157875e+16", "1,524157875e+16"), ("english", "1,234.5", "1,234.5"),
    ];
    for (format, answer, redrawn) in answers {
        assert_eq!(separators(format).localized(answer), redrawn);
    }
    #[rustfmt::skip]
    let expressions = [
        ("italian", "max(1.5, 2)", "max(1,5; 2)"), ("italian", "max(2,3)", "max(2;3)"),
        ("italian", "max(1,234) + 1,234", "max(1;234) + 1.234"),
        ("italian", "round(3.14159,2)", "round(3,14159;2)"),
        ("italian", "2max(1, min(2,3))", "2max(1; min(2;3))"), ("swiss", "max(1,234)", "max(1,234)"),
    ];
    for (format, expression, redrawn) in expressions {
        assert_eq!(separators(format).localized_expression(expression), redrawn);
    }
    assert_eq!(separators("italian").canonical("3,8").as_deref(), Some("3.8"));
}

// Money.

const FIAT_FEED: &[u8] = br#"{"data":{"currency":"USD","rates":{"EUR":"0.9","BTC":"0.00005","GBP":"-1","00":"3","NOTE":"x"}}}"#;
/// Quoted the other way round: 1 BTC costs 20,000 USD, so the table holds 0.00005.
const CRYPTO_FEED: &[u8] = br#"{"data":{"currency":"USD","rates":{"EUR":"0.9","BTC":"0.00005"}}}"#;
fn money(amount: f64, code: &str) -> Payload {
    Payload::money(amount, code)
}
#[test]
fn a_code_the_snapshot_does_not_quote_has_no_rate() {
    for code in ["XAF", "XPF", "XCD", "XCG", "XDR", "XAU", "XAG", "XLM", "XMR"] {
        let no_rate = Payload::Error(format!("No exchange rate for {code}."));
        for query in [format!("100 {} to usd", code.to_lowercase()), format!("100{code} in usd")] {
            assert_eq!(Ask::priced().ask(&query).unwrap().payload, no_rate, "{query}");
        }
    }
}
#[test]
fn satoshis_are_not_a_fetched_coin() {
    assert!(!crypto_codes().any(|code| code == "SATS"));
}
#[test]
fn feeds_drop_what_is_unrelated_and_price_through_one_base() {
    let fiat = Feed::Fiat.snapshot(FIAT_FEED, 0.0).unwrap();
    assert_eq!(fiat.rates, HashMap::from([("EUR".to_owned(), 0.9)]));
    let crypto = Feed::Crypto.snapshot(CRYPTO_FEED, 0.0).unwrap();
    assert_eq!(crypto.rates, HashMap::from([("BTC".to_owned(), 0.00005)]));
    let ask = Ask { rates: Rates { fiat: Some(fiat), crypto: Some(crypto) }, ..Ask::default() };
    assert_eq!(ask.ask("1 btc to eur").unwrap().payload, money(18_000.0, "EUR"));
}
#[test]
fn currencies_with_different_bases_cannot_be_combined() {
    let euro_coins = br#"{"data":{"currency":"EUR","rates":{"BTC":"0.00005"}}}"#;
    let crypto = Feed::Crypto.snapshot(euro_coins, 0.0);
    let ask = Ask { rates: Rates { fiat: rates().fiat, crypto }, ..Ask::default() };
    assert!(!ask.ask("1 btc to gbp").unwrap().is_actionable());
    assert_eq!(ask.ask("1 btc to eur").unwrap().payload, money(20_000.0, "EUR"));
    assert_eq!(ask.ask("1 usd to eur").unwrap().payload, money(0.92, "EUR"));
}
#[test]
fn a_feed_with_nothing_usable_is_refused() {
    let feeds = [
        (Feed::Fiat, r#"{"data":{"currency":"USD","rates":{}}}"#),
        (Feed::Fiat, r#"{"errors":[{"id":"rate_limit","message":"Slow down"}]}"#),
        (Feed::Crypto, r#"{"data":{"currency":"USD","rates":{"BTC":"0","ETH":"-1"}}}"#),
        (Feed::Crypto, r#"{"data":{"currency":"USD","rates":{"EUR":"0.9"}}}"#),
    ];
    for (feed, json) in feeds {
        assert!(feed.snapshot(json.as_bytes(), 0.0).is_none(), "{json}");
    }
}
#[test]
fn only_conversions_depend_on_rates() {
    use Feed::{Crypto, Fiat};
    #[rustfmt::skip]
    let rows: &[(&str, &[Feed])] = &[
        ("$10 + $5", &[]), ("$100 * 3%", &[]), ("$10 / $2", &[]), ("$10 +", &[]), ("1 btc to sats", &[]),
        ("10 pounds to kg", &[]), ("10 usd to kg", &[]), ("10 usd to eur", &[Fiat]), ("1 usd", &[Fiat]),
        ("5 usd per gallon", &[Fiat]), ("25 USD/hr to EUR/hr", &[Fiat]), ("1000 usd in eur > 900 eur", &[Fiat]),
        ("$10 + €5", &[Fiat]), ("1000 usd in eur / 12", &[Fiat]), ("(exchange rate for USD to EUR) * 2", &[Fiat]),
        ("(how much is 1 eur to usd) * 2", &[Fiat]), ("1 BTC to USD", &[Crypto]), ("1 ETH to sats", &[Crypto]),
        ("1 btc to eur", &[Fiat, Crypto]), ("1 BTC", &[Fiat, Crypto]), ("1 eur to sats", &[Fiat, Crypto]),
        ("split 120 usd to eur between 4", &[Fiat]),
    ];
    for (query, feeds) in rows {
        let region = Some("INR".to_owned());
        let cold = Ask { region: region.clone(), ..Ask::default() }.ask(query).expect(query);
        let warm = Ask { region, ..Ask::priced() }.ask(query).expect(query);
        let expected: BTreeSet<Feed> = feeds.iter().copied().collect();
        assert_eq!((&cold.rate_feeds, &warm.rate_feeds), (&expected, &expected), "{query}");
        if expected.is_empty() {
            assert_eq!(cold, warm);
        } else {
            assert!(!cold.is_actionable() && warm.is_actionable(), "{query}");
            assert_eq!(separators("italian").localize(warm).rate_feeds, expected);
        }
    }
}
#[test]
fn a_conversion_can_reveal_another_feed_when_the_first_arrives() {
    let query = "(1 usd to eur) + (1 btc to eur)";
    let both = BTreeSet::from([Feed::Fiat, Feed::Crypto]);
    let partial = Ask { rates: Rates { fiat: rates().fiat, crypto: None }, ..Ask::default() }.ask(query).unwrap();
    assert!(!partial.is_actionable());
    assert_eq!(partial.rate_feeds, both);
    let answer = Ask::priced().ask(query).unwrap();
    assert_eq!((answer.payload, answer.rate_feeds), (money(55_200.92, "EUR"), both));
}
#[test]
fn a_coin_quote_can_stand_alone() {
    let coins = Ask { rates: Rates { fiat: None, crypto: rates().crypto }, ..Ask::default() };
    assert_eq!(coins.ask("1 btc to usd").unwrap().payload, money(60_000.0, "USD"));
    let fiat = Ask { rates: Rates { fiat: rates().fiat, crypto: None }, ..Ask::default() };
    assert!(!fiat.ask("1 usd to sats").unwrap().is_actionable());
}

// Time zones.

const HOMES: [&str; 3] = ["UTC", "Asia/Shanghai", "America/Los_Angeles"];
/// Every pair of a home zone and a moment.
fn homes<'a>(zones: &'a [&'a str], moments: &'a [&'a str]) -> impl Iterator<Item = Ask> + 'a {
    zones.iter().flat_map(move |zone| moments.iter().map(move |now| Ask::at(now, zone)))
}
#[test]
fn a_clock_at_a_place_alone_matches_the_explicit_conversion() {
    let zones = [("UTC", "UTC"), ("Asia/Shanghai", "Shanghai"), ("Pacific/Kiritimati", "Kiritimati"), ("Pacific/Pago_Pago", "Pago Pago")];
    #[rustfmt::skip]
    let pairs = [
        ("5 pm SF", "5pm SF"), ("12 am Canada", "12am Canada"), ("12 pm CDG", "12pm CDG"),
        ("09:15 Kathmandu", "09:15 Kathmandu"), ("23:30 Pago Pago", "23:30 Pago Pago"),
        ("00:30 Kiritimati", "00:30 Kiritimati"), ("1:30 am SF", "1:30am SF"), ("17:30 São Paulo", "17:30 São Paulo"),
    ];
    for (zone, name) in zones {
        for now in [SEPTEMBER_NOON, "2026-01-01T00:00:00Z", "2026-11-01T12:00:00Z"] {
            for (query, explicit) in pairs {
                let explicit = Ask::at(now, zone).ask(&format!("{explicit} to {name}"));
                assert!(explicit.is_some());
                assert_eq!(Ask::at(now, zone).ask(query), explicit, "{query} from {zone} at {now}");
            }
        }
    }
}
#[test]
fn the_day_note_counts_whole_days_across_the_date_line() {
    #[rustfmt::skip]
    let moments = [
        SEPTEMBER_NOON, "2026-09-30T12:00:00Z", "2026-12-31T12:00:00Z", "2026-03-08T12:00:00Z", "2026-11-01T12:00:00Z",
    ];
    let pairs = [
        ("23:30 Pago Pago to Kiritimati", "12:30 AM (in 2 days)"),
        ("00:30 Kiritimati to Pago Pago", "11:30 PM (2 days ago)"),
        ("22:59 Pago Pago to Kiritimati", "11:59 PM (tomorrow)"),
        ("01:00 Kiritimati to Pago Pago", "12:00 AM (yesterday)"),
        ("12:00 Pago Pago to Pago Pago", "12:00 PM"),
    ];
    for ask in homes(&HOMES, &moments) {
        for (query, expected) in pairs {
            assert_eq!(display(&ask.ask(query).expect(query)), expected, "{query}");
        }
    }
}
#[test]
fn what_names_no_zone_has_no_result() {
    #[rustfmt::skip]
    let queries = [
        "5:30 pm PSTT", "5:30pm PSTT", "5:30pm SF junk", "5:30 pm SF London", "5pm", "5 pm", "17:30", "17:30 pm",
        "5 SF", "pm SF", "now SF", "13pm SF", "5:60pm SF", "5pm pm SF", "5:30 am pm SF", "25:30 SF", "5:30pm SF to",
        "5:30pm SF to PSTT", "5:30pm SF + 2 kg", "time in sf in 4 hours", "now in tokyo in 2h", "Screen Time",
        "Safari SF", "QuickTime Player", "Time Machine", "FaceTime", "PSTT time", "xyzzy time", "SF junk time",
        "4 hours time", "90 min time", "5pm time", "5pm SF time", "SF current time", "SF time now", "SF time + 2h",
        "time in SF time", "time time", "timezone", "time zone", "timezone in", "timezone in in SF",
        "timezone to China", "timezone settings", "SF timezone app", "Canada time to", "Canada time to China to Tokyo",
        "time in SF in 4 hours", "now in usa in 2h", "Canada timezone to 2h", "timezone in 4 hours",
        "Canada time to China + 2h",
    ];
    for query in queries {
        assert_eq!(Ask::default().ask(query), None, "{query}");
    }
    for place in ["PSTT", "xyzzy", "SF junk", "4 hours", "5pm SF", "time"] {
        let phrasings = [
            format!("time {place}"),
            format!("{place} timezone"),
            format!("{place} time zone"),
            format!("timezone {place}"),
            format!("timezone in {place}"),
            format!("{place} time to China"),
            format!("{place} timezone to China"),
            format!("Canada time zone to {place}"),
        ];
        for query in phrasings {
            assert_eq!(Ask::default().ask(&query), None, "{query}");
        }
    }
}
#[test]
fn a_country_answers_by_its_main_clock() {
    let noon = Ask::at(SEPTEMBER_NOON, "UTC");
    let check = |query: &str, expression: &str, source: &str, target: &str, clock: &str| {
        let r = noon.ask(query).expect(query);
        assert_eq!((r.expression.as_str(), display(&r)), (expression, clock), "{query}");
        assert_eq!((r.source_badge.as_deref(), r.target_badge.as_deref()), (Some(source), Some(target)), "{query}");
        assert!(!r.can_chain && r.uses_calendar);
    };
    check("now in usa", "12:00 PM", "UTC", "New York", "8:00 AM");
    for query in ["Canada timezone", "Canada time zone", "timezone Canada", "timezone in Canada"] {
        check(query, "12:00 PM", "UTC", "Toronto", "8:00 AM");
    }
    for query in ["Canada time to China", "Canada timezone to China", "Canada time zone to China"] {
        check(query, "8:00 AM", "Toronto", "Shanghai", "8:00 PM");
    }
}
#[test]
fn every_phrasing_answers_alike() {
    let moments = ["2026-01-15T12:00:00Z", SEPTEMBER_NOON, "2026-09-15T23:30:00Z"];
    #[rustfmt::skip]
    let places = [
        "SF", "Tokyo", "London", "Shanghai", "San Francisco", "New York", "Canada", "USA", "United States",
        "United Kingdom", "India", "South Korea", "PST", "UTC", "GMT", "SFO", "CDG", "LDN", "SÃO PAULO", "Zürich",
        "Côte d’Ivoire", "Trinidad and Tobago", "Georgia", "Basel", "The Hague", "Swift Current",
    ];
    #[rustfmt::skip]
    let pairs = [
        ("Canada", "China"), ("SFO", "CDG"), ("Tokyo", "SF"), ("SF", "Tokyo"), ("New York", "São Paulo"),
        ("Kolkata", "Kathmandu"), ("Kiritimati", "Pago Pago"),
    ];
    for ask in homes(&HOMES, &moments) {
        for place in places {
            let expected = ask.ask(&format!("time in {place}"));
            assert!(expected.is_some(), "{place}");
            for query in [
                format!("{place} TiMe"),
                format!("time {place}"),
                format!("{place} timezone"),
                format!("{place} time zone"),
                format!("timezone {place}"),
                format!("timezone in {place}"),
                format!("now in {place}"),
            ] {
                assert_eq!(ask.ask(&query), expected, "{query}");
            }
        }
        for (source, target) in pairs {
            let expected = ask.ask(&format!("time {source} to {target}"));
            assert!(expected.is_some(), "{source} to {target}");
            for phrase in ["time", "timezone", "time zone"] {
                let query = format!("{source} {phrase} to {target}");
                assert_eq!(ask.ask(&query), expected, "{query}");
            }
        }
    }
}

/// What the website says about the calculator is what it does.
#[test]
fn the_examples_in_the_docs_are_true() {
    let page = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../website/content/docs/features/calculator.md")).unwrap();
    let mut shown = 0;
    for line in page.lines().filter(|l| l.starts_with("| `")) {
        let cells: Vec<_> = line.split('`').collect();
        let card = Ask::priced().ask(cells[1]);
        assert_eq!(card.as_ref().map(display), Some(cells[3]), "{}", cells[1]);
        shown += 1;
    }
    assert!(shown > 5);
    for line in page.lines() {
        for query in line.split('`').skip(1).step_by(2).filter(|q| q.contains(' ')) {
            assert!(Ask::priced().ask(query).is_some(), "no card for {query}");
        }
    }
}
