//! The emoji picker from the search to the paste, on the made-up computer.
mod common;
use ajar_core::launcher::CommandId;
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_platform::FrontApp;
use common::Rig;
use serde_json::{json, Value};

fn rig() -> Rig {
    let r = Rig::new();
    r.app.with(|c| c.set_setting(Key::CompactMode, false.into()));
    *r.fake.front.lock().unwrap() = Some(FrontApp { identity: "notepad".into(), name: "Notes".into(), ..Default::default() });
    r.until(|r| r.app.with(|c| c.emoji.index.is_some()));
    r.app.with(|c| c.run_command(CommandId::SearchEmoji));
    r
}
fn body(r: &Rig) -> Value {
    r.shell.2.lock().unwrap().clone()
}
fn sections(r: &Rig) -> Vec<String> {
    body(r)["sections"].as_array().unwrap().iter().map(|s| s["title"].as_str().unwrap().to_owned()).collect()
}
fn selection(r: &Rig) -> u64 {
    r.view()["selection"].as_u64().unwrap()
}
fn query(r: &Rig, text: &str) {
    r.send("palette.query", json!({ "text": text }));
}
fn menu(r: &Rig) -> Vec<(String, bool)> {
    let items = r.view()["menu"]["items"].as_array().cloned().unwrap_or_default();
    items.iter().map(|i| (i["title"].as_str().unwrap().into(), i["enabled"] == true)).collect()
}

#[test]
fn an_emoji_is_found_toned_pasted_and_remembered() {
    let r = rig();
    assert_eq!(body(&r)["kind"], "grid");
    assert_eq!(body(&r)["columns"], 8);
    assert_eq!(sections(&r).len(), 14);
    assert_eq!(sections(&r)[0], "Smileys & People");
    r.app.with(|c| c.set_setting(Key::EmojiSkinTone, "dark".into()));
    query(&r, "hand waving");
    assert_eq!(sections(&r), ["Results"]);
    assert_eq!(r.selected(), "👋🏿");
    assert_eq!(r.view()["primary"]["title"], "Paste to Notepad");
    r.fake.take_calls();
    r.key("Enter");
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.starts_with("paste")));
    assert!(r.fake.take_calls().contains(&"write 👋🏿".to_owned()));
    assert!(!r.view()["visible"].as_bool().unwrap());
    r.app.with(|c| {
        assert_eq!(c.emoji.frequent.records[0].glyph, "👋", "the plain glyph is counted");
        assert!(c.clip.store.items().is_empty(), "what we write ourselves is no copy of the user's");
        c.run_command(CommandId::SearchEmoji);
    });
    query(&r, "");
    assert_eq!(sections(&r)[0], "Frequently Used");
}

#[test]
fn arrows_move_by_the_rows_that_are_seen() {
    let r = rig();
    r.key("ArrowDown");
    r.key("ArrowRight");
    assert_eq!(selection(&r), 9);
    r.key("ArrowUp");
    r.key("ArrowLeft");
    r.key("ArrowLeft");
    assert_eq!(selection(&r), 0);
    r.key("ctrl+=");
    assert_eq!(body(&r)["columns"], 7);
    r.key("ArrowDown");
    assert_eq!(selection(&r), 7);
    r.key("ctrl+=");
    r.key("ctrl+=");
    assert_eq!(body(&r)["columns"], 6);
    r.key("ctrl+0");
    assert_eq!(body(&r)["columns"], 8);
    r.key("ctrl+-");
    r.key("Escape");
    r.app.with(|c| c.run_command(CommandId::SearchEmoji));
    assert_eq!(body(&r)["columns"], 8, "a zoom lasts as long as the picker is open");
}

