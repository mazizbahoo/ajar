//! Drives the whole app the way a person would, on the made-up computer.
mod common;
use ajar_app::*;
use ajar_core::launcher::Fallback;
use ajar_core::palette::{PaletteMode, Presentation};
use ajar_core::settings::Key;
use common::Rig;
use serde_json::{json, Value};
use std::time::Duration;

#[test]
fn compact_first_then_typing_expands_and_escape_collapses() {
    let r = Rig::new();
    r.app.toggle_palette();
    assert_eq!(r.events().last().unwrap(), "show 750x56");
    assert_eq!(r.view()["presentation"], json!(Presentation::CompactBar));
    r.send("palette.query", json!({ "text": "note" }));
    assert_eq!(r.events(), ["resize 750x475"]);
    assert_eq!(r.titles()[0], "Notepad");
    r.key("Escape");
    assert_eq!(r.view()["query"], "");
    assert_eq!(r.events(), ["resize 750x56"]);
    r.key("ArrowDown");
    assert_eq!(r.events(), ["resize 750x475"]);
    r.key("Escape");
    r.key("Escape");
    assert_eq!(r.events().last().unwrap(), "hide true");
}

#[test]
fn return_opens_the_best_match_and_learns_it() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "cal" }));
    let first = r.titles()[0].clone();
    let i = r.titles().iter().position(|t| t == "Calendar").unwrap();
    for _ in 0..i {
        r.key("ArrowDown");
    }
    assert_eq!(r.selected(), "Calendar");
    r.key("Enter");
    assert_eq!(r.calls(1), ["open C:\\ProgramData\\Start Menu\\Calendar.lnk"]);
    assert_eq!(r.events().last().unwrap(), "hide false");
    r.app.toggle_palette();
    assert_eq!(r.view()["query"], "", "the palette pops to root at once by default");
    r.send("palette.query", json!({ "text": "cal" }));
    assert_eq!(r.titles()[0], "Calendar", "the choice outranks {first}");
}

#[test]
fn favorites_toggle_move_and_answer_their_digits() {
    let r = Rig::expanded();
    for name in ["Paint", "Photos"] {
        let i = r.titles().iter().position(|t| t == name).unwrap();
        r.send("palette.actionsAt", json!({ "i": i }));
        let menu = r.view()["menu"].clone();
        assert_eq!(menu["header"], name);
        assert!(menu["items"].as_array().unwrap().iter().any(|m| m["title"] == "Add to Favorites"));
        r.key("ctrl+shift+f");
        assert!(r.view()["menu"].is_null());
    }
    assert_eq!(r.titles()[..2], ["Paint", "Photos"]);
    assert_eq!(r.selected(), "Paint", "the highlight goes to the first favorite");
    r.key("ctrl+alt+ArrowDown");
    assert_eq!(r.titles()[..2], ["Photos", "Paint"]);
    assert_eq!(r.selected(), "Paint");
    r.key("ctrl+1");
    assert_eq!(r.calls(1), ["open C:\\ProgramData\\Start Menu\\Photos.lnk"]);
}

#[test]
fn the_actions_menu_searches_runs_and_closes() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "edge" }));
    assert_eq!(r.selected(), "Microsoft Edge");
    r.key("ctrl+k");
    let titles = |r: &Rig| -> Vec<String> {
        r.view()["menu"]["items"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap().into()).collect()
    };
    assert_eq!(
        titles(&r),
        ["Open Application", "Show in Explorer", "Add to Favorites", "Hide from Search", "Restart Application", "Quit Application", "Force Quit Application", "Uninstall Application"]
    );
    r.send("palette.menuQuery", json!({ "text": "quit" }));
    assert_eq!(titles(&r), ["Quit Application", "Force Quit Application"]);
    r.key("Escape");
    assert_eq!(titles(&r).len(), 8);
    r.send("palette.menuQuery", json!({ "text": "quit" }));
    r.key("Enter");
    assert_eq!(r.calls(1), ["quit microsoft edge Polite"]);
}

#[test]
fn hiding_a_row_keeps_the_place() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "applications" }));
    r.key("ArrowDown");
    let next = r.titles()[2].clone();
    r.key("ctrl+shift+h");
    assert_eq!(r.selected(), next);
}

#[test]
fn preferences_and_learning_survive_a_restart() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "paint" }));
    r.key("ctrl+shift+f");
    r.key("Enter");
    r.app.flush();
    let again = App::new(r.fake.clone(), r.shell.clone(), DataDir::new(r._dir.path()), "0.1.0");
    again.with(|c| {
        assert!(ajar_core::launcher::Favorites::keys(&c.defaults).contains(&"paint".to_owned()));
        assert!(c.ranking.has_ranking("paint"));
        assert_eq!(c.palette.mode(), PaletteMode::Launcher);
    });
}

