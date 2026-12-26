//! Search Menu Bar Items on a made-up app.
mod common;
use ajar_core::menu_search::Node;
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::window_management::Rect;
use ajar_platform::FrontApp;
use common::Rig;
use serde_json::json;

fn leaf(title: &str, caps: &[&str]) -> Node {
    Node { title: title.into(), keycaps: caps.iter().map(|c| c.to_string()).collect(), ..Default::default() }
}
fn menu(title: &str, children: Vec<Node>) -> Node {
    Node { children, ..leaf(title, &[]) }
}
fn rig() -> Rig {
    let r = Rig::expanded();
    r.key("Escape");
    r.app.with(|c| c.set_setting(Key::NavigationEnabled, true.into()));
    *r.fake.menus.lock().unwrap() = vec![
        menu("Window", vec![leaf("Close", &["Alt", "F4"])]),
        menu("File", vec![leaf("New", &["Ctrl", "N"]), menu("Export As", vec![leaf("PDF", &[])])]),
        menu("Edit", vec![leaf("Copy", &["Ctrl", "C"])]),
    ];
    r.fake.desk.lock().unwrap().add(1, "tides", "Harbour", Rect::new(0., 0., 800., 600.));
    *r.fake.front.lock().unwrap() = Some(FrontApp { window: 1, identity: "tides".into(), name: "Tides".into(), ..Default::default() });
    r.fake.take_calls();
    r
}
fn open(r: &Rig) {
    r.app.with(|c| c.search_menus());
    r.until(|r| r.app.with(|c| !c.menus.is_reading));
}
fn body(r: &Rig) -> serde_json::Value {
    r.shell.2.lock().unwrap().clone()
}
fn empty(r: &Rig) -> String {
    body(r)["empty"]["text"].as_str().or(body(r)["empty"].as_str()).unwrap_or_default().to_owned()
}

#[test]
fn items_stand_menu_by_menu_and_a_search_goes_across_them() {
    let r = rig();
    open(&r);
    let headers = |r: &Rig| body(r)["sections"].as_array().unwrap().iter().map(|s| s["title"].clone()).collect::<Vec<_>>();
    assert_eq!(headers(&r), ["File (2 items)", "Edit (1 items)"]);
    assert_eq!(r.titles(), ["New", "PDF", "Copy"]);
    let rows = body(&r)["sections"][0]["rows"].clone();
    assert_eq!((&rows[0]["subtitle"], &rows[0]["caps"]), (&json!(null), &json!(["Ctrl", "N"])));
    assert_eq!(rows[1]["subtitle"], "Export As");
    r.send("palette.query", json!({ "text": "pdf" }));
    assert_eq!(headers(&r), ["Results (1 items)"]);
    assert_eq!(body(&r)["sections"][0]["rows"][0]["subtitle"], "File → Export As");
    r.send("palette.query", json!({ "text": "zzz" }));
    assert_eq!(empty(&r), "No menu items found in Tides");
    r.send("palette.query", json!({ "text": "pdf" }));
    r.fake.take_calls();
    r.key("Enter");
    assert_eq!(r.calls(1), ["press File → Export As → PDF in 1"]);
    assert_eq!(r.view()["visible"], false);
}
#[test]
fn a_menu_that_changed_and_a_window_that_closed_are_told() {
    let told = |change: fn(&Rig)| {
        let r = rig();
        open(&r);
        change(&r);
        r.key("Enter");
        r.until(|r| r.app.with(|c| c.dialog().is_some()));
        r.app.with(|c| c.dialog().map(|d| (d.title.to_string(), d.message.clone().unwrap().to_string()))).unwrap()
    };
    let (title, message) = told(|r| r.fake.menus.lock().unwrap().clear());
    assert_eq!(title, "Couldn't Activate “New”");
    assert_eq!(message, "Its menu changed before the press landed. Search again and retry.");
    let (title, message) = told(|r| r.fake.desk.lock().unwrap().open.clear());
    assert_eq!((&*title, &*message), ("Couldn't Activate Menu Item", "Tides is no longer running."));
}
#[test]
fn each_app_without_items_has_its_own_sentence() {
    let says = |change: fn(&Rig)| {
        let r = rig();
        change(&r);
        open(&r);
        (empty(&r), r.fake.take_calls())
    };
    let read = vec!["read menus of 1".to_owned()];
    assert_eq!(says(|r| r.fake.menus.lock().unwrap().truncate(1)), ("Tides has no menu bar to search".into(), read.clone()));
    let locked = says(|r| r.fake.desk.lock().unwrap().locked.extend([1]));
    assert_eq!(locked, ("It runs as administrator, so its menus can’t be used.".into(), read));
    let excluded = says(|r| r.app.with(|c| c.set_setting(Key::MenuSearchDisabledApps, json!(["tides"]))));
    assert_eq!(excluded, ("Menu search is turned off for Tides".into(), vec![]), "and not read");
    assert_eq!(says(|r| *r.fake.front.lock().unwrap() = None), ("No application to search".into(), vec![]));
}
#[test]
fn the_windows_own_menu_is_listed_when_asked_and_off_means_off() {
    let r = rig();
    r.app.with(|c| c.set_setting(Key::MenuSearchShowsAppleMenu, true.into()));
    open(&r);
    assert_eq!(r.titles(), ["Close", "New", "PDF", "Copy"]);
    r.app.with(|c| c.set_setting(Key::NavigationEnabled, false.into()));
    assert_eq!(r.view()["mode"], "launcher");
    r.app.with(|c| c.search_menus());
    assert_eq!(r.view()["mode"], "launcher");
    r.app.with(|c| c.set_setting(Key::NavigationEnabled, true.into()));
    r.app.with(|c| c.hide_palette(true));
    // What was read is gone with the list, and read anew by the next one.
    assert_eq!(r.app.with(|c| c.menus.count()), 0);
    r.fake.menus.lock().unwrap().truncate(2);
    r.app.with(|c| c.toggle_palette(Some(PaletteMode::MenuSearch)));
    r.until(|r| r.titles().len() == 3);
}
