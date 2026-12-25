//! Placeholders in snippets and quicklinks: `{clipboard | trim}`, `{date offset="+1d"}`, `{argument}`…
//!
//! Everything a placeholder reads comes in with the context, once, so nothing drifts while a prompt is open.

use super::Stored;
use crate::calc::date::Step;
use crate::calc::{Calendar, DateStyle, Timestamp};
use crate::date_format;
use std::collections::{BTreeMap, HashSet};
use std::str::Chars;
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

pub const DEFAULT_ARGUMENT: &str = "Argument";
const MAXIMUM_DEPTH: usize = 5;

pub type Values = BTreeMap<String, String>;

#[derive(Clone)]
pub struct Context {
    /// Most recent first: `{clipboard}` is the first.
    pub clipboard: Vec<String>,
    pub selection: String,
    pub now: Timestamp,
    /// Its style is the user's own way of writing dates.
    pub calendar: Calendar,
    /// How another place writes them, for `locale=`.
    pub style: Arc<dyn Fn(&str) -> Option<DateStyle> + Send + Sync>,
    pub uuid: Arc<dyn Fn() -> String + Send + Sync>,
}

/// An `{argument}` still without a value, and what `options=` offers for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub name: String,
    pub options: Vec<String>,
}
/// An `{argument}` a form asks for. An optional one also resolves when left empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub name: String,
    pub options: Vec<String>,
    pub is_optional: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Expanded {
    pub text: String,
    /// In characters as a reader counts them.
    pub cursor_from_end: Option<usize>,
    pub missing: Vec<Missing>,
    /// Also true for a selection read by a snippet inside this one.
    pub reads_selection: bool,
}

/// What the result needs of every value put into it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    None,
    Percent,
}

pub fn expand(record: &Stored, all: &[Stored], context: &Context, values: &Values) -> Expanded {
    let mut library: Vec<&Stored> = all.iter().filter(|s| s.snippet.is_enabled).collect();
    library.sort_by(|a, b| a.id().cmp(b.id()));
    let run = Run { library, context, values, encoding: Encoding::None };
    run.text(&record.snippet.text, &[record.id()]).finish()
}
/// A template that is no snippet; `{snippet:…}` has nothing to name there and stays as written.
pub fn expand_text(text: &str, context: &Context, values: &Values, encoding: Encoding) -> Expanded {
    Run { library: vec![], context, values, encoding }.text(text, &[]).finish()
}

/// The arguments a template asks for, in the order written.
pub fn declared_arguments(text: &str) -> Vec<Declared> {
    let tokens: Vec<Argument> = segments(text)
        .into_iter()
        .filter_map(|s| match s {
            Segment::Value(Value::Argument(a), ..) => Some(a),
            _ => None,
        })
        .collect();
    // A default stands for its own token only, so one written without it still has to be asked for.
    let owed: HashSet<&str> = tokens.iter().filter(|a| a.default.is_none()).map(|a| a.name.as_str()).collect();
    let mut seen = HashSet::new();
    tokens
        .iter()
        .filter(|a| seen.insert(a.name.as_str()))
        .map(|a| Declared { name: a.name.clone(), options: a.options.clone(), is_optional: !owed.contains(a.name.as_str()) })
        .collect()
}

// ---- Expanding

#[derive(Default)]
struct Expansion {
    text: String,
    /// In bytes, always between two characters.
    cursor: Option<usize>,
    missing: Vec<Missing>,
    reads_selection: bool,
}
impl Expansion {
    fn miss(&mut self, m: Missing) {
        if self.missing.iter().all(|have| have.name != m.name) {
            self.missing.push(m);
        }
    }
    fn append(&mut self, nested: Expansion) {
        let at = self.text.len();
        self.cursor = self.cursor.or(nested.cursor.map(|c| at + c));
        self.text += &nested.text;
        self.reads_selection |= nested.reads_selection;
        nested.missing.into_iter().for_each(|m| self.miss(m));
    }
    fn finish(self) -> Expanded {
        let cursor_from_end = self.cursor.map(|c| self.text.graphemes(true).count() - self.text[..c].graphemes(true).count());
        Expanded { text: self.text, cursor_from_end, missing: self.missing, reads_selection: self.reads_selection }
    }
}

