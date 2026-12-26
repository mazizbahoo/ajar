//! Custom commands from the launcher, their browser and their editor, on the made-up computer.

mod common;

use ajar_core::custom_commands::shell::{Outcome, Termination};
use ajar_core::custom_commands::{Argument, CustomCommand};
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use common::*;
use serde_json::{json, Value};
use uuid::Uuid;

fn rig() -> Rig {
    let r = Rig::expanded();
    r.app.with(|c| c.set_setting(Key::CustomCommandsEnabled, true.into()));
    r
}
fn add(r: &Rig, c: CustomCommand) -> Uuid {
    r.app.with(|core| core.add_custom_command(&c)).unwrap().id
}
fn two_arguments() -> CustomCommand {
    let arguments = vec![Argument::new("Site", false), Argument::new("Query", true)];
    CustomCommand { arguments, ..CustomCommand::new("Search Site", "echo $1") }
}
fn ends(r: &Rig, outcome: Outcome) {
    r.fake.outcomes.lock().unwrap().push(outcome);
}
fn exits(status: i32) -> Outcome {
    Outcome::new(Termination::Exited(status))
}
/// The dialog on show, and what is asked of it.
fn dialog(r: &Rig) -> Value {
    let found = std::cell::RefCell::new(Value::Null);
    r.until(|r| {
        let all = r.shell.0.lock().unwrap();
        let last = all.iter().rev().find_map(|e| e.strip_prefix("dialog "));
        *found.borrow_mut() = last.map_or(Value::Null, |d| serde_json::from_str(d).unwrap());
        !found.borrow().is_null()
    });
    r.events();
    found.into_inner()
}
fn choose(r: &Rig, d: &Value, i: usize) {
    r.app.handle("dialog", "dialog.choose", json!({ "id": d["id"], "i": i })).unwrap();
}
fn output(r: &Rig, command: &str) {
    r.app.handle("output", &format!("output.{command}"), Value::Null).unwrap();
}
/// What the output window was last told, once it is told that the run is over.
fn over(r: &Rig) -> Value {
    let found = std::cell::RefCell::new(Value::Null);
    r.until(|r| {
        let all = r.shell.0.lock().unwrap();
        let runs = all.iter().filter_map(|e| e.strip_prefix("run ")).map(|e| serde_json::from_str::<Value>(e).unwrap());
        *found.borrow_mut() = runs.last().unwrap_or_default();
        !found.borrow()["ended"].is_null()
    });
    found.into_inner()
}

