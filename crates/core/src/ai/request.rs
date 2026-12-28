use super::{Tool, ToolCall, ToolResult};
use base64::prelude::{Engine, BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// An attached picture, already encoded for the wire.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Image {
    pub data: Vec<u8>,
    pub mime: String,
}

/// A file a route reads natively. A text file never becomes one; it goes in as text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Document {
    pub data: Vec<u8>,
    pub mime: String,
    /// On the wire: a model shown three PDFs has to tell them apart.
    pub name: String,
}

pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    BASE64_STANDARD.decode(text).ok()
}
pub fn base64(data: &[u8]) -> String {
    BASE64_STANDARD.encode(data)
}
pub fn data_url(mime: &str, data: &[u8]) -> String {
    format!("data:{mime};base64,{}", BASE64_STANDARD.encode(data))
}
impl Image {
    pub fn data_url(&self) -> String {
        data_url(&self.mime, &self.data)
    }
}
impl Document {
    pub fn data_url(&self) -> String {
        data_url(&self.mime, &self.data)
    }
}

/// Requests end near 25 MB and a data URL costs a third more, so the ceiling lives here.
pub const MAX_ATTACHMENTS: usize = 6;
pub const MAX_ATTACHED_BYTES: usize = 10 * 1_048_576;
/// Text put into the newest turn is never trimmed, so it is limited before it is staged.
pub const MAX_INLINED_TEXT_BYTES: usize = 32 * 1_024;

/// Counted together: two ceilings of their own would let six of each through.
pub fn admits(images: &[Image], documents: &[Document], adding: usize) -> bool {
    let used: usize =
        images.iter().map(|i| i.data.len()).chain(documents.iter().map(|d| d.data.len())).sum();
    images.len() + documents.len() < MAX_ATTACHMENTS && used + adding <= MAX_ATTACHED_BYTES
}

/// The longest leading run that fits. Images fill first, so none is dropped for a document behind it.
pub fn bounded_attachments(images: &[Image], documents: &[Document]) -> (Vec<Image>, Vec<Document>) {
    let (mut total, mut count) = (0, 0);
    let mut fits = |size: usize| {
        let fits = count < MAX_ATTACHMENTS && total + size <= MAX_ATTACHED_BYTES;
        if fits {
            total += size;
            count += 1;
        }
        fits
    };
    let images = images.iter().take_while(|i| fits(i.data.len())).cloned().collect();
    let documents = documents.iter().take_while(|d| fits(d.data.len())).cloned().collect();
    (images, documents)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Tool,
}

impl Role {
    pub fn raw(self) -> &'static str {
        ["system", "user", "assistant", "tool"][self as usize]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub role: Role,
    pub text: String,
    pub images: Vec<Image>,
    /// Only a PDF ever lands here.
    pub documents: Vec<Document>,
    /// Assistant only: the calls this turn asked for, beside whatever text came with them.
    pub calls: Vec<ToolCall>,
    /// Tool only: the answer to one of them.
    pub result: Option<ToolResult>,
    /// Opaque Responses output lives only inside a tool turn, never in a saved chat.
    pub response_items: Vec<Value>,
}

impl Message {
    pub fn new(role: Role, text: &str) -> Self {
        Self {
            role,
            text: text.into(),
            images: vec![],
            documents: vec![],
            calls: vec![],
            result: None,
            response_items: vec![],
        }
    }
    pub fn result(result: ToolResult) -> Self {
        Self { result: Some(result), ..Self::new(Role::Tool, "") }
    }
}

/// The highest every Claude model accepts, for one whose own ceiling the catalog never named.
pub const DEFAULT_MAX_OUTPUT_TOKENS: u32 = 32_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub conversation: Option<Uuid>,
    pub instructions: Option<String>,
    pub messages: Vec<Message>,
    pub max_output_tokens: u32,
    /// Lets the model search the web; every route has a switch of its own for that, all off by default.
    pub web_search: bool,
    /// Empty for every route that cannot call one.
    pub tools: Vec<Tool>,
}

impl Request {
    pub fn new(messages: Vec<Message>) -> Self {
        Self {
            conversation: None,
            instructions: None,
            messages,
            max_output_tokens: DEFAULT_MAX_OUTPUT_TOKENS,
            web_search: false,
            tools: vec![],
        }
    }
    /// The same turn carried forward, with what the loop around it may call.
    pub fn continuing(&self, messages: Vec<Message>, tools: Vec<Tool>) -> Self {
        Self { messages, tools, ..self.clone() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    /// Prompt tokens a cache served or took; Anthropic counts them outside `input_tokens`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input_tokens: Option<u64>,
    /// The part of `output_tokens` the model spent thinking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_tokens: Option<u64>,
    /// The model's whole window, where a route reports it; only Claude's command does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    #[serde(default, rename = "costUSD", skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

impl Usage {
    pub fn total_tokens(&self) -> Option<u64> {
        Some(self.input_tokens? + self.output_tokens?)
    }
    /// What the conversation now fills of the window: every prompt token and the reply.
    pub fn context_tokens(&self) -> Option<u64> {
        Some(self.total_tokens()? + self.cached_input_tokens.unwrap_or(0))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Text(String),
    Thinking,
    /// Reasoning where a route shares it; never answer text, and never sent back.
    Reasoning(String),
    Searching(Option<String>),
    Searched(Option<String>),
    /// What a wire emits; the loop takes it and never passes it on to the transcript.
    CallRequested(ToolCall),
    ResponseOutput(Vec<Value>),
    /// What the loop emits in its place, with what a row has to show.
    Call { id: String, origin: String, title: String },
    Result { id: String, is_error: bool },
    Usage(Usage),
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Unavailable(String),
    Failed(String),
    Malformed,
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Unavailable(message) | Self::Failed(message) => f.write_str(message),
            Self::Malformed => f.write_str(&tr!("The provider returned malformed streaming data.")),
        }
    }
}
