//! `SettingsFileTests`, `LauncherSettingsFileTests` and `WindowFileTests`. What needs a file on disk is in the app's own.

use ajar_core::files::is_folder_path;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding, HotKeys, KeyNames, KeyShortcut, Modifiers};
use ajar_core::launcher::stores::{Aliases, Visibility};
use ajar_core::launcher::{CommandId, Kind, WindowCommand};
use ajar_core::settings::{Defaults, Key};
use ajar_core::settings_file::{self as file, FileKey, Held, Issue, Rule, Stores};
use ajar_core::window_management::layouts::{Display, Entry, LayoutStore, Nudge, WindowLayout};
use ajar_core::window_management::rooms::layout::{Cell, RoomLayout};
use ajar_core::window_management::rooms::{Room, RoomStore, RoomWindow};
use ajar_core::window_management::sizes::{CustomWindowSize, Dimension, Offset, Position, SizeStore, Unit};
use ajar_core::window_management::Rect;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

// ---- Keys and values

#[test]
fn each_key_has_one_section_and_one_name() {
    let mut runs: Vec<&str> = vec![];
    for key in FileKey::ALL {
        assert_eq!(key.path().split('.').count(), 2, "{}", key.path());
        assert!(!key.section().is_empty() && !key.name().is_empty());
        assert_eq!(FileKey::from_path(key.path()), Some(*key));
        if runs.last() != Some(&key.section()) {
            runs.push(key.section());
        }
    }
    // Each section in one run, in the order of the sidebar.
    let sections = [
        "general",
        "appearance",
        "hyperKey",
        "calculator",
        "search",
        "applications",
        "systemSettings",
        "systemActions",
        "commands",
        "quicklinks",
        "appleShortcuts",
        "ai",
        "quickActions",
        "dictation",
        "fileSearch",
        "notes",
        "snippets",
        "navigation",
        "windowManagement",
        "clipboard",
        "emoji",
        "calendar",
    ];
    assert_eq!(runs, sections);
}

#[test]
fn capability_grants_have_no_key() {
    for path in [
        "snippets.enabled",
        "calendar.enabled",
        "calendar.autoJoinMeetings",
        "calendar.cameraPreview",
        "quickActions.enabled",
        "ai.mcpEnabled",
        "mcp.enabled",
        "clipboard.textSearchEnabled",
        "dictation.enabled",
        "extensions.enabled",
        "general.allowedDeepLinks",
        "general.settingsFile",
    ] {
        assert_eq!(FileKey::from_path(path), None, "{path}");
    }
    let consents = [
        Key::SnippetsEnabled,
        Key::CalendarEnabled,
        Key::AutoJoinMeetings,
        Key::CameraPreview,
        Key::QuickActionsEnabled,
        Key::McpEnabled,
        Key::ClipboardTextSearchEnabled,
        Key::DictationEnabled,
        Key::ExtensionsEnabled,
        Key::AllowedDeepLinks,
        Key::SettingsFileEnabled,
        Key::FolderSyncEnabled,
        Key::FolderSyncPath,
        Key::AiConnections,
        Key::McpServers,
        Key::WeatherPlace,
        Key::PalettePosition,
    ];
    for key in FileKey::ALL.iter().filter_map(|k| k.rule().setting()) {
        assert!(!consents.contains(&key), "{}", key.raw());
    }
}

#[test]
fn every_default_reads_back_as_itself() {
    let d = Defaults::default();
    for key in FileKey::ALL.iter().filter(|k| k.rule().setting().is_some()) {
        let spelled = key.rule().read(&d);
        assert!(key.rule().accept(&spelled, "C:/Users/me").is_some(), "{} = {spelled}", key.path());
    }
}

