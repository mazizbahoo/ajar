//! The notes from the window's side: the original's NotesTests+Store, on real files.

mod common;
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use common::Rig;
use serde_json::{json, Value};
use std::path::PathBuf;

struct Notes {
    r: Rig,
    edits: std::cell::Cell<u64>,
}
impl Notes {
    fn new() -> Self {
        let r = Rig::new();
        r.app.with(|c| c.set_setting(Key::NotesEnabled, true.into()));
        Self { r, edits: 0.into() }
    }
    fn folder(&self) -> PathBuf {
        self.r._dir.path().join("Notes")
    }
    fn write(&self, id: &str, text: &str) {
        std::fs::create_dir_all(self.folder()).unwrap();
        std::fs::write(self.folder().join(id), text).unwrap();
    }
    fn read(&self, id: &str) -> String {
        std::fs::read_to_string(self.folder().join(id)).unwrap_or_default()
    }
    fn count(&self) -> usize {
        std::fs::read_dir(self.folder()).unwrap().count()
    }
    fn send(&self, command: &str, args: Value) {
        self.r.app.handle("notes", &format!("notes.{command}"), args).unwrap();
    }
    /// The window as a fresh page of it would be told.
    fn see(&self) -> (Value, Value) {
        self.r.events();
        self.send("ready", Value::Null);
        self.edits.set(0);
        let all = self.r.events();
        let of = |name: &str| all.iter().find_map(|e| e.strip_prefix(name)).map_or(Value::Null, |v| serde_json::from_str(v).unwrap());
        (of("notes "), of("note "))
    }
    fn note(&self) -> Value {
        self.see().1
    }
    fn epoch(&self) -> u64 {
        self.note()["epoch"].as_u64().unwrap()
    }
    fn is(&self, f: impl Fn(&Value, &Value) -> bool) {
        self.r.until(|_| {
            let (view, note) = self.see();
            f(&view, &note)
        });
    }
    fn run(&self, command: CommandId) {
        self.r.app.with(|c| c.run_command(command));
    }
    fn open(&self) {
        self.run(CommandId::ShowNotes);
        self.r.until(|r| r.events().iter().any(|e| e == "window notes -"));
    }
    /// What a second Show Notes does, without closing the window between.
    fn refresh(&self) {
        self.send("closed", Value::Null);
        self.open();
    }
    /// One more note, by the window's own button. Returns its file.
    fn create(&self) -> String {
        let before = self.r.app.with(|c| c.defaults.raw("notesActive").cloned());
        self.run(CommandId::CreateNote);
        self.is(|_, n| !n["id"].is_null() && Some(&n["id"]) != before.as_ref());
        self.note()["id"].as_str().unwrap().into()
    }
    fn edit(&self, text: &str) {
        let epoch = self.epoch();
        self.edits.set(self.edits.get() + 1);
        self.send("edit", json!({ "epoch": epoch, "edit": self.edits.get(), "source": text }));
    }
    fn saved(&self, id: &str, text: &str) {
        self.r.until(|_| self.read(id) == text);
    }
    fn browse(&self) {
        self.send("browse", Value::Null);
        self.is(|v, _| !v["switcher"].is_null());
    }
    fn titles(&self) -> Vec<String> {
        self.see().0["switcher"]["rows"].as_array().unwrap().iter().map(|r| r["title"].as_str().unwrap().into()).collect()
    }
    fn dialog(&self) -> Option<String> {
        self.r.app.with(|c| c.dialog().map(|d| d.title.clone()))
    }
    fn asked(&self, title: &str) {
        self.r.until(|_| self.dialog().as_deref() == Some(title));
    }
    fn choose(&self, i: usize) {
        self.r.app.with(|c| c.choose(i));
    }
}

