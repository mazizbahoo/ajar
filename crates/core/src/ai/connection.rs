use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use url::Url;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProviderKind {
    #[serde(rename = "openAI")]
    OpenAi,
    #[serde(rename = "anthropic")]
    Anthropic,
    #[serde(rename = "gemini")]
    Gemini,
    #[serde(rename = "openRouter")]
    OpenRouter,
    #[serde(rename = "openAICompatible")]
    Compatible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Chat,
    Responses,
    Anthropic,
}

/// The host of an address, in lower case.
pub fn host_of(address: &str) -> Option<String> {
    Url::parse(address.trim()).ok()?.host_str().map(|h| h.trim_matches(['[', ']']).to_lowercase())
}

impl ProviderKind {
    pub const ALL: [Self; 5] = [Self::OpenAi, Self::Anthropic, Self::Gemini, Self::OpenRouter, Self::Compatible];

    pub fn title(self) -> String {
        match self {
            Self::OpenAi => "OpenAI API".into(),
            Self::Anthropic => "Anthropic Claude".into(),
            Self::Gemini => "Google Gemini".into(),
            Self::OpenRouter => "OpenRouter".into(),
            Self::Compatible => tr!("OpenAI Compatible"),
        }
    }
    pub fn default_base_url(self) -> &'static str {
        match self {
            Self::OpenAi | Self::Compatible => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com",
            Self::Gemini => "https://generativelanguage.googleapis.com/v1beta/openai",
            Self::OpenRouter => "https://openrouter.ai/api/v1",
        }
    }
    pub fn shape(self, base_url: &str) -> Shape {
        match self {
            Self::Anthropic => Shape::Anthropic,
            Self::OpenAi if host_of(base_url).as_deref() == Some("api.openai.com") => Shape::Responses,
            _ => Shape::Chat,
        }
    }
    /// A vendor's search tool exists only on its own endpoint; OpenRouter's plugin rides any model.
    pub fn offers_web_search(self, base_url: &str) -> bool {
        match self {
            Self::OpenRouter => true,
            Self::OpenAi => self.shape(base_url) == Shape::Responses,
            Self::Anthropic => host_of(base_url).as_deref() == Some("api.anthropic.com"),
            Self::Gemini | Self::Compatible => false,
        }
    }
}

pub const NO_EFFORT: &str = "none";
pub const PROVIDER_DEFAULT: &str = "default";
pub const LADDER: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReasoningOptions {
    pub efforts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_effort: Option<String>,
}

impl ReasoningOptions {
    pub fn new(efforts: &[&str], default: Option<&str>) -> Self {
        Self { efforts: efforts.iter().map(|e| e.to_string()).collect(), default_effort: default.map(Into::into) }
    }
    /// Named as OpenRouter names it, where `none` likewise turns reasoning off entirely.
    pub fn thinking_switch() -> Self {
        Self::new(&[PROVIDER_DEFAULT, NO_EFFORT], Some(PROVIDER_DEFAULT))
    }
    pub fn resolved(&self, preferred: Option<&str>) -> Option<String> {
        let has = |effort: Option<&str>| effort.filter(|e| self.efforts.iter().any(|x| x == e)).map(String::from);
        has(preferred).or_else(|| has(self.default_effort.as_deref())).or_else(|| self.efforts.first().cloned())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub id: Uuid,
    #[serde(default)]
    pub name: String,
    pub provider: ProviderKind,
    #[serde(rename = "baseURL")]
    pub base_url: String,
    #[serde(default)]
    pub models: Vec<String>,
    /// Models the catalog marked as taking images. Only OpenRouter's says, so only it is gated.
    #[serde(default)]
    pub vision_models: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_options: Option<BTreeMap<String, ReasoningOptions>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_limits: Option<BTreeMap<String, u32>>,
}

/// What the composer can offer for a model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capabilities {
    pub images: bool,
    /// A PDF as a native block. A route with no field for one refuses it, and never drops it.
    pub documents: bool,
    pub web_search: bool,
    pub tools: bool,
}

impl Capabilities {
    pub const NONE: Self = Self { images: false, documents: false, web_search: false, tools: false };
    pub const CODEX: Self = Self { images: true, documents: false, web_search: true, tools: true };
    /// Pictures ride in its stream-json input; its own client runs our MCP servers.
    pub const CLAUDE_COMMAND: Self = Self { images: true, documents: false, web_search: false, tools: true };
    /// The model on this PC takes text only and reaches nothing.
    pub const LOCAL: Self = Self::NONE;
}

