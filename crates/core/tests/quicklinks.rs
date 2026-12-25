//! Ported from `Tests/TinycastTests/Features/Quicklinks/QuicklinkTests.swift`, with Windows' own spellings added.

use ajar_core::quicklinks::archive::{self, ArchiveError};
use ajar_core::quicklinks::destination::{contains_placeholder, uses_url_encoding, Destination};
use ajar_core::quicklinks::editor::Draft;
use ajar_core::quicklinks::store::QuicklinkStore;
use ajar_core::quicklinks::{raycast, Quicklink, QuicklinkError};
use rusqlite::Connection;
use serde_json::json;
use std::path::PathBuf;
use tempfile::TempDir;

const HOME: &str = "/Users/tinycast-tests";
const NOW: f64 = 1000.0;

fn link(name: &str) -> Quicklink {
    Quicklink::new(name, "https://example.com")
}
fn to(name: &str, target: &str) -> Quicklink {
    Quicklink::new(name, target)
}
fn store() -> (TempDir, QuicklinkStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = QuicklinkStore::new(dir.path());
    (dir, store)
}
fn again(dir: &TempDir) -> QuicklinkStore {
    let mut s = QuicklinkStore::new(dir.path());
    s.load();
    s
}
fn database(dir: &TempDir) -> PathBuf {
    dir.path().join("quicklinks.sqlite3")
}
fn execute(dir: &TempDir, sql: &str) {
    Connection::open(database(dir)).unwrap().execute_batch(sql).unwrap();
}
fn names(s: &QuicklinkStore) -> Vec<&str> {
    s.all().iter().map(|q| q.name.as_str()).collect()
}

// ---- Where a link leads

#[test]
fn a_link_resolves_to_its_destination() {
    use Destination::*;
    let home = |rest: &str| Path(format!("{HOME}{rest}"));
    let cases = [
        ("https://example.com", Web("https://example.com".into())),
        ("http://example.com/a", Web("http://example.com/a".into())),
        ("example.com/search?q=1", Web("https://example.com/search?q=1".into())),
        ("sub.example.co.uk", Web("https://sub.example.co.uk".into())),
        ("example.com:8080/x", Web("https://example.com:8080/x".into())),
        ("spotify://track/1", Deeplink("spotify://track/1".into())),
        ("shortcuts://run-shortcut?name=Focus", Deeplink("shortcuts://run-shortcut?name=Focus".into())),
        ("mailto:someone@example.com", Deeplink("mailto:someone@example.com".into())),
        ("smb://server/share", Network("smb://server/share".into())),
        ("afp://server/share", Network("afp://server/share".into())),
        ("http://example.com/a b", Web("http://example.com/a%20b".into())),
        ("https://example.com/a%20b", Web("https://example.com/a%20b".into())),
        ("/tmp", Path("/tmp".into())),
        ("~/Downloads", home("/Downloads")),
        ("~", home("")),
        ("  ~/Projects/Tinycast  ", home("/Projects/Tinycast")),
        ("file:///Users/x/notes.md", Path("/Users/x/notes.md".into())),
    ];
    for (text, expected) in cases {
        assert_eq!(Destination::detect(text, HOME), Some(expected), "{text}");
    }
}
/// The original turns `C:/Users/x` away as no place of a Mac's. Here it is one.
#[test]
fn windows_paths_are_paths() {
    let cases = [
        ("C:/Users/x", "C:/Users/x"),
        ("d:\\Work\\Plan 1.docx", "d:\\Work\\Plan 1.docx"),
        ("\\\\server\\share\\a", "\\\\server\\share\\a"),
        ("~\\Downloads", "/Users/tinycast-tests\\Downloads"),
        ("file:///C:/Users/x/a%20b.md", "C:/Users/x/a b.md"),
        ("file://server/share/a.md", "\\\\server\\share\\a.md"),
    ];
    for (text, expected) in cases {
        assert_eq!(Destination::detect(text, HOME), Some(Destination::Path(expected.into())), "{text}");
        assert_eq!(uses_url_encoding(text, HOME), text.starts_with("file"), "{text}");
    }
    assert_eq!(Destination::detect("~/Downloads", "C:\\Users\\x\\"), Some(Destination::Path("C:\\Users\\x/Downloads".into())));
}
#[test]
fn a_link_that_names_no_place_resolves_to_nothing() {
    for text in ["", "   ", "not a url", "{argument}", "1.5", "C:Users", "http://exa mple.com/", "file:"] {
        assert_eq!(Destination::detect(text, HOME), None, "{text}");
    }
}
#[test]
fn a_trailing_slash_on_the_home_directory_does_not_double_up() {
    let found = Destination::detect("~/Downloads", "/Users/other/");
    assert_eq!(found, Some(Destination::Path("/Users/other/Downloads".into())));
}
#[test]
fn only_a_value_going_into_a_url_is_encoded() {
    let cases =
        [("https://x.com/?q={argument}", true), ("spotify://search/{argument}", true), ("~/Notes/{date}.md", false), ("/tmp/{argument}", false)];
    for (text, encodes) in cases {
        assert_eq!(uses_url_encoding(text, HOME), encodes, "{text}");
    }
}
#[test]
fn only_a_closed_token_is_a_placeholder() {
    assert!(contains_placeholder("https://x.com/?q={argument}"));
    assert!(!contains_placeholder("https://x.com/?q=1"));
    assert!(!contains_placeholder("https://x.com/{unterminated"));
}

