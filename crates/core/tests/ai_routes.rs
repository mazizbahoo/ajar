//! Which routes and models the user has, with the original's cases.

use ajar_core::ai::installed::{Model, Override};
use ajar_core::ai::policy::*;
use ajar_core::ai::routes::{self, kept_variables, Routes};
use ajar_core::ai::*;
use ajar_core::settings::{Defaults, Key};
use std::collections::BTreeMap;

fn fresh() -> Routes {
    Routes::load(&Defaults::default(), &[])
}
fn local() -> Vec<String> {
    vec!["llama".into()]
}
fn reopened(routes: &Routes, local: &[String]) -> Routes {
    let mut defaults = Defaults::default();
    routes.save(&mut defaults);
    Routes::load(&Defaults::from_json(&defaults.to_json()), local)
}
fn two() -> (Routes, Connection, Connection) {
    let mut routes = fresh();
    let mut first = Connection::new(ProviderKind::OpenRouter).at(" https://openrouter.ai/api/v1 ");
    first.name = "  Work  ".into();
    first = first.with(&[" model-a ", "model-a", "model-b"]);
    let levels = ReasoningOptions::new(&["medium", "low"], Some("medium"));
    first.reasoning_options = Some(BTreeMap::from([("model-b".into(), levels)]));
    let second = Connection::new(ProviderKind::Gemini).with(&["gemini-model"]);
    routes.save_connection(first.clone());
    routes.save_connection(second.clone());
    (routes, first, second)
}
const OPEN: Source = Source::Installed(Installed::OpenCode);

