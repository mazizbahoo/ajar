//! Providers: endpoints, request bodies, catalogs, keys and headers, with the original's cases.

use ajar_core::ai::brand::Brand;
use ajar_core::ai::discovery::{self, Footer, Model, State};
use ajar_core::ai::instructions::{compose, compose_preset, CHOICES, PREAMBLE};
use ajar_core::ai::policy::*;
use ajar_core::ai::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use ProviderKind::*;

fn cloud() -> Selection {
    Selection::installed(Installed::Codex, "gpt-5", None)
}
fn set(all: &[&str]) -> BTreeSet<String> {
    all.iter().map(|s| s.to_string()).collect()
}

// ---- Instructions

#[test]
fn a_blank_prompt_with_choices_off_sends_the_preamble_alone() {
    for prompt in ["", "   \n\t "] {
        assert_eq!(compose(prompt, true, false, Some(&cloud())).as_deref(), Some(PREAMBLE));
    }
}
#[test]
fn the_preamble_and_choices_go_before_the_trimmed_prompt() {
    let composed = compose("  Answer only in haiku.  ", true, true, Some(&cloud()));
    assert_eq!(composed, Some(format!("{PREAMBLE}\n\n{CHOICES}\n\nAnswer only in haiku.")));
}
#[test]
fn disabled_instructions_withhold_everything() {
    assert_eq!(compose("Answer only in haiku.", false, true, Some(&cloud())), None);
}
#[test]
fn the_model_on_this_pc_gets_no_instructions_and_no_preset() {
    let local = Selection::local("llama");
    assert_eq!(compose("Answer only in haiku.", true, true, Some(&local)), None);
    assert_eq!(compose_preset("Review for SEO.", true, true, Some(&local)), None);
}
#[test]
fn the_preamble_stays_within_its_budget() {
    assert!((PREAMBLE.chars().count() + CHOICES.chars().count()) < 1_800);
}
#[test]
fn a_presets_text_takes_the_prompts_place_and_rides_alone_with_the_prompt_off() {
    let with = compose_preset(" Review for SEO. ", true, false, Some(&cloud()));
    assert_eq!(with, Some(format!("{PREAMBLE}\n\nReview for SEO.")));
    let alone = compose_preset("Review for SEO.", false, true, Some(&cloud()));
    assert_eq!(alone.as_deref(), Some("Review for SEO."));
}

// ---- Documents

fn pdf() -> Document {
    Document { data: b"%PDF-1.4".to_vec(), mime: "application/pdf".into(), name: "report.pdf".into() }
}
fn document_turn() -> Request {
    let image = Image { data: vec![0x89, 0x50], mime: "image/png".into() };
    Request::new(vec![Message {
        images: vec![image],
        documents: vec![pdf()],
        ..Message::new(Role::User, "summarise")
    }])
}
fn kinds(parts: &Value) -> Vec<&str> {
    parts.as_array().unwrap().iter().filter_map(|p| p["type"].as_str()).collect()
}
#[test]
fn anthropic_takes_the_image_then_the_document_with_the_text_last() {
    let body = body::make(&document_turn(), &HttpRoute::new(Anthropic, "https://api.anthropic.com", "claude"));
    let parts = &body["messages"][0]["content"];
    assert_eq!(kinds(parts), ["image", "document", "text"]);
    assert_eq!(parts[1]["source"]["type"], "base64");
    assert_eq!(parts[1]["source"]["media_type"], "application/pdf");
    assert!(!parts[1]["source"]["data"].as_str().unwrap().contains('\n'));
}
#[test]
fn openai_keeps_its_text_first_and_appends_the_document_as_a_file() {
    let route = HttpRoute::new(Compatible, "https://api.openai.com/v1", "gpt");
    let body = body::make(&document_turn(), &route);
    let parts = &body["messages"][0]["content"];
    assert_eq!(kinds(parts), ["text", "image_url", "file"]);
    assert_eq!(parts[2]["file"]["filename"], "report.pdf");
    assert!(parts[2]["file"]["file_data"].as_str().unwrap().starts_with("data:application/pdf;base64,"));
    let alone = Request::new(vec![Message { documents: vec![pdf()], ..Message::new(Role::User, "") }]);
    assert_eq!(body::make(&alone, &route)["messages"][0]["content"].as_array().unwrap().len(), 1);
}

// ---- Brands

