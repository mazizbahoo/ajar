//! Where a reply comes from: a provider, an installed command and Codex' server, each played by a stand-in.

use ajar_app::ai::codex::{self, Codex};
use ajar_app::ai::{command, http, Consent, Toolbox};
use ajar_core::ai::installed::{Launch, Phase};
use ajar_core::ai::*;
use ajar_platform::commands::Stop;
use ajar_platform::fake::{Answer, Fake};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn hello() -> Request {
    let mut request = Request::new(vec![Message::new(Role::User, "Hi")]);
    request.instructions = Some("Be brief.".into());
    request
}
fn text(t: &str) -> Event {
    Event::Text(t.into())
}
fn failed<T: std::fmt::Debug>(r: Result<T, Trouble>) -> String {
    r.unwrap_err().to_string()
}

// ---- A provider

const URL: &str = "https://openrouter.ai/api/v1/chat/completions";
fn route() -> HttpRoute {
    HttpRoute::new(ProviderKind::OpenRouter, "https://openrouter.ai/api/v1", "m")
}
fn over_http(answer: Answer, stop: &Stop) -> (Fake, Vec<Event>, Result<(), Trouble>) {
    let fake = Fake::default();
    fake.answers.lock().unwrap().insert(URL.into(), vec![answer]);
    let mut events = vec![];
    let result = http::stream(&fake, &route(), "sk-secret-key", "1", &hello(), stop, &mut |e| events.push(e));
    (fake, events, result)
}
fn delta(text: &str) -> String {
    format!("data: {}\n\n", json!({"choices": [{"delta": {"content": text}}]}))
}
#[test]
fn a_reply_comes_piece_by_piece_and_is_asked_for_with_the_key() {
    // A piece ends wherever the network cuts it.
    let (one, two) = (delta("Hel"), delta("lo"));
    let (start, rest) = two.split_at(9);
    let (fake, events, result) = over_http(Answer::new(200, &[&one, start, rest, "data: [DONE]\n\n"]), &Stop::default());
    result.unwrap();
    assert_eq!(events, [text("Hel"), text("lo"), Event::Finished]);
    let asked = &fake.asked.lock().unwrap()[0];
    let header = |name: &str| asked.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    assert_eq!((asked.method.as_str(), header("Authorization")), ("POST", Some("Bearer sk-secret-key")));
    assert_eq!(header("X-OpenRouter-Title"), Some("Ajar"));
    let body: Value = serde_json::from_slice(&asked.body).unwrap();
    assert_eq!((&body["model"], &body["stream"]), (&json!("m"), &json!(true)));
}
#[test]
fn a_refusal_says_why_without_the_key() {
    let body = r#"{"error":{"message":"Key sk-secret-key is not valid"}}"#;
    let said = failed(over_http(Answer::new(401, &[body]), &Stop::default()).2);
    assert!(said.starts_with("API key rejected"), "{said}");
    assert!(said.contains("is not valid") && !said.contains("sk-secret-key"), "{said}");
}
#[test]
fn a_reply_that_breaks_off_is_no_reply() {
    let (_, events, result) = over_http(Answer::new(200, &[&delta("Hel")]), &Stop::default());
    assert_eq!(events, [text("Hel")]);
    assert_eq!(failed(result), "The connection closed before the response completed.");
}
#[test]
fn a_stopped_reply_ends_without_a_word() {
    let stop = Arc::new(Stop::default());
    let later = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        later.set();
    });
    let (_, events, result) = over_http(Answer { hangs: true, ..Answer::new(200, &[&delta("Hel")]) }, &stop);
    assert_eq!((events, result), (vec![text("Hel")], Ok(())));
}

// ---- An installed command

