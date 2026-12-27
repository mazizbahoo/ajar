//! Servers of the Model Context Protocol: what is kept of one, what is said to it, and whose word its tools need.

pub mod oauth;

use crate::ai::{Tool, ToolServer, ServerTransport};
use crate::brand;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

pub const DEFAULT_HEADER: &str = "Authorization";

/// How a server is reached. Secrets are never here, only the names that address them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Transport {
    Http { url: String, header_name: String },
    Stdio { command: String, arguments: Vec<String>, environment_keys: Vec<String> },
}
impl Transport {
    pub fn summary(&self) -> String {
        match self {
            Self::Http { url, .. } => url.clone(),
            Self::Stdio { command, arguments, .. } => {
                std::iter::once(command).chain(arguments).map(String::as_str).collect::<Vec<_>>().join(" ")
            }
        }
    }
}

/// Whether a server's tools may run. `Ask` puts the first call of a chat through a dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Trust {
    #[default]
    Ask,
    Always,
    Never,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Ask,
    Refuse,
}
impl Trust {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Always, Self::Never];
    pub fn title(self) -> String {
        match self {
            Self::Ask => tr!("Ask Each Chat"),
            Self::Always => tr!("Always Allow"),
            Self::Never => tr!("Never Allow"),
        }
    }
    pub fn decide(self, is_granted_for_chat: bool) -> Verdict {
        match self {
            Self::Never => Verdict::Refuse,
            Self::Always => Verdict::Allow,
            Self::Ask if is_granted_for_chat => Verdict::Allow,
            Self::Ask => Verdict::Ask,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub transport: Transport,
    pub is_enabled: bool,
    #[serde(default)]
    pub trust: Trust,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth: Option<bool>,
}
impl Server {
    pub fn new(name: &str, transport: Transport) -> Self {
        Self { id: Uuid::new_v4(), name: name.into(), slug: String::new(), transport, is_enabled: true, trust: Trust::Ask, oauth: None }
    }
    pub fn title(&self) -> &str {
        Some(self.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&self.slug)
    }
    pub fn has_oauth(&self) -> bool {
        self.oauth == Some(true) && matches!(self.transport, Transport::Http { .. })
    }
    /// The same server set up separately, as on two PCs before they sync.
    pub fn is_twin(&self, other: &Self) -> bool {
        self.name == other.name && self.transport == other.transport
    }
    /// The shape a command runs itself. `bearer` is the token of a sign-in, lent for the turn.
    pub fn tool_server(&self, secrets: &Secrets, bearer: Option<&str>) -> Option<ToolServer> {
        let transport = match &self.transport {
            Transport::Http { url, .. } if url.is_empty() => return None,
            Transport::Http { url, header_name } => match bearer {
                Some(token) => ServerTransport::Url { url: url.clone(), header: DEFAULT_HEADER.into(), value: format!("Bearer {token}") },
                // Signed out it could only earn a refusal the command cannot explain.
                None if self.oauth == Some(true) => return None,
                None => {
                    let header = header_name.trim().to_owned();
                    let value = if header.is_empty() { String::new() } else { secrets.header_value.clone() };
                    ServerTransport::Url { url: url.clone(), header, value }
                }
            },
            Transport::Stdio { command, .. } if command.is_empty() => return None,
            Transport::Stdio { command, arguments, environment_keys } => {
                let known = secrets.environment.iter().filter(|(name, _)| environment_keys.contains(name));
                let environment = known.map(|(n, v)| (n.clone(), v.clone())).collect();
                ServerTransport::Command { path: command.clone(), arguments: arguments.clone(), environment }
            }
        };
        Some(ToolServer { handle: self.slug.clone(), title: self.title().into(), transport })
    }
    /// A command starts its own copy of a local server, so one here would only run it twice.
    pub fn runs_here(&self, is_on_a_command: bool) -> bool {
        !is_on_a_command || matches!(self.transport, Transport::Http { .. })
    }
}

/// What a server may be told and the settings may not hold. One secret per server.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Secrets {
    pub header_value: String,
    pub environment: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub oauth: Option<oauth::Credentials>,
}
impl Secrets {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

// ---- The list

pub const MAX_SLUG: usize = 24;
/// The handle `@slug` addresses, made from the name so nobody has to invent a second one.
pub fn slug(name: &str) -> String {
    let (mut slug, mut parts, mut count) = (String::new(), false, 0);
    for c in name.to_lowercase().chars() {
        if c.is_alphanumeric() {
            if parts && !slug.is_empty() {
                slug.push('-');
                count += 1;
            }
            parts = false;
            slug.push(c);
            count += 1;
        } else {
            parts = true;
        }
        if count >= MAX_SLUG {
            break;
        }
    }
    if slug.is_empty() { "server".into() } else { slug }
}
pub fn free_slug(name: &str, taken: &HashSet<String>) -> String {
    let base = slug(name);
    if !taken.contains(&base) {
        return base;
    }
    let short: String = base.chars().take(MAX_SLUG - 3).collect();
    // A suffix and no refusal: two servers may honestly want the same name.
    let free = (2..100).map(|n| format!("{short}-{n}")).find(|s| !taken.contains(s));
    free.unwrap_or_else(|| Uuid::new_v4().simple().to_string()[..8].into())
}

/// One that can't be read is left out, and the others stay.
pub fn read_servers(json: &str) -> Vec<Server> {
    let all: Vec<Value> = serde_json::from_str(json).unwrap_or_default();
    all.into_iter().filter_map(|s| serde_json::from_value(s).ok()).collect()
}
/// Puts it in its place, with a handle no other one has.
pub fn save_server(all: &mut Vec<Server>, mut server: Server) {
    server.name = server.name.trim().into();
    let taken: HashSet<String> = all.iter().filter(|s| s.id != server.id).map(|s| s.slug.clone()).collect();
    let derived = slug(if server.name.is_empty() { &server.slug } else { &server.name });
    if server.slug != derived || taken.contains(&server.slug) {
        server.slug = free_slug(&derived, &taken);
    }
    match all.iter_mut().find(|s| s.id == server.id) {
        Some(own) => *own = server,
        None => all.push(server),
    }
}

/// A leading `@slug` sends the turn to one server only. An unknown handle is text.
pub fn address<'a>(text: &'a str, slugs: &HashSet<String>) -> (Option<String>, &'a str) {
    let Some(rest) = text.trim_start_matches(' ').strip_prefix('@') else { return (None, text) };
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    let slug = rest[..end].to_lowercase();
    if !slugs.contains(&slug) {
        return (None, text);
    }
    let mut rest = rest[end..].chars();
    rest.next();
    (Some(slug), rest.as_str().trim_start_matches(' '))
}

