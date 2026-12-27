//! What a provider sends while it answers, as events the transcript understands.

use super::{failure, references, Event, Shape, ToolCall, Trouble, Usage};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Default)]
pub struct SseParser {
    buffer: Vec<u8>,
}

impl SseParser {
    pub fn feed(&mut self, data: &[u8]) -> Vec<String> {
        self.buffer.extend_from_slice(data);
        let mut payloads = vec![];
        while let Some((at, length)) = self.boundary() {
            let frame: Vec<u8> = self.buffer.drain(..at + length).take(at).collect();
            payloads.extend(payload(&frame));
        }
        payloads
    }
    pub fn finish(&mut self) -> Vec<String> {
        payload(&std::mem::take(&mut self.buffer)).into_iter().collect()
    }
    fn boundary(&self) -> Option<(usize, usize)> {
        let find = |what: &[u8]| self.buffer.windows(what.len()).position(|w| w == what).map(|at| (at, what.len()));
        [find(b"\n\n"), find(b"\r\n\r\n")].into_iter().flatten().min()
    }
}

fn payload(frame: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(frame).replace("\r\n", "\n");
    let lines: Vec<&str> = text
        .split('\n')
        .filter_map(|line| match line {
            "data" => Some(""),
            line => line.strip_prefix("data:").map(|value| value.strip_prefix(' ').unwrap_or(value)),
        })
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Sources an API cites beside its text, put in as the Markdown links the transcript reads.
#[derive(Default)]
struct Citations {
    text: String,
    linked: HashSet<String>,
}

impl Citations {
    /// None for a page the reply already links.
    fn link(&mut self, address: &str) -> Option<String> {
        let is_web = address.starts_with("https://") || address.starts_with("http://");
        if !is_web || self.text.contains(address) || !self.linked.insert(address.into()) {
            return None;
        }
        let host = references::short_host(address)?;
        Some(format!(" ([{host}]({}))", address.replace('(', "%28").replace(')', "%29")))
    }
}

const OPENING: &str = "<think>";
const CLOSING: &str = "</think>";

#[derive(PartialEq, Default)]
enum Phase {
    #[default]
    Undecided,
    Reasoning,
    Answer,
}

/// Takes a leading `<think>` block out of the answer, even when a tag arrives in pieces.
#[derive(Default)]
struct ThinkTags {
    phase: Phase,
    buffer: String,
    held_space: String,
    has_reasoning: bool,
    trims_answer: bool,
}

impl ThinkTags {
    fn feed(&mut self, fragment: &str) -> Vec<Event> {
        if self.phase == Phase::Answer {
            return self.answer(fragment);
        }
        self.buffer += fragment;
        if self.phase == Phase::Undecided {
            let candidate = self.buffer.trim_start();
            if let Some(rest) = candidate.strip_prefix(OPENING) {
                self.buffer = rest.into();
                self.phase = Phase::Reasoning;
            } else if OPENING.starts_with(candidate) {
                return vec![];
            } else {
                self.phase = Phase::Answer;
                let text = std::mem::take(&mut self.buffer);
                return self.answer(&text);
            }
        }
        if let Some((thought, text)) = self.buffer.split_once(CLOSING) {
            let (thought, text) = (thought.to_string(), text.to_string());
            self.buffer.clear();
            let mut events = self.reasoning(&thought);
            self.held_space.clear();
            self.phase = Phase::Answer;
            self.trims_answer = true;
            events.extend(self.answer(&text));
            return events;
        }
        let tail = (1..CLOSING.len()).rev().find(|n| self.buffer.ends_with(&CLOSING[..*n])).unwrap_or(0);
        let tail = self.buffer.split_off(self.buffer.len() - tail);
        let thought = std::mem::replace(&mut self.buffer, tail);
        self.reasoning(&thought)
    }
    fn finish(&mut self) -> Vec<Event> {
        let pending = std::mem::take(&mut self.buffer);
        let events = match self.phase {
            Phase::Undecided if !pending.is_empty() => vec![Event::Text(pending)],
            Phase::Reasoning => self.reasoning(&pending),
            _ => vec![],
        };
        self.held_space.clear();
        self.phase = Phase::Answer;
        events
    }
    fn reasoning(&mut self, text: &str) -> Vec<Event> {
        if text.is_empty() {
            return vec![];
        }
        let mut thought = text.to_string();
        if !self.has_reasoning {
            self.held_space += text;
            if self.held_space.trim().is_empty() {
                return vec![];
            }
            self.has_reasoning = true;
            thought = std::mem::take(&mut self.held_space);
        }
        vec![Event::Thinking, Event::Reasoning(thought)]
    }
    fn answer(&mut self, text: &str) -> Vec<Event> {
        let text = if self.trims_answer { text.trim_start() } else { text };
        if text.is_empty() {
            return vec![];
        }
        self.trims_answer = false;
        vec![Event::Text(text.into())]
    }
}

pub struct Decoder {
    shape: Shape,
    /// What a provider's own error text must never show.
    secrets: Vec<String>,
    parser: SseParser,
    tags: ThinkTags,
    usage: Usage,
    calls: BTreeMap<i64, ToolCall>,
    call_index: HashMap<String, i64>,
    citations: Citations,
    cited: HashMap<i64, Vec<String>>,
    search_index: Option<i64>,
    search_input: String,
    pub is_terminal: bool,
}

type Decoded = Result<Vec<Event>, Trouble>;

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}
fn count(value: &Value, key: &str) -> Option<u64> {
    value.get(key)?.as_u64()
}

