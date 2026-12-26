//! Snippets from the file to the other app's text field, on the made-up computer.
mod common;
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use ajar_core::snippets::{markdown, Snippet};
use ajar_platform::{DiskChange, FrontApp, Heard};
use common::Rig;
use serde_json::{json, Value};
use std::path::PathBuf;

fn folder(r: &Rig) -> PathBuf {
    r._dir.path().join("Snippets")
}
fn put(r: &Rig, file: &str, s: Snippet) {
    std::fs::create_dir_all(folder(r)).unwrap();
    std::fs::write(folder(r).join(file), markdown::serialize(&s)).unwrap();
}
fn keyed(name: &str, text: &str, keyword: &str) -> Snippet {
    Snippet { keyword: Some(keyword.into()), ..Snippet::new(name, text) }
}
/// Four snippets, the feature switched on, and Notepad in front.
fn rig() -> Rig {
    let r = Rig::new();
    put(&r, "sig.md", Snippet { shows_confirmation: true, ..keyed("Signature", "Best,\nSam", "!sig") });
    put(&r, "quote.md", keyed("Quote", "> {selection}{cursor}!", "!q"));
    put(
        &r,
        "hello.md",
        keyed("Hello", "Hello {argument name=\"Who\"}, {argument name=\"Tone\" options=\"dear, old\"} friend", "!hi"),
    );
    put(&r, "clip.md", Snippet { is_pinned: true, ..Snippet::new("Clip", "[{clipboard}] {clipboard offset=1}") });
    r.app.with(|c| c.set_setting(Key::CompactMode, false.into()));
    *r.fake.front.lock().unwrap() = Some(FrontApp { identity: "notepad".into(), name: "Notepad".into(), ..Default::default() });
    r.app.with(|c| c.set_setting(Key::SnippetsEnabled, true.into()));
    ready(&r, 4);
    r.events();
    r.fake.take_calls();
    r
}
fn ready(r: &Rig, n: usize) {
    r.until(|r| r.app.with(|c| c.snippets.library.snippets.len() == n && c.snippets.is_loaded));
}
fn called(r: &Rig, call: &str) {
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c == call));
    r.fake.take_calls();
}
fn quiet(r: &Rig) {
    std::thread::sleep(std::time::Duration::from_millis(120));
    assert_eq!(r.fake.take_calls(), Vec::<String>::new());
}
fn told(r: &Rig, words: &str) {
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.starts_with("hud ") && e.contains(words)));
}
fn dialog(r: &Rig) -> Value {
    let find = |r: &Rig| r.shell.0.lock().unwrap().iter().rev().find_map(|e| e.strip_prefix("dialog ").map(str::to_owned));
    r.until(|r| find(r).is_some_and(|d| d != "null"));
    serde_json::from_str(&find(r).unwrap()).unwrap()
}
fn browse(r: &Rig) {
    r.app.with(|c| c.run_command(CommandId::SearchSnippets));
}
fn form(r: &Rig, field: &str, value: impl Into<Value>) {
    r.send("palette.form", json!({ "field": field, "value": value.into() }));
}