#[test]
fn the_background_follows_windows_unless_told_otherwise() {
    let r = Rig::new();
    let translucent = |r: &Rig| r.app.with(|c| c.look().translucent);
    assert!(translucent(&r));
    r.fake.appearance.lock().unwrap().transparency = false;
    r.app.appearance_changed();
    assert!(!translucent(&r));
    assert!(r.events().iter().any(|e| e.starts_with("look ")), "open windows hear it at once");
    r.fake.appearance.lock().unwrap().transparency = true;
    r.app.appearance_changed();
    r.send("settings.set", json!({ "key": "background", "value": "solid" }));
    assert!(!translucent(&r));
    r.send("settings.set", json!({ "key": "background", "value": "translucent" }));
    assert!(translucent(&r));
    r.fake.appearance.lock().unwrap().transparency = false;
    r.app.appearance_changed();
    assert!(translucent(&r), "chosen here, it needs nothing from Windows");
    r.fake.appearance.lock().unwrap().high_contrast = true;
    r.app.appearance_changed();
    assert!(!translucent(&r));
}

#[test]
fn shift_escape_goes_to_root_search_from_anywhere() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "edge" }));
    r.key("ctrl+k");
    r.key("shift+Escape");
    assert!(r.view()["menu"].is_null());
    assert_eq!(r.view()["query"], "");
    assert_eq!(r.view()["visible"], true);
}

// ---- The calculator and its neighbours

fn wait_for(r: &Rig, f: impl Fn(&Value) -> bool) -> Value {
    r.until(|r| f(&r.view()));
    r.view()
}
fn card(r: &Rig) -> Value {
    r.shell.2.lock().unwrap()["sections"][0]["rows"][0]["card"].clone()
}
fn type_text(r: &Rig, text: &str) {
    r.app.handle("palette", "palette.query", json!({ "text": text })).unwrap();
}
fn press(r: &Rig, key: &str, ctrl: bool, shift: bool) {
    r.app.handle("palette", "palette.key", json!({ "key": key, "ctrl": ctrl, "shift": shift })).unwrap();
}
/// Control keys the original pairs with ⌃.
fn press_alt(r: &Rig, key: &str, shift: bool) {
    r.app.handle("palette", "palette.key", json!({ "key": key, "ctrl": true, "alt": true, "shift": shift })).unwrap();
}