/// A field that is there but of another kind makes the whole event unreadable, as a strict reader has it.
fn is_or_null(value: Option<&Value>, is: fn(&Value) -> bool) -> bool {
    value.is_none_or(|v| v.is_null() || is(v))
}

impl Decoder {
    pub fn new(shape: Shape, secrets: Vec<String>) -> Self {
        Self {
            shape,
            secrets,
            parser: SseParser::default(),
            tags: ThinkTags::default(),
            usage: Usage::default(),
            calls: BTreeMap::new(),
            call_index: HashMap::new(),
            citations: Citations::default(),
            cited: HashMap::new(),
            search_index: None,
            search_input: String::new(),
            is_terminal: false,
        }
    }
    pub fn feed(&mut self, data: &[u8]) -> Decoded {
        let payloads = self.parser.feed(data);
        self.decode(payloads)
    }
    pub fn finish(&mut self) -> Decoded {
        let payloads = self.parser.finish();
        let mut events = self.decode(payloads)?;
        if self.shape == Shape::Chat && !self.is_terminal {
            events.extend(self.tags.finish());
        }
        Ok(events)
    }

    /// In the order of their places, so a turn's calls arrive as the model listed them.
    fn flush_calls(&mut self) -> Vec<Event> {
        self.call_index.clear();
        let calls = std::mem::take(&mut self.calls).into_values();
        calls.filter(|c| !c.name.is_empty()).map(Event::CallRequested).collect()
    }

    fn decode(&mut self, payloads: Vec<String>) -> Decoded {
        let mut events = vec![];
        for payload in payloads {
            if self.is_terminal {
                break;
            }
            if payload == "[DONE]" && self.shape != Shape::Responses {
                self.is_terminal = true;
                if self.shape == Shape::Chat {
                    events.extend(self.tags.finish());
                }
                events.extend(self.flush_calls());
                events.push(Event::Finished);
                continue;
            }
            let decoded = match serde_json::from_str::<Value>(&payload) {
                Ok(event) if event.is_object() => match self.shape {
                    Shape::Responses => self.responses(&event),
                    Shape::Chat => self.chat(&event, payload.as_bytes()),
                    Shape::Anthropic => self.anthropic(&event),
                },
                _ => Err(Trouble::Malformed),
            };
            match decoded {
                Ok(more) => events.extend(more),
                Err(trouble) => {
                    self.is_terminal = true;
                    return Err(trouble);
                }
            }
        }
        Ok(events)
    }

