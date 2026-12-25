//! Ported from Tinycast's `RankingTests`.

use ajar_core::launcher::ranking::{normalize, usage_of, LauncherRankingStore, LauncherVisit, DAY};
use std::collections::BTreeMap;

const SAFARI: &str = "safari";
const SLACK: &str = "slack";
const T0: f64 = 2_000_000_000.0;

#[test]
fn learned_terms_use_the_same_fold_as_matching() {
    for (query, term) in
        [(" wha \n", "wha"), ("WhA", "wha"), ("Café", "cafe"), ("ｃａｆｅ", "cafe"), ("微信", "wei xin"), ("I", "i")]
    {
        assert_eq!(normalize(query), term);
    }
}

#[test]
fn visits_add_one_hundred_and_decay_with_a_ten_day_half_life() {
    let mut store = LauncherRankingStore::default();
    assert_eq!(store.usage(SAFARI, T0).frecency, 1.0);
    store.visit(SAFARI, Some("saf"), T0);
    assert!((store.usage(SAFARI, T0).frecency - 101.0).abs() < 0.001);
    assert!(store.has_ranking(SAFARI));
    let later = T0 + 10.0 * DAY;
    assert!((store.usage(SAFARI, later).frecency - 50.5).abs() < 0.001);
    store.visit(SAFARI, None, later);
    assert!((store.usage(SAFARI, later).frecency - 150.5).abs() < 0.001);
    assert_eq!(store.usage(SAFARI, later + 200.0 * DAY).frecency, 1.0);
}

#[test]
fn a_later_anchor_scores_higher_until_both_visits_floor() {
    let at = |anchor: f64| LauncherVisit { anchor, opened_at: T0, search_terms: vec![] };
    let (early, late) = (at(T0 + 5.0 * DAY), at(T0 + 6.0 * DAY));
    for (days, later_wins) in [(0.0, true), (3.0, true), (30.0, false)] {
        let date = T0 + days * DAY;
        let (a, b) = (usage_of(Some(&early), date).frecency, usage_of(Some(&late), date).frecency);
        if later_wins {
            assert!(b > a);
        } else {
            assert_eq!(a, b);
        }
    }
}

#[test]
fn the_newest_three_distinct_terms_stay_until_the_visit_ages_out() {
    let mut store = LauncherRankingStore::default();
    store.visit(SLACK, Some(" Sa "), T0);
    assert_eq!(store.usage(SLACK, T0).search_terms, ["sa"]);
    for term in ["sl", "slack", "sa", "s"] {
        store.visit(SLACK, Some(term), T0);
    }
    assert_eq!(store.usage(SLACK, T0).search_terms, ["slack", "sa", "s"]);
    store.visit(SLACK, Some(""), T0);
    store.visit(SLACK, Some(&"x".repeat(65)), T0);
    assert_eq!(store.usage(SLACK, T0).search_terms, ["slack", "sa", "s"]);
    let later = T0 + 18.0 * DAY;
    assert!(store.usage(SLACK, later).search_terms.is_empty());
    assert!(store.usage(SLACK, later).frecency > 1.0);
    store.visit(SLACK, Some("sl"), later);
    assert_eq!(store.usage(SLACK, later).search_terms, ["sa", "s", "sl"]);
}

#[test]
fn reload_prunes_floored_entries_and_preserves_live_visits() {
    let mut store = LauncherRankingStore::default();
    store.visit(SAFARI, Some("saf"), T0);
    store.visit(SLACK, Some("sl"), T0 + 210.0 * DAY);
    let now = T0 + 211.0 * DAY;
    let reloaded = LauncherRankingStore::from_json(&store.to_json(), now);
    assert_eq!(reloaded.visits[SLACK], store.visits[SLACK]);
    assert!(!reloaded.has_ranking(SAFARI));
}

#[test]
fn resetting_entries_invalidates_ranking_only_for_an_actual_change() {
    let mut store = LauncherRankingStore::default();
    store.visit(SLACK, None, T0);
    let revision = store.revision;
    store.reset(SLACK);
    assert_ne!(store.revision, revision);
    let revision = store.revision;
    store.reset("missing");
    assert_eq!(store.revision, revision);
    store.visit("a", None, T0);
    store.reset_all();
    assert!(store.visits.is_empty());
}

#[test]
fn import_keeps_only_live_entries_with_keys() {
    let visit = |anchor: f64| LauncherVisit { anchor, opened_at: T0, search_terms: vec![] };
    let mut store = LauncherRankingStore::default();
    store.replace(
        BTreeMap::from([
            ("kept".into(), visit(T0 + DAY)),
            ("stale".into(), visit(T0 - DAY)),
            (String::new(), visit(T0 + DAY)),
        ]),
        T0,
    );
    assert_eq!(store.visits.keys().collect::<Vec<_>>(), ["kept"]);
}
