//! Quick Actions as the app runs them: read, asked, shown or put in place, and set up in the settings.

mod common;
use ajar_core::ai::Selection;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding};
use ajar_core::launcher::CommandId;
use ajar_core::quick_actions::{models::Models, Action, BuiltIn, Custom, Selected};
use ajar_core::settings::Key;
use ajar_platform::fake::Answer;
use ajar_platform::FrontApp;
use common::Rig;
use serde_json::{json, Value};

const URL: &str = "https://openrouter.ai/api/v1/chat/completions";
const ID: &str = "7d1c0b7e-0000-4000-8000-000000000001";

fn reply(text: &str) -> Answer {
    let pieces: Vec<String> = text.split_inclusive(' ').map(|t| format!("data: {}\n\n", json!({"choices": [{"delta": {"content": t}}]}))).collect();
    let mut all: Vec<&str> = pieces.iter().map(String::as_str).collect();
    all.push("data: [DONE]\n\n");
    Answer::new(200, &all)
}
fn rig(selected: &str, answer: Answer) -> Rig {
    let r = Rig::expanded();
    r.fake.answers.lock().unwrap().insert(URL.into(), vec![answer]);
    r.fake.secrets.lock().unwrap().insert(format!("ai-key/{ID}"), "sk-1".into());
    *r.fake.selection.lock().unwrap() = (selected.into(), false);
    *r.fake.front.lock().unwrap() = Some(FrontApp { identity: "notepad".into(), name: "Notepad".into(), ..Default::default() });
    r.app.with(|c| {
        // The shortcut is pressed in the app itself.
        c.hide_palette(false);
        c.set_setting(Key::AiDisabledRoutes, json!(["local"]));
        c.set_setting(Key::AiConnections, json!([{ "id": ID, "name": "Work", "provider": "openRouter", "baseURL": "https://openrouter.ai/api/v1", "models": ["one", "two"] }]));
        c.set_setting(Key::QuickActionsEnabled, true.into());
    });
    r
}
fn run(r: &Rig, action: BuiltIn) {
    r.app.with(|c| c.run_command(action.command()));
}
/// The panel as its window was told last.
fn panel(r: &Rig) -> Value {
    let log = r.shell.0.lock().unwrap();
    log.iter().rev().find_map(|e| e.strip_prefix("quickaction ")).map(|v| serde_json::from_str(v).unwrap()).unwrap_or_default()
}
fn until_state(r: &Rig, state: &str) -> Value {
    r.until(|r| panel(r)["state"] == state);
    panel(r)
}
fn said(r: &Rig, words: &str) {
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.starts_with("hud ") && e.contains(words)));
}
fn calls(r: &Rig) -> Vec<String> {
    r.fake.calls.lock().unwrap().clone()
}
fn intent(r: &Rig, what: &str, args: Value) {
    r.app.handle("quickaction", &format!("quickaction.{what}"), args).unwrap();
}
fn asked(r: &Rig) -> Vec<Value> {
    r.fake.asked.lock().unwrap().iter().filter_map(|a| serde_json::from_slice(&a.body).ok()).collect()
}