#[test]
fn the_switches_decide_what_the_launcher_holds() {
    let r = Rig::expanded();
    let listed = |r: &Rig, name: &str| {
        r.send("palette.query", json!({ "text": name }));
        r.titles().contains(&name.to_owned())
    };
    add(&r, CustomCommand::new("Tidy Desk", "x"));
    assert!(!listed(&r, "Tidy Desk") && !listed(&r, "Search Custom Commands"), "off to begin with");
    r.app.with(|c| c.set_setting(Key::CustomCommandsEnabled, true.into()));
    assert!(listed(&r, "Tidy Desk") && listed(&r, "Search Custom Commands") && listed(&r, "Create Custom Command"));
    r.app.with(|c| c.set_setting(Key::CustomCommandsShowInLauncher, false.into()));
    assert!(!listed(&r, "Tidy Desk") && !listed(&r, "Search Custom Commands"));
    r.app.with(|c| c.run_command(CommandId::SearchCustomCommands));
    assert_eq!(r.view()["mode"], "customCommands", "a shortcut still opens it");
    r.app.with(|c| c.set_setting(Key::CustomCommandsEnabled, false.into()));
    assert_eq!(r.view()["mode"], "launcher");
}
#[test]
fn a_silent_run_says_what_it_printed_only_when_asked_to() {
    let r = rig();
    *r.fake.home.lock().unwrap() = r._dir.path().to_str().unwrap().into();
    add(&r, CustomCommand::new("Quiet", "one"));
    add(&r, CustomCommand { shows_confirmation: true, folder: Some("~".into()), ..CustomCommand::new("Loud", "two") });
    for name in ["Quiet", "Loud"] {
        r.app.with(|c| c.show_palette(Default::default(), false, Some(name)));
        assert_eq!(r.selected(), name);
        ends(&r, Outcome { output: Some("first\nall done".into()), ..exits(0) });
        r.events();
        r.key("Enter");
        r.until(|r| r.fake.outcomes.lock().unwrap().is_empty());
        let home = ajar_platform::Platform::home_folder(&*r.fake);
        let text = if name == "Quiet" { "one" } else { "two" };
        assert_eq!(r.fake.take_calls(), [format!("run {text} [] in {home}")]);
        if name == "Loud" {
            r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.contains("all done")));
        }
        let told = r.events();
        assert!(told.contains(&"hide false".into()));
        assert_eq!(told.iter().any(|e| e.starts_with("hud")), name == "Loud", "{told:?}");
    }
}
#[test]
fn a_failure_is_always_told_and_an_unknown_name_leads_to_settings() {
    let r = rig();
    let id = add(&r, CustomCommand::new("Broken", "nope"));
    ends(&r, Outcome { errors: Some("bad things".into()), ..exits(3) });
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    let d = dialog(&r);
    assert_eq!((&d["title"], d["actions"].as_array().unwrap().len()), (&json!("“Broken” Failed"), 1));
    assert_eq!(d["message"], "The command exited with status 3.\n\nbad things");
    choose(&r, &d, 0);
    ends(&r, exits(127));
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    let d = dialog(&r);
    assert!(d["message"].as_str().unwrap().ends_with("turn on Load Shell Environment for this command."));
    assert_eq!((&d["defaultIndex"], &d["cancelIndex"]), (&json!(1), &json!(0)));
    choose(&r, &d, 1);
    r.until(|r| r.events().iter().any(|e| e.starts_with("window settings")));
    r.app.handle("settings", "settings.ready", Value::Null).unwrap();
    assert!(r.events().iter().any(|e| e.starts_with("page ") && e.contains("\"tab\":\"commands\"")));
}
#[test]
fn a_command_that_wants_a_yes_waits_for_it() {
    let r = rig();
    let id = add(&r, CustomCommand { requires_confirmation: true, ..CustomCommand::new("Sleep", "zzz") });
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    let d = dialog(&r);
    assert_eq!((&d["title"], &d["tone"], &d["actions"][0]["title"]), (&json!("Sleep"), &json!("neutral"), &json!("Run")));
    assert_eq!(d["message"], "Are you sure you want to run this command?\n\nzzz");
    choose(&r, &d, 1);
    assert!(r.fake.take_calls().is_empty());
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    choose(&r, &dialog(&r), 0);
    assert!(r.calls(1)[0].starts_with("run zzz"));
}
#[test]
fn a_required_value_is_asked_for_and_then_travels_beside_the_text() {
    let r = rig();
    add(&r, two_arguments());
    r.send("palette.query", json!({ "text": "search site" }));
    let fields = r.view()["strip"]["fields"].clone();
    assert_eq!((&fields[0]["id"], &fields[0]["title"], &fields[1]["optional"]), (&json!("$1"), &json!("Site"), &json!(true)));
    r.key("Enter");
    assert_eq!(r.view()["strip"]["focus"], "$1");
    assert!(r.fake.take_calls().is_empty());
    r.send("palette.argument", json!({ "field": "$1", "value": "; rm -rf ~" }));
    r.key("Enter");
    assert!(r.calls(1)[0].starts_with("run echo $1 [\"; rm -rf ~\", \"\"]"));
}
#[test]
fn a_shortcut_opens_root_search_on_the_row_alone() {
    let r = rig();
    let id = add(&r, CustomCommand { in_root_search: false, ..two_arguments() });
    r.app.toggle_palette();
    let typed = [("$2".to_owned(), "kept".to_owned())].into();
    r.app.with(|c| c.run_custom_command(id, typed));
    let v = r.view();
    assert_eq!((&v["mode"], &v["query"], &v["strip"]["focus"]), (&json!("launcher"), &json!("Search Site"), &json!("$1")));
    assert_eq!(v["strip"]["fields"][1]["value"], "kept");
    let own: Vec<_> = r.titles().into_iter().filter(|t| t.contains("Search Site")).collect();
    assert_eq!((r.selected().as_str(), own.len()), ("Search Site", 1));
    r.send("palette.query", json!({ "text": "Search Sit" }));
    assert!(!r.titles().contains(&"Search Site".into()), "hidden again with the next key");
}
#[test]
fn a_disabled_command_runs_from_nowhere() {
    let r = rig();
    let id = add(&r, CustomCommand::new("Off", "x"));
    r.app.with(|c| c.enable_custom_command(id, false));
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    r.app.with(|c| c.enable_custom_command(id, true));
    r.app.with(|c| c.set_setting(Key::CustomCommandsEnabled, false.into()));
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert!(r.fake.take_calls().is_empty());
}
#[test]
fn a_shown_run_opens_its_window_first_and_reports_there() {
    let r = rig();
    let id = add(&r, CustomCommand { shows_output: true, ..CustomCommand::new("Build", "make") });
    *r.fake.prints.lock().unwrap() = vec!["one\n".into(), "\x1b[31mtwo\x1b[0m\rtoo".into()];
    ends(&r, exits(127));
    r.events();
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    let end = over(&r);
    assert_eq!(end["ended"]["summary"], "The command exited with status 127.");
    assert!(end["ended"]["hint"].as_str().unwrap().starts_with("If this is a shell alias"));
    let told = r.events();
    let at = |what: &str| told.iter().position(|e| e.starts_with(what)).unwrap_or_else(|| panic!("{what}: {told:?}"));
    assert!(at("window output") < at("printed"));
    assert!(!told.iter().any(|e| e.starts_with("dialog")), "the window says it already");
    output(&r, "copy");
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("one\ntoo")));
    r.fake.take_calls();
    output(&r, "again");
    assert!(r.calls(1)[0].starts_with("run make"));
    output(&r, "close");
    assert!(r.events().contains(&"close output".into()));
}
#[test]
fn a_running_command_ends_only_by_its_button() {
    let r = rig();
    let id = add(&r, CustomCommand { shows_output: true, ..CustomCommand::new("Serve", "serve") });
    *r.fake.endless.lock().unwrap() = true;
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    r.calls(1);
    output(&r, "close");
    std::thread::sleep(std::time::Duration::from_millis(50));
    output(&r, "ready");
    let last = r.events().into_iter().rev().find_map(|e| e.strip_prefix("run ").map(str::to_owned)).unwrap();
    assert!(serde_json::from_str::<Value>(&last).unwrap()["ended"].is_null());
    output(&r, "stop");
    let end = over(&r);
    assert_eq!((&end["ended"]["summary"], &end["ended"]["succeeded"]), (&json!("Stopped"), &json!(false)));
}
#[test]
fn a_very_long_story_keeps_its_end() {
    let r = rig();
    let id = add(&r, CustomCommand { shows_output: true, ..CustomCommand::new("Flood", "yes") });
    *r.fake.prints.lock().unwrap() = (0..70).map(|i| format!("{i} {}\n", "é".repeat(2500))).collect();
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    let log = over(&r)["log"].as_str().unwrap().to_owned();
    assert!(log.len() <= 256 * 1024 && log.contains("69 é") && !log.contains("\n3 é"), "{}", log.len());
}
#[test]
fn a_folder_that_has_gone_is_said_wherever_the_run_reports() {
    let r = rig();
    let gone = CustomCommand { folder: Some("/nope/not there".into()), ..CustomCommand::new("Lost", "x") };
    let id = add(&r, gone.clone());
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    let d = dialog(&r);
    assert_eq!(d["message"], "The shell could not be started.\n\nThe folder “/nope/not there” no longer exists.");
    choose(&r, &d, 0);
    let id = add(&r, CustomCommand { shows_output: true, ..CustomCommand { id: Uuid::new_v4(), name: "Lost Too".into(), ..gone } });
    r.app.with(|c| c.run_custom_command(id, Default::default()));
    let end = over(&r);
    assert_eq!(end["log"], "The folder “/nope/not there” no longer exists.");
    assert!(r.fake.take_calls().is_empty());
}
#[test]
fn any_typed_line_can_run_once() {
    let r = Rig::expanded();
    r.send("palette.query", json!({ "text": "  zzqq --now " }));
    let at = r.titles().iter().position(|t| t == "Run Shell Command").unwrap();
    r.send("palette.activate", json!({ "i": at, "twice": true }));
    assert!(r.calls(1)[0].starts_with("run zzqq --now []"), "without the library being on");
    let end = over(&r);
    assert_eq!((&end["name"], &end["text"]), (&json!("Run Shell Command"), &json!("zzqq --now")));
    r.events();
    output(&r, "again");
    assert!(r.calls(1)[0].ends_with("with the profile"));
}

