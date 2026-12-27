//! The commands other tools install: what each is called, what it offers, and how it is started.

use super::connection::Installed;
use crate::brand;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

/// Starts the private variables that carry MCP servers' secrets.
pub const SECRET_PREFIX: &str = "AJAR_MCP_";
/// Our agent in OpenCode's configuration, with every tool taken away.
pub const AGENT: &str = "ajar";

impl Installed {
    pub fn title(self) -> &'static str {
        ["Codex", "Claude", "Grok", "OpenCode", "Cursor"][self as usize]
    }
    pub fn command(self) -> &'static str {
        ["codex", "claude", "grok", "opencode", "agent"][self as usize]
    }
    pub fn install_url(self) -> &'static str {
        [
            "https://developers.openai.com/codex/cli",
            "https://code.claude.com/docs/en/setup",
            "https://x.ai/cli",
            "https://opencode.ai/v2/docs",
            "https://cursor.com/docs/cli/overview",
        ][self as usize]
    }
    pub fn sign_in_command(self) -> &'static str {
        ["codex login", "claude auth login", "grok login", "opencode auth login", "agent login"][self as usize]
    }
    /// Where its installer puts it, when that is no folder shared with other tools.
    pub fn folders(self) -> Vec<String> {
        let all: &[&str] = match self {
            Self::Claude => &["~/.local/bin", "~/.claude/local"],
            Self::Grok => &["~/.grok/bin"],
            Self::OpenCode => &["~/.opencode/bin"],
            Self::Cursor => &["~/AppData/Local/cursor-agent"],
            Self::Codex => &[],
        };
        all.iter().map(|f| f.to_string()).collect()
    }
    /// OpenCode's stream has no closing line, so a clean exit is its end.
    pub fn finishes_at_exit(self) -> bool {
        self == Self::OpenCode
    }
    /// What keeps this tool from being wholly inside the chat.
    pub fn caveat(self, is_managed: bool) -> Option<String> {
        match self {
            Self::Cursor => Some(tr!("Ask mode · your Cursor MCP servers still apply")),
            Self::Claude if is_managed => Some(tr!("Claude’s MCP configuration is managed by your organization.")),
            _ => None,
        }
    }
    /// Set on every chat's launch to keep the tool inside the chat; the user's value never wins.
    pub fn own_variables(self) -> Vec<(&'static str, String)> {
        let fixed = |all: [(&'static str, &str); 2]| all.map(|(k, v)| (k, v.to_string())).to_vec();
        match self {
            Self::Claude => fixed([("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1"), ("ENABLE_CLAUDEAI_MCP_SERVERS", "false")]),
            Self::Grok => fixed([("GROK_DISABLE_AUTOUPDATER", "1"), ("GROK_AGENT_DASHBOARD", "0")]),
            Self::OpenCode => vec![("OPENCODE_CONFIG_CONTENT", super::servers::open_code_without_tools())],
            Self::Codex | Self::Cursor => vec![],
        }
    }
    /// `NO_COLOR` keeps what it prints readable to us.
    pub fn is_own_variable(self, name: &str) -> bool {
        let same = |other: &str| name.eq_ignore_ascii_case(other);
        same("NO_COLOR")
            || name.to_ascii_uppercase().starts_with(SECRET_PREFIX)
            || self.own_variables().iter().any(|(own, _)| same(own))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effort {
    pub id: String,
    pub detail: Option<String>,
}

impl Effort {
    pub fn new(id: &str) -> Self {
        Self { id: id.into(), detail: None }
    }
    pub fn title(&self) -> String {
        match self.id.as_str() {
            "default" => tr!("Default"),
            "none" => tr!("None"),
            "minimal" => tr!("Minimal"),
            "low" => tr!("Low"),
            "medium" => tr!("Medium"),
            "high" => tr!("High"),
            "xhigh" => tr!("Extra high"),
            "max" => tr!("Max"),
            id => capitalized(id),
        }
    }
}

fn capitalized(text: &str) -> String {
    let mut all = text.chars();
    all.next().map_or(String::new(), |first| first.to_uppercase().chain(all).collect())
}

/// One model an installed command offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub efforts: Vec<Effort>,
    pub default_effort: Option<String>,
    pub is_default: bool,
    pub accepts_images: bool,
    pub supports_tools: bool,
}

impl Model {
    pub fn new(id: &str, name: &str) -> Self {
        Self { id: id.into(), name: name.into(), default_effort: Some("high".into()), ..Self::default() }
    }
    pub fn with_efforts(mut self, efforts: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.efforts = efforts.into_iter().map(|e| Effort::new(e.as_ref())).collect();
        self
    }
    pub fn resolved(&self, preferred: Option<&str>) -> Option<String> {
        let has = |effort: Option<&str>| effort.filter(|e| self.efforts.iter().any(|x| x.id == *e)).map(String::from);
        has(preferred).or_else(|| has(self.default_effort.as_deref())).or_else(|| Some(self.efforts.first()?.id.clone()))
    }
}

/// Who a tool is signed in as, so it is plain which account is billed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub email: Option<String>,
    pub plan: Option<String>,
}

impl Account {
    /// One answer says "max" and another "Claude Max"; the row adds the tool's name.
    pub fn plan_title(&self) -> Option<String> {
        let plan = self.plan.as_deref()?.trim();
        let bare = match plan.get(..7) {
            Some(start) if start.eq_ignore_ascii_case("claude ") => &plan[7..],
            _ => plan,
        };
        (!bare.is_empty()).then(|| capitalized(bare))
    }
    pub fn uses_api_key(&self) -> bool {
        matches!(self.plan.as_deref(), Some("apiKey" | "api_key"))
    }
    /// What ChatGPT's plans are called.
    pub fn codex_plan(&self) -> String {
        match self.plan.as_deref().unwrap_or("") {
            "free" => "Free".into(),
            "go" => "Go".into(),
            "plus" => "Plus".into(),
            "pro" => "Pro 20x".into(),
            "prolite" => "Pro 5x".into(),
            "team" => "Team".into(),
            "self_serve_business_prolite" | "self_serve_business_usage_based" | "business" => "Business".into(),
            "ent26" | "enterprise_cbp_automation" | "enterprise_cbp_usage_based" | "enterprise" => "Enterprise".into(),
            "edu" | "edu_plus" | "edu_pro" => "Edu".into(),
            "apiKey" | "api_key" => tr!("API key"),
            _ => tr!("Account"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    Ready,
    SignInRequired,
    NotInstalled,
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub version: Option<String>,
    pub executable: Option<String>,
    pub models: Vec<Model>,
    pub account: Option<Account>,
}

impl Status {
    pub fn is_ready(&self) -> bool {
        self.phase == Phase::Ready && !self.models.is_empty()
    }
    /// The account this route had is gone, so nothing may stay chosen on it.
    pub fn is_gone(&self) -> bool {
        matches!(self.phase, Phase::SignInRequired | Phase::NotInstalled)
    }
    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }
}

// ---- What the commands print

fn lines(output: &str) -> impl Iterator<Item = Value> + '_ {
    output.lines().filter_map(|line| serde_json::from_str(line).ok())
}
fn text(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().filter(|t| !t.is_empty()).map(Into::into)
}

/// Asks Claude for its own `/model` list, without calling a model.
pub fn claude_models_request() -> String {
    json!({"type": "control_request", "request_id": "ajar-models", "request": {"subtype": "initialize"}}).to_string()
}
pub const TITLE_REQUEST: &str = "ajar-title";
/// Claude names its own sessions; asked without leaving a trace in its history.
pub fn claude_title_request(description: &str) -> String {
    let request = json!({"subtype": "generate_session_title", "description": description, "persist": false});
    json!({"type": "control_request", "request_id": TITLE_REQUEST, "request": request}).to_string()
}
pub fn claude_title(output: &str) -> Option<String> {
    let answer = lines(output).find(|v| v["response"]["request_id"] == TITLE_REQUEST)?;
    text(&answer["response"]["response"], "title")
}
fn claude_answer(output: &str, has: &str) -> Option<Value> {
    let is_answer = |v: &Value| v["type"] == "control_response" && !v["response"]["response"][has].is_null();
    lines(output).find(is_answer).map(|v| v["response"]["response"].clone())
}
/// One row for each model; `default` only restates another entry.
pub fn claude_models(output: &str) -> Vec<Model> {
    let Some(answer) = claude_answer(output, "models") else { return vec![] };
    let mut seen = HashSet::new();
    let entries = answer["models"].as_array().into_iter().flatten();
    entries
        .filter_map(|entry| {
            let id = text(entry, "value").filter(|id| id != "default")?;
            if !seen.insert(text(entry, "resolvedModel").unwrap_or_else(|| id.clone())) {
                return None;
            }
            // An older version begins its description with the version, "Opus 5.5 · Best…"; a newer one names it.
            let description = entry["description"].as_str().unwrap_or("");
            let versioned = description.split_once(" · ").map(|(name, _)| name.trim().to_string());
            let name = versioned.filter(|n| !n.is_empty()).or_else(|| text(entry, "displayName"));
            let name = name.unwrap_or_else(|| id.clone());
            let name = if name.starts_with("Claude") { name } else { format!("Claude {name}") };
            let efforts = entry["supportedEffortLevels"].as_array().into_iter().flatten().filter_map(Value::as_str);
            Some(Model { accepts_images: true, supports_tools: true, ..Model::new(&id, &name) }.with_efforts(efforts))
        })
        .collect()
}
pub fn claude_account(output: &str) -> Option<Account> {
    let answer = claude_answer(output, "account")?;
    let account = Account { email: text(&answer["account"], "email"), plan: text(&answer["account"], "subscriptionType") };
    (account != Account::default()).then_some(account)
}

fn plain(output: &str) -> String {
    let escapes = regex_lite::Regex::new("\u{1B}\\[[0-9;]*[A-Za-z]").unwrap();
    escapes.replace_all(output, "").into_owned()
}
pub fn without_colour(output: &str) -> String {
    plain(output)
}
pub fn grok_models(output: &str) -> Vec<Model> {
    let mut seen = HashSet::new();
    let output = plain(output);
    let rows = output.lines().map(str::trim).filter(|l| l.starts_with(['*', '-']));
    rows.filter_map(|row| {
        let rest = row.trim_start_matches(|c: char| c == '*' || c == '-' || c.is_whitespace());
        let id = rest.split(|c: char| c.is_whitespace() || c == '(').next().filter(|id| !id.is_empty())?;
        seen.insert(id.to_string()).then(|| Model::new(id, id).with_efforts(["low", "medium", "high", "xhigh"]))
    })
    .collect()
}
/// It ends well and still prints its list when nobody is signed in.
pub fn grok_is_signed_in(output: &str) -> bool {
    let output = plain(output).to_lowercase();
    !output.contains("not authenticated") && !output.contains("not signed in")
}
/// Lines such as `composer-2.5 - Composer 2.5`.
pub fn cursor_models(output: &str) -> Vec<Model> {
    let mut seen = HashSet::new();
    let output = plain(output);
    let rows = output.lines().filter_map(|l| l.trim().split_once(" - "));
    let rows = rows.map(|(id, name)| (id.trim(), name.trim())).filter(|(id, name)| !id.is_empty() && !name.is_empty());
    rows.filter(|(id, _)| seen.insert(id.to_string())).map(|(id, name)| Model::new(id, name)).collect()
}
/// Its server's answer: only models of providers it can already reach.
pub fn open_code_models(output: &str) -> Vec<Model> {
    const ORDER: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];
    let place = |id: &str| (ORDER.iter().position(|o| *o == id).unwrap_or(ORDER.len()), id.to_string());
    let answer: Value = serde_json::from_str(output).unwrap_or_default();
    let mut models: Vec<Model> = answer["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let id = format!("{}/{}", entry["providerID"].as_str()?, entry["id"].as_str()?);
            let variants = entry["variants"].as_array().into_iter().flatten();
            let mut efforts: Vec<&str> = variants.filter_map(|v| v["id"].as_str()).collect();
            efforts.sort_by_key(|id| place(id));
            let can = &entry["capabilities"];
            Some(Model {
                accepts_images: can["input"].as_array().is_some_and(|all| all.iter().any(|i| i == "image")),
                supports_tools: can["tools"] == true,
                ..Model::new(&id, &id).with_efforts(efforts)
            })
        })
        .collect();
    models.sort_by(|a, b| crate::text::natural_compare(&a.id, &b.id));
    models
}
/// What Codex' app server lists.
pub fn codex_models(answer: &Value) -> Vec<Model> {
    let entries = answer["data"].as_array().into_iter().flatten();
    entries
        .filter_map(|entry| {
            let id = entry["model"].as_str()?;
            let efforts = entry["supportedReasoningEfforts"].as_array().into_iter().flatten();
            let efforts =
                efforts.filter_map(|e| Some(Effort { id: text(e, "reasoningEffort")?, detail: text(e, "description") }));
            Some(Model {
                id: id.into(),
                name: text(entry, "displayName").unwrap_or_else(|| id.into()),
                efforts: efforts.collect(),
                default_effort: text(entry, "defaultReasoningEffort"),
                is_default: entry["isDefault"] == true,
                accepts_images: true,
                supports_tools: true,
            })
        })
        .collect()
}
pub fn version(output: &str) -> Option<String> {
    let pattern = r"\d+\.\d+(?:\.\d+)?(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?";
    Some(regex_lite::Regex::new(pattern).unwrap().find(output)?.as_str().into())
}
pub fn is_signed_in(status: &str) -> bool {
    let status: Value = serde_json::from_str(status.trim()).unwrap_or_default();
    ["loggedIn", "authenticated", "isAuthenticated"].iter().any(|key| status[*key] == true)
}