#[test]
fn a_model_id_resolves_to_its_brand() {
    let cases = [
        ("openai/gpt-oss-20b", Some(Brand::OpenAi)),
        ("o4-mini", Some(Brand::OpenAi)),
        ("o3", Some(Brand::OpenAi)),
        ("anthropic/claude-sonnet-4", Some(Brand::Claude)),
        ("google/gemma-3-27b-it", Some(Brand::Gemini)),
        ("x-ai/grok-4", Some(Brand::X)),
        ("deepseek/deepseek-r1", Some(Brand::DeepSeek)),
        ("qwen/qwq-32b", Some(Brand::Qwen)),
        ("mistralai/codestral-2501", Some(Brand::Mistral)),
        ("meta-llama/llama-3.3-70b", Some(Brand::Meta)),
        ("moonshotai/kimi-k2", Some(Brand::Kimi)),
        ("minimax/minimax-m1", Some(Brand::MiniMax)),
        ("perplexity/sonar-pro", Some(Brand::Perplexity)),
        ("z-ai/glm-4.5", Some(Brand::Zai)),
        ("openrouter/auto", Some(Brand::OpenRouter)),
        ("cohere/command-r", None),
        ("o10", None),
    ];
    for (model, brand) in cases {
        assert_eq!(Brand::of_model(model), brand, "{model}");
    }
    assert_eq!(Brand::of(Anthropic, "whatever"), Some(Brand::Claude));
    assert_eq!(Brand::of(Compatible, "deepseek-chat"), Some(Brand::DeepSeek));
}

// ---- Web search and capabilities

#[test]
fn web_search_stays_on_the_vendors_own_endpoint() {
    let cases = [
        (OpenAi, None, true),
        (Anthropic, None, true),
        (OpenRouter, None, true),
        (OpenAi, Some("https://gateway.example/v1"), false),
        (Anthropic, Some("https://gateway.example/anthropic"), false),
        (Gemini, None, false),
        (Compatible, None, false),
    ];
    for (provider, base, searches) in cases {
        let connection = Connection::new(provider).at(base.unwrap_or(provider.default_base_url())).with(&["m"]);
        assert_eq!(connection.capabilities("m").web_search, searches, "{provider:?} {base:?}");
    }
}
fn tool() -> Tool {
    Tool {
        name: "fs__read".into(),
        description: "Reads a file.".into(),
        parameters: json!({ "type": "object" }),
        origin: "Files".into(),
        title: "read".into(),
    }
}
#[test]
fn anthropics_search_rides_beside_the_tools_as_its_server_tool() {
    let route = HttpRoute::new(Anthropic, Anthropic.default_base_url(), "claude");
    let plain = Request::new(vec![Message::new(Role::User, "news")]);
    assert!(body::make(&plain, &route).get("tools").is_none());
    let tools = body::make(&Request { web_search: true, tools: vec![tool()], ..plain }, &route)["tools"].clone();
    assert_eq!(tools[0]["name"], "fs__read");
    assert_eq!(tools[1]["name"], "web_search");
    assert_eq!(tools[1]["type"], "web_search_20250305");
}
#[test]
fn only_a_route_that_can_run_a_tool_is_offered_one() {
    assert!(Connection::new(Anthropic).with(&["claude"]).capabilities("claude").tools);
    assert!(!Capabilities::LOCAL.tools && !Capabilities::NONE.tools);
    assert!(Capabilities::CODEX.tools && Capabilities::CLAUDE_COMMAND.tools);
    for kind in [Installed::Codex, Installed::Claude] {
        assert!(Selection::installed(kind, "m", None).runs_its_own_tools());
    }
    for kind in [Installed::Grok, Installed::Cursor, Installed::OpenCode] {
        assert!(!Selection::installed(kind, "m", None).runs_its_own_tools());
    }
    assert!(!Selection::local("m").runs_its_own_tools());
    assert!(!Selection::api(uuid::Uuid::new_v4(), "m", None).runs_its_own_tools());
    assert!(Request::new(vec![]).tools.is_empty());
}

// ---- Turns with tools

