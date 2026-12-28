//! Chats as the app runs them: asked, streamed, stopped, named and moved between Quick AI and the window.

mod common;
use ajar_app::ai::chats::Surface;
use ajar_core::settings::Key;
use ajar_platform::fake::Answer;
use common::Rig;
use serde_json::{json, Value};

const URL: &str = "https://openrouter.ai/api/v1/chat/completions";
const ID: &str = "7D1C0B7E-0000-4000-8000-000000000001";

fn reply(text: &str) -> Answer {
    let pieces: Vec<String> = text.split_inclusive(' ').map(|t| format!("data: {}\n\n", json!({"choices": [{"delta": {"content": t}}]}))).collect();
    let mut all: Vec<&str> = pieces.iter().map(String::as_str).collect();
    all.push("data: [DONE]\n\n");
    Answer::new(200, &all)
}
/// A provider that gives these answers, the last one again and again.
fn rig(answers: Vec<Answer>) -> Rig {
    let r = Rig::expanded();
    r.fake.answers.lock().unwrap().insert(URL.into(), answers);
    r.fake.answers.lock().unwrap().insert(format!("{URL} Name this conversation"), vec![reply("Is it so")]);
    let id = ID.to_lowercase();
    r.fake.secrets.lock().unwrap().insert(format!("ai-key/{id}"), "sk-1".into());
    r.app.with(|c| {
        c.set_setting(Key::AiConnections, json!([{ "id": id, "name": "Work", "provider": "openRouter", "baseURL": "https://openrouter.ai/api/v1", "models": ["one", "two"], "visionModels": ["one"] }]));
        c.set_setting(Key::AiEnabled, true.into());
    });
    r
}
fn texts(r: &Rig, surface: Surface) -> Vec<String> {
    r.app.with(|c| c.ai.chat(surface).session.messages.iter().map(|m| m.text.clone()).collect())
}
fn streams(r: &Rig, surface: Surface) -> bool {
    r.app.with(|c| c.ai.chat(surface).is_streaming)
}
fn chats(r: &Rig) -> Vec<String> {
    r.app.with(|c| c.ai.history.conversations.iter().map(|c| c.display_title().to_string()).collect())
}
fn ask(r: &Rig, text: &str) {
    r.send("palette.query", json!({ "text": text }));
    r.key("Enter");
}
/// The page the palette shows.
fn page(r: &Rig) -> Value {
    r.view();
    r.shell.2.lock().unwrap().clone()
}
fn body(r: &Rig, i: usize) -> Value {
    let all: Vec<_> = r.fake.asked.lock().unwrap().iter().map(|a| String::from_utf8_lossy(&a.body).into_owned()).collect();
    let asked = all.iter().filter(|b| b.contains("\"messages\"") && !b.contains("Name this conversation")).nth(i);
    serde_json::from_str(asked.unwrap()).unwrap()
}
/// What the page `window` was told last by `event`.
fn told(r: &Rig, event: &str) -> Value {
    let start = format!("{event} {{");
    let all = r.events();
    all.iter().rev().find(|e| e.starts_with(&start)).map(|e| serde_json::from_str(&e[event.len() + 1..]).unwrap()).unwrap_or_default()
}
/// The same, watching: events are taken as they are read.
fn window(r: &Rig, command: &str, args: Value) -> Value {
    r.app.handle("chat", "chat.ready", Value::Null).unwrap();
    r.app.handle("chat", command, args).unwrap();
    r.events();
    r.app.handle("chat", "chat.ready", Value::Null).unwrap();
    told(r, "window")
}
fn pick(r: &Rig, anchor: &str, title: &str) {
    let view = window(r, "chat.menu", json!({ "anchor": anchor }));
    let items = view["menu"]["items"].as_array().unwrap().clone();
    let i = items.iter().position(|i| i["title"] == title).unwrap_or_else(|| panic!("no {title} in {items:?}"));
    r.app.handle("chat", "chat.menuRun", json!({ "i": i, "title": title })).unwrap();
}

