use ajar_core::calc::store::{Failure, RateStore, Status};
use ajar_core::calc::{evaluate, Calendar, Env, Feed, NumberFormat, Payload};
use std::collections::BTreeSet;

const FIAT: &[u8] = br#"{"data":{"currency":"USD","rates":{"EUR":"0.9"}}}"#;
const CRYPTO: &[u8] = br#"{"data":{"currency":"USD","rates":{"BTC":"0.00005"}}}"#;
const START: f64 = 1_800_000_000.0;
const DAY: f64 = 24.0 * 3600.0;

fn set(feeds: &[Feed]) -> BTreeSet<Feed> {
    feeds.iter().copied().collect()
}
/// Asks as a calculation would, with every request answered at once.
fn refresh(store: &mut RateStore, feeds: &[Feed], now: f64, reply: impl Fn(Feed) -> Result<&'static [u8], Failure>) -> Vec<Feed> {
    let calls = store.begin(&set(feeds), now, false);
    for feed in &calls {
        store.finish(*feed, reply(*feed), now);
    }
    calls
}
fn good(feed: Feed) -> Result<&'static [u8], Failure> {
    Ok(if feed == Feed::Fiat { FIAT } else { CRYPTO })
}
fn reopen(store: &RateStore) -> RateStore {
    RateStore::from_json(&store.to_json())
}
fn ask(store: &RateStore, query: &str, now: f64) -> Payload {
    let (calendar, rates) = (Calendar::default(), store.rates(now));
    let env = Env { now: jiff::Timestamp::from_second(now as i64).unwrap(), calendar: &calendar, rates: &rates, region: None };
    evaluate(query, &env, &NumberFormat::ENGLISH).expect(query).payload
}
fn value(display: &str, copy: &str) -> Payload {
    Payload::Value { display: display.into(), copy: copy.into() }
}
use Feed::{Crypto, Fiat};

