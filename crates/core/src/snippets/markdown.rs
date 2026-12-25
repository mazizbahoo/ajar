//! A snippet as a Markdown file: a few lines of facts between `---`, then the text, byte for byte.
//! People write these by hand too, so what can't be read is named with its line.

use super::template::unescaped;
use super::Snippet;
use crate::calc::capitalized;
use std::collections::HashSet;
use std::path::Path;

/// Why a file can't be read, with its path and line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable(pub String);

const MARK: &str = "---";

pub fn parse(content: &str, path: &Path) -> Result<Snippet, Unreadable> {
    let named_by_file = || capitalized(&path.file_stem().unwrap_or_default().to_string_lossy().replace('-', " "));
    let mut rest = content;
    if next_line(&mut rest) != Some(MARK) {
        return Ok(Snippet::new(&named_by_file(), content));
    }
    let fail = |line: usize, why: String| Unreadable(format!("{}:{line}: {why}", path.display()));
    let (mut out, mut seen, mut number) = (Snippet::default(), HashSet::new(), 1);
    // The end is looked for first, so that a file without one is not read as a list of bad keys.
    let mut ahead = rest;
    if !std::iter::from_fn(|| next_line(&mut ahead)).any(|l| l == MARK) {
        return Err(fail(1, tr!("Missing closing frontmatter delimiter")));
    }
    while let Some(line) = next_line(&mut rest).filter(|l| *l != MARK) {
        number += 1;
        if line.trim().is_empty() {
            continue;
        }
        let (raw, value) =
            line.split_once(':').ok_or_else(|| fail(number, tr!("Expected a key and value separated by ':'")))?;
        let (raw, value) = (raw.trim(), value.trim());
        let key = raw.to_lowercase();
        if !["name", "keyword", "enabled", "show_confirmation", "pinned"].contains(&key.as_str()) {
            return Err(fail(number, tr!("Unsupported frontmatter key '%@'", raw)));
        }
        if !seen.insert(key.clone()) {
            return Err(fail(number, tr!("Duplicate frontmatter key '%@'", key)));
        }
        let text = || scalar(value).map_err(|why| fail(number, why));
        let switch = || match value {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err(fail(number, tr!("Boolean values must be exactly 'true' or 'false'"))),
        };
        match key.as_str() {
            "name" => out.name = text()?,
            "keyword" => out.keyword = Some(text()?),
            "enabled" => out.is_enabled = switch()?,
            "pinned" => out.is_pinned = switch()?,
            _ => out.shows_confirmation = switch()?,
        }
    }
    if out.name.trim().is_empty() {
        out.name = named_by_file();
    }
    out.text = rest.into();
    Ok(out)
}

pub fn serialize(s: &Snippet) -> String {
    let mut out = format!("{MARK}\nname: {}\n", quoted(&s.name));
    if let Some(keyword) = &s.keyword {
        out += &format!("keyword: {}\n", quoted(keyword));
    }
    out += &format!("enabled: {}\nshow_confirmation: {}\n", s.is_enabled, s.shows_confirmation);
    // Only when it is, so that other files stay as they were.
    if s.is_pinned {
        out += "pinned: true\n";
    }
    out + MARK + "\n" + &s.text
}

/// A file name for a snippet's name.
pub fn slug(name: &str) -> String {
    let lower = name.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let slug = words.join("-");
    // Windows gives these names to devices, whatever stands behind the dot.
    let is_device = matches!(slug.as_str(), "con" | "prn" | "aux" | "nul")
        || (slug.len() == 4 && (slug.starts_with("com") || slug.starts_with("lpt")));
    match slug.as_str() {
        "" => "snippet".into(),
        _ if is_device => format!("snippet-{slug}"),
        _ => slug,
    }
}

/// One line without its end, which may be written in any of the three ways.
fn next_line<'a>(rest: &mut &'a str) -> Option<&'a str> {
    if rest.is_empty() {
        return None;
    }
    let end = rest.find(['\n', '\r']).unwrap_or(rest.len());
    let (line, after) = rest.split_at(end);
    let break_length = if after.starts_with("\r\n") { 2 } else { after.len().min(1) };
    *rest = &after[break_length..];
    Some(line)
}

fn scalar(value: &str) -> Result<String, String> {
    let mut chars = value.chars();
    if chars.next() != Some('"') {
        return Err(tr!("String values must use double quotes"));
    }
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '"' if chars.as_str().trim_matches([' ', '\t']).is_empty() => return Ok(out),
            '"' => return Err(tr!("Unexpected text after quoted value")),
            '\\' => {
                let escaped = chars.next().ok_or_else(|| tr!("Unterminated escape sequence"))?;
                out.push(unescaped(escaped).ok_or_else(|| tr!("Unsupported escape sequence"))?);
            }
            '\n' | '\r' | '\t' => return Err(tr!("Control characters must be escaped")),
            c => out.push(c),
        }
    }
    Err(tr!("Unterminated quoted value"))
}
fn quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out += "\\\\",
            '"' => out += "\\\"",
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            '\t' => out += "\\t",
            c => out.push(c),
        }
    }
    out + "\""
}
