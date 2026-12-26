//! Uninstall Application on real files under a folder that stands for the user's own.
mod common;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::launcher::stores::Favorites;
use ajar_core::palette::PaletteMode;
use ajar_core::uninstall::Registration;
use ajar_platform::AppInfo;
use common::Rig;
use serde_json::{json, Value};
use std::path::PathBuf;

struct Disk {
    r: Rig,
    folder: tempfile::TempDir,
    /// The same folder as Windows spells it out. The one above may be `C:\Users\RUNNER~1\…`.
    long: PathBuf,
}
impl Disk {
    fn at(&self, path: &str) -> PathBuf {
        path.split('/').fold(self.long.clone(), |all, p| all.join(p))
    }
    fn write(&self, path: &str, text: &str) {
        let path = self.at(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    fn text(&self, path: &str) -> String {
        self.at(path).to_string_lossy().into_owned()
    }
    fn app(&self, name: &str, path: &str) {
        let app = AppInfo { id: self.text(path), name: name.into(), target: self.text(path), identity: Some(self.text(path)), ..Default::default() };
        self.r.fake.apps.lock().unwrap().push(app);
    }
    fn open(&self) {
        let r = &self.r;
        r.app.with(|c| c.refresh_apps());
        r.send("palette.query", json!({ "text": "harbour" }));
        r.until(|r| r.titles().first().is_some_and(|t| t == "Harbour"));
        r.key("ctrl+k");
        r.send("palette.menuQuery", json!({ "text": "uninstall" }));
        r.key("Enter");
        r.until(|r| r.app.with(|c| c.uninstall.plan().is_some_and(|p| p.candidates.iter().all(|c| c.size.is_some()))));
        r.fake.take_calls();
    }
    fn body(&self) -> Value {
        self.r.shell.2.lock().unwrap().clone()
    }
    fn header(&self) -> String {
        self.body()["sections"][0]["title"].as_str().unwrap_or_default().into()
    }
    fn dialog(&self) -> Option<(String, String)> {
        self.r.app.with(|c| c.dialog().map(|d| (d.title.clone(), d.message.clone().unwrap_or_default())))
    }
    fn answer(&self) {
        self.r.app.with(|c| c.choose(0));
        self.r.until(|r| r.app.with(|c| !c.uninstall.is_moving));
    }
    fn mode(&self) -> PaletteMode {
        self.r.app.with(|c| c.palette.mode())
    }
}
/// Harbour with leftovers of every kind, next to things that are not its own.
fn disk() -> Disk {
    let r = Rig::expanded();
    let folder = tempfile::Builder::new().prefix("ajar").rand_bytes(6).tempdir().unwrap();
    let long = folder.path().canonicalize().unwrap().to_string_lossy().trim_start_matches(r"\\?\").into();
    let d = Disk { r, folder, long };
    *d.r.fake.home.lock().unwrap() = d.folder.path().to_string_lossy().into_owned();
    d.write("Program Files/Harbour/harbour.exe", "12345");
    d.write("Program Files/Harbour/data/map.bin", "1234567890");
    d.write("AppData/Roaming/Harbour/settings.json", "123");
    d.write("AppData/Local/Harbour/cache/1", "1234");
    d.write("AppData/Local/Harbour Tools/keep", "1");
    d.write("Harbour/their own work.txt", "1");
    d.write("Desktop/Boats.lnk", &d.text("Program Files/Harbour/harbour.exe"));
    d.write("Desktop/Harbour.lnk", &d.text("Elsewhere/harbour.exe"));
    d.app("Harbour", "Program Files/Harbour/harbour.exe");
    d.app("Harbour Tools", "Program Files/Harbour Tools/tools.exe");
    d
}
fn registered(d: &Disk) {
    let folder = d.text("Program Files/Harbour");
    let r = Registration { key: "user\\Harbour".into(), name: "Harbour".into(), folder: Some(folder), uninstall: Some("unins000.exe /S".into()), ..Default::default() };
    d.r.fake.installed.lock().unwrap().push(r);
}

#[test]
fn an_app_and_its_leftovers_are_listed_weighed_and_filtered() {
    let d = disk();
    d.open();
    assert_eq!((d.mode(), d.r.titles()), (PaletteMode::Uninstall, ["Harbour", "Harbour", "Harbour", "Boats.lnk"].map(String::from).to_vec()));
    let rows = d.body()["sections"][0]["rows"].clone();
    assert_eq!((&rows[0]["trailing"], &rows[0]["note"], &rows[0]["check"]), (&json!("15 bytes"), &json!(null), &json!({ "on": true })));
    assert_eq!(rows[0]["subtitle"].as_str().unwrap().replace('\\', "/"), "~/Program Files");
    assert_eq!((&rows[1]["note"], &rows[1]["trailing"]), (&json!("matched by name"), &json!("4 bytes")));
    assert_eq!(rows[3]["note"], "shortcut");
    assert!(d.header().starts_with("4 of 4 files selected · "), "{}", d.header());

    d.r.send("palette.query", json!({ "text": "roaming" }));
    assert_eq!(d.r.titles(), ["Harbour"]);
    d.r.key("ctrl+Enter");
    assert!(d.header().starts_with("3 of 4"), "{}", d.header());
    d.r.send("palette.activate", json!({ "i": 0, "twice": true }));
    d.r.send("palette.check", json!({ "i": 0 }));
    assert!(d.header().starts_with("3 of 4"), "{}", d.header());
    d.r.send("palette.query", json!({ "text": "zzz" }));
    assert_eq!(d.body()["empty"], "No matching files");
    d.r.send("palette.query", json!({ "text": "" }));
    d.r.key("ctrl+alt+c");
    assert_eq!((d.r.calls(1), d.mode()), (vec![format!("copy {}", d.text("Program Files/Harbour"))], PaletteMode::Uninstall));
    d.r.key("ctrl+shift+i");
    assert_eq!(d.r.calls(1), [format!("properties {}", d.text("Program Files/Harbour"))]);
}

#[test]
fn what_is_ticked_goes_to_the_recycle_bin_and_the_app_is_forgotten() {
    let d = disk();
    let identity = d.text("Program Files/Harbour/harbour.exe");
    let action = HotKeyAction::App(identity.clone());
    let keys = KeyShortcut::new(b'H' as u16, Modifiers::WIN | Modifiers::CTRL);
    d.r.app.with(|c| {
        Favorites::toggle(&mut c.defaults, &identity);
        c.set_hotkey(action.clone(), Some(HotKeyBinding::Combo(keys)));
    });
    d.r.fake.running.lock().unwrap().insert(identity.clone());
    d.open();
    d.r.app.with(|c| c.running.insert(identity.clone()));
    // Not the settings.
    let roaming = d.r.app.with(|c| c.uninstall.plan().unwrap().candidates.iter().position(|c| c.location.contains("Roaming")).unwrap());
    d.r.send("palette.check", json!({ "i": roaming }));
    d.r.key("Enter");
    let (title, message) = d.dialog().unwrap();
    assert_eq!(title, "Uninstall “Harbour”?");
    assert!(message.starts_with("3 items (") && message.ends_with("where you can put them back. Harbour will quit first."), "{message}");
    assert!(d.at("AppData/Local/Harbour").exists() && d.r.fake.take_calls().is_empty(), "nothing may go before the answer");
    d.answer();
    let calls = d.r.fake.take_calls();
    assert!(calls[0].starts_with("quit ") && calls[1..].iter().filter(|c| c.starts_with("recycle ")).count() == 3, "{calls:?}");
    assert!(!d.at("Program Files/Harbour").exists() && !d.at("AppData/Local/Harbour").exists());
    for kept in ["AppData/Roaming/Harbour", "AppData/Local/Harbour Tools", "Harbour/their own work.txt", "Desktop/Harbour.lnk"] {
        assert!(d.at(kept).exists(), "{kept} is gone");
    }
    assert_eq!(d.mode(), PaletteMode::Launcher);
    assert!(d.r.events().iter().any(|e| e.contains("Moved 3 items to the Recycle Bin · ")), "{:?}", d.r.events());
    d.r.app.with(|c| {
        assert!(!Favorites::keys(&c.defaults).contains(&identity));
        assert!(c.shortcuts.caps(&action).is_none());
    });
}

#[test]
fn an_app_with_an_uninstaller_goes_by_it_and_only_the_rest_is_moved() {
    let d = disk();
    registered(&d);
    d.r.fake.guarded.lock().unwrap().extend([d.text("Program Files/Harbour"), d.text("Desktop/Boats.lnk")]);
    d.open();
    assert_eq!(d.r.titles(), ["Harbour", "Harbour", "Harbour"], "a shortcut only an administrator may move is left to it");
    d.r.key("Enter");
    let (_, message) = d.dialog().unwrap();
    assert!(message.starts_with("Its own uninstaller will remove the app for good. 2 items ("), "{message}");
    d.answer();
    let calls = d.r.fake.take_calls();
    assert_eq!(calls[0], "remove Harbour with unins000.exe /S");
    assert_eq!(calls.iter().filter(|c| c.starts_with("recycle ")).count(), 2, "{calls:?}");
    assert!(d.r.events().iter().any(|e| e.contains("Uninstalled Harbour · Moved 2 items to the Recycle Bin")), "{:?}", d.r.events());
}

#[test]
fn an_app_that_stays_keeps_its_files() {
    let d = disk();
    registered(&d);
    *d.r.fake.refuses_removal.lock().unwrap() = true;
    d.open();
    d.r.key("Enter");
    d.answer();
    let (title, message) = d.dialog().unwrap();
    assert_eq!((title.as_str(), message.as_str()), ("Nothing Was Moved", "Harbour is still installed. Its uninstaller didn’t finish."));
    assert!(d.at("AppData/Roaming/Harbour").exists() && d.mode() == PaletteMode::Uninstall);
    d.r.app.with(|c| c.choose(0));

    let identity = d.text("Program Files/Harbour/harbour.exe");
    d.r.fake.running.lock().unwrap().insert(identity.clone());
    d.r.fake.stubborn.lock().unwrap().insert(identity);
    d.r.fake.take_calls();
    d.r.key("Enter");
    d.r.app.with(|c| c.choose(0));
    std::thread::sleep(std::time::Duration::from_millis(5200));
    d.r.until(|r| r.app.with(|c| c.dialog().is_some()));
    assert_eq!(d.dialog().unwrap().1, "Harbour didn’t quit. Quit it, then try again.");
    assert_eq!(d.r.fake.take_calls().len(), 1, "only asked to quit");
}

#[test]
fn a_locked_file_can_not_be_ticked_and_says_why() {
    let d = disk();
    d.r.fake.guarded.lock().unwrap().insert(d.text("AppData/Local/Harbour"));
    d.open();
    assert!(d.header().starts_with("3 of 3"), "{}", d.header());
    let check = d.body()["sections"][0]["rows"][1]["check"].clone();
    assert_eq!(check, json!({ "on": false, "locked": "Only an administrator can move it. Delete it in Explorer instead." }));
    d.r.send("palette.check", json!({ "i": 1 }));
    assert!(d.header().starts_with("3 of 3"));
    // One that goes away behind our back is told, and the rest still goes.
    std::fs::remove_dir_all(d.at("AppData/Roaming/Harbour")).unwrap();
    d.r.key("Enter");
    d.answer();
    let (title, message) = d.dialog().unwrap();
    assert_eq!((title.as_str(), message.as_str()), ("Some Items Weren’t Moved", "Harbour — It is no longer there."));
}

#[test]
fn a_store_app_goes_whole_and_leaving_the_screen_ends_the_search() {
    let d = disk();
    d.r.fake.apps.lock().unwrap().clear();
    let id = "harbour_abc!app";
    let app = AppInfo { id: format!("shell:AppsFolder\\{id}"), name: "Harbour".into(), target: id.into(), identity: Some(id.into()), ..Default::default() };
    d.r.fake.apps.lock().unwrap().push(app);
    let package = Registration { key: "Harbour_1".into(), name: "Harbour".into(), folder: Some(d.text("Program Files/Harbour")), ..Default::default() };
    d.r.fake.packages.lock().unwrap().insert(id.into(), package);
    d.open();
    assert_eq!(d.r.titles(), ["Harbour"]);
    d.r.key("Escape");
    d.r.app.with(|c| assert!(c.uninstall.plan().is_none() && c.uninstall.app.is_none()));
    d.r.key("Escape");
    d.open();
    d.r.key("Enter");
    assert_eq!(d.dialog().unwrap().1, "Windows will remove the app for good.");
    d.answer();
    assert_eq!(d.r.fake.take_calls()[0], "remove Harbour with Windows");
}

/// A folder that is only a way into another.
fn link(to: &std::path::Path, at: &std::path::Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(at).arg(to).status().unwrap().success());
}
#[test]
fn a_folder_that_leads_elsewhere_is_not_looked_into() {
    let d = disk();
    registered(&d);
    d.r.fake.installed.lock().unwrap()[0].publisher = Some("Acme".into());
    d.write("Work/Harbour/their own.txt", "1");
    d.write("AppData/Local/Acme/Harbour/cache", "1");
    link(&d.at("Work"), &d.at("AppData/Roaming/Acme"));
    std::fs::create_dir_all(d.at("Start Menu")).unwrap();
    d.write("Work/Sails.lnk", &d.text("Program Files/Harbour/harbour.exe"));
    link(&d.at("Work"), &d.at("Start Menu/Boats"));
    d.open();
    let paths: Vec<String> = d.r.app.with(|c| c.uninstall.plan().unwrap().candidates.iter().map(|c| c.path.clone()).collect());
    assert!(paths.contains(&d.text("AppData/Local/Acme/Harbour")), "{paths:?}");
    assert!(!paths.iter().any(|p| p.contains("Roaming") && p.contains("Acme") || p.contains("Sails")), "{paths:?}");
}
#[test]
fn a_part_of_a_product_says_what_goes_with_it() {
    let d = disk();
    registered(&d);
    d.r.fake.installed.lock().unwrap()[0].name = "Seaside Suite".into();
    d.open();
    d.r.key("Enter");
    let (_, message) = d.dialog().unwrap();
    assert!(message.starts_with("“Harbour” is part of “Seaside Suite”, and its uninstaller will remove all of that for good. "), "{message}");
}
#[test]
fn the_app_goes_last_so_a_failure_can_be_tried_again() {
    let d = disk();
    d.open();
    d.r.key("Enter");
    d.answer();
    let moved: Vec<String> = d.r.fake.take_calls().into_iter().filter(|c| c.starts_with("recycle ")).collect();
    assert_eq!(moved.len(), 4);
    assert_eq!(moved[3], format!("recycle {}", d.text("Program Files/Harbour")));
}
#[test]
fn an_app_that_went_to_the_tray_has_not_quit() {
    let d = disk();
    let identity = d.text("Program Files/Harbour/harbour.exe");
    d.r.fake.background.lock().unwrap().insert(identity);
    d.open();
    d.r.key("Enter");
    assert!(d.dialog().unwrap().1.ends_with("Harbour will quit first."));
    d.r.app.with(|c| c.choose(0));
    std::thread::sleep(std::time::Duration::from_millis(5200));
    d.r.until(|r| r.app.with(|c| c.dialog().is_some()));
    assert_eq!(d.dialog().unwrap().1, "Harbour didn’t quit. Quit it, then try again.");
    assert!(d.at("AppData/Roaming/Harbour").exists());
}
