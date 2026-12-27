//! Our MCP servers as the installed commands want them told, and how those ask before a call.

use super::installed::{is_variable_name, AGENT, SECRET_PREFIX};
use super::{Image, ServerTransport, Tool, ToolServer};
use crate::brand;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

// ---- Claude

const TOOL_PREFIX: &str = "mcp__";

/// Goes into a private file, since anyone can read a command line.
pub fn claude_configuration(servers: &[ToolServer]) -> String {
    let entry = |server: &ToolServer| match &server.transport {
        ServerTransport::Command { path, arguments, environment } => {
            json!({"command": path, "args": arguments, "env": environment})
        }
        ServerTransport::Url { url, value, .. } if value.is_empty() => json!({"type": "http", "url": url}),
        ServerTransport::Url { url, header, value } => {
            json!({"type": "http", "url": url, "headers": BTreeMap::from([(header, value)])})
        }
    };
    let entries: Map<String, Value> = servers.iter().map(|s| (s.handle.clone(), entry(s))).collect();
    json!({ "mcpServers": entries }).to_string()
}
/// Not `--disallowedTools *`, which would take the servers' tools too.
pub fn claude_words(configuration: &str, handles: &[String], rounds: Option<usize>) -> Vec<String> {
    // Asking outranks whatever the user's own settings allow.
    let ask: Vec<String> = handles.iter().map(|h| format!("{TOOL_PREFIX}{h}")).collect();
    let settings = json!({"permissions": {"ask": ask}}).to_string();
    let mut words: Vec<String> = ["--strict-mcp-config", "--mcp-config", configuration].map(String::from).to_vec();
    let own = ["--permission-prompt-tool", "stdio", "--permission-mode", "default", "--settings", &settings];
    words.extend(own.map(String::from));
    // Claude has no cap of its own, so no word is what unlimited means.
    if let Some(rounds) = rounds {
        words.extend(["--max-turns".to_string(), rounds.to_string()]);
    }
    words
}
/// `mcp__<handle>__<tool>` back to the two. A handle never holds `_`, a tool may.
pub fn route(name: &str) -> Option<(String, String)> {
    let (handle, tool) = name.strip_prefix(TOOL_PREFIX)?.split_once("__")?;
    (!handle.is_empty() && !tool.is_empty()).then(|| (handle.into(), tool.into()))
}

/// A call Claude holds open until we answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub id: String,
    pub handle: String,
    pub tool: String,
    /// Handed back untouched when it is allowed.
    pub input: Value,
}

/// None for everything that is not a question about one of our servers' tools.
pub fn asked(value: &Value) -> Option<Asked> {
    let request = &value["request"];
    if value["type"] != "control_request" || request["subtype"] != "can_use_tool" {
        return None;
    }
    let (handle, tool) = route(request["tool_name"].as_str()?)?;
    let input = request.get("input").cloned().unwrap_or_else(|| json!({}));
    Some(Asked { id: value["request_id"].as_str()?.into(), handle, tool, input })
}
/// Never with changed permissions, which would have Claude write its own settings.
pub fn answer(asked: &Asked, is_allowed: bool, message: &str) -> String {
    let answer = if is_allowed {
        json!({"behavior": "allow", "updatedInput": asked.input})
    } else {
        json!({"behavior": "deny", "message": message})
    };
    let response = json!({"subtype": "success", "request_id": asked.id, "response": answer});
    json!({"type": "control_response", "response": response}).to_string()
}
/// Any other request. Without an answer Claude waits for good.
pub fn unknown_request(value: &Value) -> Option<String> {
    let is_other = value["type"] == "control_request" && asked(value).is_none();
    is_other.then(|| value["request_id"].as_str().map(Into::into)).flatten()
}
pub fn refuse(id: &str, message: &str) -> String {
    let response = json!({"subtype": "error", "request_id": id, "error": message});
    json!({"type": "control_response", "response": response}).to_string()
}
/// The one message a turn is made of; pictures ride beside the text.
pub fn user_message(text: &str, images: &[Image]) -> String {
    let picture = |image: &Image| {
        let url = image.data_url();
        let data = url.split_once(";base64,").map_or("", |(_, data)| data).to_string();
        json!({"type": "image", "source": {"type": "base64", "media_type": image.mime, "data": data}})
    };
    let content = if images.is_empty() {
        json!(text)
    } else {
        images.iter().map(picture).chain([json!({"type": "text", "text": text})]).collect()
    };
    json!({"type": "user", "message": {"role": "user", "content": content}}).to_string()
}

// ---- OpenCode