// ---- Tools

#[derive(Clone, Debug, PartialEq)]
pub struct ServerTool {
    pub server: Uuid,
    pub slug: String,
    pub tool: Tool,
}
/// All a server listed that can be called.
pub fn tools(result: &Value, server: &Server) -> Vec<ServerTool> {
    let all = result["tools"].as_array().into_iter().flatten();
    let all = all.filter_map(|t| {
        let name = t["name"].as_str().filter(|n| !n.is_empty())?;
        let tool = Tool {
            name: wire_name(&server.slug, name),
            description: t["description"].as_str().unwrap_or("").into(),
            parameters: t.get("inputSchema").cloned().unwrap_or_else(|| json!({"type": "object"})),
            origin: server.title().into(),
            title: name.into(),
        };
        Some(ServerTool { server: server.id, slug: server.slug.clone(), tool })
    });
    all.collect()
}

const SEPARATOR: &str = "__";
/// OpenAI's limit, and the tighter of the two.
pub const MAX_WIRE_NAME: usize = 64;
/// The one name a model sees, made of letters every provider takes.
pub fn wire_name(slug: &str, tool: &str) -> String {
    let clean = |s: &str| -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect() };
    let (slug, tool) = (clean(slug), clean(tool));
    // The handle finds the server, so it is the tool's name that gives way.
    let room = MAX_WIRE_NAME.saturating_sub(SEPARATOR.len() + slug.len()).max(1);
    format!("{slug}{SEPARATOR}{}", &tool[tool.len().saturating_sub(room)..])
}
pub fn split_wire_name(name: &str) -> Option<(&str, &str)> {
    name.split_once(SEPARATOR).filter(|(slug, _)| !slug.is_empty())
}