// ---- How it is started

/// What the user changed about a tool's launch. Values are often keys, so only the names are kept here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Override {
    /// Empty leaves finding the command to us.
    pub command_path: String,
    pub environment_names: Vec<String>,
}

impl Override {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub command_path: String,
    pub environment: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// No path was set, so it is looked for where a terminal would find it.
    Automatic,
    At(String),
    /// A path was set and nothing can be run there; looking elsewhere would hide that mistake.
    Missing(String),
}

impl Launch {
    pub fn command(&self, home: &str, can_run: impl Fn(&str) -> bool) -> Command {
        let path = self.command_path.trim().trim_matches('"');
        if path.is_empty() {
            return Command::Automatic;
        }
        let full = match path.strip_prefix('~') {
            Some(rest) if rest.starts_with(['/', '\\']) => format!("{home}{rest}"),
            _ => path.into(),
        };
        let bytes = full.as_bytes();
        let has_drive = bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
        let is_absolute = full.starts_with(['/', '\\']) || (has_drive && matches!(bytes[2], b'/' | b'\\'));
        if is_absolute && can_run(&full) {
            Command::At(full)
        } else {
            Command::Missing(path.into())
        }
    }
    /// The user's variables that a launch takes: real names, and none that we set ourselves.
    pub fn variables(&self, kind: Installed) -> BTreeMap<String, String> {
        let is_free = |name: &str| is_variable_name(name) && !kind.is_own_variable(name);
        self.environment.iter().filter(|(name, _)| is_free(name)).map(|(k, v)| (k.clone(), v.clone())).collect()
    }
}

