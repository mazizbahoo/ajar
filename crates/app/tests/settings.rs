//! The Settings window: what its pages say, and what using them does.
mod common;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::launcher::stores::{Aliases, Fallback, Visibility};
use ajar_core::launcher::{CommandId, Kind};
use ajar_core::settings::Key;
use ajar_core::settings_search::{self, Target};
use common::Rig;
use serde_json::{json, Value};
use std::time::Duration;

struct Window(Rig);
impl std::ops::Deref for Window {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.0
    }
}
impl Window {
    fn at(tab: &str) -> Self {
        let w = Self(Rig::new());
        w.tell("ready", Value::Null);
        w.tell("select", json!({ "tab": tab }));
        w
    }
    fn tell(&self, intent: &str, args: Value) {
        self.app.handle("settings", &format!("settings.{intent}"), args).unwrap();
    }
    /// What the window was sent last of this kind.
    fn last(&self, event: &str) -> Value {
        let prefix = format!("{event} ");
        let all = self.shell.0.lock().unwrap();
        let found = all.iter().rev().find_map(|e| e.strip_prefix(&prefix).map(|p| serde_json::from_str(p).unwrap()));
        found.unwrap_or(Value::Null)
    }
    fn lines(&self) -> Vec<Value> {
        let page = self.last("page");
        page["groups"].as_array().unwrap().iter().flat_map(|g| g["lines"].as_array().unwrap().clone()).collect()
    }
    fn line(&self, title: &str) -> Value {
        self.lines().into_iter().find(|l| l["title"] == title).unwrap_or_else(|| panic!("no “{title}”"))
    }
    fn control(&self, title: &str, kind: &str) -> Value {
        let line = self.line(title);
        line["controls"].as_array().unwrap().iter().find(|c| c["k"] == kind).unwrap_or_else(|| panic!("no {kind} in {line}")).clone()
    }
    fn act(&self, title: &str, kind: &str, value: Value) {
        self.tell("act", json!({ "id": self.control(title, kind)["id"], "value": value }));
    }
    fn setting(&self, key: Key) -> Value {
        self.app.with(|c| c.defaults.get(key).clone())
    }
}

#[test]
fn every_page_has_what_the_search_leads_to() {
    let w = Window::at("general");
    // Some lines stand there only in one of two states, and only this model can be told a language.
    let model = ajar_core::dictation::Model::QwenSmall;
    for file in model.files() {
        let file = w._dir.path().join("Dictation").join(model.folder_name()).join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "").unwrap();
    }
    w.app.with(|c| {
        c.set_setting(Key::DictationModel, model.raw().into());
        c.set_setting(Key::DictationEnabled, true.into());
        c.set_setting(Key::CompactMode, true.into());
        c.set_setting(Key::HyperKey, "capsLock".into());
        c.set_setting(Key::FolderSyncEnabled, true.into());
        // The default model stands there once there is one, and its effort if it can think.
        c.set_setting(Key::AiConnections, json!([{ "id": "7d1c0b7e-0000-4000-8000-000000000001", "name": "Work", "provider": "openAICompatible", "baseURL": "http://localhost:1/v1", "models": ["gpt-5"], "reasoningModels": ["gpt-5"] }]));
        c.set_setting(Key::AiEnabled, true.into());
    });
    w.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.contains("Auto-switch")));
    let mut missing = vec![];
    for tab in ajar_core::settings::SETTINGS_SECTIONS.iter().flat_map(|s| s.1.iter().copied()) {
        if !w.last("way")["sections"].to_string().contains(&format!("\"slug\":\"{}\"", tab.slug())) {
            continue;
        }
        w.tell("select", json!({ "tab": tab.slug() }));
        let page = w.last("page");
        assert_eq!(page["tab"], tab.slug());
        let groups = page["groups"].as_array().unwrap();
        for e in settings_search::entries().filter(|e| e.tab == tab) {
            let mut mine = groups.iter().filter(|g| Some(g["name"].as_str().unwrap()) == e.section());
            let found = match e.target {
                Target::Page => true,
                Target::Section(_) => mine.next().is_some(),
                Target::Row(_) => mine.any(|g| g["lines"].as_array().unwrap().iter().any(|l| l["name"] == e.title)),
            };
            if !found {
                missing.push(format!("{} › {:?} › {}", tab.slug(), e.section(), e.title));
            }
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

#[test]
fn no_two_lines_or_controls_share_a_name() {
    let w = Window::at("general");
    for tab in ["general", "applications", "commands", "quicklinks", "fallbacks", "clipboard", "snippets", "file-search", "window-management", "navigation", "emoji", "folder-sync", "ai"] {
        w.tell("select", json!({ "tab": tab }));
        let mut seen = std::collections::HashSet::new();
        for l in w.lines() {
            assert!(seen.insert(l["id"].to_string()), "{tab}: {l}");
            for c in l["controls"].as_array().unwrap() {
                assert!(seen.insert(c["id"].to_string()), "{tab}: {c}");
            }
        }
    }
}

#[test]
fn nothing_is_sent_to_a_window_that_is_not_there() {
    let r = Rig::new();
    r.app.with(|c| c.set_setting(Key::AnimationsEnabled, false.into()));
    assert!(!r.events().iter().any(|e| e.starts_with("page ")));
}

#[test]
fn a_switch_is_stored_and_drawn_again() {
    let w = Window::at("general");
    assert_eq!(w.control("Show animations", "toggle")["on"], true);
    w.act("Show animations", "toggle", false.into());
    assert_eq!((w.control("Show animations", "toggle")["on"].clone(), w.setting(Key::AnimationsEnabled)), (false.into(), false.into()));
}

#[test]
fn a_page_that_has_not_changed_is_not_sent_again() {
    let w = Window::at("general");
    w.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.contains("Auto-switch")));
    w.shell.0.lock().unwrap().clear();
    w.tell("filter", json!({ "text": "" }));
    assert!(w.events().is_empty());
}

