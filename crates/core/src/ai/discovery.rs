//! Asking a provider which models it has, and finding one among them.

use super::connection::{host_of, split};
use super::{Connection, ProviderKind, ReasoningOptions, LADDER};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// None when the catalog doesn't say; OpenRouter lists `text`, `image`, `file`, `audio`.
    pub input_modalities: Option<Vec<String>>,
    pub reasoning_options: Option<ReasoningOptions>,
    pub max_output_tokens: Option<u32>,
}

impl Model {
    pub fn new(id: &str, name: &str) -> Self {
        Self { id: id.into(), name: name.into(), ..Default::default() }
    }
    pub fn accepts_images(&self) -> Option<bool> {
        self.input_modalities.as_ref().map(|all| all.iter().any(|m| m == "image"))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub is_gemini: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Malformed,
    RejectedKey,
    Unavailable,
    Unsupported,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::Malformed => tr!("The provider returned an unreadable model list."),
            Self::RejectedKey => tr!("The API key was rejected. Check it and try again."),
            Self::Unavailable => tr!("The provider could not load models right now."),
            Self::Unsupported => tr!("This endpoint does not expose a model list."),
        })
    }
}

/// Adds a header, taking the place of one with the same name in any case.
pub fn set_header(headers: &mut BTreeMap<String, String>, name: &str, value: &str) {
    headers.retain(|k, _| !k.eq_ignore_ascii_case(name));
    headers.insert(name.into(), value.into());
}

pub fn query(
    provider: ProviderKind,
    base_url: &str,
    key: &str,
    app: &str,
    own: &BTreeMap<String, String>,
) -> Query {
    let is_gemini =
        provider == ProviderKind::Gemini && host_of(base_url) == host_of(ProviderKind::Gemini.default_base_url());
    let mut headers = BTreeMap::new();
    let mut set = |name: &str, value: &str| set_header(&mut headers, name, value);
    set("Accept", "application/json");
    if provider == ProviderKind::Anthropic {
        set("anthropic-version", "2023-06-01");
    }
    if !key.is_empty() {
        match provider {
            ProviderKind::Anthropic => set("x-api-key", key),
            _ if is_gemini => set("x-goog-api-key", key),
            _ => set("Authorization", &format!("Bearer {key}")),
        }
    }
    if provider == ProviderKind::OpenRouter {
        set("X-OpenRouter-Title", app);
    }
    for (name, value) in own {
        set(name, value);
    }
    Query { url: catalog_url(provider, base_url, is_gemini), headers, is_gemini }
}

fn catalog_url(provider: ProviderKind, base_url: &str, is_gemini: bool) -> String {
    let (origin, mut path, query) = split(base_url);
    for ending in ["/chat/completions", "/responses", "/v1/messages", "/messages"] {
        if let Some(shorter) = path.strip_suffix(ending) {
            path = shorter.into();
            break;
        }
    }
    let with = |name: &str| {
        let mut items: Vec<String> = query
            .trim_start_matches('?')
            .split('&')
            .filter(|item| !item.is_empty() && item.split('=').next() != Some(name))
            .map(String::from)
            .collect();
        items.push(format!("{name}=1000"));
        format!("?{}", items.join("&"))
    };
    match provider {
        _ if is_gemini => {
            format!("{origin}{}/models{}", path.strip_suffix("/openai").unwrap_or(&path), with("pageSize"))
        }
        ProviderKind::Anthropic => format!("{origin}{path}/v1/models{}", with("limit")),
        ProviderKind::OpenRouter => format!("{origin}{path}/models/user{query}"),
        _ => format!("{origin}{path}/models{query}"),
    }
}

pub fn decode(data: &[u8], is_gemini: bool) -> Result<Vec<Model>, Problem> {
    let json: Value = serde_json::from_slice(data).map_err(|_| Problem::Malformed)?;
    let key = if is_gemini { "models" } else { "data" };
    let list = json.get(key).and_then(Value::as_array).ok_or(Problem::Malformed)?;
    let mut models = vec![];
    for entry in list {
        let given = |key: &str| entry.get(key).and_then(Value::as_str);
        if is_gemini {
            let name = given("name").ok_or(Problem::Malformed)?;
            let methods = entry.get("supportedGenerationMethods").and_then(Value::as_array);
            if methods.is_some_and(|all| all.iter().any(|m| m == "generateContent")) {
                let id = name.strip_prefix("models/").unwrap_or(name);
                models.push(Model::new(id, given("displayName").unwrap_or(id)));
            }
            continue;
        }
        let id = given("id").ok_or(Problem::Malformed)?;
        // A shape we cannot read is dropped, never the entry.
        let max = entry.get("max_tokens").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
        models.push(Model {
            id: id.into(),
            name: given("name").or(given("display_name")).unwrap_or(id).into(),
            input_modalities: entry.pointer("/architecture/input_modalities").and_then(texts),
            reasoning_options: reasoning(entry),
            max_output_tokens: max,
        });
    }
    let mut seen = HashSet::new();
    models.retain_mut(|model| {
        model.id = model.id.trim().into();
        model.name = model.name.trim().into();
        if model.name.is_empty() {
            model.name = model.id.clone();
        }
        !model.id.is_empty() && seen.insert(model.id.clone())
    });
    Ok(models)
}