fn tool_turn() -> Request {
    let call = ToolCall::new("c1", "fs__read", r#"{"path":"/tmp"}"#);
    Request {
        tools: vec![tool()],
        ..Request::new(vec![
            Message::new(Role::User, "read it"),
            Message { calls: vec![call], ..Message::new(Role::Assistant, "") },
            Message::result(ToolResult { call_id: "c1".into(), content: "hi".into(), is_error: false }),
            Message::result(ToolResult::failure("c2", "no")),
        ])
    }
}
#[test]
fn openai_wraps_tools_as_functions_and_addresses_each_result_to_its_call() {
    let body = body::make(&tool_turn(), &HttpRoute::new(Compatible, "https://api.openai.com/v1", "gpt-5"));
    assert_eq!(body["tools"][0]["type"], "function");
    assert!(body["tools"][0]["function"]["parameters"].is_object());
    let messages = body["messages"].as_array().unwrap();
    let assistant = messages.iter().find(|m| m.get("tool_calls").is_some()).unwrap();
    assert_eq!(assistant["tool_calls"][0]["id"], "c1");
    let results: Vec<_> = messages.iter().filter(|m| m["role"] == "tool").collect();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["tool_call_id"], "c1");
}
#[test]
fn anthropic_takes_calls_as_blocks_and_a_run_of_results_as_one_turn() {
    let body = body::make(&tool_turn(), &HttpRoute::new(Anthropic, "https://api.anthropic.com", "claude"));
    assert!(body["tools"][0].get("input_schema").is_some());
    assert!(body["tools"][0].get("type").is_none());
    let messages = body["messages"].as_array().unwrap();
    let used = &messages.iter().find(|m| m["role"] == "assistant").unwrap()["content"][0];
    assert_eq!(used["type"], "tool_use");
    assert_eq!(used["input"]["path"], "/tmp");
    let last = messages.last().unwrap();
    assert_eq!(last["role"], "user");
    assert_eq!(last["content"].as_array().unwrap().len(), 2);
    assert_eq!(last["content"][1]["is_error"], true);
}
#[test]
fn a_turn_without_tools_sends_no_tools_key() {
    let turn = Request::new(vec![Message::new(Role::User, "hi")]);
    let body = body::make(&turn, &HttpRoute::new(OpenAi, "https://api.openai.com/v1", "gpt-5"));
    assert!(body.get("tools").is_none());
}

// ---- Reasoning effort

const GATEWAY: &str = "https://gateway.example/v1";

fn made(route: HttpRoute) -> Value {
    body::make(&Request::new(vec![Message::new(Role::User, "hi")]), &route)
}
fn vendor(provider: ProviderKind, effort: &str) -> Value {
    let route = HttpRoute::new(provider, provider.default_base_url(), "m");
    made(HttpRoute { effort: Some(effort.into()), ..route })
}
fn gateway() -> Connection {
    let mut connection = Connection::new(OpenAi).at(GATEWAY).with(&["m"]);
    connection.declare_levels(&["low", "high"], "m");
    connection
}
fn router() -> Connection {
    let options = ReasoningOptions::new(&["high", "low"], Some("high"));
    Connection {
        reasoning_options: Some(BTreeMap::from([("m".into(), options)])),
        ..Connection::new(OpenRouter).with(&["m"])
    }
}
#[test]
fn a_gateway_offers_default_and_none_with_reasoning_left_on() {
    let options = Connection::new(OpenAi).at(GATEWAY).options_for("m").unwrap();
    assert_eq!(options.efforts, ["default", "none"]);
    assert_eq!(options.resolved(None).as_deref(), Some("default"));
    assert_eq!(Connection::new(OpenAi).options_for("m"), None);
    assert_eq!(Connection::new(Anthropic).at("https://gateway.example").options_for("m"), None);
    assert_eq!(router().at("https://gateway.example").options_for("m").unwrap().efforts, ["high", "low"]);
}
#[test]
fn a_gateways_none_turns_thinking_off_with_no_effort_beside_it() {
    let route = HttpRoute::new(OpenAi, GATEWAY, "m");
    assert!(made(route.clone()).get("thinking").is_none());
    let body = made(HttpRoute { effort: Some("none".into()), disables_thinking: true, ..route.clone() });
    assert_eq!(body["thinking"]["type"], "disabled");
    assert!(body.get("reasoning_effort").is_none());
    let low = made(HttpRoute { effort: Some("low".into()), ..route.clone() });
    assert_eq!(low["reasoning_effort"], "low");
    assert!(low.get("reasoning").is_none());
    let default = made(HttpRoute { effort: Some("default".into()), ..route });
    assert!(default.get("reasoning_effort").is_none());
}
#[test]
fn declared_levels_sit_in_order_between_default_and_none() {
    let mut declared = Connection::new(OpenAi).at(GATEWAY).with(&["m"]);
    declared.declare_levels(&["high", "low", "bogus"], "m");
    let options = declared.options_for("m").unwrap();
    assert_eq!(options.efforts, ["default", "low", "high", "none"]);
    assert_eq!(options.resolved(None).as_deref(), Some("default"));
    assert_eq!(declared.declared_levels("m"), set(&["low", "high"]));
    declared.declare_levels::<&str>(&[], "m");
    assert_eq!(declared.options_for("m").unwrap().efforts, ["default", "none"]);
}
#[test]
fn a_declared_level_never_outlives_its_destination() {
    let mut own = gateway();
    assert_eq!(own.offered_effort(Some("high"), "m").as_deref(), Some("high"));
    assert_eq!(own.offered_effort(None, "m"), None);
    own.declare_levels(&["low"], "m");
    assert_eq!(own.offered_effort(Some("high"), "m"), None);
    own.base_url = OpenAi.default_base_url().into();
    own.drop_declared_levels();
    assert_eq!(own.options_for("m"), None);
    assert_eq!(own.offered_effort(Some("low"), "m"), None);
    assert!(own.takes_declared_levels());
    assert_eq!(router().offered_effort(Some("high"), "m").as_deref(), Some("high"));
    assert_eq!(router().offered_effort(Some("xhigh"), "m"), None);
    assert_eq!(Connection::new(OpenAi).offered_effort(Some("high"), "m"), None);
    let mut moved = gateway();
    moved.drop_declared_levels();
    assert_eq!(moved.reasoning_options, None);
    let mut kept = router();
    kept.drop_declared_levels();
    assert_eq!(kept.reasoning_options, router().reasoning_options);
    assert!(gateway().takes_declared_levels());
    assert!(!Connection::new(OpenRouter).at("https://proxy.example/v1").takes_declared_levels());
}
#[test]
fn a_vendor_offers_only_the_levels_it_defines() {
    let cases: [(_, &[&str], &[&str]); 3] = [
        (OpenAi, &["max", "none", "low", "xhigh", "bogus"], &["default", "low", "xhigh", "max", "none"]),
        (Anthropic, &["minimal", "none", "low", "max"], &["default", "low", "max"]),
        (Gemini, &["xhigh", "high", "none"], &["default", "high", "none"]),
    ];
    for (provider, declared, offered) in cases {
        let mut connection = Connection::new(provider).with(&["m"]);
        connection.declare_levels(declared, "m");
        assert_eq!(connection.options_for("m").unwrap().efforts, offered);
        if provider == Gemini {
            assert_eq!(connection.offered_effort(Some("none"), "m").as_deref(), Some("none"));
        }
    }
}
#[test]
fn every_vendor_gets_the_effort_in_its_own_field() {
    assert_eq!(vendor(OpenAi, "high")["reasoning"]["effort"], "high");
    assert_eq!(vendor(Anthropic, "max")["output_config"]["effort"], "max");
    assert_eq!(vendor(OpenRouter, "low")["reasoning"]["effort"], "low");
    assert_eq!(vendor(Gemini, "none")["reasoning_effort"], "none");
    assert!(vendor(Gemini, "none").get("thinking").is_none());
    for (provider, field) in [(OpenAi, "reasoning"), (Anthropic, "output_config"), (Gemini, "reasoning_effort")] {
        assert!(vendor(provider, "default").get(field).is_none());
    }
}
const ANTHROPIC_CATALOG: &[u8] = br#"{"data":[
    {"id":"claude-a","display_name":"Claude A","max_tokens":128000,"capabilities":{
        "effort":{"supported":true,"max":{"supported":true},"low":{"supported":true},"xhigh":{"supported":false}}}},
    {"id":"claude-b","capabilities":{"effort":{"supported":false}}}]}"#;
