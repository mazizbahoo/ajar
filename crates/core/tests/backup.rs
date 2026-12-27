//! Backups: the archive, what goes into it, what stays out, and what is said about an import.

use ajar_core::backup::archive::{self, is_safe_name, Bundle, Folder, Learning, Plan};
use ajar_core::backup::report::{self, Applied, Report, SetupFeature, Summary};
use ajar_core::backup::settings::{HotkeyBackup, Libraries, SettingsBackup, CARRIED, EXCLUDED};
use ajar_core::backup::{raycast, BackupError, Category, Exclusion, Manifest};
use ajar_core::clipboard::store::ClipboardStore;
use ajar_core::clipboard::{ClipItem, ClipKind};
use ajar_core::custom_commands::CustomCommand;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding, HotKeys, KeyShortcut, ModifierKey, Modifiers};
use ajar_core::notes::Repository as Notes;
use ajar_core::quicklinks::store::QuicklinkStore;
use ajar_core::settings::{Defaults, Key, SettingsTab};
use ajar_core::snippets::{markdown, repository::Repository as Snippets};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const NOW: f64 = 1_700_000_000.0;

fn scratch() -> TempDir {
    tempfile::tempdir().unwrap()
}
fn put(path: PathBuf, content: &str) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, content).unwrap();
    path
}
fn write(root: &Path, plan: &Plan) -> Result<archive::Written, BackupError> {
    archive::write(plan, &root.join("out.ajar"), NOW)
}
fn open(root: &Path) -> Bundle {
    Bundle::open(&root.join("out.ajar"), root).unwrap()
}
fn folder(path: PathBuf) -> Option<Folder> {
    Some(Folder { path, may_be_missing: false })
}
fn names(all: Vec<(String, String)>) -> Vec<String> {
    all.into_iter().map(|d| d.0).collect()
}
/// An archive made by hand.
fn zipped(root: &Path, entries: &[(&str, &str)]) -> PathBuf {
    let path = root.join("made.ajar");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for (name, content) in entries {
        zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}
fn manifest(format: i64) -> String {
    json!({ "format": format, "appVersion": "1", "createdAt": NOW, "counts": {} }).to_string()
}

// ---- The archive

#[test]
fn an_archive_keeps_contents_and_manifest() {
    let root = scratch();
    let png: Vec<u8> = (0..200_000).map(|i| (i % 251) as u8).collect();
    let mut store = ClipboardStore::new(root.path(), f64::INFINITY);
    store.open();
    let blob = store.new_blob();
    std::fs::create_dir_all(blob.parent().unwrap()).unwrap();
    std::fs::write(&blob, &png).unwrap();
    let clip = ClipItem::image(&blob.to_string_lossy(), 10.0, Some("Paint.exe"));
    ClipboardStore::import(store.path(), None, [clip]).unwrap();
    put(root.path().join("notes/Café — notes.md"), "héllo\nwörld");
    put(root.path().join("snippets/empty.md"), "");
    let plan = Plan {
        version: "1.2.3".into(),
        clipboard: Some(store.path().to_owned()),
        notes: folder(root.path().join("notes")),
        snippets: folder(root.path().join("snippets")),
        learning: vec![(Learning::Emoji, "[1]".into())],
        learned: 1,
        ..Plan::default()
    };
    let written = write(root.path(), &plan).unwrap();
    let bundle = open(root.path());
    assert_eq!(bundle.manifest, written.manifest);
    let counts = [(Category::Clipboard, 1), (Category::Snippets, 1), (Category::Notes, 1), (Category::Learning, 1)];
    assert_eq!(bundle.manifest.counts, counts.into());
    assert_eq!(bundle.categories(), counts.map(|c| c.0).into());
    assert_eq!(bundle.documents(Category::Notes), [("Café — notes.md".to_owned(), "héllo\nwörld".to_owned())]);
    assert_eq!(bundle.documents(Category::Snippets), [("empty.md".to_owned(), String::new())]);
    assert_eq!((bundle.learning(Learning::Emoji).as_deref(), bundle.learning(Learning::Ranking)), (Some("[1]"), None));
    let item = bundle.clip_items().next().unwrap();
    assert_eq!(std::fs::read(item.image_path.unwrap()).unwrap(), png);
    assert_eq!((item.kind, item.created_at, item.source.as_deref()), (ClipKind::Image, 10.0, Some("Paint.exe")));
    // Where the picture lay is nobody's business.
    let lines = std::fs::read_to_string(bundle.root().join("clipboard/items.jsonl")).unwrap();
    assert!(!lines.contains(&*root.path().to_string_lossy()));

    let unpacked = bundle.root().to_owned();
    assert!(unpacked.exists());
    drop(bundle);
    assert!(!unpacked.exists());
}
#[test]
fn names_that_lead_elsewhere_are_refused() {
    for name in ["", ".", "..", "../outside.md", "notes/inside.md", "notes:inside.md", "notes\\inside.md", "a\0b"] {
        assert!(!is_safe_name(name), "{name:?}");
    }
    assert!(is_safe_name("a..b.md"));
}
#[test]
fn each_clip_is_one_line_whatever_is_in_it() {
    let root = scratch();
    let mut store = ClipboardStore::new(root.path(), f64::INFINITY);
    store.open();
    let items = [
        ClipItem::text("one\ntwo\nthree", 10.0, Some("chrome.exe")),
        ClipItem { pinned_at: Some(25.5), ..ClipItem::text("carriage\r\nreturn", 20.25, None) },
    ];
    ClipboardStore::import(store.path(), None, items.clone()).unwrap();
    write(root.path(), &Plan { clipboard: Some(store.path().to_owned()), ..Plan::default() }).unwrap();
    let bundle = open(root.path());
    let mut back: Vec<ClipItem> = bundle.clip_items().collect();
    back.sort_by(|a, b| a.created_at.total_cmp(&b.created_at));
    let plain = |all: &[ClipItem]| all.iter().map(|i| ClipItem { id: String::new(), ..i.clone() }).collect::<Vec<_>>();
    assert_eq!(plain(&back), plain(&items));
    assert_eq!(std::fs::read_to_string(bundle.root().join("clipboard/items.jsonl")).unwrap().lines().count(), 2);
}
#[test]
fn another_format_is_refused_and_named() {
    let root = scratch();
    for format in [Manifest::FORMAT - 1, Manifest::FORMAT + 1] {
        let file = zipped(root.path(), &[("manifest.json", &manifest(format))]);
        let error = Bundle::open(&file, root.path()).unwrap_err();
        assert_eq!(error, BackupError::OtherFormat(format));
        assert!(error.to_string().contains(&format.to_string()));
    }
    // Nothing that was refused stays behind.
    assert_eq!(std::fs::read_dir(root.path().join("backup-staging")).unwrap().count(), 0);
}
#[test]
fn garbage_and_an_archive_of_someone_else_cannot_be_read() {
    let root = scratch();
    for file in [put(root.path().join("garbage.ajar"), "not an archive"), zipped(root.path(), &[("readme.txt", "hello")])] {
        assert_eq!(Bundle::open(&file, root.path()).unwrap_err(), BackupError::Unreadable);
    }
}
#[test]
fn an_entry_cannot_land_outside() {
    let root = scratch();
    let inner = root.path().join("a/b");
    std::fs::create_dir_all(&inner).unwrap();
    let evil = [
        ("manifest.json", manifest(Manifest::FORMAT)),
        ("../escape.txt", "escaped".into()),
        ("notes/../../escape.txt", "escaped".into()),
        ("/escape.txt", "escaped".into()),
        ("C:\\escape.txt", "escaped".into()),
        ("notes/kept.md", "kept".into()),
    ];
    let file = zipped(root.path(), &evil.each_ref().map(|e| (e.0, &*e.1)));
    let bundle = Bundle::open(&file, &inner).unwrap();
    assert_eq!(names(bundle.documents(Category::Notes)), ["kept.md"]);
    let mut left = vec![inner];
    while let Some(folder) = left.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            assert!(!entry.file_name().to_string_lossy().contains("escape"));
            left.extend(entry.path().is_dir().then(|| entry.path()));
        }
    }
    assert!(!root.path().join("escape.txt").exists() && !root.path().join("a/escape.txt").exists());
}
#[test]
fn an_archive_with_a_link_is_refused() {
    let root = scratch();
    let path = root.path().join("linked.ajar");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.add_symlink("notes", root.path().to_string_lossy(), zip::write::SimpleFileOptions::default()).unwrap();
    zip.finish().unwrap();
    assert_eq!(Bundle::open(&path, root.path()).unwrap_err(), BackupError::Unreadable);
}
#[test]
fn a_failed_export_leaves_the_older_backup() {
    let root = scratch();
    let older = put(root.path().join("out.ajar"), "older");
    let plan = Plan { notes: folder(root.path().join("missing")), ..Plan::default() };
    assert!(write(root.path(), &plan).is_err());
    assert_eq!(std::fs::read_to_string(older).unwrap(), "older");
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
}

