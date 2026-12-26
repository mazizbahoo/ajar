//! Running a saved layout and capturing one, on the made-up desktop.
mod common;
use ajar_core::settings::Key;
use ajar_core::window_management::layouts::*;
use ajar_core::window_management::sizes::Position;
use ajar_core::window_management::Rect;
use ajar_platform::{AppInfo, FrontApp};
use common::Rig;
use serde_json::json;
use uuid::Uuid;

/// Two apps with a window each, and a third that is not running.
fn rig() -> Rig {
    let r = Rig::expanded();
    r.app.with(|c| c.set_setting(Key::WindowManagementEnabled, true.into()));
    let app = |name: &str| AppInfo { id: name.into(), name: name.into(), target: format!("{name}.lnk"), identity: Some(name.into()), ..Default::default() };
    *r.fake.apps.lock().unwrap() = ["paint", "notes", "music"].map(app).into();
    r.app.with(|c| c.refresh_apps());
    r.until(|r| {
        r.send("palette.query", json!({ "text": "music" }));
        r.titles().contains(&"music".to_owned())
    });
    {
        let mut d = r.fake.desk.lock().unwrap();
        d.windows.clear();
        d.add(1, "paint", "Boats", Rect::new(100., 100., 800., 600.));
        d.add(2, "notes", "Tides", Rect::new(700., 50., 500., 400.));
        d.starts.insert("music".into(), 3);
    }
    *r.fake.front.lock().unwrap() = Some(FrontApp { window: 1, identity: "paint".into(), ..Default::default() });
    r.fake.take_calls();
    r.events();
    r
}
fn on(n: i64) -> Display {
    Display { uuid: format!("UUID-{n}"), name: format!("Display {n}") }
}
fn half(app: &str, display: i64, anchor: Position) -> Entry {
    Entry { width: 0.5, anchor, ..Entry::new(app, on(display)) }
}
fn save(r: &Rig, entries: Vec<Entry>, front: Option<usize>) -> Uuid {
    let frontmost = front.map(|i| entries[i].id);
    r.app.with(|c| c.add_window_layout(&WindowLayout { frontmost, ..WindowLayout::new("Desk", entries) })).unwrap().id
}
fn hears(r: &Rig, text: &str) {
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.contains(text)));
}