#[test]
fn anthropics_catalog_names_each_models_efforts_and_ceiling() {
    let models = discovery::decode(ANTHROPIC_CATALOG, false).unwrap();
    assert_eq!(models[0].reasoning_options.as_ref().unwrap().efforts, ["low", "max"]);
    assert!(models[1].reasoning_options.as_ref().unwrap().efforts.is_empty());
    assert_eq!([models[0].max_output_tokens, models[1].max_output_tokens], [Some(128_000), None]);
}
#[test]
fn adopting_a_catalog_fills_what_was_never_declared() {
    let mut models = discovery::decode(ANTHROPIC_CATALOG, false).unwrap();
    models.push(Model {
        reasoning_options: Some(ReasoningOptions::new(&["low"], None)),
        ..Model::new("claude-c", "C")
    });
    let mut saved = Connection::new(Anthropic).with(&["claude-a", "claude-b", "claude-c"]);
    saved.declare_levels(&["high"], "claude-c");
    saved.adopt(&models);
    assert_eq!(saved.declared_levels("claude-a"), set(&["low", "max"]));
    assert!(!saved.reasoning_options.as_ref().unwrap().contains_key("claude-b"));
    assert_eq!(saved.declared_levels("claude-c"), set(&["high"]));
    assert_eq!(saved.output_limits, Some(BTreeMap::from([("claude-a".into(), 128_000)])));
}
#[test]
fn a_known_claude_model_may_answer_up_to_its_ceiling() {
    let route = HttpRoute::new(Anthropic, Anthropic.default_base_url(), "claude-a");
    assert_eq!(made(HttpRoute { max_output_tokens: Some(128_000), ..route.clone() })["max_tokens"], 128_000);
    assert_eq!(made(route)["max_tokens"], DEFAULT_MAX_OUTPUT_TOKENS);
}

