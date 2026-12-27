//! An extension's `package.json`.

use crate::deeplink::{Arguments, Input};
use super::is_name;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    View,
    NoView,
    MenuBar,
}
impl Mode {
    pub fn raw(self) -> &'static str {
        match self {
            Self::View => "view",
            Self::NoView => "no-view",
            Self::MenuBar => "menu-bar",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub title: String,
    pub description: String,
    /// The team's name, or else the author's.
    pub owner: String,
    pub author: String,
    /// A file in `assets`, or an emoji.
    pub icon: Option<String>,
    pub commands: Vec<Command>,
    pub preferences: Vec<Preference>,
    /// None when it doesn't say, which among published ones means a Mac.
    pub platforms: Option<Vec<String>>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub name: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: String,
    pub icon: Option<String>,
    pub mode: Mode,
    /// Seconds between two runs in the background.
    pub interval: Option<u64>,
    pub keywords: Vec<String>,
    pub arguments: Vec<Argument>,
    pub preferences: Vec<Preference>,
    pub disabled_by_default: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Argument {
    pub name: String,
    pub placeholder: String,
    pub is_password: bool,
    pub is_required: bool,
    /// Title and value of what can be chosen. Empty where one types.
    pub options: Vec<(String, String)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreferenceKind {
    Text,
    Password,
    Check,
    Dropdown,
    App,
    File,
    Folder,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Preference {
    pub name: String,
    pub title: String,
    pub description: String,
    pub kind: PreferenceKind,
    pub is_required: bool,
    pub placeholder: String,
    pub default: Option<Value>,
    /// What stands beside a checkbox.
    pub label: String,
    pub options: Vec<(String, String)>,
}

/// A value of its own for each system, or one for all.
fn here(v: &Value) -> Option<&Value> {
    match v {
        Value::Null => None,
        Value::Object(o) if o.contains_key("Windows") || o.contains_key("macOS") => o.get("Windows"),
        v => Some(v),
    }
}
fn text(v: &Value) -> Option<String> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned)
}
fn options(v: &Value) -> Vec<(String, String)> {
    let all = v.as_array().into_iter().flatten();
    all.filter_map(|o| {
        let value = o["value"].as_str()?.to_owned();
        Some((o["title"].as_str().unwrap_or(&value).to_owned(), value))
    })
    .collect()
}
fn list<'a>(v: &'a Value) -> impl Iterator<Item = &'a Value> {
    v.as_array().into_iter().flatten()
}

/// `90s`, `1m`, `12h`, `1d`, and no more often than once a minute.
pub fn interval(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let n: u64 = text[..split].parse().ok()?;
    let unit = match text[split..].trim() {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86400,
        _ => return None,
    };
    (n > 0).then(|| n.saturating_mul(unit).clamp(60, 365 * 86400))
}

