//! File search on a real folder of the test's own, with the made-up computer around it.
mod common;
use ajar_app::files::Status;
use ajar_core::launcher::stores::Favorites;
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use ajar_platform::{DiskChange, FrontApp};
use common::Rig;
use serde_json::{json, Value};
use std::path::Path;

struct Disk {
    r: Rig,
    /// As Windows itself spells it: the temporary folder's own name may be a shortened one.
    home: std::path::PathBuf,
    _home: tempfile::TempDir,
}
/// A shortened place, in the separators this system shows.
fn shown(path: &str) -> String {
    if cfg!(windows) { path.replace('/', "\\") } else { path.into() }
}
fn long(path: &Path) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap().to_str().unwrap().trim_start_matches(r"\\?\").into()
}
impl std::ops::Deref for Disk {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.r
    }
}
impl Disk {
    fn new() -> Self {
        let _home = tempfile::tempdir().unwrap();
        let home = long(_home.path());
        let d = &home;
        std::fs::create_dir_all(d.join("projects/boat/src")).unwrap();
        std::fs::create_dir_all(d.join("node_modules")).unwrap();
        std::fs::write(d.join("projects/boat/budget.txt"), "sails 40\n").unwrap();
        std::fs::write(d.join("projects/boat/budget.zip"), [0, 1, 2]).unwrap();
        std::fs::write(d.join("node_modules/budget.js"), "x").unwrap();
        std::fs::write(d.join("photo.png"), "not a real picture").unwrap();
        let r = Rig::new();
        *r.fake.home.lock().unwrap() = d.to_str().unwrap().into();
        *r.fake.front.lock().unwrap() = Some(FrontApp { identity: "notepad".into(), name: "Notes".into(), ..Default::default() });
        r.app.with(|c| {
            c.set_setting(Key::CompactMode, false.into());
            // The home folder was another one when the app started.
            c.set_setting(Key::FileSearchIncludesHiddenFiles, true.into());
            c.set_setting(Key::FileSearchIncludesHiddenFiles, false.into());
        });
        Self { r, home, _home }
    }
    fn on() -> Self {
        let d = Self::new();
        d.set(Key::FileSearchEnabled, true.into());
        d.until(|r| r.app.with(|c| matches!(c.files.status, Status::Ready { .. })));
        d
    }
    fn opened() -> Self {
        let d = Self::on();
        d.app.with(|c| c.run_command(CommandId::SearchFiles));
        d
    }
    fn set(&self, key: Key, value: Value) {
        self.app.with(|c| c.set_setting(key, value));
    }
    fn path(&self, name: &str) -> String {
        ajar_core::files::native(&self.home.join(name).to_str().unwrap().replace('\\', "/"))
    }
    /// As the index spells it on every system.
    fn index_path(&self, name: &str) -> String {
        self.path(name).replace('\\', "/")
    }
    fn url(&self, name: &str) -> String {
        // A drive letter is part of the path, never of the address before it.
        format!("file:///{}", self.index_path(name).trim_start_matches('/'))
    }
    fn query(&self, text: &str) {
        self.send("palette.query", json!({ "text": text }));
    }
    fn finds(&self, wanted: &[&str]) {
        self.until(|_| {
            let mut now = self.titles();
            now.sort();
            now == wanted
        });
    }
    fn body(&self) -> Value {
        self.shell.2.lock().unwrap().clone()
    }
    fn detail(&self) -> Value {
        self.shell.3.lock().unwrap().clone()
    }
    fn sections(&self) -> Vec<String> {
        self.body()["sections"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap().into()).collect()
    }
    fn menu(&self) -> Vec<String> {
        let items = self.view()["menu"]["items"].as_array().cloned().unwrap_or_default();
        items.iter().map(|i| i["title"].as_str().unwrap().into()).collect()
    }
    fn select(&self, title: &str) {
        let i = self.titles().iter().position(|t| t == title).unwrap();
        self.send("palette.activate", json!({ "i": i }));
    }
    fn says(&self, text: &str) {
        let mut heard = String::new();
        let heard = std::cell::RefCell::new(&mut heard);
        self.until(|r| {
            heard.borrow_mut().push_str(&r.events().join("\n"));
            heard.borrow().contains(text)
        });
    }
}