// ---- Endpoints

#[test]
fn each_preset_resolves_its_documented_endpoint() {
    for (provider, endpoint) in [
        (OpenAi, "https://api.openai.com/v1/responses"),
        (Anthropic, "https://api.anthropic.com/v1/messages"),
        (Gemini, "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"),
        (OpenRouter, "https://openrouter.ai/api/v1/chat/completions"),
        (Compatible, "https://api.openai.com/v1/chat/completions"),
    ] {
        assert_eq!(HttpRoute::new(provider, provider.default_base_url(), "m").endpoint(), endpoint);
    }
    let full = "https://example.com/chat/completions";
    assert_eq!(HttpRoute::new(Compatible, full, "m").endpoint(), full);
}
#[test]
fn official_openai_addresses_resolve_to_responses() {
    for path in ["/v1", "/v1/", "/v1/chat/completions", "/v1/responses", "/v1/responses/"] {
        let base = format!("https://api.openai.com{path}");
        let route = HttpRoute::new(OpenAi, &base, "any");
        assert_eq!(route.shape(), Shape::Responses);
        assert_eq!(route.endpoint(), "https://api.openai.com/v1/responses", "{path}");
        assert!(!Connection::new(OpenAi).at(&base).takes_thinking_field());
    }
    for (provider, base) in [
        (OpenAi, "https://gateway.example/v1"),
        (OpenAi, "https://api.openai.com.example/v1"),
        (Compatible, "https://api.openai.com/v1"),
        (Gemini, Gemini.default_base_url()),
        (OpenRouter, OpenRouter.default_base_url()),
    ] {
        let route = HttpRoute::new(provider, base, "m");
        assert_eq!(route.shape(), Shape::Chat);
        assert!(route.endpoint().ends_with("/chat/completions"));
    }
}

// ---- Asking for models

fn asked(provider: ProviderKind, base: &str, key: &str, headers: &[(&str, &str)]) -> discovery::Query {
    let own = headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    discovery::query(provider, base, key, "Ajar", &own)
}
#[test]
fn each_provider_is_asked_at_its_catalogs_address() {
    for (provider, endpoint) in [
        (OpenAi, "https://api.openai.com/v1/models"),
        (Anthropic, "https://api.anthropic.com/v1/models?limit=1000"),
        (Gemini, "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000"),
        (OpenRouter, "https://openrouter.ai/api/v1/models/user"),
        (Compatible, "https://api.openai.com/v1/models"),
    ] {
        assert_eq!(asked(provider, provider.default_base_url(), "secret", &[]).url, endpoint);
    }
    assert_eq!(asked(Compatible, "http://localhost:11434/", "", &[]).url, "http://localhost:11434/models");
    assert_eq!(asked(OpenAi, "https://api.openai.com/v1/responses", "", &[]).url, "https://api.openai.com/v1/models");
}
#[test]
fn asking_signs_in_the_way_each_vendor_expects() {
    for (provider, header, value) in [
        (Anthropic, "x-api-key", "secret"),
        (Gemini, "x-goog-api-key", "secret"),
        (OpenAi, "Authorization", "Bearer secret"),
    ] {
        let query = asked(provider, provider.default_base_url(), "secret", &[]);
        assert_eq!(query.headers.get(header).map(String::as_str), Some(value));
    }
}
#[test]
fn own_headers_replace_a_default_and_an_empty_key_sends_none() {
    let own = [("Anthropic-Version", "2024-01-01"), ("X-Tenant", "acme")];
    let headers = asked(Anthropic, "https://gateway.example.com", "", &own).headers;
    assert!(!headers.contains_key("x-api-key") && !headers.contains_key("anthropic-version"));
    assert_eq!(headers["Anthropic-Version"], "2024-01-01");
    assert_eq!(headers["X-Tenant"], "acme");
}
fn rows(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}
#[test]
fn header_rows_are_trimmed_and_blank_ones_dropped() {
    let headers = check_headers(&rows(&[(" X-Tenant ", " acme\n"), ("", " "), ("Authorization", "Bearer\ttoken")]));
    let expected = rows(&[("X-Tenant", "acme"), ("Authorization", "Bearer\ttoken")]).into_iter().collect();
    assert_eq!(headers, Ok(expected));
    for bad in [
        rows(&[("", "value")]),
        rows(&[("X Tenant", "acme")]),
        rows(&[("X-Tenant", "a"), ("x-tenant", "b")]),
        rows(&[("X-Tenant", "a\r\nX-Injected: b")]),
    ] {
        assert!(check_headers(&bad).is_err(), "{bad:?}");
    }
}

