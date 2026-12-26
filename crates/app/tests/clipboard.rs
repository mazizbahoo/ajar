//! Clipboard history from the copy to the paste, on the made-up computer.
mod common;
use ajar_core::clipboard::capture::ImageData;
use ajar_core::clipboard::ClipFilter;
use ajar_core::launcher::CommandId;
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_platform::{Copy, FileFacts, FrontApp};
use common::Rig;
use serde_json::{json, Value};

fn app(identity: &str) -> Option<FrontApp> {
    Some(FrontApp { identity: identity.into(), name: "Notes".into(), executable: Some(format!("C:\\Apps\\{identity}.exe").into()), ..Default::default() })
}
fn rig() -> Rig {
    let r = Rig::new();
    r.app.with(|c| c.set_setting(Key::CompactMode, false.into()));
    *r.fake.front.lock().unwrap() = app("notepad");
    r.events();
    r.fake.take_calls();
    r
}
fn copies(r: &Rig, text: &str) {
    r.fake.copies_text(text);
}
fn open(r: &Rig) {
    r.app.with(|c| c.run_command(CommandId::ClipboardHistory));
}
fn newest(r: &Rig) -> Option<String> {
    r.app.with(|c| c.clip.store.items().first().and_then(|i| i.text.clone()))
}
fn detail(r: &Rig) -> Value {
    r.shell.3.lock().unwrap().clone()
}
fn info(r: &Rig, label: &str) -> Option<String> {
    let rows = detail(r)["info"].as_array().cloned().unwrap_or_default();
    rows.iter().find(|i| i["label"] == label).map(|i| i["value"].as_str().unwrap().to_owned())
}
fn hud(r: &Rig, words: &str) {
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.starts_with("hud ") && e.contains(words)));
}
fn called(r: &Rig, call: &str) {
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c == call));
}
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(w, h).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn copies_are_kept_shown_and_pasted_into_the_app_behind() {
    let r = rig();
    for text in ["one", "two words here", "#ff5733"] {
        copies(&r, text);
    }
    open(&r);
    assert_eq!(r.titles(), ["#ff5733", "two words here", "one"]);
    assert_eq!(detail(&r)["stage"]["t"], "color");
    assert_eq!(r.view()["primary"]["title"], "Paste to Notepad");
    let body = r.view()["bodyRev"].clone();
    r.key("ArrowDown");
    assert_eq!(r.view()["bodyRev"], body, "the highlight moves without sending the list again");
    assert_eq!((info(&r, "Characters").unwrap(), info(&r, "Words").unwrap()), ("14".into(), "3".into()));
    assert_eq!(info(&r, "Source").as_deref(), Some("Notepad"));
    r.key("Enter");
    called(&r, "paste into Notes");
    assert!(r.events().contains(&"hide true".into()), "the app behind has the keyboard back first");
    r.until(|r| newest(r).as_deref() == Some("two words here"));
    // Our own write is not a new copy.
    assert_eq!(r.app.with(|c| c.clip.store.items().len()), 3);
}
#[test]
fn secrets_and_kept_out_apps_leave_no_trace() {
    let r = rig();
    r.fake.copies(Copy { text: Some("hunter2".into()), ..Default::default() }, true);
    r.app.with(|c| c.set_setting(Key::ClipboardDisabledApps, json!(["KeePass.exe"])));
    *r.fake.front.lock().unwrap() = app("keepass");
    copies(&r, "hunter3");
    assert_eq!(newest(&r), None);
    *r.fake.front.lock().unwrap() = app("notepad");
    copies(&r, "fine");
    assert_eq!(newest(&r).as_deref(), Some("fine"));
}
#[test]
fn switched_off_nothing_listens_and_the_commands_leave() {
    let r = rig();
    copies(&r, "before");
    open(&r);
    r.app.with(|c| c.set_setting(Key::ClipboardEnabled, false.into()));
    copies(&r, "while off");
    r.app.with(|c| {
        assert_eq!(c.palette.mode(), PaletteMode::Launcher);
        assert!(!c.offers(CommandId::ClipboardHistory) && !c.offers(CommandId::PasteSequentially));
        assert!(!c.clip.store.is_open());
        c.set_setting(Key::ClipboardEnabled, true.into());
    });
    r.until(|r| newest(r).as_deref() == Some("before"));
    copies(&r, "after");
    assert_eq!(newest(&r).as_deref(), Some("after"));
}
#[test]
fn the_other_chords_copy_or_keep_the_window() {
    let r = rig();
    copies(&r, "old");
    copies(&r, "new");
    open(&r);
    r.key("ArrowDown");
    r.key("alt+Enter");
    called(&r, "paste into Notes");
    // Lending the keyboard is not a click outside.
    r.send("palette.blur", Value::Null);
    r.until(|r| r.shell.0.lock().unwrap().iter().filter(|e| e.starts_with("show")).count() == 2);
    assert_eq!(r.view()["visible"], true);
    assert_eq!(newest(&r).as_deref(), Some("new"), "it is not moved to the front");
    r.fake.take_calls();
    r.key("ctrl+Enter");
    r.until(|r| newest(r).as_deref() == Some("old"));
    assert!(!r.fake.take_calls().iter().any(|c| c.starts_with("paste")), "copied and not pasted");
    assert_eq!(r.view()["visible"], false);
}
#[test]
fn a_copy_made_while_it_is_open_takes_the_highlight() {
    let r = rig();
    copies(&r, "a");
    copies(&r, "b");
    open(&r);
    r.key("ArrowDown");
    copies(&r, "c");
    assert_eq!((r.titles().len(), r.selected().as_str()), (3, "c"));
    r.send("palette.query", json!({ "text": "b" }));
    copies(&r, "bb");
    assert_eq!(r.selected(), "bb");
}
#[test]
fn pins_lead_answer_digits_and_survive_delete_all() {
    let r = rig();
    for text in ["one", "two", "three"] {
        copies(&r, text);
    }
    open(&r);
    assert_eq!(r.selected(), "three");
    r.key("ArrowDown");
    r.key("ArrowDown");
    r.key("ctrl+.");
    assert_eq!(r.titles(), ["one", "three", "two"]);
    assert_eq!(r.selected(), "one");
    let body = r.shell.2.lock().unwrap().clone();
    assert_eq!((&body["sections"][0]["title"], &body["sections"][0]["rows"][0]["slot"]), (&json!("Pinned"), &json!("1")));
    r.app.with(|c| c.delete_all_clips());
    assert_eq!(r.app.with(|c| c.dialog().map(|d| d.title.clone())).as_deref(), Some("Delete All Entries"));
    let id = 1;
    r.app.handle("dialog", "dialog.confirm", json!({ "id": id })).unwrap();
    assert_eq!(r.titles(), ["one"]);
    r.key("ctrl+1");
    called(&r, "paste into Notes");
}
#[test]
fn the_filter_menu_narrows_the_list_and_says_when_nothing_is_left() {
    let r = rig();
    copies(&r, "words");
    copies(&r, "https://example.com");
    open(&r);
    r.key("ctrl+p");
    let menu = r.view()["menu"].clone();
    assert_eq!((menu["anchor"].as_str().unwrap(), menu["items"].as_array().unwrap().len()), ("clipboardFilter", 7));
    r.send("palette.menuRun", json!({ "i": 5 }));
    assert_eq!(r.titles(), ["https://example.com"]);
    assert_eq!(r.view()["header"][0]["title"], "Links Only");
    r.key("ctrl+p");
    r.send("palette.menuRun", json!({ "i": 2 }));
    assert_eq!(r.shell.2.lock().unwrap()["empty"], "No images in clipboard history");
}
#[test]
fn the_menu_offers_what_the_entry_can_do() {
    let r = rig();
    copies(&r, "words");
    r.fake.files.lock().unwrap().insert("C:\\a\\b.txt".into(), FileFacts { exists: true, size: Some(1340), ..Default::default() });
    r.fake.copies(Copy { files: vec!["C:\\a\\b.txt".into()], ..Default::default() }, false);
    open(&r);
    let titles = |r: &Rig| -> Vec<String> {
        r.key("ctrl+k");
        let items = r.view()["menu"]["items"].as_array().unwrap().iter().map(|m| m["title"].as_str().unwrap().into()).collect();
        r.key("Escape");
        items
    };
    let ends = ["Paste to Notepad", "Copy to Clipboard", "Paste as Plain Text to Notepad", "Paste and Keep Window Open"];
    let file = [&ends[..], &["Pin Entry", "Show in Explorer", "Quick Look", "Open", "Copy Path", "Delete Entry", "Delete All Entries"]].concat();
    assert_eq!(titles(&r), file);
    r.until(|r| info(r, "Size").as_deref() == Some("1.30 KB"));
    assert_eq!(info(&r, "Path").as_deref(), Some("C:\\a\\b.txt"));
    r.key("ArrowDown");
    assert_eq!(titles(&r), [&ends[..], &["Edit Entry", "Pin Entry", "Delete Entry", "Delete All Entries"]].concat());
}
#[test]
fn a_file_that_has_gone_is_reported_and_not_pasted() {
    let r = rig();
    let set = |exists| r.fake.files.lock().unwrap().insert("C:\\a.txt".into(), FileFacts { exists, ..Default::default() });
    set(true);
    r.fake.copies(Copy { files: vec!["C:\\a.txt".into()], ..Default::default() }, false);
    set(false);
    open(&r);
    r.until(|r| detail(r)["stage"]["t"] == "missing");
    r.key("Enter");
    hud(&r, "That file has moved or been deleted.");
    assert!(!r.fake.take_calls().iter().any(|c| c.starts_with("paste")));
}
#[test]
fn a_picture_is_stored_described_and_read() {
    let r = rig();
    r.fake.copies(Copy { image: Some(ImageData::Png(png(400, 300))), has_image: true, ..Default::default() }, false);
    r.until(|r| r.app.with(|c| c.clip.store.items().len()) == 1);
    open(&r);
    r.until(|r| info(r, "Dimensions").as_deref() == Some("400×300"));
    let (id, path) = r.app.with(|c| c.clip.store.items().first().map(|i| (i.id.clone(), i.image_path.clone().unwrap())).unwrap());
    let small = r.app.picture(&format!("clip:{id}"), 64).unwrap();
    assert_eq!(image::load_from_memory(&small).unwrap().width(), 256);
    assert!(r.app.picture("clip:../../secret", 64).is_none());
    r.fake.words.lock().unwrap().insert(path, "Hello".into());
    r.key("ctrl+shift+t");
    hud(&r, "Copied text");
    called(&r, "copy Hello");
}
#[test]
fn pasting_in_sequence_walks_back_and_stops() {
    let r = rig();
    for text in ["one", "two"] {
        copies(&r, text);
    }
    let press = |r: &Rig| r.app.with(|c| c.paste_sequentially());
    let pasted = |r: &Rig| r.fake.calls.lock().unwrap().iter().filter(|c| c.starts_with("write")).cloned().collect::<Vec<_>>();
    // Longer than a press right after a paste is ignored, counted from when the paste is recorded.
    let settle = || std::thread::sleep(std::time::Duration::from_secs_f64(ajar_core::clipboard::sequence::SETTLE_INTERVAL + 0.15));
    for n in 1..=2 {
        press(&r);
        r.until(|r| pasted(r).len() == n);
        settle();
    }
    assert!(pasted(&r)[0].contains("two") && pasted(&r)[1].contains("one"));
    assert_eq!(newest(&r).as_deref(), Some("two"), "nothing is moved to the front");
    for _ in 0..2 {
        r.events();
        press(&r);
        hud(&r, "Nothing left to paste");
        settle();
    }
    assert_eq!(pasted(&r).len(), 2, "it does not start over by itself");
    copies(&r, "three");
    press(&r);
    r.until(|r| pasted(r).last().is_some_and(|w| w.contains("three")));
}
#[test]
fn a_row_is_dragged_out_as_what_it_is() {
    let r = rig();
    copies(&r, "example.com/a");
    copies(&r, "plain words");
    open(&r);
    r.events();
    r.send("palette.drag", json!({ "i": 0 }));
    assert!(r.events().iter().any(|e| e == "drag Text(\"plain words\")"));
    r.send("palette.blur", Value::Null);
    assert_eq!(r.view()["visible"], true, "the pointer is still carrying it");
    r.app.with(|c| c.drag_ended(true));
    assert_eq!(r.view()["visible"], false);
}

