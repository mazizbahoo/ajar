//! The original's CloudSyncTests, with the same inputs and results. What needs a feature's store is in the app's tests.

use ajar_core::backup::report::SetupFeature;
use ajar_core::settings::SettingsTab;
use ajar_core::settings_file::FileKey;
use ajar_core::sync::*;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::Path;

const TAG: &str = "tag";
const MINUTE: f64 = 60.0;
const TWO: f64 = 120.0;

fn joined_notes() -> Ledger {
    let mut l = Ledger::default();
    l.join([Category::Notes]);
    l
}
fn of(all: &[(&str, &str)]) -> Versions {
    all.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}
fn record(l: &mut Ledger, all: &[(&str, &str)], source: SourceId, now: f64) -> BTreeMap<String, Pending> {
    l.record(&of(all), source, now, |_| false, |_| true)
}
fn save(l: &mut Ledger, name: &str, tag: &str) {
    l.will_send(name);
    l.did_save(name, tag);
}

#[test]
fn record_names_are_stable_and_source_specific_without_revealing_the_key() {
    let name = SourceId::Notes.record_name("Groceries.md");
    assert_eq!(name, SourceId::Notes.record_name("Groceries.md"));
    assert!(!name.contains("Groceries"));
    assert_eq!(SourceId::of_record(&name), Some(SourceId::Notes));
    assert_ne!(name, SourceId::Snippets.record_name("Groceries.md"));
    assert_eq!(SourceId::of_record("extensions.unknown"), None);
}
#[test]
fn clipboard_categories_alone_require_opt_in() {
    let all: Vec<_> = Category::ALL.into_iter().filter(|c| c.is_opt_in()).collect();
    assert_eq!(all, [Category::ClipboardText, Category::ClipboardImages]);
    assert_eq!(SourceId::ClipboardText.category("k"), Some(Category::ClipboardText));
    assert_eq!(SourceId::ClipboardImages.category("k"), Some(Category::ClipboardImages));
}
#[test]
fn removing_an_item_that_never_uploaded_cancels_its_pending_save() {
    let mut l = joined_notes();
    let name = SourceId::Notes.record_name("a.md");
    assert_eq!(record(&mut l, &[("a.md", "v1")], SourceId::Notes, 0.0), [(name.clone(), Pending::Save)].into());
    assert!(record(&mut l, &[("a.md", "v1")], SourceId::Notes, MINUTE).is_empty());
    assert!(record(&mut l, &[], SourceId::Notes, MINUTE).is_empty());
    assert!(l.entry(&name).is_none());
}
#[test]
fn deleting_an_uploaded_item_queues_a_delete_until_it_is_confirmed() {
    let mut l = joined_notes();
    let name = SourceId::Notes.record_name("b.md");
    record(&mut l, &[("b.md", "v1")], SourceId::Notes, 0.0);
    save(&mut l, &name, TAG);
    assert_eq!(l.entry(&name).unwrap().pending, None);
    assert_eq!(record(&mut l, &[], SourceId::Notes, MINUTE), [(name.clone(), Pending::Delete)].into());
    l.did_delete(&name);
    assert!(l.entry(&name).is_none());
}
#[test]
fn confirming_an_older_save_keeps_the_newer_edit_pending() {
    let mut l = joined_notes();
    let name = SourceId::Notes.record_name("c.md");
    record(&mut l, &[("c.md", "v1")], SourceId::Notes, 0.0);
    l.will_send(&name);
    record(&mut l, &[("c.md", "v2")], SourceId::Notes, MINUTE);
    l.did_save(&name, TAG);
    assert_eq!(l.entry(&name).unwrap().pending, Some(Pending::Save));
}
#[test]
fn loading_sync_state_keeps_device_and_pending_edits_across_schema_changes() {
    let dir = tempfile::tempdir().unwrap();
    let name = SourceId::Notes.record_name("kept.md");
    let stored = json!({
        "deviceID": "this-mac", "devices": {}, "deferred": {}, "retiredField": [{"key": "x"}],
        "ledger": {
            "entries": {
                &name: {"source": "notes", "key": "kept.md", "modifiedAt": 0, "version": "v1", "pending": "save"},
                "retired.x": {"source": "retired", "key": "x", "modifiedAt": 0},
            },
            "joined": ["notes", "retired"], "retiredDeletes": ["retired.x"],
        },
    });
    std::fs::write(dir.path().join("state.json"), stored.to_string()).unwrap();
    let state = StateStore::open(dir.path()).state;
    assert_eq!(state.device_id, "this-mac");
    assert_eq!(state.ledger.entry(&name).unwrap().key, "kept.md");
    assert!(state.ledger.entry("retired.x").is_none());
    assert_eq!(state.ledger.joined(), &[Category::Notes].into());
    assert_eq!(state.ledger.pending(), [(name, Pending::Save)].into());
}
#[test]
fn an_empty_snapshot_does_not_delete_settings_this_pc_never_held() {
    let mut l = Ledger::default();
    l.join([Category::OtherSettings]);
    let name = SourceId::Settings.record_name("emoji.gridColumns");
    l.receive(&name, SourceId::Settings, "emoji.gridColumns", 0.0, TAG);
    l.did_apply(&name, None);
    assert!(record(&mut l, &[], SourceId::Settings, MINUTE).is_empty());
}
#[test]
fn an_excluded_setting_is_not_deleted_when_it_disappears_from_a_snapshot() {
    for uploaded in [false, true] {
        let mut l = Ledger::default();
        l.join([Category::OtherSettings]);
        let key = "emoji.skinTone";
        let name = SourceId::Settings.record_name(key);
        record(&mut l, &[(key, "v1")], SourceId::Settings, 0.0);
        if uploaded {
            save(&mut l, &name, TAG);
        }
        let before = l.entry(&name).cloned().unwrap();
        assert!(l.record(&of(&[]), SourceId::Settings, MINUTE, |_| false, |k| k != key).is_empty());
        assert_eq!(l.entry(&name), Some(&before));
    }
}
#[test]
fn a_deferred_remote_deletion_keeps_the_clip_from_uploading_again() {
    let mut l = Ledger::default();
    let id = SourceId::ClipboardText;
    let (clip, other) = (id.record_name("clip"), id.record_name("other"));
    let changes = l.record(&of(&[("clip", "v1"), ("other", "v1")]), id, 0.0, |n| n == clip, |_| true);
    assert_eq!(changes, [(other, Pending::Save)].into());
}
#[test]
fn a_deferred_remote_arrival_still_keeps_the_previously_synced_clip() {
    let mut l = Ledger::default();
    let id = SourceId::ClipboardText;
    let name = id.record_name("clip");
    record(&mut l, &[("clip", "v1")], id, MINUTE);
    save(&mut l, &name, TAG);
    assert!(l.record(&of(&[]), id, TWO, |n| n == name, |_| true).is_empty());
    assert_eq!(l.entry(&name).unwrap().version.as_deref(), Some("v1"));
}
#[test]
fn the_later_of_a_local_edit_and_remote_copy_wins() {
    let mut l = joined_notes();
    let name = SourceId::Notes.record_name("d.md");
    record(&mut l, &[("d.md", "local")], SourceId::Notes, TWO);
    assert_eq!(l.receive(&name, SourceId::Notes, "d.md", MINUTE, TAG), Incoming::KeepLocal);
    assert_eq!(l.entry(&name).unwrap().pending, Some(Pending::Save));
    assert_eq!(l.receive(&name, SourceId::Notes, "d.md", TWO + 1.0, TAG), Incoming::Apply);
    assert_eq!(l.entry(&name).unwrap().pending, None);
}
#[test]
fn a_matching_timestamp_favors_the_shared_copy_and_applying_it_does_not_echo() {
    let mut l = joined_notes();
    let name = SourceId::Notes.record_name("e.md");
    record(&mut l, &[("e.md", "local")], SourceId::Notes, MINUTE);
    assert_eq!(l.receive(&name, SourceId::Notes, "e.md", MINUTE, TAG), Incoming::Apply);
    l.did_apply(&name, Some("reread".into()));
    assert!(record(&mut l, &[("e.md", "reread")], SourceId::Notes, TWO).is_empty());
}
#[test]
fn reading_again_skips_a_known_version_and_still_compares_newer_edits() {
    let mut l = joined_notes();
    let name = SourceId::Notes.record_name("r.md");
    record(&mut l, &[("r.md", "v1")], SourceId::Notes, 0.0);
    save(&mut l, &name, "saved");
    assert_eq!(l.receive(&name, SourceId::Notes, "r.md", 0.0, "saved"), Incoming::Unchanged);
    assert_eq!(l.receive(&name, SourceId::Notes, "r.md", MINUTE, "newer"), Incoming::Apply);
    record(&mut l, &[("r.md", "v2")], SourceId::Notes, TWO);
    assert_eq!(l.receive(&name, SourceId::Notes, "r.md", MINUTE, "newer"), Incoming::KeepLocal);
}
#[test]
fn a_remote_delete_keeps_an_unsynced_edit_and_applies_once_the_item_is_settled() {
    let mut l = joined_notes();
    let name = SourceId::Notes.record_name("f.md");
    record(&mut l, &[("f.md", "v1")], SourceId::Notes, MINUTE);
    assert_eq!(l.receive_deletion(&name), Deletion::KeepLocal);
    assert_eq!(l.entry(&name).unwrap().tag, None);
    save(&mut l, &name, TAG);
    assert!(matches!(l.receive_deletion(&name), Deletion::Apply(e) if e.key == "f.md"));
}
#[test]
fn an_unknown_deletion_leaves_other_records_alone() {
    let mut l = joined_notes();
    let name = SourceId::Notes.record_name("e.md");
    record(&mut l, &[("e.md", "reread")], SourceId::Notes, 0.0);
    let before = l.entry(&name).cloned();
    assert_eq!(l.receive_deletion("notes.nothing"), Deletion::Ignore);
    assert_eq!(l.entry(&name).cloned(), before);
}
#[test]
fn forgetting_a_category_drops_its_items_and_requires_another_join() {
    let mut l = Ledger::default();
    let name = SourceId::Notes.record_name("Groceries.md");
    l.receive(&name, SourceId::Notes, "Groceries.md", 0.0, TAG);
    l.join([Category::Notes]);
    l.forget(Category::Notes);
    assert!(l.entry(&name).is_none());
    assert!(!l.is_joined(SourceId::Notes, "x.md"));
}
#[test]
fn setup_ignores_empty_settings_and_hidden_only_commands() {
    let pane = |t| Some(SetupFeature::Pane(t));
    let hidden = json!({"search-files": {"showInLauncher": false}});
    let bound = json!({"search-files": {"shortcut": "ctrl+f"}});
    assert_eq!(setup_features(FileKey::FileSearchCommands, &hidden), None);
    assert_eq!(setup_features(FileKey::FileSearchCommands, &bound), pane(SettingsTab::FileSearch));
    assert_eq!(setup_features(FileKey::EmojiCommands, &json!({"search-emoji": {"shortcut": "ctrl+e"}})), pane(SettingsTab::Emoji));
    assert_eq!(setup_features(FileKey::EmojiCommands, &json!({"search-emoji": {"alias": "globe"}})), pane(SettingsTab::Emoji));
    assert_eq!(setup_features(FileKey::WindowShortcuts, &json!({})), None);
    assert_eq!(setup_features(FileKey::WindowLayouts, &json!([])), None);
    assert_eq!(setup_features(FileKey::HyperKey, &json!("none")), None);
    assert_eq!(setup_features(FileKey::HyperKey, &json!("capsLock")), Some(SetupFeature::HyperKey));
    assert_eq!(setup_features(FileKey::WindowShortcuts, &json!({"leftHalf": "ctrl+1"})), pane(SettingsTab::WindowManagement));
    assert_eq!(setup_features(FileKey::WindowAliases, &json!({"leftHalf": "l"})), pane(SettingsTab::WindowManagement));
    assert_eq!(setup_features(FileKey::LauncherShortcut, &json!("alt+space")), None);
}
#[test]
fn deferred_changes_identify_waiting_categories() {
    let mut state = State::default();
    let name = SourceId::Notes.record_name("Work.md");
    state.deferred.insert(name, Deferred { key: "Work.md".into(), is_deletion: true });
    assert_eq!(state.waiting(), [Category::Notes].into());
    state.deferred.clear();
    assert!(state.waiting().is_empty());
}
#[test]
fn counts_distinguish_local_items_from_uploaded_items() {
    let mut l = Ledger::default();
    let name = SourceId::Notes.record_name("g.md");
    l.receive(&name, SourceId::Notes, "g.md", 0.0, TAG);
    l.did_apply(&name, Some("v1".into()));
    record(&mut l, &[("g.md", "v1"), ("h.md", "v1")], SourceId::Notes, 0.0);
    let o = l.overview();
    assert!(o.shared_sources.contains(&SourceId::Notes));
    assert_eq!(o.counts[&Category::Notes], Counts { local: 2, shared: 1 });
}
#[test]
fn what_belongs_to_one_pc_stays_there() {
    for key in FileKey::ALL.iter().filter(|k| matches!(k.name(), "enabled" | "builtInEnabled")) {
        assert_eq!(category_of(*key), None, "{key:?}");
    }
    use FileKey::*;
    for key in [Language, NotesFolder, SnippetsFolder, DictationModel, DictationMicrophone, FileSearchScopes, SearchScopes] {
        assert_eq!(category_of(key), None, "{key:?}");
    }
    assert_eq!(setting_category(LAUNCH_AT_LOGIN), Some(Category::LaunchAtLogin));
    assert_eq!(setting_category("future.key"), None);
    assert_eq!(setting_category("extensions.showInLauncher"), None);
    for key in [CustomWindowSizes, WindowLayouts, WindowRooms] {
        assert_eq!(category_of(key), Some(Category::WindowLayouts));
    }
    for key in [DictationMode, DictationPlaysSounds, DictationDestination, DictationLiveInsertion, DictationIdleRelease, DictationLanguage] {
        assert_eq!(category_of(key), Some(Category::Dictation));
    }
    assert_eq!(category_of(DictationShortcut), Some(Category::HotkeysAndAliases));
}
#[test]
fn apps_of_the_user_and_snippets_take_the_destination_pcs_folders() {
    let from = EntryKeys::new(Path::new("/Users/a/Snippets"), "C:\\Users\\Ann");
    let to = EntryKeys::new(Path::new("/Users/b/Dropbox/Snippets"), "C:\\Users\\Bo");
    let app = "c:\\users\\ann\\appdata\\local\\programs\\code\\code.exe";
    assert_eq!(from.portable("snippet:/Users/a/Snippets/greeting.md"), "snippet:greeting.md");
    let there = Path::new("/Users/b/Dropbox/Snippets").join("greeting.md");
    assert_eq!(to.local("snippet:greeting.md"), format!("snippet:{}", there.display()));
    assert_eq!(from.portable(app), "~\\appdata\\local\\programs\\code\\code.exe");
    assert_eq!(to.local(&from.portable(app)), "c:\\users\\bo\\appdata\\local\\programs\\code\\code.exe");
    for key in ["c:\\windows\\notepad.exe", "snippet:/Elsewhere/x.md", "c:\\users\\annette\\x.exe", "Microsoft.Notes_8wekyb!App", "~"] {
        assert_eq!(from.portable(key), key);
        assert_eq!(from.local(key), key);
    }
}
#[test]
fn a_name_from_elsewhere_can_only_be_a_file_right_in_the_folder() {
    for name in ["Plan.md", "Plan B (2).MD", "ä.md"] {
        assert!(is_file_name(name), "{name}");
    }
    for name in [".md", ".hidden.md", "a/b.md", "..\\b.md", "c:x.md", "x.txt", "a\0.md", "a?.md", &("a".repeat(252) + ".md")] {
        assert!(!is_file_name(name), "{name}");
    }
    assert_eq!(conflict_stem(&("ä".repeat(120) + ".md")).len(), 200);
}
#[test]
fn device_last_seen_rounds_to_the_hour() {
    assert_eq!(Device::seen(7_250.0), 7_200.0);
}
