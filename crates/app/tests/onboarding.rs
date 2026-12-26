//! The first run, as OnboardingTests of the original walk through it, and the shortcut its last step tries.
mod common;

use ajar_core::hotkeys::{vk, HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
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
fn a_typed_shortcut_is_kept_at_once_and_pressing_it_ends_the_guide() {
    let r = at_the_shortcut();
    assert_eq!(page(&r)["shortcut"]["caps"], json!(["Alt", "Space"]));
    assert_eq!(page(&r)["shortcut"]["ready"], true);
    // Keys alone are no shortcut.
    press(&r, vk::ESCAPE, false, false);
    press(&r, vk::BACKSPACE, false, false);
    assert_eq!(page(&r)["shortcut"]["caps"], json!(["Alt", "Space"]));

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
    assert_eq!(bound(&r), Some(HotKeyBinding::Combo(KeyShortcut::new(vk::SPACE, Modifiers::ALT))), "nothing changed");
    r.until(|r| page(r)["shortcut"]["notice"].is_null());
}
#[test]
fn a_shortcut_that_is_taken_is_told() {
    let r = Rig::new();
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
    assert_eq!(bound(&r), Some(HotKeyBinding::Combo(KeyShortcut::new(vk::SPACE, Modifiers::ALT))));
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