// ---- Categories

#[test]
fn every_category_says_what_it_is_and_has_its_own_place() {
    let places: HashSet<_> = Category::ALL.iter().map(|c| c.place()).collect();
    assert_eq!(places.len(), Category::ALL.len());
    for category in Category::ALL {
        assert!(!category.label().is_empty() && !category.tile().0.is_empty());
    }
    let mut sorted = Category::ALL;
    sorted.sort();
    assert_eq!(sorted, Category::ALL);
    assert!(Exclusion::ALL.iter().all(|e| !e.title().is_empty() && !e.detail().is_empty()));
}
fn full() -> SettingsBackup {
    let some = || Some(BTreeMap::new());
    let tap = HotKeyBinding::Modifier(ModifierKey::RightAlt);
    SettingsBackup {
        settings: Some(Default::default()),
        hotkeys: Some(HotkeyBackup {
            toggle_palette: Some(tap),
            custom_commands: Some([(uuid::Uuid::new_v4().to_string(), tap)].into()),
            commands: some(),
            apps: some(),
            panes: some(),
            system_actions: some(),
            window_commands: some(),
            quicklinks: some(),
            window_layouts: some(),
            window_rooms: some(),
            custom_window_sizes: some(),
        }),
        custom_commands: Some(vec![CustomCommand::new("Crafted", "echo crafted")]),
        quicklinks: Some(vec![]),
        window_layouts: Some(vec![]),
        window_rooms: Some(vec![]),
        custom_window_sizes: Some(vec![]),
        favorite_apps: Some(vec![]),
        hidden_launcher_items: Some(vec![]),
        hidden_launcher_kinds: Some(vec![]),
        launcher_aliases: Some(Default::default()),
        pinned_emoji: Some(vec![]),
    }
}
fn fields(b: &SettingsBackup) -> BTreeSet<String> {
    let v: Value = serde_json::from_slice(&b.encoded()).unwrap();
    let own = v.as_object().unwrap().keys().filter(|k| *k != "hotkeys").cloned();
    let hot = v["hotkeys"].as_object().into_iter().flatten().map(|(k, _)| format!("hotkeys.{k}"));
    own.chain(hot).collect()
}
#[test]
fn every_field_belongs_to_exactly_one_category() {
    let full = full();
    assert_eq!(fields(&full).len(), 11 + 11);
    let sliced: Vec<String> = Category::SLICES.iter().flat_map(|c| fields(&full.slice(*c).unwrap())).collect();
    assert_eq!(sliced.len(), fields(&full).len());
    assert_eq!(sliced.into_iter().collect::<BTreeSet<_>>(), fields(&full));
}
#[test]
fn what_is_filed_under_the_wrong_category_is_not_read() {
    let root = scratch();
    let full = full();
    let text = String::from_utf8(full.encoded()).unwrap();
    let manifest = manifest(Manifest::FORMAT);
    let mut entries = vec![("manifest.json", &*manifest)];
    entries.extend(Category::SLICES.iter().map(|c| (c.place(), &*text)));
    let bundle = Bundle::open(&zipped(root.path(), &entries), root.path()).unwrap();
    for category in Category::SLICES {
        let read = SettingsBackup::read(category, &bundle).unwrap();
        assert_eq!(fields(&read), fields(&full.slice(category).unwrap()));
        let commands = read.custom_commands.is_some() || read.hotkeys.is_some_and(|h| h.custom_commands.is_some());
        assert_eq!(commands, category == Category::CustomCommands);
    }
}

