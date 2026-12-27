//! The web links in a reply, which the transcript lists as its sources.

use regex_lite::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub title: String,
    pub url: String,
}

pub const LIMIT: usize = 8;

static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]\n]+)\]\((https?://[^)\s]+)\)").unwrap());
static BARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^\s<>"'`)\]]+"#).unwrap());
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"```[\s\S]*?(```|$)").unwrap());
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`[^`\n]*`").unwrap());

/// The host without a leading `www.`.
pub fn short_host(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    let host = url.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host).into())
}

/// One page cited twice, with and without a trailing slash, is one source.
pub fn key(url: &str) -> String {
    url.to_lowercase().trim_end_matches('/').into()
}

fn readable(url: &str) -> Option<String> {
    let host = short_host(url)?;
    let (_, path, _) = super::connection::split(url);
    let path = path.trim_matches('/');
    Some(if path.is_empty() { host } else { format!("{host}/{path}") })
}

/// Every web link in a reply, in the order it cited them. A code sample's addresses are not sources.
pub fn extract(text: &str) -> Vec<Reference> {
    if !text.contains("http") {
        return vec![];
    }
    let prose = FENCE.replace_all(text, "");
    let prose = CODE.replace_all(&prose, "").into_owned();
    let mut found = vec![];
    let mut linked = HashSet::new();
    let mut unlinked = prose.clone().into_bytes();
    for hit in LINK.captures_iter(&prose) {
        let whole = hit.get(0).unwrap().range();
        unlinked[whole.clone()].fill(b' ');
        let url = &hit[2];
        let label = hit[1].trim();
        let title = if label.starts_with("http") { readable(url) } else { Some(label.into()) };
        let (Ok(_), Some(title)) = (Url::parse(url), title) else { continue };
        linked.insert(key(url));
        found.push((whole.start, Reference { title, url: url.into() }));
    }
    let unlinked = String::from_utf8(unlinked).unwrap_or_default();
    for hit in BARE.find_iter(&unlinked) {
        let url = hit.as_str().trim_matches(['.', ',', ';', ':', '!', '?', '*', '_']);
        if linked.contains(&key(url)) {
            continue;
        }
        if let Some(title) = readable(url) {
            found.push((hit.start(), Reference { title, url: url.into() }));
        }
    }
    found.sort_by_key(|(at, _)| *at);
    let mut seen = HashSet::new();
    found.into_iter().map(|(_, r)| r).filter(|r| seen.insert(key(&r.url))).take(LIMIT).collect()
}

/// Each source's number, so a citation finds its chip.
pub fn numbers(references: &[Reference]) -> HashMap<String, usize> {
    let mut all = HashMap::new();
    for (i, reference) in references.iter().enumerate() {
        all.entry(key(&reference.url)).or_insert(i + 1);
    }
    all
}
