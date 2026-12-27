//! What the installed commands write while they answer, one JSON line at a time.

use super::servers::{self, Asked};
use super::{row_label, row_title, Event, Installed, ToolServer, Usage};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub events: Vec<Event>,
    pub session: Option<String>,
    pub error: Option<String>,
    pub is_complete: bool,
    /// A tool call it holds open until we answer.
    pub asked: Option<Asked>,
    pub unknown_request: Option<String>,
    /// The cap on rounds ended the turn.
    pub hit_cap: bool,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().filter(|t| !t.is_empty()).map(Into::into)
}
fn message(value: &Value) -> Option<String> {
    text(value, "message").or_else(|| text(&value["error"], "message"))
}
fn sum(values: [&Value; 2]) -> Option<u64> {
    let all: Vec<u64> = values.iter().filter_map(|v| v.as_u64()).collect();
    (!all.is_empty()).then(|| all.iter().sum())
}

pub fn decode(line: &str, kind: Installed, servers: &[ToolServer]) -> Frame {
    let Ok(value) = serde_json::from_str::<Value>(line) else { return Frame::default() };
    match kind {
        Installed::OpenCode => open_code(&value),
        Installed::Claude => claude(&value, servers),
        Installed::Grok => grok(&value),
        Installed::Cursor => cursor(&value),
        Installed::Codex => Frame::default(),
    }
}

fn open_code(value: &Value) -> Frame {
    let part = &value["part"];
    let mut frame = Frame { session: text(value, "sessionID"), ..Frame::default() };
    match value["type"].as_str().unwrap_or("") {
        "step_start" => frame.events.push(Event::Thinking),
        "reasoning" => frame.events.extend(text(part, "text").map(|t| Event::Reasoning(format!("\n\n{t}")))),
        "text" => frame.events.extend(text(part, "text").map(Event::Text)),
        "step_finish" if part["tokens"].is_object() => {
            // It counts reasoning beside the output, where `Usage` counts it inside.
            let tokens = &part["tokens"];
            let reasoning = tokens["reasoning"].as_u64().unwrap_or(0);
            frame.events.push(Event::Usage(Usage {
                input_tokens: tokens["input"].as_u64(),
                output_tokens: tokens["output"].as_u64().map(|n| n + reasoning),
                cached_input_tokens: sum([&tokens["cache"]["read"], &tokens["cache"]["write"]]).filter(|n| *n > 0),
                reasoning_tokens: Some(reasoning).filter(|n| *n > 0),
                context_window: None,
                cost_usd: part["cost"].as_f64().filter(|c| *c > 0.0),
            }));
        }
        "error" => {
            frame.error = Some(message(value).unwrap_or_else(|| tr!("%@ could not finish the response.", "OpenCode")));
        }
        _ => {}
    }
    frame
}

fn claude(value: &Value, servers: &[ToolServer]) -> Frame {
    let mut frame = Frame::default();
    let kind = value["type"].as_str().unwrap_or("");
    if !servers.is_empty() && kind == "control_request" {
        frame.asked = servers::asked(value);
        frame.unknown_request = servers::unknown_request(value);
        return frame;
    }
    if !servers.is_empty() && matches!(kind, "assistant" | "user") {
        let content = value["message"]["content"].as_array().into_iter().flatten();
        frame.events = content.filter_map(|block| tool_event(block, servers)).collect();
        return frame;
    }
    if kind == "stream_event" {
        let event = &value["event"];
        // Summaries come as several blocks; a break keeps them from running together.
        if event["type"] == "content_block_start" && event["content_block"]["type"] == "thinking" {
            frame.events = vec![Event::Thinking, Event::Reasoning("\n\n".into())];
        }
        match event["delta"]["type"].as_str() {
            Some("text_delta") => frame.events.extend(text(&event["delta"], "text").map(Event::Text)),
            Some("thinking_delta") => {
                frame.events.push(Event::Thinking);
                frame.events.extend(text(&event["delta"], "thinking").map(Event::Reasoning));
            }
            _ => {}
        }
        return frame;
    }
    if kind != "result" {
        return frame;
    }
    // The cap comes with an empty result, so it is looked at before the error.
    if value["subtype"] == "error_max_turns" {
        frame.hit_cap = true;
    } else if value["is_error"] == true {
        let said = value["result"].as_str().map(Into::into);
        frame.error = Some(said.unwrap_or_else(|| tr!("%@ could not finish the response.", "Claude")));
    } else {
        if value["usage"].is_object() {
            frame.events.push(Event::Usage(claude_usage(value)));
        }
        frame.is_complete = true;
    }
    frame
}