#[test]
fn a_sum_leads_the_results_and_enter_copies_it() {
    let r = Rig::expanded();
    type_text(&r, "1000 + 250");
    assert_eq!(card(&r)["right"], json!([["1,250", false]]));
    assert_eq!(r.view()["selection"], 0);
    assert_eq!(r.view()["primary"]["title"], "Copy Answer");
    press(&r, "Enter", false, false);
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c == "copy 1250"));
    r.app.with(|c| assert_eq!(c.calc.history.entries()[0].result, "1,250"));
}
#[test]
fn ctrl_enter_chains_the_answer_and_a_clock_does_not_chain() {
    let r = Rig::expanded();
    type_text(&r, "12 * 12");
    press(&r, "Enter", true, false);
    assert_eq!((&r.view()["query"], &r.view()["visible"]), (&json!("144"), &json!(true)));
    type_text(&r, "time in tokyo");
    press(&r, "Enter", true, false);
    assert_eq!(r.view()["query"], "time in tokyo");
    type_text(&r, "2 + 3");
    press(&r, "Enter", true, true);
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c == "copy 2 + 3 = 5"));
}
#[test]
fn a_colour_shows_its_card_and_offers_every_notation() {
    let r = Rig::expanded();
    type_text(&r, "#ff5733");
    assert_eq!(card(&r)["css"], "rgba(255, 87, 51, 1)");
    assert_eq!(r.view()["primary"]["title"], "Copy Color");
    r.app.handle("palette", "palette.actions", Value::Null).unwrap();
    let menu = r.view()["menu"].clone();
    assert_eq!(menu["header"], "Copy Color as…");
    assert_eq!(menu["items"].as_array().unwrap().len(), 4);
    assert_eq!(menu["items"][1]["detail"], "rgba(255, 87, 51, 1)");
    r.app.handle("palette", "palette.menuRun", json!({ "i": 1 })).unwrap();
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c == "copy rgba(255, 87, 51, 1)"));
}
#[test]
fn a_conversion_fetches_rates_once_and_only_when_asked() {
    let r = Rig::expanded();
    type_text(&r, "2 + 2");
    let page = br#"{"data":{"currency":"USD","rates":{"EUR":"0.9"}}}"#.to_vec();
    r.fake.pages.lock().unwrap().insert(ajar_app::calculator::RATES_URL.into(), page);
    type_text(&r, "10 usd to eur");
    assert_eq!(card(&r)["message"], "Fetching exchange rates…");
    assert_eq!(r.view()["primary"], Value::Null);
    r.until(|r| card(r)["right"] == json!([["9.00 EUR", false]]));
    assert!(card(&r)["rates"]["note"].as_str().unwrap().starts_with("Updated today at "));
    type_text(&r, "20 usd to eur");
    assert_eq!(card(&r)["right"], json!([["18.00 EUR", false]]));
    let downloads = r.fake.calls.lock().unwrap().iter().filter(|c| c.starts_with("download")).count();
    assert_eq!(downloads, 1);
}
#[test]
fn typing_on_before_the_pause_asks_for_no_rates() {
    let r = Rig::expanded();
    type_text(&r, "10 usd to eur");
    type_text(&r, "10 usd to e");
    std::thread::sleep(Duration::from_millis(350));
    assert!(!r.fake.calls.lock().unwrap().iter().any(|c| c.starts_with("download")));
    // With no connection the card says so instead of waiting for ever.
    type_text(&r, "10 usd to eur");
    r.until(|r| card(r)["message"].as_str().is_some_and(|m| m != "Fetching exchange rates…"));
}
#[test]
fn the_history_lists_answers_and_clears_only_when_confirmed() {
    let r = Rig::expanded();
    for sum in ["1 + 1", "2 + 2"] {
        type_text(&r, sum);
        press(&r, "Enter", true, false);
    }
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::CalculatorHistory));
    assert_eq!(r.titles(), ["2 + 2", "1 + 1"]);
    // One click selects and two copy.
    r.app.handle("palette", "palette.activate", json!({ "i": 1 })).unwrap();
    assert_eq!((&r.view()["selection"], &r.view()["visible"]), (&json!(1), &json!(true)));
    press_alt(&r, "x", true);
    let asked = |r: &Rig| r.app.with(|c| c.dialog().map(|d| d.title.clone()));
    assert_eq!(asked(&r).as_deref(), Some("Clear calculation history?"));
    assert_eq!(r.view()["dimmed"], true);
    // The palette loses the focus to its own question, which must not dismiss it.
    r.app.handle("palette", "palette.blur", Value::Null).unwrap();
    assert_eq!(r.view()["visible"], true);
    r.app.handle("dialog", "dialog.cancel", json!({ "id": 1 })).unwrap();
    assert_eq!((asked(&r), r.titles().len()), (None, 2));
    press_alt(&r, "x", true);
    r.app.handle("dialog", "dialog.confirm", json!({ "id": 2 })).unwrap();
    assert!(r.titles().is_empty());
    wait_for(&r, |v| v["dimmed"] == false);
}

// ---- Fallbacks

/// What stands under the header, below every result.
fn fallbacks(r: &Rig) -> Vec<String> {
    let body = r.shell.2.lock().unwrap().clone();
    let sections = body["sections"].as_array().unwrap();
    let Some(last) = sections.last().filter(|s| s["title"].as_str().is_some_and(|t| t.starts_with("Use “"))) else { return vec![] };
    last["rows"].as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap().to_owned()).collect()
}
fn choose(r: &Rig, title: &str) {
    let i = r.titles().iter().rposition(|t| t == title).unwrap();
    r.send("palette.activate", json!({ "i": i, "twice": true }));
}
#[test]
fn fallbacks_trail_every_query_and_follow_their_features() {
    let r = Rig::expanded();
    assert_eq!(fallbacks(&r), [""; 0], "nothing typed, nothing to pass on");
    r.send("palette.query", json!({ "text": "zzzz" }));
    assert_eq!(fallbacks(&r), ["Run Shell Command", "Define Word"], "file search is off at first");
    r.app.with(|c| c.set_setting(Key::FileSearchEnabled, true.into()));
    r.send("palette.query", json!({ "text": "paint" }));
    assert_eq!(fallbacks(&r), ["Search Files", "Run Shell Command", "Define Word"]);
    assert_eq!(r.selected(), "Paint", "a fallback never leads");
}
#[test]
fn their_order_and_switches_are_kept() {
    let r = Rig::expanded();
    r.app.with(|c| {
        c.set_setting(Key::FileSearchEnabled, true.into());
        let all: Vec<String> = c.fallbacks("x").into_iter().map(|(f, _)| f.id()).rev().collect();
        Fallback::set_order(&mut c.defaults, all);
    });
    r.send("palette.query", json!({ "text": "zzzz" }));
    assert_eq!(fallbacks(&r), ["Define Word", "Run Shell Command", "Search Files"]);
    r.app.with(|c| {
        let id = c.fallbacks("x")[0].0.id();
        Fallback::set_enabled(&mut c.defaults, &id, false);
    });
    r.send("palette.query", json!({ "text": "zzz" }));
    assert_eq!(fallbacks(&r), ["Run Shell Command", "Search Files"]);
}
#[test]
fn a_fallback_takes_the_query_along() {
    let r = Rig::expanded();
    r.app.with(|c| c.set_setting(Key::FileSearchEnabled, true.into()));
    r.send("palette.query", json!({ "text": "budget 2026" }));
    choose(&r, "Search Files");
    assert_eq!((&r.view()["mode"], &r.view()["query"]), (&json!("fileSearch"), &json!("budget 2026")));
    r.app.toggle_palette();
    r.app.toggle_palette();
    r.send("palette.query", json!({ "text": "echo hi" }));
    choose(&r, "Run Shell Command");
    assert_eq!(r.view()["visible"], false);
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.starts_with("window output")));
}