#[test]
fn pins_lead_in_pin_order_then_the_rest_sort_by_name_ignoring_case() {
    let pinned = |name: &str, at: f64| Quicklink { pinned_at: Some(at), ..link(name) };
    let mut all = [link("Zulu"), link("alpha"), pinned("Late Pin", 1060.0), pinned("Early Pin", 1000.0)];
    all.sort_by(Quicklink::compare);
    assert_eq!(all.map(|q| q.name), ["Early Pin", "Late Pin", "alpha", "Zulu"]);
}

// ---- The editor

fn original() -> Quicklink {
    Quicklink {
        open_with: Some("test.browser".into()),
        icon: Some("star".into()),
        is_enabled: false,
        in_root_search: false,
        pinned_at: Some(NOW),
        created_at: Some(NOW - 60.0),
        ..link("Original")
    }
}
fn github() -> Draft {
    Draft { name: " GitHub ".into(), link: " https://github.com ".into(), ..Draft::new(None) }
}
#[test]
fn a_new_editor_cannot_save_and_keeps_the_quicklink_defaults() {
    let d = Draft::new(None);
    assert!(!d.can_save() && d.in_root_search && !d.is_pinned);
    assert_eq!((d.icon, d.open_with), (None, None));
}
#[test]
fn a_named_destination_can_save_under_one_identity_until_saved() {
    let d = github();
    assert!(d.can_save());
    assert_eq!(d.quicklink(NOW).id, d.id);
}
#[test]
fn the_editor_leaves_normalisation_to_the_store() {
    let (_dir, mut s) = store();
    let saved = s.add(&github().quicklink(NOW)).unwrap();
    assert_eq!((saved.name.as_str(), saved.link.as_str()), ("GitHub", "https://github.com"));
}
#[test]
fn a_whitespace_only_name_or_destination_cannot_save() {
    assert!(!Draft { name: " \n".into(), ..github() }.can_save());
    assert!(!Draft { link: " \n".into(), ..github() }.can_save());
}
#[test]
fn opening_an_editor_does_not_change_the_quicklink() {
    let q = original();
    assert_eq!(Draft::new(Some(q.clone())).quicklink(NOW), q);
}
#[test]
fn editing_preserves_identity_enabled_state_creation_and_pin_and_carries_each_option() {
    let q = original();
    let draft = Draft {
        name: "Edited".into(),
        link: "https://example.com/{argument}".into(),
        icon: Some("globe".into()),
        open_with: None,
        in_root_search: true,
        ..Draft::new(Some(q.clone()))
    };
    let expected = Quicklink {
        name: "Edited".into(),
        link: "https://example.com/{argument}".into(),
        icon: Some("globe".into()),
        open_with: None,
        in_root_search: true,
        ..q
    };
    assert_eq!(draft.quicklink(NOW + 60.0), expected);
}
#[test]
fn pinning_uses_the_supplied_clock_and_unpinning_forgets_the_stamp() {
    assert_eq!(Draft { is_pinned: false, ..Draft::new(Some(original())) }.quicklink(NOW).pinned_at, None);
    assert_eq!(Draft { is_pinned: true, ..github() }.quicklink(NOW).pinned_at, Some(NOW));
}