impl Manifest {
    pub fn parse(json: &str) -> Option<Self> {
        let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
        let name = text(&v["name"])?;
        // `author` is a handle here; in any other package it may be an object.
        let author = text(&v["author"]).or_else(|| text(&v["author"]["name"])).unwrap_or_default();
        let owner = text(&v["owner"]).unwrap_or_else(|| author.clone());
        let commands: Vec<_> = list(&v["commands"]).filter_map(Command::parse).collect();
        if commands.is_empty() {
            return None;
        }
        Some(Self {
            id: super::id_of(&owner, &name),
            title: text(&v["title"]).unwrap_or_else(|| name.clone()),
            description: text(&v["description"]).unwrap_or_default(),
            icon: text(&v["icon"]),
            preferences: list(&v["preferences"]).filter_map(Preference::parse).collect(),
            platforms: v["platforms"].as_array().map(|a| a.iter().filter_map(text).collect()),
            name,
            owner,
            author,
            commands,
        })
    }
    pub fn command(&self, name: &str) -> Option<&Command> {
        self.commands.iter().find(|c| c.name == name)
    }
    /// The extension's own, then the command's.
    pub fn preferences_of<'a>(&'a self, command: &'a Command) -> impl Iterator<Item = &'a Preference> {
        self.preferences.iter().chain(&command.preferences)
    }
    /// Required ones that nothing answers. A check is always answered.
    pub fn missing<'a>(&'a self, command: &'a Command, set: &Values) -> Vec<&'a Preference> {
        let open = |of: &str, all: &'a [Preference]| -> Vec<&'a Preference> {
            all.iter().filter(|p| p.is_required && p.kind != PreferenceKind::Check && set.of(of, p).is_none()).collect()
        };
        [open("", &self.preferences), open(&command.name, &command.preferences)].concat()
    }
    /// What `getPreferenceValues` answers.
    pub fn values(&self, command: &Command, set: &Values) -> Map<String, Value> {
        let mut all = Map::new();
        for (of, list) in [("", &self.preferences), (command.name.as_str(), &command.preferences)] {
            for p in list {
                let value = set.of(of, p).or_else(|| match p.kind {
                    PreferenceKind::Check => Some(json!(false)),
                    // An extension reads an empty field as text.
                    PreferenceKind::Text | PreferenceKind::Password if !p.is_required => Some(json!("")),
                    _ => None,
                });
                if let Some(value) = value {
                    all.insert(p.name.clone(), value);
                }
            }
        }
        all
    }
}
impl Argument {
    /// What the extension gets for these words. A choice is known by its title or its value.
    fn value(&self, text: &str) -> Option<String> {
        if text.trim().is_empty() {
            return None;
        }
        match self.options.is_empty() {
            true => Some(text.into()),
            false => self.options.iter().find(|(title, value)| title == text || value == text).map(|(_, v)| v.clone()),
        }
    }
}
impl Command {
    /// What a link may hand over: only declared fields that aren't secret, and nothing at all when one of them is wrong.
    /// Plain text goes to the one field one types in, if there is just one.
    pub fn arguments_of(&self, input: &Input) -> Option<BTreeMap<String, String>> {
        if input.context.is_some() {
            return None;
        }
        match (&input.arguments, &input.fallback_text) {
            (None, None) => Some(BTreeMap::new()),
            (Some(Arguments::Named(values)), None) => {
                let own = |(name, text): (&String, &String)| {
                    let field = self.arguments.iter().find(|a| a.name == *name && !a.is_password)?;
                    let value = if field.options.is_empty() { text.clone() } else { field.value(text)? };
                    Some((name.clone(), value))
                };
                values.iter().map(own).collect()
            }
            (None, Some(text)) => {
                let mut typed = self.arguments.iter().filter(|a| a.options.is_empty() && !a.is_password);
                let field = typed.next().filter(|_| typed.next().is_none())?;
                Some([(field.name.clone(), text.clone())].into())
            }
            _ => None,
        }
    }
    /// Of what is typed in its fields, what a copied link carries.
    pub fn link_arguments(&self, typed: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let own = |a: &Argument| Some((a.name.clone(), typed.get(&a.name).filter(|t| !a.is_password && a.value(t).is_some())?.clone()));
        self.arguments.iter().filter_map(own).collect()
    }
    fn parse(v: &Value) -> Option<Self> {
        let name = text(&v["name"]).filter(|n| is_name(n))?;
        let mode = match v["mode"].as_str() {
            Some("no-view") => Mode::NoView,
            Some("menu-bar") => Mode::MenuBar,
            _ => Mode::View,
        };
        Some(Self {
            title: text(&v["title"]).unwrap_or_else(|| name.clone()),
            subtitle: text(&v["subtitle"]),
            description: text(&v["description"]).unwrap_or_default(),
            icon: text(&v["icon"]),
            interval: v["interval"].as_str().and_then(interval).filter(|_| mode != Mode::View),
            keywords: list(&v["keywords"]).filter_map(text).collect(),
            arguments: list(&v["arguments"]).filter_map(Argument::parse).take(3).collect(),
            preferences: list(&v["preferences"]).filter_map(Preference::parse).collect(),
            disabled_by_default: v["disabledByDefault"] == true,
            name,
            mode,
        })
    }
}
impl Argument {
    fn parse(v: &Value) -> Option<Self> {
        let name = text(&v["name"])?;
        Some(Self {
            placeholder: text(&v["placeholder"]).unwrap_or_else(|| name.clone()),
            is_password: v["type"] == "password",
            is_required: v["required"] == true,
            options: if v["type"] == "dropdown" { options(&v["data"]) } else { vec![] },
            name,
        })
    }
}
impl Preference {
    fn parse(v: &Value) -> Option<Self> {
        use PreferenceKind::*;
        let name = text(&v["name"])?;
        let kind = match v["type"].as_str()? {
            "textfield" => Text,
            "password" => Password,
            "checkbox" => Check,
            "dropdown" => Dropdown,
            "appPicker" => App,
            "file" => File,
            "directory" => Folder,
            _ => return None,
        };
        let label = v["label"].as_str().unwrap_or_default().to_owned();
        let options = options(&here(&v["data"]).cloned().unwrap_or_default());
        let default = here(&v["default"]).cloned().filter(|d| d != "").or_else(|| {
            // Something is always chosen.
            (kind == Dropdown).then(|| options.first().map(|(_, v)| json!(v))).flatten()
        });
        Some(Self {
            title: text(&v["title"]).or_else(|| text(&v["label"])).unwrap_or_else(|| name.clone()),
            description: text(&v["description"]).unwrap_or_default(),
            is_required: v["required"] == true,
            placeholder: here(&v["placeholder"]).and_then(text).unwrap_or_default(),
            name,
            kind,
            default,
            label,
            options,
        })
    }
}

/// What the user chose, by command and name. The extension's own stand under the empty command.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values(BTreeMap<String, Map<String, Value>>);
impl Values {
    pub fn from_json(text: &str) -> Self {
        let Ok(Value::Object(all)) = serde_json::from_str(text) else { return Self::default() };
        Self(all.into_iter().filter_map(|(k, v)| Some((k, v.as_object()?.clone()))).collect())
    }
    pub fn to_json(&self) -> String {
        json!(self.0).to_string()
    }
    pub fn set(&mut self, command: &str, name: &str, value: Option<Value>) {
        let all = self.0.entry(command.into()).or_default();
        match value {
            Some(v) => drop(all.insert(name.into(), v)),
            None => drop(all.remove(name)),
        }
    }
    /// Set by the user, or by the extension itself. An empty text is nothing.
    pub fn of(&self, command: &str, p: &Preference) -> Option<Value> {
        let own = self.0.get(command).and_then(|all| all.get(&p.name));
        own.or(p.default.as_ref()).filter(|v| !v.is_null() && *v != "").cloned()
    }
    pub fn own(&self, command: &str, name: &str) -> Option<&Value> {
        self.0.get(command)?.get(name)
    }
}