#[test]
fn a_question_is_answered_named_and_kept() {
    let r = rig(vec![reply("Hello to you.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    assert_eq!((r.view()["mode"].as_str(), r.view()["primary"]["title"].as_str()), (Some("ai"), Some("Send")));
    assert_eq!(r.view()["header"][0]["title"], "one");
    ask(&r, "Hi there");
    assert_eq!(r.view()["query"], "");
    r.until(|r| !streams(r, Surface::Quick) && chats(r) == ["Is it so"]);
    assert_eq!(texts(&r, Surface::Quick), ["Hi there", "Hello to you."]);
    let asked = body(&r, 0);
    assert_eq!(asked["model"], "one");
    assert_eq!(asked["messages"].as_array().unwrap().last().unwrap()["content"], "Hi there");
}
#[test]
fn only_what_moved_is_told() {
    let r = rig(vec![reply("Hello to you.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    r.events();
    ask(&r, "Hi");
    r.until(|r| !streams(r, Surface::Quick));
    let all: Vec<Value> = r.events().iter().filter_map(|e| serde_json::from_str(e.strip_prefix("chat ")?).ok()).collect();
    assert_eq!((all[0]["ids"].as_array().unwrap().len(), all[0]["changed"].as_array().unwrap().len(), &all[0]["streaming"]), (2, 2, &json!(true)));
    let end = all.last().unwrap();
    assert_eq!((end["changed"].as_array().unwrap().len(), &end["streaming"], &end["status"]), (1, &json!(false), &Value::Null));
    assert_eq!(end["changed"][0]["segments"], json!([{ "t": "text", "text": "Hello to you.", "arriving": false }]));
}
#[test]
fn the_answer_can_be_stopped_and_asked_for_again() {
    let r = rig(vec![Answer { hangs: true, ..reply("Half") }]);
    // Without its end, or it would be whole.
    r.fake.answers.lock().unwrap().get_mut(URL).unwrap()[0].pieces.pop();
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    ask(&r, "Hi");
    r.until(|r| texts(r, Surface::Quick) == ["Hi", "Half"]);
    assert_eq!(r.view()["primary"]["title"], "Stop");
    r.key("Enter");
    assert!(!streams(&r, Surface::Quick));
    assert_eq!(texts(&r, Surface::Quick), ["Hi", "Half\n\nCancelled"]);
    r.fake.answers.lock().unwrap().insert(URL.into(), vec![reply("Whole.")]);
    r.key("ctrl+r");
    r.until(|r| !streams(r, Surface::Quick) && texts(r, Surface::Quick) == ["Hi", "Whole."]);
}
#[test]
fn a_chat_without_a_model_says_why_and_keeps_the_line() {
    let r = Rig::expanded();
    r.app.with(|c| c.set_setting(Key::AiEnabled, true.into()));
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    ask(&r, "Hi");
    assert_eq!(r.view()["query"], "Hi");
    assert!(page(&r)["data"]["empty"]["message"].is_string(), "{}", page(&r));
}
#[test]
fn tab_asks_what_was_typed_in_the_launcher() {
    let r = rig(vec![reply("Four.")]);
    r.send("palette.query", json!({ "text": "what is two and two" }));
    r.key("Tab");
    assert_eq!((r.view()["mode"].as_str(), r.view()["query"].as_str()), (Some("ai"), Some("")));
    r.until(|r| texts(r, Surface::Quick) == ["what is two and two", "Four."]);
}
#[test]
fn files_are_staged_taken_back_and_sent() {
    let r = rig(vec![reply("Nice.")]);
    let dir = tempfile::tempdir().unwrap();
    let (notes, long) = (dir.path().join("notes.txt"), dir.path().join("long.txt"));
    std::fs::write(&notes, "Buy milk").unwrap();
    std::fs::write(&long, "x".repeat(40_000)).unwrap();
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    let paste = |files: &[&std::path::Path]| {
        let files = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
        r.fake.board.lock().unwrap().copy = ajar_platform::Copy { files, ..Default::default() };
        r.app.handle("palette", "chat.paste", Value::Null).unwrap();
    };
    let staged = |r: &Rig| r.app.with(|c| c.ai.chat(Surface::Quick).staged.len());
    paste(&[&notes]);
    r.until(|r| staged(r) == 1);
    assert_eq!(page(&r)["data"]["attached"], json!({ "symbol": "doc.plaintext", "more": 0, "names": "notes.txt" }));
    // Backspace in an empty field takes the last file back before it leaves the screen.
    r.key("Backspace");
    assert_eq!((staged(&r), r.view()["mode"].as_str()), (0, Some("ai")));
    paste(&[&notes, &long]);
    r.until(|r| r.events().iter().any(|e| e.starts_with("hud") && e.contains("32 KB")) || staged(r) == 1);
    r.until(|r| staged(r) == 1);
    ask(&r, "What is it?");
    r.until(|r| !streams(r, Surface::Quick));
    assert_eq!(staged(&r), 0);
    assert!(body(&r, 0)["messages"].to_string().contains("Buy milk"));
}
#[test]
fn the_history_opens_and_deletes() {
    let r = rig(vec![reply("Yes.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    ask(&r, "Is it?");
    r.until(|r| chats(r) == ["Is it so"] && !streams(r, Surface::Quick) && !streams(r, Surface::Window));
    r.key("ctrl+y");
    assert_eq!((r.view()["mode"].as_str(), r.titles()), (Some("aiHistory"), vec!["Is it so".to_string()]));
    r.key("Enter");
    assert_eq!((r.view()["mode"].as_str(), texts(&r, Surface::Quick).len()), (Some("ai"), 2));
    r.key("ctrl+y");
    r.key("ctrl+Backspace");
    r.until(|r| chats(r).is_empty());
    assert_eq!(page(&r)["empty"], "No chats yet");
}
#[test]
fn the_window_takes_the_chat_over() {
    let r = rig(vec![reply("Yes.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    ask(&r, "Is it?");
    r.until(|r| chats(r) == ["Is it so"] && !streams(r, Surface::Quick) && !streams(r, Surface::Window));
    r.send("palette.query", json!({ "text": "And then" }));
    r.events();
    r.key("ctrl+j");
    assert!(r.events().iter().any(|e| e.starts_with("window chat")));
    let view = window(&r, "chat.draft", json!({ "text": "x", "epoch": 0 }));
    assert_eq!((view["title"].as_str(), view["draft"].as_str()), (Some("Is it so"), Some("And then")));
    assert_eq!(view["sidebar"]["sections"][0]["rows"][0]["selected"], true);
    assert!(texts(&r, Surface::Quick).is_empty());
    // Typing is taken only while the page and the app speak of the same draft.
    let view = window(&r, "chat.draft", json!({ "text": "Go on", "epoch": view["epoch"] }));
    assert_eq!((view["draft"].as_str(), view["context"]["total"].as_u64()), (Some("Go on"), Some(2)));
    let view = window(&r, "chat.send", Value::Null);
    assert_eq!(view["draft"], "");
    r.until(|r| !streams(r, Surface::Window) && texts(r, Surface::Window).len() == 4);
}
#[test]
fn the_window_keeps_its_chats() {
    let r = rig(vec![reply("Yes.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::AiChat));
    let view = window(&r, "chat.ready", Value::Null);
    assert_eq!((view["sidebar"]["empty"]["title"].as_str(), view["preset"]["title"].as_str()), (Some("No Chats Yet"), Some("Preset")));
    let view = window(&r, "chat.draft", json!({ "text": "Is it?", "epoch": view["epoch"] }));
    assert_eq!(view["draft"], "Is it?");
    window(&r, "chat.send", Value::Null);
    r.until(|r| chats(r) == ["Is it so"] && !streams(r, Surface::Quick) && !streams(r, Surface::Window));
    let id = r.app.with(|c| c.ai.chat(Surface::Window).session.id);
    pick(&r, "actions", "Pin Chat");
    let view = window(&r, "chat.ready", Value::Null);
    assert_eq!(view["sidebar"]["sections"][0]["title"], "Pinned");
    window(&r, "chat.menu", json!({ "anchor": "row", "id": id }));
    r.app.handle("chat", "chat.menuRun", json!({ "i": 1 })).unwrap();
    let view = window(&r, "chat.ready", Value::Null);
    assert_eq!(view["sidebar"]["sections"][0]["rows"][0]["rename"], json!({ "text": "", "prompt": "Is it?" }), "{view}");
    window(&r, "chat.rename", json!({ "id": id, "text": "Mine" }));
    assert_eq!(chats(&r), ["Mine"]);
    let view = window(&r, "chat.new", Value::Null);
    assert_eq!((view["title"].as_str(), view["sidebar"]["sections"][0]["rows"][0]["selected"].as_bool()), (Some("New Chat"), Some(false)));
    window(&r, "chat.adjacent", json!({ "step": 1 }));
    assert_eq!(texts(&r, Surface::Window).len(), 2);
    let view = window(&r, "chat.filter", json!({ "text": "nothing" }));
    assert_eq!(view["sidebar"]["empty"]["title"], "No Results for “nothing”");
    // The command closes a window that has the keyboard.
    for _ in 0..2 {
        r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::AiChat));
    }
    assert!(r.events().contains(&"close chat".to_string()));
}
#[test]
fn the_chosen_model_answers() {
    let r = rig(vec![reply("Yes.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::AiChat));
    pick(&r, "model", "two");
    assert_eq!(window(&r, "chat.ready", Value::Null)["model"]["title"], "two");
    let view = window(&r, "chat.ready", Value::Null);
    window(&r, "chat.draft", json!({ "text": "Hi", "epoch": view["epoch"] }));
    window(&r, "chat.send", Value::Null);
    r.until(|r| !streams(r, Surface::Window));
    assert_eq!(body(&r, 0)["model"], "two");
}
#[test]
fn off_means_gone() {
    let r = rig(vec![reply("Yes.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    ask(&r, "Is it?");
    r.until(|r| !streams(r, Surface::Quick));
    r.app.with(|c| c.set_setting(Key::AiEnabled, false.into()));
    assert_eq!(r.view()["mode"], "launcher");
    r.send("palette.query", json!({ "text": "quick ai" }));
    assert!(!r.titles().contains(&"Quick AI".to_string()));
}
#[test]
fn the_widget_lists_the_chats_and_opens_them() {
    let r = rig(vec![reply("Hello to you.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    ask(&r, "Hi there");
    r.until(|r| !streams(r, Surface::Quick) && chats(r) == ["Is it so"]);
    r.app.with(|c| c.hide_palette(false));
    let zones = ["Europe/London", "Asia/Tokyo", "America/New_York", "Asia/Dhaka"];
    let layout = |hide: bool| json!({ "slots": [{ "kind": "chatSessions", "span": 12 }], "hidden": false, "hideTitles": hide, "zones": zones });
    let card = |hide: bool| {
        r.app.with(|c| c.set_setting(Key::WidgetLayout, layout(hide)));
        told(&r, "widgets")["cards"][0]["content"].clone()
    };
    card(true);
    r.app.toggle_palette();
    r.events();
    let shown = card(false);
    assert_eq!((&shown["act"], &shown["rows"][0]["title"], &shown["rows"][0]["says"]), (&json!("chat"), &json!("Is it so"), &Value::Null));
    let hidden = card(true);
    assert_eq!(hidden["k"], "status", "a hidden title is nowhere in it: {hidden}");
    assert!(!hidden.to_string().contains("Is it so"));
    let id = shown["rows"][0]["id"].clone();
    r.send("palette.widget", json!({ "kind": "chatSessions", "act": "chat", "value": id }));
    assert_eq!(texts(&r, Surface::Window), ["Hi there", "Hello to you."]);
}
#[test]
fn search_choices_and_open_reasoning_follow_their_settings() {
    let r = rig(vec![reply("Yes.")]);
    let set = |on: bool| r.app.with(|c| [Key::AiWebSearch, Key::AiChoices, Key::AiExpandsReasoning].into_iter().for_each(|k| c.set_setting(k, on.into())));
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    for (i, on) in [true, false].into_iter().enumerate() {
        set(on);
        assert_eq!(r.app.with(|c| c.defaults.bool(Key::AiWebSearch)), on);
        ask(&r, "Hi");
        r.until(|r| !streams(r, Surface::Quick));
        let asked = body(&r, i);
        let text = asked.to_string();
        assert_eq!(text.contains("web"), on, "{text}");
        assert_eq!(text.contains("choices"), on, "{text}");
        let said = r.events().into_iter().filter(|e| e.contains("\"expands\":")).next_back().unwrap();
        assert!(said.contains(&format!("\"expands\":{on}")) && said.contains(&format!("\"chooses\":{on}")), "{said}");
    }
}
#[test]
fn every_chat_goes_only_after_a_yes() {
    let r = rig(vec![reply("Yes.")]);
    r.app.with(|c| c.run_command(ajar_core::launcher::CommandId::QuickAI));
    ask(&r, "Is it?");
    r.until(|r| chats(r) == ["Is it so"] && !streams(r, Surface::Quick));
    r.key("ctrl+y");
    r.key("ctrl+alt+shift+x");
    let dialog = told(&r, "dialog");
    assert_eq!(dialog["title"], "Delete all chats?");
    assert_eq!(chats(&r).len(), 1);
    r.app.handle("dialog", "dialog.choose", json!({ "id": dialog["id"], "i": 0 })).unwrap();
    r.until(|r| chats(r).is_empty());
}