#[test]
fn a_typed_keyword_becomes_its_snippet() {
    let r = rig();
    r.fake.types("Dear all, !SIG");
    called(&r, "insert \"Best,\\nSam\" for !sig into Notepad");
    told(&r, "Inserted Signature");
    // The next expansion starts from nothing.
    r.fake.types("g");
    quiet(&r);
}
#[test]
fn keys_in_password_fields_and_after_a_click_expand_nothing() {
    let r = rig();
    *r.fake.secret_field.lock().unwrap() = true;
    r.fake.types("!sig");
    quiet(&r);
    *r.fake.secret_field.lock().unwrap() = false;
    r.fake.types("!s");
    r.fake.hears(Heard::Click);
    r.fake.types("ig");
    r.fake.types("!s");
    r.fake.hears(Heard::Window);
    r.fake.types("ig");
    quiet(&r);
}
#[test]
fn switched_off_nothing_listens_and_nothing_is_listed() {
    let r = rig();
    assert!(r.fake.hears_keys());
    let shown = |r: &Rig| r.app.with(|c| c.index.get("command:search-snippets").is_some());
    let rows = |r: &Rig| r.app.with(|c| c.index.entries().iter().filter(|e| e.id.starts_with("snippet:")).count());
    assert_eq!((shown(&r), rows(&r)), (true, 4));
    r.app.with(|c| c.set_setting(Key::SnippetsShowInLauncher, false.into()));
    assert_eq!((shown(&r), rows(&r)), (false, 0));
    assert!(r.app.with(|c| c.offers(CommandId::SearchSnippets)), "a shortcut still opens it");
    browse(&r);
    assert_eq!(r.titles().len(), 4);
    r.app.with(|c| c.set_setting(Key::SnippetsEnabled, false.into()));
    assert!(!r.fake.hears_keys() && r.fake.watched().iter().all(|w| !w.ends_with("Snippets")));
    assert_eq!(r.view()["mode"], "launcher");
    assert!(folder(&r).join("sig.md").exists());
}
#[test]
fn switching_it_on_asks_first() {
    let r = Rig::new();
    r.send("snippets.enable", json!({}));
    let d = dialog(&r);
    assert_eq!((d["title"].as_str(), d["actions"][0]["title"].as_str()), (Some("Enable snippets?"), Some("Continue")));
    assert!(!r.fake.hears_keys());
    r.send("dialog.choose", json!({ "id": d["id"], "i": 0 }));
    r.until(|r| r.fake.hears_keys());
}
#[test]
fn the_browser_lists_shows_and_runs_them() {
    let r = rig();
    browse(&r);
    assert_eq!(r.titles(), ["Clip", "Hello", "Quote", "Signature"]);
    assert_eq!(r.view()["primary"]["title"], "Paste Snippet");
    let detail = r.shell.3.lock().unwrap().clone();
    assert_eq!(detail["stage"]["text"], "[{clipboard}] {clipboard offset=1}");
    let labels: Vec<&str> = detail["info"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Name", "File", "Characters"]);
    r.send("palette.query", json!({ "text": "!q" }));
    assert_eq!(r.titles(), ["Quote"]);
    *r.fake.selection.lock().unwrap() = ("words".into(), true);
    r.key("Enter");
    called(&r, "insert \"> words!\" back 1 into Notepad");
    r.app.with(|c| c.set_setting(Key::SnippetDefaultAction, "copy".into()));
    browse(&r);
    r.send("palette.query", json!({ "text": "!q" }));
    assert_eq!(r.view()["primary"]["title"], "Copy Snippet");
    r.key("Enter");
    // Only an insertion presses Ctrl C for the selection.
    called(&r, "copy > !");
}
#[test]
fn the_launcher_finds_a_snippet_by_name_and_keyword() {
    let r = rig();
    r.app.toggle_palette();
    for query in ["signature", "!sig"] {
        r.send("palette.query", json!({ "text": query }));
        assert_eq!(r.titles()[0], "Signature");
    }
    assert_eq!(r.view()["primary"]["title"], "Paste Snippet");
    r.key("Enter");
    called(&r, "insert \"Best,\\nSam\" into Notepad");
}
#[test]
fn arguments_are_asked_for_and_typing_them_cancels_nothing() {
    let r = rig();
    r.fake.types("!hi");
    let d = dialog(&r);
    assert_eq!((d["title"].as_str(), d["wide"].as_bool()), (Some("Hello"), Some(true)));
    let fields = d["accessory"]["fields"].as_array().unwrap();
    assert_eq!((fields[0]["name"].as_str(), fields[1]["value"].as_str()), (Some("Who"), Some("dear")));
    r.send("dialog.set", json!({ "id": d["id"], "field": 0, "value": "Kim" }));
    r.send("dialog.set", json!({ "id": d["id"], "field": 1, "value": "old" }));
    r.fake.types("Kim");
    r.send("dialog.confirm", json!({ "id": d["id"] }));
    called(&r, "insert \"Hello Kim, old friend\" for !hi into Notepad");
    r.events();
    r.fake.types("!hi");
    r.send("dialog.cancel", json!({ "id": dialog(&r)["id"] }));
    quiet(&r);
}
#[test]
fn the_clipboard_and_its_history_fill_placeholders() {
    let r = rig();
    for text in ["older", "newest"] {
        r.fake.copies_text(text);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    browse(&r);
    r.key("Enter");
    called(&r, "insert \"[newest] older\" into Notepad");
}
#[test]
fn a_new_snippet_starts_from_the_selection_and_is_written_when_saved() {
    let r = rig();
    *r.fake.selection.lock().unwrap() = ("picked text".into(), false);
    r.app.with(|c| c.run_command(CommandId::CreateSnippet));
    r.until(|r| r.view()["mode"] == "snippetEditor");
    let page = r.shell.2.lock().unwrap().clone();
    assert_eq!(page["data"]["columns"][0][0]["value"], "picked text");
    assert_eq!((r.view()["hidesField"].as_bool(), r.view()["primary"]["enabled"].as_bool()), (Some(true), Some(false)));
    form(&r, "name", "Sig");
    form(&r, "keyword", " !new ");
    assert_eq!(r.shell.2.lock().unwrap().clone(), page, "typing never sends the page again");
    r.send("palette.header", json!({ "id": "placeholders" }));
    assert_eq!(r.view()["menu"]["items"][0]["title"], "{cursor}");
    r.send("palette.menuRun", json!({ "i": 1 }));
    assert_eq!(r.shell.2.lock().unwrap()["data"]["insert"]["text"], "{clipboard}");
    r.key("Enter");
    assert_eq!(r.view()["mode"], "snippetEditor", "Enter alone only breaks the line");
    r.key("ctrl+Enter");
    told(&r, "Snippet created");
    let saved = std::fs::read_to_string(folder(&r).join("sig-2.md")).unwrap();
    assert_eq!(saved, "---\nname: \"Sig\"\nkeyword: \"!new\"\nenabled: true\nshow_confirmation: false\n---\npicked text");
    r.fake.types("!new");
    called(&r, "insert \"picked text\" for !new into Notepad");
}
#[test]
fn editing_keeps_the_place_and_notices_a_changed_file() {
    let r = rig();
    browse(&r);
    r.key("ArrowDown");
    r.key("ArrowDown");
    r.key("ctrl+e");
    form(&r, "name", "Quote it");
    std::fs::write(folder(&r).join("quote.md"), "changed elsewhere").unwrap();
    r.key("ctrl+Enter");
    r.until(|r| r.shell.2.lock().unwrap()["data"]["error"].as_str().is_some_and(|e| e.contains("changed on disk")));
    r.key("Escape");
    assert_eq!((r.view()["mode"].as_str(), r.view()["selection"].as_u64()), (Some("snippets"), Some(2)));
    r.key("ctrl+n");
    assert_eq!(r.view()["mode"], "snippetEditor");
}
#[test]
fn pinning_moves_the_highlight_along_and_deleting_asks() {
    let r = rig();
    browse(&r);
    r.send("palette.query", json!({ "text": "" }));
    (0..3).for_each(|_| r.key("ArrowDown"));
    r.key("ctrl+.");
    r.until(|r| r.titles() == ["Clip", "Signature", "Hello", "Quote"]);
    assert_eq!(r.selected(), "Signature");
    assert!(std::fs::read_to_string(folder(&r).join("sig.md")).unwrap().contains("pinned: true"));
    r.events();
    r.key("ctrl+alt+x");
    let d = dialog(&r);
    assert_eq!(d["message"], "This removes sig.md from your snippets folder.");
    r.send("dialog.choose", json!({ "id": d["id"], "i": 0 }));
    r.until(|r| r.titles() == ["Clip", "Hello", "Quote"]);
    assert!(!folder(&r).join("sig.md").exists());
}
#[test]
fn files_changed_elsewhere_arrive_and_a_lost_folder_comes_back() {
    let r = rig();
    let root = r.fake.watched().into_iter().find(|w| w.ends_with("Snippets")).unwrap();
    put(&r, "late.md", keyed("Late", "Later", "!late"));
    r.fake.disk_changed(vec![DiskChange::Folder { path: root, recursive: false }]);
    ready(&r, 5);
    r.fake.types("!late");
    called(&r, "insert \"Later\" for !late into Notepad");
    std::fs::remove_dir_all(folder(&r)).unwrap();
    r.fake.disk_changed(vec![DiskChange::RootGone]);
    ready(&r, 0);
    r.until(|r| r.fake.watched().iter().any(|w| w.ends_with("Snippets")));
    assert!(folder(&r).is_dir());
}
#[test]
fn another_folder_replaces_the_library() {
    let r = rig();
    let other = tempfile::tempdir().unwrap();
    std::fs::write(other.path().join("only.md"), "Just text").unwrap();
    r.app.with(|c| c.set_setting(Key::SnippetsFolder, other.path().to_str().unwrap().into()));
    ready(&r, 1);
    assert_eq!(r.app.with(|c| c.snippets.library.snippets[0].snippet.name.clone()), "Only");
    assert_eq!(std::fs::read_dir(folder(&r)).unwrap().count(), 4, "nothing is moved");
}
#[test]
fn a_links_snippets_are_added_once_agreed() {
    let r = rig();
    r.app.with(|c| c.import_snippets(vec![Snippet::new("One", "1"), Snippet::new("Two", "2")]));
    let d = dialog(&r);
    assert_eq!((d["title"].as_str(), d["message"].as_str()), (Some("Add 2 snippets from a link?"), Some("One, Two")));
    r.send("dialog.choose", json!({ "id": d["id"], "i": 0 }));
    told(&r, "Imported 2 snippets.");
    ready(&r, 6);
}
#[test]
fn a_failed_insertion_is_told() {
    let r = rig();
    *r.fake.paste_fails.lock().unwrap() = Some("Notepad runs as administrator.".into());
    browse(&r);
    r.key("Enter");
    told(&r, "runs as administrator");
}
#[test]
fn ctrl_f_shows_the_snippets_file() {
    let r = rig();
    browse(&r);
    r.send("palette.query", json!({ "text": "!q" }));
    r.key("ctrl+f");
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.starts_with("reveal ") && c.ends_with(".md")));
}

#[test]
fn a_second_form_that_is_refused_leaves_the_first_one_in_peace() {
    let r = rig();
    let expand = |r: &Rig| {
        r.app.with(|c| {
            let id = c.snippets.library.snippets.iter().find(|s| s.snippet.name == "Hello").unwrap().id().to_string();
            c.perform(ajar_core::hotkeys::HotKeyAction::Snippet(id));
        });
    };
    expand(&r);
    dialog(&r);
    expand(&r);
    std::thread::sleep(std::time::Duration::from_millis(200));
    r.fake.take_calls();
    r.fake.types("!sig");
    quiet(&r);
}