#[test]
fn a_correction_is_shown_as_what_it_changes_and_then_put_in_place() {
    let r = rig("teh cat", reply("the cat"));
    r.app.with(|c| c.set_setting(Key::QuickActionPreviews, json!({ "fixGrammar": true })));
    run(&r, BuiltIn::FixGrammar);
    let shown = until_state(&r, "finished");
    assert_eq!((shown["title"].as_str(), shown["text"].as_str()), (Some("Fix Grammar"), Some("the cat")));
    assert_eq!(shown["diff"][0], json!({ "k": "deleted", "text": "teh" }));
    assert_eq!(shown["diff"][1], json!({ "k": "inserted", "text": "the" }));
    let body = &asked(&r)[0];
    assert!(body["messages"][0]["content"].as_str().unwrap().contains("grammar"));
    assert!(body["messages"][1]["content"].to_string().contains("teh cat"));
    intent(&r, "copy", Value::Null);
    r.until(|r| r.fake.clipboard_now() == "the cat");
    assert_eq!(panel(&r)["state"], "finished", "copying leaves it open");
    intent(&r, "replace", Value::Null);
    said(&r, "Fix Grammar applied");
    assert!(panel(&r).is_null());
    assert!(calls(&r).iter().any(|c| c.starts_with("insert \"the cat\"")));
}
#[test]
fn without_a_preview_only_the_progress_is_seen_and_the_text_changes() {
    let r = rig("teh cat", reply("the cat"));
    run(&r, BuiltIn::FixGrammar);
    said(&r, "\"cancels\":true");
    said(&r, "Fix Grammar applied");
    assert!(panel(&r).is_null());
}
#[test]
fn an_answer_that_lands_nowhere_is_on_the_clipboard() {
    let r = rig("teh cat", reply("the cat"));
    *r.fake.paste_fails.lock().unwrap() = Some("no".into());
    r.app.with(|c| c.set_setting(Key::QuickActionPreviews, json!({ "fixGrammar": false })));
    run(&r, BuiltIn::FixGrammar);
    said(&r, "copied instead");
    assert_eq!(r.fake.clipboard_now(), "the cat");
}
#[test]
fn what_cannot_be_read_is_said_in_a_sentence_and_asks_no_model() {
    let share = "doesn't share its text";
    for (text, refused, words) in [("x", Selected::Elevated, "administrator"), ("x", Selected::Secret, share), ("", Selected::Empty, "Select some text")] {
        let r = rig(text, reply("x"));
        *r.fake.refuses.lock().unwrap() = Some(refused);
        run(&r, BuiltIn::Rewrite);
        said(&r, "\"tone\":\"danger\"");
        said(&r, words);
        assert!(asked(&r).is_empty() && panel(&r).is_null());
    }
}
#[test]
fn an_app_that_tells_nothing_is_asked_to_copy() {
    let r = rig("teh cat", reply("the cat"));
    *r.fake.selection.lock().unwrap() = ("teh cat".into(), true);
    run(&r, BuiltIn::Rewrite);
    until_state(&r, "finished");
    assert!(calls(&r).iter().any(|c| c.contains("copy the selection")));
}
#[test]
fn a_failure_is_told_in_the_panel_and_an_empty_answer_is_one() {
    let r = rig("text", reply(" "));
    run(&r, BuiltIn::Summarize);
    assert_eq!(until_state(&r, "failed")["message"], "The model returned nothing.");
    intent(&r, "replace", Value::Null);
    assert!(!calls(&r).iter().any(|c| c.starts_with("insert")));
    intent(&r, "close", Value::Null);
    assert!(panel(&r).is_null());
}
#[test]
fn a_translation_goes_to_the_language_chosen_and_to_another_from_the_panel() {
    let r = rig("the cat", reply("die Katze"));
    r.app.with(|c| c.set_setting(Key::QuickActionLanguage, "de".into()));
    run(&r, BuiltIn::Translate);
    assert_eq!(until_state(&r, "finished")["language"], "de");
    assert!(asked(&r)[0]["messages"][0]["content"].as_str().unwrap().contains("German"));
    intent(&r, "language", json!({ "value": "fr" }));
    r.until(|r| asked(r).len() == 2 && panel(r)["state"] == "finished");
    assert_eq!(panel(&r)["language"], "fr");
    assert!(asked(&r)[1]["messages"][0]["content"].as_str().unwrap().contains("French"));
}
#[test]
fn off_means_off() {
    let r = rig("text", reply("x"));
    r.app.with(|c| {
        c.save_own_action(Custom::new("Shorter", "Make it shorter.", 1.0), true, None).unwrap();
        c.set_setting(Key::QuickActionsEnabled, false.into());
    });
    run(&r, BuiltIn::Rewrite);
    r.send("palette.query", json!({ "text": "Shorter" }));
    assert!(!r.titles().iter().any(|t| t == "Shorter"));
    assert!(asked(&r).is_empty());
    r.app.with(|c| {
        c.set_setting(Key::QuickActionsEnabled, true.into());
        c.show_palette(Default::default(), true, None);
    });
    r.send("palette.query", json!({ "text": "Shorter" }));
    assert_eq!(r.titles()[0], "Shorter");
    r.key("Enter");
    assert_eq!(until_state(&r, "finished")["title"], "Shorter");
}
#[test]
fn one_that_is_deleted_takes_its_shortcut_and_model_along() {
    let r = rig("text", reply("x"));
    let own = Custom::new("Shorter", "Make it shorter.", 1.0);
    let (id, action) = (own.id, HotKeyAction::QuickAction(own.id));
    let key: HotKeyBinding = serde_json::from_value(serde_json::to_value(r.app.with(|c| c.shortcuts.keys.all().next().unwrap().1)).unwrap()).unwrap();
    r.app.with(|c| {
        c.save_own_action(own.clone(), true, None).unwrap();
        c.set_hotkey(action.clone(), Some(key));
        let mut models = Models::load(&c.defaults);
        models.set_own(&Action::Custom(own.clone()), Some(Selection::api(ID.parse().unwrap(), "two", None)));
        models.save(&mut c.defaults);
        c.delete_own_action(id);
        assert!(c.shortcuts.keys.get(&action).is_none());
        assert!(Models::load(&c.defaults).own(&Action::Custom(own)).is_none());
    });
}
#[test]
fn a_note_of_ours_is_asked_for_its_selection_and_given_the_answer() {
    let r = rig("not this", reply("the cat"));
    r.app.with(|c| {
        c.set_setting(Key::NotesEnabled, true.into());
        c.run_command(CommandId::ShowNotes)
    });
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.starts_with("window notes ")));
    run(&r, BuiltIn::Rewrite);
    let turn = |r: &Rig, event: &str| {
        let start = format!("{event} {{");
        let log = r.shell.0.lock().unwrap();
        log.iter().rev().find(|e| e.starts_with(&start)).map(|e| serde_json::from_str::<Value>(&e[event.len() + 1..]).unwrap()["turn"].clone())
    };
    let at = turn(&r, "selection").unwrap();
    r.app.handle("notes", "notes.answer", json!({ "turn": at, "text": "teh cat" })).unwrap();
    until_state(&r, "finished");
    intent(&r, "replace", Value::Null);
    assert_eq!(turn(&r, "replace"), Some(at.clone()));
    r.app.handle("notes", "notes.answer", json!({ "turn": at, "replaced": true })).unwrap();
    said(&r, "Rewrite applied");
    assert!(!calls(&r).iter().any(|c| c.starts_with("insert")));
}