#[test]
fn values_of_the_wrong_kind_are_refused() {
    let cases = [
        (FileKey::ShowInMenuBar, json!(false), Some(json!(false))),
        (FileKey::ShowInMenuBar, json!(1), None),
        (FileKey::ShowInMenuBar, json!("true"), None),
        (FileKey::PopToRootTimeout, json!(30), Some(json!(30))),
        (FileKey::PopToRootTimeout, json!(30.0), Some(json!(30))),
        (FileKey::PopToRootTimeout, json!(1.5), None),
        (FileKey::PopToRootTimeout, json!("30"), None),
        (FileKey::PopToRootTimeout, json!(999), None),
        (FileKey::AiSystemPrompt, json!("é/x"), Some(json!("é/x"))),
        (FileKey::FileSearchIgnorePatterns, json!(["a", "b"]), Some(json!(["a", "b"]))),
        (FileKey::FileSearchIgnorePatterns, json!(["a", 1]), None),
        (FileKey::AutoSwitchInputSource, Value::Null, Some(Value::Null)),
        (FileKey::AutoSwitchInputSource, json!("x"), Some(json!("x"))),
        (FileKey::AutoSwitchInputSource, json!(1), None),
        (FileKey::Appearance, json!("dark"), Some(json!("dark"))),
        (FileKey::Appearance, json!("chocolate"), None),
        (FileKey::ClipboardRetention, json!(7), Some(json!(7))),
        (FileKey::ClipboardRetention, json!("forever"), Some(json!(-1))),
        (FileKey::ClipboardRetention, json!(-1), None),
        (FileKey::HideCurrentEvent, json!(0), Some(json!(0))),
        (FileKey::MenuBarEvents, json!("today"), Some(json!(0))),
        (FileKey::MenuBarEvents, json!(0), None),
        (FileKey::WindowGap, json!(64), Some(json!(64))),
        (FileKey::WindowGap, json!(65), None),
        (FileKey::NotesFolder, json!("~/Notes"), Some(json!("~/Notes"))),
        (FileKey::NotesFolder, json!("notes"), None),
        (FileKey::CompactBarCommands, json!([]), Some(json!([]))),
        (FileKey::CompactBarCommands, json!(["command:clipboard-history", "command:clipboard-history"]), None),
        (FileKey::CompactBarCommands, json!(["command:quit"]), None),
        (FileKey::WidgetLayout, json!({ "cards": [] }), None),
    ];
    for (key, value, wanted) in cases {
        assert_eq!(key.rule().accept(&value, "C:/Users/me"), wanted, "{} = {value}", key.path());
    }
}

#[test]
fn special_values_are_written_as_words() {
    let mut d = Defaults::default();
    d.set(Key::ClipboardRetention, -1);
    d.set(Key::MenuBarEvents, 5);
    assert_eq!(FileKey::ClipboardRetention.rule().read(&d), json!("forever"));
    assert_eq!(FileKey::MenuBarEvents.rule().read(&d), json!(5));
    assert_eq!(FileKey::AutoSwitchInputSource.rule().read(&d), Value::Null);
    assert_eq!(FileKey::Language.rule().read(&d), json!("en"));
    assert!(matches!(FileKey::WidgetLayout.rule(), Rule::Widgets));
}

#[test]
fn relative_folders_are_refused() {
    for path in ["C:\\Notes", "d:/Notes", "~/Notes", "~\\Notes", "\\\\server\\share"] {
        assert!(is_folder_path(path), "{path}");
    }
    for path in ["notes", "~notes", "C:notes", ""] {
        assert!(!is_folder_path(path), "{path}");
    }
}

// ---- The text

fn values() -> BTreeMap<FileKey, Value> {
    [
        (FileKey::WindowShortcuts, json!({})),
        (FileKey::AutoSwitchInputSource, Value::Null),
        (FileKey::SearchScopes, json!(["/Applications", "~/Applications"])),
        (FileKey::ShowInMenuBar, json!(true)),
        (FileKey::AutomaticallyCheckForUpdates, json!(false)),
        (FileKey::EscapeKeyBehavior, json!("say \"hi\"\\ / é\n\t\u{1}")),
        (FileKey::FileSearchIgnorePatterns, json!([])),
        (FileKey::PopToRootTimeout, json!(5.0)),
        (FileKey::WindowGap, json!(-1.5)),
    ]
    .into()
}

