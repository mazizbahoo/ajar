//! What providers send back: events, refusals, tool calls and the loop around them, with the original's cases.

use ajar_core::ai::rounds::Loop;
use ajar_core::ai::stream::{Decoder, SseParser};
use ajar_core::ai::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use Event::{CallRequested, Finished, Reasoning, ResponseOutput, Searched, Searching, Text, Thinking};

fn decode_all(shape: Shape, data: &[u8], slice: usize) -> Vec<Event> {
    let mut decoder = Decoder::new(shape, vec![]);
    let mut events: Vec<Event> = data.chunks(slice.max(1)).flat_map(|c| decoder.feed(c).unwrap()).collect();
    events.extend(decoder.finish().unwrap());
    events
}
fn frames(payloads: &[&str]) -> Vec<u8> {
    payloads.iter().map(|p| format!("data: {p}\n\n")).collect::<String>().into_bytes()
}
fn sse(all: &[Value]) -> Vec<u8> {
    frames(&all.iter().map(|v| v.to_string()).collect::<Vec<_>>().iter().map(String::as_str).collect::<Vec<_>>())
}
fn said(text: &str) -> Event {
    Text(text.into())
}
fn thought(text: &str) -> Event {
    Reasoning(text.into())
}
fn used(input: u64, output: u64) -> Usage {
    Usage { input_tokens: Some(input), output_tokens: Some(output), ..Default::default() }
}
fn answer(events: &[Event]) -> String {
    events.iter().filter_map(|e| if let Text(t) = e { Some(t.as_str()) } else { None }).collect()
}
fn reasoning(events: &[Event]) -> String {
    events.iter().filter_map(|e| if let Reasoning(t) = e { Some(t.as_str()) } else { None }).collect()
}
fn content(fragments: &[&str], done: bool) -> Vec<Event> {
    let mut data = sse(&fragments.iter().map(|f| json!({"choices":[{"delta":{"content":f}}]})).collect::<Vec<_>>());
    if done {
        data.extend(frames(&["[DONE]"]));
    }
    decode_all(Shape::Chat, &data, data.len())
}

// ---- Frames

#[test]
fn frames_survive_splits_and_the_last_comes_at_the_end() {
    let mut parser = SseParser::default();
    assert!(parser.feed(b"data: hel").is_empty());
    assert_eq!(parser.feed(b"lo\n\ndata: world\r\n\r\n"), ["hello", "world"]);
    assert!(parser.feed(b": keepalive\n\ndata: final").is_empty());
    assert_eq!(parser.finish(), ["final"]);
}
#[test]
fn compatible_streams_decode_reasoning_text_usage_and_the_end() {
    let data = frames(&[
        r#"{"choices":[{"delta":{"reasoning":"working"}}]}"#,
        r#"{"choices":[{"delta":{"content":"Hello"}}]}"#,
        r#"{"choices":[],"usage":{"prompt_tokens":3,"completion_tokens":2}}"#,
        "[DONE]",
    ]);
    let expected = vec![Thinking, thought("working"), said("Hello"), Event::Usage(used(3, 2)), Finished];
    assert_eq!(decode_all(Shape::Chat, &data, data.len()), expected);
}
#[test]
fn anthropic_streams_decode_thinking_text_usage_and_the_stop() {
    let data = frames(&[
        r#"{"type":"message_start","message":{"usage":{"input_tokens":4}}}"#,
        r#"{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"Hmm"}}"#,
        r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}"#,
        r#"{"type":"message_delta","usage":{"output_tokens":1}}"#,
        r#"{"type":"message_stop"}"#,
    ]);
    let events = decode_all(Shape::Anthropic, &data, 7);
    assert_eq!((answer(&events), reasoning(&events)), ("Hi".into(), "Hmm".into()));
    assert!(events.contains(&Event::Usage(used(4, 1))));
    assert_eq!(events.last(), Some(&Finished));
}

// ---- Captured streams

