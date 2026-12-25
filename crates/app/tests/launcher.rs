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
