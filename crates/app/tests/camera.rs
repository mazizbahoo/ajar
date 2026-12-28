//! The camera's window: what it is told, what it may ask for, and the look at oneself before a meeting.

mod common;
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use common::Rig;
use serde_json::{json, Value};

const NOW: f64 = 1_795_500_000.0;

fn told(r: &Rig) -> Value {
    let all = r.shell.0.lock().unwrap();
    let last = all.iter().rev().find_map(|e| e.strip_prefix("camera "));
    last.map_or(Value::Null, |p| serde_json::from_str(p).unwrap())
}
fn hud(r: &Rig) -> String {
    let all = r.shell.0.lock().unwrap();
    all.iter().rev().find_map(|e| e.strip_prefix("hud ")).unwrap_or_default().to_owned()
}
fn say(r: &Rig, intent: &str, args: Value) -> bool {
    r.app.handle("camera", &format!("camera.{intent}"), args).is_ok()
}
fn open(r: &Rig) {
    r.app.with(|c| c.run_command(CommandId::OpenCamera));
    r.until(|r| told(r).is_object());
}
fn did(r: &Rig, what: &str) -> bool {
    r.fake.calls.lock().unwrap().iter().any(|c| c.contains(what))
}
/// The smallest picture there is.
const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";

#[test]
fn it_opens_once_and_remembers_its_framing() {
    let r = Rig::new();
    assert_eq!(told(&r), Value::Null, "nothing runs before it is asked for");
    open(&r);
    assert_eq!((&told(&r)["mirrored"], &told(&r)["isAllowed"], &told(&r)["meeting"]), (&json!(true), &json!(true), &Value::Null));
    open(&r);
    assert_eq!(told(&r)["raised"], 1);
    assert!(say(&r, "mirror", json!({ "on": false })) && say(&r, "device", json!({ "id": "second" })));
    assert!(say(&r, "close", Value::Null));
    assert_eq!(told(&r), Value::Null);
    open(&r);
    assert_eq!((&told(&r)["mirrored"], &told(&r)["device"]), (&json!(false), &json!("second")));
}
#[test]
fn a_photo_is_copied_and_closes_it() {
    let r = Rig::new();
    open(&r);
    assert!(say(&r, "photo", json!({ "png": PNG })));
    assert_eq!(told(&r), Value::Null);
    r.until(|r| hud(r).contains("Photo copied"));
    assert!(did(&r, "an image of"));
    assert!(!say(&r, "photo", json!({ "png": PNG })), "it is closed by now");
    open(&r);
    say(&r, "photo", json!({ "png": null }));
    r.until(|r| hud(r).contains("Couldn't take the photo"));
}
#[test]
fn it_says_when_windows_keeps_the_camera_from_it() {
    let r = Rig::new();
    r.fake.refused_devices.lock().unwrap().push("webcam".into());
    open(&r);
    assert_eq!(told(&r)["isAllowed"], false);
}

fn with_meeting(at: f64) -> Rig {
    let r = Rig::new();
    *r.fake.clock.lock().unwrap() = Some(NOW);
    let stamp =
        |s: f64| ajar_core::calc::Timestamp::from_second((NOW + s) as i64).unwrap().strftime("%Y%m%dT%H%M%SZ").to_string();
    let (from, to) = (stamp(at), stamp(at + 1800.0));
    let text = format!("BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nSUMMARY:Review\r\nDTSTART:{from}\r\nDTEND:{to}\r\nLOCATION:https://meet.google.com/abc-defg-hij\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n");
    let file = std::env::temp_dir().join(format!("ajar-camera-{}-{at}.ics", std::process::id()));
    std::fs::write(&file, text).unwrap();
    r.app.with(|c| {
        c.defaults.set_raw("calendarAccounts", json!([{ "id": "a", "source": "file", "name": "", "address": file, "user": "" }]));
        c.set_setting(Key::CameraPreview, true.into());
        c.set_setting(Key::CalendarEnabled, true.into());
    });
    r.app.with(|c| c.run_command(CommandId::MySchedule));
    r.until(|r| r.titles().contains(&"Review".to_owned()));
    r.app.with(|c| c.run_command(CommandId::MySchedule));
    let _ = std::fs::remove_file(file);
    r
}
#[test]
fn the_preview_asks_before_a_meeting_is_joined() {
    let r = with_meeting(120.0);
    let join = |r: &Rig| {
        r.app.with(|c| c.run_command(CommandId::JoinNextMeeting));
        r.until(|r| told(r)["meeting"].is_object());
    };
    join(&r);
    assert_eq!(told(&r)["meeting"], json!({ "title": "Review", "countdown": "in 2 min" }));
    // The countdown stays as it was when it opened.
    *r.fake.clock.lock().unwrap() = Some(NOW + 60.0);
    say(&r, "mirror", json!({ "on": true }));
    assert_eq!(told(&r)["meeting"]["countdown"], "in 2 min");
    say(&r, "close", Value::Null);
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert!(!did(&r, "open https://meet"));
    // It takes the place of Open Camera, and joins only when told to.
    open(&r);
    join(&r);
    assert!(!say(&r, "photo", json!({ "png": PNG })));
    assert!(say(&r, "join", Value::Null));
    r.until(|r| did(r, "open https://meet.google.com/abc-defg-hij"));
    assert_eq!(told(&r), Value::Null);
}
#[test]
fn it_stands_in_for_the_question_of_auto_join() {
    let r = with_meeting(120.0);
    r.app.with(|c| c.set_setting(Key::AutoJoinMeetings, true.into()));
    *r.fake.clock.lock().unwrap() = Some(NOW + 121.0);
    r.app.with(|c| c.calendar_minute());
    r.until(|r| told(r)["meeting"]["title"] == "Review");
    assert!(!r.shell.0.lock().unwrap().iter().any(|e| e.starts_with("dialog {")), "one question, not two");
}