#[test]
fn a_fresh_table_survives_relaunch_and_only_an_expired_table_refreshes() {
    let mut store = RateStore::default();
    assert_eq!(refresh(&mut store, &[Fiat], START, good), [Fiat]);
    assert_eq!(store.status(&set(&[Fiat]), START), Status::Updated(START));
    let now = START + 3600.0;
    let mut reopened = reopen(&store);
    assert!(refresh(&mut reopened, &[Fiat], now, good).is_empty());
    assert_eq!(reopened.rates(now), store.rates(now));
    assert_eq!(refresh(&mut reopened, &[Crypto, Fiat], now, good), [Crypto]);
    assert_eq!(reopened.status(&set(&[Fiat, Crypto]), now), Status::Updated(START));
    let now = START + DAY;
    assert!(reopened.rates(now).fiat.is_none() && reopened.rates(now).crypto.is_some());
    assert_eq!(refresh(&mut reopened, &[Crypto, Fiat], now, good), [Fiat]);
}
#[test]
fn saved_rates_are_ready_before_the_first_query() {
    let mut store = RateStore::default();
    refresh(&mut store, &[Fiat], START, good);
    let reopened = reopen(&store);
    assert_eq!(ask(&reopened, "10 USD to EUR", START), value("9.00 EUR", "9.00 EUR"));
    assert_eq!(reopened.status(&set(&[Crypto]), START), Status::Loading);
}
#[test]
fn an_unavailable_feed_stays_quiet_across_restarts_until_the_next_eligible_query() {
    for (why, delay) in [(Failure::Offline, 60.0), (Failure::Refused, 1800.0)] {
        let mut store = RateStore::default();
        refresh(&mut store, &[Fiat], START, |_| Err(why));
        assert_eq!(store.status(&set(&[Fiat]), START), Status::Unavailable);
        let mut reopened = reopen(&store);
        let now = START + delay - 1.0;
        assert!(refresh(&mut reopened, &[Fiat], now, good).is_empty());
        assert_eq!(reopened.status(&set(&[Fiat]), now), Status::Unavailable);
        let now = START + delay;
        assert_eq!(reopened.status(&set(&[Fiat]), now), Status::Loading);
        assert_eq!(refresh(&mut reopened, &[Fiat], now, good), [Fiat]);
        assert_eq!(reopened.status(&set(&[Fiat]), now), Status::Updated(now));
    }
}
#[test]
fn offline_and_refused_feeds_retry_independently() {
    let mut store = RateStore::default();
    refresh(&mut store, &[Fiat], START, good);
    let later = START + DAY;
    refresh(&mut store, &[Fiat, Crypto], later, |f| Err(if f == Fiat { Failure::Offline } else { Failure::Refused }));
    assert_eq!(store.status(&set(&[Fiat]), later), Status::Saved(START));
    let mut reopened = reopen(&store);
    assert!(refresh(&mut reopened, &[Fiat, Crypto], later + 59.0, good).is_empty());
    assert_eq!(reopened.status(&set(&[Fiat]), later + 59.0), Status::Saved(START));
    let now = later + 60.0;
    assert!(reopened.rates(now).fiat.is_none());
    assert_eq!(refresh(&mut reopened, &[Fiat, Crypto], now, good), [Fiat]);
    assert_eq!(reopened.status(&set(&[Fiat]), now), Status::Updated(now));
    assert_eq!(reopened.status(&set(&[Crypto]), now), Status::Unavailable);
}
#[test]
fn a_failed_coin_fetch_cannot_discard_fiat_or_start_an_early_retry() {
    let mut store = RateStore::default();
    refresh(&mut store, &[Fiat, Crypto], START, |f| if f == Crypto { Ok(b"invalid") } else { good(f) });
    assert_eq!(store.status(&set(&[Fiat, Crypto]), START), Status::Unavailable);
    assert_eq!(store.status(&set(&[Fiat]), START), Status::Updated(START));
    let mut reopened = reopen(&store);
    assert!(refresh(&mut reopened, &[Fiat, Crypto], START, good).is_empty());
    assert_eq!(reopened.rates(START), store.rates(START));
    assert_eq!(reopened.begin(&set(&[Crypto]), START, true), [Crypto]);
    reopened.finish(Crypto, Ok(CRYPTO), START);
    assert_eq!(ask(&reopened, "1 BTC to EUR", START), value("18,000.00 EUR", "18000.00 EUR"));
}
#[test]
fn expired_rates_cannot_be_copied_until_the_request_fails() {
    let mut store = RateStore::default();
    let query = "10 usd to eur";
    refresh(&mut store, &[Fiat], START, good);
    let answer = ask(&store, query, START);
    let now = START + DAY;
    assert!(matches!(ask(&store, query, now), Payload::Error(_)));
    store.begin(&set(&[Fiat]), now, false);
    assert_eq!(store.status(&set(&[Fiat]), now), Status::Loading);
    assert!(matches!(ask(&store, query, now), Payload::Error(_)));
    store.finish(Fiat, Err(Failure::Refused), now);
    assert_eq!(store.status(&set(&[Fiat]), now), Status::Saved(START));
    assert_eq!(ask(&store, query, now), answer);
    assert_eq!(reopen(&store).status(&set(&[Fiat]), now), Status::Saved(START));
}
#[test]
fn overlapping_automatic_and_manual_requests_share_the_same_fetch() {
    let mut store = RateStore::default();
    assert_eq!(store.begin(&set(&[Fiat]), START, false), [Fiat]);
    assert_eq!(store.begin(&set(&[Fiat, Crypto]), START, true), [Crypto]);
    store.finish(Fiat, Ok(FIAT), START);
    assert_eq!(store.status(&set(&[Fiat]), START), Status::Updated(START));
    assert!(store.is_refreshing(&set(&[Crypto])));
    store.finish(Crypto, Ok(CRYPTO), START);
    assert!(!store.is_refreshing(&set(&[Fiat, Crypto])));
}
#[test]
fn a_manual_refresh_replaces_a_fresh_quote() {
    let mut store = RateStore::default();
    refresh(&mut store, &[Fiat], START, good);
    assert_eq!(ask(&store, "12 usd to eur", START), value("10.80 EUR", "10.80 EUR"));
    assert_eq!(store.begin(&set(&[Fiat]), START + 1.0, true), [Fiat]);
    store.finish(Fiat, Ok(br#"{"data":{"currency":"USD","rates":{"EUR":"0.8"}}}"#), START + 1.0);
    assert_eq!(ask(&store, "12 usd to eur", START + 1.0), value("9.60 EUR", "9.60 EUR"));
}
#[test]
fn a_single_table_from_an_older_version_still_answers() {
    let mut store = RateStore::from_json(&format!(r#"{{"base":"USD","rates":{{"EUR":0.9,"BTC":0.00005}},"fetchedAt":{START}}}"#));
    assert!(refresh(&mut store, &[Fiat, Crypto], START, good).is_empty());
    assert_eq!(ask(&store, "1 BTC to EUR", START), value("18,000.00 EUR", "18000.00 EUR"));
}