fn texts(value: &Value) -> Option<Vec<String>> {
    value.as_array()?.iter().map(|v| v.as_str().map(String::from)).collect()
}

fn reasoning(entry: &Value) -> Option<ReasoningOptions> {
    if let Some(reasoning) = entry.get("reasoning").filter(|r| r.is_object()) {
        return Some(ReasoningOptions {
            efforts: reasoning.get("supported_efforts").and_then(texts).unwrap_or_default(),
            default_effort: reasoning.get("default_effort").and_then(Value::as_str).map(Into::into),
        });
    }
    let effort = entry.pointer("/capabilities/effort")?.as_object()?;
    let supported = |level: &&str| effort.get(*level).and_then(|l| l.get("supported")) == Some(&Value::Bool(true));
    Some(ReasoningOptions {
        efforts: LADDER.iter().copied().filter(supported).map(Into::into).collect(),
        default_effort: None,
    })
}

pub struct Found {
    pub query: String,
    pub available: usize,
    pub matches: Vec<Model>,
}

pub fn search(models: &[Model], query: &str, excluding: &BTreeSet<String>) -> Found {
    let query = query.trim().to_string();
    let mut matches: Vec<Model> = models.iter().filter(|m| !excluding.contains(&m.id)).cloned().collect();
    let available = matches.len();
    if !query.is_empty() {
        let wanted = query.to_lowercase();
        let rank = |model: &Model| {
            let (id, name) = (model.id.to_lowercase(), model.name.to_lowercase());
            let tests = [
                id == wanted,
                name == wanted,
                id.starts_with(&wanted),
                name.starts_with(&wanted),
                id.contains(&wanted),
                name.contains(&wanted),
            ];
            tests.iter().position(|hit| *hit)
        };
        matches.retain(|m| rank(m).is_some());
        matches.sort_by_key(rank);
    }
    Found { query, available, matches }
}

/// An id outranks a display name, as in the search, so Enter adds the top row.
pub fn exact<'a>(models: &'a [Model], query: &str) -> Option<&'a Model> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }
    let by_id = models.iter().find(|m| m.id.to_lowercase() == query);
    by_id.or_else(|| models.iter().find(|m| m.name.to_lowercase() == query))
}

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    WaitingForKey,
    Loading,
    Loaded(Vec<Model>),
    Failed { message: String, allows_manual_entry: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footer {
    Available(usize),
    Filtered(usize, usize),
    AllAdded,
    ManualEntry,
}

impl State {
    pub fn allows_manual_entry(&self) -> bool {
        match self {
            Self::Loaded(models) => models.is_empty(),
            Self::Failed { allows_manual_entry, .. } => *allows_manual_entry,
            _ => false,
        }
    }
    pub fn present(&self, query: &str, excluding: &BTreeSet<String>) -> (Option<Found>, Option<Footer>) {
        let models = match self {
            Self::Loaded(models) if !models.is_empty() => models,
            _ => return (None, self.allows_manual_entry().then_some(Footer::ManualEntry)),
        };
        let found = search(models, query, excluding);
        let footer = match found.available {
            0 => Footer::AllAdded,
            n if found.query.is_empty() => Footer::Available(n),
            n => Footer::Filtered(found.matches.len(), n),
        };
        (Some(found), Some(footer))
    }
}

impl Connection {
    /// Takes what a catalog says of the models already here, and leaves what the reader declared.
    pub fn adopt(&mut self, catalog: &[Model]) {
        for entry in catalog.iter().filter(|e| self.models.contains(&e.id)).cloned().collect::<Vec<_>>() {
            if let Some(limit) = entry.max_output_tokens {
                self.output_limits.get_or_insert_default().insert(entry.id.clone(), limit);
            }
            let known = self.reasoning_options.as_ref().is_some_and(|all| all.contains_key(&entry.id));
            let Some(options) = entry.reasoning_options.filter(|o| !known && !o.efforts.is_empty()) else { continue };
            if self.takes_declared_levels() {
                self.declare_levels(&options.efforts, &entry.id);
            } else {
                self.reasoning_options.get_or_insert_default().insert(entry.id, options);
            }
        }
    }
}
