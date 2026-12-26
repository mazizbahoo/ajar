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

#[test]
fn a_drop_is_kept_for_its_display_and_another_size_keeps_its_middle() {
    let r = Rig::new();
    let kept = |r: &Rig| r.app.with(|c| (c.defaults.get(Key::PalettePosition).clone(), c.defaults.get(Key::PaletteExpandedCenterDisplays).clone()));
    let at = |x: f64, y: f64| Some(ajar_core::palette::placement::Point { x, y });
    r.app.with(|c| c.palette_dropped("one", at(300.0, 200.0), false));
    r.app.with(|c| c.palette_dropped("two", at(500.0, 100.0), true));
    assert_eq!(kept(&r), (json!({ "one": [300.0, 200.0], "two": [500.0, 100.0] }), json!(["two"])));
    let width = |r: &Rig| r.app.with(|c| c.palette_width());
    let before = width(&r);
    r.app.with(|c| c.set_setting(Key::InterfaceSize, json!("large")));
    let shift = (before - width(&r)) / 2.0;
    assert!(shift < 0.0);
    assert_eq!(kept(&r).0, json!({ "one": [300.0 + shift, 200.0], "two": [500.0 + shift, 100.0] }));
    // Home forgets the place, and a drop elsewhere forgets the middle.
    r.app.with(|c| c.palette_dropped("one", None, false));
    r.app.with(|c| c.palette_dropped("two", at(1.0, 2.0), false));
    assert_eq!(kept(&r), (json!({ "two": [1.0, 2.0] }), json!([])));
}

#[test]
fn a_search_is_kept_as_long_as_it_was_told_to_and_comes_back_selected() {
    let r = Rig::expanded();
    let hide_and_show = |r: &Rig| {
        r.send("palette.query", json!({ "text": "edge" }));
        let before = r.view()["tokens"]["select"].as_u64().unwrap();
        r.key("ctrl+w");
        r.app.toggle_palette();
        (r.view()["query"].as_str().unwrap().to_string(), r.view()["tokens"]["select"].as_u64().unwrap() - before)
    };
    assert_eq!(hide_and_show(&r), (String::new(), 0));
    r.app.with(|c| c.set_setting(Key::PopToRootTimeout, 30.into()));
    assert_eq!(hide_and_show(&r), ("edge".into(), 1));
}
