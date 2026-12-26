//! The row of widgets in the launcher: moving through it, what its cards show, and that nothing runs unseen.

mod common;
use ajar_core::settings::Key;
use ajar_core::widgets::Session;
use ajar_platform::Reply;
use common::Rig;
use serde_json::{json, Value};
use std::time::Duration;

fn layout(slots: &[(&str, usize)]) -> Value {
    let slots: Vec<Value> = slots.iter().map(|(kind, span)| json!({ "kind": kind, "span": span })).collect();
    json!({ "slots": slots, "hidden": false, "hideTitles": false, "zones": ["Europe/London", "Asia/Tokyo", "America/New_York", "Asia/Dhaka"] })
}
fn set(r: &Rig, key: Key, value: Value) {
    r.app.with(|c| c.set_setting(key, value));
}
fn rig(compact: bool, slots: &[(&str, usize)]) -> Rig {
    let r = Rig::new();
    set(&r, Key::CompactMode, compact.into());
    set(&r, Key::ShowWidgetsInCompactMode, true.into());
    set(&r, Key::WidgetLayout, layout(slots));
    r.app.toggle_palette();
    r
}
/// The highlight, and the card that is lit.
fn at(r: &Rig) -> (u64, Option<String>) {
    let view = r.view();
    (view["selection"].as_u64().unwrap(), view["widget"].as_str().map(str::to_owned))
}
fn on(card: &str) -> (u64, Option<String>) {
    (0, Some(card.into()))
}
/// The latest cards the window was told of.
fn cards(r: &Rig) -> Vec<Value> {
    let all = r.shell.0.lock().unwrap();
    let last = all.iter().rev().find_map(|e| e.strip_prefix("widgets "));
    last.map_or(vec![], |e| serde_json::from_str::<Value>(e).unwrap()["cards"].as_array().unwrap().clone())
}
fn content(r: &Rig, kind: &str) -> Value {
    cards(r).into_iter().find(|c| c["kind"] == kind).map_or(Value::Null, |c| c["content"].clone())
}
fn menu(r: &Rig) -> Vec<String> {
    r.view()["menu"]["items"].as_array().map_or(vec![], |all| all.iter().map(|i| i["title"].as_str().unwrap().into()).collect())
}
fn choose(r: &Rig, title: &str) {
    let i = menu(r).iter().position(|t| t == title).unwrap_or_else(|| panic!("no {title} in {:?}", menu(r)));
    r.send("palette.menuRun", json!({ "i": i }));
}
fn stored(r: &Rig) -> Vec<(String, u64)> {
    let all = r.app.with(|c| c.defaults.get(Key::WidgetLayout)["slots"].clone());
    all.as_array().unwrap().iter().map(|s| (s["kind"].as_str().unwrap().into(), s["span"].as_u64().unwrap())).collect()
}
fn track(playing: bool) -> Session {
    Session {
        app: "Player.App".into(),
        app_name: "Player".into(),
        title: "Nocturne".into(),
        artist: "Chopin".into(),
        playing,
        duration: Some(200.0),
        position: Some(20.0),
        can_play: true,
        can_pause: true,
        can_toggle: true,
        can_next: true,
        can_previous: false,
        ..Session::default()
    }
}