// ---- Search scopes

fn subtitles(r: &Rig, name: &str) -> Vec<Option<String>> {
    r.app.with(|c| c.index.entries().iter().filter(|e| e.name == name).map(|e| e.subtitle.clone()).collect())
}
#[test]
fn a_folder_of_ones_own_is_searched_and_can_replace_the_start_menu() {
    let r = Rig::expanded();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Rufus.exe"), "").unwrap();
    let folder = dir.path().to_str().unwrap().to_owned();
    r.app.with(|c| c.set_setting(Key::SearchScopes, json!(["shell:AppsFolder", folder])));
    let has = |r: &Rig, name: &str| r.app.with(|c| c.index.entries().iter().any(|e| e.name == name));
    r.until(|r| has(r, "Rufus"));
    assert!(has(&r, "Paint"));
    // Two changes in a row: the last one counts, even in the middle of a scan.
    r.app.with(|c| {
        c.set_setting(Key::SearchScopes, json!([]));
        c.set_setting(Key::SearchScopes, json!([folder]));
    });
    r.until(|r| has(r, "Rufus") && !has(r, "Paint"));
}
#[test]
fn installations_of_one_name_say_what_tells_them_apart() {
    let r = Rig::new();
    let copy = |folder: &str, version: Option<&str>| ajar_platform::AppInfo {
        id: format!("{folder}/studio.exe"),
        name: "Android Studio".into(),
        identity: Some(folder.to_lowercase()),
        version: version.map(Into::into),
        folder: Some(folder.into()),
        ..Default::default()
    };
    let scan = |apps: Vec<ajar_platform::AppInfo>| {
        let count = apps.len();
        *r.fake.apps.lock().unwrap() = apps;
        r.app.with(|c| c.refresh_apps());
        r.until(|r| subtitles(r, "Android Studio").len() == count);
        subtitles(&r, "Android Studio")
    };
    let told = scan(vec![copy("Backup", Some("2026.1")), copy("Old", Some("2025.2")), copy("Stable", Some("2026.1")), copy("Zip", None)]);
    let words: Vec<&str> = told.iter().map(|t| t.as_deref().unwrap()).collect();
    assert_eq!(words, ["2026.1 · Backup", "2025.2", "2026.1 · Stable", "Zip"]);
    assert_eq!(scan(vec![copy("Stable", Some("2026.1"))]), [None], "one alone needs no more words");
}

// ---- What a row can do besides opening

