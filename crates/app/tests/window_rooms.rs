//! Making, choosing and entering rooms on the made-up desktop.
mod common;
use ajar_core::settings::Key;
use ajar_core::window_management::rooms::layout::RoomLayout;
use ajar_core::window_management::rooms::{minimums, Room, RoomWindow};
use ajar_core::window_management::Rect;
use ajar_platform::{AppInfo, FrontApp};
use common::Rig;
use serde_json::json;
use uuid::Uuid;

/// Paint with two windows, Notes and Mail with one each, and Music not running.
fn rig() -> Rig {
    let r = Rig::expanded();
    r.app.with(|c| c.set_setting(Key::WindowManagementEnabled, true.into()));
    let app = |name: &str| AppInfo { id: name.into(), name: name.into(), target: format!("{name}.lnk"), identity: Some(name.into()), ..Default::default() };
    *r.fake.apps.lock().unwrap() = ["paint", "notes", "mail", "music"].map(app).into();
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
        d.add(3, "paint", "Harbour", Rect::new(200., 200., 700., 500.));
        d.add(4, "mail", "Inbox", Rect::new(300., 100., 900., 700.));
        d.starts.insert("music".into(), 5);
    }
    *r.fake.front.lock().unwrap() = Some(FrontApp { window: 1, identity: "paint".into(), ..Default::default() });
    r.send("palette.query", json!({ "text": "" }));
    r.fake.take_calls();
    r.events();
    r
}
fn member(app: &str, title: &str, window: Option<isize>) -> RoomWindow {
    RoomWindow { title: title.into(), window, ..RoomWindow::new(app) }
}
fn add(r: &Rig, name: &str, windows: Vec<RoomWindow>) -> Uuid {
    r.app.with(|c| c.add_room(&Room::new(name, windows))).unwrap().id
}
fn boats_and_tides(r: &Rig) -> Uuid {
    add(r, "Harbour", vec![member("paint", "Boats", Some(1)), member("notes", "Tides", Some(2))])
}
fn hears(r: &Rig, text: &str) {
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.contains(text)));
}
fn idle(r: &Rig) {
    r.until(|r| r.app.with(|c| !c.rooms.is_busy()));
}
fn minimized(r: &Rig) -> Vec<isize> {
    let mut all: Vec<isize> = r.fake.desk.lock().unwrap().open.iter().filter(|w| w.is_minimized).map(|w| w.window).collect();
    all.sort();
    all
}
/// Switch Room, once it has read the desktop.
fn switch_room(r: &Rig) {
    r.app.with(|c| c.show_rooms());
    r.until(|r| r.app.with(|c| c.rooms.is_read()));
}
fn last_preview(r: &Rig) -> serde_json::Value {
    let events = r.shell.0.lock().unwrap();
    events.iter().rev().find_map(|e| e.strip_prefix("preview ")).map(|p| serde_json::from_str(p).unwrap()).unwrap_or_default()
}