// ---- Catalogs

const CATALOG: &[u8] = br#"{"data":[{"id":"model-a"},
    {"id":"model-b","name":"Model B","architecture":{"input_modalities":["text","image"]},
     "reasoning":{"supported_efforts":["high","medium","low"],"default_effort":"medium"}},{"id":"model-a"}]}"#;
#[test]
fn lists_are_named_and_deduplicated() {
    let models = discovery::decode(CATALOG, false).unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(models[0], Model::new("model-a", "model-a"));
    assert_eq!(models[1].name, "Model B");
    assert_eq!([models[0].accepts_images(), models[1].accepts_images()], [None, Some(true)]);
    assert_eq!(models[1].reasoning_options.as_ref().unwrap().resolved(None).as_deref(), Some("medium"));
}
#[test]
fn a_reasoning_field_of_another_kind_is_ignored() {
    let models = discovery::decode(
        br#"{"data":[{"id":"model-c","name":"Model C","reasoning":true,
            "architecture":{"input_modalities":["text","image"]}},{"id":"model-d","reasoning":"high"},
            {"id":"model-e","reasoning":{"supported_efforts":["low"],"default_effort":"low"}}]}"#,
        false,
    )
    .unwrap();
    assert_eq!(models[0].reasoning_options, None);
    assert_eq!(models[0].accepts_images(), Some(true));
    assert_eq!(models[1], Model::new("model-d", "model-d"));
    assert_eq!(models[2].reasoning_options, Some(ReasoningOptions::new(&["low"], Some("low"))));
}
#[test]
fn openrouter_gates_images_by_its_catalog() {
    let router = Connection { vision_models: vec!["b".into()], ..Connection::new(OpenRouter).with(&["a", "b"]) };
    assert!(!router.capabilities("a").images && router.capabilities("b").images);
    assert!(router.capabilities("a").web_search);
    let direct = Connection::new(Gemini).with(&["a"]).capabilities("a");
    assert!(direct.images && !direct.web_search);
}
#[test]
fn gemini_keeps_its_writing_models_without_their_prefix() {
    let models = discovery::decode(
        br#"{"models":[{"name":"models/genie-4"},
            {"name":"models/gemini-chat","displayName":"Gemini Chat","supportedGenerationMethods":["generateContent"]},
            {"name":"models/unknown","supportedGenerationMethods":null},
            {"name":"models/gemini-embed","supportedGenerationMethods":["embedContent"]}]}"#,
        true,
    );
    assert_eq!(models, Ok(vec![Model::new("gemini-chat", "Gemini Chat")]));
}

// ---- Searching models