#[test]
fn the_highlight_lands_on_the_first_result_and_one_press_up_enters_the_row() {
    let r = rig(false, &[("worldClocks", 6), ("cpu", 6)]);
    assert_eq!(at(&r), (1, None));
    r.key("ArrowUp");
    assert_eq!(at(&r), on("worldClocks"));
    r.key("ArrowRight");
    assert_eq!(at(&r), on("cpu"));
    r.key("ArrowRight");
    assert_eq!(at(&r), on("cpu"), "the row has an end");
    r.key("ArrowLeft");
    r.key("ArrowDown");
    assert_eq!(at(&r), (1, None));
    // A key that is held runs to the first result and no further.
    r.send("palette.key", json!({ "key": "ArrowUp", "repeat": true }));
    assert_eq!(at(&r), (1, None));
}
#[test]
fn a_search_has_no_widgets() {
    let r = rig(false, &[("worldClocks", 12)]);
    let rows = r.titles().len();
    r.send("palette.query", json!({ "text": "note" }));
    assert!(r.view()["selection"] == 0 && r.view()["widget"].is_null());
    r.send("palette.query", json!({ "text": "" }));
    assert_eq!(r.titles().len(), rows);
    assert_eq!(at(&r), (1, None));
}
#[test]
fn the_highlight_stays_on_its_result_when_the_row_comes_or_goes() {
    let r = rig(false, &[]);
    r.key("ArrowDown");
    let name = r.selected();
    set(&r, Key::WidgetLayout, layout(&[("cpu", 12)]));
    assert_eq!((r.selected(), at(&r).0), (name.clone(), 2));
    set(&r, Key::WidgetLayout, layout(&[]));
    assert_eq!((r.selected(), at(&r).0), (name, 1));
}
#[test]
fn compact_search_shows_the_cards_and_nothing_lit() {
    let r = rig(true, &[("worldClocks", 6), ("cpu", 6)]);
    assert_eq!(r.view()["presentation"], "compactWidgets");
    assert_eq!(r.view()["widget"], Value::Null);
    // Nothing is chosen, so there is nothing to act on.
    r.key("ctrl+k");
    assert!(r.view()["menu"].is_null());
    r.fake.take_calls();
    r.key("Enter");
    assert_eq!(r.view()["visible"], true);
    r.key("ArrowUp");
    assert_eq!(at(&r), on("worldClocks"));
    r.key("ctrl+k");
    assert_eq!(menu(&r)[0], "Copy Time · London");
    r.key("Escape");
    r.key("ArrowDown");
    assert_eq!((r.view()["presentation"].clone(), at(&r)), ("expanded".into(), (1, None)));
}
#[test]
fn the_compact_bar_leads_up_into_the_row() {
    let r = rig(true, &[("cpu", 12)]);
    set(&r, Key::ShowWidgetsInCompactMode, false.into());
    assert_eq!(r.view()["presentation"], "compactBar");
    r.key("ArrowUp");
    assert_eq!((r.view()["presentation"].clone(), at(&r)), ("expanded".into(), on("cpu")));
}
#[test]
fn clocks_turn_their_pages_and_copy_the_time() {
    let r = rig(false, &[("worldClocks", 3), ("cpu", 9)]);
    let names = |r: &Rig| {
        content(r, "worldClocks")["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&r), ["London", "Tokyo", "New York"]);
    r.key("ArrowUp");
    r.key("ctrl+shift+ArrowDown");
    assert_eq!(names(&r), ["Dhaka"]);
    r.key("ctrl+shift+ArrowDown");
    assert_eq!(names(&r).len(), 3, "after the last page comes the first");
    r.key("ctrl+shift+ArrowUp");
    assert_eq!(names(&r), ["Dhaka"]);
    assert_eq!(r.view()["primary"]["title"], "Copy Time · Dhaka");
    r.fake.take_calls();
    r.key("Enter");
    r.until(|r| r.events().iter().any(|e| e.contains("Copied to Clipboard")));
    assert!(r.fake.take_calls().iter().any(|c| c.starts_with("copy ") && c.contains(':')));
}
#[test]
fn the_menu_moves_sizes_and_removes_a_card() {
    let r = rig(false, &[("cpu", 6), ("worldClocks", 6)]);
    r.key("ArrowUp");
    r.key("ctrl+k");
    assert_eq!(menu(&r), ["Open Task Manager", "Manage Widgets", "Move Right", "25%", "33%", "67%", "75%", "Remove Widget"]);
    choose(&r, "Move Right");
    assert_eq!(stored(&r), [("worldClocks".into(), 6), ("cpu".into(), 6)]);
    assert_eq!(at(&r), on("cpu"), "the highlight goes with the card");
    r.key("ctrl+=");
    assert_eq!(stored(&r), [("worldClocks".into(), 4), ("cpu".into(), 8)]);
    r.key("ctrl+-");
    r.key("ctrl+-");
    assert_eq!(stored(&r), [("worldClocks".into(), 8), ("cpu".into(), 4)]);
    r.key("ctrl+k");
    choose(&r, "Remove Widget");
    assert_eq!((stored(&r), at(&r)), (vec![("worldClocks".into(), 12)], on("worldClocks")));
}
#[test]
fn graphs_open_the_task_manager_and_are_read_only_while_they_show() {
    let r = rig(false, &[("cpu", 12)]);
    r.until(|r| content(r, "cpu")["lines"][0]["runs"][0].as_array().is_some_and(|l| l.len() >= 2));
    r.key("ArrowUp");
    r.key("Enter");
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("taskmgr.exe")));
    assert_eq!(r.view()["visible"], false);
    // The reading under way ends, and no other follows.
    std::thread::sleep(Duration::from_millis(50));
    r.fake.take_calls();
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(r.fake.take_calls(), Vec::<String>::new());
}
#[test]
fn a_row_scrolled_out_of_sight_rests() {
    let r = rig(false, &[("cpu", 12)]);
    r.send("palette.widgetsSeen", json!({ "on": false }));
    std::thread::sleep(Duration::from_millis(50));
    r.fake.take_calls();
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(r.fake.take_calls(), Vec::<String>::new());
    r.send("palette.widgetsSeen", json!({ "on": true }));
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.starts_with("counters")));
}
#[test]
fn the_player_shows_what_plays_and_is_told_what_to_do() {
    let r = rig(false, &[("nowPlaying", 12)]);
    r.until(|r| content(r, "nowPlaying")["title"] == "Nothing playing");
    r.key("ArrowUp");
    assert_eq!(r.view()["primary"]["title"], "Open Media Player");
    *r.fake.playing.lock().unwrap() = Some(track(true));
    r.app.with(|c| c.hide_palette(false));
    r.app.toggle_palette();
    r.until(|r| content(r, "nowPlaying")["title"] == "Nocturne");
    r.key("ArrowUp");
    assert_eq!(r.view()["primary"]["title"], "Pause");
    r.key("ctrl+k");
    assert_eq!(menu(&r), ["Pause", "Next Track", "Manage Widgets", "Remove Widget"]);
    r.fake.take_calls();
    choose(&r, "Next Track");
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("Next")));
}
#[test]
fn the_weather_is_fetched_once_told_who_asks_and_kept() {
    let r = Rig::new();
    let (url, asked) = ("https://api.met.no/weatherapi/locationforecast/2.0/compact?lat=23.71&lon=90.407", |r: &Rig| {
        r.fake.calls.lock().unwrap().iter().filter(|c| c.starts_with("fetch")).count()
    });
    let hour = |h: u32| {
        let at = ajar_app::calculator::instant((r.app.with(|c| c.now()) / 3600.0).floor() * 3600.0 + f64::from(h) * 3600.0);
        json!({ "time": at.to_string(), "data": {
            "instant": { "details": { "air_temperature": 20.4 + f64::from(h) } },
            "next_1_hours": { "summary": { "symbol_code": "clearsky_day" } } } })
    };
    let body = json!({ "properties": { "timeseries": (0..6).map(hour).collect::<Vec<_>>() } }).to_string().into_bytes();
    set(&r, Key::CompactMode, false.into());
    set(&r, Key::WidgetLayout, layout(&[("weather", 6), ("cpu", 6)]));
    r.app.toggle_palette();
    assert_eq!(content(&r, "weather")["detail"], "Choose City");
    assert_eq!(asked(&r), 0, "nothing is asked for before a city is chosen");
    set(&r, Key::WeatherPlace, json!({ "city": "Dhaka", "latitude": 23.71, "longitude": 90.407, "zone": "Asia/Dhaka" }));
    r.until(|r| content(r, "weather")["title"] == "Weather unavailable");
    r.key("ArrowUp");
    assert_eq!(r.view()["primary"]["title"], "Retry");
    r.fake.replies.lock().unwrap().insert(url.into(), Reply { status: 200, body, ..Default::default() });
    r.key("Enter");
    r.until(|r| content(r, "weather")["city"] == "Dhaka");
    let c = content(&r, "weather");
    assert!(c["first"]["temperature"].as_str().unwrap().starts_with(['2', '6']), "{c}");
    assert_eq!(c["hours"].as_array().unwrap().len(), 3);
    let before = asked(&r);
    r.app.with(|c| c.hide_palette(false));
    r.app.toggle_palette();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!((asked(&r), content(&r, "weather")["city"].clone()), (before, "Dhaka".into()));
}
#[test]
fn notes_are_listed_opened_and_kept_private_on_request() {
    let r = Rig::new();
    let folder = r.app.with(|c| c.notes_folder());
    std::fs::create_dir_all(&folder).unwrap();
    for name in ["Plans", "Groceries", "Books"] {
        std::fs::write(folder.join(format!("{name}.md")), format!("# {name}")).unwrap();
    }
    set(&r, Key::CompactMode, false.into());
    set(&r, Key::NotesEnabled, false.into());
    set(&r, Key::WidgetLayout, layout(&[("notes", 6), ("cpu", 6)]));
    r.app.toggle_palette();
    assert_eq!(content(&r, "notes")["title"], "Notes is off");
    set(&r, Key::NotesEnabled, true.into());
    r.until(|r| content(r, "notes")["rows"].as_array().is_some_and(|a| a.len() == 3));
    let mut hidden = layout(&[("notes", 6), ("cpu", 6)]);
    hidden["hideTitles"] = true.into();
    set(&r, Key::WidgetLayout, hidden);
    assert_eq!((content(&r, "notes")["title"].clone(), content(&r, "notes")["detail"].clone()), ("Notes".into(), "3".into()));
    r.key("ArrowUp");
    r.key("ctrl+k");
    assert!(!menu(&r).contains(&"Plans".into()));
    r.key("Escape");
    set(&r, Key::WidgetLayout, layout(&[("notes", 6), ("cpu", 6)]));
    r.key("ctrl+k");
    choose(&r, "Plans");
    r.until(|r| r.events().iter().any(|e| e.starts_with("window notes")));
}