/// What a call answered, as the text a model can read, and whether the tool itself refused.
pub fn output(result: &Value) -> (String, bool) {
    let is_error = result["isError"] == true;
    let blocks: Vec<String> = result["content"].as_array().into_iter().flatten().filter_map(describe).collect();
    if !blocks.is_empty() {
        return (blocks.join("\n"), is_error);
    }
    let structured = result.get("structuredContent").map(Value::to_string);
    (structured.unwrap_or_else(|| "The tool returned no content.".into()), is_error)
}
/// A picture is named and not sent along.
fn describe(block: &Value) -> Option<String> {
    let link = |uri: &Value| uri.as_str().map(|u| format!("[resource {u}]"));
    match block["type"].as_str()? {
        "text" => block["text"].as_str().map(Into::into),
        "resource" => block["resource"]["text"].as_str().map(Into::into).or_else(|| link(&block["resource"]["uri"])),
        "resource_link" => link(&block["uri"]),
        kind @ ("image" | "audio") => Some(format!("[{kind} content omitted]")),
        _ => None,
    }
}

// ---- The wire

pub const VERSION: &str = "2025-06-18";

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Response { id: i64, result: Value },
    Failure { id: i64, message: String },
    Notification { method: String, params: Value },
    Request { id: Value, method: String },
    Invalid,
}
/// A notification, when it has no `id`. Without its newline.
pub fn message(id: Option<i64>, method: &str, params: Option<Value>) -> String {
    let mut all = Map::from_iter([("jsonrpc".to_string(), json!("2.0")), ("method".into(), json!(method))]);
    all.extend(id.map(|id| ("id".into(), json!(id))));
    all.extend(params.map(|p| ("params".into(), p)));
    Value::Object(all).to_string()
}
/// We offer a server nothing, so whatever it asks for is declined.
pub fn decline(id: &Value) -> String {
    let message = format!("{} exposes no MCP capabilities.", brand::NAME);
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": message}}).to_string()
}
pub fn parse(data: &str) -> Message {
    let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(data) else { return Message::Invalid };
    let id = v.get("id").filter(|id| !id.is_null());
    if let Some(method) = v["method"].as_str() {
        return match id {
            Some(id) => Message::Request { id: id.clone(), method: method.into() },
            None => Message::Notification { method: method.into(), params: v.get("params").cloned().unwrap_or_else(|| json!({})) },
        };
    }
    let Some(id) = id.and_then(Value::as_i64) else { return Message::Invalid };
    if let Some(error) = v.get("error").filter(|e| e.is_object()) {
        return Message::Failure { id, message: error["message"].as_str().map_or_else(|| tr!("The server failed."), Into::into) };
    }
    v.get("result").map_or(Message::Invalid, |result| Message::Response { id, result: result.clone() })
}
pub fn handshake(version: &str) -> Value {
    json!({"protocolVersion": VERSION, "capabilities": {}, "clientInfo": {"name": brand::SCHEME, "version": version}})
}

// ---- What stands in the editor

/// Split at spaces, with quotes for the one argument that is a path holding a space.
pub fn arguments(text: &str) -> Vec<String> {
    let (mut all, mut current, mut quote) = (vec![], String::new(), None);
    for c in text.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => current.push(c),
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c.is_whitespace() => all.extend(Some(std::mem::take(&mut current)).filter(|a| !a.is_empty())),
            None => current.push(c),
        }
    }
    all.extend(Some(current).filter(|a| !a.is_empty()));
    all
}
/// One `NAME=value` per line.
pub fn environment(text: &str) -> BTreeMap<String, String> {
    let lines = text.lines().filter_map(|line| line.split_once('='));
    lines.map(|(name, value)| (name.trim().to_owned(), value.to_owned())).filter(|(name, _)| !name.is_empty()).collect()
}
