//! The interface in another language, from the first start on.

mod common;
use ajar_core::l10n;
use ajar_core::settings::Key;
use common::*;
use serde_json::json;

/// One test, for the language is the whole process's.
#[test]
fn the_first_start_settles_the_language_and_a_change_waits_for_a_relaunch() {
    let r = Rig::new();
    assert_eq!(l10n::language(), "en");
    assert_eq!(r.app.with(|c| c.look().language), "en");
    r.events();
    // The same one again asks nothing.
    r.app.with(|c| c.set_setting(Key::Language, "en".into()));
    assert!(!r.events().iter().any(|e| e.starts_with("dialog ")));

    r.app.with(|c| c.set_setting(Key::Language, "de".into()));
    let asked = r.events().into_iter().find(|e| e.starts_with("dialog ")).expect("a question");
    assert!(asked.contains("Relaunch Ajar?") && asked.contains("The new language applies after Ajar relaunches.") && asked.contains("Later"), "{asked}");
    assert_eq!(l10n::language(), "en", "nothing changes under one's hands");
    let id = serde_json::from_str::<serde_json::Value>(&asked["dialog ".len()..]).unwrap()["id"].clone();
    r.app.handle("dialog", "dialog.choose", json!({ "id": id, "i": 0 })).unwrap();
    assert!(r.events().contains(&"relaunch".to_owned()));

    r.app.flush();
    let again = Rig::on(r._dir);
    assert_eq!((l10n::language(), again.app.with(|c| c.look().language)), ("de", "de".into()));
    let v = again.view();
    assert_eq!(v["placeholder"], "Nach Apps und Befehlen suchen …");
    again.send("palette.query", json!({ "text": "clipboard history" }));
    assert_eq!(again.titles()[0], "Zwischenablageverlauf");
}
