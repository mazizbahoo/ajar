//! The Raycast Store's answers.

use super::compat::Fit;
use super::is_name;
use super::source::Source;
use serde_json::Value;

pub const STORE: &str = "https://backend.raycast.com/api/v1";

#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    pub owner: String,
    pub name: String,
    pub title: String,
    pub description: String,
    pub author: String,
    /// Https alone.
    pub icon: Option<String>,
    pub downloads: u64,
    pub commands: usize,
    pub version: String,
    /// Unix seconds.
    pub updated: f64,
    /// The built extension, zipped.
    pub download: String,
    pub fit: Fit,
}
impl Listing {
    pub fn id(&self) -> String {
        super::id_of(&self.owner, &self.name)
    }
    /// Whether it is newer than what was installed.
    pub fn updates(&self, source: &Source) -> bool {
        match source.version() {
            None | Some("") => false,
            // Copied from Raycast, which doesn't say which build it has: only when it was put there.
            Some(v) => match v.strip_prefix('@').map(|t| t.parse().unwrap_or(f64::MAX)) {
                Some(then) => self.updated > then,
                None => !self.version.is_empty() && self.version != v,
            },
        }
    }
    pub fn parse(v: &Value) -> Option<Self> {
        let text = |v: &Value| v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
        let https = |v: &Value| text(v).filter(|u| u.starts_with("https://"));
        let name = text(&v["name"]).filter(|n| is_name(n))?;
        let author = text(&v["author"]["handle"]).unwrap_or_default();
        let owner = text(&v["owner"]["handle"]).unwrap_or_else(|| author.clone());
        let platforms: Option<Vec<String>> = v["platforms"].as_array().map(|a| a.iter().filter_map(text).collect());
        Some(Self {
            title: text(&v["title"]).unwrap_or_else(|| name.clone()),
            description: text(&v["description"]).unwrap_or_default(),
            author: text(&v["author"]["name"]).unwrap_or(author),
            icon: https(&v["icons"]["light"]).or_else(|| https(&v["icons"]["dark"])),
            downloads: v["download_count"].as_u64().unwrap_or_default(),
            commands: v["commands"].as_array().map_or(0, Vec::len),
            version: text(&v["commit_sha"]).or_else(|| v["updated_at"].as_u64().map(|n| n.to_string())).unwrap_or_default(),
            updated: v["updated_at"].as_f64().unwrap_or_default(),
            download: https(&v["download_url"])?,
            fit: Fit::of_platforms(platforms.as_deref()),
            owner,
            name,
        })
    }
    pub fn parse_all(body: &[u8]) -> Option<Vec<Self>> {
        let v: Value = serde_json::from_slice(body).ok()?;
        Some(v["data"].as_array().or(v.as_array())?.iter().filter_map(Self::parse).collect())
    }
    pub fn parse_one(body: &[u8]) -> Option<Self> {
        Self::parse(&serde_json::from_slice(body).ok()?)
    }
}
pub fn search(query: &str) -> String {
    match query.trim() {
        "" => format!("{STORE}/store_listings?page=1&per_page=50&include_native=false"),
        q => format!("{STORE}/store_listings/search?q={}&page=1&per_page=50&include_native=false", crate::deeplink::encoded(q, "")),
    }
}
pub fn page_of(owner: &str, name: &str) -> String {
    let e = |s| crate::deeplink::encoded(s, "");
    format!("{STORE}/extensions/{}/{}", e(owner), e(name))
}
