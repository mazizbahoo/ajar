//! `ajar://` links: what each one means, what it carries, and which of them ask first.

use crate::hotkeys::HotKeyAction;
use crate::launcher::{CommandId, SystemAction, WindowCommand};
use crate::window_management::sizes::{CustomWindowSize, Dimension, Offset, Position, Unit};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub const SEARCH_HOST: &str = "search";
pub const WINDOW_SIZE_HOST: &str = "window-size";
const NOTE_HOST: &str = "note";
const CHAT_HOST: &str = "chat";
/// In bytes, for one character can carry any number of combining marks.
pub const MOST_BYTES: usize = 65_536;
const SUMMARY: usize = 160;

type Texts = BTreeMap<String, String>;

#[derive(Debug, Clone, PartialEq)]
pub enum DeepLink {
    Launcher(Option<String>),
    /// `<kind>/<id>` for the row `<kind>:<id>`, run as its shortcut would.
    Entry(HotKeyAction, Input),
    Settings(String),
    /// By its file name, which is all a note is known by.
    Note(String),
    Chat(Uuid),
    WindowSize(CustomWindowSize),
}

/// Where a link came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Outside,
    /// One of the user's own quicklinks, chosen here.
    Own,
}
impl Source {
    /// A quicklink that reached a quicklink could reach itself, for ever.
    pub fn may_run(self, action: &HotKeyAction) -> bool {
        self == Self::Outside || !matches!(action, HotKeyAction::Quicklink(_))
    }
}

pub fn has_scheme(link: &str, scheme: &str) -> bool {
    link.trim().split_once(':').is_some_and(|(s, _)| s.eq_ignore_ascii_case(scheme))
}

impl DeepLink {
    pub fn parse(link: &str, scheme: &str) -> Option<Self> {
        if !has_scheme(link, scheme) {
            return None;
        }
        let rest = link.trim().split_once(':')?.1;
        let rest = rest.strip_prefix("//").unwrap_or(rest);
        let rest = rest.split_once('#').map_or(rest, |(r, _)| r);
        let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (host, path) = place.split_once('/').unwrap_or((place, ""));
        let (host, path) = (decoded(host)?.to_lowercase(), decoded(path)?);
        let input = Input::from_query(query)?;
        match (host.as_str(), path.is_empty()) {
            ("" | SEARCH_HOST, true) => Some(Self::Launcher(input.fallback_text)),
            ("settings", false) => (!path.contains('/')).then(|| Self::Settings(path.to_lowercase())),
            // Neither slash may lead out of the folder.
            (NOTE_HOST, false) => (!path.contains(['/', '\\']) && path != "." && path != "..").then_some(Self::Note(path)),
            (CHAT_HOST, false) => Uuid::parse_str(&path).ok().map(Self::Chat),
            (WINDOW_SIZE_HOST, true) => match &input.arguments {
                Some(Arguments::Named(fields)) => window_size(fields).map(Self::WindowSize),
                _ => None,
            },
            (_, true) => None,
            _ => {
                let action = HotKeyAction::from_entry_id(&format!("{host}:{path}"))?;
                // Somebody else's program gets what this link can say and no more, so anything extra spoils it.
                let is_strict = matches!(action, HotKeyAction::ExtensionCommand(_));
                let named = |item: &str| ["fallbacktext", "arguments"].contains(&item.split('=').next().unwrap_or_default().to_lowercase().as_str());
                let is_plain = query.is_empty() || !query.contains('&') && named(query);
                (!is_strict || is_plain).then_some(Self::Entry(action, input))
            }
        }
    }

