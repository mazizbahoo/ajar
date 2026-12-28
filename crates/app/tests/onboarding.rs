//! The first run, as OnboardingTests of the original walk through it, and the shortcut its last step tries.
mod common;

use ajar_core::hotkeys::{vk, HotKeyAction, HotKeyBinding, KeyShortcut, ModifierKey, Modifiers};
use ajar_core::settings::Key;
use common::Rig;
use serde_json::{json, Value};

fn tell(r: &Rig, intent: &str, args: Value) {
    r.app.handle("onboarding", &format!("onboarding.{intent}"), args).unwrap();
}
fn page(r: &Rig) -> Value {
    let all = r.shell.0.lock().unwrap();
    all.iter().rev().find_map(|e| e.strip_prefix("step ").map(|p| serde_json::from_str(p).unwrap())).unwrap_or(Value::Null)
}
fn first_run() -> Rig {
    let r = Rig::new();
    r.app.start(false);
    tell(&r, "ready", Value::Null);
    r
}
fn at_the_shortcut() -> Rig {
    let r = first_run();
    while page(&r)["step"] != "ready" {
        tell(&r, "next", Value::Null);
    }
    r
}
fn ran(r: &Rig, call: &str) -> bool {
    r.shell.0.lock().unwrap().iter().any(|e| e.starts_with(call))
}
fn press(r: &Rig, key: u16, alt: bool, ctrl: bool) {
    tell(r, "key", json!({ "key": key, "alt": alt, "ctrl": ctrl }));
}
const WIN: Option<HotKeyBinding> = Some(HotKeyBinding::Modifier(ModifierKey::LeftWin));
fn alt_space(r: &Rig) {
    r.app.with(|c| c.set_hotkey(HotKeyAction::TogglePalette, Some(HotKeyBinding::Combo(KeyShortcut::new(vk::SPACE, Modifiers::ALT)))));
}
fn bound(r: &Rig) -> Option<HotKeyBinding> {
    r.app.with(|c| c.shortcuts.keys.get(&HotKeyAction::TogglePalette))
}

#[test]
fn it_shows_once_and_closing_it_opens_the_launcher() {
    let r = first_run();
    assert!(ran(&r, "window onboarding"));
    assert!(!ran(&r, "show "), "the launcher waits");
    assert_eq!(page(&r)["step"], "welcome");
    r.events();
    r.app.show_launcher();
    assert!(ran(&r, "window onboarding") && !ran(&r, "show "), "it comes to the front instead");
    tell(&r, "closed", Value::Null);
    assert!(ran(&r, "show "));
    r.events();
    r.app.start(false);
    assert!(!ran(&r, "window onboarding") && ran(&r, "show "));
    r.events();
    r.app.start(true);
    assert!(r.events().iter().all(|e| !e.starts_with("window") && !e.starts_with("show ")), "in the background");
}
#[test]
fn quitting_partway_shows_it_again() {
    let r = first_run();
    tell(&r, "next", Value::Null);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::Quit));
    tell(&r, "closed", Value::Null);
    r.events();
    r.app.start(false);
    assert!(ran(&r, "window onboarding"));
    tell(&r, "ready", Value::Null);
    assert_eq!(page(&r)["step"], "welcome", "from the start");
}
#[test]
fn back_returns_to_welcome() {
    let r = first_run();
    assert_eq!(page(&r)["back"], false);
    tell(&r, "next", Value::Null);
    assert_ne!(page(&r)["step"], "welcome");
    tell(&r, "back", Value::Null);
    assert_eq!(page(&r)["step"], "welcome");
    tell(&r, "back", Value::Null);
    assert_eq!(page(&r)["step"], "welcome");
}