fn tool_event(block: &Value, servers: &[ToolServer]) -> Option<Event> {
    match block["type"].as_str()? {
        "tool_use" => {
            let (handle, tool) = servers::route(block["name"].as_str()?)?;
            let (origin, title) = (row_title(&handle, servers), row_label(&tool));
            Some(Event::Call { id: text(block, "id")?, origin, title })
        }
        "tool_result" => Some(Event::Result { id: text(block, "tool_use_id")?, is_error: block["is_error"] == true }),
        _ => None,
    }
}

fn claude_usage(value: &Value) -> Usage {
    let usage = &value["usage"];
    // A smaller model may share the turn; the one of the conversation read the most.
    let read = |m: &Value| {
        let keys = ["inputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"];
        let prompt: u64 = keys.iter().filter_map(|k| m[*k].as_u64()).sum();
        (prompt, m["contextWindow"].as_u64().unwrap_or(0))
    };
    let model = value["modelUsage"].as_object().and_then(|all| all.values().max_by_key(|m| read(m)));
    Usage {
        input_tokens: usage["input_tokens"].as_u64(),
        output_tokens: usage["output_tokens"].as_u64(),
        cached_input_tokens: sum([&usage["cache_read_input_tokens"], &usage["cache_creation_input_tokens"]]),
        reasoning_tokens: usage["output_tokens_details"]["thinking_tokens"].as_u64(),
        context_window: model.and_then(|m| m["contextWindow"].as_u64()),
        cost_usd: value["total_cost_usd"].as_f64(),
    }
}

/// Grok writes as Claude does, without tools, but gives the cause of an error elsewhere.
fn grok(value: &Value) -> Frame {
    let mut frame = Frame { session: text(value, "session_id"), ..claude(value, &[]) };
    if value["type"] == "result" && value["is_error"] == true {
        let errors = value["errors"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let errors: Vec<&str> = errors.map(str::trim).filter(|t| !t.is_empty()).collect();
        let said = value["result"].as_str().map(str::trim).filter(|t| !t.is_empty());
        let said = if errors.is_empty() { said.map(Into::into) } else { Some(errors.join("\n")) };
        frame.error = Some(said.unwrap_or_else(|| tr!("%@ could not finish the response.", "Grok")));
    }
    frame
}

fn cursor(value: &Value) -> Frame {
    let mut frame = Frame { session: text(value, "session_id"), ..Frame::default() };
    match value["type"].as_str().unwrap_or("") {
        // What is live has a time; what repeats it has none, or names its model's call.
        "assistant" if !value["timestamp_ms"].is_null() && value["model_call_id"].is_null() => {
            let parts = value["message"]["content"].as_array().into_iter().flatten();
            let parts = parts.filter(|p| p["type"].is_null() || p["type"] == "text");
            let said: String = parts.filter_map(|p| p["text"].as_str()).collect();
            if !said.is_empty() {
                frame.events.push(Event::Text(said));
            }
        }
        "result" if value["is_error"] == true || value["subtype"] == "error" => {
            let said = value["result"].as_str().map(Into::into).or_else(|| message(value));
            frame.error = Some(said.unwrap_or_else(|| tr!("%@ could not finish the response.", "Cursor")));
        }
        "result" => frame.is_complete = true,
        _ => {}
    }
    frame
}