    /// None for a row no link can run, so one that was copied always resolves.
    pub fn of_entry(entry: &str, scheme: &str, input: &Input) -> Option<String> {
        HotKeyAction::from_entry_id(entry)?;
        let (kind, id) = entry.split_once(':')?;
        if input.values().any(|(_, v)| v.len() > MOST_BYTES) {
            return None;
        }
        let query = input.query();
        Some(format!("{scheme}://{kind}/{}{}{query}", encoded(id, IN_PATH), if query.is_empty() { "" } else { "?" }))
    }
    pub fn of_note(name: &str, scheme: &str) -> String {
        format!("{scheme}://{NOTE_HOST}/{}", encoded(name, IN_PATH))
    }
    pub fn of_chat(id: Uuid, scheme: &str) -> String {
        format!("{scheme}://{CHAT_HOST}/{id}")
    }
}

// ---- What a link carries

#[derive(Debug, Clone, PartialEq)]
pub enum Arguments {
    Named(Texts),
    Positional(Vec<String>),
}
/// One object fills an editor; a list of them is a batch to add.
#[derive(Debug, Clone, PartialEq)]
pub enum Context {
    Fields(Texts),
    List(Vec<Texts>),
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Input {
    pub fallback_text: Option<String>,
    pub arguments: Option<Arguments>,
    pub context: Option<Context>,
}

impl Input {
    pub fn text(text: &str) -> Self {
        Self { fallback_text: Some(text.into()), ..Self::default() }
    }
    pub fn named<K: Into<String>, V: Into<String>>(values: impl IntoIterator<Item = (K, V)>) -> Self {
        let values = values.into_iter().map(|(k, v)| (k.into(), v.into())).collect();
        Self { arguments: Some(Arguments::Named(values)), ..Self::default() }
    }
    pub fn positional<V: Into<String>>(values: impl IntoIterator<Item = V>) -> Self {
        Self { arguments: Some(Arguments::Positional(values.into_iter().map(Into::into).collect())), ..Self::default() }
    }
    /// None when something in it is malformed or too long: the link fails rather than run without it.
    pub fn from_query(query: &str) -> Option<Self> {
        let mut input = Self::default();
        for item in query.split('&') {
            let (name, value) = item.split_once('=').unwrap_or((item, ""));
            let (name, value) = (decoded(name)?, decoded(value)?);
            if value.is_empty() {
                continue;
            }
            if value.len() > MOST_BYTES {
                return None;
            }
            match name.to_lowercase().as_str() {
                "fallbacktext" => input.fallback_text = Some(value),
                "arguments" => {
                    input.arguments = Some(match serde_json::from_str(&value).ok()? {
                        Value::Object(o) => Arguments::Named(texts(&o)?),
                        Value::Array(a) => Arguments::Positional(a.iter().map(text_of).collect::<Option<_>>()?),
                        _ => return None,
                    })
                }
                "context" => {
                    input.context = Some(match serde_json::from_str(&value).ok()? {
                        Value::Object(o) => Context::Fields(texts(&o)?),
                        Value::Array(a) => Context::List(a.iter().map(|v| texts(v.as_object()?)).collect::<Option<_>>()?),
                        _ => return None,
                    })
                }
                _ => {}
            }
        }
        Some(input)
    }
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
    pub fn context_fields(&self) -> Option<&Texts> {
        match &self.context {
            Some(Context::Fields(fields)) => Some(fields),
            _ => None,
        }
    }
    fn values(&self) -> impl Iterator<Item = (&'static str, String)> {
        let json = |v: serde_json::Result<String>| v.unwrap_or_default();
        let arguments = self.arguments.as_ref().map(|a| match a {
            Arguments::Named(v) => json(serde_json::to_string(v)),
            Arguments::Positional(v) => json(serde_json::to_string(v)),
        });
        let context = self.context.as_ref().map(|c| match c {
            Context::Fields(v) => json(serde_json::to_string(v)),
            Context::List(v) => json(serde_json::to_string(v)),
        });
        let all = [("arguments", arguments), ("fallbackText", self.fallback_text.clone()), ("context", context)];
        all.into_iter().filter_map(|(name, v)| Some((name, v?)))
    }
    /// Reads back as the same input, whoever hands the link on.
    pub fn query(&self) -> String {
        self.values().map(|(name, v)| format!("{name}={}", encoded(&v, ""))).collect::<Vec<_>>().join("&")
    }
    /// How much of it `summary` leaves out.
    pub fn unshown(&self) -> usize {
        self.full().chars().count().saturating_sub(SUMMARY)
    }
    /// What wins over the rest comes first. A long gap would push something out of sight, so there is none.
    fn full(&self) -> String {
        let all = self.values().map(|(_, v)| v).collect::<Vec<_>>().join(" · ");
        all.split_whitespace().collect::<Vec<_>>().join(" ")
    }
    /// For someone to check before they let it run.
    pub fn summary(&self) -> String {
        let full = self.full();
        let mut cut: String = full.chars().take(SUMMARY).collect();
        if cut.len() < full.len() {
            cut.push('…');
        }
        cut
    }
    /// Each value under the id of the field it belongs in. A name fills the first field that has it.
    pub fn field_values(&self, names: &[&str], id: impl Fn(usize) -> String) -> Texts {
        let first = |t: &String| Arguments::Positional(vec![t.clone()]);
        match self.arguments.clone().or(self.fallback_text.as_ref().map(first)) {
            None => Texts::new(),
            Some(Arguments::Positional(values)) => values.into_iter().take(names.len()).enumerate().map(|(i, v)| (id(i), v)).collect(),
            Some(Arguments::Named(values)) => {
                let mut taken = BTreeSet::new();
                let own = |(i, name): (usize, &&str)| Some((id(i), values.get(*name).filter(|_| taken.insert(name.to_string()))?.clone()));
                names.iter().enumerate().filter_map(own).collect()
            }
        }
    }
}

/// A value as a field would hold it. One inside another has no text.
fn text_of(v: &Value) -> Option<String> {
    match v {
        Value::Null => Some(String::new()),
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(match n.as_f64().filter(|f| n.is_f64() && f.fract() == 0.0 && f.abs() < 1e15) {
            Some(whole) => format!("{whole:.0}"),
            None => n.to_string(),
        }),
        _ => None,
    }
}
fn texts(o: &Map<String, Value>) -> Option<Texts> {
    o.iter().map(|(k, v)| Some((k.clone(), text_of(v)?))).collect()
}

/// `1200` is points and `60%` a share of the screen. What is out of range is refused, never clamped.
pub fn window_size(fields: &Texts) -> Option<CustomWindowSize> {
    let side = |name: &str| {
        let text = fields.get(name)?.trim();
        let (digits, unit) = text.strip_suffix('%').map_or((text, Unit::Points), |d| (d, Unit::Percent));
        let value = unit.parse(digits)?;
        let side = Dimension::new(value, unit);
        (side.value == value).then_some(side)
    };
    let shift = |name: &str| match fields.get(name) {
        None => Some(0),
        Some(v) => v.parse::<i64>().ok().filter(|v| (-4000..=4000).contains(v)),
    };
    let anchor = match fields.get("anchor") {
        None => Position::Center,
        Some(v) => serde_json::from_value(v.to_lowercase().into()).ok()?,
    };
    let offset = Offset::new(shift("x")?, shift("y")?);
    Some(CustomWindowSize { width: side("width")?, height: side("height")?, anchor, offset, ..CustomWindowSize::new("") })
}

// ---- Asking first

/// Input always asks: text a page chose is one Enter from running wherever it lands.
pub fn asks(action: &HotKeyAction, input: &Input) -> bool {
    !input.is_empty()
        || match action {
            HotKeyAction::Command(id) => command_asks(*id),
            HotKeyAction::TogglePalette | HotKeyAction::Dictation | HotKeyAction::SettingsPane(_) => false,
            HotKeyAction::App(_)
            | HotKeyAction::CustomCommand(_)
            | HotKeyAction::SystemAction(_)
            | HotKeyAction::WindowCommand(_)
            | HotKeyAction::CustomWindowSize(_)
            | HotKeyAction::WindowLayout(_)
            | HotKeyAction::WindowRoom(_)
            | HotKeyAction::Quicklink(_)
            | HotKeyAction::QuickAction(_)
            | HotKeyAction::ExtensionCommand(_)
            | HotKeyAction::Snippet(_) => true,
        }
}
/// Every command is named, so a new one has to be judged before it builds.
fn command_asks(id: CommandId) -> bool {
    use CommandId::*;
    match id {
        FixGrammar | Rewrite | Translate | Summarize | PasteSequentially | OpenCamera | JoinNextMeeting | CopyMeetingLink
        | OpenInCalendar | CaptureWindowLayout | OpenInBrowser | RunShellCommand | SwitchToPreviousRoom | TidyCurrentRoom | Quit => true,
        QuickAI | AiChat | CalculatorHistory | ClipboardHistory | SearchEmoji | SearchFiles | SearchMenuItems | SwitchWindows
        | SwitchWindowsBackwards | CreateCustomCommand | SearchCustomCommands | Define | MySchedule | CreateEvent | ShowNotes
        | CreateNote | SearchNotes | CreateWindowLayout | SwitchRoom | CreateRoom | CreateQuicklink | SearchQuicklinks
        | ImportQuicklinks | ExportQuicklinks | SearchSnippets | CreateSnippet | ExportSettings | ImportSettings
        | ImportFromRaycast | CheckForUpdates | Settings | About | ManageWidgets | Support => false,
    }
}
/// What Always Allow remembers: the row, with the exact input where there is any.
pub fn consent_key(entry: &str, input: &Input) -> String {
    // Encoded, so the first `?` is always where the input starts.
    let row = encoded(entry, IN_PATH);
    match input.query() {
        q if q.is_empty() => row,
        q => format!("{row}?{q}"),
    }
}
pub fn consent_parts(key: &str) -> Option<(String, Input)> {
    let (row, query) = key.split_once('?').unwrap_or((key, ""));
    Some((decoded(row)?, Input::from_query(query)?))
}

impl HotKeyAction {
    /// The row it stands for, where that row alone says what to do.
    pub fn entry_id(&self) -> Option<String> {
        Some(match self {
            Self::TogglePalette | Self::Dictation | Self::App(_) | Self::SettingsPane(_) => return None,
            Self::Command(id) => return id.accepts_hotkey().then(|| id.raw().into()),
            Self::SystemAction(id) => SystemAction::entry_id(*id),
            Self::WindowCommand(id) => WindowCommand::entry_id(*id),
            Self::CustomWindowSize(id) => format!("{WINDOW_SIZE_HOST}:{id}"),
            Self::WindowLayout(id) => format!("{}{id}", crate::window_management::layouts::ENTRY_PREFIX),
            Self::WindowRoom(id) => format!("{}{id}", crate::window_management::rooms::ENTRY_PREFIX),
            Self::CustomCommand(id) => format!("{}{id}", crate::custom_commands::ENTRY_PREFIX),
            Self::Quicklink(id) => format!("{}{id}", crate::quicklinks::ENTRY_PREFIX),
            Self::QuickAction(id) => crate::quick_actions::Custom::entry_of(*id),
            Self::Snippet(id) => format!("{}{id}", crate::snippets::Stored::PREFIX),
            Self::ExtensionCommand(id) => id.entry_id(),
        })
    }
}

// ---- Percent encoding

const IN_PATH: &str = "!$&'()*+,/:=@";

pub fn encoded(text: &str, also: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) || also.as_bytes().contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
/// None for what is no text. A lone `%` stands for itself.
pub fn decoded(text: &str) -> Option<String> {
    let (b, mut out, mut i) = (text.as_bytes(), vec![], 0);
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).filter(|h| b[i] == b'%' && h.iter().all(u8::is_ascii_hexdigit));
        match hex.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()) {
            Some(byte) => (out.push(byte), i += 3).1,
            None => (out.push(b[i]), i += 1).1,
        }
    }
    String::from_utf8(out).ok()
}