#[test]
fn pins_lead_the_grid_and_keep_the_highlight() {
    let r = rig();
    let first = r.selected();
    r.key("ctrl+.");
    assert_eq!(sections(&r)[0], "Pinned");
    assert_eq!((r.selected(), selection(&r)), (first.clone(), 1), "the highlight stays on the copy it was on");
    r.key("ArrowRight");
    let second = r.selected();
    r.key("ctrl+.");
    assert_eq!(r.titles()[..2], [first.clone(), second.clone()]);
    for _ in 0..3 {
        r.key("ArrowLeft");
    }
    assert_eq!(selection(&r), 0);
    r.key("ctrl+alt+ArrowUp");
    assert_eq!(selection(&r), 0, "the first pin has nowhere to go");
    r.key("ctrl+k");
    let items = menu(&r);
    assert!(items.contains(&("Unpin Emoji".into(), true)));
    assert!(items.contains(&("Move Up in Pinned".into(), false)));
    assert!(items.contains(&("Move Down in Pinned".into(), true)));
    assert!(items.contains(&("Actual Size".into(), false)));
    assert_eq!(items.len(), 9);
    r.key("Escape");
    r.key("ctrl+alt+ArrowDown");
    assert_eq!((selection(&r), &r.titles()[..2]), (1, &[second.clone(), first.clone()][..]));
    r.key("ctrl+.");
    assert_eq!((selection(&r), r.selected()), (0, second.clone()));
    // The file is written, and a new start reads it back.
    r.app.flush();
    assert_eq!(r.app.data().read("emoji-pinned.json"), json!([second]).to_string());
}

#[test]
fn several_go_over_with_the_window_open() {
    let r = rig();
    r.key("ArrowRight");
    r.key("ArrowRight");
    let chosen = r.selected();
    r.fake.take_calls();
    r.key("alt+Enter");
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.starts_with("paste")));
    assert!(r.view()["visible"].as_bool().unwrap());
    assert_eq!(sections(&r)[0], "Frequently Used");
    assert_eq!((selection(&r), r.selected()), (3, chosen), "the new section pushes the highlight along");
    r.key("ctrl+Enter");
    assert!(!r.view()["visible"].as_bool().unwrap());
}

#[test]
fn the_filter_narrows_the_grid_and_the_results() {
    let r = rig();
    r.key("ctrl+p");
    assert_eq!(menu(&r).len(), 17);
    r.app.with(|c| c.palette.set_filter("fl"));
    assert_eq!(sections(&r), ["Flags"]);
    query(&r, "red");
    assert!(!r.titles().contains(&"❤️".to_owned()));
    r.app.with(|c| c.palette.set_filter("pinned"));
    assert!(sections(&r).is_empty());
    assert_eq!(body(&r)["empty"], "No emoji found");
}

#[test]
fn off_means_no_command_no_screen_and_no_catalog() {
    let r = rig();
    r.app.with(|c| c.set_setting(Key::EmojiEnabled, false.into()));
    r.app.with(|c| {
        assert_eq!(c.palette.mode(), PaletteMode::Launcher);
        assert!(c.emoji.index.is_none());
        assert!(c.index.get("command:search-emoji").is_none());
        c.set_setting(Key::EmojiEnabled, true.into());
    });
    r.until(|r| r.app.with(|c| c.emoji.index.is_some()));
}

#[test]
fn a_zoom_keeps_the_highlight_on_its_emoji() {
    let r = rig();
    r.app.with(|c| {
        let glyphs: Vec<String> = c.emoji.index.as_ref().unwrap().entries.iter().skip(40).take(20).map(|e| e.glyph.clone()).collect();
        for (i, glyph) in glyphs.iter().enumerate() {
            c.emoji.frequent.record(glyph, i as f64);
        }
    });
    r.key("Home");
    for _ in 0..4 {
        r.key("ArrowDown");
    }
    let before = (r.selected(), selection(&r));
    r.key("ctrl+=");
    assert_eq!(body(&r)["columns"], 7);
    assert_eq!((r.selected(), selection(&r)), (before.0.clone(), before.1 - 2));
    r.key("ctrl+-");
    assert_eq!((r.selected(), selection(&r)), before);
}