// ---- The settings

fn tell(r: &Rig, intent: &str, args: Value) {
    r.app.handle("settings", &format!("settings.{intent}"), args).unwrap();
}
fn told(r: &Rig, event: &str) -> Value {
    let start = format!("{event} {{");
    r.shell.0.lock().unwrap().iter().rev().find(|e| e.starts_with(&start)).map(|e| serde_json::from_str(&e[event.len() + 1..]).unwrap()).unwrap_or_default()
}
/// The control of a line whose view fits, wherever on the page or its panel.
fn act(r: &Rig, event: &str, key: &str, kind: &str, value: Value) {
    let page = told(r, event);
    let lines = page["groups"].as_array().unwrap().iter().flat_map(|g| g["lines"].as_array().unwrap().clone());
    let line = lines.into_iter().find(|l| l["title"] == key || l["name"] == key || l["id"].as_str().unwrap().ends_with(&format!("/{key}"))).unwrap_or_else(|| panic!("no {key} in {page}"));
    let control = line["controls"].as_array().unwrap().iter().find(|c| c["k"] == kind).unwrap_or_else(|| panic!("no {kind} in {line}")).clone();
    tell(r, "act", json!({ "id": control["id"], "value": value }));
}
#[test]
fn it_is_switched_on_only_by_who_agrees() {
    let r = rig("text", reply("x"));
    r.app.with(|c| c.set_setting(Key::QuickActionsEnabled, false.into()));
    tell(&r, "ready", Value::Null);
    tell(&r, "select", json!({ "tab": "quick-actions" }));
    act(&r, "page", "Enable Quick Actions", "toggle", true.into());
    let dialog = told(&r, "dialog");
    assert_eq!(dialog["title"], "Enable Quick Actions?");
    assert!(!r.app.with(|c| c.defaults.bool(Key::QuickActionsEnabled)));
    r.app.handle("dialog", "dialog.choose", json!({ "id": dialog["id"], "i": 0 })).unwrap();
    assert!(r.app.with(|c| c.defaults.bool(Key::QuickActionsEnabled)));
}
#[test]
fn an_action_of_ones_own_is_made_changed_and_deleted_on_the_page() {
    let r = rig("text", reply("x"));
    tell(&r, "ready", Value::Null);
    tell(&r, "select", json!({ "tab": "quick-actions" }));
    act(&r, "page", "Add Quick Action", "button", Value::Null);
    assert_eq!((told(&r, "editor")["title"].as_str(), told(&r, "editor")["off"].as_bool()), (Some("New Quick Action"), Some(true)));
    act(&r, "editor", "Name", "field", "Shorter".into());
    act(&r, "editor", "instructions", "area", "Make it shorter.".into());
    tell(&r, "edit", json!({ "what": "save" }));
    let own = r.app.with(|c| c.quick.own.all.clone());
    assert_eq!((own[0].name.as_str(), own[0].previews_result), ("Shorter", true));
    act(&r, "page", "Shorter", "pick", false.into());
    assert!(!r.app.with(|c| c.quick.own.all.clone())[0].previews_result);
}
#[test]
fn what_we_wrote_can_be_changed_and_put_back() {
    let r = rig("text", reply("x"));
    tell(&r, "ready", Value::Null);
    tell(&r, "select", json!({ "tab": "quick-actions" }));
    let edit = |r: &Rig| act(r, "page", "Rewrite", "glyph", Value::Null);
    edit(&r);
    assert_eq!(told(&r, "editor")["resets"]["off"], true);
    act(&r, "editor", "instructions", "area", "Write like a pirate.".into());
    tell(&r, "edit", json!({ "what": "save" }));
    run(&r, BuiltIn::Rewrite);
    until_state(&r, "finished");
    assert!(asked(&r)[0]["messages"][0]["content"].as_str().unwrap().contains("pirate"));
    edit(&r);
    tell(&r, "edit", json!({ "what": "reset" }));
    tell(&r, "edit", json!({ "what": "save" }));
    edit(&r);
    assert_eq!(told(&r, "editor")["resets"]["off"], true);
}
#[test]
fn the_progress_is_clicked_to_stop() {
    let r = rig("teh cat", reply("the cat"));
    r.app.with(|c| {
        c.run_command(CommandId::FixGrammar);
        c.cancel_quick_action();
    });
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!calls(&r).iter().any(|c| c.starts_with("insert")));
}
