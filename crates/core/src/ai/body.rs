//! The JSON body each route expects. Pure on purpose: a wrong shape is a 400 in the middle of a chat.

use super::*;
use base64::prelude::{Engine, BASE64_STANDARD};
use serde_json::{json, Map, Value};

fn filled(text: &str) -> Option<&str> {
    Some(text.trim()).filter(|t| !t.is_empty())
}

pub fn make(input: &Request, route: &HttpRoute) -> Value {
    match route.shape() {
        Shape::Responses => responses(input, route),
        Shape::Chat => chat(input, route),
        Shape::Anthropic => anthropic(input, route),
    }
}

fn responses(input: &Request, route: &HttpRoute) -> Value {
    let messages: Vec<Value> = input.messages.iter().flat_map(response_items).collect();
    let mut body = json!({ "model": route.model, "input": messages, "stream": true, "store": false });
    if let Some(instructions) = input.instructions.as_deref().and_then(filled) {
        body["instructions"] = instructions.into();
    }
    if let Some(effort) = route.requested_effort() {
        body["reasoning"] = json!({ "effort": effort });
    }
    let mut tools: Vec<Value> = input
        .tools
        .iter()
        .map(|t| {
            json!({ "type": "function", "name": t.name, "description": t.description,
                "parameters": t.parameters, "strict": false })
        })
        .collect();
    if input.web_search {
        tools.push(json!({ "type": "web_search" }));
    }
    if !tools.is_empty() {
        body["tools"] = tools.into();
    }
    body
}

fn response_items(message: &Message) -> Vec<Value> {
    if !message.response_items.is_empty() {
        return message.response_items.iter().filter(|i| i.is_object()).cloned().collect();
    }
    if let Some(result) = &message.result {
        return vec![json!({ "type": "function_call_output", "call_id": result.call_id, "output": result.content })];
    }
    let mut items = vec![];
    let text = filled(&message.text);
    if !message.images.is_empty() || !message.documents.is_empty() {
        let mut parts: Vec<Value> = text.iter().map(|t| json!({ "type": "input_text", "text": t })).collect();
        parts.extend(message.images.iter().map(|i| json!({ "type": "input_image", "image_url": i.data_url() })));
        parts.extend(
            message
                .documents
                .iter()
                .map(|d| json!({ "type": "input_file", "filename": d.name, "file_data": d.data_url() })),
        );
        items.push(json!({ "role": message.role.raw(), "content": parts }));
    } else if let Some(text) = text {
        items.push(json!({ "role": message.role.raw(), "content": text }));
    }
    items.extend(
        message
            .calls
            .iter()
            .map(|c| json!({ "type": "function_call", "call_id": c.id, "name": c.name, "arguments": c.arguments })),
    );
    items
}

fn chat(input: &Request, route: &HttpRoute) -> Value {
    let mut messages: Vec<Value> = input.messages.iter().filter_map(chat_message).collect();
    if let Some(instructions) = input.instructions.as_deref().and_then(filled) {
        messages.insert(0, json!({ "role": "system", "content": instructions }));
    }
    let mut body = json!({ "model": route.model, "messages": messages, "stream": true });
    let routes = route.provider == ProviderKind::OpenRouter;
    // OpenRouter's own search layer, so it works for every model it routes.
    if input.web_search && routes {
        body["plugins"] = json!([{ "id": "web" }]);
    }
    if let Some(effort) = route.requested_effort() {
        if routes {
            body["reasoning"] = json!({ "effort": effort });
        } else if !route.disables_thinking {
            body["reasoning_effort"] = effort.into();
        }
    }
    if route.disables_thinking {
        body["thinking"] = json!({ "type": "disabled" });
    }
    if !input.tools.is_empty() {
        let tools = input.tools.iter().map(|t| {
            json!({ "type": "function",
                "function": { "name": t.name, "description": t.description, "parameters": t.parameters } })
        });
        body["tools"] = tools.collect();
    }
    body
}