fn searchable() -> Vec<Model> {
    [
        ("openai/gpt-small", "GPT Small"),
        ("anthropic/claude", "Claude"),
        ("openai/gpt-large", "GPT Large"),
        ("google/gemini", "Gemini"),
    ]
    .map(|(id, name)| Model::new(id, name))
    .to_vec()
}
fn found(query: &str, excluding: &[&str]) -> discovery::Found {
    discovery::search(&searchable(), query, &set(excluding))
}
fn ids(found: &discovery::Found) -> Vec<&str> {
    found.matches.iter().map(|m| m.id.as_str()).collect()
}
#[test]
fn the_footer_counts_matches_and_what_is_left() {
    let state = State::Loaded(searchable());
    let selected = set(&["openai/gpt-small", "manual-id"]);
    let footer = |query: &str, excluding: &BTreeSet<String>| state.present(query, excluding).1;
    assert_eq!(footer("  ", &selected), Some(Footer::Available(3)));
    assert_eq!(footer("gpt", &selected), Some(Footer::Filtered(1, 3)));
    assert_eq!(footer("other", &selected), Some(Footer::Filtered(0, 3)));
    let mut all: BTreeSet<String> = searchable().into_iter().map(|m| m.id).collect();
    assert_eq!(footer("", &all), Some(Footer::AllAdded));
    assert_eq!(footer("alias", &all), Some(Footer::AllAdded));
    assert!(!state.allows_manual_entry());
    all.remove("google/gemini");
    assert_eq!(footer("", &all), Some(Footer::Available(1)));
}
#[test]
fn a_hint_to_type_an_id_appears_only_with_the_field() {
    let failed = |allows| State::Failed { message: "No".into(), allows_manual_entry: allows };
    for (state, allowed) in [
        (State::WaitingForKey, false),
        (State::Loading, false),
        (failed(false), false),
        (failed(true), true),
        (State::Loaded(vec![]), true),
    ] {
        let (found, footer) = state.present("gpt", &BTreeSet::new());
        assert_eq!(state.allows_manual_entry(), allowed);
        assert!(found.is_none());
        assert_eq!(footer, allowed.then_some(Footer::ManualEntry));
    }
}
#[test]
fn browsing_and_search_include_every_unselected_match() {
    let models: Vec<Model> = (0..53).map(|i| Model::new(&format!("gemini-{i}"), "Gemini")).collect();
    let rest: Vec<Model> = models.iter().filter(|m| m.id != "gemini-1").cloned().collect();
    for query in ["", "  ", "gemini"] {
        let found = discovery::search(&models, query, &set(&["gemini-1"]));
        assert_eq!(found.available, 52);
        assert_eq!(found.matches, rest);
    }
}
#[test]
fn search_ranks_an_exact_name_first_and_keeps_the_providers_order() {
    assert_eq!(ids(&found("openai", &[])), ["openai/gpt-small", "openai/gpt-large"]);
    assert_eq!(ids(&found("GPT Large", &[]))[0], "openai/gpt-large");
    let left = found(" gpt ", &["openai/gpt-small", "manual-id"]);
    assert_eq!((left.available, left.query.as_str()), (3, "gpt"));
    assert_eq!(ids(&left), ["openai/gpt-large"]);
}
#[test]
fn an_exact_id_or_name_names_its_model() {
    let models = [Model::new("gpt-5.4-mini", "GPT-5.4 Mini"), Model::new("claude-sonnet-4-20250514", "Claude Sonnet 4")];
    let id = |query| discovery::exact(&models, query).map(|m| m.id.as_str());
    assert_eq!(id(" GPT-5.4-MINI "), Some("gpt-5.4-mini"));
    assert_eq!(id("claude sonnet 4"), Some("claude-sonnet-4-20250514"));
    assert_eq!(id("gpt-5"), None);
    assert_eq!(id("  "), None);
    let aliased = [Model::new("gateway-default", "gpt-5"), Model::new("gpt-5", "GPT-5")];
    assert_eq!(discovery::exact(&aliased, "gpt-5").unwrap().id, "gpt-5");
}

// ---- Addresses and keys

#[test]
fn only_https_or_this_pc_is_an_address() {
    for good in ["https://example.com/v1", "http://localhost:11434/v1", "http://127.0.0.1:1234/v1", "http://[::1]:1/v1"] {
        assert!(check_address(good).is_ok(), "{good}");
    }
    for bad in ["http://example.com/v1", "not a url", "ftp://localhost/v1", "file:///etc/hosts"] {
        assert!(check_address(bad).is_err(), "{bad}");
    }
}
#[test]
fn a_new_provider_or_address_is_a_new_destination() {
    let saved = Connection::new(OpenAi);
    let renamed = Connection { name: "Work key".into(), models: vec!["m".into()], ..saved.clone() };
    assert!(same_destination(&saved, &saved) && same_destination(&renamed, &saved));
    assert!(!same_destination(&Connection { provider: Anthropic, ..saved.clone() }, &saved));
    assert!(!same_destination(&saved.clone().at("https://gateway.example.com/v1"), &saved));
}
#[test]
fn saving_a_connection_decides_its_key() {
    let remote = Connection::new(OpenAi);
    let local = remote.clone().at("http://localhost:11434/v1");
    let moved = remote.clone().at("https://gateway.example.com/v1");
    let retarget = KeyOutcome::Reject(
        "Enter an API key for this endpoint — the saved key stays with the old one.".into(),
    );
    let missing = KeyOutcome::Reject("Enter an API key for this remote provider.".into());
    let store = KeyOutcome::Store("sk-new".into());
    let old = Some(&remote);
    for (entered, connection, saved, has_key, has_headers, expected) in [
        ("  sk-new \n", &remote, None, false, false, store.clone()),
        ("sk-new", &moved, old, true, false, store),
        (" ", &moved, old, true, false, retarget),
        ("", &local, old, true, false, KeyOutcome::Remove),
        ("", &remote, None, false, false, missing.clone()),
        ("", &local, None, false, false, KeyOutcome::Keep),
        ("", &remote, old, true, false, KeyOutcome::Keep),
        ("", &moved, old, false, false, missing),
        ("", &remote, None, false, true, KeyOutcome::Keep),
        ("", &moved, old, true, true, KeyOutcome::Remove),
    ] {
        assert_eq!(resolve_key(entered, connection, saved, has_key, has_headers), expected);
    }
}

// ---- Selections