// ---- Putting it together

#[test]
fn a_quicklink_library_that_cannot_be_read_replaces_nothing() {
    let root = scratch();
    put(root.path().join("quicklinks.sqlite3"), "broken");
    let store = QuicklinkStore::new(root.path());
    assert!(!store.is_available());
    let mut backup = SettingsBackup::default();
    assert_eq!(backup.gather_quicklinks(&store), Err(BackupError::QuicklinksUnavailable));
    assert_eq!(backup.quicklinks, None);
}
#[test]
fn an_empty_quicklink_library_is_still_a_replacement() {
    let (root, own) = (scratch(), scratch());
    let mut backup = SettingsBackup::default();
    backup.gather_quicklinks(&QuicklinkStore::new(own.path())).unwrap();
    let slice = backup.slice(Category::Quicklinks).unwrap();
    let files = [(Category::Quicklinks, (slice.encoded(), slice.content_count()))].into();
    let written = write(root.path(), &Plan { files, ..Plan::default() }).unwrap();
    assert_eq!(written.manifest.counts, [(Category::Quicklinks, 0)].into());
    assert_eq!(SettingsBackup::read(Category::Quicklinks, &open(root.path())).unwrap().quicklinks, Some(vec![]));
}
#[test]
fn only_visible_files_go_in_and_come_back_as_notes_and_snippets() {
    let root = scratch();
    let library = root.path().join("library");
    put(library.join("Folder.md/private.txt"), "unrelated");
    put(library.join(".hidden.md"), "hidden");
    put(library.join("Visible.md"), "lowercase");
    put(library.join("Upper.MD"), "uppercase");
    put(library.join("other.txt"), "no document");
    #[allow(unused_mut)]
    let mut expected = vec!["Upper.MD", "Visible.md"];
    #[cfg(unix)]
    {
        let target = put(root.path().join("target.txt"), "linked");
        std::os::unix::fs::symlink(target, library.join("Linked.Md")).unwrap();
        std::os::unix::fs::symlink(library.join("Folder.md"), library.join("Alias.md")).unwrap();
        expected.insert(0, "Linked.Md");
    }
    let plan = Plan { notes: folder(library.clone()), snippets: folder(library), ..Plan::default() };
    write(root.path(), &plan).unwrap();
    let bundle = open(root.path());
    for category in [Category::Notes, Category::Snippets] {
        assert_eq!(names(bundle.documents(category)), expected);
        assert_eq!(bundle.manifest.counts[&category], expected.len());
    }
    let title = |name: &str| Path::new(name).file_stem().unwrap().to_string_lossy().into_owned();
    let notes = Notes::new(root.path().join("restored"), |_| Ok(()));
    let mut incoming: Vec<_> = bundle.documents(Category::Notes).into_iter().map(|(n, s)| (title(&n), s)).collect();
    incoming.push(("..".into(), "no name for a file".into()));
    assert_eq!(notes.import(&incoming).unwrap(), expected.len());
    assert_eq!(notes.load("Upper.md").unwrap().source, "uppercase");
    // Beside what is there, never over it.
    assert_eq!(notes.import(&incoming[..1]).unwrap(), 1);
    assert_eq!(notes.list().unwrap().len(), expected.len() + 1);

    let snippets = Snippets::new(&root.path().join("snippets"));
    let parsed: Vec<_> = bundle.documents(Category::Snippets).iter().filter_map(|(n, s)| markdown::parse(s, Path::new(n)).ok()).collect();
    assert_eq!(snippets.import(&parsed).unwrap().len(), expected.len());
    assert_eq!(snippets.import(&parsed).unwrap().len(), 0);
}
#[test]
fn a_folder_that_cannot_be_read_fails_the_export() {
    let root = scratch();
    let file = put(root.path().join("not-a-folder"), "");
    for path in [file, root.path().join("missing")] {
        assert!(matches!(write(root.path(), &Plan { notes: folder(path), ..Plan::default() }), Err(BackupError::Folder(..))));
        assert!(!root.path().join("out.ajar").exists());
    }
}
#[test]
fn a_broken_history_fails_the_export() {
    let root = scratch();
    let database = put(root.path().join("broken.sqlite3"), "broken");
    let failed = write(root.path(), &Plan { clipboard: Some(database), ..Plan::default() });
    assert_eq!(failed, Err(BackupError::ClipboardUnavailable));
    assert!(!root.path().join("out.ajar").exists());
}
#[test]
fn what_was_never_used_goes_in_as_empty() {
    let root = scratch();
    let usual = |name: &str| Some(Folder { path: root.path().join(name), may_be_missing: true });
    std::fs::create_dir(root.path().join("Snippets")).unwrap();
    let clipboard = Some(root.path().join("clipboard.sqlite3"));
    let plan = Plan { notes: usual("Notes"), snippets: usual("Snippets"), clipboard, ..Plan::default() };
    let written = write(root.path(), &plan).unwrap();
    assert_eq!(written.manifest.counts, [(Category::Clipboard, 0), (Category::Snippets, 0), (Category::Notes, 0)].into());
    assert!(!root.path().join("Notes").exists());
    assert!(!root.path().join("clipboard.sqlite3").exists());
}
#[test]
fn clips_without_their_file_are_counted() {
    for kinds in [&[ClipKind::File][..], &[ClipKind::Image], &[ClipKind::File, ClipKind::Image]] {
        let root = scratch();
        let mut store = ClipboardStore::new(root.path(), f64::INFINITY);
        store.open();
        let kept = put(root.path().join("kept.txt"), "not exported").to_string_lossy().into_owned();
        let gone = root.path().join("missing").to_string_lossy().into_owned();
        let missing = kinds.iter().map(|k| if *k == ClipKind::File { ClipItem::file(&gone, 1.0, None) } else { ClipItem::image(&gone, 1.0, None) });
        let clips = missing.chain([ClipItem::file(&kept, 2.0, None)]);
        assert_eq!(ClipboardStore::import(store.path(), None, clips), Some(kinds.len() + 1));
        let written = write(root.path(), &Plan { clipboard: Some(store.path().to_owned()), ..Plan::default() }).unwrap();
        assert_eq!((written.unavailable, written.manifest.counts[&Category::Clipboard]), (kinds.len(), 1));
        let texts: Vec<_> = open(root.path()).clips().map(|c| c.text).collect();
        assert_eq!(texts, [Some(kept)]);
        let message = report::exported(&written);
        assert!(message.contains("unavailable") && !message.contains("image"), "{message}");
    }
}
#[test]
fn a_history_that_refuses_a_picture_takes_nothing() {
    let root = scratch();
    let mut store = ClipboardStore::new(root.path(), f64::INFINITY);
    store.open();
    let db = rusqlite::Connection::open(store.path()).unwrap();
    let refuse = "CREATE TRIGGER reject_image BEFORE INSERT ON items WHEN NEW.kind = 'image' BEGIN SELECT RAISE(ABORT, 'refused'); END";
    db.execute_batch(refuse).unwrap();
    let clip = |v: Value| v.to_string();
    let lines = [
        clip(json!({ "kind": "text", "text": "earlier", "createdAt": 1.0 })),
        clip(json!({ "kind": "image", "imageName": "reject.png", "createdAt": 1.0 })),
    ];
    let entries =
        [("manifest.json", manifest(Manifest::FORMAT)), ("clipboard/items.jsonl", lines.join("\n")), ("clipboard/images/reject.png", "png".into())];
    let bundle = Bundle::open(&zipped(root.path(), &entries.each_ref().map(|e| (e.0, &*e.1))), root.path()).unwrap();
    assert_eq!(bundle.clip_items().count(), 2);
    let count = ClipboardStore::import(store.path(), Some(store.images_dir()), bundle.clip_items());
    let mut summary = Summary::default();
    summary.record_clipboard(count);
    assert_eq!(count, None);
    store.load(NOW);
    assert!(store.items().is_empty());
    assert_eq!(std::fs::read_dir(store.images_dir()).map_or(0, Iterator::count), 0);
    let report = Report::new(&summary);
    assert_eq!(report.skipped.iter().map(|s| &*s.reason).collect::<Vec<_>>(), ["Couldn’t import Clipboard History."]);
    assert_eq!(report.message, report::nothing_imported());
}