#[test]
fn keys_come_in_order_with_two_spaces() {
    let expected = r#"{
  "general": {
    "showInMenuBar": true,
    "automaticallyCheckForUpdates": false,
    "popToRootSeconds": 5,
    "escapeKeyBehavior": "say \"hi\"\\ / é\n\t\u0001",
    "autoSwitchInputSource": null
  },
  "applications": {
    "searchScopes": [
      "/Applications",
      "~/Applications"
    ]
  },
  "fileSearch": {
    "ignorePatterns": []
  },
  "windowManagement": {
    "gap": -1.5,
    "shortcuts": {}
  }
}
"#;
    assert_eq!(file::render(&values()), expected);
}

#[test]
fn what_was_written_reads_back_without_issues() {
    let text = file::render(&values());
    let parsed = file::parse(text.as_bytes()).unwrap();
    assert!(parsed.issues.is_empty());
    assert_eq!(file::render(&parsed.values), text);
    assert_eq!(parsed.values.len(), values().len());
    // The mark some editors put first is no part of it.
    assert_eq!(file::parse(format!("\u{FEFF}{text}").as_bytes()).unwrap(), parsed);
}

#[test]
fn bad_json_names_the_line() {
    let Err(Issue::InvalidJson(detail)) = file::parse(b"{\n  \"general\": x\n}") else { panic!() };
    assert!(detail.contains("line 2"), "{detail}");
    assert_eq!(file::parse(b"[1]"), Err(Issue::NotAnObject(None)));
}

#[test]
fn bad_sections_and_unknown_keys_cost_no_good_one() {
    let text = br#"{"bogus": {}, "general": {"nope": 1, "showInMenuBar": false}, "notes": 3}"#;
    let parsed = file::parse(text).unwrap();
    assert_eq!(parsed.values, [(FileKey::ShowInMenuBar, json!(false))].into());
    let issues = [
        Issue::UnknownSetting("bogus".into()),
        Issue::UnknownSetting("general.nope".into()),
        Issue::NotAnObject(Some("notes".into())),
    ];
    assert_eq!(parsed.issues, issues);
}

#[test]
fn the_summary_shows_the_first_and_counts_the_rest() {
    let told = Issue::summary(&[Issue::UnknownSetting("a.b".into()), Issue::Unwritable]);
    assert_eq!(told.as_deref(), Some("settings.json: unknown setting “a.b” (+1 more)"));
    assert_eq!(Issue::summary(&[]), None);
}

// ---- The launcher's items

const APP: &str = "launcher-file-test.exe";
fn chord() -> HotKeyBinding {
    HotKeyBinding::Combo(KeyShortcut::new(0x56, Modifiers::CTRL | Modifiers::SHIFT))
}
const CHORD: &str = "ctrl+shift+key-86";
const CLIPBOARD: &str = "command:clipboard-history";

