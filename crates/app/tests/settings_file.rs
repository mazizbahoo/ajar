//! settings.json and the settings, kept equal in both directions.

mod common;
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::stores::Aliases;
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use ajar_platform::DiskChange;
use common::Rig;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

struct Mirror {
    r: Rig,
    home: tempfile::TempDir,
}
impl Mirror {
    fn new(text: Option<&str>) -> Self {
        let m = Self { r: Rig::new(), home: tempfile::tempdir().unwrap() };
        *m.r.fake.home.lock().unwrap() = m.home.path().to_string_lossy().into_owned();
        if let Some(text) = text {
            m.write(text);
        }
        m
    }
    /// Already on, with the file it reads.
    fn importing(text: &str) -> Self {
        let m = Self::new(Some(text));
        m.switch(true);
        m.answer(0);
        m
    }
    fn path(&self) -> PathBuf {
        self.home.path().join(".config/ajar/settings.json")
    }
    fn write(&self, text: &str) {
        std::fs::create_dir_all(self.path().parent().unwrap()).unwrap();
        std::fs::write(self.path(), text).unwrap();
    }
    fn text(&self) -> String {
        std::fs::read_to_string(self.path()).unwrap_or_default()
    }
    fn json(&self) -> Value {
        serde_json::from_str(&self.text()).unwrap_or_default()
    }
    fn switch(&self, on: bool) {
        self.r.app.with(|c| c.switch_settings_file(on));
    }
    fn answer(&self, i: usize) {
        self.r.app.handle("dialog", "dialog.choose", json!({ "id": self.dialog(), "i": i })).unwrap();
    }
    fn dialog(&self) -> Value {
        let all = self.r.shell.0.lock().unwrap();
        let last = all.iter().rev().find_map(|e| e.strip_prefix("dialog ")).expect("a question");
        serde_json::from_str::<Value>(last).unwrap()["id"].clone()
    }
    /// As if another program saved the file.
    fn edit(&self, text: &str) {
        self.write(text);
        let path = self.path().parent().unwrap().to_string_lossy().into_owned();
        self.r.fake.disk_changed(vec![DiskChange::Folder { path, recursive: false }]);
    }
    fn set(&self, key: Key, value: Value) {
        self.r.app.with(|c| c.set_setting(key, value));
    }
    fn get(&self, key: Key) -> Value {
        self.r.app.with(|c| c.defaults.get(key).clone())
    }
    fn told(&self) -> Vec<String> {
        let all = self.r.shell.0.lock().unwrap();
        all.iter()
            .filter_map(|e| e.strip_prefix("hud "))
            .map(|e| serde_json::from_str::<Value>(e).unwrap()["message"].as_str().unwrap().into())
            .collect()
    }
}

#[test]
fn switching_it_on_writes_a_missing_file_and_its_folder() {
    let m = Mirror::new(None);
    m.set(Key::PopToRootTimeout, 15.into());
    m.switch(true);
    assert_eq!(m.json()["general"]["popToRootSeconds"], 15);
    assert_eq!(m.get(Key::SettingsFileEnabled), json!(true));
    assert!(m.r.fake.watched().iter().any(|w| w.ends_with("/.config/ajar")));
}

#[test]
fn a_file_that_is_there_asks_and_cancel_changes_nothing() {
    let edited = r#"{"general": {"popToRootSeconds": 30}}"#;
    let m = Mirror::new(Some(edited));
    m.switch(true);
    m.answer(2);
    assert_eq!((m.text().as_str(), m.get(Key::SettingsFileEnabled)), (edited, json!(false)));
    m.switch(true);
    m.answer(1);
    assert_ne!(m.get(Key::PopToRootTimeout), json!(30), "replacing imports nothing");
    assert_eq!(m.json()["general"]["popToRootSeconds"], m.get(Key::PopToRootTimeout));
}

#[test]
fn a_partial_import_keeps_what_it_leaves_out_and_the_file_as_it_is() {
    let edited = r#"{"general": {"showInMenuBar": false, "popToRootSeconds": 30}}"#;
    let m = Mirror::new(Some(edited));
    m.set(Key::FileSearchIgnorePatterns, json!(["*.tmp"]));
    m.switch(true);
    m.answer(0);
    assert_eq!((m.get(Key::ShowInMenuBar), m.get(Key::PopToRootTimeout)), (json!(false), json!(30)));
    assert_eq!(m.get(Key::FileSearchIgnorePatterns), json!(["*.tmp"]));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(m.text(), edited);
    assert!(m.told().is_empty());
}