#[test]
fn the_windows_key_is_there_at_first_and_a_tap_of_it_ends_the_guide() {
    let r = at_the_shortcut();
    assert_eq!((bound(&r), &page(&r)["shortcut"]["caps"]), (WIN, &json!(["Win"])));
    tell(&r, "held", json!({ "keys": ["leftWin"] }));
    assert_eq!(page(&r)["shortcut"]["pressed"], json!([true]));
    tell(&r, "held", json!({ "keys": [] }));
    assert_eq!(page(&r)["shortcut"]["confirmed"], true);
    r.until(|r| ran(r, "close onboarding"));
}
#[test]
fn another_modifier_alone_neither_tries_nor_changes_it() {
    let r = at_the_shortcut();
    tell(&r, "held", json!({ "keys": ["leftAlt"] }));
    tell(&r, "held", json!({ "keys": [] }));
    assert_eq!((bound(&r), &page(&r)["shortcut"]["confirmed"]), (WIN, &json!(false)));
}
#[test]
fn a_typed_shortcut_is_kept_at_once_and_pressing_it_ends_the_guide() {
    let r = at_the_shortcut();
    assert_eq!(page(&r)["shortcut"]["caps"], json!(["Win"]));
    assert_eq!(page(&r)["shortcut"]["ready"], true);
    // Keys alone are no shortcut.
    press(&r, vk::ESCAPE, false, false);
    press(&r, vk::BACKSPACE, false, false);
    assert_eq!(page(&r)["shortcut"]["caps"], json!(["Win"]));

    press(&r, vk::SPACE, false, true);
    assert_eq!(bound(&r), Some(HotKeyBinding::Combo(KeyShortcut::new(vk::SPACE, Modifiers::CTRL))));
    assert_eq!(page(&r)["shortcut"]["caps"], json!(["Ctrl", "Space"]));
    assert_eq!(page(&r)["shortcut"]["confirmed"], false);
    // It still listens, and now it is a try.
    press(&r, vk::SPACE, false, true);
    assert_eq!(page(&r)["shortcut"]["confirmed"], true);
    assert_eq!(page(&r)["shortcut"]["pressed"], json!([true, true]));
    r.until(|r| ran(r, "close onboarding"));
}
#[test]
fn the_keys_follow_what_is_held() {
    let r = at_the_shortcut();
    alt_space(&r);
    tell(&r, "held", json!({ "keys": ["leftAlt"] }));
    assert_eq!(page(&r)["shortcut"]["pressed"], json!([true, false]));
    tell(&r, "held", json!({ "keys": ["leftAlt", "leftShift"] }));
    let s = page(&r)["shortcut"].clone();
    assert_eq!((s["caps"].as_array().unwrap().len(), &s["joins"]), (2, &json!(false)), "{s}");
    assert_eq!(s["pressed"], json!([true, true]));
    tell(&r, "held", json!({ "keys": [] }));
    assert_eq!(page(&r)["shortcut"]["caps"], json!(["Alt", "Space"]));
}
#[test]
fn a_shortcut_of_ours_or_of_another_app_is_refused_with_its_owner() {
    let r = at_the_shortcut();
    r.app.with(|c| c.set_hotkey(HotKeyAction::Command(ajar_core::launcher::CommandId::ClipboardHistory), Some(HotKeyBinding::Combo(KeyShortcut::new(vk::SPACE, Modifiers::CTRL)))));
    press(&r, vk::SPACE, false, true);
    let notice = page(&r)["shortcut"]["notice"].clone();
    assert_eq!((notice["title"].as_str(), notice["warns"].as_bool()), (Some("\u{1} is used by Clipboard History"), Some(true)));
    assert_eq!(notice["keys"], "Ctrl Space");
    assert_eq!(bound(&r), WIN, "nothing changed");
    r.until(|r| page(r)["shortcut"]["notice"].is_null());
}
#[test]
fn a_shortcut_that_is_taken_is_told() {
    let r = Rig::new();
    alt_space(&r);
    r.fake.keyboard.lock().unwrap().taken.insert(KeyShortcut::new(vk::SPACE, Modifiers::ALT));
    r.app.start(false);
    tell(&r, "ready", Value::Null);
    while page(&r)["step"] != "ready" {
        tell(&r, "next", Value::Null);
    }
    let s = page(&r)["shortcut"].clone();
    assert_eq!((s["ready"].as_bool(), s["notice"]["title"].as_str()), (Some(false), Some("\u{1} is already in use")), "{s}");
}
#[test]
fn without_a_shortcut_one_is_offered() {
    let r = Rig::new();
    r.app.with(|c| c.set_hotkey(HotKeyAction::TogglePalette, None));
    r.app.start(false);
    tell(&r, "ready", Value::Null);
    while page(&r)["step"] != "ready" {
        tell(&r, "next", Value::Null);
    }
    let s = page(&r)["shortcut"].clone();
    assert_eq!((s["bound"].as_bool(), s["notice"]["title"].as_str()), (Some(false), Some("Open Ajar with \u{1}?")), "{s}");
    tell(&r, "use", Value::Null);
    assert_eq!(bound(&r), WIN);
    assert!(page(&r)["shortcut"]["notice"].is_null());
}
#[test]
fn shortcuts_rest_only_while_the_last_step_is_in_front() {
    let r = at_the_shortcut();
    let paused = || r.app.with(|c| c.shortcuts.is_paused());
    assert!(paused());
    tell(&r, "blurred", Value::Null);
    assert!(!paused());
    tell(&r, "focused", Value::Null);
    assert!(paused());
    tell(&r, "back", Value::Null);
    assert!(!paused());
    tell(&r, "next", Value::Null);
    tell(&r, "closed", Value::Null);
    assert!(!paused());
}
#[test]
fn the_login_switch_shows_and_changes_the_setting() {
    let r = at_the_shortcut();
    let was = page(&r)["login"].as_bool().unwrap();
    tell(&r, "login", json!({ "on": !was }));
    r.until(|r| page(r)["login"] == !was);
    assert_eq!(r.app.with(|c| c.defaults.bool(Key::LaunchAtLogin)), !was);
}