#[derive(Default)]
struct Launcher {
    d: Defaults,
    keys: HotKeys,
    names: KeyNames,
    sizes: SizeStore,
    layouts: LayoutStore,
    rooms: RoomStore,
    installed: BTreeSet<(Kind, String)>,
    held: Held,
}
impl Launcher {
    fn stores<R>(&mut self, f: impl FnOnce(&mut Stores, &mut Held) -> R) -> R {
        let mut stores = Stores {
            defaults: &mut self.d,
            keys: &mut self.keys,
            names: &self.names,
            sizes: &mut self.sizes,
            layouts: &mut self.layouts,
            rooms: &mut self.rooms,
            installed: &self.installed,
        };
        f(&mut stores, &mut self.held)
    }
    fn write(&mut self, key: FileKey, value: Value) -> Vec<Issue> {
        self.stores(|s, held| s.write(key, &value, held))
    }
    fn read(&mut self, key: FileKey) -> Value {
        self.stores(|s, held| s.read(key, held))
    }
    fn commit(&mut self) -> Vec<Issue> {
        self.stores(|s, held| s.commit(held).iter().map(|c| c.issue(&format!("{:?}", c.owner))).collect())
    }
    fn applied(&mut self) -> Vec<Issue> {
        self.stores(|s, held| {
            let all = s.apply_installed(held);
            assert!(s.commit(held).is_empty());
            all
        })
    }
    fn customized() -> Self {
        let mut l = Self::default();
        l.keys.set(&mut l.d, HotKeyAction::Command(CommandId::ClipboardHistory), Some(chord()));
        Aliases::set(&mut l.d, CLIPBOARD, "ch");
        Visibility::set_item_visible(&mut l.d, CLIPBOARD, false);
        l
    }
    fn unlisted() -> Self {
        let mut l = Self::default();
        l.keys.set(&mut l.d, HotKeyAction::App(APP.into()), Some(chord()));
        Aliases::set(&mut l.d, APP, "outside");
        Visibility::set_item_visible(&mut l.d, APP, false);
        l
    }
    /// The same once the file took its shortcut away, the one thing it was known by.
    fn unbound() -> Self {
        let mut l = Self::unlisted();
        assert!(l.write(FileKey::Applications, json!({ APP: { "shortcut": null } })).is_empty());
        assert!(l.commit().is_empty());
        l
    }
    fn waiting() -> Self {
        let mut l = Self::default();
        let record = json!({ "shortcut": CHORD, "alias": "later", "showInLauncher": true });
        assert!(l.write(FileKey::Applications, json!({ APP: record })).is_empty());
        assert!(l.write(FileKey::Applications, json!({ APP: { "showInLauncher": false } })).is_empty());
        assert!(l.commit().is_empty());
        l
    }
    fn install(&mut self, kind: Kind) {
        self.installed = [(kind, APP.to_owned())].into();
    }
    fn applied_app() -> Self {
        let mut l = Self::waiting();
        l.install(Kind::Application);
        assert!(l.applied().is_empty());
        l
    }
    fn binding(&self, action: HotKeyAction) -> Option<HotKeyBinding> {
        self.keys.get(&action)
    }
    fn app(&self) -> Option<HotKeyBinding> {
        self.binding(HotKeyAction::App(APP.into()))
    }
    fn is_visible(&self, key: &str) -> bool {
        Visibility::load(&self.d).is_item_visible(key)
    }
    fn is_still_customized(&self) {
        assert_eq!(self.binding(HotKeyAction::Command(CommandId::ClipboardHistory)), Some(chord()));
        assert_eq!(Aliases::get(&self.d, CLIPBOARD), Some("ch"));
        assert!(!self.is_visible(CLIPBOARD));
    }
}

#[test]
fn a_record_that_is_no_object_is_reported_and_changes_nothing() {
    let mut l = Launcher::customized();
    let revision = l.d.revision;
    assert_eq!(l.write(FileKey::ClipboardCommands, json!({ "clipboard-history": CHORD })).len(), 1);
    l.is_still_customized();
    assert_eq!(l.d.revision, revision);
}

#[test]
fn wrong_fields_are_reported_and_change_nothing() {
    let mut l = Launcher::customized();
    let record = json!({ "shortcut": 5, "alias": true, "showInLauncher": "no" });
    assert_eq!(l.write(FileKey::ClipboardCommands, json!({ "clipboard-history": record })).len(), 3);
    assert!(l.commit().is_empty());
    l.is_still_customized();
}

#[test]
fn a_partial_edit_changes_only_its_field() {
    let mut l = Launcher::customized();
    assert!(l.write(FileKey::ClipboardCommands, json!({ "clipboard-history": { "alias": "history" } })).is_empty());
    assert_eq!(l.binding(HotKeyAction::Command(CommandId::ClipboardHistory)), Some(chord()));
    assert_eq!(Aliases::get(&l.d, CLIPBOARD), Some("history"));
}

#[test]
fn deleting_a_commands_record_restores_its_defaults() {
    let mut l = Launcher::customized();
    assert!(l.write(FileKey::ClipboardCommands, json!({})).is_empty());
    assert_eq!(l.binding(HotKeyAction::Command(CommandId::ClipboardHistory)), None);
    assert_eq!(Aliases::get(&l.d, CLIPBOARD), None);
    assert!(l.is_visible(CLIPBOARD));
}

