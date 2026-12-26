//! The original's WindowSwitchTests.
use ajar_core::launcher::fuzzy::SearchAlias;
use ajar_core::window_switcher::*;

fn window(handle: usize, app: &str, title: &str, is_minimized: bool, rank: usize) -> Entry {
    Entry {
        handle,
        window: handle as isize,
        app: app.to_lowercase(),
        app_name: app.into(),
        title: title.into(),
        is_minimized,
        app_rank: (rank != usize::MAX).then_some(rank),
    }
}
fn safari(handle: usize, title: &str) -> Entry {
    window(handle, "Safari", title, false, 0)
}
fn handles<'a>(all: impl IntoIterator<Item = &'a Entry>) -> Vec<usize> {
    all.into_iter().map(|e| e.handle).collect()
}
fn searchable() -> Vec<Entry> {
    vec![window(0, "Mail", "Drafts", false, 0), safari(1, "Inbox"), safari(2, "Inbox archive")]
}

#[test]
fn title_falls_back_to_the_app_name() {
    for (app, title, shown) in [("Safari", "Notes.md", "Notes.md"), ("Preview", "", "Preview"), ("Preview", "   ", "Preview")] {
        assert_eq!(window(0, app, title, false, 0).display_title(), shown);
    }
}
#[test]
fn search_uses_the_title_as_name_and_app_as_owner() {
    assert_eq!(safari(0, "Inbox").aliases(), [SearchAlias::name("Inbox"), SearchAlias::owner("Safari")]);
}
#[test]
fn active_windows_sort_by_app_rank_before_minimized_windows() {
    let mut all = vec![
        window(0, "Mail", "Window", false, 2),
        window(1, "Safari", "Window", true, 0),
        safari(2, "Window"),
        safari(3, "Window"),
        window(4, "Zed", "Window", false, usize::MAX),
    ];
    sort(&mut all);
    assert_eq!(handles(&all), [2, 3, 0, 4, 1]);
}
#[test]
fn ordering_is_independent_of_sweep_order_and_keeps_every_window() {
    let apps = ["Mail", "Safari", "Zed"];
    let mut all: Vec<Entry> = (0..12).map(|i| window(i, apps[i % 3], "Window", i % 4 == 0, i % 3)).collect();
    let mut reversed: Vec<Entry> = all.iter().rev().cloned().collect();
    sort(&mut all);
    sort(&mut reversed);
    assert_eq!(all, reversed);
    let mut kept = handles(&all);
    kept.sort();
    assert_eq!(kept, (0..12).collect::<Vec<_>>());
    let first = all.iter().position(|e| e.is_minimized).unwrap();
    assert!(all[first..].iter().all(|e| e.is_minimized));
}
#[test]
fn standard_and_minimizable_minimized_windows_are_offered() {
    let cases = [
        (true, false, true, true), (true, true, true, true), (false, true, true, true), (false, false, true, false),
        (false, true, false, false),
    ];
    for (standard, minimized, can_minimize, offered) in cases {
        assert_eq!(is_switchable(standard, minimized, can_minimize), offered);
    }
}
#[test]
fn search_keeps_sweep_order_for_equal_matches() {
    for (query, found) in [("", vec![0, 1, 2]), ("Safari", vec![1, 2]), ("zzz", vec![])] {
        assert_eq!(handles(rank(&searchable(), query)), found, "{query}");
    }
}
#[test]
fn exact_title_leads_the_results() {
    assert_eq!(rank(&searchable(), "Inbox")[0].handle, 1);
}
#[test]
fn result_limit_applies_even_when_every_window_matches() {
    let all: Vec<Entry> = (0..RESULT_LIMIT + 50).map(|i| safari(i, &format!("Tab {i}"))).collect();
    for query in ["", "Tab"] {
        assert_eq!(rank(&all, query).len(), RESULT_LIMIT);
    }
}