#[test]
fn a_layout_places_what_is_there_opens_the_rest_and_ends_on_the_one_named() {
    let r = rig();
    save(&r, vec![half("paint", 1, Position::Left), half("notes", 1, Position::Right), half("music", 2, Position::Right)], Some(1));
    r.send("palette.query", json!({ "text": "Desk" }));
    assert_eq!(r.selected(), "Desk");
    r.key("Enter");
    assert_eq!(r.calls(5), [
        "place 1 at 0 0 800 960",
        "place 2 at 800 0 800 960",
        "open music.lnk",
        "place 3 at 2200 0 600 800",
        "focus 2",
    ]);
    let events = r.events();
    assert!(events.contains(&"hide false".into()), "{events:?}");
    assert!(!events.iter().any(|e| e.starts_with("hud")), "a clean run says nothing");
}
#[test]
fn someone_who_went_to_another_app_meanwhile_stays_there() {
    let r = rig();
    let id = save(&r, vec![half("music", 1, Position::Left)], Some(0));
    r.app.with(|c| c.run_window_layout(id));
    *r.fake.front.lock().unwrap() = Some(FrontApp { window: 2, identity: "notes".into(), ..Default::default() });
    r.calls(2);
    std::thread::sleep(std::time::Duration::from_millis(80));
    assert!(r.fake.take_calls().is_empty(), "nothing takes the focus");
}
#[test]
fn an_argument_opens_a_window_of_its_own_and_a_missing_one_is_told() {
    let r = rig();
    let with = |a: &str| Entry { argument: Some(a.into()), ..half("music", 1, Position::Left) };
    let id = save(&r, vec![with("https://example.com"), with("C:\\gone.txt")], None);
    r.app.with(|c| c.run_window_layout(id));
    assert_eq!(r.calls(2), ["open https://example.com with music", "place 3 at 0 0 800 960"]);
    hears(&r, "Desk — 1 app couldn't open");
}
#[test]
fn what_stood_in_the_way_is_said() {
    let r = rig();
    let id = save(&r, vec![half("paint", 7, Position::Left)], None);
    r.app.with(|c| c.run_window_layout(id));
    r.until(|r| r.app.with(|c| c.dialog().is_some()));
    r.app.with(|c| {
        let d = c.dialog().unwrap();
        assert_eq!((&*d.title, d.message.as_deref()), ("Couldn't Run “Desk”", Some("1 display not connected")));
        c.dismiss_dialog();
        c.delete_window_layout(id);
        c.choose(0);
    });
    r.fake.desk.lock().unwrap().locked.insert(1);
    let id = save(&r, vec![half("paint", 1, Position::Left), half("notes", 1, Position::Left)], None);
    r.app.with(|c| c.run_window_layout(id));
    hears(&r, "Desk — 1 entry skipped · Paint runs as administrator, so its window can’t be moved.");
    assert_eq!(r.calls(1), ["place 2 at 0 0 800 960"], "never opened a second time");
}
#[test]
fn a_capture_goes_to_the_editor_and_describes_the_desktop() {
    let r = rig();
    r.fake.desk.lock().unwrap().open[1].is_minimized = true;
    r.fake.desk.lock().unwrap().front = Some(1);
    r.app.with(|c| c.set_setting(Key::WindowGap, 20.into()));
    r.send("palette.query", json!({ "text": "Create Layout from Current" }));
    r.app.with(|c| c.capture_window_layout());
    r.until(|r| r.app.with(|c| c.windows.layout_edit.is_some()));
    let edit = r.app.with(|c| c.windows.layout_edit.take()).unwrap();
    let l = edit.layout.unwrap();
    assert!(edit.is_capture && !l.uses_preferred_gap && r.app.with(|c| c.windows.layouts.all().is_empty()));
    assert_eq!((&*l.name, l.entries.len(), &*l.entries[0].app), ("Captured Layout", 1, "paint"), "a minimized one is left out");
    // Run again it changes nothing, whatever the gap.
    r.app.with(|c| c.add_window_layout(&l)).unwrap();
    r.app.with(|c| c.run_window_layout(l.id));
    assert_eq!(r.calls(2), ["place 1 at 100 100 800 600", "focus 1"]);
    r.fake.desk.lock().unwrap().open.clear();
    r.app.with(|c| c.capture_window_layout());
    hears(&r, "No windows to capture");
}
#[test]
fn a_deleted_layout_takes_its_shortcut_along_and_the_switches_hide_them_all() {
    let r = rig();
    let id = save(&r, vec![half("paint", 1, Position::Left)], None);
    let listed = |r: &Rig, text: &str| {
        r.send("palette.query", json!({ "text": text }));
        r.titles().contains(&text.to_owned())
    };
    use ajar_core::hotkeys::*;
    let key = KeyShortcut::new(vk::LEFT, Modifiers::CTRL | Modifiers::ALT);
    r.app.with(|c| c.set_hotkey(HotKeyAction::WindowLayout(id), Some(HotKeyBinding::Combo(key))));
    assert!(r.fake.presses(key));
    assert_eq!(r.calls(1), ["place 1 at 0 0 800 960"]);
    assert!(listed(&r, "Desk") && listed(&r, "Create Window Layout"));
    r.app.with(|c| c.set_setting(Key::WindowLayoutsShowInLauncher, false.into()));
    assert!(!listed(&r, "Desk") && !listed(&r, "Create Window Layout"));
    assert!(r.fake.presses(key), "still held");
    r.app.with(|c| c.duplicate_window_layout(id));
    assert_eq!(r.app.with(|c| c.windows.layouts.all().len()), 2);
    r.app.with(|c| {
        c.delete_window_layout(id);
        c.choose(0);
    });
    assert!(!r.fake.presses(key));
}