#[test]
fn the_browser_shows_edits_and_deletes() {
    let r = rig();
    r.app.with(|c| c.run_command(CommandId::SearchCustomCommands));
    assert_eq!(r.view()["primary"]["title"], "Create Custom Command");
    let id = add(&r, CustomCommand { requires_confirmation: true, in_root_search: false, ..two_arguments() });
    assert_eq!(r.view()["primary"]["title"], "Run Command");
    let detail = r.shell.3.lock().unwrap().clone();
    assert_eq!(detail["stage"]["text"], "echo $1");
    let info: Vec<_> = detail["info"].as_array().unwrap().iter().map(|i| i["value"].as_str().unwrap().to_owned()).collect();
    assert_eq!(info, ["Home folder", "Silent", "$1 · Site, $2 · Query (optional)", "Required before running"]);
    r.key("ctrl+k");
    let titles: Vec<_> = r.view()["menu"]["items"].as_array().unwrap().iter().map(|i| i["title"].clone()).collect();
    assert_eq!(titles, ["Run Command", "Edit Custom Command", "Create Custom Command", "Delete Custom Command"]);
    r.key("Escape");
    r.app.with(|c| c.delete_custom_command(id));
    choose(&r, &dialog(&r), 0);
    assert!(r.titles().is_empty());
}
#[test]
fn a_new_command_is_written_saved_and_run() {
    let r = rig();
    *r.fake.chosen.lock().unwrap() = Some(format!("{}/sites", ajar_platform::Platform::home_folder(&*r.fake)));
    r.app.with(|c| c.run_command(CommandId::CreateCustomCommand));
    let form = |field: &str, value: Value| r.send("palette.form", json!({ "field": field, "value": value }));
    let page = || r.shell.2.lock().unwrap()["data"].clone();
    form("name", "Greet".into());
    assert_eq!(r.view()["primary"]["enabled"], false);
    form("command", "echo $2".into());
    assert_eq!(r.view()["primary"]["enabled"], true);
    form("add", true.into());
    form("add", true.into());
    assert_eq!(page()["focus"], json!({ "field": "argument-2", "n": 2 }));
    form("argument-1", "First".into());
    form("argument-2", "Second".into());
    form("argument-2-optional", true.into());
    form("argument-1-remove", true.into());
    assert_eq!(page()["focus"]["field"], "argument-2");
    form("choose", true.into());
    r.until(|_| page()["insert"]["text"] == "~/sites");
    form("output", true.into());
    // A webview made anew has only what it is told.
    r.send("palette.ready", Value::Null);
    let rows = &page()["columns"][0][3]["rows"];
    assert_eq!((&rows[0]["value"], &rows[0]["optional"]), (&json!("Second"), &json!(true)));
    r.key("ctrl+Enter");
    let saved = r.app.with(|c| c.commands.store.all()[0].clone());
    assert_eq!((&*saved.name, saved.arguments, saved.folder.as_deref()), ("Greet", vec![Argument::new("Second", true)], Some("~/sites")));
    assert!(saved.shows_output);
    assert!(r.events().iter().any(|e| e.contains("Command created")));
    r.app.with(|c| c.edit_custom_command(None));
    form("name", "greet".into());
    form("command", "x".into());
    r.key("ctrl+Enter");
    assert_eq!(page()["error"], "A custom command with this name already exists.");
}
#[test]
fn scripts_come_in_after_a_warning_and_only_once() {
    let r = rig();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.sh"), "#!/bin/bash\n# @raycast.title First\n").unwrap();
    std::fs::write(dir.path().join("b.sh"), "#!/bin/bash\n# @raycast.title Second\n").unwrap();
    add(&r, CustomCommand::new("second", "x"));
    *r.fake.chosen.lock().unwrap() = Some(dir.path().to_str().unwrap().into());
    r.app.with(|c| c.import_scripts());
    let d = dialog(&r);
    assert_eq!(d["title"], "Import 2 scripts?");
    choose(&r, &d, 0);
    let d = dialog(&r);
    assert_eq!(d["message"], "Imported 1 commands. Skipped 1 already in your library.");
    choose(&r, &d, 0);
    r.app.with(|c| c.import_scripts());
    choose(&r, &dialog(&r), 0);
    assert_eq!(dialog(&r)["message"], "Every script in this folder is already in your library.");
}
#[test]
fn the_library_survives_a_restart() {
    let r = rig();
    add(&r, two_arguments());
    r.app.flush();
    let app = ajar_app::App::new(r.fake.clone(), r.shell.clone(), ajar_app::DataDir::new(r._dir.path()), "0.1.0");
    app.with(|c| assert_eq!(c.commands.store.all()[0].name, "Search Site"));
}

#[test]
fn the_screens_keys_run_edit_create_and_delete() {
    let r = rig();
    let id = add(&r, CustomCommand::new("Tidy Desk", "x"));
    let open = || r.app.with(|c| c.show_palette(ajar_core::palette::PaletteMode::CustomCommands, false, None));
    let name = |r: &Rig| {
        r.send("palette.ready", Value::Null);
        assert_eq!(r.view()["mode"], "customCommandEditor");
        r.shell.2.lock().unwrap()["data"]["columns"][0][0]["value"].clone()
    };
    open();
    r.key("ctrl+e");
    assert_eq!(name(&r), "Tidy Desk");
    r.key("Escape");
    open();
    r.key("ctrl+n");
    assert_eq!(name(&r), "");
    r.key("Escape");
    open();
    r.key("ctrl+alt+x");
    choose(&r, &dialog(&r), 0);
    r.until(|r| r.app.with(|c| c.custom_command(id).is_none()));
    add(&r, CustomCommand::new("Tidy Desk", "x"));
    ends(&r, exits(0));
    open();
    r.key("Enter");
    r.until(|r| r.fake.outcomes.lock().unwrap().is_empty());
}