impl Connection {
    pub fn new(provider: ProviderKind) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: String::new(),
            provider,
            base_url: provider.default_base_url().into(),
            models: vec![],
            vision_models: vec![],
            reasoning_options: None,
            output_limits: None,
        }
    }
    pub fn at(mut self, base_url: &str) -> Self {
        self.base_url = base_url.into();
        self
    }
    pub fn with(mut self, models: &[&str]) -> Self {
        self.models = models.iter().map(|m| m.to_string()).collect();
        self
    }
    /// A preset pointed away from its own API is a gateway, and only a gateway takes a thinking field.
    pub fn takes_thinking_field(&self) -> bool {
        self.provider.shape(&self.base_url) == Shape::Chat && self.base_url.trim() != self.provider.default_base_url()
    }
    /// A gateway's `none` is its thinking switch, offered without a declaration.
    pub fn declarable_levels(&self) -> Vec<&'static str> {
        match self.provider {
            ProviderKind::OpenRouter => vec![],
            _ if self.takes_thinking_field() => LADDER.to_vec(),
            ProviderKind::Anthropic => LADDER[1..].to_vec(),
            ProviderKind::Gemini => vec!["minimal", "low", "medium", "high", NO_EFFORT],
            _ => LADDER.iter().copied().chain([NO_EFFORT]).collect(),
        }
    }
    /// OpenRouter's catalog names each model's levels, so every other connection takes declared ones.
    pub fn takes_declared_levels(&self) -> bool {
        !self.declarable_levels().is_empty()
    }
    pub fn options_for(&self, model: &str) -> Option<ReasoningOptions> {
        let own = self.reasoning_options.as_ref().and_then(|all| all.get(model)).cloned();
        own.or_else(|| self.takes_thinking_field().then(ReasoningOptions::thinking_switch))
    }
    /// A chat keeps the effort it was given, so one this model no longer offers is never sent.
    pub fn offered_effort(&self, effort: Option<&str>, model: &str) -> Option<String> {
        let effort = effort?;
        self.options_for(model)?.efforts.iter().any(|e| e == effort).then(|| effort.to_string())
    }
    pub fn drop_declared_levels(&mut self) {
        if self.provider != ProviderKind::OpenRouter {
            self.reasoning_options = None;
        }
    }
    pub fn declared_levels(&self, model: &str) -> BTreeSet<String> {
        let can = self.declarable_levels();
        let options = self.reasoning_options.as_ref().and_then(|all| all.get(model));
        options.into_iter().flat_map(|o| &o.efforts).filter(|e| can.contains(&e.as_str())).cloned().collect()
    }
    pub fn declare_levels<S: AsRef<str>>(&mut self, levels: &[S], model: &str) {
        let can = self.declarable_levels();
        let mut efforts: Vec<&str> = can.into_iter().filter(|e| levels.iter().any(|l| l.as_ref() == *e)).collect();
        if efforts.is_empty() {
            if let Some(all) = &mut self.reasoning_options {
                all.remove(model);
            }
            return;
        }
        if self.takes_thinking_field() {
            efforts.push(NO_EFFORT);
        }
        efforts.insert(0, PROVIDER_DEFAULT);
        let options = ReasoningOptions::new(&efforts, Some(PROVIDER_DEFAULT));
        self.reasoning_options.get_or_insert_default().insert(model.into(), options);
    }
    pub fn title(&self) -> String {
        match self.name.trim() {
            "" => self.provider.title(),
            name => name.into(),
        }
    }
    pub fn capabilities(&self, model: &str) -> Capabilities {
        Capabilities {
            images: self.provider != ProviderKind::OpenRouter || self.vision_models.iter().any(|m| m == model),
            // Only the two shapes whose bodies we write; a gateway bills the upload first.
            documents: matches!(self.provider, ProviderKind::OpenAi | ProviderKind::Anthropic),
            web_search: self.provider.offers_web_search(&self.base_url),
            tools: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    /// The server that runs models on this PC, where the original has Apple Intelligence.
    Local,
    Installed(Installed),
    Api(Uuid),
}

/// The commands other tools install, each with a login of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Installed {
    Codex,
    Claude,
    Grok,
    OpenCode,
    Cursor,
}