#[test]
fn edits_come_in_and_changes_go_out() {
    let m = Mirror::importing(r#"{"general": {"popToRootSeconds": 30}}"#);
    m.edit(r#"{"general": {"popToRootSeconds": 999}}"#);
    m.r.until(|_| !m.told().is_empty());
    assert_eq!(m.told(), ["settings.json: “general.popToRootSeconds” has a value Ajar can't use"]);
    assert_eq!(m.get(Key::PopToRootTimeout), json!(30));
    m.edit(r#"{"general": {"popToRootSeconds": 60}}"#);
    m.r.until(|_| m.get(Key::PopToRootTimeout) == 60);
    m.set(Key::PopToRootTimeout, 90.into());
    m.r.until(|_| m.json()["general"]["popToRootSeconds"] == 90);
    // Nothing is said about our own save, and nothing comes back from it.
    m.edit(&m.text());
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!((m.told().len(), m.get(Key::PopToRootTimeout)), (1, json!(90)));
}

#[test]
fn a_pending_save_is_written_before_the_app_goes_or_the_switch_is_off() {
    let m = Mirror::importing("{}");
    m.set(Key::AutoSwitchInputSource, "ABC".into());
    assert!(!m.text().contains("ABC"));
    m.r.app.flush();
    assert_eq!(m.json()["general"]["autoSwitchInputSource"], "ABC");
    m.set(Key::PopToRootTimeout, 60.into());
    m.switch(false);
    assert_eq!(m.json()["general"]["popToRootSeconds"], 60);
    m.set(Key::PopToRootTimeout, 5.into());
    m.edit(r#"{"general": {"popToRootSeconds": 0}}"#);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!((m.text().as_str(), m.get(Key::PopToRootTimeout)), (r#"{"general": {"popToRootSeconds": 0}}"#, json!(5)));
}

#[test]
fn an_unreadable_file_is_told_of_and_kept() {
    let m = Mirror::importing("{ nothing");
    assert!(m.told()[0].starts_with("settings.json: not valid JSON — "), "{:?}", m.told());
    assert_eq!(m.text(), "{ nothing");
    // One that isn't text at all, for a folder stands in its place.
    let m = Mirror::new(None);
    std::fs::create_dir_all(m.path()).unwrap();
    m.switch(true);
    m.answer(0);
    assert_eq!(m.told(), ["settings.json: couldn't be read"]);
    assert!(m.path().is_dir());
}

#[cfg(unix)]
#[test]
fn replacing_through_a_link_keeps_the_link_and_writes_its_target() {
    let m = Mirror::new(None);
    let target = m.home.path().join("dotfiles/settings.json");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, "{}").unwrap();
    std::fs::create_dir_all(m.path().parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&target, m.path()).unwrap();
    m.switch(true);
    m.answer(1);
    assert!(std::fs::symlink_metadata(m.path()).unwrap().is_symlink());
    assert!(std::fs::read_to_string(&target).unwrap().contains("popToRootSeconds"));
    assert!(m.r.fake.watched().iter().any(|w| w.ends_with("/dotfiles")), "an edit of the target counts too");
}

#[test]
fn a_hyper_key_and_a_chord_with_it_come_in_together() {
    let m = Mirror::importing(
        r#"{"clipboard": {"commands": {"clipboard-history": {"shortcut": "hyper+v", "alias": "ch"}}}, "hyperKey": {"key": "capsLock"}}"#,
    );
    assert!(m.told().is_empty(), "{:?}", m.told());
    let bound = m.r.app.with(|c| c.shortcuts.keys.get(&HotKeyAction::Command(CommandId::ClipboardHistory)));
    assert!(bound.is_some());
    assert_eq!(
        m.r.app.with(|c| Aliases::get(&c.defaults, "command:clipboard-history").map(str::to_owned)).as_deref(),
        Some("ch")
    );
}

#[test]
fn a_taken_chord_names_who_has_it() {
    let m = Mirror::importing(r#"{"clipboard": {"commands": {"clipboard-history": {"shortcut": "alt+space"}}}}"#);
    assert_eq!(
        m.told(),
        ["settings.json: “clipboard.commands”: command “clipboard-history”: “alt+space” already runs App Launcher"]
    );
}

#[test]
fn window_records_reach_the_launcher() {
    let m = Mirror::importing(
        r#"{"windowManagement": {"enabled": true, "customSizes": [{"name": "Reading", "width": "60%", "height": 900}]}}"#,
    );
    let named = |m: &Mirror| m.r.app.with(|c| c.index.entries().iter().any(|e| e.name == "Reading"));
    assert!(named(&m));
    m.edit(r#"{"windowManagement": {"customSizes": []}}"#);
    m.r.until(|_| !named(&m));
}

#[test]
fn a_settings_page_takes_a_shortcut_like_an_app() {
    let r = Rig::new();
    r.app.with(|c| {
        let page = c.index.entries().iter().find(|e| e.kind == ajar_core::launcher::Kind::SystemSettings).unwrap();
        assert!(matches!(HotKeyAction::from_entry(page), Some(HotKeyAction::SettingsPane(_))));
    });
}