struct Run<'a> {
    library: Vec<&'a Stored>,
    context: &'a Context,
    values: &'a Values,
    encoding: Encoding,
}
impl Run<'_> {
    /// `open` holds the snippets this one stands in, and itself.
    fn text(&self, text: &str, open: &[&str]) -> Expansion {
        let mut out = Expansion::default();
        for segment in segments(text) {
            match segment {
                Segment::Literal(s) => out.text += s,
                Segment::Cursor => out.cursor = out.cursor.or(Some(out.text.len())),
                Segment::Value(value, modifiers, source) => {
                    let value = match value {
                        Value::Clipboard(n) => self.context.clipboard.get(n).cloned().unwrap_or_default(),
                        Value::Selection => {
                            out.reads_selection = true;
                            self.context.selection.clone()
                        }
                        Value::Date(d) => self.date(&d),
                        Value::Uuid => (self.context.uuid)(),
                        Value::Argument(a) => match self.values.get(&a.name).cloned().or(a.default) {
                            Some(v) => v,
                            None => {
                                out.text += source;
                                out.miss(Missing { name: a.name, options: a.options });
                                continue;
                            }
                        },
                    };
                    out.text += &self.modified(value, &modifiers);
                }
                Segment::Snippet(key, source) => {
                    let target = self.named(&key).filter(|t| open.len() <= MAXIMUM_DEPTH && !open.contains(&t.id()));
                    match target {
                        Some(t) => out.append(self.text(&t.snippet.text, &[open, &[t.id()]].concat())),
                        None => out.text += source,
                    }
                }
            }
        }
        out
    }
    /// By name first, then by keyword. The library is in the order of its files, so twins resolve the same way each time.
    fn named(&self, key: &str) -> Option<&Stored> {
        let key = key.to_lowercase();
        let by_name = self.library.iter().find(|s| s.snippet.name.to_lowercase() == key);
        let by_keyword = || self.library.iter().find(|s| s.snippet.keyword.as_ref().is_some_and(|k| k.to_lowercase() == key));
        by_name.or_else(by_keyword).copied()
    }
    fn modified(&self, value: String, modifiers: &[Modifier]) -> String {
        let value = modifiers.iter().fold(value, |v, m| match m {
            Modifier::Uppercase => v.to_uppercase(),
            Modifier::Lowercase => v.to_lowercase(),
            Modifier::Trim => v.trim().to_owned(),
            Modifier::PercentEncode => percent_encoded(&v),
            Modifier::JsonStringify => json_escaped(&v),
            Modifier::Raw => v,
        });
        // Last, so that upper-casing cannot touch the `%xx`, and not where the template took care of it.
        let is_settled = modifiers.iter().any(|m| matches!(m, Modifier::Raw | Modifier::PercentEncode));
        if self.encoding == Encoding::Percent && !is_settled {
            percent_encoded(&value)
        } else {
            value
        }
    }
    fn date(&self, token: &Date) -> String {
        let mut calendar = self.context.calendar.clone();
        let at = token.offsets.iter().fold(self.context.now, |at, (n, step)| calendar.add(at, *n, *step).unwrap_or(at));
        if let Some(style) = token.locale.as_ref().and_then(|l| (self.context.style)(l)) {
            calendar.style = Arc::new(style);
        }
        if let Some(format) = &token.format {
            return date_format::format(&calendar, at, format);
        }
        let day = || date_format::format(&calendar, at, &calendar.style.medium);
        match token.kind {
            Kind::Date => day(),
            Kind::Time => calendar.clock(at, false),
            Kind::Both => calendar.style.joined(&day(), &calendar.clock(at, false)),
            Kind::Weekday => date_format::format(&calendar, at, "EEEE"),
        }
    }
}

/// Everything but what RFC 3986 reserves for no use, so it is safe in any part of an address.
pub fn percent_encoded(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b.into());
        } else {
            out += &format!("%{b:02X}");
        }
    }
    out
}
/// For use inside a JSON string; its quotes are the template's own.
fn json_escaped(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            '\t' => out += "\\t",
            c if c < ' ' => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out
}

// ---- Reading

