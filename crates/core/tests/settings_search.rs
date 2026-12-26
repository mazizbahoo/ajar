//! The way through Settings: its history and its search, with the original's cases.
use ajar_core::settings::{SettingsTab as Tab, SETTINGS_SECTIONS};
use ajar_core::settings_search::{entries, results, Entry, History, Target};
use std::collections::HashSet;

fn find(query: &str) -> Vec<Entry> {
    results(query, |_| true)
}

#[test]
fn selecting_a_page_leaves_the_first_one_behind() {
    let mut h = History::new(Tab::General);
    assert!(!h.can_go_back() && !h.can_go_forward());
    h.select(Tab::Clipboard);
    assert_eq!(h.current(), Tab::Clipboard);
    assert!(h.can_go_back() && !h.can_go_forward());
}
#[test]
fn selecting_the_same_page_never_adds_a_stop() {
    let mut h = History::new(Tab::General);
    h.select(Tab::General);
    assert!(!h.can_go_back());
    h.select(Tab::Backup);
    h.select(Tab::Backup);
    h.go_back();
    assert_eq!(h.current(), Tab::General);
}
#[test]
fn back_and_forward_walk_the_same_entries() {
    let mut h = History::new(Tab::General);
    h.select(Tab::Snippets);
    h.select(Tab::Emoji);
    h.go_back();
    assert!(h.current() == Tab::Snippets && h.can_go_forward());
    h.go_back();
    assert_eq!(h.current(), Tab::General);
    h.go_forward();
    h.go_forward();
    assert!(h.current() == Tab::Emoji && !h.can_go_forward());
}
#[test]
fn selecting_after_going_back_replaces_the_way_forward() {
    let mut h = History::new(Tab::General);
    h.select(Tab::Snippets);
    h.select(Tab::Emoji);
    h.go_back();
    h.go_back();
    h.select(Tab::About);
    assert!(h.current() == Tab::About && !h.can_go_forward());
    h.go_back();
    assert_eq!(h.current(), Tab::General);
}
#[test]
fn navigation_stops_at_the_ends_of_history() {
    let mut h = History::new(Tab::General);
    h.go_back();
    h.go_forward();
    assert_eq!(h.current(), Tab::General);
    h.select(Tab::About);
    h.go_forward();
    assert_eq!(h.current(), Tab::About);
}
#[test]
fn every_page_appears_once_in_the_sidebar() {
    let grouped: Vec<Tab> = SETTINGS_SECTIONS.iter().flat_map(|s| s.1).copied().collect();
    assert_eq!(grouped.iter().collect::<HashSet<_>>(), Tab::ALL.iter().collect());
    assert_eq!(grouped.len(), Tab::ALL.len());
}
#[test]
fn the_catalog_covers_every_page_once_and_has_no_doubles() {
    let pages: Vec<Tab> = entries().filter(|e| e.target == Target::Page).map(|e| e.tab).collect();
    assert_eq!(pages.iter().collect::<HashSet<_>>(), Tab::ALL.iter().collect());
    assert_eq!(pages.len(), Tab::ALL.len());
    let ids: Vec<_> = entries().map(|e| (e.tab, e.section(), e.title)).collect();
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
}
#[test]
fn known_terms_find_their_page_first() {
    let known = [
        ("hyper", Tab::General), ("caps lock", Tab::General), ("launch at login", Tab::General),
        ("automatically check for updates", Tab::General), ("popup", Tab::General), ("paste history", Tab::Clipboard),
        ("window manage", Tab::WindowManagement), ("skin tone", Tab::Emoji), ("enable emoji search", Tab::Emoji), ("mcp", Tab::Ai),
        ("extensions", Tab::Extensions), ("app control", Tab::Permissions), ("translucent", Tab::General),
    ];
    for (query, tab) in known {
        assert_eq!(find(query).first().map(|e| e.tab), Some(tab), "{query}");
    }
    let first = find("app control")[0];
    assert_eq!((first.target, first.breadcrumb().as_str()), (Target::Row("App Control"), "Permissions › App Control"));
}
#[test]
fn nothing_is_offered_for_an_unmatched_query_or_a_page_that_is_not_there() {
    assert!(find("nothing here matches at all").is_empty() && find("  ").is_empty());
    assert!(results("mcp", |t| t != Tab::Ai).iter().all(|e| e.tab != Tab::Ai));
}