// ---- Settings

fn chord(key: u8) -> HotKeyBinding {
    HotKeyBinding::Combo(KeyShortcut::new(key as u16, Modifiers::CTRL | Modifiers::ALT))
}
#[test]
fn settings_and_shortcuts_go_there_and_back() {
    let mut d = Defaults::default();
    d.set(Key::EmojiGridColumns, 6);
    d.set(Key::SnippetsEnabled, true);
    let mut keys = HotKeys::load(&d);
    let id = uuid::Uuid::new_v4();
    let bound = [
        (HotKeyAction::TogglePalette, chord(b'A')),
        (HotKeyAction::App("chrome".into()), chord(b'B')),
        (HotKeyAction::Quicklink(id), chord(b'C')),
    ];
    for (action, binding) in &bound {
        keys.set(&mut d, action.clone(), Some(*binding));
    }
    let all = Libraries { commands: &[], sizes: &[], layouts: &[], rooms: &[], pinned_emoji: &["🎉".into()] };
    let backup = SettingsBackup::gather(&d, &keys, &all, "/home");
    let back: SettingsBackup = serde_json::from_slice(&backup.encoded()).unwrap();
    assert_eq!(back, backup);
    let settings: BTreeMap<Key, Value> = back.settings("/home").into_iter().collect();
    assert_eq!(settings[&Key::EmojiGridColumns], 6);
    assert_eq!(settings.keys().copied().collect::<BTreeSet<_>>(), CARRIED.iter().copied().collect());
    assert_eq!(back.hotkeys.unwrap().wanted(), bound.map(|(a, b)| (Some(a), b)));
}
#[test]
fn a_value_that_makes_no_sense_and_a_setting_that_is_not_carried_are_left_out() {
    let settings = json!({
        "emojiGridColumns": 7, "interfaceSize": "huge", "compactMode": "yes", "popToRootTimeout": 7, "snippetsEnabled": true,
        "extensionsEnabled": true, "unknown": 1, "windowGap": 500, "widgetLayout": { "cards": 3 }, "language": null,
        "hyperKeyPhysicalKey": "globe", "compactBarCommands": ["command:quit"], "launcherSearchScopes": ["~/Apps", "~/Apps"],
    });
    let backup = SettingsBackup { settings: settings.as_object().cloned(), ..Default::default() };
    let kept: BTreeMap<Key, Value> = backup.settings("/home").into_iter().collect();
    assert_eq!(kept.keys().copied().collect::<Vec<_>>(), [Key::EmojiGridColumns, Key::SearchScopes]);
    assert_eq!(kept[&Key::SearchScopes].as_array().unwrap().len(), 1);
}
#[test]
fn every_setting_is_carried_or_left_out_for_a_reason() {
    let excluded: Vec<Key> = EXCLUDED.iter().map(|e| e.0).collect();
    for key in Key::ALL {
        let times = CARRIED.iter().chain(&excluded).filter(|k| *k == key).count();
        assert_eq!(times, 1, "{key:?}");
    }
    for (key, reason) in EXCLUDED {
        assert!(reason.trim().len() > key.raw().len() && reason.trim().contains(' '), "{key:?}");
    }
}
#[test]
fn what_lets_the_app_do_more_stays_out() {
    use Key::*;
    for key in [
        SnippetsEnabled, CalendarEnabled, AutoJoinMeetings, CameraPreview, QuickActionsEnabled, AllowedDeepLinks,
        ExtensionsEnabled, ExtensionDeveloperMode, SettingsFileEnabled, FolderSyncEnabled,
    ] {
        assert!(EXCLUDED.iter().any(|e| e.0 == key) && !CARRIED.contains(&key), "{key:?}");
    }
    for key in [
        FileSearchEnabled, FileSearchScopes, FileSearchIgnorePatterns, FileSearchRemovedDefaultPatterns, NotesEnabled,
        CompactBarCommands, ShowWidgetsInCompactMode, NotesRendersMarkdown, NotesShowsFormattingBar, NotesShowsInMenuBar,
        ClipboardEnabled, EmojiEnabled, EmojiGridColumns,
    ] {
        assert!(CARRIED.contains(&key), "{key:?}");
    }
}