#[test]
fn an_unknown_command_is_named_and_quit_takes_no_shortcut() {
    let mut l = Launcher::default();
    let told = l.write(FileKey::BuiltInCommands, json!({ "nope": {}, "quit": { "shortcut": CHORD } }));
    let told: Vec<String> = told.iter().map(Issue::message).collect();
    assert_eq!(
        told,
        [
            "“commands.builtIn”: no command in this section is called “nope”",
            "“commands.builtIn”: command “quit” can't have a shortcut"
        ]
    );
}

#[test]
fn clearing_the_last_shortcut_of_an_unlisted_app_keeps_its_record() {
    let mut l = Launcher::unbound();
    assert_eq!(l.app(), None);
    let saved = l.read(FileKey::Applications)[APP].clone();
    assert_eq!((&saved["alias"], &saved["showInLauncher"]), (&json!("outside"), &json!(false)));
}

#[test]
fn a_partial_edit_still_finds_an_unlisted_app_without_a_shortcut() {
    let mut l = Launcher::unbound();
    assert!(l.write(FileKey::Applications, json!({ APP: { "alias": "renamed" } })).is_empty());
    assert_eq!(Aliases::get(&l.d, APP), Some("renamed"));
    // And no scan brings its shortcut back.
    assert!(l.applied().is_empty());
    assert_eq!(l.app(), None);
    assert_eq!(Aliases::get(&l.d, APP), Some("renamed"));
}

#[test]
fn deleting_a_kept_record_clears_it_everywhere() {
    let mut l = Launcher::unbound();
    assert!(l.write(FileKey::Applications, json!({})).is_empty());
    assert_eq!(Aliases::get(&l.d, APP), None);
    assert!(l.is_visible(APP));
    assert_eq!(l.read(FileKey::Applications).get(APP), None);
}

#[test]
fn an_unknown_apps_record_waits_without_applying() {
    let mut l = Launcher::waiting();
    assert_eq!(l.app(), None);
    assert_eq!(Aliases::get(&l.d, APP), None);
    assert_eq!(l.read(FileKey::Applications)[APP], json!({ "shortcut": CHORD, "alias": "later", "showInLauncher": false }));
}

#[test]
fn a_malformed_waiting_record_is_reported_and_keeps_its_values() {
    let mut l = Launcher::waiting();
    let saved = l.read(FileKey::Applications);
    assert_eq!(l.write(FileKey::Applications, json!({ APP: false })).len(), 1);
    assert_eq!(l.read(FileKey::Applications), saved);
}

#[test]
fn a_waiting_record_survives_a_relaunch() {
    let mut l = Launcher::waiting();
    let saved = l.read(FileKey::Applications);
    l.held = Held::load(&l.d);
    assert_eq!(l.read(FileKey::Applications), saved);
}

#[test]
fn the_first_scan_that_finds_the_app_applies_its_record_and_no_later_one() {
    let mut l = Launcher::applied_app();
    assert_eq!(l.app(), Some(chord()));
    assert_eq!(Aliases::get(&l.d, APP), Some("later"));
    assert!(!l.is_visible(APP));
    Aliases::set(&mut l.d, APP, "edited in app");
    assert!(l.applied().is_empty());
    assert_eq!(Aliases::get(&l.d, APP), Some("edited in app"));
    // It stays in the file once its app goes.
    l.installed.clear();
    l.keys.set(&mut l.d, HotKeyAction::App(APP.into()), None);
    assert_eq!(l.read(FileKey::Applications)[APP]["alias"], "edited in app");
}

#[test]
fn a_deleted_waiting_pane_is_never_applied() {
    let mut l = Launcher::default();
    assert!(l.write(FileKey::SystemSettings, json!({ APP: { "shortcut": CHORD, "alias": "pane" } })).is_empty());
    assert!(l.write(FileKey::SystemSettings, json!({})).is_empty());
    l.install(Kind::SystemSettings);
    assert!(l.applied().is_empty());
    assert_eq!(l.binding(HotKeyAction::SettingsPane(APP.into())), None);
    assert_eq!(Aliases::get(&l.d, APP), None);
}

