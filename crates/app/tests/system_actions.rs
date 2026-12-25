//! System actions from the launcher to the made-up computer: what they ask, do and tell.

mod common;

use ajar_core::launcher::{Kind, SystemAction, Visibility};
use ajar_platform::{Failure, FrontApp};
use common::*;
use serde_json::{json, Value};

fn run(r: &Rig, action: SystemAction) {
    r.app.with(|c| c.run_system_action(action));
}
/// The next thing said on this subject, `dialog` or `hud`.
fn told(r: &Rig, about: &str) -> Value {
    let found = std::cell::RefCell::new(Value::Null);
    r.until(|r| {
        let all = r.shell.0.lock().unwrap();
        let last = all.iter().rev().find_map(|e| e.strip_prefix(about)?.strip_prefix(' '));
        *found.borrow_mut() = last.map_or(Value::Null, |d| serde_json::from_str(d).unwrap());
        !found.borrow().is_null()
    });
    r.events();
    found.into_inner()
}
fn dialog(r: &Rig, command: &str, args: Value) {
    r.app.handle("dialog", &format!("dialog.{command}"), args).unwrap();
}

#[test]
fn the_launcher_finds_and_runs_them() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "next track" }));
    assert_eq!(r.selected(), "Next Track");
    assert_eq!(r.view()["primary"]["title"], "Run System Action");
    r.key("Enter");
    assert_eq!(r.calls(1), ["do next-track"]);
    let said = r.events();
    assert!(said.contains(&"hide false".into()) && !said.iter().any(|e| e.starts_with("hud")), "{said:?}");
}
#[test]
fn every_one_windows_can_do_is_listed_and_a_switch_hides_them_all() {
    let r = Rig::new();
    let count = |r: &Rig| r.app.with(|c| c.index.entries().iter().filter(|e| e.kind == Kind::SystemAction).count());
    assert_eq!(count(&r), 31);
    r.app.toggle_palette();
    r.send("palette.query", json!({ "text": "stage manager" }));
    assert!(!r.titles().contains(&"Toggle Stage Manager".into()));
    r.app.with(|c| Visibility::set_kind_enabled(&mut c.defaults, Kind::SystemAction, false));
    r.send("palette.query", json!({ "text": "lock screen" }));
    assert!(!r.titles().contains(&"Lock Screen".into()));
}
#[test]
fn hiding_the_others_keeps_the_app_that_was_in_front() {
    let r = Rig::new();
    *r.fake.front.lock().unwrap() = Some(FrontApp { name: "Notepad".into(), identity: "notepad".into(), ..Default::default() });
    run(&r, SystemAction::HideOtherApps);
    assert_eq!(r.calls(1), ["do hide-all-apps-except-frontmost from Notepad"]);
}
#[test]
fn what_costs_something_asks_first_and_only_once() {
    let r = Rig::new();
    for (action, title, button) in [
        (SystemAction::Restart, "Restart your PC?", "Restart"),
        (SystemAction::ShutDown, "Shut down your PC?", "Shut Down"),
        (SystemAction::LogOut, "Log out now?", "Log Out"),
        (SystemAction::EmptyTrash, "Empty Recycle Bin?", "Empty Recycle Bin"),
    ] {
        run(&r, action);
        let d = told(&r, "dialog");
        assert_eq!((&d["title"], &d["actions"][0]["title"], &d["symbol"]), (&json!(title), &json!(button), &json!(action.symbol())));
        run(&r, action);
        assert!(r.events().is_empty(), "a held shortcut opens no second dialog");
        dialog(&r, "cancel", json!({ "id": d["id"] }));
        assert!(r.fake.take_calls().is_empty());
        run(&r, action);
        dialog(&r, "confirm", json!({ "id": told(&r, "dialog")["id"] }));
        assert_eq!(r.calls(1), [format!("do {}", action.raw())]);
    }
    assert_eq!(told(&r, "hud"), json!({ "tone": "success", "message": "Recycle Bin Emptied" }));
}
#[test]
fn nothing_to_do_is_no_failure() {
    let r = Rig::new();
    run(&r, SystemAction::EjectAllDisks);
    assert_eq!(told(&r, "hud"), json!({ "tone": "neutral", "message": "No Disks to Eject" }));
}
#[test]
fn the_volume_walks_its_grid_and_shows_itself() {
    let r = Rig::new();
    let at = |level: f64, muted: bool| *r.fake.sound.lock().unwrap() = Some((level, muted));
    at(0.37, true);
    run(&r, SystemAction::VolumeUp);
    assert_eq!(told(&r, "hud"), json!({ "audio": "output", "level": 0.4, "muted": false, "symbol": "speaker.wave.1.fill", "text": "40%" }));
    run(&r, SystemAction::Volume75);
    assert_eq!(told(&r, "hud")["text"], "75%");
    run(&r, SystemAction::ToggleMute);
    let muted = told(&r, "hud");
    assert_eq!((&muted["text"], &muted["symbol"], &muted["level"]), (&json!("Muted"), &json!("speaker.slash.fill"), &json!(0.75)));
    assert_eq!(r.fake.take_calls(), ["volume 0.40", "volume 0.75", "muted true"]);
}
#[test]
fn setting_the_volume_starts_from_where_it_is() {
    let r = Rig::new();
    run(&r, SystemAction::SetVolume);
    let d = told(&r, "dialog");
    assert_eq!((&d["accessory"]["level"], &d["accessory"]["text"], &d["message"]), (&json!(0.5), &json!("50%"), &json!("Choose the output volume.")));
    dialog(&r, "step", json!({ "id": d["id"], "up": true }));
    dialog(&r, "confirm", json!({ "id": d["id"] }));
    assert_eq!(r.calls(1), ["volume 0.55"]);
    run(&r, SystemAction::SetVolume);
    told(&r, "hud");
    r.until(|r| r.app.with(|c| c.dialog().is_some()));
    r.app.with(|c| c.dismiss_dialog());
    assert!(r.fake.take_calls().is_empty(), "a picker opened by mistake changes nothing");
}
#[test]
fn a_microphone_is_switched_once_at_a_time() {
    let r = Rig::new();
    r.app.with(|c| (0..3).for_each(|_| c.run_system_action(SystemAction::ToggleMicrophoneMute)));
    assert_eq!(told(&r, "hud"), json!({ "audio": "microphone", "muted": true, "symbol": "mic.slash.fill", "text": "Microphone Muted" }));
    assert_eq!(r.fake.take_calls().len(), 1);
    run(&r, SystemAction::ToggleMicrophoneMute);
    assert_eq!(r.calls(1).len(), 1);
}
#[test]
fn a_failure_is_told_and_leads_where_it_can_be_put_right() {
    let r = Rig::new();
    *r.fake.answer.lock().unwrap() = Some(Err(Failure::at("No Bluetooth controller is available.", "ms-settings:bluetooth")));
    run(&r, SystemAction::ToggleBluetooth);
    let d = told(&r, "dialog");
    assert_eq!((&d["title"], &d["message"]), (&json!("“Toggle Bluetooth” Failed"), &json!("No Bluetooth controller is available.")));
    assert_eq!((&d["defaultIndex"], &d["cancelIndex"]), (&json!(1), &json!(0)));
    r.fake.take_calls();
    dialog(&r, "confirm", json!({ "id": d["id"] }));
    assert_eq!(r.calls(1), ["open ms-settings:bluetooth"]);
    *r.fake.sound.lock().unwrap() = None;
    run(&r, SystemAction::VolumeUp);
    let d = told(&r, "dialog");
    assert_eq!((&d["message"], d["actions"].as_array().unwrap().len()), (&json!("No audio output device is available."), 1));
}
#[test]
fn quitting_everything_counts_first() {
    let r = Rig::new();
    run(&r, SystemAction::QuitAllApps);
    let d = told(&r, "dialog");
    assert_eq!((&d["title"], &d["actions"][0]["title"]), (&json!("Quit 2 applications?"), &json!("Quit All")));
    // One that starts meanwhile was not counted, so it stays.
    r.fake.running.lock().unwrap().insert("paint".into());
    dialog(&r, "confirm", json!({ "id": d["id"] }));
    assert_eq!(r.calls(2), ["quit microsoft edge Polite", "quit visual studio code Polite"]);
    r.fake.running.lock().unwrap().clear();
    run(&r, SystemAction::QuitAllApps);
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(!r.events().iter().any(|e| e.starts_with("dialog {")));
}