#[test]
fn a_category_switched_off_dims_its_list_but_not_its_switch() {
    let w = Window::at("applications");
    w.act("Enable Applications", "toggle", false.into());
    assert!(!w.app.with(|c| Visibility::load(&c.defaults).is_kind_enabled(Kind::Application)));
    let page = w.last("page");
    let off = |name: &str| page["groups"].as_array().unwrap().iter().filter(|g| g["name"] == name).map(|g| g["off"] == true).collect::<Vec<_>>();
    assert_eq!(off("Applications"), [false, true]);
}

#[test]
fn an_app_keeps_its_place_while_it_is_hidden_named_and_searched() {
    let w = Window::at("applications");
    let apps = |w: &Window| w.lines().into_iter().filter(|l| l["controls"].to_string().contains("\"check\"")).map(|l| l["title"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let all = apps(&w);
    assert!(all.len() > 3 && all.is_sorted_by_key(|n| n.to_lowercase()), "{all:?}");
    let name = &all[2];
    w.act(name, "check", false.into());
    w.act(name, "alias", "zz top".into());
    assert_eq!(apps(&w), all, "hidden from search, not from here");
    assert_eq!((w.control(name, "alias")["value"].clone(), w.control(name, "alias")["off"].clone()), ("zz top".into(), true.into()));
    let key = w.app.with(|c| c.index.of(Kind::Application).find(|e| e.name == *name).unwrap().preference_key().to_owned());
    assert!(w.app.with(|c| !Visibility::load(&c.defaults).is_item_visible(&key) && Aliases::get(&c.defaults, &key).as_deref() == Some("zz top")));
    w.tell("filter", json!({ "text": "zz top" }));
    assert_eq!(apps(&w)[..], [name.clone()]);
    w.tell("filter", json!({ "text": "qqqqqq" }));
    assert_eq!(w.line("No matches for “qqqqqq”.")["kind"], "note");
}

#[test]
fn a_recorder_listens_keeps_what_it_hears_and_gives_the_keys_back() {
    let w = Window::at("general");
    let action = HotKeyAction::TogglePalette;
    w.tell("record", json!({ "action": action.key() }));
    assert_eq!(w.last("recorder")["action"], action.key());
    w.tell("key", json!({ "key": 0x4B, "ctrl": true, "shift": true }));
    assert_eq!(w.last("recorder"), Value::Null);
    let kept = w.app.with(|c| c.shortcuts.keys.get(&action));
    assert_eq!(kept, Some(HotKeyBinding::Combo(KeyShortcut::new(0x4B, Modifiers::CTRL | Modifiers::SHIFT))));
    assert!(w.control("Show Launcher", "recorder")["caps"].as_array().unwrap().len() == 3);
    w.tell("clearHotkey", json!({ "action": action.key() }));
    assert_eq!(w.control("Show Launcher", "recorder")["caps"], Value::Null);
}

#[test]
fn a_shortcut_in_use_is_refused_and_says_by_whom() {
    let w = Window::at("commands");
    let taken = HotKeyBinding::Combo(KeyShortcut::new(0x4B, Modifiers::CTRL | Modifiers::SHIFT));
    w.app.with(|c| c.set_hotkey(HotKeyAction::Command(CommandId::ClipboardHistory), Some(taken)));
    w.tell("select", json!({ "tab": "general" }));
    w.tell("record", json!({ "action": HotKeyAction::TogglePalette.key() }));
    w.tell("key", json!({ "key": 0x4B, "ctrl": true, "shift": true }));
    let said = w.last("recorder");
    assert!(said["conflict"] == true && said["label"].as_str().unwrap().contains("Clipboard History"), "{said}");
    assert_ne!(w.app.with(|c| c.shortcuts.keys.get(&HotKeyAction::TogglePalette)), Some(taken));
}

#[test]
fn a_recorder_left_open_lets_go_with_its_page_and_its_window() {
    let w = Window::at("general");
    let start = || w.tell("record", json!({ "action": HotKeyAction::TogglePalette.key() }));
    start();
    w.tell("select", json!({ "tab": "emoji" }));
    assert_eq!(w.last("recorder"), Value::Null);
    w.tell("back", Value::Null);
    start();
    w.tell("blurred", Value::Null);
    assert_eq!(w.last("recorder"), Value::Null);
    start();
    w.tell("closed", Value::Null);
    assert!(!w.app.with(|c| c.shortcuts.is_paused()));
}

#[test]
fn a_result_opens_its_page_and_lights_its_line_each_time() {
    let w = Window::at("general");
    w.tell("search", json!({ "text": "column count" }));
    let first = &w.last("way")["results"][0];
    assert_eq!((first["title"].clone(), first["tab"]["slug"].clone()), ("Column Count".into(), "emoji".into()));
    w.tell("result", json!({ "index": 0 }));
    let way = w.last("way");
    assert_eq!((way["tab"].clone(), way["reveal"]["row"].clone(), way["back"].clone()), ("emoji".into(), "Column Count".into(), true.into()));
    let once = way["reveal"]["id"].clone();
    w.tell("result", json!({ "index": 0 }));
    assert_ne!(w.last("way")["reveal"]["id"], once);
}

#[test]
fn back_and_forward_walk_the_pages() {
    let w = Window::at("emoji");
    w.tell("select", json!({ "tab": "clipboard" }));
    w.tell("back", Value::Null);
    assert_eq!((w.last("page")["tab"].clone(), w.last("way")["forward"].clone()), ("emoji".into(), true.into()));
    w.tell("forward", Value::Null);
    assert_eq!(w.last("page")["tab"], "clipboard");
}

#[test]
fn changing_the_hyper_key_forgets_the_quick_press_of_the_other() {
    let w = Window::at("general");
    assert!(!w.lines().iter().any(|l| l["title"] == "Quick Press"));
    assert_eq!(w.line("Include Shift")["off"], true);
    w.act("Hyper Key", "pick", "capsLock".into());
    w.act("Quick Press", "pick", "escape".into());
    w.act("Hyper Key", "pick", "capsLock".into());
    assert_eq!(w.setting(Key::HyperKeyQuickPress), "escape");
    w.act("Hyper Key", "pick", "rightControl".into());
    assert_eq!((w.setting(Key::HyperKey), w.setting(Key::HyperKeyQuickPress)), ("rightControl".into(), "none".into()));
}

#[test]
fn the_compact_bar_is_filled_moved_and_emptied() {
    let w = Window::at("general");
    let bar = || w.app.with(|c| c.defaults.list(Key::CompactBarCommands));
    let lines = || w.last("page")["groups"].as_array().unwrap().iter().find(|g| g["name"] == "Compact Shortcuts").unwrap()["lines"].as_array().unwrap().clone();
    let press = |line: usize, label: &str| {
        let line = lines()[line].clone();
        let control = line["controls"].as_array().unwrap().iter().find(|c| c["label"] == label).unwrap().clone();
        w.tell("act", json!({ "id": control["id"] }));
    };
    let first = lines()[0]["controls"][0]["value"].clone();
    press(0, "Move Down");
    assert_eq!(bar()[1], first);
    let had = bar().len();
    press(0, "Remove");
    assert_eq!(bar().len(), had - 1);
    let add = lines().last().unwrap()["controls"][0].clone();
    let new = add["options"].as_array().unwrap().last().unwrap()["value"].clone();
    w.tell("act", json!({ "id": add["id"], "value": new }));
    assert_eq!(*bar().last().unwrap(), new);
    w.app.with(|c| c.set_setting(Key::CompactMode, false.into()));
    assert!(!w.last("page").to_string().contains("Compact Shortcuts"));
}

#[test]
fn apps_are_left_out_of_the_history_and_let_back_in() {
    let w = Window::at("clipboard");
    let add = w.lines().iter().flat_map(|l| l["controls"].as_array().unwrap().clone()).find(|c| c["title"] == "Add Application…").unwrap();
    let app = add["options"][0].clone();
    let before = w.app.with(|c| c.defaults.list(Key::ClipboardDisabledApps));
    w.tell("act", json!({ "id": add["id"], "value": app["value"] }));
    let after = w.app.with(|c| c.defaults.list(Key::ClipboardDisabledApps));
    assert_eq!((after.len(), after.last().unwrap().as_str()), (before.len() + 1, app["value"].as_str().unwrap()));
    w.act(app["title"].as_str().unwrap(), "remove", Value::Null);
    assert_eq!(w.app.with(|c| c.defaults.list(Key::ClipboardDisabledApps)), before);
}

#[test]
fn a_pattern_of_ours_goes_and_comes_back_as_ours() {
    let w = Window::at("file-search");
    w.app.with(|c| c.set_setting(Key::FileSearchEnabled, true.into()));
    let draft = || w.lines().iter().flat_map(|l| l["controls"].as_array().unwrap().clone()).find(|c| c["k"] == "draft").unwrap();
    let add = |text: &str| w.tell("act", json!({ "id": draft()["id"], "value": text }));
    w.act("node_modules", "remove", Value::Null);
    assert_eq!(w.setting(Key::FileSearchRemovedDefaultPatterns), json!(["node_modules"]));
    add(" node_modules ");
    assert_eq!((w.setting(Key::FileSearchRemovedDefaultPatterns), w.setting(Key::FileSearchIgnorePatterns)), (json!([]), json!([])));
    add("*.bak");
    add("*.bak");
    add("   ");
    assert_eq!(w.setting(Key::FileSearchIgnorePatterns), json!(["*.bak"]));
    w.act("*.bak", "remove", Value::Null);
    assert_eq!(w.setting(Key::FileSearchIgnorePatterns), json!([]));
}

#[test]
fn a_folder_that_is_gone_is_marked_and_can_be_removed() {
    let w = Window::at("applications");
    w.app.with(|c| c.set_setting(Key::SearchScopes, json!(["startMenu", "Z:\\not there"])));
    w.tell("focused", Value::Null);
    w.until(|r| Window::faint(r));
    w.act("Z:\\not there", "remove", Value::Null);
    assert!(!w.lines().iter().any(|l| l["title"] == "Z:\\not there"));
}
impl Window {
    fn faint(r: &Rig) -> bool {
        std::thread::sleep(Duration::from_millis(5));
        r.shell.0.lock().unwrap().iter().rev().find(|e| e.starts_with("page ")).is_some_and(|e| e.contains("\"faint\":true"))
    }
}

#[test]
fn a_fallback_moves_and_is_taken_out() {
    let w = Window::at("fallbacks");
    w.app.with(|c| [Key::FileSearchEnabled, Key::EmojiEnabled].map(|k| c.set_setting(k, true.into())));
    let titles = || w.lines().into_iter().map(|l| l["title"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    let before = titles();
    assert!(before.len() > 1, "{before:?}");
    let down = w.line(&before[0])["controls"][1].clone();
    w.tell("act", json!({ "id": down["id"] }));
    assert_eq!((&titles()[0], &titles()[1]), (&before[1], &before[0]));
    w.act(&before[0], "check", false.into());
    assert_eq!(w.app.with(|c| Fallback::disabled(&c.defaults).len()), 1);
}

#[test]
fn a_preset_is_applied_once_and_of_use_again_after_a_change() {
    let w = Window::at("window-management");
    assert_eq!(w.control("Shortcut preset", "button")["off"], true);
    let first = w.control("Shortcut preset", "pick")["options"][1]["value"].clone();
    w.act("Shortcut preset", "pick", first.clone());
    w.act("Shortcut preset", "button", Value::Null);
    assert_eq!(w.control("Shortcut preset", "button")["off"], true, "it is in use");
    let action = w.app.with(|c| c.shortcuts.keys.all().find(|(a, _)| matches!(a, HotKeyAction::WindowCommand(_))).unwrap().0.clone());
    w.tell("clearHotkey", json!({ "action": action.key() }));
    assert_eq!(w.control("Shortcut preset", "button")["off"], Value::Null);
}

#[test]
fn clearing_the_history_and_the_ranking_is_asked_first() {
    let w = Window::at("clipboard");
    w.act("Clear history", "button", Value::Null);
    assert_eq!(w.app.with(|c| c.dialog().unwrap().title.clone()), "Clear clipboard history?");
    let w = Window::at("general");
    assert_eq!(w.control("Learned ranking", "button")["off"], true, "nothing is learned yet");
}

#[test]
fn the_launcher_borrows_a_layout_and_gives_it_back() {
    let r = Rig::new();
    let layout = |r: &Rig| r.fake.layout.lock().unwrap().clone();
    *r.fake.layout.lock().unwrap() = "04090409".into();
    r.app.with(|c| {
        c.hide_palette(false);
        c.set_setting(Key::AutoSwitchInputSource, "04070407".into());
        c.show_palette(Default::default(), true, None);
    });
    r.until(|r| layout(r) == "04070407");
    r.app.with(|c| c.hide_palette(false));
    r.until(|r| layout(r) == "04090409");
    // A layout picked while it is up stands.
    r.app.with(|c| c.show_palette(Default::default(), true, None));
    r.until(|r| layout(r) == "04070407");
    *r.fake.layout.lock().unwrap() = "04110411".into();
    r.app.with(|c| c.hide_palette(false));
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(layout(&r), "04110411");
}

#[test]
fn starting_with_windows_is_what_windows_says() {
    let w = Window::at("general");
    let on = |w: &Window| w.control("Launch at login", "toggle")["on"] == true;
    w.act("Launch at login", "toggle", true.into());
    w.until(|r| *r.fake.at_login.lock().unwrap() && r.app.with(|c| c.defaults.bool(Key::LaunchAtLogin)));
    assert!(on(&w));
    // Switched off in Windows' own settings meanwhile.
    *w.fake.at_login.lock().unwrap() = false;
    w.tell("focused", Value::Null);
    w.until(|r| r.app.with(|c| !c.defaults.bool(Key::LaunchAtLogin)));
    assert!(!on(&w));
    // Refused: said, and the switch goes back.
    w.fake.login_is_locked.store(true, std::sync::atomic::Ordering::SeqCst);
    w.act("Launch at login", "toggle", true.into());
    w.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.contains("Access is denied.")));
    w.until(|r| r.app.with(|c| !c.defaults.bool(Key::LaunchAtLogin)));
}

#[test]
fn the_tray_icon_comes_and_goes() {
    let w = Window::at("general");
    w.act("Show in system tray", "toggle", false.into());
    w.act("Show in system tray", "toggle", true.into());
    let said: Vec<String> = w.shell.0.lock().unwrap().iter().filter(|e| e.starts_with("tray ")).cloned().collect();
    assert_eq!(said, ["tray false", "tray true"]);
}

impl Window {
    /// Something typed or chosen in the editor, and what it answers.
    fn edit(&self, what: &str, value: impl Into<Value>, finished: bool) -> Value {
        let args = json!({ "what": what, "value": value.into(), "finished": finished });
        self.app.handle("settings", "settings.edit", args).unwrap()
    }
    fn editor(&self, title: &str) -> Value {
        self.until(|_| self.last("editor")["title"] == title);
        self.last("editor")
    }
}

#[test]
fn a_custom_size_is_made_and_changed_in_its_editor() {
    let w = Window::at("general");
    w.app.with(|c| c.edit_window_size(None));
    let e = w.editor("New Custom Size");
    assert_eq!((&w.last("way")["tab"], &e["canSave"]), (&json!("window-management"), &json!(false)));
    assert_eq!(e["positions"].as_array().unwrap().len(), 9);
    w.edit("save", Value::Null, false);
    assert!(!w.last("editor").is_null(), "nothing to save yet");
    w.edit("name", "Reading", false);
    // Half typed it waits; finished it is held to what a size can be.
    w.edit("widthUnit", "percent", false);
    let was = w.last("editor")["width"]["text"].clone();
    assert_eq!(w.edit("width", "400", false), was);
    assert_eq!(w.edit("width", "400", true), "100");
    assert_eq!(w.edit("width", "wide", true), "100");
    assert_eq!(w.edit("width", " 62,5 ", false), "62.5");
    assert_eq!(w.edit("x", "-9999", true), "-4000");
    w.edit("position", "top-left", false);
    w.edit("save", Value::Null, false);
    assert!(w.last("editor").is_null());
    let size = w.app.with(|c| c.windows.sizes.all()[0].clone());
    assert_eq!((&*size.name, size.width.label(), size.offset.x), ("Reading", "62.5%".into(), -4000));
    // A name that is taken keeps the editor open and says so.
    w.app.with(|c| c.edit_window_size(None));
    w.editor("New Custom Size");
    w.edit("name", "reading", false);
    w.edit("save", Value::Null, false);
    assert_eq!(w.last("editor")["error"], "A custom size with this name already exists.");
    w.edit("cancel", Value::Null, false);
    assert!(w.last("editor").is_null());
    // An edit keeps the size it was.
    w.app.with(|c| c.edit_window_size(Some(size.clone())));
    w.editor("Edit Custom Size");
    w.edit("name", "Reader", false);
    w.edit("save", Value::Null, false);
    assert_eq!(w.app.with(|c| c.windows.sizes.all().iter().map(|s| (s.id, s.name.clone())).collect::<Vec<_>>()), [(size.id, "Reader".into())]);
}

#[test]
fn a_unit_is_changed_for_the_same_length() {
    let w = Window::at("window-management");
    let screen = w.fake.desk.lock().unwrap().screens[0];
    w.app.with(|c| c.edit_window_size(None));
    w.editor("New Custom Size");
    w.edit("widthUnit", "percent", false);
    w.edit("width", "50", true);
    w.edit("widthUnit", "points", false);
    assert_eq!(w.last("editor")["width"], json!({ "text": (screen.visible.width / screen.scale / 2.0).round().to_string(), "unit": "points" }));
}

#[test]
fn a_layout_is_put_together_in_its_editor() {
    let w = Window::at("window-management");
    w.app.with(|c| c.edit_window_layout(None));
    let e = w.editor("New Window Layout");
    assert_eq!((e["display"].as_str(), e["entry"].is_null(), e["canSave"] == false), (Some("UUID-1"), true, true));
    assert_eq!(e["caption"].as_str().unwrap().split(" · ").next(), Some("Display 1"));
    let apps = w.app.handle("settings", "settings.apps", Value::Null).unwrap();
    let app = apps[0].clone();
    w.edit("name", "Desk", false);
    w.edit("gap", false, false);
    w.edit("add", app["value"].clone(), false);
    w.edit("width", "50", true);
    w.edit("position", "right", false);
    let e = w.last("editor");
    assert_eq!((&e["entry"]["name"], &e["entries"][0]["section"], &e["canSave"]), (&app["title"], &json!("Display 1"), &json!(true)));
    let shown = &e["canvas"]["windows"][0];
    assert_eq!((shown["x"].as_f64(), shown["w"].as_f64(), shown["h"].as_f64()), (Some(0.5), Some(0.5), Some(1.0)));
    // Something for the app to open: an address, or a file from the disk.
    w.edit("argument", "https://example.com", false);
    assert_eq!(w.last("editor")["entry"]["shown"]["symbol"], "globe");
    *w.fake.chosen.lock().unwrap() = Some(format!("{}/plan.txt", w.app.with(|c| c.cx.platform.home_folder())));
    w.edit("file", Value::Null, false);
    w.until(|_| w.last("editor")["entry"]["argument"].as_str().is_some_and(|a| a.starts_with('~') && a.ends_with("plan.txt")));
    // Another one on the second display, which is then unplugged.
    w.edit("display", "UUID-2", false);
    assert!(w.last("editor")["entry"].is_null());
    w.edit("add", app["value"].clone(), false);
    w.edit("front", true, false);
    w.fake.desk.lock().unwrap().screens.truncate(1);
    w.tell("focused", Value::Null);
    w.until(|_| w.last("editor")["caption"] == "Display 2 · not connected");
    assert!(w.last("editor")["canvas"].is_null());
    w.edit("save", Value::Null, false);
    let l = w.app.with(|c| c.windows.layouts.all()[0].clone());
    assert_eq!((&*l.name, l.entries.len(), l.frontmost), ("Desk", 2, Some(l.entries[1].id)));
    // Another page takes the editor with it.
    w.app.with(|c| c.edit_window_layout(Some(l)));
    w.editor("Edit Window Layout");
    w.tell("select", json!({ "tab": "general" }));
    assert!(w.last("editor").is_null());
}

#[test]
fn permissions_say_what_windows_allows() {
    let w = Window::at("general");
    w.fake.refused_devices.lock().unwrap().push("webcam".into());
    w.tell("select", json!({ "tab": "permissions" }));
    w.until(|_| w.control("Microphone", "status")["text"] == "Granted");
    assert_eq!((w.control("App Control", "status")["text"].as_str(), w.control("Camera", "status")["text"].as_str()), (Some("Limited"), Some("Not granted")));
    w.act("Camera", "button", Value::Null);
    w.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("ms-settings:privacy-webcam")));
    // Changed in Windows meanwhile.
    w.fake.refused_devices.lock().unwrap().clear();
    w.tell("focused", Value::Null);
    w.until(|_| w.control("Camera", "status")["text"] == "Granted");
}