// ---- The store

#[test]
fn an_added_quicklink_is_listed_and_found_by_entry_id() {
    let (_dir, mut s) = store();
    let q = s.add(&to("GitHub", "https://github.com")).unwrap();
    assert_eq!(names(&s), ["GitHub"]);
    assert_eq!(s.by_entry(&q.entry_id()).unwrap().id, q.id);
    assert!(q.is_enabled);
}
#[test]
fn an_edit_is_stored_under_the_same_identity() {
    let (_dir, mut s) = store();
    let q = s.add(&to("GitHub", "https://github.com")).unwrap();
    s.update(&Quicklink { id: q.id, ..to("GitHub Issues", "https://github.com/issues") }).unwrap();
    let now = s.get(q.id).unwrap();
    assert_eq!((now.name.as_str(), now.link.as_str()), ("GitHub Issues", "https://github.com/issues"));
}
#[test]
fn hiding_and_disabling_are_stored_and_keep_every_other_field() {
    let (_dir, mut s) = store();
    let q = s.add(&to("GitHub", "https://github.com/issues")).unwrap();
    s.set_in_root_search(q.id, false).unwrap();
    s.set_enabled(q.id, false).unwrap();
    assert_eq!(s.get(q.id), Some(&Quicklink { in_root_search: false, is_enabled: false, ..q }));
}
#[test]
fn a_duplicate_is_a_new_identity_with_a_distinct_name_and_the_same_destination_and_flag() {
    let (_dir, mut s) = store();
    let q = s.add(&to("GitHub Issues", "https://github.com/issues")).unwrap();
    s.set_enabled(q.id, false).unwrap();
    let copy = s.duplicate(q.id, NOW).unwrap();
    assert_ne!(copy.id, q.id);
    assert_eq!((copy.name.as_str(), copy.link.as_str()), ("GitHub Issues Copy", "https://github.com/issues"));
    assert!(!copy.is_enabled);
    assert_eq!(s.duplicate(q.id, NOW).unwrap().name, "GitHub Issues Copy 2");
}
#[test]
fn removing_drops_only_that_row() {
    let (_dir, mut s) = store();
    let q = s.add(&to("GitHub", "https://github.com")).unwrap();
    let copy = s.duplicate(q.id, NOW).unwrap();
    s.remove(copy.id).unwrap();
    assert_eq!(names(&s), ["GitHub"]);
}
#[test]
fn an_invalid_quicklink_is_rejected() {
    let (_dir, mut s) = store();
    let cases = [
        (to("", "https://x.com"), QuicklinkError::EmptyName),
        (to("Name", ""), QuicklinkError::EmptyLink),
        (to("Name", "not a url"), QuicklinkError::UnresolvableLink),
        (to("Na\0me", "https://x.com"), QuicklinkError::InvalidCharacter),
    ];
    for (draft, error) in cases {
        assert_eq!(s.add(&draft), Err(error));
    }
}
#[test]
fn a_templated_link_is_accepted_since_its_destination_is_known_only_once_expanded() {
    let (_dir, mut s) = store();
    s.add(&to("Search", "https://x.com/?q={argument}")).unwrap();
    assert_eq!(s.all().len(), 1);
}
#[test]
fn a_duplicate_name_is_rejected_ignoring_case() {
    let (_dir, mut s) = store();
    s.add(&to("Search", "https://x.com/?q={argument}")).unwrap();
    assert_eq!(s.add(&to("search", "https://other.com")), Err(QuicklinkError::DuplicateName));
}
#[test]
fn an_edit_does_not_collide_with_its_own_name_and_is_trimmed() {
    let (_dir, mut s) = store();
    let q = s.add(&link("Search")).unwrap();
    s.update(&Quicklink { name: "  Search  ".into(), ..q }).unwrap();
    assert_eq!(names(&s), ["Search"]);
}

