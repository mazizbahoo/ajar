//! What the smaller settings and the app's own commands change, seen from outside.
mod common;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::launcher::stores::Visibility;
use ajar_core::launcher::{CommandId, Kind};
use ajar_core::settings::Key;
use ajar_core::snippets::{markdown, Snippet};
use ajar_platform::FrontApp;
use common::Rig;
use serde_json::{json, Value};

fn set(r: &Rig, key: Key, value: impl Into<Value>) {
    r.app.with(|c| c.set_setting(key, value.into()));
}
fn ask(r: &Rig, text: &str) {
    r.send("palette.query", json!({ "text": text }));
}

#[test]
fn the_number_format_is_windows_or_english() {
    let r = Rig::expanded();
    r.app.with(|c| {
        c.calc.system = ajar_core::calc::NumberFormat::new(",", Some("."), 3, None).unwrap();
        c.set_setting(Key::CalcNumberStyle, "system".into());
    });
    let right = |r: &Rig| r.shell.2.lock().unwrap()["sections"][0]["rows"][0]["card"]["right"][0][0].clone();
    ask(&r, "1000 + 250,5");
    assert_eq!(right(&r), "1.250,5");
    set(&r, Key::CalcNumberStyle, "english");
    ask(&r, "1000 + 250.5");
    assert_eq!(right(&r), "1,250.5");
}

#[test]
fn a_lower_sensitivity_finds_more() {
    let r = Rig::expanded();
    let count = |level: &str, text: &str| {
        set(&r, Key::RootSearchSensitivity, level);
        ask(&r, "");
        ask(&r, text);
        r.titles().len()
    };
    // In the middle of a word.
    let text = "uit";
    assert!(count("low", text) >= count("medium", text) && count("medium", text) > count("high", text));
}

#[test]
fn animations_follow_the_switch_and_windows() {
    let r = Rig::new();
    let moves = || r.app.with(|c| c.look().animations);
    assert!(moves());
    set(&r, Key::AnimationsEnabled, false);
    assert!(!moves());
    set(&r, Key::AnimationsEnabled, true);
    assert!(moves());
}

#[test]
fn the_notes_icon_comes_with_its_switch_and_the_feature() {
    let r = Rig::new();
    set(&r, Key::NotesEnabled, true);
    set(&r, Key::NotesShowsInMenuBar, true);
    set(&r, Key::NotesEnabled, false);
    let said: Vec<String> = r.events().into_iter().filter(|e| e.starts_with("notes tray ")).collect();
    assert_eq!(said.last().unwrap(), "notes tray false");
    assert!(said.contains(&"notes tray true".into()), "{said:?}");
}

#[test]
fn a_command_a_page_owns_does_not_hang_on_the_commands_switch() {
    let r = Rig::expanded();
    set(&r, Key::ClipboardEnabled, true);
    let action = |c| HotKeyAction::Command(c);
    let allowed = |r: &Rig, id| r.app.with(|c| c.allows_hotkey(&action(id), &Visibility::load(&c.defaults)));
    r.app.with(|c| Visibility::set_kind_enabled(&mut c.defaults, Kind::Command, false));
    assert!(allowed(&r, CommandId::ClipboardHistory) && !allowed(&r, CommandId::CalculatorHistory));
    for (query, name, is_there) in [("clipboard history", "Clipboard History", true), ("calculator history", "Calculator History", false)] {
        ask(&r, query);
        assert_eq!(r.titles().iter().any(|t| t == name), is_there, "{name}");
    }
    // The page of the commands lists only what no other page has.
    r.app.handle("settings", "settings.ready", Value::Null).unwrap();
    r.app.handle("settings", "settings.select", json!({ "tab": "commands" })).unwrap();
    let page = r.events().into_iter().rfind(|e| e.starts_with("page ")).unwrap();
    assert!(page.contains("Calculator History") && !page.contains("\"title\":\"Clipboard History\""));
}

#[test]
fn a_snippets_shortcut_types_it_while_both_are_on() {
    let r = Rig::new();
    let folder = r._dir.path().join("Snippets");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("hi.md"), markdown::serialize(&Snippet::new("Greeting", "Hello there"))).unwrap();
    set(&r, Key::SnippetsEnabled, true);
    r.until(|r| r.app.with(|c| c.snippets.library.snippets.len() == 1));
    let keys = KeyShortcut { key: 0x48, modifiers: Modifiers::CTRL | Modifiers::ALT };
    r.app.with(|c| {
        let id = c.snippets.library.snippets[0].entry_id();
        c.set_hotkey(HotKeyAction::from_entry_id(&id).unwrap(), Some(HotKeyBinding::Combo(keys)));
    });
    // Nowhere to type: said, instead of nothing.
    *r.fake.front.lock().unwrap() = None;
    assert!(r.fake.presses(keys));
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.starts_with("hud ") && e.contains("text field")));
    *r.fake.front.lock().unwrap() = Some(FrontApp { identity: "notepad".into(), name: "Notepad".into(), ..Default::default() });
    r.fake.take_calls();
    assert!(r.fake.presses(keys));
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("Hello there")));
    set(&r, Key::SnippetsEnabled, false);
    assert!(!r.fake.presses(keys), "nobody holds the keys any more");
}

#[test]
fn our_own_commands_open_settings_and_quit() {
    let r = Rig::expanded();
    for (query, event) in [("ajar settings", "window settings"), ("quit ajar", "quit")] {
        if r.app.with(|c| !c.palette.is_visible()) {
            r.app.with(|c| c.show_palette(Default::default(), true, None));
        }
        ask(&r, query);
        r.events();
        r.key("Enter");
        r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.starts_with(event)));
    }
}