// ---- Editing, after ClipboardCoordinatorTests

/// "other pin" pinned, the entry, then "draft another row".
fn edit_rig(original: &str, pinned: bool, query: &str, filter: ClipFilter) -> Rig {
    let r = rig();
    for text in ["other pin", original, "draft another row"] {
        copies(&r, text);
    }
    r.app.with(|c| {
        let find = |c: &ajar_app::Core, t: &str| c.clip.store.items().iter().find(|i| i.text.as_deref() == Some(t)).cloned().unwrap();
        let pin = find(c, "other pin");
        c.toggle_clip_pin(&pin);
        if pinned {
            let item = find(c, original);
            c.toggle_clip_pin(&item);
        }
    });
    open(&r);
    r.app.with(|c| c.palette.set_filter(filter.raw()));
    r.send("palette.query", json!({ "text": query }));
    let i = r.titles().iter().position(|t| t == original).unwrap();
    r.send("palette.activate", json!({ "i": i }));
    r
}
/// Edits the highlighted entry; none closes the question without saving.
fn edit(r: &Rig, text: Option<&str>) {
    r.key("ctrl+e");
    let id = 1;
    match text {
        Some(text) => {
            r.app.handle("dialog", "dialog.set", json!({ "id": id, "text": text })).unwrap();
            r.app.handle("dialog", "dialog.confirm", json!({ "id": id })).unwrap();
        }
        None => drop(r.app.handle("dialog", "dialog.cancel", json!({ "id": id })).unwrap()),
    }
}
fn texts(r: &Rig) -> Vec<String> {
    r.app.with(|c| c.clip.store.items().iter().filter_map(|i| i.text.clone()).collect())
}