fn capture(name: &str) -> Vec<Event> {
    let data = std::fs::read(format!("{}/tests/ai/{name}.txt", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let whole = decode_all(Shape::Chat, &data, data.len());
    assert_eq!(whole, decode_all(Shape::Chat, &data, 7), "{name}");
    whole
}
#[test]
fn captured_streams_decode_however_they_arrive() {
    for (name, text, reasons) in [
        ("openrouter-plain", Some("1, 2, 3."), false),
        ("openrouter-gemma", None, false),
        ("openrouter-nemotron-reasoning", None, true),
        ("openrouter-cohere-reasoning", None, true),
    ] {
        let events = capture(name);
        match text {
            Some(text) => assert_eq!(answer(&events), text),
            None => assert!(!answer(&events).is_empty()),
        }
        assert_eq!(events.contains(&Thinking), reasons, "{name}");
        assert_eq!(events.last(), Some(&Finished));
        assert!(events.iter().any(|e| matches!(e, Event::Usage(u) if u.total_tokens().is_some())));
    }
}
#[test]
fn a_think_tag_capture_keeps_reasoning_answer_and_usage_in_order() {
    let events = capture("openai-think-tags");
    assert_eq!((reasoning(&events), answer(&events)), ("Plan carefully.".into(), "The answer.".into()));
    assert_eq!(events[events.len() - 2..], [Event::Usage(used(5, 9)), Finished]);
}

// ---- Think tags

const TAGGED: &str = "<think>reason</think>\n\nanswer";

#[test]
fn every_split_of_a_tagged_reply_keeps_reasoning_and_answer() {
    for first in 0..=TAGGED.len() {
        for second in first..=TAGGED.len() {
            let events = content(&[&TAGGED[..first], &TAGGED[first..second], &TAGGED[second..]], true);
            assert_eq!((reasoning(&events), answer(&events)), ("reason".into(), "answer".into()), "{first} {second}");
        }
    }
    let letters: Vec<&str> = TAGGED.split("").collect();
    assert_eq!(answer(&content(&letters, true)), "answer");
}
#[test]
fn only_the_space_around_the_tag_is_removed() {
    let events = content(&[" \n", "<think> ", "\n", "reason \n</thi", "nk>\n", "\t", "answer", " \n"], true);
    assert_eq!((reasoning(&events), answer(&events)), (" \nreason \n".into(), "answer \n".into()));
    let one = content(&["<think>r</think>answer"], true);
    assert_eq!(one, [Thinking, thought("r"), said("answer"), Finished]);
}
#[test]
fn what_is_not_a_leading_think_block_stays_as_written() {
    for literal in [
        "<div>x</div>",
        "<thinking>…",
        "\n\nHello",
        "Hello <think>x</think> world",
        "Hello<think>x</think> world",
        "</think>answer",
    ] {
        let events = content(&literal.split("").collect::<Vec<_>>(), true);
        assert_eq!(answer(&events), literal);
        assert!(!events.contains(&Thinking));
    }
    for empty in ["<think></think>", "<think> \n\t</think>"] {
        assert_eq!(content(&empty.split("").collect::<Vec<_>>(), true), [Finished]);
    }
    let again = content(&["<think>r</think>", "answer <think>literal</think> world"], true);
    assert_eq!(answer(&again), "answer <think>literal</think> world");
}
#[test]
fn what_is_held_back_comes_at_the_end_once() {
    for done in [true, false] {
        let events = content(&["<think>reason</thi"], done);
        assert_eq!((reasoning(&events), answer(&events)), ("reason</thi".into(), String::new()));
        assert_eq!(answer(&content(&["<thi"], done)), "<thi");
    }
    let frame = |text: &str| sse(&[json!({"choices":[{"delta":{"content":text}}]})]);
    let mut decoder = Decoder::new(Shape::Chat, vec![]);
    decoder.feed(&frame("<thi")).unwrap();
    assert_eq!(decoder.finish(), Ok(vec![said("<thi")]));
    assert_eq!(decoder.finish(), Ok(vec![]));
    let mut decoder = Decoder::new(Shape::Chat, vec![]);
    decoder.feed(&frame("<think>r</thi")).unwrap();
    assert_eq!(decoder.feed(b"data: [DONE]\n\n"), Ok(vec![Thinking, thought("</thi"), Finished]));
    assert_eq!(decoder.finish(), Ok(vec![]));
}
#[test]
fn reasoning_precedes_tools_and_content_keeps_its_order() {
    let data = frames(&[
        r#"{"choices":[{"delta":{"content":"<think>r</think>"}}]}"#,
        r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"read","arguments":"{}"}}]}}]}"#,
        r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
        r#"{"choices":[],"usage":{"prompt_tokens":2,"completion_tokens":3}}"#,
        "[DONE]",
    ]);
    let call = CallRequested(ToolCall::new("c1", "read", "{}"));
    assert_eq!(
        decode_all(Shape::Chat, &data, 7),
        [Thinking, thought("r"), call, Event::Usage(used(2, 3)), Finished]
    );
    let native = frames(&[
        r#"{"choices":[{"delta":{"reasoning_content":"native"}}]}"#,
        r#"{"choices":[{"delta":{"content":"answer"}}]}"#,
        "[DONE]",
    ]);
    assert_eq!(decode_all(Shape::Chat, &native, 7), [Thinking, thought("native"), said("answer"), Finished]);
}

