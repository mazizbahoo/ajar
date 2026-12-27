//! The interface's language. Source text is English and is its own key, as in the original's catalogs.

use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

static CATALOG: RwLock<Option<HashMap<String, Text>>> = RwLock::new(None);

/// `None` shows the English source text.
fn set_catalog(catalog: Option<HashMap<String, Text>>) {
    *CATALOG.write().unwrap() = catalog;
}

pub fn tr(source: &str) -> String {
    said(found(source))
}
fn found(source: &str) -> String {
    let catalog = CATALOG.read().unwrap();
    catalog.as_ref().and_then(|c| c.get(source)).map_or(source, |t| t.with("other")).to_owned()
}

/// The languages the interface comes in, each by the name it calls itself.
pub const LANGUAGES: [(&str, &str); 9] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("zh-Hans", "简体中文"),
];
static LANGUAGE: RwLock<&str> = RwLock::new("en");
/// The one the interface speaks since it started.
pub fn language() -> &'static str {
    *LANGUAGE.read().unwrap()
}
pub fn set_language(language: &str) {
    let known = LANGUAGES.iter().map(|l| l.0).find(|l| *l == language).unwrap_or("en");
    *LANGUAGE.write().unwrap() = known;
    let text = match known {
        "de" => include_str!("../../../locale/de.json"),
        "es" => include_str!("../../../locale/es.json"),
        "fr" => include_str!("../../../locale/fr.json"),
        "ja" => include_str!("../../../locale/ja.json"),
        "ko" => include_str!("../../../locale/ko.json"),
        "pt" => include_str!("../../../locale/pt.json"),
        "ru" => include_str!("../../../locale/ru.json"),
        "zh-Hans" => include_str!("../../../locale/zh-Hans.json"),
        _ => return set_catalog(None),
    };
    set_catalog(serde_json::from_str(text).ok());
}
/// What was chosen, or on the first start what the computer speaks. A regional tag such as `de-DE` counts as its language.
pub fn chosen(stored: Option<&str>, system: &[String]) -> &'static str {
    let Some(tag) = stored.or(system.first().map(String::as_str)) else { return "en" };
    let parts: Vec<String> = tag.split(['-', '_']).map(str::to_lowercase).collect();
    let has = |part: &str| parts.iter().any(|p| p == part);
    if parts[0] == "zh" {
        let is_traditional = has("hant") || (!has("hans") && (has("tw") || has("hk") || has("mo")));
        return if is_traditional { "en" } else { "zh-Hans" };
    }
    LANGUAGES.iter().map(|l| l.0).find(|l| *l == parts[0]).unwrap_or("en")
}

/// How many forms a noun has beside a number, and which one this takes.
fn form(language: &str, n: u64) -> &'static str {
    match language {
        "ja" | "ko" | "zh-Hans" => "other",
        "fr" | "pt" if n < 2 => "one",
        "es" | "fr" | "pt" if n > 0 && n % 1_000_000 == 0 => "many",
        "ru" => match (n % 10, n % 100) {
            (1, h) if h != 11 => "one",
            (2..=4, h) if !(12..=14).contains(&h) => "few",
            _ => "many",
        },
        _ if n == 1 => "one",
        _ => "other",
    }
}
/// The source is the English for many, which is also the key.
pub fn counted(count: u64, one: &str, many: &str, values: &[&str]) -> String {
    let found = CATALOG.read().unwrap().as_ref().and_then(|c| c.get(many)).map(|t| t.with(form(language(), count)).to_owned());
    said(filled(&found.unwrap_or_else(|| if count == 1 { one } else { many }.to_owned()), values))
}
/// A name of ours that may hold the app's own, which the catalog leaves open.
pub fn name(source: &str) -> String {
    let brand = crate::brand::NAME;
    if source.contains(brand) { fill(&source.replace(brand, "%@"), &[brand]) } else { tr(source) }
}

/// A translation, or one for every form its noun takes.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(untagged)]
pub enum Text {
    One(String),
    Forms(HashMap<String, String>),
}
impl Text {
    fn with(&self, form: &str) -> &str {
        match self {
            Text::One(text) => text,
            Text::Forms(all) => all.get(form).or_else(|| all.get("other")).map_or("", String::as_str),
        }
    }
}

/// Every text given out since the start, for the audit that looks for ones that never came through here.
static SAID: RwLock<Option<HashSet<String>>> = RwLock::new(None);
pub fn listen() {
    *SAID.write().unwrap() = Some(HashSet::new());
}
pub fn all_said() -> Vec<String> {
    SAID.read().unwrap().iter().flatten().cloned().collect()
}
fn said(text: String) -> String {
    if SAID.read().unwrap().is_some() {
        SAID.write().unwrap().iter_mut().for_each(|s| _ = s.insert(text.clone()));
    }
    text
}

/// Fills `%@` in order, and `%1$@` by number where a language needs another order.
pub fn fill(source: &str, values: &[&str]) -> String {
    said(filled(&found(source), values))
}
fn filled(text: &str, values: &[&str]) -> String {
    let (mut out, mut rest, mut next) = (String::with_capacity(text.len()), text, 0);
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        let spec = &rest[at + 1..];
        let digits = spec.bytes().take_while(u8::is_ascii_digit).count();
        let (index, used) = if spec.starts_with('@') {
            next += 1;
            (next - 1, 1)
        } else if digits > 0 && spec[digits..].starts_with("$@") {
            (spec[..digits].parse::<usize>().unwrap_or(1).saturating_sub(1), digits + 2)
        } else {
            out.push('%');
            rest = spec;
            continue;
        };
        out.push_str(values.get(index).copied().unwrap_or(""));
        rest = &spec[used..];
    }
    out.push_str(rest);
    out
}

#[macro_export]
macro_rules! tr {
    ($source:literal) => { $crate::l10n::tr($source) };
    ($source:literal, $($value:expr),+ $(,)?) => { $crate::l10n::fill($source, &[$(::std::convert::AsRef::<str>::as_ref(&$value)),+]) };
}

/// A number with its noun: `counted!(n, "%@ window", "%@ windows")`.
#[macro_export]
macro_rules! counted {
    ($count:expr, $one:literal, $many:literal $(, $more:expr)*) => {{
        let count = $count;
        #[allow(clippy::unnecessary_cast)]
        $crate::l10n::counted(count as u64, $one, $many, &[count.to_string().as_str() $(, AsRef::<str>::as_ref(&$more))*])
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values_fill_in_order_or_by_number() {
        assert_eq!(fill("Cannot add %@ and %@.", &["a", "b"]), "Cannot add a and b.");
        assert_eq!(fill("%2$@ 100% %1$@", &["a", "b"]), "b 100% a");
    }
}
