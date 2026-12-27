//! A reply may end with a ```choices fence; its lines become buttons that answer for the reader.

use regex_lite::Regex;
use std::sync::LazyLock;

pub const MAX_COUNT: usize = 6;
/// Past this a line is prose that wandered into the fence, not an option.
pub const MAX_LENGTH: usize = 160;

static LABEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:#{1,6}\s*)?(?:\*\*|__)?choices:?(?:\*\*|__)?:?$").unwrap());
static ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[-*•]|\d+[.)])\s+").unwrap());

/// The prose around the fence, and its options. A fence not closed yet is hidden all the same.
pub fn split(text: &str) -> (String, Vec<String>) {
    let open = text.rfind("```choices").filter(|at| *at == 0 || text[..*at].ends_with('\n'));
    let Some(open) = open else { return labelled(text).unwrap_or_else(|| (text.into(), vec![])) };
    let body = &text[open + "```choices".len()..];
    let (fenced, after) = body.split_once("```").unwrap_or((body, ""));
    let choices = options(fenced.lines());
    let prose: Vec<&str> = [&text[..open], after].into_iter().map(str::trim).filter(|p| !p.is_empty()).collect();
    (without_dangling_fence(prose.join("\n\n")), choices)
}

fn options<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<String> {
    lines
        .map(|line| ITEM.replace(line.trim(), "").trim().to_string())
        .filter(|o| !o.is_empty() && o.chars().count() <= MAX_LENGTH)
        .take(MAX_COUNT)
        .collect()
}

/// A small model's form: a `choices` line, then list items to the end, fenced or not.
fn labelled(text: &str) -> Option<(String, Vec<String>)> {
    if !text.to_lowercase().contains("choices") {
        return None;
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    while lines.last().is_some_and(|l| l.trim().is_empty() || l.trim() == "```") {
        lines.pop();
    }
    let label = lines.iter().rposition(|l| LABEL.is_match(l.trim()))?;
    let items: Vec<&str> = lines[label + 1..].iter().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    if items.is_empty() || !items.iter().all(|l| ITEM.is_match(l)) {
        return None;
    }
    let choices = options(items.into_iter());
    if choices.is_empty() {
        return None;
    }
    let mut before = lines[..label].to_vec();
    while before.last().is_some_and(|l| l.trim().is_empty()) {
        before.pop();
    }
    if let Some((line, bare)) = open_fence(&before) {
        if !bare || line != before.len() - 1 {
            return None;
        }
        before.pop();
    }
    Some((before.join("\n").trim().into(), choices))
}

/// The line of a fence nothing closes, and whether it is bare.
fn open_fence(lines: &[&str]) -> Option<(usize, bool)> {
    let mut open: Option<(usize, usize, bool)> = None;
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim();
        let run = line.len() - line.trim_start_matches('`').len();
        if run < 3 {
            continue;
        }
        let bare = line.len() == run;
        match open {
            Some((_, length, _)) if bare && run >= length => open = None,
            Some(_) => {}
            None => open = Some((at, run, bare)),
        }
    }
    open.map(|(at, _, bare)| (at, bare))
}

fn without_dangling_fence(prose: String) -> String {
    let lines: Vec<&str> = prose.split('\n').collect();
    match open_fence(&lines) {
        Some((at, _)) if at == lines.len() - 1 => lines[..at].join("\n").trim().into(),
        _ => prose,
    }
}