#[test]
fn the_first_note_is_made_and_remembered() {
    let n = Notes::new();
    n.open();
    let (view, note) = n.see();
    assert_eq!((view["title"].as_str(), &view["note"], &note["id"]), (Some("Notes"), &json!(false), &Value::Null));
    assert_eq!(n.create(), "Untitled.md");
    let (view, _) = n.see();
    assert_eq!((view["title"].as_str(), view["note"].as_bool()), (Some("Untitled"), Some(true)));
    assert_eq!(n.r.app.with(|c| c.defaults.raw("notesActive").cloned()), Some(json!("Untitled.md")));
}
#[test]
fn a_draft_gives_its_note_the_title_and_only_the_latest_is_saved() {
    let n = Notes::new();
    let id = n.create();
    n.edit("# Draft heading\nbody");
    n.is(|v, _| v["title"] == "Draft heading");
    n.edit("first");
    n.edit("latest searchable body");
    n.saved(&id, "latest searchable body");
    // The old text's late word changes nothing.
    let epoch = n.epoch();
    n.send("edit", json!({ "epoch": epoch - 1, "edit": 99, "source": "late" }));
    assert_eq!(n.note()["source"], "latest searchable body");
}
#[test]
fn a_search_finds_a_note_and_choosing_it_opens_it() {
    let n = Notes::new();
    let first = n.create();
    n.edit("latest searchable body");
    n.saved(&first, "latest searchable body");
    let second = n.create();
    n.browse();
    n.send("rename", json!({ "id": second }));
    assert_eq!(n.see().0["switcher"]["renaming"], json!(second));
    n.send("renamed", json!({ "title": "Project" }));
    n.is(|v, note| v["title"] == "Project" && note["id"] == "Project.md" && v["switcher"]["selection"] == "Project.md");
    n.send("query", json!({ "text": "searchable" }));
    assert_eq!(n.see().0["switcher"]["searching"], true);
    n.is(|v, _| v["switcher"]["searching"] == false);
    assert_eq!(n.titles(), ["latest searchable body"]);
    n.send("select", json!({}));
    n.is(|v, note| note["id"] == json!(first) && v["switcher"].is_null());
    assert_eq!(n.note()["source"], "latest searchable body");
}
#[test]
fn a_switch_and_a_new_note_save_what_was_typed_before() {
    let n = Notes::new();
    n.write("Project.md", "");
    let first = n.create();
    n.browse();
    n.edit("draft that outlives a switch");
    n.send("select", json!({ "id": "Project.md" }));
    n.is(|_, note| note["id"] == "Project.md");
    assert_eq!(n.read(&first), "draft that outlives a switch");
    // An edit that comes in after the job began goes into its own note all the same.
    let epoch = n.epoch();
    n.r.app.with(|c| c.run_command(CommandId::CreateNote));
    let _ = n.r.app.handle("notes", "notes.edit", json!({ "epoch": epoch, "edit": 1, "source": "last edit" }));
    n.is(|_, note| note["id"] == "Untitled 2.md");
    assert_eq!((n.read("Project.md").as_str(), n.count()), ("last edit", 3));
}
#[cfg(unix)]
#[test]
fn a_failed_save_keeps_the_draft_and_one_new_note_is_made_only_once() {
    let n = Notes::new();
    let first = n.create();
    let (file, away) = (n.folder().join(&first), n.r._dir.path().join("Away"));
    // The draft goes stale while the new note is being made.
    let epoch = n.epoch();
    std::fs::rename(&file, &away).unwrap();
    std::fs::create_dir(&file).unwrap();
    n.r.app.with(|c| c.run_command(CommandId::CreateNote));
    n.send("edit", json!({ "epoch": epoch, "edit": 1, "source": "last edit" }));
    n.asked("Couldn't Save Note");
    assert_eq!((n.note()["id"].as_str(), n.note()["source"].as_str()), (Some(&*first), Some("last edit")));
    std::fs::remove_dir(&file).unwrap();
    std::fs::rename(&away, &file).unwrap();
    n.choose(1);
    n.saved(&first, "last edit");
    n.create();
    assert_eq!(n.count(), 2);
}
#[test]
fn a_note_goes_to_the_recycle_bin_once_the_user_agrees() {
    let n = Notes::new();
    n.write("Project.md", "");
    let active = n.create();
    n.edit("draft before trash");
    n.browse();
    n.send("recycle", json!({ "id": "Project.md" }));
    n.asked("Move “Project” to Recycle Bin?");
    n.choose(0);
    n.r.until(|_| n.count() == 1);
    n.is(|v, note| note["id"] == json!(active) && v["switcher"]["rows"].as_array().unwrap().len() == 1);
    assert_eq!(n.read(&active), "draft before trash");
    n.send("recycle", json!({}));
    n.choose(0);
    n.is(|v, note| note["id"].is_null() && note["source"] == "" && v["title"] == "Notes" && v["switcher"].is_null());
    // Nothing takes a text without a note.
    n.edit("ignored with no active note");
    assert_eq!(n.note()["source"], "");
    n.create();
}
#[test]
fn what_others_changed_is_there_when_the_window_opens_again() {
    let n = Notes::new();
    let id = n.create();
    n.edit("- [ ] First task\n");
    n.saved(&id, "- [ ] First task\n");
    let epoch = n.epoch();
    n.write("Other.md", "Another note");
    n.refresh();
    // The same text keeps the editor and its history.
    assert_eq!((n.epoch(), n.note()["id"].as_str()), (epoch, Some(&*id)));
    n.write(&id, "# Updated elsewhere\n🧑🏽‍💻 Plain text\n");
    n.refresh();
    assert_eq!((n.see().0["title"].as_str(), n.epoch()), (Some("Updated elsewhere"), epoch + 1));
    std::fs::write(n.folder().join(&id), [0xff]).unwrap();
    n.refresh();
    n.asked("Couldn't Open Note");
    assert_eq!(n.see().0["title"], "Updated elsewhere");
    n.write(&id, "Repaired");
    n.choose(1);
    n.is(|_, note| note["source"] == "Repaired");
    std::fs::remove_file(n.folder().join(&id)).unwrap();
    n.refresh();
    assert_eq!((n.note()["id"].as_str(), n.note()["source"].as_str()), (Some("Other.md"), Some("Another note")));
    std::fs::remove_file(n.folder().join("Other.md")).unwrap();
    n.refresh();
    assert_eq!(n.note()["id"], Value::Null);
}
#[test]
fn a_note_that_cannot_be_read_at_first_can_be_tried_again() {
    let n = Notes::new();
    std::fs::create_dir_all(n.folder()).unwrap();
    std::fs::write(n.folder().join("Unreadable.md"), [0xff]).unwrap();
    n.run(CommandId::ShowNotes);
    n.asked("Couldn't Open Note");
    n.write("Unreadable.md", "repaired");
    n.choose(1);
    n.is(|_, note| note["source"] == "repaired");
}
#[test]
fn renaming_takes_the_draft_along() {
    let n = Notes::new();
    n.write("Renamed.md", "");
    let id = n.create();
    n.browse();
    n.edit("draft before self-rename");
    n.send("rename", json!({ "id": id }));
    n.send("renamed", json!({ "title": "Renamed" }));
    n.is(|_, note| note["id"] == "Renamed 2.md");
    assert_eq!(n.read("Renamed 2.md"), "draft before self-rename");
    n.send("rename", json!({ "id": "Renamed 2.md" }));
    n.send("renamed", json!({ "title": "a/b" }));
    n.asked("Couldn't Update Note");
}
#[test]
fn another_folder_is_taken_up_after_the_draft_is_safe() {
    let n = Notes::new();
    let id = n.create();
    let other = n.r._dir.path().join("Elsewhere");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("There.md"), "there").unwrap();
    n.edit("still here");
    n.r.app.with(|c| c.set_setting(Key::NotesFolder, json!(other.to_string_lossy())));
    n.is(|_, note| note["source"] == "there");
    assert_eq!((n.read(&id).as_str(), std::fs::read_dir(&other).unwrap().count()), ("still here", 1));
}
#[test]
fn nothing_typed_is_lost_when_the_app_quits_or_notes_are_switched_off() {
    let n = Notes::new();
    let id = n.create();
    n.edit("last words");
    n.r.app.flush();
    assert_eq!(n.read(&id), "last words");
    n.edit("then off");
    n.r.events();
    n.r.app.with(|c| c.set_setting(Key::NotesEnabled, false.into()));
    assert!(n.r.events().contains(&"close notes".into()));
    n.saved(&id, "then off");
    n.run(CommandId::ShowNotes);
    assert!(!n.r.app.with(|c| c.offers(CommandId::ShowNotes)));
}
#[test]
fn the_switcher_goes_round_and_closes_with_its_window() {
    let n = Notes::new();
    for title in ["A.md", "B.md"] {
        n.write(title, "x");
    }
    n.run(CommandId::SearchNotes);
    n.is(|v, _| v["switcher"]["rows"].as_array().is_some_and(|r| r.len() == 2));
    let selected = || n.see().0["switcher"]["selection"].as_str().unwrap().to_owned();
    let first = selected();
    n.send("step", json!({ "down": true }));
    assert_ne!(selected(), first);
    n.send("step", json!({ "down": true }));
    assert_eq!(selected(), first);
    n.send("query", json!({ "text": "nowhere" }));
    n.is(|v, _| v["switcher"]["searching"] == false);
    assert!(n.titles().is_empty());
    n.send("closed", Value::Null);
    n.open();
    assert!(n.see().0["switcher"].is_null());
    // Shown already, the same command puts it away.
    n.run(CommandId::ShowNotes);
    assert!(n.r.events().contains(&"close notes".into()));
}
#[test]
fn a_height_of_ones_own_stays_until_the_note_may_have_it_back() {
    let n = Notes::new();
    n.create();
    n.r.events();
    n.send("height", json!({ "height": 300.0, "room": 0.0 }));
    n.r.app.with(|c| c.notes_resized());
    assert_eq!(n.see().0["fits"], false);
    n.send("height", json!({ "height": 300.0, "room": 352.0 }));
    n.send("fit", Value::Null);
    n.send("height", json!({ "height": 300.0, "room": 0.0 }));
    let fits: Vec<_> = n.r.events().into_iter().filter(|e| e.starts_with("fit ")).collect();
    assert_eq!(fits, ["fit None 352", "fit Some(300.0) 0"]);
}
#[test]
fn only_web_and_mail_links_open() {
    let n = Notes::new();
    n.create();
    n.r.fake.take_calls();
    for url in ["file:///C:/Windows", "https://a.com", "javascript:x", "mailto:a@b.c"] {
        n.send("open", json!({ "url": url }));
    }
    let mut calls = n.r.calls(2);
    calls.sort();
    assert_eq!(calls, ["open https://a.com", "open mailto:a@b.c"]);
}
#[test]
fn the_window_follows_the_settings_of_its_text() {
    let n = Notes::new();
    n.create();
    let seen = || {
        let view = n.see().0;
        (view["renders"] == true, view["bar"] == true)
    };
    assert_eq!(seen(), (true, true));
    n.r.app.with(|c| c.set_setting(Key::NotesShowsFormattingBar, false.into()));
    assert_eq!(seen(), (true, false));
    // Plain text has nothing to format, whatever the bar's own switch says.
    n.r.app.with(|c| c.set_setting(Key::NotesShowsFormattingBar, true.into()));
    n.r.app.with(|c| c.set_setting(Key::NotesRendersMarkdown, false.into()));
    assert_eq!(seen(), (false, false));
}