pub fn missing_command(path: &str) -> String {
    tr!("Nothing can be run at %@. Check the command path.", path)
}
pub fn is_variable_name(name: &str) -> bool {
    let is_start = |c: char| c == '_' || c.is_ascii_alphabetic();
    name.starts_with(is_start) && name.chars().all(|c| is_start(c) || c.is_ascii_digit())
}

const SAFETY: &str = concat!(
    "You are generating text inside ",
    brand!(),
    ". Do not invoke tools, read files, inspect the environment, access external resources, or modify anything. Use \
     only the conversation and instructions in this request."
);
const SAFETY_WITH_TOOLS: &str = concat!(
    "You are generating text inside ",
    brand!(),
    ". The only tools you may use are the MCP tools supplied with this request, and you may use them for anything \
     they offer. Do not run commands, read files, inspect the environment, access external resources, or modify \
     anything except through them."
);
pub fn safety(has_tools: bool) -> &'static str {
    if has_tools {
        SAFETY_WITH_TOOLS
    } else {
        SAFETY
    }
}

/// The files one turn wrote for itself.
#[derive(Clone, Debug, Default)]
pub struct TurnFiles {
    pub prompt: Option<String>,
    pub servers: Option<String>,
    pub images: Vec<String>,
}

/// Claude with no MCP server at all; an organisation's own policy makes it refuse these words.
pub fn claude_without_servers(is_managed: bool) -> Vec<String> {
    let all = ["--strict-mcp-config", "--mcp-config", r#"{"mcpServers":{}}"#];
    if is_managed {
        vec![]
    } else {
        all.map(String::from).to_vec()
    }
}
/// Answers what we ask without a prompt, so no model is called.
pub fn claude_control_words(is_managed: bool) -> Vec<String> {
    let all = "-p --input-format stream-json --output-format stream-json --verbose --no-session-persistence";
    all.split(' ').map(String::from).chain(claude_without_servers(is_managed)).collect()
}

/// What a turn's command is started with. Codex is not among them: it is talked to as a server.
pub fn words(
    kind: Installed,
    model: &str,
    effort: Option<&str>,
    files: &TurnFiles,
    handles: &[String],
    rounds: Option<usize>,
    workspace: &str,
    is_managed: bool,
) -> Vec<String> {
    let own = |all: &[&str]| -> Vec<String> { all.iter().map(|w| w.to_string()).collect() };
    let mut words = match kind {
        Installed::Codex => return vec![],
        Installed::Claude => {
            let mut words = own(&["-p", "--model", model, "--input-format", "stream-json", "--output-format"]);
            // Its thinking is left out unless a display is named.
            words.extend(own(&["stream-json", "--thinking-display", "summarized", "--verbose"]));
            words.extend(own(&["--include-partial-messages", "--no-session-persistence", "--disable-slash-commands"]));
            // Not `--bare`, which refuses the very sign-in this route borrows.
            words.extend(own(&["--tools", "", "--no-chrome", "--system-prompt", safety(files.servers.is_some())]));
            match &files.servers {
                Some(path) => words.extend(super::servers::claude_words(path, handles, rounds)),
                None => {
                    words.extend(own(&["--disallowedTools", "*", "--max-turns", "1"]));
                    words.extend(claude_without_servers(is_managed));
                }
            }
            words
        }
        Installed::OpenCode => {
            let model = effort.map_or(model.to_string(), |effort| format!("{model}#{effort}"));
            // With a title it need not ask a model for one.
            let mut words = own(&["run", "--standalone", "--format", "json", "--thinking", "--agent", AGENT]);
            words.extend(own(&["--model", &model, "--title", brand!()]));
            words.extend(files.images.iter().flat_map(|file| ["--file".to_string(), file.clone()]));
            return words;
        }
        Installed::Grok => {
            let prompt = files.prompt.as_deref().unwrap_or("");
            let mut words = own(&["--prompt-file", prompt, "--output-format", "streaming-messages-json"]);
            words.extend(own(&["--include-partial-messages", "--model", model, "--max-turns", "1", "--no-subagents"]));
            words.extend(own(&["--disable-web-search", "--no-plan", "--permission-mode", "dontAsk", "--tools", ""]));
            words.extend(own(&["--deny", "*", "--disallowed-tools", "Agent", "--sandbox", "workspace", "--verbatim"]));
            words.extend(own(&["--cwd", workspace, "--rules", SAFETY]));
            words
        }
        Installed::Cursor => {
            let start = ["-p", "--mode", "ask", "--trust", "--workspace", workspace, "--model", model];
            let mut words = own(&start);
            words.extend(own(&["--output-format", "stream-json", "--stream-partial-output"]));
            return words;
        }
    };
    if let Some(effort) = effort {
        words.extend(own(&["--effort", effort]));
    }
    words
}

/// The whole conversation as one text, for commands that keep none of their own.
pub fn prompt(request: &super::Request, has_tools: bool) -> String {
    let mut parts = vec![safety(has_tools).to_string()];
    let instructions = request.instructions.as_deref().map(str::trim).filter(|t| !t.is_empty());
    parts.extend(instructions.map(|text| format!("Instructions:\n{text}")));
    for message in &request.messages {
        let role = ["System instructions", "User", "Assistant", "Tool result"][message.role as usize];
        if !message.text.trim().is_empty() {
            parts.push(format!("{role}:\n{}", message.text.trim()));
        }
    }
    parts.join("\n\n")
}