#[test]
fn a_shortcut_moves_between_sections_without_a_conflict() {
    let mut l = Launcher::default();
    l.keys.set(&mut l.d, HotKeyAction::Command(CommandId::ClipboardHistory), Some(chord()));
    assert!(l.write(FileKey::LauncherShortcut, json!(CHORD)).is_empty());
    assert!(l.write(FileKey::ClipboardCommands, json!({})).is_empty());
    assert!(l.commit().is_empty());
    assert_eq!(l.binding(HotKeyAction::TogglePalette), Some(chord()));
    assert_eq!(l.binding(HotKeyAction::Command(CommandId::ClipboardHistory)), None);
}

#[test]
fn a_taken_shortcut_is_reported_and_the_old_one_returns() {
    let mut l = Launcher::customized();
    let old = HotKeyBinding::Combo(KeyShortcut::new(0x20, Modifiers::ALT));
    l.keys.set(&mut l.d, HotKeyAction::TogglePalette, Some(old));
    assert!(l.write(FileKey::LauncherShortcut, json!(CHORD)).is_empty());
    let told: Vec<String> = l.commit().iter().map(Issue::message).collect();
    assert_eq!(told, [format!("“general.launcherShortcut”: App Launcher: “{CHORD}” already runs Command(ClipboardHistory)")]);
    assert_eq!(l.binding(HotKeyAction::TogglePalette), Some(old));
    let told = l.write(FileKey::LauncherShortcut, json!("v"));
    assert_eq!(told[0].message(), "“general.launcherShortcut”: App Launcher: “v” isn't a shortcut Ajar can bind");
}

// ---- Window management

#[test]
fn every_window_command_is_listed_with_its_chord_or_null() {
    let json = file::command_shortcuts_json(&[(WindowCommand::LeftHalf, "ctrl+alt+left".to_owned())].into());
    let members = json.as_object().unwrap();
    assert_eq!(members.len(), WindowCommand::ALL.len());
    assert_eq!(members.keys().next().unwrap(), WindowCommand::ALL[0].raw());
    assert_eq!((&json["left-half"], &json["right-half"]), (&json!("ctrl+alt+left"), &Value::Null));
    let (texts, problems) = file::command_shortcuts(&json).unwrap();
    assert_eq!(texts[&WindowCommand::LeftHalf].as_deref(), Some("ctrl+alt+left"));
    assert_eq!(texts[&WindowCommand::RightHalf], None);
    assert!(problems.is_empty());
}

#[test]
fn an_edited_shortcut_list_keeps_what_it_cannot_read() {
    let (texts, problems) = file::command_shortcuts(&json!({ "left-half": 1, "no-such-command": "cmd+k" })).unwrap();
    assert!(!texts.contains_key(&WindowCommand::LeftHalf), "a number is no chord, so the command keeps its own");
    assert_eq!(texts[&WindowCommand::RightHalf], None, "one left out is unbound");
    assert_eq!(problems.len(), 2);
    assert!(file::command_shortcuts(&json!([])).is_none());
}

#[test]
fn only_commands_with_an_alias_are_listed() {
    let json = file::command_aliases_json(&[(WindowCommand::LeftHalf, "lh".to_owned())].into());
    assert_eq!(json, json!({ "left-half": "lh" }));
    assert_eq!(file::command_aliases(&json).unwrap().0[&WindowCommand::LeftHalf].as_deref(), Some("lh"));
    let (texts, problems) = file::command_aliases(&json!({ "left-half": true })).unwrap();
    assert!(!texts.contains_key(&WindowCommand::LeftHalf));
    assert_eq!(problems.len(), 1);
}

fn reading() -> CustomWindowSize {
    CustomWindowSize {
        width: Dimension::new(60.0, Unit::Percent),
        height: Dimension::new(900.0, Unit::Points),
        anchor: Position::BottomLeft,
        offset: Offset { x: 10, y: -20 },
        ..CustomWindowSize::new("Reading")
    }
}