// ---- Refusals

const GENERAL: &str = "The provider rejected the model or request (HTTP 400).";
const UNAVAILABLE: &str = "The provider is temporarily unavailable (HTTP 502).";
const UNPROCESSABLE: &str = "The provider rejected the model or request (HTTP 422).";

#[test]
fn a_refusal_shows_the_providers_own_words_under_its_line() {
    let general = |said: &str| format!("{GENERAL}\n\n{said}");
    let cases: Vec<(u16, &str, Option<&str>, String)> = vec![
        (400, r#"{"error":{"object":"error","type":"invalid_request_error","message":"Model accounts/fireworks/models/glm-5p3-flash does not support image input."}}"#, None, general("Model accounts/fireworks/models/glm-5p3-flash does not support image input.")),
        (400, r#"{"error":{"message":"Provider returned error","code":400,"metadata":{"raw":"{\"error\":{\"message\":\"Maximum context length is 8192 tokens\"}}","provider_name":"Fireworks"}}}"#, None, general("Maximum context length is 8192 tokens")),
        (400, r#"{"type":"error","error":{"type":"invalid_request_error","message":"prompt is too long"}}"#, None, general("prompt is too long")),
        (400, r#"[{"error":{"code":400,"message":"API key not valid.","status":"INVALID_ARGUMENT"}}]"#, None, general("API key not valid.")),
        (404, r#"{"object":"error","message":"The model `x` does not exist.","code":404}"#, None, "The provider rejected the model or request (HTTP 404).\n\nThe model `x` does not exist.".into()),
        (429, r#"{"error":{"message":"You exceeded your current quota."}}"#, Some("12"), "Rate limit reached — retry after 12 seconds.\n\nYou exceeded your current quota.".into()),
        (400, "Bad request: unknown field", None, general("Bad request: unknown field")),
        (502, "<html><body>Bad gateway</body></html>", None, UNAVAILABLE.into()),
        (401, "", None, "API key rejected — check it in Settings.".into()),
        (502, r#"{"error":{"message":"Upstream timed out","metadata":{"raw":"<html>Bad gateway</html>"}}}"#, None, format!("{UNAVAILABLE}\n\nUpstream timed out")),
        (502, r#"{"error":"<html><body>Bad gateway</body></html>"}"#, None, UNAVAILABLE.into()),
        (400, r#"{"error":{"message":"Provider returned error","metadata":{"raw":"{\"code\":7}"}}}"#, None, general("Provider returned error")),
        (400, r#""Bad request""#, None, general("Bad request")),
        (400, "[Errno 111] Connection refused", None, general("[Errno 111] Connection refused")),
        (400, r#"{"error":{"message":"Half a mess"#, None, GENERAL.into()),
        (400, "[\n  {\"error\": {\"message\": \"Too long\"}", None, general("Too long")),
        (400, r#"["first error", "second"#, None, GENERAL.into()),
        (400, "[1, 2,", None, GENERAL.into()),
        (400, r#"["model"] is not supported"#, None, general("[\"model\"] is not supported")),
        (400, "{model} was not found", None, general("{model} was not found")),
        (400, "[request timed out]", None, general("[request timed out]")),
        (400, r#"{"message":"<html>Bad gateway</html>","detail":"Reduce your prompt","padding":"#, None, general("Reduce your prompt")),
        (400, r#"{"error":{"message":"Provider returned error","metadata":{"raw":"{\"error\":{\"mess"}}}"#, None, general("Provider returned error")),
        (422, r#"{"detail":[{"input":{"error":"boom from a tool"},"msg":"Input should be a valid string","x":"#, None, format!("{UNPROCESSABLE}\n\nInput should be a valid string")),
    ];
    for (status, body, retry, expected) in cases {
        assert_eq!(failure::description(status, body.as_bytes(), retry, &[]), expected, "{body}");
    }
}
#[test]
fn a_body_the_limit_cut_still_gives_up_its_message() {
    let echo = "A".repeat(failure::BODY_LIMIT);
    let body = format!(r#"{{"detail":[{{"type":"string_type","msg":"Input should be a valid string","input":"{echo}"}}]}}"#);
    let shown = failure::description(422, &body.as_bytes()[..failure::BODY_LIMIT], None, &[]);
    assert_eq!(shown, format!("{UNPROCESSABLE}\n\nInput should be a valid string"));
    let long = format!(r#"{{"error":{{"message":"{}"}}}}"#, "x".repeat(failure::MESSAGE_LIMIT + 50));
    let shown = failure::description(400, long.as_bytes(), None, &[]);
    assert!(shown.ends_with("x…"));
    assert_eq!(shown.chars().count(), GENERAL.len() + 2 + failure::MESSAGE_LIMIT + 1);
}
#[test]
fn keys_never_reach_the_transcript() {
    let key = "fw_3c8a7b2e91d04f5a".to_string();
    let body = format!(r#"{{"error":{{"message":"Bad header: Bearer {key}, also sk-proj-abcdefghijklmnop"}}}}"#);
    let shown = failure::description(400, body.as_bytes(), None, std::slice::from_ref(&key));
    assert!(!shown.contains(&key) && !shown.contains("sk-proj-abcdef") && shown.contains("[redacted]"));
    let filler = "x".repeat(failure::MESSAGE_LIMIT - 8);
    let body = format!(r#"{{"error":{{"message":"{filler} sk-proj-abcdefghijklmnop"}}}}"#);
    assert!(!failure::description(400, body.as_bytes(), None, &[]).contains("sk-pro"));
    for (text, secrets, expected) in [
        ("Invalid key: abc123.", vec!["abc123"], "Invalid key: [redacted]."),
        ("Port 7 refused key 7 (70 tries)", vec!["7", ""], "Port [redacted] refused key [redacted] (70 tries)"),
        ("Invalid key: abcdef", vec!["abcdef"], "Invalid key: [redacted]"),
        ("Received API Key = sk-1234", vec!["sk-1234"], "Received API Key = [redacted]"),
    ] {
        let secrets: Vec<String> = secrets.into_iter().map(Into::into).collect();
        assert_eq!(failure::redacted(text, &secrets), expected);
    }
}

// ---- Broken streams

fn broken(shape: Shape, secrets: &[&str], payload: &str) -> String {
    let mut decoder = Decoder::new(shape, secrets.iter().map(|s| s.to_string()).collect());
    let trouble = decoder.feed(&frames(&[payload])).unwrap_err();
    assert!(decoder.is_terminal);
    trouble.to_string()
}
#[test]
fn an_error_in_the_middle_ends_the_stream_with_a_readable_message() {
    let mut decoder = Decoder::new(Shape::Chat, vec![]);
    let data = frames(&[
        r#"{"choices":[{"delta":{"content":"Par"}}]}"#,
        r#"{"error":{"message":"Provider returned error","code":502}}"#,
        r#"{"choices":[{"delta":{"content":"never"}}]}"#,
    ]);
    assert_eq!(decoder.feed(&data), Err(Trouble::Failed("Provider returned error".into())));
    assert!(decoder.is_terminal);
    let key = ["hunter2-gateway-key"];
    let stopped = "The provider stopped the response with an error.";
    let nested = r#"{"error":{"message":"Provider returned error","code":400,"metadata":{"raw":"{\"error\":{\"message\":\"Too long for key hunter2-gateway-key\"}}"}}}"#;
    assert_eq!(broken(Shape::Chat, &key, nested), "Too long for key [redacted]");
    assert_eq!(broken(Shape::Chat, &[], r#"{"error":{"message":"<html>Bad gateway</html>"}}"#), stopped);
    let bracket = r#"{"error":{"message":"[\"model\"] is not supported"}}"#;
    assert_eq!(broken(Shape::Chat, &[], bracket), r#"["model"] is not supported"#);
    let error = |error: &str| broken(Shape::Anthropic, &key, &format!(r#"{{"type":"error","error":{error}}}"#));
    assert_eq!(error(r#"{"type":"authentication_error"}"#), "API key rejected — check it in Settings.");
    assert_eq!(error(r#"{"type":"overloaded_error","message":"Overloaded"}"#), format!("{stopped}\n\nOverloaded"));
    assert!(error(r#"{"type":"api_error","message":"Bad key hunter2-gateway-key"}"#).ends_with("Bad key [redacted]"));
    assert_eq!(error(r#"{"type":"api_error","message":"<html>Bad gateway</html>"}"#), stopped);
    assert_eq!(broken(Shape::Chat, &[], "{not json"), Trouble::Malformed.to_string());
}
#[test]
fn text_before_a_cut_is_delivered_and_the_stream_stays_open() {
    let mut decoder = Decoder::new(Shape::Chat, vec![]);
    let data = frames(&[r#"{"choices":[{"delta":{"content":"half"}}]}"#]);
    assert_eq!(decoder.feed(&data), Ok(vec![said("half")]));
    assert!(!decoder.is_terminal);
}

// ---- Tool calls

#[test]
fn fragments_of_arguments_become_one_whole_call() {
    for index in [r#""index":0,"#, ""] {
        let first = format!(r#"{{"choices":[{{"delta":{{"tool_calls":[{{{index}"id":"call_1","function":{{"name":"fs__read","arguments":"{{\"pa"}}}}]}}}}]}}"#);
        let second = format!(r#"{{"choices":[{{"delta":{{"tool_calls":[{{{index}"function":{{"arguments":"th\":\"/tmp\"}}"}}}}]}}}}]}}"#);
        let data = frames(&[&first, &second, r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#, "[DONE]"]);
        let call = ToolCall::new("call_1", "fs__read", r#"{"path":"/tmp"}"#);
        assert_eq!(decode_all(Shape::Chat, &data, 7), [CallRequested(call), Finished]);
    }
    assert_eq!(decode_all(Shape::Chat, b"data: [DONE]\n\n", 99), [Finished]);
}
#[test]
fn an_anthropic_tool_block_is_put_together_and_leaves_the_turn_open() {
    let data = frames(&[
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_1","name":"fs__read"}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"path"}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\":\"/tmp\"}"}}"#,
        r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}"#,
    ]);
    let events = decode_all(Shape::Anthropic, &data, 7);
    assert!(events.contains(&CallRequested(ToolCall::new("toolu_1", "fs__read", r#"{"path":"/tmp"}"#))));
    assert!(!events.contains(&Finished));
}
#[test]
fn parallel_calls_without_places_keep_their_own_arguments_and_signatures() {
    let data = frames(&[
        r#"{"choices":[{"delta":{"tool_calls":[{"id":"c1","function":{"name":"web__fetch","arguments":"{\"url\":"},"extra_content":{"google":{"thought_signature":"sig=="}}},{"id":"c2","function":{"name":"web__fetch","arguments":"{\"url\":\"two\"}"}}]}}]}"#,
        r#"{"choices":[{"delta":{"tool_calls":[{"id":"c3","function":{"name":"web__search","arguments":"{\"query\":\"today\"}"}}]}}]}"#,
        r#"{"choices":[{"delta":{"tool_calls":[{"id":"c1","function":{"arguments":"\"one\"}"}}]}}]}"#,
        r#"{"choices":[{"delta":{},"finish_reason":"tool_calls"}]}"#,
        "[DONE]",
    ]);
    let signed = ToolCall { thought_signature: Some("sig==".into()), ..ToolCall::new("c1", "web__fetch", r#"{"url":"one"}"#) };
    assert_eq!(
        decode_all(Shape::Chat, &data, data.len()),
        [
            CallRequested(signed),
            CallRequested(ToolCall::new("c2", "web__fetch", r#"{"url":"two"}"#)),
            CallRequested(ToolCall::new("c3", "web__search", r#"{"query":"today"}"#)),
            Finished
        ]
    );
}
#[test]
fn fragments_that_could_be_of_either_call_end_the_stream() {
    for fragment in [
        r#"{"function":{"arguments":"{}"}}"#,
        r#"{"index":0,"id":"c2","function":{"arguments":"{}"}}"#,
        r#"{"index":1,"id":"c3","function":{"arguments":"{}"}}"#,
    ] {
        let last = format!(r#"{{"choices":[{{"delta":{{"tool_calls":[{fragment}]}}}}]}}"#);
        let data = frames(&[
            r#"{"choices":[{"delta":{"tool_calls":[{"id":"c1","function":{"name":"web__fetch"}},{"id":"c2","function":{"name":"web__fetch"}}]}}]}"#,
            &last,
            "[DONE]",
        ]);
        let mut decoder = Decoder::new(Shape::Chat, vec![]);
        assert_eq!(decoder.feed(&data), Err(Trouble::Malformed), "{fragment}");
        assert!(decoder.is_terminal);
    }
}
#[test]
fn anthropic_searches_report_their_query_and_cite_each_source_once() {
    let cite = r#"{"type":"content_block_delta","index":2,"delta":{"type":"citations_delta","citation":{"url":"https://swift.org/a_(b)"}}}"#;
    let data = frames(&[
        r#"{"type":"content_block_start","index":0,"content_block":{"type":"server_tool_use","name":"web_search"}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"query\":\"swift "}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"6\"}"}}"#,
        r#"{"type":"content_block_stop","index":0}"#,
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"web_search_tool_result","content":[]}}"#,
        r#"{"type":"content_block_start","index":2,"content_block":{"type":"text","text":""}}"#,
        cite,
        cite,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"text_delta","text":"Swift 6 shipped."}}"#,
        r#"{"type":"content_block_stop","index":2}"#,
        r#"{"type":"message_stop"}"#,
    ]);
    let link = " ([swift.org](https://swift.org/a_%28b%29))";
    assert_eq!(
        decode_all(Shape::Anthropic, &data, data.len()),
        [Searching(None), Searched(Some("swift 6".into())), said("Swift 6 shipped."), said(link), Finished]
    );
    let sources = references::extract(&format!("Swift 6 shipped.{link}"));
    assert_eq!(sources.iter().map(|s| s.url.as_str()).collect::<Vec<_>>(), ["https://swift.org/a_%28b%29"]);
}

// ---- Responses

fn output(call: &str) -> Vec<Value> {
    vec![
        json!({"type":"reasoning","id":format!("reason_{call}"),"summary":[],"encrypted_content":"opaque"}),
        json!({"type":"message","role":"assistant","id":format!("msg_{call}"),"phase":"commentary","status":"completed",
            "content":[{"type":"output_text","text":"Checking","annotations":[]}]}),
        json!({"type":"function_call","id":format!("item_{call}"),"call_id":call,"name":"files__read","arguments":"{}"}),
    ]
}
fn completion(output: Vec<Value>, usage: Value) -> Value {
    json!({"type":"response.completed","response":{"output":output,"usage":usage}})
}
#[test]
fn a_search_reports_its_query_and_links_only_new_sources() {
    let (cited, linked) = ("https://example.com/report", "https://news.example/story");
    let text = format!("Rates rose ([news]({linked})).");
    let cite = |url: &str| json!({"type":"response.output_text.annotation.added","annotation":{"type":"url_citation","url":url,"title":"x"}});
    let data = sse(&[
        json!({"type":"response.output_item.added","item":{"type":"web_search_call"}}),
        json!({"type":"response.output_item.done","item":{"type":"web_search_call","action":{"type":"search","queries":["rates"]}}}),
        json!({"type":"response.output_text.delta","delta":text}),
        cite(linked),
        cite(cited),
        completion(vec![], json!({})),
    ]);
    assert_eq!(
        decode_all(Shape::Responses, &data, 9),
        [
            Searching(None),
            Searched(Some("rates".into())),
            Text(text),
            Text(format!(" ([example.com]({cited}))")),
            Event::Usage(Usage::default()),
            Finished
        ]
    );
}
#[test]
fn calls_wait_for_the_completed_response() {
    let deltas = sse(&[
        json!({"type":"response.output_item.added","item":{"type":"reasoning"}}),
        json!({"type":"response.output_text.delta","delta":"Checking…"}),
        json!({"type":"response.function_call_arguments.delta","delta":"{\"pa"}),
    ]);
    let usage = json!({"input_tokens":12,"output_tokens":8,"input_tokens_details":{"cached_tokens":4},
        "output_tokens_details":{"reasoning_tokens":5}});
    let completed = sse(&[completion(output("call_1"), usage)]);
    for size in [1, 7, 9_999] {
        let mut decoder = Decoder::new(Shape::Responses, vec![]);
        let mut feed = |data: &[u8]| -> Vec<Event> {
            data.chunks(size).flat_map(|c| decoder.feed(c).unwrap()).collect()
        };
        assert_eq!(feed(&deltas), [Thinking, said("Checking…")]);
        let used = Usage { reasoning_tokens: Some(5), ..used(12, 8) };
        assert_eq!(used.context_tokens(), Some(20));
        assert_eq!(
            feed(&completed),
            [
                ResponseOutput(output("call_1")),
                CallRequested(ToolCall::new("call_1", "files__read", "{}")),
                Event::Usage(used),
                Finished
            ]
        );
        assert!(feed(&completed).is_empty());
        assert!(decoder.is_terminal);
    }
}
#[test]
fn a_failed_response_ends_with_its_reason_and_no_key() {
    let refused = sse(&[json!({"type":"response.refusal.delta","delta":"Cannot help"})]);
    assert_eq!(decode_all(Shape::Responses, &refused, 5), [said("Cannot help")]);
    for kind in ["response.failed", "response.incomplete", "error"] {
        let message = "Failed with fixture-secret";
        let frame = match kind {
            "error" => json!({"type":kind,"message":message}),
            _ => json!({"type":kind,"response":{"error":{"message":message},"output":output("must-not-run")}}),
        };
        let shown = broken(Shape::Responses, &["fixture-secret"], &frame.to_string());
        assert!(!shown.contains("fixture-secret") && shown.contains("[redacted]"));
    }
    let limit = json!({"type":"response.incomplete","response":{"error":null,"incomplete_details":{"reason":"max_output_tokens"}}});
    assert!(broken(Shape::Responses, &[], &limit.to_string()).contains("max_output_tokens"));
    let mut decoder = Decoder::new(Shape::Responses, vec![]);
    decoder.feed(&sse(&[json!({"type":"response.output_text.delta","delta":"partial"})])).unwrap();
    decoder.finish().unwrap();
    assert!(!decoder.is_terminal);
    assert_eq!(decoder.feed(b"data: [DONE]\n\n"), Err(Trouble::Malformed));
}

// ---- The loop

struct Played {
    requests: Vec<Request>,
    calls: Vec<ToolCall>,
    events: Vec<Event>,
    end: Result<(), Trouble>,
}
fn play(rounds: Vec<Vec<Event>>, result: &str, max_rounds: Option<usize>, stop_at: Option<usize>) -> Played {
    let name = if rounds.iter().flatten().any(|e| matches!(e, ResponseOutput(_))) { "files__read" } else { "fs__read" };
    let tools = vec![Tool {
        name: name.into(),
        description: String::new(),
        parameters: json!({}),
        origin: "Files".into(),
        title: "read".into(),
    }];
    let requests = RefCell::new(vec![]);
    let calls = RefCell::new(vec![]);
    let stopped = Cell::new(false);
    let mut events = vec![];
    let request =
        Request { instructions: Some("Brief".into()), ..Request::new(vec![Message::new(Role::User, "go")]) };
    let mut ask = |request: &Request, out: &mut dyn FnMut(Event)| {
        let at = requests.borrow().len();
        requests.borrow_mut().push(request.clone());
        rounds.get(at).ok_or(Trouble::Malformed)?.iter().cloned().for_each(out);
        Ok(())
    };
    let mut invoke = |call: &ToolCall| {
        calls.borrow_mut().push(call.clone());
        stopped.set(stop_at == Some(calls.borrow().len()));
        ToolResult { call_id: call.id.clone(), content: result.into(), is_error: false }
    };
    let is_stopped = || stopped.get();
    let all = Loop { ask: &mut ask, tools, max_rounds, invoke: &mut invoke, is_stopped: &is_stopped };
    let end = all.run(&request, &mut |e| events.push(e));
    Played { requests: requests.take(), calls: calls.take(), events, end }
}
fn call(id: &str) -> Event {
    CallRequested(ToolCall::new(id, "fs__read", "{}"))
}
#[test]
fn the_loop_runs_what_was_asked_and_ends_once() {
    let played = play(vec![vec![call("c1")], vec![said("done"), Finished]], "file contents", Some(10), None);
    assert_eq!(played.end, Ok(()));
    assert_eq!(played.requests.len(), 2);
    assert_eq!(played.requests[0].tools[0].name, "fs__read");
    assert_eq!(played.calls.len(), 1);
    let shown = Event::Call { id: "c1".into(), origin: "Files".into(), title: "read".into() };
    assert_eq!(
        played.events,
        [shown, Event::Result { id: "c1".into(), is_error: false }, said("done"), Finished]
    );
    let messages = &played.requests[1].messages;
    assert_eq!(messages.last().unwrap().result.as_ref().unwrap().content, "file contents");
    assert_eq!(messages[messages.len() - 2].calls[0].id, "c1");
}
#[test]
fn the_loop_stops_at_its_limits_and_says_so() {
    let played = play(vec![vec![call("c")]; 40], "again", Some(3), None);
    assert_eq!(played.requests.len(), 3);
    assert!(played.end.unwrap_err().to_string().contains("3 rounds"));
    let mut rounds = vec![vec![call("c")]; 120];
    rounds.push(vec![said("done"), Finished]);
    let played = play(rounds, "again", None, None);
    assert_eq!(played.requests.len(), 121);
    assert_eq!(played.events.last(), Some(&Finished));
    let big = CallRequested(ToolCall::new("c", "fs__read", &"x".repeat(MAX_TURN_HISTORY_BYTES / 16)));
    let played = play(vec![vec![big]; 40], "again", None, None);
    assert_eq!(played.requests.len(), 16);
    let too_large = "Stopped because this turn's tool history is too large.";
    assert_eq!(played.end.unwrap_err().to_string(), too_large);
    let mut opaque = output("large");
    opaque[0]["encrypted_content"] = "x".repeat(MAX_TURN_HISTORY_BYTES).into();
    for limit in [None, Some(25)] {
        let played = play(vec![vec![ResponseOutput(opaque.clone()), call("large")]], "ok", limit, None);
        assert_eq!(played.requests.len(), 1);
        assert_eq!(played.end.unwrap_err().to_string(), too_large);
    }
}
#[test]
fn a_huge_result_is_cut_and_says_so() {
    let played = play(vec![vec![call("c1")], vec![Finished]], &"x".repeat(MAX_RESULT_BYTES * 2), Some(10), None);
    let fed = &played.requests[1].messages.last().unwrap().result.as_ref().unwrap().content;
    assert!(fed.len() <= MAX_RESULT_BYTES + 32 && fed.ends_with("truncated."));
}
#[test]
fn another_round_repeats_opaque_output_in_its_order() {
    let round = |id: &str| vec![ResponseOutput(output(id)), call(id), Finished];
    let played = play(vec![round("call_1"), round("call_2"), vec![said("done"), Finished]], "text", Some(3), None);
    assert!(!played.events.iter().any(|e| matches!(e, ResponseOutput(_))));
    let route = HttpRoute::new(ProviderKind::OpenAi, "https://api.openai.com/v1", "m");
    let body = body::make(played.requests.last().unwrap(), &route);
    let input = body["input"].as_array().unwrap();
    assert_eq!(input.len(), 9);
    let kinds: Vec<_> = input.iter().filter_map(|i| i["type"].as_str()).collect();
    let round = ["reasoning", "message", "function_call", "function_call_output"];
    assert_eq!(kinds, [round, round].concat());
    assert_eq!(input[2], output("call_1")[1]);
    assert_eq!(input[4]["call_id"], "call_1");
    assert_eq!(body["instructions"], "Brief");
}
#[test]
fn stopping_during_one_call_never_starts_the_next() {
    let played = play(vec![vec![call("first"), call("second")]], "cancelled", Some(3), Some(1));
    assert_eq!(played.calls.len(), 1);
    assert_eq!(played.end, Ok(()));
    assert!(!played.events.contains(&Finished));
}
