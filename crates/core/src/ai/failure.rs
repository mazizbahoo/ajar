//! What a refused turn says: our line about the status, then what the provider itself said.

use regex_lite::Regex;
use serde_json::Value;

/// Past this the body is someone else's log.
pub const BODY_LIMIT: usize = 8_000;
/// A provider's message is a sentence or two; a longer one is cut.
pub const MESSAGE_LIMIT: usize = 600;
/// A shorter key is hidden only as a whole word: inside a longer one it is just letters.
const SHORT_SECRET: usize = 8;
const MESSAGE_KEYS: [&str; 4] = ["message", "detail", "msg", "error_message"];
const REDACTION: &str = "[redacted]";

pub fn stopped() -> String {
    tr!("The provider stopped the response with an error.")
}

pub fn description(status: u16, body: &[u8], retry_after: Option<&str>, secrets: &[String]) -> String {
    described(&status_line(status, retry_after), provider_message(body).as_deref(), secrets)
}

/// The provider's words go under the line, never in its place: the line is our own.
pub fn described(line: &str, said: Option<&str>, secrets: &[String]) -> String {
    match said.and_then(sentence) {
        Some(said) => format!("{line}\n\n{}", kept(&said, secrets)),
        None => line.into(),
    }
}

/// Keys out first, so the cut cannot leave half of one.
pub fn kept(said: &str, secrets: &[String]) -> String {
    let safe = redacted(said, secrets);
    match safe.char_indices().nth(MESSAGE_LIMIT) {
        Some((end, _)) => format!("{}…", &safe[..end]),
        None => safe,
    }
}

pub fn status_line(status: u16, retry_after: Option<&str>) -> String {
    match status {
        401 | 403 => tr!("API key rejected — check it in Settings."),
        429 => match retry_after.and_then(|s| s.trim().parse::<u64>().ok()) {
            Some(seconds) => tr!("Rate limit reached — retry after %@ seconds.", seconds.to_string()),
            None => tr!("Rate limit reached — try again later."),
        },
        500..=599 => tr!("The provider is temporarily unavailable (HTTP %@).", status.to_string()),
        _ => tr!("The provider rejected the model or request (HTTP %@).", status.to_string()),
    }
}

/// Every shape seen in the wild: OpenAI's and its copies', Anthropic's, Gemini's array, vLLM's.
pub fn provider_message(body: &[u8]) -> Option<String> {
    if let Ok(json) = serde_json::from_slice::<Value>(body) {
        return message_in(&json, 0);
    }
    let body = &body[..body.len().min(BODY_LIMIT)];
    // The limit can fall inside a character, so up to three trailing bytes give way.
    let text = (0..=3.min(body.len())).find_map(|cut| std::str::from_utf8(&body[..body.len() - cut]).ok())?;
    sentence(text)
}

fn message_in(json: &Value, depth: usize) -> Option<String> {
    // OpenRouter's nested body is five levels down; past eight is no error body.
    if depth >= 8 {
        return None;
    }
    match json {
        Value::Array(list) => list.iter().find_map(|item| message_in(item, depth + 1)),
        Value::String(text) => match serde_json::from_str::<Value>(text) {
            Ok(inner @ (Value::Object(_) | Value::Array(_))) => message_in(&inner, depth + 1),
            _ => sentence(text),
        },
        Value::Object(object) => {
            if let Some(error) = object.get("error") {
                let raw = error.get("metadata").and_then(|m| m.get("raw"));
                if let Some(found) = raw.and_then(|raw| message_in(raw, depth + 1)) {
                    return Some(found);
                }
                if let Some(found) = message_in(error, depth + 1) {
                    return Some(found);
                }
            }
            MESSAGE_KEYS.iter().find_map(|key| message_in(object.get(*key)?, depth + 1))
        }
        _ => None,
    }
}

/// Neither a gateway's HTML page nor JSON that never parsed is a sentence.
fn sentence(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.starts_with('<') {
        return None;
    }
    if is_unparsed_json(text) { salvaged(text) } else { Some(text.into()) }
}

/// Its bracket never closes, or closes at the very end around a quote; "[Errno 1] x" is prose.
fn is_unparsed_json(text: &str) -> bool {
    if !text.starts_with(['{', '[']) {
        return false;
    }
    let (mut depth, mut quoted, mut escaped) = (0, false, false);
    for (at, c) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '"' {
            quoted = !quoted;
        } else if quoted {
            escaped = c == '\\';
        } else if matches!(c, '{' | '[') {
            depth += 1;
        } else if matches!(c, '}' | ']') {
            depth -= 1;
            if depth == 0 {
                return at + 1 == text.len() && text.contains('"');
            }
        }
    }
    true
}

/// A body the limit cut is no longer JSON, but a message near its start may still be whole.
fn salvaged(text: &str) -> Option<String> {
    // `error` last: as a bare string it is rarer than one repeated from the request.
    for keys in ["message|detail|msg|error_message", "error"] {
        let pattern = Regex::new(&format!(r#""(?:{keys})"\s*:\s*("(?:[^"\\]|\\.)*")"#)).ok()?;
        for found in pattern.captures_iter(text) {
            let said = serde_json::from_str::<String>(&found[1]).ok();
            if let Some(found) = said.as_deref().and_then(sentence) {
                return Some(found);
            }
        }
    }
    None
}

/// A provider sometimes repeats the request; the key itself, and anything shaped like one, go.
pub fn redacted(text: &str, secrets: &[String]) -> String {
    let mut result = text.to_string();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        result = if secret.chars().count() < SHORT_SECRET {
            without_word(&result, secret)
        } else {
            result.replace(secret.as_str(), REDACTION)
        };
    }
    for pattern in [
        r"Bearer\s+[A-Za-z0-9._~+/=\-]{8,}",
        r"\b(sk|fw|gsk|xai|pk)[-_][A-Za-z0-9_\-]{12,}",
        r"AIza[0-9A-Za-z_\-]{20,}",
    ] {
        if let Ok(pattern) = Regex::new(pattern) {
            result = pattern.replace_all(&result, REDACTION).into_owned();
        }
    }
    result
}

fn without_word(text: &str, word: &str) -> String {
    let mut out = String::new();
    let mut from = 0;
    let is_letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
    while let Some(at) = text[from..].find(word).map(|i| from + i) {
        let end = at + word.len();
        out += &text[from..at];
        let whole = !is_letter(text[..at].chars().next_back()) && !is_letter(text[end..].chars().next());
        out += if whole { REDACTION } else { word };
        from = end;
    }
    out + &text[from..]
}