fn pinning() -> (TempDir, QuicklinkStore) {
    let (dir, mut s) = store();
    for name in ["Alpha", "Bravo", "Charlie"] {
        s.add(&link(name)).unwrap();
    }
    (dir, s)
}
#[test]
fn a_pin_lifts_the_row_and_a_second_joins_below_the_first() {
    let (_dir, mut s) = pinning();
    assert_eq!(names(&s), ["Alpha", "Bravo", "Charlie"]);
    let (alpha, charlie) = (s.all()[0].id, s.all()[2].id);
    s.toggle_pinned(charlie, 1.0).unwrap();
    assert_eq!(names(&s), ["Charlie", "Alpha", "Bravo"]);
    s.toggle_pinned(alpha, 2.0).unwrap();
    assert_eq!(names(&s), ["Charlie", "Alpha", "Bravo"]);
}
#[test]
fn editing_a_pinned_row_keeps_its_place_and_unpinning_drops_it_back() {
    let (_dir, mut s) = pinning();
    let (alpha, charlie) = (s.all()[0].id, s.all()[2].id);
    s.toggle_pinned(charlie, 1.0).unwrap();
    s.toggle_pinned(alpha, 2.0).unwrap();
    let renamed = Quicklink { name: "Charlie Renamed".into(), ..s.get(charlie).unwrap().clone() };
    s.update(&renamed).unwrap();
    assert_eq!(names(&s), ["Charlie Renamed", "Alpha", "Bravo"]);
    s.toggle_pinned(charlie, 3.0).unwrap();
    assert_eq!(names(&s), ["Alpha", "Bravo", "Charlie Renamed"]);
}

#[test]
fn every_field_survives_a_close_and_reopen() {
    let (dir, mut s) = store();
    let draft = Quicklink {
        icon: Some("folder".into()),
        open_with: Some("c:\\windows\\explorer.exe".into()),
        created_at: Some(5.5),
        ..to("Downloads", "~/Downloads")
    };
    let id = s.add(&draft).unwrap().id;
    s.toggle_pinned(id, NOW).unwrap();
    s.set_enabled(id, false).unwrap();
    drop(s);
    let s = again(&dir);
    assert!(s.is_available());
    assert_eq!(s.all(), [Quicklink { pinned_at: Some(NOW), is_enabled: false, ..draft }]);
}
/// The column order that is bound must match the one that is read, whatever order the table has.
#[test]
fn a_database_written_elsewhere_reads_column_by_column() {
    let dir = tempfile::tempdir().unwrap();
    let id = uuid::Uuid::new_v4();
    execute(
        &dir,
        &format!(
            "CREATE TABLE quicklinks(
               id TEXT PRIMARY KEY NOT NULL, name TEXT NOT NULL, link TEXT NOT NULL,
               open_with TEXT, icon TEXT, in_root_search INTEGER NOT NULL DEFAULT 1,
               pinned_at REAL, created_at REAL NOT NULL, is_enabled INTEGER NOT NULL DEFAULT 1);
             INSERT INTO quicklinks(id, name, link, open_with, icon, in_root_search, created_at)
               VALUES('{}', 'Jira', 'https://jira.example.com', NULL, 'ticket', 0, 1000);",
            id.to_string().to_uppercase()
        ),
    );
    let expected = Quicklink {
        id,
        icon: Some("ticket".into()),
        in_root_search: false,
        created_at: Some(1000.0),
        ..to("Jira", "https://jira.example.com")
    };
    assert_eq!(again(&dir).all(), [expected]);
}
#[test]
fn an_unreadable_database_is_reported_and_left_exactly_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let garbage = b"this is definitely not a database";
    std::fs::write(database(&dir), garbage).unwrap();
    let mut s = QuicklinkStore::new(dir.path());
    assert!(!s.is_available() && s.all().is_empty());
    assert_eq!(std::fs::read(database(&dir)).unwrap(), garbage);
    assert_eq!(s.add(&link("Anything")), Err(QuicklinkError::StorageUnavailable));
}
#[test]
fn a_failed_query_keeps_the_last_library_unavailable_until_it_can_be_read_again() {
    let (dir, mut s) = store();
    let kept = s.add(&Quicklink { created_at: Some(1000.0), ..link("Kept") }).unwrap();
    execute(&dir, "ALTER TABLE quicklinks RENAME TO offline");
    s.load();
    assert!(!s.is_available());
    assert_eq!(s.all(), [kept.clone()]);

    execute(&dir, "UPDATE offline SET link = 'https://example.com/new'; ALTER TABLE offline RENAME TO quicklinks");
    let gone = Err(QuicklinkError::StorageUnavailable);
    assert_eq!(s.remove(kept.id), gone);
    assert_eq!(s.toggle_pinned(kept.id, NOW), gone);
    assert_eq!(s.set_enabled(kept.id, false), gone);
    assert_eq!(s.set_in_root_search(kept.id, false), gone);
    assert_eq!(s.all(), [kept.clone()]);

    s.load();
    assert!(s.is_available());
    assert_eq!(s.all(), [Quicklink { link: "https://example.com/new".into(), ..kept }]);
}
#[test]
fn a_malformed_id_makes_the_library_unavailable() {
    let (dir, mut s) = store();
    s.add(&link("Kept")).unwrap();
    execute(&dir, "UPDATE quicklinks SET id = 'invalid'");
    assert!(!again(&dir).is_available());
}
const REJECT: &str = "CREATE TRIGGER reject AFTER INSERT ON quicklinks WHEN NEW.name = 'Rejected'
    BEGIN SELECT RAISE(ABORT, 'rejected'); END;";
