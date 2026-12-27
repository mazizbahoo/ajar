//! Backups and Raycast exports, from the commands and the page to real files and back.

mod common;
use aes_gcm::aead::consts::U16;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{aes::Aes256, AesGcm, Nonce};
use ajar_core::custom_commands::CustomCommand;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::launcher::stores::Favorites;
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use common::Rig;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;

struct Pc(Rig);
impl std::ops::Deref for Pc {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.0
    }
}
impl Pc {
    fn new() -> Self {
        Self(Rig::new())
    }
    fn at_the_page() -> Self {
        let pc = Self::new();
        pc.open_page();
        pc
    }
    fn open_page(&self) {
        self.tell("ready", Value::Null);
        self.tell("select", json!({ "tab": "backup" }));
    }
    fn tell(&self, intent: &str, args: Value) {
        self.app.handle("settings", &format!("settings.{intent}"), args).unwrap();
    }
    fn last(&self, event: &str) -> Value {
        let prefix = format!("{event} ");
        let all = self.shell.0.lock().unwrap();
        all.iter().rev().find_map(|e| e.strip_prefix(&prefix).map(|p| serde_json::from_str(p).unwrap())).unwrap_or_default()
    }
    fn group(&self, name: &str) -> Vec<Value> {
        let page = self.last("page");
        let all = page["groups"].as_array().cloned().unwrap_or_default();
        all.into_iter().find(|g| g["name"] == name).map_or(vec![], |g| g["lines"].as_array().unwrap().clone())
    }
    fn says(&self, group: &str, text: &str) -> bool {
        self.group(group).iter().any(|l| l["title"] == text || l["subtitle"] == text)
    }
    fn control(&self, group: &str, which: impl Fn(&Value) -> bool) -> Value {
        let lines = self.group(group);
        let found = lines.iter().flat_map(|l| l["controls"].as_array().unwrap()).find(|c| which(c)).cloned();
        found.unwrap_or_else(|| panic!("not in {lines:#?}"))
    }
    fn press(&self, group: &str, title: &str) {
        let id = self.control(group, |c| c["title"] == title && c["k"] == "button" || c["text"] == title)["id"].clone();
        self.tell("act", json!({ "id": id, "value": null }));
    }
    fn tick(&self, group: &str, title: &str, on: bool) {
        let id = self.control(group, |c| c["title"] == title && c["k"] == "tick")["id"].clone();
        self.tell("act", json!({ "id": id, "value": on }));
    }
    fn ticked(&self, group: &str) -> Vec<String> {
        let lines = self.group(group);
        let all = lines.iter().flat_map(|l| l["controls"].as_array().unwrap()).filter(|c| c["k"] == "tick" && c["on"] == true);
        all.map(|c| c["title"].as_str().unwrap().to_owned()).collect()
    }
    fn run(&self, command: CommandId) {
        self.app.with(|c| c.run_command(command));
    }
    fn choose(&self, path: &std::path::Path) {
        *self.fake.chosen.lock().unwrap() = Some(path.to_string_lossy().into_owned());
    }
    fn hears(&self, title: &str) -> Value {
        self.until(|_| self.last("dialog")["title"] == title);
        self.last("dialog")
    }
    fn answer(&self, i: usize) {
        let id = self.last("dialog")["id"].clone();
        self.app.handle("dialog", "dialog.choose", json!({ "id": id, "i": i })).unwrap();
    }
    fn setting(&self, key: Key) -> Value {
        self.app.with(|c| c.defaults.get(key).clone())
    }
    fn file(&self, name: &str) -> PathBuf {
        self._dir.path().join(name)
    }
    fn write(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.file(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}
fn chord(key: u8) -> HotKeyBinding {
    HotKeyBinding::Combo(KeyShortcut::new(key as u16, Modifiers::CTRL | Modifiers::ALT))
}

/// A PC with something in every part, saved to a file.
fn exported() -> (Pc, PathBuf) {
    let pc = Pc::new();
    let to = pc.file("mine.ajar");
    let command = CustomCommand::new("Say Hi", "echo hi");
    pc.app.with(|c| {
        c.set_setting(Key::PopToRootTimeout, 30.into());
        c.replace_custom_commands(std::slice::from_ref(&command));
        c.set_hotkey(HotKeyAction::CustomCommand(command.id), Some(chord(b'H')));
        Favorites::replace(&mut c.defaults, vec!["command:clipboard-history".into()]);
    });
    pc.write("Notes/Plans.md", "Buy milk");
    pc.choose(&to);
    pc.run(CommandId::ExportSettings);
    pc.hears("Backup Exported");
    (pc, to)
}

#[test]
fn the_commands_carry_one_pc_to_another() {
    let (old, file) = exported();
    let saved = old.fake.calls.lock().unwrap().clone();
    assert!(file.is_file(), "{saved:?}");

    let new = Pc::new();
    new.choose(&file);
    new.run(CommandId::ImportSettings);
    let asked = new.hears("Import executable commands?");
    let message = asked["message"].as_str().unwrap();
    assert!(message.contains("1 custom commands and 1 global shortcuts"), "{message}");
    assert_ne!(new.setting(Key::PopToRootTimeout), json!(30), "nothing before the answer");
    new.answer(0);
    // The file is there a moment before its words are.
    new.until(|_| std::fs::read_to_string(new.file("Notes/Plans.md")).is_ok_and(|t| !t.is_empty()));
    new.until(|_| new.app.with(|c| c.commands.store.all().len()) == 1);
    let binding = new.app.with(|c| {
        let id = c.commands.store.all()[0].id;
        c.shortcuts.keys.get(&HotKeyAction::CustomCommand(id))
    });
    assert_eq!((new.setting(Key::PopToRootTimeout), binding), (json!(30), Some(chord(b'H'))));
    assert_eq!(std::fs::read_to_string(new.file("Notes/Plans.md")).unwrap(), "Buy milk");
    assert_eq!(new.app.with(|c| Favorites::keys(&c.defaults).to_vec()), ["command:clipboard-history"]);
}

#[test]
fn refusing_the_commands_imports_nothing() {
    let (_old, file) = exported();
    let new = Pc::new();
    new.choose(&file);
    new.run(CommandId::ImportSettings);
    new.hears("Import executable commands?");
    new.answer(1);
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert_ne!(new.setting(Key::PopToRootTimeout), json!(30));
    assert!(new.app.with(|c| c.commands.store.all().is_empty()) && !new.file("Notes/Plans.md").exists());
}

#[test]
fn a_file_that_is_no_backup_is_told() {
    let pc = Pc::new();
    pc.choose(&pc.write("wrong.ajar", "not a backup"));
    pc.run(CommandId::ImportSettings);
    pc.hears("Import Failed");
}

#[test]
fn only_what_is_ticked_leaves() {
    let pc = Pc::at_the_page();
    pc.write("Notes/Plans.md", "Buy milk");
    assert_eq!(pc.ticked("Export").len(), 8);
    pc.press("Export", "Deselect All");
    assert!(pc.ticked("Export").is_empty());
    assert_eq!(pc.control("Export", |c| c["title"] == "Export…")["off"], true);
    pc.press("Export", "Select All");
    pc.press("Export", "Deselect All");
    pc.tick("Export", "Notes", true);
    let to = pc.file("notes.ajar");
    pc.choose(&to);
    pc.press("Export", "Export…");
    pc.until(|_| pc.says("Export", "Saved Notes."));

    // The same file, looked at before it is imported.
    std::fs::remove_file(pc.file("Notes/Plans.md")).unwrap();
    pc.press("Import", "Choose…");
    pc.until(|_| pc.ticked("Import") == ["Notes"]);
    assert_eq!(pc.control("Import", |c| c["k"] == "tick")["beside"], "1 note");
    assert!(pc.says("Import", "notes.ajar"));
    pc.press("Import", "Import");
    pc.until(|_| pc.says("Import Summary", "Imported 1 note."));
    assert!(pc.file("Notes/Plans.md").is_file());
    // Notes are still off here, and only the user turns them on.
    assert_eq!(pc.setting(Key::NotesEnabled), json!(false));
    pc.press("Import Summary", "Turn On");
    assert_eq!(pc.setting(Key::NotesEnabled), json!(true));
    pc.press("Import Summary", "Done");
    assert!(pc.group("Import Summary").is_empty());
}

#[test]
fn turning_away_from_the_question_keeps_nothing_open() {
    let (_old, file) = exported();
    let pc = Pc::at_the_page();
    pc.choose(&file);
    pc.press("Import", "Choose…");
    pc.until(|_| pc.ticked("Import").contains(&"Custom Commands".into()));
    pc.press("Import", "Import");
    pc.hears("Import executable commands?");
    pc.answer(1);
    assert!(pc.ticked("Import").is_empty());
    let staging = pc.file("backup-staging");
    pc.until(|_| std::fs::read_dir(&staging).map_or(0, |d| d.count()) == 0);
}

#[test]
fn a_shortcut_in_use_is_kept_and_told() {
    let (_old, file) = exported();
    let pc = Pc::at_the_page();
    pc.app.with(|c| c.set_hotkey(HotKeyAction::Command(CommandId::ClipboardHistory), Some(chord(b'H'))));
    pc.choose(&file);
    pc.press("Import", "Choose…");
    pc.until(|_| !pc.ticked("Import").is_empty());
    pc.press("Import", "Import");
    pc.hears("Import executable commands?");
    pc.answer(0);
    pc.until(|_| pc.says("Import Summary", "Say Hi uses a shortcut already assigned to Clipboard History."));
}

#[test]
fn leaving_the_page_forgets_an_opened_file_and_the_passphrase() {
    let (_old, file) = exported();
    let pc = Pc::at_the_page();
    pc.choose(&file);
    pc.press("Import", "Choose…");
    pc.until(|_| !pc.ticked("Import").is_empty());
    let id = pc.control("Import from Raycast", |c| c["k"] == "secret")["id"].clone();
    pc.tell("act", json!({ "id": id, "value": "open sesame" }));
    assert_eq!(pc.control("Import from Raycast", |c| c["k"] == "secret")["set"], true);
    assert!(!pc.shell.0.lock().unwrap().iter().any(|e| e.contains("open sesame")), "it is never sent back");
    pc.tell("select", json!({ "tab": "general" }));
    pc.tell("select", json!({ "tab": "backup" }));
    assert!(pc.ticked("Import").is_empty());
    assert_eq!(pc.control("Import from Raycast", |c| c["k"] == "secret")["set"], false);
}

#[test]
fn the_raycast_command_opens_the_page() {
    let pc = Pc::new();
    pc.run(CommandId::ImportFromRaycast);
    pc.tell("ready", Value::Null);
    assert_eq!(pc.last("page")["tab"], "backup");
}

// ---- Raycast

/// The key for this password and salt, worked out before.
const PASSPHRASE: &str = "12345678";
const KEY: &str = "6bde995d0108cc306025fb76b772bf5bbf54dd40ccc5828e8233b5db6fbc72eb";
fn zipped(text: &str) -> Vec<u8> {
    let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
    z.write_all(text.as_bytes()).unwrap();
    z.finish().unwrap()
}
fn sealed(content: &Value) -> Vec<u8> {
    let key: Vec<u8> = (0..64).step_by(2).map(|i| u8::from_str_radix(&KEY[i..i + 2], 16).unwrap()).collect();
    let (iv, salt) = ("33".repeat(16), "22".repeat(16));
    let header = zipped(&format!(r#"{{"appVersion":"2.0.5.0","encryption":{{"iv":"{iv}","salt":"{salt}"}},"schemaVersion":3}}"#));
    let cipher = AesGcm::<Aes256, U16>::new_from_slice(&key).unwrap();
    let mut file = b"RAYCFG3\n".to_vec();
    file.extend((header.len() as u32).to_le_bytes());
    file.extend(header);
    file.extend(cipher.encrypt(Nonce::<U16>::from_slice(&[0x33; 16]), zipped(&content.to_string()).as_slice()).unwrap());
    file
}
fn raycast() -> Vec<u8> {
    let clip = json!({ "createdAt": "2026-12-20T00:00:00Z", "pinned": true, "items": [{ "representations": [{ "mimeType": "text/plain", "content": "kept" }] }] });
    sealed(&json!({
        "settings": { "general": { "popToRootTimeout": 90 }, "commands": [] },
        "snippets": { "snippets": [{ "title": "Signature", "text": "Sam", "keyword": "!sig" }] },
        "quicklinks": { "quicklinks": [{ "name": "Search", "link": "https://example.com/?q={Query}" }] },
        "clipboardHistory": { "clipboardEntries": [clip] },
    }))
}
fn type_passphrase(pc: &Pc, text: &str) {
    let id = pc.control("Import from Raycast", |c| c["k"] == "secret")["id"].clone();
    pc.tell("act", json!({ "id": id, "value": text }));
}

#[test]
fn a_raycast_export_opens_with_its_passphrase_only() {
    const G: &str = "Import from Raycast";
    let pc = Pc::at_the_page();
    pc.choose(&pc.write("other.txt", "hello"));
    pc.press(G, "Choose…");
    pc.until(|_| pc.says(G, "other.txt — not a Raycast export"));
    pc.choose(&pc.write("mine.rayconfig", raycast()));
    pc.press(G, "Choose…");
    pc.until(|_| pc.says(G, "mine.rayconfig — Raycast export"));
    assert_eq!(pc.control(G, |c| c["title"] == "Import")["off"], true, "it needs the passphrase");
    type_passphrase(&pc, "wrong");
    pc.press(G, "Import");
    pc.until(|_| pc.group(G).iter().any(|l| l["tone"] == "warning"));
    assert_ne!(pc.setting(Key::PopToRootTimeout), json!(90));

    type_passphrase(&pc, PASSPHRASE);
    pc.press(G, "Import");
    pc.until(|_| !pc.group("Import Summary").is_empty());
    let said = pc.group("Import Summary")[0]["title"].clone();
    assert_eq!(pc.setting(Key::PopToRootTimeout), json!(90), "{said}");
    pc.app.with(|c| {
        assert_eq!(c.quicklink_store().all().iter().filter(|q| q.name == "Search").count(), 1, "{said}");
        assert_eq!(c.defaults.get(Key::QuicklinksEnabled), true);
    });
    for part in ["1 setting", "1 snippet", "1 quicklink", "1 clip"] {
        assert!(said.as_str().unwrap().contains(part), "{part}: {said}");
    }
    assert_eq!(pc.control(G, |c| c["k"] == "secret")["set"], false, "used once, then forgotten");
    // A second time brings nothing new.
    type_passphrase(&pc, PASSPHRASE);
    pc.press("Import Summary", "Done");
    pc.press(G, "Import");
    pc.until(|_| pc.group("Import Summary").iter().any(|l| l["title"].as_str().unwrap().starts_with("Duplicates: ")));
}

#[test]
fn only_the_chosen_parts_of_raycast_come() {
    const G: &str = "Import from Raycast";
    let pc = Pc::at_the_page();
    pc.choose(&pc.write("mine.rayconfig", raycast()));
    pc.press(G, "Choose…");
    pc.until(|_| pc.says(G, "mine.rayconfig — Raycast export"));
    type_passphrase(&pc, PASSPHRASE);
    pc.press(G, "Deselect All");
    assert_eq!(pc.control(G, |c| c["title"] == "Import")["off"], true);
    pc.tick(G, "Snippets", true);
    pc.press(G, "Import");
    pc.until(|_| pc.says("Import Summary", "Imported 1 snippet."));
    assert_ne!(pc.setting(Key::PopToRootTimeout), json!(90));
    assert_eq!(pc.app.with(|c| c.quicklink_store().all().iter().filter(|q| q.name == "Search").count()), 0);
}

#[test]
fn raycast_running_is_warned_about_and_can_be_quit() {
    const G: &str = "Import from Raycast";
    let pc = Pc::new();
    *pc.fake.programs.lock().unwrap() = vec!["Raycast.exe".into(), "explorer.exe".into()];
    pc.open_page();
    pc.until(|_| pc.says(G, "Raycast is running — quit it to avoid hotkey conflicts."));
    pc.press(G, "Quit Raycast");
    pc.until(|_| pc.says(G, "Unset matching Raycast shortcuts to avoid conflicts."));
    assert_eq!(*pc.fake.programs.lock().unwrap(), ["explorer.exe"]);
}

#[test]
fn the_guide_imports_too_and_shows_what_came() {
    let pc = Pc::new();
    pc.app.start(false);
    let guide = |intent: &str, args: Value| drop(pc.app.handle("onboarding", &format!("onboarding.{intent}"), args).unwrap());
    guide("ready", Value::Null);
    guide("next", Value::Null);
    pc.choose(&pc.write("mine.rayconfig", raycast()));
    guide("choose", Value::Null);
    pc.until(|_| !pc.last("step")["import"]["form"].is_null());
    let field = pc.last("step")["import"]["form"][0]["controls"][0]["id"].clone();
    guide("act", json!({ "id": field, "value": PASSPHRASE }));
    guide("import", Value::Null);
    pc.until(|_| !pc.last("step")["import"]["report"].is_null());
    let step = pc.last("step");
    let said = step["import"]["report"][0]["title"].as_str().unwrap();
    assert!(said.contains("1 snippet"), "{said}");
    assert_eq!((&step["skip"], &step["primary"]["title"]), (&Value::Null, &json!("Next")));
    assert!(step["import"]["form"].is_null());
    guide("next", Value::Null);
    assert_eq!(pc.last("step")["step"], "ready");
}
