//! Drives the whole app the way a person would, on the made-up computer.
use ajar_app::view::Look;
use ajar_app::*;
use ajar_core::palette::{PaletteMode, Presentation};
use ajar_platform::{fake::Fake, Appearance};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Shell(Mutex<Vec<String>>, Mutex<Value>, Mutex<Value>);
impl Host for Shell {
    fn emit(&self, _: &str, event: &str, payload: Value) {
        match event {
            "palette" => {
                if !payload["body"].is_null() {
                    *self.2.lock().unwrap() = payload["body"].clone();
                }
                *self.1.lock().unwrap() = payload;
            }
            _ => self.0.lock().unwrap().push(format!("{event} {payload}")),
        }
    }
    fn show_palette(&self, f: PaletteFrame) {
        self.0.lock().unwrap().push(format!("show {}x{}", f.width, f.height));
    }
    fn hide_palette(&self, restore: bool) {
        self.0.lock().unwrap().push(format!("hide {restore}"));
    }
    fn resize_palette(&self, f: PaletteFrame) {
        self.0.lock().unwrap().push(format!("resize {}x{}", f.width, f.height));
    }
    fn open_window(&self, name: &str, arg: Option<&str>) {
        self.0.lock().unwrap().push(format!("window {name} {}", arg.unwrap_or("-")));
    }
    fn look_changed(&self, _: &Look, _: &Appearance) {}
    fn quit(&self) {
        self.0.lock().unwrap().push("quit".into());
    }
}

struct Rig {
    app: Arc<App>,
    shell: Arc<Shell>,
    fake: Arc<Fake>,
    _dir: tempfile::TempDir,
}
impl Rig {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (shell, fake) = (Arc::new(Shell::default()), Arc::new(Fake::sample()));
        let app = App::new(fake.clone(), shell.clone(), DataDir::new(dir.path()), "0.1.0");
        let rig = Self { app, shell, fake, _dir: dir };
        rig.until(|r| r.app.with(|c| c.index.entries().len() > 10));
        rig.app.with(|c| c.set_setting(ajar_core::settings::Key::LauncherShowsSuggestions, false.into()));
        rig
    }
    fn expanded() -> Self {
        let r = Self::new();
        r.app.with(|c| c.set_setting(ajar_core::settings::Key::CompactMode, false.into()));
        r.app.toggle_palette();
        r
    }
    fn until(&self, f: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !f(self) {
            assert!(start.elapsed() < Duration::from_secs(5), "waited too long");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn view(&self) -> Value {
        self.shell.1.lock().unwrap().clone()
    }
    fn titles(&self) -> Vec<String> {
        let body = self.shell.2.lock().unwrap().clone();
        let rows = body["sections"].as_array().unwrap().iter().flat_map(|s| s["rows"].as_array().unwrap().clone());
        rows.map(|r| r["title"].as_str().unwrap().to_owned()).collect()
    }
    fn selected(&self) -> String {
        self.titles()[self.view()["selection"].as_u64().unwrap() as usize].clone()
    }
    fn key(&self, chord: &str) {
        let (mods, key) = chord.rsplit_once('+').unwrap_or(("", chord));
        let args = json!({ "key": key, "ctrl": mods.contains("ctrl"), "alt": mods.contains("alt"), "shift": mods.contains("shift") });
        self.app.handle("palette", "palette.key", args).unwrap();
    }
    fn send(&self, command: &str, args: Value) {
        self.app.handle("palette", command, args).unwrap();
    }
    fn events(&self) -> Vec<String> {
        std::mem::take(&mut *self.shell.0.lock().unwrap())
    }
    fn calls(&self, n: usize) -> Vec<String> {
        self.until(|r| r.fake.calls.lock().unwrap().len() >= n);
        self.fake.take_calls()
    }
}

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
        ["Open Application", "Show in Explorer", "Add to Favorites", "Hide from Search", "Restart Application", "Quit Application", "Force Quit Application"]
    );
    r.send("palette.menuQuery", json!({ "text": "quit" }));
    assert_eq!(titles(&r), ["Quit Application", "Force Quit Application"]);
    r.key("Escape");
    assert_eq!(titles(&r).len(), 7);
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