    fn chat(&mut self, chunk: &Value, payload: &[u8]) -> Decoded {
        // OpenRouter reports a failure in the middle of a stream as a 200, so it is an event.
        let error = chunk.get("error").and_then(|e| text(e, "message"));
        if error.is_some() {
            let said = failure::provider_message(payload).map(|said| failure::kept(&said, &self.secrets));
            return Err(Trouble::Failed(said.unwrap_or_else(failure::stopped)));
        }
        if !is_or_null(chunk.get("choices"), Value::is_array) {
            return Err(Trouble::Malformed);
        }
        let mut events = vec![];
        if let Some(choice) = chunk.get("choices").and_then(|c| c.get(0)) {
            let nothing = Value::Null;
            let delta = choice.get("delta").unwrap_or(&nothing);
            if !is_or_null(delta.get("content"), Value::is_string) {
                return Err(Trouble::Malformed);
            }
            if let Some(content) = text(delta, "content").filter(|c| !c.is_empty()) {
                events.extend(self.tags.feed(content));
            } else if let Some(reasoning) = reasoning_text(delta) {
                events.extend([Event::Thinking, Event::Reasoning(reasoning)]);
            }
            for fragment in delta.get("tool_calls").and_then(Value::as_array).into_iter().flatten() {
                self.absorb(fragment)?;
            }
            if text(choice, "finish_reason") == Some("tool_calls") {
                events.extend(self.flush_calls());
            }
        }
        if let Some(reported) = chunk.get("usage").filter(|u| u.is_object()) {
            let usage = &mut self.usage;
            usage.input_tokens = count(reported, "prompt_tokens").or(usage.input_tokens);
            usage.output_tokens = count(reported, "completion_tokens").or(usage.output_tokens);
            let details = reported.get("completion_tokens_details");
            usage.reasoning_tokens =
                details.and_then(|d| count(d, "reasoning_tokens")).or(usage.reasoning_tokens);
            usage.cost_usd = reported.get("cost").and_then(Value::as_f64).or(usage.cost_usd);
            events.push(Event::Usage(usage.clone()));
        }
        Ok(events)
    }

    /// Some gateways leave out the places even for parallel calls of one function.
    fn place(&self, supplied: Option<i64>, id: &str) -> Option<i64> {
        if let Some(index) = self.call_index.get(id) {
            return supplied.is_none_or(|s| s == *index).then_some(*index);
        }
        if let Some(supplied) = supplied {
            let taken = self.calls.get(&supplied).is_some_and(|call| !call.id.is_empty());
            return (id.is_empty() || !taken).then_some(supplied);
        }
        let Some((first, call)) = self.calls.first_key_value() else { return Some(0) };
        if self.calls.len() == 1 && (id.is_empty() || call.id.is_empty()) {
            return Some(*first);
        }
        if id.is_empty() {
            return None;
        }
        (self.calls.len() as i64..).find(|index| !self.calls.contains_key(index))
    }

    fn absorb(&mut self, fragment: &Value) -> Result<(), Trouble> {
        let id = text(fragment, "id").unwrap_or("");
        let index = self.place(fragment.get("index").and_then(Value::as_i64), id).ok_or(Trouble::Malformed)?;
        if !id.is_empty() {
            self.call_index.insert(id.into(), index);
        }
        let call = self.calls.entry(index).or_default();
        if !id.is_empty() {
            call.id = id.into();
        }
        if let Some(function) = fragment.get("function") {
            if let Some(name) = text(function, "name").filter(|n| !n.is_empty()) {
                call.name = name.into();
            }
            call.arguments += text(function, "arguments").unwrap_or("");
        }
        let signature = fragment.pointer("/extra_content/google/thought_signature").and_then(Value::as_str);
        if let Some(signature) = signature {
            call.thought_signature = Some(signature.into());
        }
        Ok(())
    }