fn open_code(system: &str, allowed: Vec<String>, mcp: Option<Value>) -> String {
    let system = format!(concat!("You are generating text inside ", brand!(), ". {}"), system);
    // Denying all takes every tool out of the request, it doesn't merely refuse the call.
    let mut permissions = vec![json!({"action": "*", "resource": "*", "effect": "deny"})];
    permissions.extend(allowed.iter().map(|a| json!({"action": a, "resource": "*", "effect": "allow"})));
    let agents = BTreeMap::from([(AGENT, json!({"system": system, "permissions": permissions}))]);
    let mut all = json!({"share": "disabled", "snapshots": false, "agents": agents});
    if let Some(mcp) = mcp {
        all["mcp"] = mcp;
    }
    all.to_string()
}
pub fn open_code_without_tools() -> String {
    open_code("Use only the conversation in this request.", vec![], None)
}
/// OpenCode reaches our tools through a server of ours on this PC.
pub fn open_code_configuration(server: &str, url: &str, bearer: &str, tools: usize) -> String {
    let allowed = (0..tools).map(|i| format!("{server}_{}", open_code_tool(i))).collect();
    let headers = json!({"Authorization": format!("Bearer {bearer}")});
    let entry = json!({"type": "remote", "url": url, "oauth": false, "codemode": false, "headers": headers});
    let servers = BTreeMap::from([(server, entry)]);
    open_code("Use only the supplied MCP tools.", allowed, Some(json!({ "servers": servers })))
}
pub fn open_code_tool(index: usize) -> String {
    format!("tool_{index}")
}