fn find(r: &Rig, text: &str, name: &str) {
    r.send("palette.query", json!({ "text": text }));
    assert_eq!(r.selected(), name);
}
#[test]
fn a_running_app_is_quit_ended_or_started_again() {
    let r = Rig::expanded();
    let in_front = |identity: &str| *r.fake.front.lock().unwrap() = Some(ajar_platform::FrontApp { identity: identity.into(), ..Default::default() });
    for (key, alt, shift, call, hides) in [
        ("q", false, true, "quit microsoft edge Polite", "hide true"),
        ("q", true, true, "quit microsoft edge Force", "hide true"),
        ("r", false, false, "quit microsoft edge Polite", "hide false"),
    ] {
        r.fake.running.lock().unwrap().insert("microsoft edge".into());
        r.app.with(|c| c.refresh_apps());
        find(&r, "microsoft edge", "Microsoft Edge");
        r.until(|r| r.app.with(|c| c.index.entries().iter().any(|e| e.name == "Microsoft Edge" && c.is_running(e))));
        r.events();
        if alt { press_alt(&r, key, shift) } else { press(&r, key, true, shift) }
        r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c == call));
        assert!(r.events().contains(&hides.to_string()), "{key}");
        r.app.toggle_palette();
    }
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.starts_with("open ")));
    // One that isn't running leaves the chord alone.
    r.fake.take_calls();
    find(&r, "paint", "Paint");
    press(&r, "q", true, true);
    std::thread::sleep(Duration::from_millis(50));
    assert!(r.fake.take_calls().is_empty() && r.view()["visible"] == true);
    // The app that was in front has no focus to get back.
    r.app.toggle_palette();
    in_front("microsoft edge");
    r.fake.running.lock().unwrap().insert("microsoft edge".into());
    r.app.toggle_palette();
    find(&r, "microsoft edge", "Microsoft Edge");
    r.app.with(|c| c.refresh_apps());
    r.until(|r| r.app.with(|c| c.index.entries().iter().any(|e| e.name == "Microsoft Edge" && c.is_running(e))));
    r.events();
    press(&r, "q", true, true);
    r.until(|r| r.view()["visible"] == false);
    assert!(r.events().contains(&"hide false".to_string()));
}
#[test]
fn only_apps_are_carried_out_and_only_places_are_revealed() {
    let r = Rig::expanded();
    find(&r, "paint", "Paint");
    r.events();
    r.send("palette.drag", json!({ "i": 0 }));
    assert!(r.events().iter().any(|e| e.starts_with("drag App(")));
    r.app.with(|c| c.drag_ended(true));
    assert_eq!(r.view()["visible"], false);
    r.app.toggle_palette();
    find(&r, "bluetooth & devices", "Bluetooth & devices");
    r.events();
    r.send("palette.drag", json!({ "i": 0 }));
    assert!(!r.events().iter().any(|e| e.starts_with("drag")));
    find(&r, "paint", "Paint");
    press(&r, "Enter", true, false);
    assert!(r.calls(1)[0].starts_with("reveal "));
}

#[test]
fn a_typed_address_leads_and_opens_in_the_browser() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "github.com" }));
    let row = r.shell.2.lock().unwrap()["sections"][0]["rows"][0].clone();
    assert_eq!((r.selected().as_str(), &row["subtitle"]), ("Open in Browser", &json!("URL")));
    // It belongs to what was typed, so it is neither pinned nor hidden nor learned.
    r.key("ctrl+shift+f");
    r.key("ctrl+shift+h");
    r.key("Enter");
    assert_eq!(r.calls(1), ["open https://github.com"]);
    r.app.with(|c| {
        assert!(c.ranking.visits.is_empty(), "nothing is learned from an address");
        assert_eq!(ajar_core::launcher::stores::Favorites::keys(&c.defaults), Vec::<String>::new());
    });
    r.app.toggle_palette();
    r.send("palette.query", json!({ "text": "github dot com" }));
    assert!(!r.titles().contains(&"Open in Browser".into()));
}

#[test]
fn the_empty_list_offers_what_is_used_and_not_twice() {
    let r = Rig::expanded();
    r.app.with(|c| c.set_setting(Key::LauncherShowsSuggestions, true.into()));
    let section = |r: &Rig, name: &str| -> Vec<String> {
        let body = r.shell.2.lock().unwrap().clone();
        let all = body["sections"].as_array().unwrap().clone();
        let rows = all.iter().find(|s| s["title"] == name).map(|s| s["rows"].as_array().unwrap().clone());
        rows.unwrap_or_default().iter().map(|r| r["title"].as_str().unwrap().to_string()).collect()
    };
    let before = section(&r, "Suggestions");
    assert!(before.contains(&"Clipboard History".into()), "{before:?}");
    for _ in 0..2 {
        find(&r, "photos", "Photos");
        r.key("Enter");
        r.app.toggle_palette();
    }
    assert_eq!(section(&r, "Suggestions")[0], "Photos");
    assert!(!section(&r, "Applications").contains(&"Photos".into()));
    r.app.with(|c| c.set_setting(Key::LauncherShowsSuggestions, false.into()));
    assert_eq!(section(&r, "Suggestions"), Vec::<String>::new());
    assert!(section(&r, "Applications").contains(&"Photos".into()));
}