enum Segment<'a> {
    Literal(&'a str),
    Value(Value, Vec<Modifier>, &'a str),
    Cursor,
    Snippet(String, &'a str),
}
enum Value {
    Clipboard(usize),
    Selection,
    Date(Date),
    Uuid,
    Argument(Argument),
}
struct Argument {
    name: String,
    options: Vec<String>,
    default: Option<String>,
}
enum Kind {
    Date,
    Time,
    Both,
    Weekday,
}
struct Date {
    kind: Kind,
    /// Applied in the order written.
    offsets: Vec<(i64, Step)>,
    format: Option<String>,
    locale: Option<String>,
}
enum Modifier {
    Uppercase,
    Lowercase,
    Trim,
    PercentEncode,
    JsonStringify,
    /// Opts out of the encoding the result asks for.
    Raw,
}
impl Modifier {
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "uppercase" => Self::Uppercase,
            "lowercase" => Self::Lowercase,
            "trim" => Self::Trim,
            "percent-encode" => Self::PercentEncode,
            "json-stringify" => Self::JsonStringify,
            "raw" => Self::Raw,
            _ => return None,
        })
    }
}

/// What can't be read as a placeholder stays in the text as it is, brace by brace.
fn segments(source: &str) -> Vec<Segment<'_>> {
    let (mut out, mut at) = (vec![], 0);
    while let Some(open) = source[at..].find('{').map(|i| at + i) {
        if at < open {
            out.push(Segment::Literal(&source[at..open]));
        }
        let Some(close) = source[open..].find('}').map(|i| open + i) else {
            out.push(Segment::Literal(&source[open..]));
            return out;
        };
        let read = segment(&source[open + 1..close], &source[open..=close]);
        at = if read.is_some() { close + 1 } else { open + 1 };
        out.push(read.unwrap_or(Segment::Literal("{")));
    }
    if at < source.len() {
        out.push(Segment::Literal(&source[at..]));
    }
    out
}

fn segment<'a>(body: &str, source: &'a str) -> Option<Segment<'a>> {
    let parts = split_on_pipes(body)?;
    let (head, rest) = parts.split_first()?;
    let modifiers = rest.iter().map(|m| Modifier::named(m)).collect::<Option<Vec<_>>>()?;
    // These stand for no text of their own, so there is nothing to modify.
    let structural = |s| modifiers.is_empty().then_some(s);
    let reference = |name: &str| {
        let name = trim(name);
        (!name.is_empty()).then(|| Segment::Snippet(name.into(), source))
    };
    if head == "cursor" {
        return structural(Segment::Cursor);
    }
    if let Some(name) = head.strip_prefix("snippet:") {
        return structural(reference(name)?);
    }
    let token = Token::read(head)?;
    let bare = |v| token.parameters.is_empty().then_some(v);
    let value = match token.command.as_str() {
        "clipboard" => {
            token.allows(&["offset"])?;
            Value::Clipboard(token.get("offset").map_or(Some(0), |o| o.parse().ok())?)
        }
        // `selectedText` and `query` are what other apps' templates call these.
        "selection" | "selectedtext" => bare(Value::Selection)?,
        "uuid" => bare(Value::Uuid)?,
        "date" => Value::Date(date(&token, Kind::Date)?),
        "time" => Value::Date(date(&token, Kind::Time)?),
        "datetime" => Value::Date(date(&token, Kind::Both)?),
        "day" => Value::Date(date(&token, Kind::Weekday)?),
        "argument" | "query" => Value::Argument(argument(&token)?),
        "snippet" => {
            token.allows(&["name"])?;
            return structural(reference(token.get("name")?)?);
        }
        _ => return None,
    };
    Some(Segment::Value(value, modifiers, source))
}

fn date(token: &Token, kind: Kind) -> Option<Date> {
    token.allows(&["offset", "format", "locale"])?;
    let owned = |key| token.get(key).map(str::to_owned);
    let (format, locale) = (owned("format"), owned("locale"));
    let is_empty = |v: &Option<String>| v.as_ref().is_some_and(String::is_empty);
    // A format says everything already, so asking for a place's own as well is ambiguous.
    if (format.is_some() && locale.is_some()) || is_empty(&format) || is_empty(&locale) {
        return None;
    }
    Some(Date { kind, offsets: token.get("offset").map_or(Some(vec![]), offsets)?, format, locale })
}
/// `+2y +5M`, `-3d`.
fn offsets(raw: &str) -> Option<Vec<(i64, Step)>> {
    let read = |piece: &str| {
        let unit = piece.chars().next_back()?;
        let step = match unit {
            'm' => Step::Minute,
            'h' => Step::Hour,
            'd' => Step::Day,
            'M' => Step::Month,
            'y' => Step::Year,
            _ => return None,
        };
        Some((piece[..piece.len() - 1].parse().ok()?, step))
    };
    let all = raw.split_whitespace().map(read).collect::<Option<Vec<_>>>()?;
    (!all.is_empty()).then_some(all)
}
fn argument(token: &Token) -> Option<Argument> {
    token.allows(&["name", "default", "options"])?;
    let name = trim(token.get("name").unwrap_or(DEFAULT_ARGUMENT));
    let listed = token.get("options");
    let options: Vec<String> =
        listed.unwrap_or("").split(',').map(trim).filter(|o| !o.is_empty()).map(str::to_owned).collect();
    if name.is_empty() || (listed.is_some() && options.is_empty()) {
        return None;
    }
    Some(Argument { name: name.into(), options, default: token.get("default").map(str::to_owned) })
}