#[test]
fn an_import_whose_write_fails_changes_nothing_in_memory_or_on_disk() {
    let (dir, mut s) = store();
    s.add(&link("Kept")).unwrap();
    let before = s.revision;
    execute(&dir, REJECT);
    assert_eq!(s.replace(&[link("Imported"), link("Rejected")]), 0);
    assert_eq!((names(&s), s.revision), (vec!["Kept"], before));
    assert_eq!(names(&again(&dir)), ["Kept"]);
    // A clean one afterwards replaces the library once, and leaves a taken name out.
    assert_eq!(s.replace(&[link("One"), link("Two"), link("one")]), 2);
    assert_eq!((names(&s), s.revision), (vec!["One", "Two"], before + 1));
}
#[test]
fn an_append_skips_a_taken_name_keeps_the_library_and_publishes_once() {
    let (_dir, mut s) = store();
    s.replace(&[link("One"), link("Two")]);
    let before = s.revision;
    assert_eq!(s.append(&[link("Three"), link("Two")]).iter().map(|q| &q.name).collect::<Vec<_>>(), ["Three"]);
    assert_eq!((names(&s), s.revision), (vec!["One", "Three", "Two"], before + 1));
}

// ---- Files

#[test]
fn every_field_survives_an_export_and_import() {
    let all = [Quicklink { created_at: Some(500.0), ..to("GitHub", "https://github.com") }, Quicklink {
        open_with: Some("com.apple.finder".into()),
        icon: Some("folder".into()),
        is_enabled: false,
        in_root_search: false,
        pinned_at: Some(500.0),
        created_at: Some(500.0),
        ..to("Pinned", "~/Downloads")
    }];
    let text = archive::encode(&all);
    assert!(text.contains("\"createdAt\": \"1970-01-01T00:08:20Z\""), "{text}");
    assert_eq!(archive::decode(&text).unwrap(), all);
}
#[test]
fn a_merge_imports_only_the_new_quicklink_under_a_fresh_identity_and_counts_the_rest() {
    let existing = [to("GitHub", "https://github.com"), to("Downloads", "~/Downloads")];
    let incoming = [
        to("github", "https://elsewhere.com"),
        to("Repos", "https://github.com"),
        to("Jira", "https://jira.example.com"),
        to("Jira Two", "https://jira.example.com"),
    ];
    let merged = archive::merge(&incoming, &existing, NOW);
    assert_eq!((merged.additions.len(), merged.skipped), (1, 3));
    assert_eq!((merged.additions[0].name.as_str(), merged.additions[0].created_at), ("Jira", Some(NOW)));
    assert_ne!(merged.additions[0].id, incoming[2].id);
    let again = archive::merge(&existing, &existing, NOW);
    assert!(again.additions.is_empty() && again.skipped == 2);
}
#[test]
fn a_hand_written_archive_decodes_with_its_defaults() {
    let text = r#"{ "version": 1, "quicklinks": [ { "name": "Staging", "link": "https://staging.example.com" } ] }"#;
    let first = &archive::decode(text).unwrap()[0];
    assert_eq!(first.name, "Staging");
    assert!(first.is_enabled && first.in_root_search && first.pinned_at.is_none());
    assert_eq!(archive::decode(r#"[{ "name": "A", "link": "https://a.example.com" }]"#).unwrap().len(), 1);
}
#[test]
fn an_unrelated_or_empty_archive_is_rejected() {
    assert_eq!(archive::decode("{}"), Err(ArchiveError::Unreadable));
    assert_eq!(archive::decode(r#"{"version":1,"quicklinks":[]}"#), Err(ArchiveError::Empty));
}

// ---- Raycast

fn raycast_export() -> Vec<Quicklink> {
    let export = json!({
        "schemaVersion": 1,
        "openWithPlatforms": [{ "id": "plat-1", "macos": "/Applications/Chrome.app" }],
        "quicklinks": [
            { "name": " Search ", "link": " https://google.com/search?q={Query} ", "createdAt": "2026-06-03T14:32:00Z" },
            { "name": "Dash", "link": "https://kapeli.com", "openWith": "/Applications/Chrome.app" },
            { "name": "Via platform", "link": "https://via.example", "openWith": "plat-1" },
            { "name": "Anna", "link": "https://annas-archive.org/search?q={query}" },
            { "name": "Named", "link": "https://x.com?q={argument name=\"Keyword\"}" },
            { "name": "  ", "link": "https://skip.example" },
            { "name": "No link" },
            { "name": "Missing Text" }
        ]
    });
    raycast::parse(&export, |path| (path == "/Applications/Chrome.app").then(|| "com.google.Chrome".into()))
}
#[test]
fn an_empty_or_unrecognized_container_imports_nothing() {
    assert!(raycast::parse(&json!({ "quicklinks": [] }), |_| None).is_empty());
    assert!(raycast::parse(&json!({ "foo": 1 }), |_| None).is_empty());
}
#[test]
fn valid_entries_import_in_source_order_with_their_apps_and_dates() {
    let all = raycast_export();
    assert_eq!(all.iter().map(|q| q.name.as_str()).collect::<Vec<_>>(), ["Search", "Dash", "Via platform", "Anna", "Named"]);
    assert_eq!(all[0].link, "https://google.com/search?q={argument}");
    assert_eq!(all[3].link, "https://annas-archive.org/search?q={argument}");
    assert_eq!(all[4].link, r#"https://x.com?q={argument name="Keyword"}"#);
    assert_eq!(all[1].open_with.as_deref(), Some("com.google.Chrome"));
    assert_eq!(all[2].open_with.as_deref(), Some("com.google.Chrome"));
    assert_eq!(all[0].created_at, Some(1_780_497_120.0));
}
#[test]
fn a_bare_array_still_parses() {
    let all = raycast::parse(&json!([{ "name": "Bare", "link": "https://bare.example" }]), |_| None);
    assert_eq!(all[0].name, "Bare");
}
#[test]
fn a_parameter_named_query_is_not_rewritten_as_the_token() {
    let text = r#"https://x.com?q={argument name="query"}"#;
    assert_eq!(raycast::rewritten(text), text);
}
