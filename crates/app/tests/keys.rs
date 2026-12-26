//! The keys that mean the same on every screen of the palette.

mod common;

use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use common::*;
use serde_json::json;

fn mode(r: &Rig) -> String {
    r.view()["mode"].as_str().unwrap().into()
}
fn clipboard(r: &Rig) {
    r.app.with(|c| c.set_setting(Key::ClipboardEnabled, true.into()));
    r.app.with(|c| c.run_command(CommandId::ClipboardHistory));
    assert_eq!(mode(r), "clipboard");
}

#[test]
fn escape_clears_then_goes_back_then_closes() {
    let r = Rig::expanded();
    clipboard(&r);
    r.send("palette.query", json!({ "text": "x" }));
    r.key("Escape");
    assert_eq!((r.view()["query"].as_str(), mode(&r).as_str()), (Some(""), "clipboard"));
    r.key("Escape");
    assert_eq!((mode(&r).as_str(), &r.view()["visible"]), ("launcher", &json!(true)));
    r.key("Escape");
    assert_eq!(r.view()["visible"], false);
}
#[test]
fn backspace_in_an_empty_search_goes_back_but_never_closes() {
    let r = Rig::expanded();
    clipboard(&r);
    r.send("palette.query", json!({ "text": "x" }));
    r.key("Backspace");
    assert_eq!(mode(&r), "clipboard", "there is still something to delete");
    r.send("palette.query", json!({ "text": "" }));
    r.key("Backspace");
    assert_eq!(mode(&r), "launcher");
    r.key("Backspace");
    assert_eq!(r.view()["visible"], true);
}
#[test]
fn a_screen_opened_by_its_shortcut_goes_back_to_the_launcher() {
    let r = Rig::new();
    r.app.with(|c| c.set_setting(Key::CompactMode, false.into()));
    clipboard(&r);
    r.key("Backspace");
    assert_eq!((mode(&r).as_str(), &r.view()["visible"]), ("launcher", &json!(true)));
}
#[test]
fn ctrl_w_closes_and_ctrl_comma_opens_settings() {
    let r = Rig::expanded();
    r.events();
    r.key("ctrl+w");
    assert_eq!(r.events(), ["hide true"]);
    r.app.toggle_palette();
    r.events();
    r.key("ctrl+,");
    assert!(r.events().contains(&"window settings -".to_string()));
}
#[test]
fn arrows_move_the_selection() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "applications" }));
    let first = r.selected();
    r.key("ArrowDown");
    assert_ne!(r.selected(), first);
    r.key("ArrowUp");
    assert_eq!(r.selected(), first);
}
#[test]
fn tab_goes_from_the_launcher_to_the_clipboard_and_back() {
    let r = Rig::expanded();
    r.app.with(|c| c.set_setting(Key::ClipboardEnabled, true.into()));
    r.key("Tab");
    assert_eq!(mode(&r), "clipboard");
    r.key("Tab");
    assert_eq!(mode(&r), "launcher");
}