#[test]
fn a_new_user_has_file_search_with_its_results_in_the_launcher() {
    let r = Rig::untouched();
    r.app.with(|c| {
        assert!(c.defaults.bool(Key::FileSearchEnabled) && c.defaults.bool(Key::FileSearchShowInLauncher));
        assert!(c.index.get("command:search-files").is_some());
    });
}
#[test]
fn it_is_off_until_it_is_wanted_and_leaves_nothing_behind() {
    let d = Disk::new();
    let index = d._dir.path().join("FileIndex");
    let command = |d: &Disk| d.app.with(|c| c.index.get("command:search-files").is_some());
    assert!(!command(&d) && !index.exists());
    d.set(Key::FileSearchEnabled, true.into());
    d.until(|r| r.app.with(|c| matches!(c.files.status, Status::Ready { items: 6, .. })));
    assert!(command(&d) && index.exists());
    assert_eq!(d.fake.watched(), [d.home.to_str().unwrap().replace('\\', "/")]);
    d.app.with(|c| c.run_command(CommandId::SearchFiles));
    assert_eq!(d.view()["mode"], "fileSearch");
    d.set(Key::FileSearchEnabled, false.into());
    assert_eq!(d.view()["mode"], "launcher");
    assert!(!command(&d) && d.fake.watched().is_empty());
    d.until(|_| !index.exists());
}