// ---- The report

#[test]
fn an_import_names_only_what_it_touched() {
    let empty = Report::new(&Summary::default());
    assert!(empty.setup.is_empty() && empty.skipped.is_empty());
    let summary = Summary {
        applied: Applied { window_layouts: 1, window_rooms: 2, ..Default::default() },
        notes: 3,
        duplicate_snippets: 1,
        skipped: raycast::Skipped { hyper_key: true, unsupported: 2, windows: 1, ..Default::default() },
        ..Default::default()
    };
    let report = Report::new(&summary);
    use SetupFeature::{HyperKey, Pane};
    let windows = Pane(SettingsTab::WindowManagement);
    assert_eq!(report.setup, [Pane(SettingsTab::Notes), Pane(SettingsTab::Snippets), windows, HyperKey].into());
    assert_eq!(report.skipped.len(), 4);
    assert_eq!(report.skipped.iter().filter_map(|s| s.destination).collect::<Vec<_>>(), [HyperKey, windows]);
    assert_eq!(report.message, "Applied 1 window layout and 2 rooms. Imported 3 notes.");
}
#[test]
fn a_list_reads_as_a_sentence() {
    let applied = Applied { settings: 41, hotkeys: 1, favorites: 2, aliases: 1, ..Default::default() };
    let message = Report::new(&Summary { applied, ..Default::default() }).message;
    assert_eq!(message, "Applied 41 settings, 1 shortcut, 2 favorites, and 1 alias.");
}
#[test]
fn an_import_suggests_a_switch_and_never_turns_it() {
    let mut d = Defaults::default();
    let snippets = SetupFeature::Pane(SettingsTab::Snippets);
    let files = SetupFeature::Pane(SettingsTab::FileSearch);
    assert!(snippets.needs_review(&d) && !d.bool(Key::SnippetsEnabled));
    d.set(Key::SnippetsEnabled, true);
    assert!(!snippets.needs_review(&d));
    d.set(Key::FileSearchEnabled, true);
    d.set(Key::FileSearchShowInLauncher, false);
    assert!(files.needs_review(&d) && !files.needs_setup(&d));
    d.set(Key::FileSearchShowInLauncher, true);
    assert!(!files.needs_review(&d));
    assert!(SetupFeature::HyperKey.needs_review(&d));
    d.set(Key::HyperKey, "capsLock");
    assert!(!SetupFeature::HyperKey.needs_review(&d));
    let report = Report { message: String::new(), skipped: vec![], setup: [snippets, files, SetupFeature::CustomCommands].into() };
    assert_eq!(report.pending(&d), [SetupFeature::CustomCommands]);
}
#[test]
fn an_archive_that_unpacks_to_far_more_than_it_holds_is_refused() {
    use std::io::Write;
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("bomb.ajar");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
    zip.start_file("manifest.json", zip::write::SimpleFileOptions::default()).unwrap();
    let blank = vec![b' '; 1 << 20];
    (0..400).for_each(|_| zip.write_all(&blank).unwrap());
    zip.finish().unwrap();
    assert!(file.metadata().unwrap().len() < 1 << 20);
    assert!(Bundle::open(&file, root.path()).is_err());
    assert_eq!(std::fs::read_dir(root.path().join("backup-staging")).unwrap().count(), 0);
}