    fn anthropic(&mut self, event: &Value) -> Decoded {
        let kind = text(event, "type").ok_or(Trouble::Malformed)?;
        let index = event.get("index").and_then(Value::as_i64).unwrap_or(0);
        let nothing = Value::Null;
        let delta = event.get("delta").unwrap_or(&nothing);
        Ok(match kind {
            "content_block_start" => {
                let block = event.get("content_block").unwrap_or(&nothing);
                match text(block, "type") {
                    Some("tool_use") => {
                        let call =
                            ToolCall::new(text(block, "id").unwrap_or(""), text(block, "name").unwrap_or(""), "");
                        self.calls.insert(index, call);
                        vec![]
                    }
                    Some("server_tool_use") if text(block, "name") == Some("web_search") => {
                        self.search_index = Some(index);
                        self.search_input.clear();
                        vec![Event::Searching(None)]
                    }
                    Some("web_search_tool_result") => {
                        self.search_index = None;
                        let input = serde_json::from_str::<Value>(&self.search_input).ok();
                        vec![Event::Searched(input.as_ref().and_then(|i| text(i, "query")).map(Into::into))]
                    }
                    _ => vec![],
                }
            }
            "content_block_delta" => match text(delta, "type") {
                Some("text_delta") => match text(delta, "text").filter(|t| !t.is_empty()) {
                    Some(text) => {
                        self.citations.text += text;
                        vec![Event::Text(text.into())]
                    }
                    None => vec![],
                },
                Some("input_json_delta") => {
                    let fragment = text(delta, "partial_json").unwrap_or("");
                    if Some(index) == self.search_index {
                        self.search_input += fragment;
                    } else if let Some(call) = self.calls.get_mut(&index) {
                        call.arguments += fragment;
                    }
                    vec![]
                }
                Some("citations_delta") => {
                    let url = delta.pointer("/citation/url").and_then(Value::as_str);
                    if let Some(url) = url {
                        self.cited.entry(index).or_default().push(url.into());
                    }
                    vec![]
                }
                Some("thinking_delta") => match text(delta, "thinking").filter(|t| !t.is_empty()) {
                    Some(thinking) => vec![Event::Thinking, Event::Reasoning(thinking.into())],
                    None => vec![Event::Thinking],
                },
                _ => vec![],
            },
            "content_block_stop" => {
                let cited = self.cited.remove(&index).unwrap_or_default();
                let links: String = cited.iter().filter_map(|url| self.citations.link(url)).collect();
                if links.is_empty() { vec![] } else { vec![Event::Text(links)] }
            }
            "message_start" => {
                let reported = event.pointer("/message/usage").unwrap_or(&nothing);
                self.usage.input_tokens = count(reported, "input_tokens").or(self.usage.input_tokens);
                let cached: Vec<u64> = ["cache_read_input_tokens", "cache_creation_input_tokens"]
                    .iter()
                    .filter_map(|key| count(reported, key))
                    .collect();
                if !cached.is_empty() {
                    self.usage.cached_input_tokens = Some(cached.iter().sum());
                }
                vec![Event::Usage(self.usage.clone())]
            }
            "message_delta" => {
                let reported = event.get("usage").unwrap_or(&nothing);
                self.usage.output_tokens = count(reported, "output_tokens").or(self.usage.output_tokens);
                let mut events = vec![Event::Usage(self.usage.clone())];
                // The calls are complete here, and `message_stop` may never come on a tool turn.
                if text(delta, "stop_reason") == Some("tool_use") {
                    events.extend(self.flush_calls());
                }
                events
            }
            "message_stop" => {
                self.is_terminal = true;
                let mut events = self.flush_calls();
                events.push(Event::Finished);
                events
            }
            "error" => {
                let error = event.get("error").unwrap_or(&nothing);
                let line = match text(error, "type") {
                    Some("authentication_error") => tr!("API key rejected — check it in Settings."),
                    Some("rate_limit_error") => tr!("Rate limit reached — try again later."),
                    _ => failure::stopped(),
                };
                return Err(Trouble::Failed(failure::described(&line, text(error, "message"), &self.secrets)));
            }
            _ => vec![],
        })
    }

