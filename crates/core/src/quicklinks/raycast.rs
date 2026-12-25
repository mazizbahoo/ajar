//! Quicklinks out of a Raycast export.

use super::archive::moment;
use super::Quicklink;
use serde_json::Value;
use std::collections::HashMap;

/// `openWith` is an app's path or the id of one in `openWithPlatforms`; `app_at` knows the app at a path.
pub fn parse(value: &Value, app_at: impl Fn(&str) -> Option<String>) -> Vec<Quicklink> {
    let entries = value.as_array().or_else(|| value["quicklinks"].as_array()).cloned().unwrap_or_default();
    let mut platforms = HashMap::new();
    for row in value["openWithPlatforms"].as_array().into_iter().flatten() {
        let path = ["windows", "macos"].iter().find_map(|k| row[*k].as_str().filter(|p| !p.is_empty()));
        if let (Some(id), Some(path)) = (row["id"].as_str().filter(|i| !i.is_empty()), path) {
            platforms.insert(id.to_owned(), path.to_owned());
        }
    }
    let text = |entry: &Value, key: &str| entry[key].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
    let is_path = |t: &str| t.starts_with('/') || t.as_bytes().get(1) == Some(&b':');
    entries
        .iter()
        .filter_map(|entry| {
            let (name, link) = (text(entry, "name")?, rewritten(&text(entry, "link")?));
            let app = text(entry, "openWith").or_else(|| text(entry, "applicationId"));
            let app = app.and_then(|a| if is_path(&a) { Some(a) } else { platforms.get(&a).cloned() });
            Some(Quicklink {
                open_with: app.and_then(|a| app_at(&a)),
                created_at: entry["createdAt"].as_str().and_then(moment::parse),
                ..Quicklink::new(&name, &link)
            })
        })
        .collect()
}

/// `{Query}` is Raycast's older word for `{argument}`.
pub fn rewritten(link: &str) -> String {
    let (mut out, mut rest) = (String::new(), link);
    while let Some((before, body, after)) =
        rest.split_once('{').and_then(|(before, r)| r.split_once('}').map(|(body, after)| (before, body, after)))
    {
        let token = body.trim();
        let end = token.find(|c: char| c.is_whitespace() || c == '=' || c == '|').unwrap_or(token.len());
        out += before;
        if token[..end].eq_ignore_ascii_case("query") {
            out += &format!("{{argument{}}}", &token[end..]);
        } else {
            out += &format!("{{{body}}}");
        }
        rest = after;
    }
    out + rest
}