#[test]
fn conversation_settings_have_their_defaults_and_unknown_numbers_read_as_them() {
    let mut defaults = Defaults::default();
    assert_eq!(routes::retention(&defaults), Retention::Forever);
    assert_eq!(routes::opens_to(&defaults), OpensTo::Recent);
    assert_eq!(routes::new_chat_after(&defaults), NewChatAfter::FiveMinutes);
    assert_eq!(routes::tool_rounds(&defaults), ToolRounds::TwentyFive);
    for stored in [7, 0] {
        defaults.set(Key::AiToolRounds, stored);
        assert_eq!(routes::tool_rounds(&defaults), ToolRounds::TwentyFive);
    }
    defaults.set(Key::AiToolRounds, -1);
    defaults.set(Key::AiNewChatAfter, -1);
    defaults.set(Key::AiRetention, 7);
    defaults.set(Key::AiOpensTo, 1);
    assert_eq!(routes::tool_rounds(&defaults).limit(), None);
    assert_eq!(routes::new_chat_after(&defaults), NewChatAfter::Never);
    assert_eq!(routes::retention(&defaults), Retention::Week);
    assert_eq!(routes::opens_to(&defaults), OpensTo::New);
}
#[test]
fn the_model_on_this_pc_leads_until_another_is_chosen() {
    let mut routes = Routes::load(&Defaults::default(), &local());
    assert_eq!(routes.default_model, Some(Selection::local("llama")));
    let own = Connection::new(ProviderKind::Compatible).with(&["m"]);
    let id = own.id;
    routes.save_connection(own);
    routes.select(Selection::api(id, "m", None));
    routes.resolve_default();
    assert_eq!(routes.default_model, Some(Selection::api(id, "m", None)));
    routes.remove_connection(id);
    assert_eq!(routes.default_model, Some(Selection::local("llama")));
    // Its server being down doesn't quietly send the next message elsewhere.
    let mut without = reopened(&routes, &[]);
    without.resolve_default();
    assert_eq!(without.default_model, Some(Selection::local("llama")));
}
#[test]
fn saved_connections_are_tidied_and_the_first_model_leads() {
    let (mut routes, first, second) = two();
    assert_eq!(routes.connections[0].name, "Work");
    assert_eq!(routes.connections[0].base_url, "https://openrouter.ai/api/v1");
    assert_eq!(routes.connections[0].models, ["model-a", "model-b"]);
    assert_eq!(routes.default_model, Some(Selection::api(first.id, "model-a", None)));
    routes.select(Selection::api(first.id, "model-b", Some("low")));
    let mut again = reopened(&routes, &[]);
    assert_eq!(again, routes);
    again.select(Selection::api(first.id, "not there", None));
    assert_eq!(again.default_model, routes.default_model);
    again.remove_connection(first.id);
    assert_eq!(again.default_model, Some(Selection::api(second.id, "gemini-model", None)));
}
#[test]
fn installed_tools_are_off_until_they_are_switched_on() {
    let mut routes = fresh();
    assert!(routes.installed.is_empty());
    routes.set_enabled(&Source::Installed(Installed::Claude), true);
    routes.set_enabled(&OPEN, false);
    let again = reopened(&routes, &[]);
    assert_eq!(again.installed.iter().copied().collect::<Vec<_>>(), [Installed::Claude]);
}
#[test]
fn a_launch_takes_its_path_and_values_and_no_value_is_stored() {
    let rows = [("HTTPS_PROXY", "http://127.0.0.1:9"), ("HTTPS_PROXY", "again"), ("not a name", "x"), ("CODEX_HOME", "/h")];
    let rows: Vec<(String, String)> = rows.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let kept = kept_variables(&rows);
    let names: Vec<String> = kept.iter().map(|(name, _)| name.clone()).collect();
    assert_eq!(names, ["HTTPS_PROXY", "CODEX_HOME"]);
    let mut routes = fresh();
    let own = Override { command_path: "~/bin/codex".into(), environment_names: names };
    assert!(routes.set_override(Installed::Codex, own.clone()));
    assert!(!routes.set_override(Installed::Codex, own.clone()), "the same again is no change");
    let mut defaults = Defaults::default();
    routes.save(&mut defaults);
    assert!(!defaults.to_json().contains("127.0.0.1"));
    let mut again = Routes::load(&defaults, &[]);
    assert_eq!(again.override_of(Installed::Codex), own);
    let launch = again.launch(Installed::Codex, || kept.into_iter().chain([("OLD".into(), "x".into())]).collect());
    assert_eq!(launch.command_path, "~/bin/codex");
    assert_eq!(launch.environment.keys().collect::<Vec<_>>(), ["CODEX_HOME", "HTTPS_PROXY"]);
    again.launch(Installed::Claude, || panic!("nothing to ask Windows for"));
    again.set_override(Installed::Codex, Override::default());
    again.save(&mut defaults);
    assert!(!defaults.is_set(Key::AiInstalledOverrides));
}
#[test]
fn a_route_that_is_off_gives_the_default_away_and_stays_off() {
    let (mut routes, first, second) = two();
    let is_on = |routes: &Routes, c: &Connection| routes.is_enabled(&Source::Api(c.id));
    routes.set_enabled(&Source::Api(first.id), false);
    assert_eq!(routes.default_model.as_ref().unwrap().source, Source::Api(second.id));
    let mut again = reopened(&routes, &[]);
    assert!(!is_on(&again, &first) && is_on(&again, &second));
    again.set_enabled(&Source::Local, false);
    assert!(!again.is_enabled(&Source::Local));
    again.set_enabled(&Source::Api(first.id), true);
    again.remove_connection(second.id);
    assert_eq!(again.default_model.as_ref().unwrap().source, Source::Api(first.id));
    again.set_enabled(&Source::Api(first.id), false);
    again.remove_connection(first.id);
    assert_eq!(again.disabled.len(), 1);
}
#[test]
fn a_picker_lists_what_is_ticked() {
    let available: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
    let mut routes = fresh();
    assert!(available.iter().all(|m| routes.is_shown(m, &OPEN)));
    routes.show_model("b", false, &OPEN, &available);
    let mut again = reopened(&routes, &[]);
    let shown = |r: &Routes, m: &str| r.is_shown(m, &OPEN);
    assert!(shown(&again, "a") && !shown(&again, "b"));
    assert!(!shown(&again, "d"), "a trimmed list takes no later model");
    assert!(again.is_shown("b", &Source::Installed(Installed::Claude)));
    again.show_model("b", true, &OPEN, &available);
    assert!(again.shown.is_empty() && shown(&again, "d"));
    again.hide_all(&OPEN);
    assert!(available.iter().all(|m| !shown(&again, m)));
    again.select(Selection::installed(Installed::OpenCode, "a", None));
    assert!(again.is_offered("a", &OPEN) && !again.is_offered("b", &OPEN), "the default always is");
    let own = Connection::new(ProviderKind::OpenRouter).with(&["x", "y"]);
    let source = Source::Api(own.id);
    again.save_connection(own.clone());
    again.show_model("y", false, &source, &own.models);
    again.remove_connection(own.id);
    assert!(!again.shown.contains_key(&source.key()));
}
#[test]
fn a_chosen_model_follows_what_its_command_offers() {
    let mut routes = fresh();
    let gpt = Model { default_effort: Some("high".into()), is_default: true, ..Model::new("gpt", "GPT") };
    routes.select(Selection::installed(Installed::Codex, "gpt", Some("missing")));
    routes.reconcile(Installed::Codex, &[gpt.with_efforts(["low", "high"])], false);
    assert_eq!(routes.default_model, Some(Selection::installed(Installed::Codex, "gpt", Some("high"))));
    routes.reconcile(Installed::Codex, &[], false);
    assert!(routes.default_model.is_some(), "an empty list says nothing");
    routes.reconcile(Installed::Codex, &[], true);
    assert_eq!(routes.default_model, None);
    routes.select(Selection::installed(Installed::Claude, "removed", None));
    routes.reconcile(Installed::Claude, &[Model::new("sonnet", "Claude Sonnet")], false);
    assert_eq!(routes.default_model, Some(Selection::installed(Installed::Claude, "sonnet", None)));
    routes.reconcile(Installed::Claude, &[], true);
    assert_eq!(routes.default_model, None);
}
