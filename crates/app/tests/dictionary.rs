//! Define Word, from the command and the fallback to the copy and the web, on the made-up computer.
mod common;
use ajar_core::launcher::stores::Visibility;
use ajar_core::launcher::{AppEntry, CommandId};
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use common::Rig;
use serde_json::{json, Value};

fn rig() -> Rig {
    let r = Rig::new();
    r.app.with(|c| c.set_setting(Key::CompactMode, false.into()));
    r
}
fn body(r: &Rig) -> Value {
    r.shell.2.lock().unwrap().clone()
}
fn query(r: &Rig, text: &str) {
    r.send("palette.query", json!({ "text": text }));
}

#[test]
fn a_word_is_defined_as_it_is_typed_and_copied_whole() {
    let r = rig();
    r.app.with(|c| c.run_command(CommandId::Define));
    assert_eq!(body(&r)["empty"], "Type a word to define");
    assert_eq!(r.view()["primary"], Value::Null);
    query(&r, "qzx");
    assert_eq!(body(&r)["empty"], "No definition found");
    query(&r, "mango");
    assert_eq!(body(&r)["page"], "dictionary");
    assert_eq!(body(&r)["data"]["blocks"][0]["word"], "mango");
    assert_eq!(r.view()["primary"]["title"], "Copy Definition");
    r.key("Enter");
    r.until(|r| r.fake.clipboard_now().starts_with("mango | ˈmæŋɡoʊ |\nnoun\n1 "));
    assert!(!r.app.with(|c| c.palette.is_visible()));
}

#[test]
fn the_thesaurus_is_chosen_in_the_header_and_kept() {
    let r = rig();
    r.app.with(|c| c.run_command(CommandId::Define));
    query(&r, "good");
    assert_eq!(r.view()["header"][0]["title"], "Dictionary");
    r.key("ctrl+p");
    let menu = r.view()["menu"].clone();
    assert_eq!(menu["items"].as_array().unwrap().iter().map(|i| i["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Dictionary", "Thesaurus"]);
    r.key("ArrowDown");
    r.key("Enter");
    assert_eq!(r.view()["header"][0]["title"], "Thesaurus");
    assert!(body(&r).to_string().contains("antonyms "));
    r.app.with(|c| c.hide_palette(false));
    r.app.with(|c| c.run_command(CommandId::Define));
    assert_eq!(r.view()["header"][0]["title"], "Thesaurus");
}

#[test]
fn ctrl_enter_opens_a_fuller_dictionary() {
    let r = rig();
    r.app.with(|c| c.run_command(CommandId::Define));
    query(&r, "ice cream");
    r.key("ctrl+Enter");
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("https://en.wiktionary.org/wiki/ice%20cream")));
}

#[test]
fn the_fallback_opens_on_what_was_typed_and_goes_with_the_command() {
    let r = rig();
    let offered = |r: &Rig| r.app.with(|c| c.fallbacks("tide").iter().map(|(f, _)| f.id()).collect::<Vec<_>>());
    let define = offered(&r).into_iter().find(|id| id.contains("define")).expect("a fallback");
    r.app.with(|c| c.show_palette(PaletteMode::Launcher, false, Some("tide")));
    r.app.with(|c| {
        let f = c.fallbacks("tide").into_iter().find(|(f, _)| f.id() == define).unwrap().0;
        c.run_fallback(&f);
    });
    assert_eq!(body(&r)["data"]["term"], "tide");
    r.app.with(|c| Visibility::set_item_visible(&mut c.defaults, AppEntry::command(CommandId::Define).preference_key(), false));
    assert!(!offered(&r).contains(&define));
}