    fn responses(&mut self, event: &Value) -> Decoded {
        let nothing = Value::Null;
        let item = event.get("item").unwrap_or(&nothing);
        Ok(match text(event, "type").ok_or(Trouble::Malformed)? {
            "response.output_text.delta" | "response.refusal.delta" => {
                let delta = text(event, "delta").ok_or(Trouble::Malformed)?;
                if delta.is_empty() {
                    return Ok(vec![]);
                }
                self.citations.text += delta;
                vec![Event::Text(delta.into())]
            }
            "response.output_item.added" => match text(item, "type") {
                Some("reasoning") => vec![Event::Thinking],
                Some("web_search_call") => vec![Event::Searching(None)],
                _ => vec![],
            },
            "response.output_item.done" if text(item, "type") == Some("web_search_call") => {
                let action = item.get("action").unwrap_or(&nothing);
                let first = action.pointer("/queries/0").and_then(Value::as_str);
                vec![Event::Searched(text(action, "query").or(first).map(Into::into))]
            }
            "response.output_text.annotation.added" => {
                let annotation = event.get("annotation").unwrap_or(&nothing);
                let cites = text(annotation, "type") == Some("url_citation");
                let url = text(annotation, "url").filter(|_| cites);
                url.and_then(|url| self.citations.link(url)).map(Event::Text).into_iter().collect()
            }
            "response.completed" => {
                let response = event.get("response").ok_or(Trouble::Malformed)?;
                let output = response.get("output").and_then(Value::as_array).ok_or(Trouble::Malformed)?;
                let mut events = vec![];
                for item in output.iter().filter(|i| text(i, "type") == Some("function_call")) {
                    let given = |key| text(item, key).filter(|v| !v.is_empty()).ok_or(Trouble::Malformed);
                    let arguments = text(item, "arguments").ok_or(Trouble::Malformed)?;
                    events.push(Event::CallRequested(ToolCall::new(given("call_id")?, given("name")?, arguments)));
                }
                if !events.is_empty() {
                    events.insert(0, Event::ResponseOutput(output.clone()));
                }
                if let Some(usage) = response.get("usage").filter(|u| u.is_object()) {
                    let details = usage.get("output_tokens_details");
                    events.push(Event::Usage(Usage {
                        input_tokens: count(usage, "input_tokens"),
                        output_tokens: count(usage, "output_tokens"),
                        reasoning_tokens: details.and_then(|d| count(d, "reasoning_tokens")),
                        ..Default::default()
                    }));
                }
                self.is_terminal = true;
                events.push(Event::Finished);
                events
            }
            "response.failed" | "response.incomplete" | "error" => {
                let response = event.get("response").filter(|r| r.is_object()).unwrap_or(event);
                let said = response.pointer("/error/message").and_then(Value::as_str);
                let said = said.or(text(response, "message"));
                let said = said.or(response.pointer("/incomplete_details/reason").and_then(Value::as_str));
                return Err(Trouble::Failed(failure::described(&failure::stopped(), said, &self.secrets)));
            }
            _ => vec![],
        })
    }
}

/// OpenRouter says `reasoning`, DeepSeek and its copies `reasoning_content`.
fn reasoning_text(delta: &Value) -> Option<String> {
    let direct = ["reasoning", "reasoning_content"].iter().find_map(|k| text(delta, k).filter(|t| !t.is_empty()));
    if let Some(direct) = direct {
        return Some(direct.into());
    }
    let details = delta.get("reasoning_details")?.as_array()?;
    let joined: String = details.iter().filter_map(|d| text(d, "text")).collect();
    (!joined.is_empty()).then_some(joined)
}