#[test]
fn an_edited_row_stays_highlighted_and_in_view() {
    use ClipFilter::*;
    let cases = [
        ("draft selected", "final selected", "draft", Text, "", Text),
        ("draft selected", "draft revised", "draft", Text, "draft", Text),
        ("https://old.example", "https://new.example", "old", Link, "", Link),
        ("draft selected", "https://new.example", "", Text, "", All),
        ("https://old.example", "plain final", "old", Link, "", All),
        ("https://old.example", "old final", "old", Link, "old", All),
    ];
    for (original, replacement, query, filter, wanted_query, wanted_filter) in cases {
        for pinned in [false, true] {
            let r = edit_rig(original, pinned, query, filter);
            edit(&r, Some(replacement));
            let case = format!("{original} -> {replacement}, pinned {pinned}");
            assert_eq!(r.view()["query"], wanted_query, "{case}");
            assert_eq!(r.app.with(|c| c.clip_filter()), wanted_filter, "{case}");
            assert_eq!(r.selected(), replacement, "{case}");
            called(&r, &format!("write {replacement}"));
            assert!(!texts(&r).contains(&original.to_owned()), "{case}");
        }
    }
}
#[test]
fn an_edit_that_says_nothing_changes_nothing() {
    for text in [None, Some("")] {
        let r = edit_rig("draft selected", false, "", ClipFilter::All);
        let before = texts(&r);
        r.fake.take_calls();
        edit(&r, text);
        assert_eq!(texts(&r), before);
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert!(r.fake.take_calls().is_empty());
    }
}
#[test]
fn an_edit_past_the_limit_is_refused_with_the_reason() {
    let r = edit_rig("draft selected", false, "", ClipFilter::All);
    edit(&r, Some(&"x".repeat(32_001)));
    hud(&r, "Too long to save. Keep it under 32,000 characters.");
    assert!(texts(&r).contains(&"draft selected".to_owned()));
}
#[test]
fn an_edit_of_an_entry_deleted_meanwhile_becomes_a_copy_of_its_own() {
    let r = edit_rig("draft selected", false, "", ClipFilter::All);
    r.key("ctrl+e");
    let id = r.app.with(|c| {
        let item = c.clip.store.items().iter().find(|i| i.text.as_deref() == Some("draft selected")).cloned().unwrap();
        c.clip.store.remove(&item);
        1
    });
    r.app.handle("dialog", "dialog.set", json!({ "id": id, "text": "kept words" })).unwrap();
    r.app.handle("dialog", "dialog.confirm", json!({ "id": id })).unwrap();
    called(&r, "copy kept words");
}
#[test]
fn an_edit_finished_on_another_screen_leaves_that_screen_alone() {
    let r = edit_rig("draft selected", false, "draft", ClipFilter::Text);
    r.key("ctrl+e");
    let id = 1;
    r.app.handle("dialog", "dialog.set", json!({ "id": id, "text": "final" })).unwrap();
    r.app.with(|c| c.palette.push(PaletteMode::CalculatorHistory));
    r.app.handle("dialog", "dialog.confirm", json!({ "id": id })).unwrap();
    assert_eq!(r.app.with(|c| c.palette.mode()), PaletteMode::CalculatorHistory);
    assert!(texts(&r).contains(&"final".to_owned()));
}
#[test]
fn ctrl_f_shows_a_copied_file_in_its_folder() {
    let r = rig();
    r.fake.files.lock().unwrap().insert("C:\\a.txt".into(), FileFacts { exists: true, ..Default::default() });
    r.fake.copies(Copy { files: vec!["C:\\a.txt".into()], ..Default::default() }, false);
    open(&r);
    r.key("ctrl+f");
    called(&r, "reveal C:\\a.txt");
}
#[test]
fn a_second_press_on_its_way_pastes_nothing_twice() {
    let r = rig();
    copies(&r, "one");
    copies(&r, "two");
    r.app.with(|c| {
        c.paste_sequentially();
        c.paste_sequentially();
    });
    std::thread::sleep(std::time::Duration::from_millis(500));
    let calls = r.fake.take_calls();
    assert_eq!(calls.iter().filter(|c| c.starts_with("write")).count(), 1, "{calls:?}");
}
#[test]
fn quick_look_closes_with_the_entry_it_shows_and_never_gets_stuck() {
    let r = rig();
    let folder = tempfile::tempdir().unwrap();
    let file = |name: &str| {
        let path = folder.path().join(name);
        std::fs::write(&path, name).unwrap();
        r.fake.copies(Copy { files: vec![path.to_str().unwrap().into()], ..Default::default() }, false);
        r.until(|r| r.app.with(|c| c.clip.store.items().first().is_some_and(|i| i.file_path() == path.to_str())));
        path
    };
    let gone = file("b.txt");
    file("a.txt");
    open(&r);
    let shows = |r: &Rig, words: &str| r.until(|r| r.shell.0.lock().unwrap().iter().rev().find(|e| e.starts_with("quicklook ")).is_some_and(|e| e.contains(words)));
    r.key("ctrl+y");
    shows(&r, "a.txt");
    std::fs::remove_file(gone).unwrap();
    r.key("ArrowDown");
    r.key("ctrl+y");
    hud(&r, "That file has moved or been deleted.");
    shows(&r, "null");
    r.key("ArrowUp");
    r.key("ctrl+y");
    shows(&r, "a.txt");
    r.app.with(|c| {
        let item = c.clip.store.items()[0].clone();
        c.delete_clip(&item);
    });
    shows(&r, "null");
}