#[test]
fn a_selection_survives_being_written_down() {
    let id = uuid::Uuid::new_v4();
    let all = [
        Selection::local("llama3.2"),
        cloud(),
        Selection::installed(Installed::OpenCode, "zai/glm", Some("high")),
        Selection::api(id, "m", Some("low")),
    ];
    for selection in all {
        let written = serde_json::to_string(&selection).unwrap();
        assert_eq!(serde_json::from_str::<Selection>(&written).unwrap(), selection);
        assert_eq!(Source::parse(&selection.source.key()), Some(selection.source));
    }
    let legacy: Selection = serde_json::from_str(r#"{"chatGPT":{"model":"gpt-5","effort":"high"}}"#).unwrap();
    assert_eq!(legacy, Selection::installed(Installed::Codex, "gpt-5", Some("high")));
    assert!(Selection::local("m").is_on_device() && !cloud().is_on_device());
}

// ---- Conversations

#[test]
fn opening_decides_from_the_idle_time() {
    let now = 1_000_000.0 + 400.0 * DAY;
    for (opens, after, idle, expected) in [
        (OpensTo::New, NewChatAfter::Never, Some(0.0), false),
        (OpensTo::Recent, NewChatAfter::Never, Some(400.0 * DAY), true),
        (OpensTo::Recent, NewChatAfter::FiveMinutes, None, false),
        (OpensTo::Recent, NewChatAfter::FiveMinutes, Some(299.0), true),
        (OpensTo::Recent, NewChatAfter::FiveMinutes, Some(301.0), false),
        (OpensTo::Recent, NewChatAfter::FiveMinutes, Some(300.0), false),
        (OpensTo::Recent, NewChatAfter::TwoMinutes, Some(-3_600.0), true),
    ] {
        assert_eq!(resumes(opens, after, idle.map(|i| now - i), now), expected);
    }
}
#[test]
fn a_weeks_cutoff_is_seven_days_back() {
    assert_eq!(Retention::Week.cutoff(1_000_000.0), Some(1_000_000.0 - 7.0 * DAY));
    assert_eq!(Retention::default().cutoff(1.0), None);
    assert!(Retention::ALL.iter().all(|r| !r.title().is_empty()));
    assert!(NewChatAfter::ALL.iter().all(|a| a.raw() != 0));
    assert_eq!(ToolRounds::Unlimited.limit(), None);
    assert_eq!(ToolRounds::Fifty.limit(), Some(50));
    assert_eq!([ToolRounds::parse(7), ToolRounds::parse(0)], [None, None]);
}
#[test]
fn gemini_signatures_go_back_unchanged() {
    let signed = ToolCall { thought_signature: Some("sig==".into()), ..ToolCall::new("c1", "exa__search", "{}") };
    let calls = vec![signed, ToolCall::new("c2", "exa__fetch", "{}")];
    let turn = Request::new(vec![
        Message::new(Role::User, "search"),
        Message { calls, ..Message::new(Role::Assistant, "") },
    ]);
    let body = body::make(&turn, &HttpRoute::new(Gemini, Gemini.default_base_url(), "gemini-3.5-flash-lite"));
    let calls = &body["messages"][1]["tool_calls"];
    assert_eq!(calls[0]["extra_content"]["google"]["thought_signature"], "sig==");
    assert!(calls[1].get("extra_content").is_none());
}
#[test]
fn responses_keep_instructions_and_native_attachment_parts() {
    let route = HttpRoute::new(OpenAi, OpenAi.default_base_url(), "m");
    let mut turn = document_turn();
    turn.messages.push(Message::new(Role::Assistant, "Earlier answer"));
    turn.instructions = Some("Answer briefly".into());
    turn.tools = vec![tool()];
    let body = body::make(&turn, &route);
    assert_eq!((&body["store"], &body["stream"]), (&json!(false), &json!(true)));
    assert_eq!(body["instructions"], "Answer briefly");
    for absent in ["messages", "reasoning_effort", "reasoning"] {
        assert!(body.get(absent).is_none());
    }
    let parts = &body["input"][0]["content"];
    assert_eq!(kinds(parts), ["input_text", "input_image", "input_file"]);
    assert_eq!(parts[1]["image_url"], turn.messages[0].images[0].data_url());
    assert_eq!(parts[2]["filename"], "report.pdf");
    assert_eq!(parts[2]["file_data"], pdf().data_url());
    assert_eq!(body["input"][1]["content"], "Earlier answer");
    assert_eq!(body["tools"][0]["strict"], false);
    assert_eq!(body["tools"][0]["parameters"], tool().parameters);
    let both = body::make(&Request { web_search: true, tools: vec![tool()], ..Request::new(vec![]) }, &route);
    assert_eq!(kinds(&both["tools"]), ["function", "web_search"]);
    let bare = body::make(&Request::new(vec![]), &route);
    assert!(bare.get("tools").is_none() && bare.get("instructions").is_none());
}