// ---- Raycast

fn at_the_import() -> Rig {
    let r = first_run();
    tell(&r, "next", Value::Null);
    assert_eq!(page(&r)["step"], "import");
    r
}
#[test]
fn the_import_can_be_skipped_and_asks_for_a_real_export() {
    let r = at_the_import();
    assert_eq!((page(&r)["skip"]["title"].clone(), page(&r)["primary"].clone()), (json!("Skip"), Value::Null));
    let file = r._dir.path().join("notes.txt");
    std::fs::write(&file, "hello").unwrap();
    *r.fake.chosen.lock().unwrap() = Some(file.to_string_lossy().into_owned());
    tell(&r, "choose", Value::Null);
    r.until(|r| page(r)["import"]["file"]["name"] == "notes.txt");
    assert_eq!(page(&r)["import"]["file"]["isExport"], false);
    assert!(page(&r)["import"]["form"].is_null() && page(&r)["primary"].is_null());
    tell(&r, "forget", Value::Null);
    assert!(page(&r)["import"]["file"].is_null());
    tell(&r, "next", Value::Null);
    assert_eq!(page(&r)["step"], "ready");
}
#[test]
fn a_dropped_export_waits_for_its_passphrase() {
    let r = at_the_import();
    let file = r._dir.path().join("mine.rayconfig");
    std::fs::write(&file, b"RAYCFG3\nbroken").unwrap();
    let path = file.to_string_lossy().into_owned();
    r.app.with(|c| c.guide_files(vec![path.clone(), path.clone()], false));
    assert_eq!(page(&r)["import"]["over"], false, "one at a time");
    r.app.with(|c| c.guide_files(vec![path.clone()], false));
    assert_eq!(page(&r)["import"]["over"], true);
    r.app.with(|c| c.guide_files(vec![path], true));
    r.until(|r| page(r)["import"]["file"]["isExport"] == true);
    let shown = page(&r);
    assert_eq!((&shown["import"]["over"], &shown["primary"]["title"], &shown["primary"]["off"]), (&json!(false), &json!("Import"), &json!(true)));
    assert_eq!(shown["import"]["count"], 11);
    let field = &shown["import"]["form"][0]["controls"][0]["id"];
    tell(&r, "act", json!({ "id": field, "value": "open sesame" }));
    assert_eq!(page(&r)["primary"]["off"], false);
    tell(&r, "import", Value::Null);
    r.until(|r| page(r)["import"]["failure"].is_string());
    assert!(!r.shell.0.lock().unwrap().iter().any(|e| e.contains("open sesame")));
    assert_eq!(page(&r)["skip"]["title"], "Skip", "the way on is still there");
}

// ---- The opening

fn intros(r: &Rig) -> Vec<String> {
    r.events().into_iter().filter_map(|e| e.strip_prefix("intro ").map(|s| s.split([' ', '(']).next().unwrap().to_owned())).collect()
}
#[test]
fn the_opening_waits_for_the_guide_s_page_and_ends_with_it() {
    let r = Rig::new();
    r.shell.4.store(true, std::sync::atomic::Ordering::SeqCst);
    r.app.start(false);
    assert_eq!(intros(&r), ["Prepare"]);
    tell(&r, "ready", Value::Null);
    r.app.show_launcher();
    tell(&r, "landed", Value::Null);
    assert!(intros(&r).is_empty() && !ran(&r, "window"), "nothing cuts it short");
    tell(&r, "drawn", json!({ "x": 375, "y": 120 }));
    tell(&r, "drawn", json!({ "x": 375, "y": 120 }));
    assert_eq!(intros(&r), ["Play"]);
    tell(&r, "landed", Value::Null);
    assert_eq!(intros(&r), ["Reveal"]);
    tell(&r, "introduced", Value::Null);
    assert_eq!(intros(&r), ["End"]);
    r.app.show_launcher();
    assert!(ran(&r, "window onboarding"), "from now on it comes to the front");
}
#[test]
fn without_animations_the_guide_just_opens() {
    let r = Rig::new();
    r.shell.4.store(true, std::sync::atomic::Ordering::SeqCst);
    r.app.with(|c| c.set_setting(Key::AnimationsEnabled, false.into()));
    r.app.start(false);
    assert!(ran(&r, "window onboarding") && intros(&r).is_empty());
}