/// Plain text stays a string; only a message with attachments takes the list of parts.
fn chat_message(message: &Message) -> Option<Value> {
    if let Some(result) = &message.result {
        return Some(json!({ "role": "tool", "tool_call_id": result.call_id, "content": result.content }));
    }
    let text = filled(&message.text);
    let role = message.role.raw();
    if !message.calls.is_empty() {
        let calls: Vec<Value> = message.calls.iter().map(chat_call).collect();
        return Some(json!({ "role": role, "content": text.unwrap_or(""), "tool_calls": calls }));
    }
    if message.images.is_empty() && message.documents.is_empty() {
        return text.map(|text| json!({ "role": role, "content": text }));
    }
    let mut parts: Vec<Value> = text.iter().map(|t| json!({ "type": "text", "text": t })).collect();
    parts.extend(message.images.iter().map(|i| json!({ "type": "image_url", "image_url": { "url": i.data_url() } })));
    parts.extend(
        message
            .documents
            .iter()
            .map(|d| json!({ "type": "file", "file": { "filename": d.name, "file_data": d.data_url() } })),
    );
    Some(json!({ "role": role, "content": parts }))
}

fn chat_call(call: &ToolCall) -> Value {
    let mut encoded = json!({ "id": call.id, "type": "function",
        "function": { "name": call.name, "arguments": call.arguments } });
    if let Some(signature) = &call.thought_signature {
        encoded["extra_content"] = json!({ "google": { "thought_signature": signature } });
    }
    encoded
}

fn anthropic(input: &Request, route: &HttpRoute) -> Value {
    let system: Vec<&str> = input
        .instructions
        .as_deref()
        .into_iter()
        .chain(input.messages.iter().filter(|m| m.role == Role::System).map(|m| m.text.as_str()))
        .filter_map(filled)
        .collect();
    let mut body = json!({
        "model": route.model, "messages": anthropic_messages(&input.messages),
        "max_tokens": route.max_output_tokens.unwrap_or(input.max_output_tokens), "stream": true,
    });
    if !system.is_empty() {
        body["system"] = system.join("\n\n").into();
    }
    if let Some(effort) = route.requested_effort() {
        body["output_config"] = json!({ "effort": effort });
    }
    let mut tools: Vec<Value> = input
        .tools
        .iter()
        .map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.parameters }))
        .collect();
    if input.web_search {
        // The basic version: later ones filter through code execution, which not every model runs.
        tools.push(json!({ "type": "web_search_20250305", "name": "web_search", "max_uses": 5 }));
    }
    if !tools.is_empty() {
        body["tools"] = tools.into();
    }
    body
}

/// Anthropic takes results as user content, and a run of them has to arrive as one turn.
fn anthropic_messages(messages: &[Message]) -> Vec<Value> {
    let mut all = vec![];
    let mut results = vec![];
    for message in messages {
        if let Some(result) = &message.result {
            results.push(json!({ "type": "tool_result", "tool_use_id": result.call_id,
                "content": result.content, "is_error": result.is_error }));
            continue;
        }
        if !results.is_empty() {
            all.push(json!({ "role": "user", "content": std::mem::take(&mut results) }));
        }
        all.extend(anthropic_message(message));
    }
    if !results.is_empty() {
        all.push(json!({ "role": "user", "content": results }));
    }
    all
}

fn anthropic_message(message: &Message) -> Option<Value> {
    if message.role == Role::System {
        return None;
    }
    let text = filled(&message.text);
    let role = message.role.raw();
    let written = text.map(|t| json!({ "type": "text", "text": t }));
    if !message.calls.is_empty() {
        let calls = message.calls.iter().map(|call| {
            let input = serde_json::from_str::<Value>(&call.arguments).unwrap_or(Value::Object(Map::new()));
            json!({ "type": "tool_use", "id": call.id, "name": call.name, "input": input })
        });
        let parts: Vec<Value> = written.into_iter().chain(calls).collect();
        return Some(json!({ "role": role, "content": parts }));
    }
    if message.images.is_empty() && message.documents.is_empty() {
        return text.map(|text| json!({ "role": role, "content": text }));
    }
    let block = |kind: &str, mime: &str, data: &[u8]| {
        json!({ "type": kind,
            "source": { "type": "base64", "media_type": mime, "data": BASE64_STANDARD.encode(data) } })
    };
    let mut parts: Vec<Value> = message.images.iter().map(|i| block("image", &i.mime, &i.data)).collect();
    parts.extend(message.documents.iter().map(|d| block("document", &d.mime, &d.data)));
    // Text stays last: a document has to precede the question that refers to it.
    parts.extend(written);
    Some(json!({ "role": role, "content": parts }))
}