#[test]
fn a_size_spells_its_units_and_round_trips() {
    let size = reading();
    let json = file::size_json(&size, Some("hyper+r"), Some("rd"));
    assert_eq!((&json["width"], &json["height"]), (&json!("60%"), &json!("900pt")));
    assert_eq!(json["id"], json!(size.id.to_string()));
    let read = file::sizes(&json!([json])).unwrap();
    assert_eq!(read.records, std::slice::from_ref(&size));
    assert_eq!(read.shortcuts, [(size.id, Some("hyper+r".into()))].into());
    assert_eq!(read.aliases, [(size.id, Some("rd".into()))].into());
}

#[test]
fn a_size_keeps_fractions_of_a_percent() {
    let read = file::sizes(&json!([{ "name": "Third", "width": "33.3333%", "height": "66.6667%" }])).unwrap();
    let json = file::size_json(&read.records[0], None, None);
    assert_eq!((&json["width"], &json["height"]), (&json!("33.3333%"), &json!("66.6667%")));
}

#[test]
fn hand_written_sizes_are_read_kindly() {
    let written = json!([
        { "name": "Tall", "width": "50 %", "height": 800 },
        { "name": "Wide", "width": "wide", "height": "50%" },
        { "name": "Odd", "width": "40%", "height": "40%", "position": "middle" },
    ]);
    let read = file::sizes(&written).unwrap();
    assert_eq!(read.records[0].width, Dimension::new(50.0, Unit::Percent));
    assert_eq!(read.records[0].height, Dimension::new(800.0, Unit::Points), "a number alone is points");
    assert_eq!(read.records.iter().map(|s| &*s.name).collect::<Vec<_>>(), ["Tall", "Odd"]);
    assert!(read.shortcuts.is_empty() && read.aliases.is_empty(), "one left out keeps its value");
    assert_eq!(read.records[1].anchor, Position::Center);
    assert_eq!(read.problems.len(), 2);
    assert_eq!(file::sizes(&written).unwrap().records[0].id, read.records[0].id, "the same id at every reading");
}

fn coding() -> WindowLayout {
    let display = || Display { uuid: "37D8832A-0000".into(), name: "Built-in".into() };
    let editor = Entry {
        argument: Some("~/Code".into()),
        width: 2.0 / 3.0,
        anchor: Position::Left,
        offset: Nudge { x: 4.0, y: -2.0 },
        ..Entry::new("editor.exe", display())
    };
    let browser = Entry { width: 1.0 / 3.0, anchor: Position::Right, ..Entry::new("browser.exe", display()) };
    let frontmost = Some(browser.id);
    WindowLayout {
        icon_symbol: Some("star".into()),
        uses_preferred_gap: false,
        frontmost,
        ..WindowLayout::new("Coding", vec![editor, browser])
    }
}

#[test]
fn a_layout_round_trips_exactly() {
    let layout = coding();
    let json = file::layout_json(&layout, None, None);
    assert_eq!(json["apps"][0]["display"]["id"], "37D8832A-0000");
    let decoded = file::layouts(&json!([json])).unwrap();
    let read = &decoded.records[0];
    assert_eq!(
        (read.id, &*read.name, read.icon_symbol.as_deref(), read.uses_preferred_gap),
        (layout.id, "Coding", Some("star"), false)
    );
    assert_eq!(read.entries.iter().map(|e| &*e.app).collect::<Vec<_>>(), ["editor.exe", "browser.exe"]);
    assert_eq!(read.entries[0].width, 2.0 / 3.0);
    assert_eq!(read.entries[0].argument.as_deref(), Some("~/Code"));
    assert_eq!(read.entries[0].offset, Nudge { x: 4.0, y: -2.0 });
    assert_eq!(read.entries[1].anchor, Position::Right);
    assert_eq!(read.frontmost, Some(read.entries[1].id));
    assert_eq!(file::layouts(&json!([json])).unwrap().records, decoded.records);
    // Null takes both away.
    assert_eq!(decoded.shortcuts, [(layout.id, None)].into());
    assert_eq!(decoded.aliases, [(layout.id, None)].into());
}