/// What that server answers. A call is left to `call`, which gives the text and whether it failed.
pub fn bridge(body: &Value, tools: &[Tool], call: &mut dyn FnMut(usize, &Value) -> (String, bool)) -> Option<Value> {
    let id = body.get("id")?;
    let params = &body["params"];
    let result = match body["method"].as_str().unwrap_or("") {
        "initialize" => {
            let wanted = params["protocolVersion"].as_str().unwrap_or("");
            let known = ["2024-11-05", "2025-03-26", "2025-06-18"];
            let version = known.into_iter().find(|v| *v == wanted).unwrap_or("2025-06-18");
            let own = json!({"name": brand!(), "version": "1"});
            json!({"protocolVersion": version, "capabilities": {"tools": {}}, "serverInfo": own})
        }
        "ping" => json!({}),
        "tools/list" => {
            let row = |(i, t): (usize, &Tool)| {
                let about = format!("{}: {}\n{}", t.origin, t.title, t.description);
                json!({"name": open_code_tool(i), "description": about, "inputSchema": t.parameters})
            };
            json!({"tools": tools.iter().enumerate().map(row).collect::<Vec<_>>()})
        }
        "tools/call" => {
            let index = (0..tools.len()).find(|i| params["name"] == open_code_tool(*i));
            let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (text, is_error) = match index {
                Some(index) if arguments.is_object() => call(index, &arguments),
                _ => ("Unknown tool or invalid arguments.".into(), true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": is_error})
        }
        _ => {
            let error = json!({"code": -32601, "message": "Method not found"});
            return Some(json!({"jsonrpc": "2.0", "id": id, "error": error}));
        }
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

// ---- Codex

const CODEX_PREFIX: &str = "ajar-";

pub fn codex_name(handle: &str) -> String {
    format!("{CODEX_PREFIX}{handle}")
}
/// None for a server that is not ours.
pub fn codex_handle(name: &str) -> Option<&str> {
    name.strip_prefix(CODEX_PREFIX).filter(|h| !h.is_empty())
}
/// The names `codex mcp list --json` gives, or None for anything that is not that list.
pub fn foreign_names(listing: &str) -> Option<Vec<String>> {
    let listing: Value = serde_json::from_str(listing).ok()?;
    listing.as_array()?.iter().map(|entry| Some(entry["name"].as_str()?.to_string())).collect()
}
/// A name with a dot or `=` can't be told apart from the key around it, so that server can't be switched off.
pub fn unreachable_name(names: &[String]) -> Option<&String> {
    names.iter().find(|n| n.contains(['.', '=']))
}
/// One of the user's servers named like one of ours, which it would mix with.
pub fn taken_name(servers: &[ToolServer], names: &[String]) -> Option<String> {
    servers.iter().map(|s| codex_name(&s.handle)).find(|name| names.contains(name))
}

/// The word that has `ajar.exe` start a server under the names it expects.
pub const RELAY: &str = "--mcp-relay";

/// Ours switched on and every one of the user's off, for this one process; nothing reaches `~/.codex`.
pub fn codex_words(servers: &[ToolServer], disabling: &[String], own_program: &str) -> Vec<String> {
    let mut words = vec![];
    let mut set = |setting: String| words.extend(["-c".to_string(), setting]);
    for name in disabling {
        set(format!("mcp_servers.{name}.enabled=false"));
    }
    for (index, server) in servers.iter().enumerate() {
        let key = format!("mcp_servers.{}", codex_name(&server.handle));
        set(format!("{key}.enabled=true"));
        // Codex runs what a server calls harmless unasked; whom to trust is ours to say.
        set(format!("{key}.default_tools_approval_mode={}", quoted("prompt")));
        match &server.transport {
            ServerTransport::Command { path, arguments, environment } => {
                let (path, arguments) = codex_command(path, arguments, environment, index, own_program);
                set(format!("{key}.command={}", quoted(&path)));
                set(format!("{key}.args={}", array(&arguments)));
                let names: Vec<String> = (0..forwarded(environment).len()).map(|i| variable(index, i)).collect();
                set(format!("{key}.env_vars={}", array(&names)));
            }
            ServerTransport::Url { url, header, value } => {
                set(format!("{key}.url={}", quoted(url)));
                let name = quoted(&variable(index, 0));
                if value.is_empty() {
                } else if bearer(header, value).is_some() {
                    set(format!("{key}.bearer_token_env_var={name}"));
                } else {
                    set(format!("{key}.env_http_headers={{{}={name}}}", quoted(header)));
                }
            }
        }
    }
    words
}
/// The values those words only name.
pub fn codex_environment(servers: &[ToolServer]) -> BTreeMap<String, String> {
    let mut all = BTreeMap::new();
    for (index, server) in servers.iter().enumerate() {
        match &server.transport {
            ServerTransport::Command { environment, .. } => {
                let names = forwarded(environment).into_iter().enumerate();
                all.extend(names.map(|(key, name)| (variable(index, key), environment[name].clone())));
            }
            ServerTransport::Url { value, .. } if value.is_empty() => {}
            ServerTransport::Url { header, value, .. } => {
                all.insert(variable(index, 0), bearer(header, value).unwrap_or(value).into());
            }
        }
    }
    all
}
/// Codex can't rename what it hands on, so we start in between and give each value its server's name.
fn codex_command(
    path: &str,
    arguments: &[String],
    environment: &BTreeMap<String, String>,
    index: usize,
    own_program: &str,
) -> (String, Vec<String>) {
    let names = forwarded(environment);
    if names.is_empty() {
        return (path.into(), arguments.to_vec());
    }
    let renamed = names.iter().enumerate().map(|(key, name)| format!("{}={name}", variable(index, key)));
    let words = std::iter::once(RELAY.to_string()).chain(renamed).chain(["--".into(), path.into()]);
    (own_program.into(), words.chain(arguments.iter().cloned()).collect())
}

/// What the relay is to start, read from its own words after `RELAY`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relayed {
    pub path: String,
    pub arguments: Vec<String>,
    pub remove: Vec<String>,
    pub set: Vec<(String, String)>,
}
pub fn relayed(words: &[String], value_of: impl Fn(&str) -> Option<String>) -> Option<Relayed> {
    let end = words.iter().position(|w| w == "--")?;
    let pairs: Option<Vec<(&str, &str)>> = words[..end].iter().map(|w| w.split_once('=')).collect();
    let pairs = pairs?;
    // All are read before any is set: a server's own name may be spelled like one of ours.
    let set = pairs.iter().filter_map(|(from, to)| Some((to.to_string(), value_of(from)?))).collect();
    let remove = pairs.iter().map(|(from, _)| from.to_string()).collect();
    Some(Relayed { path: words.get(end + 1)?.clone(), arguments: words[end + 2..].to_vec(), remove, set })
}

fn forwarded(environment: &BTreeMap<String, String>) -> Vec<&String> {
    environment.keys().filter(|name| is_variable_name(name)).collect()
}
/// By place rather than by name, which two servers could share.
fn variable(server: usize, key: usize) -> String {
    format!("{SECRET_PREFIX}{server}_{key}")
}
/// Codex writes `Bearer` itself.
fn bearer<'a>(header: &str, value: &'a str) -> Option<&'a str> {
    let is_bearer = value.get(..7).is_some_and(|start| start.eq_ignore_ascii_case("Bearer "));
    (header.eq_ignore_ascii_case("Authorization") && is_bearer && value.len() > 7).then(|| &value[7..])
}
fn array(values: &[String]) -> String {
    format!("[{}]", values.iter().map(|v| quoted(v)).collect::<Vec<_>>().join(","))
}
/// A TOML string.
pub fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' | '"' => out.extend(['\\', c]),
            c if (c as u32) < 0x20 || c == '\u{7F}' => out += &format!("\\u{:04X}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

/// Whether a tool may be called: the one question of Codex' we put to the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elicitation {
    pub server: String,
    pub thread: Option<String>,
    pub tool: String,
    /// The only name tied to this very call.
    pub named_tool: Option<String>,
}
impl Elicitation {
    /// None for a form and every other request, which stay declined.
    pub fn read(params: &Value) -> Option<Self> {
        let text = |value: &Value, key: &str| value[key].as_str().map(String::from);
        let meta = &params["_meta"];
        let server = text(params, "serverName").filter(|s| !s.is_empty())?;
        if meta["codex_approval_kind"] != "mcp_tool_call" {
            return None;
        }
        let named_tool = text(meta, "tool_name");
        let quoted = || {
            let message = params["message"].as_str()?;
            let (open, close) = (message.find('“')? + '“'.len_utf8(), message.rfind('”')?);
            message.get(open..close).filter(|name| !name.is_empty()).map(String::from)
        };
        let tool = named_tool.clone().or_else(|| text(meta, "tool_title")).or_else(quoted);
        let tool = tool.unwrap_or_else(|| "a tool".into());
        Some(Self { server, thread: text(params, "threadId"), tool, named_tool })
    }
}
