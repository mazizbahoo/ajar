//! The commands other tools install, with the original's cases; its shell trick is our relay here.

use ajar_core::ai::installed::{self, *};
use ajar_core::ai::installed_stream::{decode, Frame};
use ajar_core::ai::servers::{self, *};
use ajar_core::ai::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const OWN: &str = "C:\\Ajar\\ajar.exe";

fn local(handle: &str, path: &str, arguments: &[&str], environment: &[(&str, &str)]) -> ToolServer {
    ToolServer {
        handle: handle.into(),
        title: handle.into(),
        transport: ServerTransport::Command {
            path: path.into(),
            arguments: strings(arguments),
            environment: environment.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        },
    }
}
fn remote(handle: &str, url: &str, header: &str, value: &str) -> ToolServer {
    let transport = ServerTransport::Url { url: url.into(), header: header.into(), value: value.into() };
    ToolServer { handle: handle.into(), title: handle.into(), transport }
}
fn strings(all: &[&str]) -> Vec<String> {
    all.iter().map(|s| s.to_string()).collect()
}
fn servers() -> Vec<ToolServer> {
    vec![
        local("files", "node.exe", &["server.js", "--root=/tmp"], &[("API_KEY", "s3cret")]),
        remote("linear", "https://mcp.linear.app/mcp", "Authorization", "Bearer tok-123"),
        remote("notes", "https://notes.example/mcp", "X-Api-Key", "k1"),
    ]
}
fn codex() -> Vec<String> {
    codex_words(&servers(), &strings(&["computer-use", "files"]), OWN)
}
fn has(words: &[String], word: &str) -> bool {
    words.iter().any(|w| w == word)
}

// ---- Codex