#[test]
fn an_app_without_a_display_is_skipped_and_reported() {
    let read = file::layouts(&json!([{ "name": "Half", "apps": [{ "app": "a.exe" }] }])).unwrap();
    assert!(read.records[0].entries.is_empty());
    assert_eq!(read.problems.len(), 1);
}

#[test]
fn a_room_round_trips_without_what_entering_it_taught() {
    let window = RoomWindow {
        app_name: "Notes".into(),
        title: "Draft".into(),
        window: Some(42),
        unit: Rect::new(0.0, 0.0, 0.6, 1.0),
        cell: Some(Cell::new(0, 8, 0, 12)),
        ..RoomWindow::new("notes.exe")
    };
    let mut room = Room::new("Writing", vec![window]);
    room.layout = RoomLayout::Focus;
    room.layouts_by_display = [("abc".to_owned(), RoomLayout::Columns)].into();
    room.last_entered_at = Some(100.0);
    let json = file::room_json(&room, Some("ctrl+alt+w"), Some("wr"));
    assert!(json["windows"][0].get("windowID").is_none() && json.get("lastEnteredAt").is_none());
    let read = file::rooms(&json!([json])).unwrap();
    room.last_entered_at = None;
    room.windows[0].window = None;
    assert_eq!(read.records, std::slice::from_ref(&room));
    assert_eq!(read.shortcuts, [(room.id, Some("ctrl+alt+w".into()))].into());
    assert_eq!(read.aliases, [(room.id, Some("wr".into()))].into());
}

#[test]
fn an_edited_room_list_resets_an_unknown_layout_and_skips_a_nameless_room() {
    let read =
        file::rooms(&json!([{ "name": "Later", "layout": "someday", "windows": [{ "app": "a" }] }, { "windows": [] }])).unwrap();
    assert_eq!(read.records[0].layout, RoomLayout::Auto);
    assert_eq!((read.records.len(), read.problems.len()), (1, 2));
    let typed = file::rooms(&json!([{ "name": "Typed", "alias": 3 }])).unwrap();
    assert!(typed.aliases.is_empty());
    assert_eq!(typed.problems.len(), 1);
}

#[test]
fn a_size_the_file_drops_takes_its_shortcut_and_alias_along() {
    let mut l = Launcher::default();
    let size = reading();
    let json = json!([file::size_json(&size, Some(CHORD), Some("rd"))]);
    assert!(l.write(FileKey::CustomWindowSizes, json.clone()).is_empty());
    assert!(l.commit().is_empty());
    assert_eq!(l.read(FileKey::CustomWindowSizes), json);
    let twice = json!([{ "name": "A", "width": 1, "height": 1 }, { "name": "a", "width": 1, "height": 1 }]);
    let told = l.write(FileKey::CustomWindowSizes, twice);
    assert_eq!(told[0].message(), "“windowManagement.customSizes”: 1 custom sizes were skipped: a name is empty or used twice");
    assert_eq!(l.binding(HotKeyAction::CustomWindowSize(size.id)), None);
    assert_eq!(Aliases::get(&l.d, &size.entry_id()), None);
}

#[test]
fn an_edited_room_keeps_the_numbers_of_its_windows() {
    let mut l = Launcher::default();
    let mut room = Room::new("Writing", vec![RoomWindow { window: Some(42), ..RoomWindow::new("a.exe") }]);
    room.last_entered_at = Some(100.0);
    l.rooms.add(&mut l.d, &room).unwrap();
    let mut json = l.read(FileKey::WindowRooms);
    json[0]["name"] = "Prose".into();
    assert!(l.write(FileKey::WindowRooms, json).is_empty());
    let kept = &l.rooms.all()[0];
    assert_eq!((&*kept.name, kept.last_entered_at, kept.windows[0].window), ("Prose", Some(100.0), Some(42)));
}