#[test]
fn about_names_the_licence_the_source_and_the_original() {
    let w = Window::at("about");
    let page = w.last("page").to_string();
    for told in ["AGPL-3.0-or-later", "github.com/mazizbahoo/ajar", "NOTICE.md", "unofficial port", "© 2026 Muhammad Aziz Bahoo", "Version"] {
        assert!(page.contains(told), "{told}");
    }
    w.act("Based on Tinycast", "link", Value::Null);
    w.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("https://github.com/mazizbahoo/ajar/blob/main/NOTICE.md")));
}

#[test]
fn the_hyper_key_tells_what_stands_in_its_way() {
    let w = Window::at("general");
    w.app.with(|c| c.set_setting(Key::HyperKey, "capsLock".into()));
    *w.fake.conflicts.lock().unwrap() = ajar_platform::HyperConflicts { apps: vec!["AutoHotkey".into()], remapped_by: vec!["Scancode Map".into()] };
    w.act("Status", "button", Value::Null);
    w.until(|_| w.lines().iter().any(|l| l["title"] == "Conflicting Apps"));
    assert_eq!(w.control("Conflicting Apps", "status")["text"], "AutoHotkey");
    assert_eq!(w.control("Remapped by Another App", "status")["text"], "Scancode Map");
    *w.fake.conflicts.lock().unwrap() = Default::default();
    w.tell("focused", Value::Null);
    w.until(|_| w.control("Conflicting Apps", "status")["text"] == "None");
    assert_eq!(w.control("Status", "button")["title"], "Hide Diagnostics");
    w.act("Status", "button", Value::Null);
    assert!(!w.lines().iter().any(|l| l["title"] == "Conflicting Apps"));
}