#[test]
fn every_server_of_the_user_is_off_by_name_and_ours_go_by_names_of_their_own() {
    let words = codex();
    assert!(has(&words, "mcp_servers.computer-use.enabled=false"));
    assert!(has(&words, "mcp_servers.files.enabled=false"));
    assert!(has(&words, "mcp_servers.ajar-files.enabled=true"));
    assert!(!words.iter().any(|w| w.starts_with("mcp_servers.files.") && !w.ends_with("=false")));
}
#[test]
fn a_local_server_with_variables_starts_through_the_relay() {
    let words = codex();
    assert!(has(&words, r#"mcp_servers.ajar-files.command="C:\\Ajar\\ajar.exe""#));
    let relayed = r#"["--mcp-relay","AJAR_MCP_0_0=API_KEY","--","node.exe","server.js","--root=/tmp"]"#;
    assert!(has(&words, &format!("mcp_servers.ajar-files.args={relayed}")));
    assert!(has(&words, r#"mcp_servers.ajar-files.env_vars=["AJAR_MCP_0_0"]"#));
}
#[test]
fn secrets_travel_in_the_environment_and_never_among_the_words() {
    let words = codex();
    assert!(has(&words, r#"mcp_servers.ajar-linear.bearer_token_env_var="AJAR_MCP_1_0""#));
    assert!(has(&words, r#"mcp_servers.ajar-notes.env_http_headers={"X-Api-Key"="AJAR_MCP_2_0"}"#));
    for secret in ["s3cret", "tok-123", "k1"] {
        assert!(!words.iter().any(|w| w.contains(secret)), "{secret}");
    }
    let environment = codex_environment(&servers());
    let value = |name: &str| environment[name].as_str();
    assert_eq!([value("AJAR_MCP_0_0"), value("AJAR_MCP_1_0"), value("AJAR_MCP_2_0")], ["s3cret", "tok-123", "k1"]);
    let open = [remote("open", "https://open.example/mcp", "Authorization", "")];
    let words = codex_words(&open, &[], OWN);
    assert!(has(&words, r#"mcp_servers.ajar-open.url="https://open.example/mcp""#));
    assert!(!words.iter().any(|w| w.contains("bearer_token") || w.contains("headers")));
    assert!(codex_environment(&open).is_empty());
}
#[test]
fn whatever_stands_in_a_word_stays_one_string() {
    let odd = [local("odd", r#"/tmp/we"ird\bin"#, &["a\r\nb"], &[("NOT-A-NAME", "hidden")])];
    let words = codex_words(&odd, &[], OWN);
    assert!(has(&words, r#"mcp_servers.ajar-odd.command="/tmp/we\"ird\\bin""#), "started directly");
    assert!(has(&words, r#"mcp_servers.ajar-odd.args=["a\u000D\u000Ab"]"#));
    assert!(has(&words, "mcp_servers.ajar-odd.env_vars=[]"));
    assert!(codex_environment(&odd).is_empty());
    assert_eq!(quoted("a\r\nb\tc\u{1}\u{7F}é\"\\"), r#""a\u000D\u000Ab\u0009c\u0001\u007Fé\"\\""#);
}
#[test]
fn names_lead_back_only_when_they_are_ours() {
    assert_eq!(codex_handle("ajar-files"), Some("files"));
    assert_eq!([codex_handle("files"), codex_handle("ajar-")], [None, None]);
    assert_eq!(taken_name(&servers()[..1], &strings(&["ajar-files"])).as_deref(), Some("ajar-files"));
    assert_eq!(taken_name(&servers()[..1], &strings(&["files"])), None);
}
#[test]
fn a_listing_that_is_none_is_unknown_and_never_empty() {
    let listing = r#"[{"name":"a","enabled":true},{"name":"b c"}]"#;
    assert_eq!(foreign_names(listing), Some(strings(&["a", "b c"])));
    for other in ["warning: not json", r#"{"name":"a"}"#, r#"[{"name":"a"},{"enabled":true}]"#] {
        assert_eq!(foreign_names(other), None, "{other}");
    }
    let odd = |names: &[&str]| unreachable_name(&strings(names)).cloned();
    assert_eq!(odd(&["ok", "日本", "has space", "has.dot"]).as_deref(), Some("has.dot"));
    assert_eq!(odd(&["a=b"]).as_deref(), Some("a=b"));
    assert_eq!(odd(&["ok", "日本", "has space"]), None);
}
/// What each server would be started with, once Codex handed on what the words list.
fn delivered(servers: &[ToolServer], index: usize) -> BTreeMap<String, String> {
    let environment = codex_environment(servers);
    let words = codex_words(servers, &[], OWN);
    let key = format!("mcp_servers.{}.args=", codex_name(&servers[index].handle));
    let words = words.iter().find_map(|w| w.strip_prefix(key.as_str())).unwrap();
    let words: Vec<String> = serde_json::from_str(words).unwrap();
    let relayed = relayed(&words[1..], |name| environment.get(name).cloned()).unwrap();
    let mut seen = environment.clone();
    relayed.remove.iter().for_each(|name| drop(seen.remove(name)));
    seen.extend(relayed.set);
    seen
}
#[test]
fn each_server_reads_only_its_own_values_under_its_own_names() {
    let servers = [
        local("github-x", "x", &[], &[("TOKEN", "one")]),
        local("github", "x", &[], &[("X_TOKEN", "two")]),
        local("both", "x", &[], &[("token", "three"), ("TOKEN", "four")]),
        remote("a", "https://a.example/mcp", "B-C", "five"),
        local("a-b", "x", &[], &[("C", "six")]),
        local("日本", "x", &[], &[("TOKEN", "seven")]),
        local("中国", "x", &[], &[("TOKEN", "eight")]),
    ];
    assert_eq!(codex_environment(&servers).len(), 8);
    for (index, name, value) in [
        (0, "TOKEN", "one"),
        (1, "X_TOKEN", "two"),
        (2, "TOKEN", "four"),
        (2, "token", "three"),
        (4, "C", "six"),
        (6, "TOKEN", "eight"),
    ] {
        assert_eq!(delivered(&servers, index).get(name).map(String::as_str), Some(value));
    }
}
#[test]
fn a_name_spelled_like_ours_still_reads_its_own_value() {
    let shadowing = [("AJAR_MCP_0_0", "zero"), ("AJAR_MCP_0_1", "one"), ("Z", "zed")];
    let seen = delivered(&[local("s", "x", &[], &shadowing)], 0);
    let value = |name: &str| seen.get(name).map(String::as_str);
    assert_eq!([value("AJAR_MCP_0_0"), value("AJAR_MCP_0_1"), value("Z")], [Some("zero"), Some("one"), Some("zed")]);
    assert_eq!(value("AJAR_MCP_0_2"), None, "it does not arrive twice");
    let many: Vec<(String, String)> = (0..=10).map(|i| (format!("K{i}"), format!("v{i}"))).collect();
    let many: Vec<(&str, &str)> = many.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    let seen = delivered(&[local("m", "x", &[], &many)], 0);
    assert!(many.iter().all(|(k, v)| seen[*k] == *v));
}
#[test]
fn only_a_tool_call_becomes_a_question() {
    let call = Elicitation::read(&json!({
        "serverName": "files", "message": "Allow the files MCP server to run tool “read”?",
        "_meta": {"codex_approval_kind": "mcp_tool_call", "persist": ["session", "always"]}
    }))
    .unwrap();
    assert_eq!((call.server.as_str(), call.tool.as_str(), call.named_tool), ("files", "read", None));
    let meta = json!({"codex_approval_kind": "mcp_tool_call", "tool_name": "write", "tool_title": "Write"});
    let named = Elicitation::read(&json!({"serverName": "files", "_meta": meta})).unwrap();
    assert_eq!((named.tool.as_str(), named.named_tool.as_deref()), ("write", Some("write")));
    assert_eq!(Elicitation::read(&json!({"serverName": "f", "_meta": {"codex_approval_kind": "form"}})), None);
    assert_eq!(Elicitation::read(&json!({"message": "hello"})), None);
}

// ---- Claude

fn claude() -> Vec<String> {
    claude_words("/tmp/m.json", &strings(&["files", "linear"]), Some(25))
}
fn after<'a>(words: &'a [String], word: &str) -> Option<&'a str> {
    words.get(words.iter().position(|w| w == word)? + 1).map(String::as_str)
}
fn parsed(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}
#[test]
fn claudes_file_carries_what_each_server_needs() {
    let all = parsed(&claude_configuration(&servers()));
    let (files, linear) = (&all["mcpServers"]["files"], &all["mcpServers"]["linear"]);
    assert_eq!(*files, json!({"command": "node.exe", "args": ["server.js", "--root=/tmp"], "env": {"API_KEY": "s3cret"}}));
    assert_eq!(linear["type"], "http");
    assert_eq!(linear["headers"], json!({"Authorization": "Bearer tok-123"}));
    let open = claude_configuration(&[remote("open", "https://open.example/mcp", "Authorization", "")]);
    assert_eq!(parsed(&open), json!({"mcpServers": {"open": {"type": "http", "url": "https://open.example/mcp"}}}));
}
#[test]
fn claude_asks_us_before_each_call_and_keeps_to_the_cap() {
    let words = claude();
    assert!(has(&words, "--strict-mcp-config"));
    assert_eq!(after(&words, "--mcp-config"), Some("/tmp/m.json"));
    assert_eq!(after(&words, "--permission-prompt-tool"), Some("stdio"));
    assert_eq!(after(&words, "--permission-mode"), Some("default"));
    assert_eq!(after(&words, "--max-turns"), Some("25"));
    assert!(!has(&words, "--disallowedTools"), "that would take the servers' tools too");
    let settings = parsed(after(&words, "--settings").unwrap());
    assert_eq!(settings, json!({"permissions": {"ask": ["mcp__files", "mcp__linear"]}}));
    assert!(!has(&claude_words("/tmp/m.json", &strings(&["files"]), None), "--max-turns"));
}
#[test]
fn a_tools_name_leads_back_to_its_server() {
    let to = |handle: &str, tool: &str| Some((handle.to_string(), tool.to_string()));
    assert_eq!(route("mcp__files__read_file"), to("files", "read_file"));
    assert_eq!(route("mcp__files__read__file"), to("files", "read__file"));
    assert_eq!([route("Bash"), route("mcp__files")], [None, None]);
}
#[test]
fn a_question_is_answered_on_one_line() {
    let request = json!({"subtype": "can_use_tool", "tool_name": "mcp__files__read", "input": {"path": "/tmp"}});
    let frame = json!({"type": "control_request", "request_id": "r1", "request": request});
    let asked = servers::asked(&frame).unwrap();
    assert_eq!((asked.id.as_str(), asked.handle.as_str(), asked.tool.as_str()), ("r1", "files", "read"));
    let line = answer(&asked, true, "");
    assert!(!line.contains('\n'));
    let allowed = parsed(&line)["response"]["response"].clone();
    assert_eq!(allowed, json!({"behavior": "allow", "updatedInput": {"path": "/tmp"}}));
    let denied = parsed(&answer(&asked, false, "no"))["response"]["response"].clone();
    assert_eq!(denied, json!({"behavior": "deny", "message": "no"}));
    assert_eq!(unknown_request(&frame), None);
    let other = json!({"type": "control_request", "request_id": "r2", "request": {"subtype": "initialize"}});
    assert_eq!(servers::asked(&other), None);
    assert_eq!(unknown_request(&other).as_deref(), Some("r2"));
    let refusal = parsed(&refuse("r2", "no"));
    assert_eq!(refusal["type"], "control_response");
    assert_eq!(refusal["response"], json!({"subtype": "error", "request_id": "r2", "error": "no"}));
}
#[test]
fn a_plain_turn_can_call_nothing() {
    let files = TurnFiles::default();
    let claude = words(Installed::Claude, "opus", Some("high"), &files, &[], Some(1), "C:\\w", false);
    assert_eq!(after(&claude, "--disallowedTools"), Some("*"));
    assert_eq!(after(&claude, "--max-turns"), Some("1"));
    assert_eq!(after(&claude, "--tools"), Some(""));
    assert_eq!(after(&claude, "--effort"), Some("high"));
    assert!(has(&claude, "--strict-mcp-config"));
    assert!(!has(&words(Installed::Claude, "opus", None, &files, &[], None, "w", true), "--strict-mcp-config"));
    let grok =
        words(Installed::Grok, "g", None, &TurnFiles { prompt: Some("p.txt".into()), ..files.clone() }, &[], None, "w", false);
    assert_eq!((after(&grok, "--prompt-file"), after(&grok, "--deny")), (Some("p.txt"), Some("*")));
    let images = TurnFiles { images: strings(&["a.png", "b.png"]), ..files };
    let open = words(Installed::OpenCode, "zai/glm", Some("low"), &images, &[], None, "w", false);
    assert_eq!(after(&open, "--model"), Some("zai/glm#low"));
    assert_eq!(open.iter().filter(|w| *w == "--file").count(), 2);
    assert!(Installed::ALL
        .into_iter()
        .all(|k| words(k, "m", None, &images, &[], None, "w", false).iter().all(|w| !w.contains('\n'))));
}
#[test]
fn the_whole_conversation_becomes_one_text() {
    let mut request =
        Request::new(vec![Message::new(Role::User, " Hi "), Message::new(Role::Assistant, "Yo"), Message::new(Role::User, "Go")]);
    request.instructions = Some("Be brief.".into());
    let text = prompt(&request, false);
    assert!(text.ends_with("Instructions:\nBe brief.\n\nUser:\nHi\n\nAssistant:\nYo\n\nUser:\nGo"), "{text}");
}

// ---- What they print

fn one(kind: Installed, line: Value) -> Frame {
    decode(&line.to_string(), kind, &[])
}
fn text(t: &str) -> Event {
    Event::Text(t.into())
}
#[test]
fn open_code_ends_with_a_clean_exit() {
    let said = one(Installed::OpenCode, json!({"type": "text", "sessionID": "ses_1", "part": {"text": "Hello"}}));
    assert_eq!(said, Frame { events: vec![text("Hello")], session: Some("ses_1".into()), ..Frame::default() });
    let thought = one(Installed::OpenCode, json!({"type": "reasoning", "part": {"text": "Weighing it"}}));
    assert_eq!(thought.events, [Event::Reasoning("\n\nWeighing it".into())]);
    let tokens = json!({"input": 12, "output": 4, "reasoning": 3, "cache": {"read": 5, "write": 1}});
    let step = one(Installed::OpenCode, json!({"type": "step_finish", "part": {"cost": 0.25, "tokens": tokens}}));
    let usage = Usage {
        input_tokens: Some(12),
        output_tokens: Some(7),
        cached_input_tokens: Some(6),
        reasoning_tokens: Some(3),
        context_window: None,
        cost_usd: Some(0.25),
    };
    assert_eq!((step.events, step.is_complete), (vec![Event::Usage(usage)], false));
    let error = json!({"type": "error", "sessionID": "", "error": {"type": "unknown", "message": "No provider"}});
    let failed = one(Installed::OpenCode, error);
    assert_eq!((failed.error.as_deref(), failed.session), (Some("No provider"), None));
}
#[test]
fn claude_and_grok_share_a_shape() {
    let delta = json!({"delta": {"type": "text_delta", "text": "Hi"}});
    let said = one(Installed::Claude, json!({"type": "stream_event", "event": delta.clone()}));
    assert_eq!(said.events, [text("Hi")]);
    let usage = Event::Usage(Usage { input_tokens: Some(8), output_tokens: Some(3), ..Usage::default() });
    let result =
        json!({"type": "result", "is_error": false, "session_id": "ses_g", "usage": {"input_tokens": 8, "output_tokens": 3}});
    let done = one(Installed::Claude, result.clone());
    assert_eq!((done.events, done.is_complete), (vec![usage.clone()], true));
    let said = one(Installed::Grok, json!({"type": "stream_event", "session_id": "ses_g", "event": delta}));
    assert_eq!((said.events, said.session.as_deref()), (vec![text("Hi")], Some("ses_g")));
    let done = one(Installed::Grok, result);
    assert_eq!((done.events, done.is_complete, done.session.as_deref()), (vec![usage], true, Some("ses_g")));
    let cause = json!({"type": "result", "subtype": "error_during_execution", "is_error": true, "errors": ["Not signed in."], "session_id": ""});
    let failed = one(Installed::Grok, cause);
    assert_eq!((failed.error.as_deref(), failed.session, failed.is_complete), (Some("Not signed in."), None, false));
    let bare = one(Installed::Grok, json!({"type": "result", "is_error": true}));
    assert_eq!(bare.error.as_deref(), Some("Grok could not finish the response."));
}
#[test]
fn claudes_calls_become_rows_and_its_cap_is_told_apart() {
    let decode = |line: Value| decode(&line.to_string(), Installed::Claude, &servers());
    let block = json!({"type": "tool_use", "id": "t1", "name": "mcp__files__read"});
    let call = decode(json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "again"}, block]}}));
    assert_eq!(call.events, [Event::Call { id: "t1".into(), origin: "files".into(), title: "read".into() }]);
    let block = json!({"type": "tool_result", "tool_use_id": "t1", "is_error": true});
    let result = decode(json!({"type": "user", "message": {"content": [block]}}));
    assert_eq!(result.events, [Event::Result { id: "t1".into(), is_error: true }]);
    assert!(decode(json!({"type": "result", "subtype": "error_max_turns", "is_error": true})).hit_cap);
    let models =
        json!({"small": {"inputTokens": 9, "contextWindow": 100}, "big": {"cacheReadInputTokens": 90, "contextWindow": 200}});
    let done = decode(json!({"type": "result", "usage": {"input_tokens": 1}, "modelUsage": models}));
    let [Event::Usage(usage)] = &done.events[..] else { panic!() };
    assert_eq!(usage.context_window, Some(200));
}
#[test]
fn cursor_repeats_itself_and_is_heard_once() {
    let message = json!({"content": [{"type": "text", "text": "Hi"}]});
    let live = one(Installed::Cursor, json!({"type": "assistant", "timestamp_ms": 1, "message": message}));
    assert_eq!(live.events, [text("Hi")]);
    assert!(one(Installed::Cursor, json!({"type": "assistant", "message": message})).events.is_empty());
    assert!(one(Installed::Cursor, json!({"type": "result", "subtype": "success", "result": "Hi"})).is_complete);
    let start = one(Installed::Cursor, json!({"type": "system", "subtype": "init", "session_id": "ses_cursor"}));
    assert_eq!(start.session.as_deref(), Some("ses_cursor"));
}
#[test]
fn open_codes_models_have_efforts_in_order() {
    let row = |provider: &str, id: &str, input: &[&str], variants: &[&str]| {
        let variants: Vec<Value> = variants.iter().map(|v| json!({"id": v})).collect();
        json!({"id": id, "providerID": provider, "capabilities": {"tools": true, "input": input}, "variants": variants})
    };
    let models = open_code_models(
        &json!({"data": [
            row("openai", "gpt-5", &["text", "image"], &["high", "low", "minimal"]),
            row("zai", "glm-4.6", &["text"], &[]),
            row("anthropic", "claude-sonnet-4-5", &["text", "image", "pdf"], &[])
        ]})
        .to_string(),
    );
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["anthropic/claude-sonnet-4-5", "openai/gpt-5", "zai/glm-4.6"]);
    let efforts: Vec<&str> = models[1].efforts.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(efforts, ["minimal", "low", "high"]);
    assert_eq!(models.iter().map(|m| m.accepts_images).collect::<Vec<_>>(), [true, true, false]);
    assert!(models.iter().all(|m| m.supports_tools));
    let silent = json!({"data": [{"id": "text", "providerID": "local", "capabilities": {"tools": false}}, {"id": "unknown", "providerID": "local"}]});
    assert!(open_code_models(&silent.to_string()).iter().all(|m| !m.supports_tools));
    assert!(open_code_models("Error: server failed to start").is_empty());
}
#[test]
fn each_command_lists_its_models() {
    let entry = |value: &str, resolved: &str, name: &str, about: &str| json!({"value": value, "resolvedModel": resolved, "displayName": name, "description": about, "supportedEffortLevels": ["low", "high"]});
    let models = [
        entry("default", "opus-x", "Default", "Opus 5.5 · Best"),
        entry("opus", "opus-x", "Opus", "Opus 5.5 · Best"),
        entry("opus[1m]", "opus-x", "Opus again", ""),
        entry("sonnet", "sonnet-x", "Claude Sonnet 5", "Fast"),
    ];
    let account = json!({"email": "a@example.com", "subscriptionType": "Claude max"});
    let answer = json!({"type": "control_response", "response": {"request_id": "ajar-models", "response": {"models": models, "account": account}}});
    let output = format!("starting…\n{answer}\n");
    let listed = claude_models(&output);
    let names: Vec<_> = listed.iter().map(|m| (m.id.as_str(), m.name.as_str())).collect();
    assert_eq!(names, [("opus", "Claude Opus 5.5"), ("sonnet", "Claude Sonnet 5")]);
    assert_eq!(listed[0].resolved(None).as_deref(), Some("high"));
    assert_eq!(claude_account(&output).unwrap().plan_title().as_deref(), Some("Max"));
    let title = json!({"type": "control_response", "response": {"request_id": TITLE_REQUEST, "response": {"title": "Cats"}}});
    assert_eq!(claude_title(&title.to_string()).as_deref(), Some("Cats"));

    let grok = "\u{1B}[1mDefault\u{1B}[0m\n * grok-4 (default)\n - grok-3\n - grok-3\n";
    assert_eq!(grok_models(grok).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["grok-4", "grok-3"]);
    assert!(grok_is_signed_in(grok) && !grok_is_signed_in("You are \u{1B}[31mNot authenticated"));
    let cursor = cursor_models("Available models\n composer-2.5 - Composer 2.5\n composer-2.5 - Twice\n");
    assert_eq!(cursor.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Composer 2.5"]);
    let codex = codex_models(&json!({"data": [{"model": "gpt", "isDefault": true, "defaultReasoningEffort": "high",
        "supportedReasoningEfforts": [{"reasoningEffort": "low"}, {"reasoningEffort": "high"}]}, {}]}));
    assert_eq!((codex.len(), codex[0].resolved(Some("missing")).as_deref()), (1, Some("high")));
}
#[test]
fn versions_and_sign_ins_are_read_from_whatever_surrounds_them() {
    assert_eq!(installed::version("codex-cli 0.142.0-alpha.2\n").as_deref(), Some("0.142.0-alpha.2"));
    assert_eq!(installed::version("2.1.0 (Claude Code)").as_deref(), Some("2.1.0"));
    assert_eq!(installed::version("none"), None);
    assert!(is_signed_in(r#"{"loggedIn": true}"#) && is_signed_in(r#"{"isAuthenticated":true}"#));
    assert!(!is_signed_in(r#"{"loggedIn": false}"#) && !is_signed_in("no"));
}

// ---- How they are started

#[test]
fn a_command_path_is_what_it_names_or_missing() {
    let at = |path: &str, all: bool| {
        let launch = Launch { command_path: path.into(), ..Launch::default() };
        launch.command("C:\\Users\\me", |p| all || p == "C:\\Users\\me\\bin\\codex.exe")
    };
    assert_eq!(at("", false), Command::Automatic);
    assert_eq!(at("~\\bin\\codex.exe", false), Command::At("C:\\Users\\me\\bin\\codex.exe".into()));
    assert_eq!(at("C:\\none\\codex.exe", false), Command::Missing("C:\\none\\codex.exe".into()));
    assert_eq!(at("codex", true), Command::Missing("codex".into()), "a bare name is no path");
}
#[test]
fn a_launch_never_takes_a_variable_we_set() {
    let own = [
        ("PATH", "/own/bin"),
        ("HTTPS_PROXY", "proxy"),
        ("NO_COLOR", "0"),
        ("OPENCODE_CONFIG_CONTENT", "{}"),
        ("AJAR_MCP_0_0", "stolen"),
        ("1BAD", "x"),
    ];
    let environment = own.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let launch = Launch { environment, ..Launch::default() };
    let names = |kind| launch.variables(kind).into_keys().collect::<Vec<_>>();
    assert_eq!(names(Installed::OpenCode), ["HTTPS_PROXY", "PATH"]);
    assert_eq!(names(Installed::Claude), ["HTTPS_PROXY", "OPENCODE_CONFIG_CONTENT", "PATH"]);
    for kind in Installed::ALL {
        assert!(kind.own_variables().iter().all(|(name, _)| kind.is_own_variable(name)));
    }
}

// ---- OpenCode's way to our tools

fn echo() -> Tool {
    Tool {
        name: "test__echo".into(),
        description: "Says it again".into(),
        parameters: json!({"type": "object"}),
        origin: "Test".into(),
        title: "Echo".into(),
    }
}
#[test]
fn open_code_may_use_our_tools_and_nothing_else() {
    let made = parsed(&open_code_configuration("ajar_1", "http://127.0.0.1:9/mcp", "secret", 2));
    let permissions = &made["agents"]["ajar"]["permissions"];
    assert_eq!(permissions[0], json!({"action": "*", "resource": "*", "effect": "deny"}));
    assert_eq!(permissions[2], json!({"action": "ajar_1_tool_1", "resource": "*", "effect": "allow"}));
    let server = &made["mcp"]["servers"]["ajar_1"];
    assert_eq!(server["headers"]["Authorization"], "Bearer secret");
    assert_eq!((&server["oauth"], &server["codemode"]), (&json!(false), &json!(false)));
    let bare = parsed(&open_code_without_tools());
    assert_eq!(bare["agents"]["ajar"]["permissions"].as_array().unwrap().len(), 1);
    assert!(bare["mcp"].is_null());
}
#[test]
fn the_bridge_lists_our_tools_and_passes_calls_on() {
    let mut calls = vec![];
    let mut ask = |body: Value| {
        bridge(&body, &[echo()], &mut |index, arguments| {
            calls.push((index, arguments.clone()));
            ("said".into(), false)
        })
    };
    let request = |method: &str, params: Value| json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params});
    let start = ask(request("initialize", json!({"protocolVersion": "2025-03-26"}))).unwrap();
    assert_eq!((&start["id"], &start["result"]["protocolVersion"]), (&json!(7), &json!("2025-03-26")));
    let newer = ask(request("initialize", json!({"protocolVersion": "2099-01-01"}))).unwrap();
    assert_eq!(newer["result"]["protocolVersion"], "2025-06-18");
    let list = ask(request("tools/list", json!({}))).unwrap();
    assert_eq!(list["result"]["tools"][0]["name"], "tool_0");
    assert_eq!(list["result"]["tools"][0]["description"], "Test: Echo\nSays it again");
    let said = ask(request("tools/call", json!({"name": "tool_0", "arguments": {"a": 1}}))).unwrap();
    assert_eq!(said["result"], json!({"content": [{"type": "text", "text": "said"}], "isError": false}));
    for wrong in [json!({"name": "tool_9"}), json!({"name": "tool_0", "arguments": 3})] {
        assert_eq!(ask(request("tools/call", wrong)).unwrap()["result"]["isError"], true);
    }
    assert_eq!(ask(request("other", json!({}))).unwrap()["error"]["code"], -32601);
    assert_eq!(ask(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})), None);
    assert_eq!(calls, [(0, json!({"a": 1}))]);
}