// ---- The settings page

fn settings(r: &Rig, command: &str, args: Value) {
    r.app.handle("settings", &format!("settings.{command}"), args).unwrap();
}
fn page(r: &Rig) -> Value {
    let all = r.shell.0.lock().unwrap();
    all.iter().rev().find_map(|e| e.strip_prefix("page ")).map_or(Value::Null, |e| serde_json::from_str(e).unwrap())
}
/// Uses a line's control, the one that says `title` or stands at `n`.
fn act(r: &Rig, group: &str, line: &str, n: usize, value: Value) {
    let page = page(r);
    let g =
        page["groups"].as_array().unwrap().iter().find(|g| g["name"] == group).unwrap_or_else(|| panic!("no {group}")).clone();
    let l =
        g["lines"].as_array().unwrap().iter().find(|l| l["id"].as_str().unwrap().ends_with(&format!("/{line}"))).unwrap().clone();
    settings(r, "act", json!({ "id": l["controls"][n]["id"], "value": value }));
}
#[test]
fn settings_add_replace_and_undo() {
    let r = Rig::new();
    settings(&r, "ready", json!({}));
    settings(&r, "select", json!({ "tab": "widgets" }));
    let gallery = |r: &Rig| {
        let groups = page(r)["groups"].as_array().unwrap().clone();
        groups.iter().find(|g| g["name"] == "Widget Gallery").unwrap()["lines"][0]["cards"].as_array().unwrap().clone()
    };
    let at = |r: &Rig, title: &str| gallery(r).iter().position(|c| c["title"] == title).unwrap();
    for title in ["Weather", "Notes", "Now Playing", "Memory Usage"] {
        act(&r, "Widget Gallery", "gallery", at(&r, title), Value::Null);
    }
    assert_eq!(stored(&r).iter().map(|s| s.1).collect::<Vec<_>>(), [3, 3, 3, 3]);
    // Four are the most there can be, so the next one takes another's place.
    act(&r, "Widget Gallery", "gallery", at(&r, "World Clocks"), "notes".into());
    assert_eq!(stored(&r)[1].0, "worldClocks");
    act(&r, "Widgets", "launcher", 0, Value::Null);
    assert_eq!(stored(&r)[1].0, "notes");
    let titles: Vec<String> = gallery(&r).iter().map(|c| c["title"].as_str().unwrap().into()).collect();
    assert!(!titles.contains(&"Flight Tracker".into()), "{titles:?}");
}
#[test]
fn settings_find_the_city() {
    let r = Rig::new();
    let answer = json!({ "results": [
        { "name": "Dhaka Airport", "feature_code": "AIRP", "latitude": 1, "longitude": 1, "timezone": "Asia/Dhaka" },
        { "name": "Dhaka", "feature_code": "PPLC", "latitude": 23.7104, "longitude": 90.40744, "timezone": "Asia/Dhaka", "country": "Bangladesh" } ] });
    let url = ajar_core::widgets::city::address("dhaka", "en");
    r.fake.pages.lock().unwrap().insert(url, answer.to_string().into_bytes());
    set(&r, Key::WidgetLayout, layout(&[("weather", 12)]));
    settings(&r, "ready", json!({}));
    settings(&r, "select", json!({ "tab": "widgets" }));
    r.fake.take_calls();
    for text in ["d", "dh", "dhaka"] {
        act(&r, "Weather", "city", 0, json!({ "act": "query", "text": text }));
    }
    act(&r, "Weather", "city", 0, json!({ "act": "submit" }));
    r.until(|r| r.app.with(|c| c.defaults.get(Key::WeatherPlace)["city"] == "Dhaka"));
    let fetched: Vec<String> = r.fake.take_calls().into_iter().filter(|c| c.starts_with("fetch")).collect();
    assert_eq!(fetched.len(), 1, "typing that goes on is not sent: {fetched:?}");
}
#[test]
fn the_command_opens_the_page() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "manage widgets" }));
    assert_eq!(r.selected(), "Manage Widgets");
    r.key("Enter");
    settings(&r, "ready", json!({}));
    assert_eq!(page(&r)["tab"], "widgets");
}