#[test]
fn entering_places_the_room_and_puts_everything_else_away() {
    let r = rig();
    let id = boats_and_tides(&r);
    r.send("palette.query", json!({ "text": "Harbour" }));
    r.key("Enter");
    hears(&r, r#""tone":"room""#);
    idle(&r);
    assert_eq!(r.fake.take_calls(), ["place 1 at 0 0 960 960", "place 2 at 960 0 640 960", "minimize 3", "stack [1, 2]", "minimize 4"]);
    let events = r.events();
    assert!(events.contains(&"hide false".into()), "{events:?}");
    let hud = events.iter().find(|e| e.starts_with("hud")).unwrap();
    assert!(hud.contains(r#""message":"Harbour""#) && hud.matches(r#""t":"file""#).count() == 2, "{hud}");
    assert_eq!(r.app.with(|c| (c.rooms.current, c.rooms.store.get(id).unwrap().last_entered_at.is_some())), (Some(id), true));
}
#[test]
fn a_member_that_is_closed_is_opened_and_waited_for() {
    let r = rig();
    let id = add(&r, "Studio", vec![member("paint", "Boats", None), member("music", "", None), member("gone", "", None)]);
    r.app.with(|c| c.enter_room(id));
    hears(&r, "Studio — gone not open");
    idle(&r);
    let calls = r.fake.take_calls();
    assert_eq!(calls[0], "open music.lnk");
    assert!(calls.iter().any(|c| c.starts_with("place 5 ")), "{calls:?}");
    assert!(calls.contains(&"stack [1, 5]".into()), "{calls:?}");
}
#[test]
fn with_nothing_open_it_says_so_and_leaves_the_rest_alone() {
    let r = rig();
    let id = add(&r, "Attic", vec![member("gone", "", None)]);
    r.app.with(|c| c.enter_room(id));
    r.until(|r| r.app.with(|c| c.dialog().is_some()));
    r.app.with(|c| {
        let d = c.dialog().unwrap();
        assert_eq!(&*d.title, "Couldn't Enter “Attic”");
        assert_eq!(d.message.as_deref(), Some("None of its windows are open. Open them, then choose them again."));
        assert_eq!(c.rooms.current, None);
    });
    assert!(r.fake.take_calls().is_empty());
}
#[test]
fn an_app_out_of_reach_is_named_and_nothing_is_put_away() {
    let r = rig();
    let id = boats_and_tides(&r);
    r.fake.desk.lock().unwrap().locked.insert(2);
    r.app.with(|c| c.enter_room(id));
    r.until(|r| r.app.with(|c| c.dialog().is_some()));
    let told = r.app.with(|c| c.dialog().unwrap().message.clone());
    assert_eq!(told.as_deref(), Some("Paint runs as administrator, so its window can’t be moved."));
    assert_eq!(minimized(&r), [0isize; 0]);
}
#[test]
fn an_app_that_stays_large_teaches_its_size_and_the_room_is_laid_out_again() {
    let r = rig();
    r.fake.desk.lock().unwrap().least = (700.0, 100.0);
    let id = boats_and_tides(&r);
    r.app.with(|c| c.enter_room(id));
    idle(&r);
    assert_eq!(r.app.with(|c| minimums(&c.defaults).get("notes").copied()), Some((700.0, 0.0)));
    let d = r.fake.desk.lock().unwrap();
    let (a, b) = (d.windows[&1].frame, d.windows[&2].frame);
    assert!(a.right() <= b.x && b.right() <= 1600.0, "{a:?} {b:?}");
}
#[test]
fn going_from_room_to_room_and_switching_the_feature_off_loses_no_window() {
    let r = rig();
    let first = boats_and_tides(&r);
    let post = add(&r, "Post", vec![member("mail", "Inbox", Some(4))]);
    // Put away by hand, so it stays there.
    r.fake.desk.lock().unwrap().add(9, "chess", "", Rect::new(0., 0., 400., 400.));
    r.fake.desk.lock().unwrap().open.last_mut().unwrap().is_minimized = true;
    r.app.with(|c| c.enter_room(first));
    idle(&r);
    assert_eq!(minimized(&r), [3, 4, 9]);
    r.app.with(|c| c.enter_room(post));
    idle(&r);
    assert_eq!(minimized(&r), [1, 2, 3, 9]);
    r.app.with(|c| c.enter_previous_room());
    idle(&r);
    assert_eq!((minimized(&r), r.app.with(|c| c.rooms.current)), (vec![3, 4, 9], Some(first)));
    r.app.with(|c| c.set_setting(Key::WindowManagementEnabled, false.into()));
    idle(&r);
    assert_eq!((minimized(&r), r.app.with(|c| c.rooms.current)), (vec![9], None));
}
#[test]
fn windows_put_away_come_back_as_the_app_quits_and_after_it_was_ended() {
    let r = rig();
    let id = boats_and_tides(&r);
    r.app.with(|c| c.enter_room(id));
    idle(&r);
    r.app.flush();
    // The next one starts with the same data, as after a crash.
    let data = ajar_app::DataDir::new(r._dir.path());
    let _next = ajar_app::App::new(r.fake.clone(), std::sync::Arc::new(common::Shell::default()), data, "0.1.0");
    r.until(|r| minimized(r) == [4]);
    r.app.with(|c| c.enter_room(id));
    idle(&r);
    assert_eq!(minimized(&r), [3, 4]);
    r.app.bring_back_parked_windows();
    assert_eq!(minimized(&r), [4], "other apps stay where the taskbar has them");
}
#[test]
fn the_commands_that_need_a_room_say_so() {
    let r = rig();
    r.app.with(|c| c.enter_previous_room());
    hears(&r, "No room to go back to");
    r.app.with(|c| c.tidy_current_room());
    hears(&r, "Enter a room first");
    switch_room(&r);
    r.key("ctrl+n");
    hears(&r, "Type a name for the room first");
}
#[test]
fn switch_room_lists_the_last_entered_first_and_offers_what_is_typed() {
    let r = rig();
    let first = boats_and_tides(&r);
    add(&r, "Atlas", vec![member("mail", "Inbox", Some(4)), member("mail", "", None)]);
    r.app.with(|c| c.enter_room(first));
    idle(&r);
    switch_room(&r);
    assert_eq!(r.titles(), ["Harbour", "Atlas"]);
    let rows = r.shell.2.lock().unwrap()["sections"][0]["rows"].clone();
    assert_eq!(rows[0]["subtitle"], "Current · 2 windows · paint, notes");
    assert_eq!((&rows[1]["subtitle"], &rows[1]["trailing"]), (&json!("2 windows · mail"), &json!("Auto")));
    r.send("palette.query", json!({ "text": "harb" }));
    assert_eq!(r.titles(), ["Harbour", "Create Room “harb”"]);
    r.send("palette.query", json!({ "text": "notes" }));
    assert_eq!(r.titles()[0], "Harbour", "found by its apps too");
    r.send("palette.query", json!({ "text": "ATLAS" }));
    assert_eq!(r.titles(), ["Atlas", "Choose Windows for “Atlas”"]);
    r.key("ArrowDown");
    assert_eq!(r.view()["primary"]["title"], "Choose Windows");
    assert_eq!(r.view()["actions"], false);
}
#[test]
fn tab_goes_through_the_layouts_and_the_preview_follows() {
    let r = rig();
    let id = boats_and_tides(&r);
    switch_room(&r);
    let first = last_preview(&r);
    let ids = |p: &serde_json::Value| p["cards"].as_array().unwrap().iter().map(|c| c["id"].clone()).collect::<Vec<_>>();
    assert_eq!(ids(&first), ["2", "1"], "the main window last, on top");
    assert_eq!(first["cards"][1]["frame"], json!([[0.0, 0.0], [960.0, 960.0]]));
    r.key("Tab");
    let next = r.app.with(|c| c.rooms.store.get(id).unwrap().layout_on(Some("UUID-1")));
    assert_ne!(next, RoomLayout::Auto);
    assert_ne!(last_preview(&r)["cards"], first["cards"]);
    r.key("shift+Tab");
    assert_eq!(r.app.with(|c| c.rooms.store.get(id).unwrap().layout_on(Some("UUID-1"))), RoomLayout::Auto);
    assert_eq!(r.view()["mode"], "rooms", "Tab never leaves the screen");
    // Another row has nothing to preview.
    r.send("palette.query", json!({ "text": "zzz" }));
    assert_eq!(last_preview(&r), json!({ "leaves": "exit" }));
    r.key("Tab");
    assert_eq!(r.view()["mode"], "rooms");
    r.send("palette.query", json!({ "text": "" }));
    r.key("Enter");
    idle(&r);
    assert_eq!(last_preview(&r), json!({ "leaves": "settle" }));
    assert!(!r.events().iter().any(|e| e.starts_with("hud")), "the preview has said it");
}
#[test]
fn a_new_room_is_picked_window_by_window() {
    let r = rig();
    switch_room(&r);
    r.send("palette.query", json!({ "text": "Sea" }));
    r.key("Enter");
    assert_eq!((r.view()["mode"].clone(), r.view()["primary"]["title"].clone()), (json!("roomWindows"), json!("Add to “Sea”")));
    r.until(|r| r.titles().len() == 4);
    assert_eq!(r.titles(), ["Boats", "Tides", "Harbour", "Inbox"]);
    r.key("ctrl+Enter");
    hears(&r, "Pick at least one window or app for the room");
    r.key("ArrowDown");
    r.key("Enter");
    assert_eq!(r.view()["primary"]["title"], "Remove from “Sea”");
    r.send("palette.query", json!({ "text": "mus" }));
    assert_eq!(r.titles(), ["music"]);
    r.key("Enter");
    r.send("palette.query", json!({ "text": "" }));
    let rows = r.shell.2.lock().unwrap()["sections"][0]["rows"].clone();
    let places: Vec<_> = rows.as_array().unwrap().iter().map(|r| r["place"].clone()).collect();
    assert_eq!(places, [0, 1, 0, 0, 2], "a picked app keeps its row");
    assert_eq!(rows[4]["trailing"], "App · Opens with the room");
    assert_eq!(last_preview(&r)["cards"].as_array().unwrap().len(), 2);
    r.key("Tab");
    assert_eq!(r.view()["mode"], "roomWindows");
    r.key("ctrl+Enter");
    idle(&r);
    let room = r.app.with(|c| c.rooms.store.named("sea").cloned()).unwrap();
    let apps: Vec<&str> = room.windows.iter().map(|w| &*w.app).collect();
    assert_eq!((apps, room.windows[0].window), (vec!["notes", "music"], Some(2)));
    assert_eq!(r.app.with(|c| c.rooms.current), Some(room.id));
}
#[test]
fn an_edited_room_starts_with_its_windows_picked() {
    let r = rig();
    let twice = member("chess", "", None);
    let id = add(&r, "Harbour", vec![member("notes", "Tides", Some(2)), twice.clone(), twice]);
    switch_room(&r);
    r.app.with(|c| c.edit_room_windows(id));
    use ajar_app::window_rooms::Pick;
    assert_eq!(r.app.with(|c| c.rooms.picked.clone()), [Pick::Window(2), Pick::App("chess".into())]);
    assert_eq!(r.view()["primary"]["title"], "Add to “Harbour”");
    r.key("Enter");
    r.key("ctrl+Enter");
    hears(&r, "Harbour — chess not open");
    let apps: Vec<String> = r.app.with(|c| c.rooms.store.get(id).unwrap().windows.iter().map(|w| w.app.clone()).collect());
    assert_eq!(apps, ["notes", "chess", "paint"]);
}
#[test]
fn an_unavailable_member_can_be_removed_without_losing_other_picks() {
    let r = rig();
    let id = add(&r, "Harbour", vec![member("notes", "Tides", Some(2)), member("mail", "Inbox", Some(4)), member("mail", "Sent", None)]);
    r.fake.desk.lock().unwrap().locked.insert(4);
    switch_room(&r);
    r.app.with(|c| c.edit_room_windows(id));
    r.key("ctrl+Enter");
    hears(&r, "Couldn't save the room");
    assert_eq!(r.app.with(|c| c.rooms.store.get(id).unwrap().windows.len()), 3);
    r.app.with(|c| c.toggle_pick(ajar_app::window_rooms::Pick::App("mail".into())));
    r.key("ctrl+Enter");
    idle(&r);
    assert_eq!(r.app.with(|c| c.rooms.store.get(id).unwrap().windows.len()), 1);
}
#[test]
fn an_arrangement_made_by_hand_is_remembered() {
    let r = rig();
    let id = boats_and_tides(&r);
    {
        let mut d = r.fake.desk.lock().unwrap();
        d.windows.get_mut(&1).unwrap().frame = Rect::new(800., 0., 800., 960.);
        d.windows.get_mut(&2).unwrap().frame = Rect::new(0., 0., 800., 960.);
    }
    switch_room(&r);
    r.app.with(|c| c.remember_room(id));
    hears(&r, "Harbour — remembered as ");
    let room = r.app.with(|c| c.rooms.store.get(id).cloned()).unwrap();
    assert_eq!(room.windows[0].app, "notes", "the one on the left leads now");
    assert_ne!(room.layout_on(Some("UUID-1")), RoomLayout::Auto);
    let attic = add(&r, "Attic", vec![member("gone", "", None)]);
    r.app.with(|c| c.remember_room(attic));
    hears(&r, "None of Attic’s windows are open");
}
#[test]
fn a_deleted_room_takes_its_shortcut_along_and_the_switch_hides_them_all() {
    let r = rig();
    let id = boats_and_tides(&r);
    use ajar_core::hotkeys::*;
    let key = KeyShortcut::new(vk::LEFT, Modifiers::CTRL | Modifiers::ALT);
    r.app.with(|c| c.set_hotkey(HotKeyAction::WindowRoom(id), Some(HotKeyBinding::Combo(key))));
    let listed = |r: &Rig, text: &str| {
        r.send("palette.query", json!({ "text": text }));
        r.titles().contains(&text.to_owned())
    };
    assert!(listed(&r, "Harbour") && listed(&r, "Switch Room"));
    r.app.with(|c| c.set_setting(Key::WindowRoomsShowInLauncher, false.into()));
    assert!(!listed(&r, "Harbour") && !listed(&r, "Switch Room"));
    assert!(r.fake.presses(key), "still held");
    r.until(|r| r.app.with(|c| c.rooms.current == Some(id)));
    idle(&r);
    switch_room(&r);
    r.key("ctrl+alt+x");
    r.app.with(|c| {
        assert_eq!(c.dialog().unwrap().message.as_deref(), Some("Its windows stay open. Its shortcut goes with it."));
        c.choose(0);
        assert_eq!(c.rooms.current, None);
    });
    assert!(!r.fake.presses(key));
}