impl Installed {
    pub const ALL: [Self; 5] = [Self::Codex, Self::Claude, Self::Grok, Self::OpenCode, Self::Cursor];
    pub fn raw(self) -> &'static str {
        ["codex", "claude", "grok", "openCode", "cursor"][self as usize]
    }
    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.raw() == raw)
    }
}

impl Source {
    /// A stable name for settings kept by route, since a connection is only known by its id.
    pub fn key(&self) -> String {
        match self {
            Self::Local => "local".into(),
            Self::Installed(kind) => kind.raw().into(),
            Self::Api(id) => format!("api:{id}"),
        }
    }
    pub fn parse(key: &str) -> Option<Self> {
        match key.strip_prefix("api:") {
            Some(id) => Some(Self::Api(id.parse().ok()?)),
            None if key == "local" => Some(Self::Local),
            None => Installed::parse(key).map(Self::Installed),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Selection {
    pub source: Source,
    pub model: String,
    pub effort: Option<String>,
}

impl Selection {
    pub fn local(model: &str) -> Self {
        Self { source: Source::Local, model: model.into(), effort: None }
    }
    pub fn installed(kind: Installed, model: &str, effort: Option<&str>) -> Self {
        Self { source: Source::Installed(kind), model: model.into(), effort: effort.map(Into::into) }
    }
    pub fn api(connection: Uuid, model: &str, effort: Option<&str>) -> Self {
        Self { source: Source::Api(connection), model: model.into(), effort: effort.map(Into::into) }
    }
    /// The routes whose own client is the MCP client, handed servers rather than our loop.
    pub fn runs_its_own_tools(&self) -> bool {
        matches!(self.source, Source::Installed(Installed::Codex | Installed::Claude))
    }
    pub fn with_effort(&self, effort: Option<String>) -> Self {
        Self { effort: if self.is_on_device() { None } else { effort }, ..self.clone() }
    }
    /// The one route with nothing to bill and no account.
    pub fn is_on_device(&self) -> bool {
        self.source == Source::Local
    }
}

impl Serialize for Selection {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        let mut value = serde_json::Map::new();
        value.insert("model".into(), self.model.clone().into());
        if let Some(effort) = &self.effort {
            value.insert("effort".into(), effort.clone().into());
        }
        let key = match &self.source {
            Source::Api(id) => {
                value.insert("connection".into(), id.to_string().into());
                "api"
            }
            Source::Local => "local",
            Source::Installed(kind) => kind.raw(),
        };
        BTreeMap::from([(key, value)]).serialize(to)
    }
}

impl<'de> Deserialize<'de> for Selection {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        #[derive(Deserialize)]
        struct Value {
            model: String,
            effort: Option<String>,
            connection: Option<Uuid>,
        }
        let all = BTreeMap::<String, Value>::deserialize(from)?;
        for (key, value) in all {
            let source = match key.as_str() {
                "api" => Source::Api(value.connection.ok_or_else(|| D::Error::missing_field("connection"))?),
                // The name this route had before the command replaced a subscription of its own.
                "chatGPT" => Source::Installed(Installed::Codex),
                key => match Source::parse(key) {
                    Some(source) => source,
                    None => continue,
                },
            };
            return Ok(Self { source, model: value.model, effort: value.effort });
        }
        Err(D::Error::custom("no route"))
    }
}

/// One model of one HTTP service, ready to be asked.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpRoute {
    pub provider: ProviderKind,
    pub base_url: String,
    pub model: String,
    pub effort: Option<String>,
    pub disables_thinking: bool,
    pub max_output_tokens: Option<u32>,
    pub headers: BTreeMap<String, String>,
}

/// An address split into what precedes its path, the path without a trailing slash, and the query.
pub(crate) fn split(address: &str) -> (String, String, String) {
    let address = address.trim();
    let start = address.find("://").map_or(0, |i| i + 3);
    let path = address[start..].find(['/', '?', '#']).map_or(address.len(), |i| start + i);
    let end = address[path..].find(['?', '#']).map_or(address.len(), |i| path + i);
    let query = address[end..].split('#').next().unwrap_or("");
    (address[..path].into(), address[path..end].trim_end_matches('/').into(), query.into())
}

