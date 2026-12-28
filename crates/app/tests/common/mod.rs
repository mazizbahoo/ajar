//! The whole app on the made-up computer, and the window system it thinks it has.
#![allow(dead_code)]

use ajar_app::view::Look;
use ajar_app::*;
use ajar_platform::{fake::Fake, Appearance};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Shell(pub Mutex<Vec<String>>, pub Mutex<Value>, pub Mutex<Value>, pub Mutex<Value>, pub AtomicBool);
impl Host for Shell {
    fn emit(&self, _: &str, event: &str, payload: Value) {
        match event {
            "palette" => {
                if !payload["body"].is_null() {
                    *self.2.lock().unwrap() = payload["body"].clone();
                }
                if payload.get("detail").is_some() {
                    *self.3.lock().unwrap() = payload["detail"].clone();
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
    fn open_window(&self, w: Window) {
        self.0.lock().unwrap().push(format!("window {} {}", w.name, w.arg.as_deref().unwrap_or("-")));
    }
    fn introduce(&self, step: Intro) -> bool {
        let on = self.4.load(Ordering::SeqCst);
        if on {
            self.0.lock().unwrap().push(format!("intro {step:?}"));
        }
        on
    }
    fn close_window(&self, name: &str) {
        self.0.lock().unwrap().push(format!("close {name}"));
    }
    fn has_focus(&self, name: &str) -> bool {
        let (opened, closed) = (format!("window {name} "), format!("close {name}"));
        let log = self.0.lock().unwrap();
        log.iter().rfind(|e| e.starts_with(&opened) || **e == closed).is_some_and(|e| *e != closed)
    }
    fn show_tray(&self, on: bool) {
        self.0.lock().unwrap().push(format!("tray {on}"));
    }
    fn show_usage_tray(&self, gauge: Option<ajar_app::ai::gauge::Gauge>) {
        let says = gauge.map_or("none".into(), |g| format!("{} {:.2} {:?}", g.tip, g.fraction, g.level));
        self.0.lock().unwrap().push(format!("usage tray {says}"));
    }
    fn show_calendar_tray(&self, icon: Option<ajar_app::calendar::icon::TrayIcon>) {
        let says = icon.map_or("none".into(), |i| format!("{} {:?} {}", i.symbol, i.dot, i.tip));
        self.0.lock().unwrap().push(format!("calendar tray {says}"));
    }
    fn show_notes_tray(&self, on: bool) {
        self.0.lock().unwrap().push(format!("notes tray {on}"));
    }
    fn show_command_trays(&self, items: Vec<ajar_app::extensions::TrayItem>) {
        self.0.lock().unwrap().push(format!("command trays {items:?}"));
    }
    fn fit_notes(&self, height: Option<f64>, room: f64) {
        self.0.lock().unwrap().push(format!("fit {height:?} {room}"));
    }
    fn corner_notes(&self) {
        self.0.lock().unwrap().push("corner".into());
    }
    fn look_changed(&self, _: &Look, _: &Appearance) {}
    fn drag(&self, what: Drag) {
        self.0.lock().unwrap().push(format!("drag {what:?}"));
    }
    fn share(&self, path: String) {
        self.0.lock().unwrap().push(format!("share {path}"));
    }
    fn quit(&self) {
        self.0.lock().unwrap().push("quit".into());
    }
    fn relaunch(&self) {
        self.0.lock().unwrap().push("relaunch".into());
    }
}

pub struct Rig {
    pub app: Arc<App>,
    pub shell: Arc<Shell>,
    pub fake: Arc<Fake>,
    pub _dir: tempfile::TempDir,
}
impl Rig {
    pub fn new() -> Self {
        Self::on(tempfile::tempdir().unwrap())
    }
    /// On what an earlier one left behind.
    pub fn on(dir: tempfile::TempDir) -> Self {
        // Each test turns file search on for itself, over a folder it made.
        let settings = dir.path().join("preferences.json");
        if !settings.exists() {
            std::fs::write(settings, r#"{"fileSearchEnabled":false,"fileSearchShowInLauncher":false}"#).unwrap();
        }
        Self::as_found(dir)
    }
    /// With the settings a new user has.
    pub fn untouched() -> Self {
        Self::as_found(tempfile::tempdir().unwrap())
    }
    fn as_found(dir: tempfile::TempDir) -> Self {
        let (shell, fake) = (Arc::new(Shell::default()), Arc::new(Fake::sample()));
        let app = App::new(fake.clone(), shell.clone(), DataDir::new(dir.path()), "0.1.0");
        let rig = Self { app, shell, fake, _dir: dir };
        // The apps come from another thread.
        rig.until(|r| r.app.with(|c| c.index.entries().iter().any(|e| e.kind == ajar_core::launcher::Kind::Application)));
        rig.app.with(|c| c.set_setting(ajar_core::settings::Key::LauncherShowsSuggestions, false.into()));
        rig
    }
    pub fn expanded() -> Self {
        let r = Self::new();
        r.app.with(|c| c.set_setting(ajar_core::settings::Key::CompactMode, false.into()));
        r.app.toggle_palette();
        r
    }
    #[track_caller]
    pub fn until(&self, f: impl Fn(&Self) -> bool) {
        self.until_within(5, f);
    }
    #[track_caller]
    pub fn until_within(&self, seconds: u64, f: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !f(self) {
            assert!(start.elapsed() < Duration::from_secs(seconds), "waited too long");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    pub fn view(&self) -> Value {
        self.shell.1.lock().unwrap().clone()
    }
    pub fn titles(&self) -> Vec<String> {
        let body = self.shell.2.lock().unwrap().clone();
        let rows = body["sections"].as_array().unwrap().iter().flat_map(|s| s["rows"].as_array().unwrap().clone());
        rows.map(|r| r["title"].as_str().unwrap().to_owned()).collect()
    }
    pub fn selected(&self) -> String {
        self.titles()[self.view()["selection"].as_u64().unwrap() as usize].clone()
    }
    pub fn key(&self, chord: &str) {
        let (mods, key) = chord.rsplit_once('+').unwrap_or(("", chord));
        let args =
            json!({ "key": key, "ctrl": mods.contains("ctrl"), "alt": mods.contains("alt"), "shift": mods.contains("shift") });
        self.app.handle("palette", "palette.key", args).unwrap();
    }
    pub fn send(&self, command: &str, args: Value) {
        self.app.handle("palette", command, args).unwrap();
    }
    pub fn events(&self) -> Vec<String> {
        std::mem::take(&mut *self.shell.0.lock().unwrap())
    }
    pub fn calls(&self, n: usize) -> Vec<String> {
        self.until(|r| r.fake.calls.lock().unwrap().len() >= n);
        self.fake.take_calls()
    }
}
