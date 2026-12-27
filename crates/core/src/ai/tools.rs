use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A tool offered to the model. `parameters` is the server's schema, carried through untouched.
#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub parameters: Value,
    /// What the transcript says the tool belongs to, and what it calls the tool.
    pub origin: String,
    pub title: String,
}

/// One call the model asked for; `arguments` stays the raw JSON text only its runner parses.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub arguments: String,
    /// Gemini 3 rejects the next request unless the call returns its opaque signature.
    pub thought_signature: Option<String>,
}

impl ToolCall {
    pub fn new(id: &str, name: &str, arguments: &str) -> Self {
        Self { id: id.into(), name: name.into(), arguments: arguments.into(), thought_signature: None }
    }
}

/// A failure is content the model can read and recover from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolResult {
    pub call_id: String,
    pub content: String,
    pub is_error: bool,
}

impl ToolResult {
    pub fn failure(call_id: &str, message: &str) -> Self {
        Self { call_id: call_id.into(), content: message.into(), is_error: true }
    }
}

pub const MAX_RESULT_BYTES: usize = 32_768;
/// Results bypass the history's limit, so the turn has a ceiling of its own for what they add.
pub const MAX_TURN_RESULT_BYTES: usize = 131_072;
/// Each round repeats earlier output, opaque reasoning included, so its growth has to end.
pub const MAX_TURN_HISTORY_BYTES: usize = 1_048_576;

/// A result cut to what this turn may still carry.
pub fn bounded(result: ToolResult, spent: &mut usize) -> ToolResult {
    if *spent >= MAX_TURN_RESULT_BYTES {
        return ToolResult::failure(&result.call_id, "This turn's tool output budget is used up.");
    }
    let allowance = MAX_RESULT_BYTES.min(MAX_TURN_RESULT_BYTES - *spent);
    *spent += result.content.len().min(allowance);
    if result.content.len() <= allowance {
        return result;
    }
    let cut = String::from_utf8_lossy(&result.content.as_bytes()[..allowance]).into_owned();
    ToolResult { content: cut + "\n…truncated.", ..result }
}

/// How many rounds of tool calls one reply may make before it counts as stuck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolRounds {
    Ten,
    #[default]
    TwentyFive,
    Fifty,
    Hundred,
    Unlimited,
}

impl ToolRounds {
    pub const ALL: [Self; 5] = [Self::Ten, Self::TwentyFive, Self::Fifty, Self::Hundred, Self::Unlimited];
    pub fn raw(self) -> i64 {
        [10, 25, 50, 100, -1][self as usize]
    }
    pub fn parse(raw: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.raw() == raw)
    }
    /// `None` is no cap: the reply runs until the model stops asking or Stop is pressed.
    pub fn limit(self) -> Option<usize> {
        usize::try_from(self.raw()).ok()
    }
    pub fn title(self) -> String {
        self.limit().map_or_else(|| tr!("Unlimited"), |n| n.to_string())
    }
}

/// Which servers one chat may call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolScope {
    pub is_enabled: bool,
    /// Servers switched off for this chat; one added later arrives switched on.
    #[serde(default)]
    pub excluded: BTreeSet<String>,
}

impl Default for ToolScope {
    fn default() -> Self {
        Self { is_enabled: true, excluded: BTreeSet::new() }
    }
}

impl ToolScope {
    pub fn allows(&self, slug: &str) -> bool {
        self.is_enabled && !self.excluded.contains(slug)
    }
    pub fn toggle(&mut self, slug: &str) {
        if !self.excluded.remove(slug) {
            self.excluded.insert(slug.into());
        }
    }
}

/// A server the client of a command runs itself, as `Tool` is for the loop we run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolServer {
    /// The handle a tool's name leads back to, and the name the command knows the server by.
    pub handle: String,
    pub title: String,
    pub transport: ServerTransport,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServerTransport {
    /// A process on this PC. The values travel in its environment, never on its command line.
    Command { path: String, arguments: Vec<String>, environment: BTreeMap<String, String> },
    /// A remote endpoint. An empty value sends no header.
    Url { url: String, header: String, value: String },
}

/// A row is one line: a server that answers with a kilobyte of name must not become one.
pub const MAX_NAME: usize = 64;

pub fn row_label(name: &str) -> String {
    match name.char_indices().nth(MAX_NAME) {
        Some((end, _)) => format!("{}…", &name[..end]),
        None => name.into(),
    }
}
pub fn row_title(server: &str, servers: &[ToolServer]) -> String {
    row_label(servers.iter().find(|s| s.handle == server).map_or(server, |s| &s.title))
}