impl HttpRoute {
    pub fn new(provider: ProviderKind, base_url: &str, model: &str) -> Self {
        Self {
            provider,
            base_url: base_url.into(),
            model: model.into(),
            effort: None,
            disables_thinking: false,
            max_output_tokens: None,
            headers: BTreeMap::new(),
        }
    }
    pub fn shape(&self) -> Shape {
        self.provider.shape(&self.base_url)
    }
    pub fn requested_effort(&self) -> Option<&str> {
        self.effort.as_deref().filter(|e| *e != PROVIDER_DEFAULT)
    }
    pub fn endpoint(&self) -> String {
        let (origin, path, query) = split(&self.base_url);
        let path = match self.shape() {
            Shape::Responses if path.ends_with("/responses") => path,
            Shape::Responses => format!("{}/responses", path.strip_suffix("/chat/completions").unwrap_or(&path)),
            Shape::Chat if path.ends_with("/chat/completions") => path,
            Shape::Chat => format!("{path}/chat/completions"),
            Shape::Anthropic if path.ends_with("/messages") => path,
            Shape::Anthropic => format!("{path}/v1/messages"),
        };
        format!("{origin}{path}{query}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressProblem {
    Invalid,
    Insecure,
}

impl std::fmt::Display for AddressProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::Invalid => tr!("Enter a valid provider base URL."),
            Self::Insecure => tr!("Remote AI providers require an HTTPS base URL."),
        })
    }
}

/// Plain HTTP is accepted only for this PC, and no other scheme at all.
pub fn check_address(address: &str) -> Result<String, AddressProblem> {
    let address = address.trim();
    let url = Url::parse(address).map_err(|_| AddressProblem::Invalid)?;
    if !matches!(url.scheme(), "https" | "http") || url.host_str().is_none_or(str::is_empty) {
        return Err(AddressProblem::Invalid);
    }
    if url.scheme() != "https" && !is_loopback(address) {
        return Err(AddressProblem::Insecure);
    }
    Ok(address.into())
}
pub fn is_loopback(address: &str) -> bool {
    host_of(address).is_some_and(|host| ["localhost", "127.0.0.1", "::1"].contains(&host.as_str()))
}
/// A key is issued for one endpoint, so a changed provider or base URL leaves it behind.
pub fn same_destination(one: &Connection, other: &Connection) -> bool {
    one.provider == other.provider && one.base_url == other.base_url
}

/// What saving a connection does to its stored key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyOutcome {
    Store(String),
    Remove,
    Keep,
    Reject(String),
}

pub fn resolve_key(
    entered: &str,
    connection: &Connection,
    saved: Option<&Connection>,
    has_key: bool,
    has_headers: bool,
) -> KeyOutcome {
    let entered = entered.trim();
    if !entered.is_empty() {
        return KeyOutcome::Store(entered.into());
    }
    let optional = has_headers || is_loopback(&connection.base_url);
    if has_key && saved.is_some_and(|saved| !same_destination(connection, saved)) {
        return if optional {
            KeyOutcome::Remove
        } else {
            KeyOutcome::Reject(tr!("Enter an API key for this endpoint — the saved key stays with the old one."))
        };
    }
    if optional || has_key {
        KeyOutcome::Keep
    } else {
        KeyOutcome::Reject(tr!("Enter an API key for this remote provider."))
    }
}

/// A connection's own headers. Blank rows go, and a name repeated in any case is refused.
pub fn check_headers(rows: &[(String, String)]) -> Result<BTreeMap<String, String>, String> {
    let is_token = |c: char| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c);
    let mut headers = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for (name, value) in rows {
        let (name, value) = (name.trim(), value.trim());
        if name.is_empty() && value.is_empty() {
            continue;
        }
        if name.is_empty() || !name.chars().all(is_token) {
            return Err(tr!("“%@” is not a valid header name.", name));
        }
        if !seen.insert(name.to_lowercase()) {
            return Err(tr!("The header “%@” is listed more than once.", name));
        }
        if value.chars().any(|c| c.is_control() && c != '\t') {
            return Err(tr!("The value of “%@” contains a line break or control character.", name));
        }
        headers.insert(name.to_string(), value.to_string());
    }
    Ok(headers)
}