struct Stub {
    dir: tempfile::TempDir,
    launch: Launch,
    fake: Fake,
}
impl Stub {
    fn new(script: &str, mode: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/stubs").join(script);
        // Such tools come as a script that starts Node, so that is what is started here too.
        let (name, body) = if cfg!(windows) {
            ("stub.cmd", format!("@node \"{}\" %*\r\n", script.display()))
        } else {
            ("stub", format!("#!/bin/sh\nexec node '{}' \"$@\"\n", script.display()))
        };
        let program = dir.path().join(name);
        std::fs::write(&program, body).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let log = dir.path().join("log").to_string_lossy().into_owned();
        let environment = [("MODE", mode), ("STUB_LOG", &log), ("OWN", "mine"), ("NO_COLOR", "no")];
        let environment = environment.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let launch = Launch { command_path: program.to_string_lossy().into(), environment };
        Self { dir, launch, fake: Fake::default() }
    }
    fn folder(&self) -> PathBuf {
        self.dir.path().join("work")
    }
    fn log(&self) -> Vec<Value> {
        let all = std::fs::read_to_string(self.dir.path().join("log")).unwrap_or_default();
        all.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }
    /// What was written down under this key, once it is there.
    fn logged(&self, key: &str) -> Value {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(found) = self.log().iter().find(|v| !v[key].is_null()) {
                return found[key].clone();
            }
            assert!(Instant::now() < end, "no {key} in {:?}", self.log());
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn turn(&self, kind: Installed) -> command::Turn<'_> {
        let folder = Box::leak(self.folder().into_boxed_path());
        command::Turn { kind, model: "m", effort: None, launch: &self.launch, folder, servers: vec![], rounds: Some(5), consent: None, toolbox: None }
    }
    fn run(&self, turn: command::Turn, stop: &Stop) -> (Vec<Event>, Result<(), Trouble>) {
        let mut events = vec![];
        let result = command::run(&self.fake, turn, &hello(), stop, &mut |e| events.push(e));
        (events, result)
    }
}
fn files() -> ToolServer {
    let environment = [("KEY".to_string(), "s3cret".to_string())].into();
    let transport = ServerTransport::Command { path: "x".into(), arguments: vec![], environment };
    ToolServer { handle: "files".into(), title: "Files".into(), transport }
}
fn answers(yes: bool) -> (Consent, Arc<Mutex<Vec<String>>>) {
    let asked = Arc::new(Mutex::new(vec![]));
    let log = asked.clone();
    let consent = move |handle: &str, tool: &str, _: &Stop| {
        log.lock().unwrap().push(format!("{handle}/{tool}"));
        yes
    };
    (Arc::new(consent), asked)
}
#[test]
fn a_command_is_told_the_conversation_and_its_words_come_back() {
    let stub = Stub::new("tool.cjs", "plain");
    let (events, result) = stub.run(stub.turn(Installed::Claude), &Stop::default());
    result.unwrap();
    assert_eq!(events[..2], [text("Hel"), text("lo")]);
    assert_eq!(events.last(), Some(&Event::Finished));
    let told: Value = serde_json::from_str(stub.logged("told").as_str().unwrap()).unwrap();
    assert!(told["message"]["content"].as_str().unwrap().ends_with("Instructions:\nBe brief.\n\nUser:\nHi"));
    let env = stub.logged("env");
    assert_eq!((&env["OWN"], &env["NO_COLOR"]), (&json!("mine"), &json!("1")), "ours wins");
    let args = stub.logged("args");
    let args: Vec<&str> = args.as_array().unwrap().iter().map(|a| a.as_str().unwrap()).collect();
    let after = |word: &str| args[args.iter().position(|a| *a == word).unwrap() + 1];
    assert_eq!((after("--tools"), after("--mcp-config")), ("", r#"{"mcpServers":{}}"#), "words arrive as they were");
}
#[test]
fn a_call_waits_for_the_users_word() {
    for (yes, behavior) in [(true, "allow"), (false, "deny")] {
        let stub = Stub::new("tool.cjs", "ask");
        let (consent, asked) = answers(yes);
        let turn = command::Turn { servers: vec![files()], consent: Some(consent), ..stub.turn(Installed::Claude) };
        let (events, result) = stub.run(turn, &Stop::default());
        result.unwrap();
        assert_eq!(events[0], text(behavior));
        assert_eq!(*asked.lock().unwrap(), ["files/read"]);
        assert!(!stub.logged("args").to_string().contains("s3cret"));
        assert_eq!(std::fs::read_dir(stub.folder()).unwrap().count(), 0, "its private files are gone");
        assert!(stub.log().iter().any(|v| v["answer"]["request_id"] == "x" && v["answer"]["subtype"] == "error"));
    }
}
#[test]
fn a_command_that_fails_says_so_in_its_own_words() {
    let stub = Stub::new("tool.cjs", "fails");
    assert_eq!(failed(stub.run(stub.turn(Installed::Claude), &Stop::default()).1), "No such model");
    let nowhere = Launch { command_path: "/none/claude".into(), ..Launch::default() };
    let turn = command::Turn { launch: &nowhere, ..stub.turn(Installed::Claude) };
    assert_eq!(failed(stub.run(turn, &Stop::default()).1), "Nothing can be run at /none/claude. Check the command path.");
}
#[test]
fn stopping_ends_the_command() {
    let stub = Stub::new("tool.cjs", "hangs");
    let (stop, began) = (Stop::default(), Instant::now());
    let mut events = vec![];
    let result = command::run(&stub.fake, stub.turn(Installed::Claude), &hello(), &stop, &mut |e| {
        events.push(e);
        stop.set();
    });
    assert_eq!((events, result), (vec![text("one")], Ok(())));
    assert!(began.elapsed() < Duration::from_secs(8));
}
#[test]
fn grok_reads_a_file_and_forgets_the_session() {
    let stub = Stub::new("tool.cjs", "grok");
    stub.run(stub.turn(Installed::Grok), &Stop::default()).1.unwrap();
    assert!(stub.logged("prompt").as_str().unwrap().ends_with("User:\nHi"));
    assert!(!PathBuf::from(stub.logged("file").as_str().unwrap()).exists());
    let end = Instant::now() + Duration::from_secs(10);
    while !stub.log().iter().any(|v| v["args"] == json!(["sessions", "delete", "ses_g"])) {
        assert!(Instant::now() < end, "{:?}", stub.log());
        std::thread::sleep(Duration::from_millis(10));
    }
}
fn toolbox(most: usize) -> (Toolbox, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let tool = Tool { name: "test__echo".into(), description: "".into(), parameters: json!({}), origin: "Test".into(), title: "Echo".into() };
    let invoke = move |call: &ToolCall, _: &Stop| {
        counted.fetch_add(1, Ordering::SeqCst);
        ToolResult { call_id: call.id.clone(), content: format!("{} {}", call.name, call.arguments), is_error: false }
    };
    (Toolbox { tools: vec![tool], most: Some(most), invoke: Arc::new(invoke) }, calls)
}
#[test]
fn open_code_calls_our_tools_and_nobody_else_can() {
    let stub = Stub::new("tool.cjs", "tool");
    let (toolbox, calls) = toolbox(5);
    let turn = command::Turn { toolbox: Some(toolbox), ..stub.turn(Installed::OpenCode) };
    let (events, result) = stub.run(turn, &Stop::default());
    result.unwrap();
    assert_eq!((stub.logged("stranger"), stub.logged("page"), stub.logged("started")), (json!(403), json!(403), json!(202)));
    assert_eq!((stub.logged("list"), stub.logged("said")), (json!(["tool_0"]), json!(r#"test__echo {"a":1}"#)));
    assert!(matches!(&events[0], Event::Call { origin, title, .. } if origin == "Test" && title == "Echo"));
    assert!(matches!(&events[1], Event::Result { is_error: false, .. }));
    assert_eq!(events[2..], [text("Done"), Event::Finished]);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
#[test]
fn open_code_stops_at_the_cap() {
    let stub = Stub::new("tool.cjs", "tool-again");
    let (toolbox, calls) = toolbox(1);
    let turn = command::Turn { toolbox: Some(toolbox), ..stub.turn(Installed::OpenCode) };
    assert_eq!(failed(stub.run(turn, &Stop::default()).1), "Stopped after 1 rounds of tool calls.");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
#[test]
fn each_command_tells_what_it_can_do() {
    let stub = Stub::new("tool.cjs", "probe");
    let page = |path: &str, body: &str| {
        stub.fake.answers.lock().unwrap().insert(format!("http://127.0.0.1:4096{path}"), vec![Answer::new(200, &[body])]);
    };
    page("/api/plugin", r#"{"data":[{}]}"#);
    page("/api/model", r#"{"data":[{"id":"glm","providerID":"zai"}]}"#);
    let probe = |kind| command::probe(&stub.fake, kind, &stub.launch, &stub.folder());
    let claude = probe(Installed::Claude);
    assert_eq!((&claude.phase, claude.version.as_deref()), (&Phase::Ready, Some("2.4.1")));
    assert_eq!(claude.models[0].name, "Claude Opus");
    assert_eq!(claude.account.unwrap().plan_title().as_deref(), Some("Max"));
    assert_eq!(probe(Installed::OpenCode).models[0].id, "zai/glm");
    assert_eq!(probe(Installed::Cursor).models[0].name, "Composer 9");
    assert_eq!(probe(Installed::Grok).phase, Phase::SignInRequired);
    let title = command::claude_title(stub.launch.command_path.as_ref(), &stub.launch, &stub.folder(), "About cats");
    assert_eq!(title.as_deref(), Some("Cats at home"));
}

// ---- Codex

fn codex(stub: &Stub) -> Codex {
    Codex::new(&stub.folder(), "C:\\Ajar\\ajar.exe", "1", || {})
}
fn on_codex(stub: &Stub, codex: &Codex, request: &Request, servers: Vec<ToolServer>, consent: Option<Consent>, stop: &Stop) -> (Vec<Event>, Result<(), Trouble>) {
    let mut events = vec![];
    let turn = codex::Turn { model: "gpt", effort: Some("low"), launch: &stub.launch, servers, rounds: Some(5), consent };
    let result = codex.run(&stub.fake, turn, request, stop, &mut |e| events.push(e));
    (events, result)
}
fn said(stub: &Stub, method: &str) -> Vec<Value> {
    stub.log().into_iter().filter(|v| v["method"] == method).collect()
}
fn wait(stub: &Stub, method: &str) -> Value {
    let end = Instant::now() + Duration::from_secs(10);
    while said(stub, method).is_empty() {
        assert!(Instant::now() < end, "no {method}");
        std::thread::sleep(Duration::from_millis(10));
    }
    said(stub, method)[0]["params"].clone()
}
#[test]
fn codex_answers_and_a_chat_goes_on_in_its_thread() {
    let stub = Stub::new("codex.cjs", "plain");
    let codex = codex(&stub);
    let status = codex.check(&stub.fake, &stub.launch);
    assert_eq!((&status.phase, status.models[0].name.as_str()), (&Phase::Ready, "GPT"));
    assert_eq!(status.account.unwrap().codex_plan(), "Plus");
    assert_eq!(codex.limits(), Some(json!({"used": 1})));
    let mut request = hello();
    request.conversation = Some(uuid::Uuid::new_v4());
    let (events, result) = on_codex(&stub, &codex, &request, vec![], None, &Stop::default());
    result.unwrap();
    let thought = |t: &str| Event::Reasoning(t.into());
    assert_eq!(events, [thought("First"), thought("\n\n"), thought("Second"), text("Hello"), Event::Finished]);
    request.messages.extend([Message::new(Role::Assistant, "Hello"), Message::new(Role::User, "More")]);
    on_codex(&stub, &codex, &request, vec![], None, &Stop::default()).1.unwrap();
    assert_eq!(said(&stub, "thread/start").len(), 1, "the same thread");
    // Another history can't go on there, and is told what was said.
    request.messages[1].text = "Changed".into();
    on_codex(&stub, &codex, &request, vec![], None, &Stop::default()).1.unwrap();
    assert_eq!(said(&stub, "thread/start").len(), 2);
    assert_eq!(wait(&stub, "thread/inject_items")["items"][1]["content"][0]["text"], "Changed");
    let turn = wait(&stub, "turn/start");
    assert_eq!((&turn["approvalPolicy"], &turn["effort"]), (&json!("never"), &json!("low")));
    assert_eq!(said(&stub, "initialize").len(), 1, "one process");
    let asked = stub.log().iter().filter(|v| v["listed"] == true).count();
    assert_eq!(asked, 1);
    assert!(stub.logged("args").to_string().contains("mcp_servers.mine.enabled=false"));
    assert!(stub.log().iter().any(|v| v["result"]["decision"] == "cancel"), "it may run nothing");
}
#[test]
fn codex_asks_before_it_calls_a_tool() {
    for (yes, action) in [(true, "accept"), (false, "decline")] {
        let stub = Stub::new("codex.cjs", "ask");
        let codex = codex(&stub);
        let (consent, asked) = answers(yes);
        let (events, result) = on_codex(&stub, &codex, &hello(), vec![files()], Some(consent), &Stop::default());
        result.unwrap();
        assert_eq!(events[0], Event::Call { id: "c1".into(), origin: "Files".into(), title: "read".into() });
        assert_eq!(events[1], text(action));
        assert_eq!(*asked.lock().unwrap(), ["files/read"]);
        assert_eq!(stub.logged("secret"), "s3cret");
        assert!(!stub.logged("args").to_string().contains("s3cret"));
    }
}
#[test]
fn a_stopped_turn_is_interrupted_even_before_it_has_an_id() {
    for (mode, id) in [("hangs", "t"), ("late", "late-turn")] {
        let stub = Stub::new("codex.cjs", mode);
        let codex = codex(&stub);
        let stop = Arc::new(Stop::default());
        let later = stop.clone();
        let log = stub.dir.path().join("log");
        std::thread::spawn(move || {
            while !std::fs::read_to_string(&log).unwrap_or_default().contains("turn/start") {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(100));
            later.set();
        });
        on_codex(&stub, &codex, &hello(), vec![], None, &stop).1.unwrap();
        assert_eq!(wait(&stub, "turn/interrupt"), json!({"threadId": "thread-1", "turnId": id}), "{mode}");
    }
}
#[test]
fn codex_starts_only_when_the_users_servers_can_be_kept_out() {
    let refused = |mode: &str, foreign: &str, servers: Vec<ToolServer>| {
        let mut stub = Stub::new("codex.cjs", mode);
        stub.launch.environment.insert("FOREIGN".into(), foreign.into());
        let codex = codex(&stub);
        let message = failed(on_codex(&stub, &codex, &hello(), servers, None, &Stop::default()).1);
        assert!(said(&stub, "initialize").is_empty(), "{message}");
        message
    };
    assert!(refused("unlisted", "[]", vec![]).contains("could not read which MCP servers"));
    assert!(refused("plain", r#"[{"name":"a.b"}]"#, vec![]).contains("“a.b”"));
    assert!(refused("plain", r#"[{"name":"ajar-files"}]"#, vec![files()]).contains("“ajar-files”"));
}
#[test]
fn codex_tells_what_went_wrong() {
    let stub = Stub::new("codex.cjs", "crash");
    assert_eq!(failed(on_codex(&stub, &codex(&stub), &hello(), vec![], None, &Stop::default()).1), "It broke");
    let stub = Stub::new("codex.cjs", "signed-out");
    let codex = codex(&stub);
    assert!(failed(on_codex(&stub, &codex, &hello(), vec![], None, &Stop::default()).1).contains("codex login"));
    assert_eq!(codex.check(&stub.fake, &stub.launch).phase, Phase::SignInRequired);
    assert!(!codex.is_running());
}