/// `date offset="+1d"`: a command and its parameters.
struct Token {
    command: String,
    parameters: BTreeMap<String, String>,
}
impl Token {
    fn read(head: &str) -> Option<Self> {
        let mut rest = head.trim_start();
        let command = take_word(&mut rest)?.to_lowercase();
        let mut parameters = BTreeMap::new();
        loop {
            rest = rest.trim_start();
            if rest.is_empty() {
                return Some(Self { command, parameters });
            }
            let key = take_word(&mut rest)?;
            rest = rest.trim_start().strip_prefix('=')?.trim_start();
            let value = match rest.chars().next().and_then(closing_quote) {
                Some(end) => {
                    let mut chars = rest.chars();
                    chars.next();
                    let value = quoted(&mut chars, end)?;
                    rest = chars.as_str();
                    value
                }
                None => bare(&mut rest)?.to_owned(),
            };
            if parameters.insert(key.to_owned(), value).is_some() {
                return None;
            }
        }
    }
    fn get(&self, key: &str) -> Option<&str> {
        self.parameters.get(key).map(String::as_str)
    }
    fn allows(&self, keys: &[&str]) -> Option<()> {
        self.parameters.keys().all(|k| keys.contains(&k.as_str())).then_some(())
    }
}

fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() && !matches!(c, '\n' | '\r'))
}
fn take_word<'a>(rest: &mut &'a str) -> Option<&'a str> {
    let (word, after) = rest.split_at(rest.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(rest.len()));
    *rest = after;
    (!word.is_empty()).then_some(word)
}
/// Runs to the next `key=`, so `format=MMM d, yyyy` keeps its spaces without quotes.
fn bare<'a>(rest: &mut &'a str) -> Option<&'a str> {
    let starts_parameter = |mut s: &str| take_word(&mut s).is_some() && s.trim_start().starts_with('=');
    let (mut at, mut end) = (0, 0);
    while let Some(c) = rest[at..].chars().next() {
        if c.is_whitespace() {
            at = rest.len() - rest[at..].trim_start().len();
            if starts_parameter(&rest[at..]) {
                break;
            }
        } else {
            at += c.len_utf8();
            end = at;
        }
    }
    let (value, after) = rest.split_at(end);
    *rest = after;
    (end > 0).then_some(value)
}
/// Curly quotes count as well, since text editors put them in place of straight ones.
fn closing_quote(open: char) -> Option<char> {
    match open {
        '"' => Some('"'),
        '“' => Some('”'),
        _ => None,
    }
}
fn quoted(chars: &mut Chars, end: char) -> Option<String> {
    let mut out = String::new();
    loop {
        match chars.next()? {
            '\\' => out.push(unescaped(chars.next()?)?),
            c if c == end => return Some(out),
            c => out.push(c),
        }
    }
}
pub(super) fn unescaped(c: char) -> Option<char> {
    Some(match c {
        '\\' | '"' => c,
        'n' => '\n',
        'r' => '\r',
        't' => '\t',
        _ => return None,
    })
}
/// Cuts at every `|` that stands outside quotes.
fn split_on_pipes(body: &str) -> Option<Vec<String>> {
    let mut parts = vec![String::new()];
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c == '|' {
            parts.push(String::new());
            continue;
        }
        let part = parts.last_mut()?;
        part.push(c);
        if let Some(end) = closing_quote(c) {
            loop {
                let c = chars.next()?;
                part.push(c);
                match c {
                    '\\' => part.push(chars.next()?),
                    c if c == end => break,
                    _ => {}
                }
            }
        }
    }
    let parts: Vec<String> = parts.iter().map(|p| trim(p).to_owned()).collect();
    parts.iter().all(|p| !p.is_empty()).then_some(parts)
}