#[test]
fn files_are_found_shown_and_opened() {
    let d = Disk::opened();
    d.finds(&["budget.txt", "budget.zip", "photo.png"]);
    assert_eq!(d.sections(), ["Recent"]);
    d.query("budget");
    d.finds(&["budget.txt", "budget.zip"]);
    assert_eq!(d.sections(), ["Results"]);
    d.select("budget.txt");
    assert!(d.view()["visible"].as_bool().unwrap(), "one click only selects");
    d.until(|_| d.detail()["stage"]["t"] == "text");
    let detail = d.detail();
    assert_eq!(detail["stage"]["text"], "sails 40\n");
    let labels: Vec<&str> = detail["info"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert_eq!(labels[..4], ["Name", "Where", "Type", "Size"]);
    assert_eq!(labels.last(), Some(&"Modified"));
    assert_eq!(detail["info"][1]["value"], shown("~/projects/boat"));
    assert_eq!(d.view()["primary"]["title"], "Open File");
    d.fake.take_calls();
    d.key("Enter");
    assert_eq!(d.calls(1), [format!("open {}", d.path("projects/boat/budget.txt"))]);
    assert!(!d.view()["visible"].as_bool().unwrap());
}

#[test]
fn a_folder_is_named_by_where_it_sits() {
    let d = Disk::opened();
    d.query("src");
    d.finds(&["src"]);
    let row = &d.body()["sections"][0]["rows"][0];
    assert_eq!(row["prefix"], "boat/");
    assert_eq!(d.view()["primary"]["title"], "Open Folder");
    d.until(|_| d.detail()["stage"]["t"] == "folder");
    assert!(!d.detail().to_string().contains("\"Size\""));
    d.key("ctrl+k");
    assert_eq!(d.menu()[..4], ["Open Folder", "Show in Explorer", "Share…", "Add to Favorites"]);
}

#[test]
fn the_filter_narrows_and_explains_itself() {
    let d = Disk::opened();
    d.query("budget");
    d.finds(&["budget.txt", "budget.zip"]);
    d.key("ctrl+p");
    let kinds = ["All Types", "Folders", "Documents", "Images", "Audio", "Videos", "Archives"];
    assert_eq!(d.menu(), kinds);
    d.send("palette.menuRun", json!({ "i": 6 }));
    d.finds(&["budget.zip"]);
    d.key("ctrl+p");
    d.send("palette.menuRun", json!({ "i": 4 }));
    d.until(|_| d.body()["empty"] == "No audio found");
}

#[test]
fn every_action_does_its_own_thing() {
    let d = Disk::opened();
    d.query("budget.txt");
    d.finds(&["budget.txt"]);
    let file = d.path("projects/boat/budget.txt");
    d.key("ctrl+k");
    let expected = [
        "Open File",
        "Show in Explorer",
        "Quick Look",
        "Share…",
        "Add to Favorites",
        "Copy File",
        "Paste File to Notepad",
        "Copy Name",
        "Copy Path",
        "Move to Recycle Bin",
    ];
    assert_eq!(d.menu(), expected);
    d.key("Escape");
    d.fake.take_calls();
    d.events();
    for (chord, call, said) in [
        ("ctrl+shift+c", format!("copy the file {file}"), "Copied file"),
        ("ctrl+alt+c", "copy budget.txt".into(), "Copied name"),
    ] {
        d.key(chord);
        d.says(said);
        assert_eq!(d.fake.take_calls(), [call]);
        assert!(d.view()["visible"].as_bool().unwrap(), "copying keeps the palette");
    }
    let path = d.menu_index("Copy Path");
    d.send("palette.menuRun", json!({ "i": path }));
    d.says("Copied path");
    assert_eq!(d.fake.take_calls(), [format!("copy {file}")]);
    d.key("ctrl+shift+f");
    let key = d.url("projects/boat/budget.txt");
    assert!(d.app.with(|c| Favorites::contains(&c.defaults, &key)));
    d.key("ctrl+shift+v");
    assert_eq!(d.calls(2), [format!("write the file {file}"), "paste into Notes".into()]);
    assert!(!d.view()["visible"].as_bool().unwrap());
}
impl Disk {
    fn menu_index(&self, title: &str) -> usize {
        self.key("ctrl+k");
        self.menu().iter().position(|t| t == title).unwrap()
    }
}

#[test]
fn a_file_in_the_recycle_bin_leaves_the_list_and_a_failure_is_told() {
    let d = Disk::opened();
    d.query("budget.zip");
    d.finds(&["budget.zip"]);
    let i = d.menu_index("Move to Recycle Bin");
    d.events();
    d.send("palette.menuRun", json!({ "i": i }));
    d.says("Moved to Recycle Bin");
    assert!(d.titles().is_empty() && !Path::new(&d.path("projects/boat/budget.zip")).exists());
    d.query("budget.txt");
    d.finds(&["budget.txt"]);
    std::fs::remove_file(d.path("projects/boat/budget.txt")).unwrap();
    let i = d.menu_index("Move to Recycle Bin");
    d.send("palette.menuRun", json!({ "i": i }));
    d.says("Couldn’t Move budget.txt to Recycle Bin");
}

#[test]
fn what_changes_on_disk_is_found_without_a_new_index() {
    let d = Disk::opened();
    d.query("harbour");
    d.until(|_| d.body()["empty"] == "No files found");
    std::fs::write(d.path("projects/harbour.md"), "x").unwrap();
    d.fake.disk_changed(vec![DiskChange::Folder { path: d.index_path("projects"), recursive: false }]);
    d.query("harbour.md");
    d.finds(&["harbour.md"]);
    d.until(|r| r.app.with(|c| matches!(c.files.status, Status::Ready { items: 7, .. })));
}

#[test]
fn a_folder_no_longer_searched_is_not_found_a_moment_longer() {
    let d = Disk::opened();
    d.query("photo");
    d.finds(&["photo.png"]);
    d.set(Key::FileSearchScopes, json!(["~/projects"]));
    assert!(d.titles().is_empty());
    d.until(|r| r.app.with(|c| matches!(c.files.status, Status::Ready { items: 4, .. })));
    d.set(Key::FileSearchScopes, json!([]));
    assert!(d.app.with(|c| matches!(c.files.status, Status::Ready { items: 0, .. })));
}

#[test]
fn an_index_that_cannot_be_made_says_so() {
    let d = Disk::new();
    d.set(Key::FileSearchScopes, json!(["/nothing/here"]));
    d.set(Key::FileSearchEnabled, true.into());
    d.app.with(|c| c.run_command(CommandId::SearchFiles));
    d.until(|_| d.body()["empty"]["text"] == "Couldn’t build the file index");
}

#[test]
fn the_stored_index_answers_at_the_next_start() {
    let d = Disk::on();
    let app = ajar_app::App::new(
        d.fake.clone(),
        std::sync::Arc::new(common::Shell::default()),
        ajar_app::DataDir::new(d._dir.path()),
        "0.1.0",
    );
    // The settings are written a moment after they change, so this start may not have them yet.
    app.with(|c| c.set_setting(Key::FileSearchEnabled, true.into()));
    app.with(|c| assert!(c.files.has_index, "{:?}", c.files.status));
}

#[test]
fn the_launcher_lists_files_only_when_asked_to() {
    let d = Disk::on();
    d.app.toggle_palette();
    d.query("budget");
    assert!(!d.sections().contains(&"Files".into()));
    d.set(Key::FileSearchShowInLauncher, true.into());
    d.until(|_| d.sections().contains(&"Files".into()));
    let at = d.sections().iter().position(|s| s == "Files").unwrap();
    let row = d.body()["sections"][at]["rows"][0].clone();
    assert_eq!((&row["trailing"], &row["subtitle"]), (&json!("File"), &json!(shown("~/projects/boat"))));
    assert!(d.sections()[at + 1..].iter().all(|s| s.starts_with("Use “budget”")), "{:?}", d.sections());
    d.query("bu");
    d.until(|_| !d.sections().contains(&"Files".into()));
}

#[test]
fn a_favorite_file_stands_among_the_favorite_apps() {
    let d = Disk::on();
    let file = d.url("photo.png");
    d.app.toggle_palette();
    let app = d.app.with(|c| c.index.entries().iter().find(|e| e.name == "Paint").unwrap().preference_key().to_owned());
    d.app.with(|c| Favorites::replace(&mut c.defaults, vec![file.clone(), app.clone()]));
    assert_eq!(d.titles()[..2], ["photo.png", "Paint"]);
    assert_eq!(d.body()["sections"][0]["rows"][0]["slot"], "1");
    d.key("ctrl+alt+ArrowDown");
    assert_eq!(d.titles()[..2], ["Paint", "photo.png"]);
    assert_eq!(d.selected(), "photo.png");
    assert_eq!(d.app.with(|c| Favorites::keys(&c.defaults)), [app, file]);
    // Found by name whatever the launcher lists, because the user chose it.
    d.query("photo.p");
    assert!(d.titles().contains(&"photo.png".into()));
    d.set(Key::FileSearchEnabled, false.into());
    d.query("");
    assert_eq!(d.titles()[0], "Paint");
}

#[test]
fn quick_look_opens_over_the_palette_and_closes_with_it() {
    let d = Disk::opened();
    d.query("budget.txt");
    d.finds(&["budget.txt"]);
    d.events();
    d.key("ctrl+y");
    d.says("\"title\":\"budget.txt\"");
    d.key("ctrl+y");
    d.says("quicklook null");
    d.key("ctrl+y");
    d.says("sails 40");
    *d.fake.front.lock().unwrap() = None;
    d.send("palette.blur", Value::Null);
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(d.view()["visible"].as_bool().unwrap(), "the focus went to Quick Look itself");
    *d.fake.front.lock().unwrap() = Some(FrontApp::default());
    d.app.handle("quicklook", "quicklook.blur", Value::Null).unwrap();
    d.says("quicklook null");
    // Quick Look goes first, the palette a moment later.
    d.until(|d| !d.view()["visible"].as_bool().unwrap());
}

#[test]
fn a_picture_is_served_only_while_it_is_shown() {
    let d = Disk::opened();
    d.query("photo");
    d.finds(&["photo.png"]);
    d.until(|_| d.detail()["stage"]["t"] == "picture");
    let key = d.detail()["stage"]["key"].as_str().unwrap().to_owned();
    assert!(d.app.picture(&key, 64).is_some());
    assert!(d.app.media(&key.replace(':', "-")).is_none(), "it is no film");
    d.query("budget.txt");
    d.finds(&["budget.txt"]);
    assert!(d.app.picture(&key, 64).is_none());
}

#[test]
fn sharing_lends_the_focus_once() {
    let d = Disk::opened();
    d.query("photo");
    d.finds(&["photo.png"]);
    let i = d.menu_index("Share…");
    d.send("palette.menuRun", json!({ "i": i }));
    d.says(&format!("share {}", d.path("photo.png")));
    d.send("palette.blur", Value::Null);
    assert!(d.view()["visible"].as_bool().unwrap());
    d.send("palette.blur", Value::Null);
    assert!(!d.view()["visible"].as_bool().unwrap());
}
#[test]
fn ctrl_enter_shows_the_file_in_its_folder() {
    let d = Disk::opened();
    d.query("budget.txt");
    d.finds(&["budget.txt"]);
    d.fake.take_calls();
    d.key("ctrl+Enter");
    assert_eq!(d.calls(1), [format!("reveal {}", d.path("projects/boat/budget.txt"))]);
}
#[test]
fn the_ignore_list_can_grow_and_give_up_its_defaults() {
    let d = Disk::opened();
    d.query("budget");
    d.finds(&["budget.txt", "budget.zip"]);
    d.set(Key::FileSearchRemovedDefaultPatterns, json!(["node_modules"]));
    d.finds(&["budget.js", "budget.txt", "budget.zip"]);
    d.set(Key::FileSearchIgnorePatterns, json!(["boat"]));
    d.finds(&["budget.js"]);
}

#[test]
fn a_folder_is_followed_however_its_path_was_spelled() {
    let d = Disk::new();
    // Another way to the same place, as a mapped drive or a junction is.
    #[cfg(unix)]
    std::os::unix::fs::symlink(d.home.join("projects"), d.home.join("alias")).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(d.home.join("alias")).arg(d.home.join("projects")).status().unwrap().success());
    d.set(Key::FileSearchScopes, json!(["~/alias/boat"]));
    d.set(Key::FileSearchEnabled, true.into());
    d.until(|r| r.app.with(|c| matches!(c.files.status, Status::Ready { .. })));
    assert_eq!(d.fake.watched(), [d.index_path("projects/boat")]);
    std::fs::write(d.path("projects/boat/harbour.md"), "x").unwrap();
    d.fake.disk_changed(vec![DiskChange::Folder { path: d.index_path("projects/boat"), recursive: false }]);
    d.app.with(|c| c.run_command(CommandId::SearchFiles));
    d.query("harbour.md");
    d.finds(&["harbour.md"]);
}
