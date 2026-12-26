//! Finding the city for the weather, as it is typed.

use super::Place;
use crate::snippets::template::percent_encoded;
use serde_json::Value;

/// Open-Meteo's list of places, which comes from GeoNames.
pub fn address(query: &str, language: &str) -> String {
    let language = language.split('-').next().unwrap_or("en");
    format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=20&language={language}&format=json",
        percent_encoded(query)
    )
}
/// The towns in an answer. None when it isn't one.
pub fn parse(body: &[u8]) -> Option<Vec<Match>> {
    let answer: Value = serde_json::from_slice(body).ok()?;
    let town = |r: &Value| {
        let text = |key: &str| r[key].as_str().unwrap_or_default();
        // Among mountains, airports and whole countries.
        if !text("feature_code").starts_with("PPL") {
            return None;
        }
        let place = Place::new(text("name"), r["latitude"].as_f64()?, r["longitude"].as_f64()?, text("timezone"));
        let mut region = vec![text("admin1"), text("country")];
        region.retain(|t| !t.is_empty() && *t != place.city);
        let region = region.join(", ");
        place.is_valid().then_some((place, region))
    };
    // Nothing found is an answer without a list.
    answer.is_object().then(|| answer["results"].as_array().into_iter().flatten().filter_map(town).collect())
}

/// A city to choose, with the region that tells it from others of its name.
pub type Match = (Place, String);

#[derive(Debug, Default)]
pub struct CitySearch {
    query: String,
    matches: Vec<Match>,
    pub highlight: usize,
    failed: bool,
    /// The request under way; an answer to any other comes too late.
    waiting: Option<u64>,
    asked: u64,
    submits_when_ready: bool,
}
impl CitySearch {
    pub fn query(&self) -> &str {
        &self.query
    }
    pub fn matches(&self) -> &[Match] {
        &self.matches
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
    /// Whether the answer to this request is still wanted.
    pub fn awaits(&self, request: u64) -> bool {
        self.waiting == Some(request)
    }
    pub fn is_busy(&self) -> bool {
        self.waiting.is_some()
    }
    /// Answers with the request to make and its number.
    pub fn set_query(&mut self, query: &str) -> Option<(u64, String)> {
        if self.query == query {
            return None;
        }
        self.query = query.into();
        self.search()
    }
    fn search(&mut self) -> Option<(u64, String)> {
        self.waiting = None;
        self.matches.clear();
        (self.highlight, self.failed, self.submits_when_ready) = (0, false, false);
        let text = self.query.trim();
        if text.is_empty() {
            return None;
        }
        self.asked += 1;
        self.waiting = Some(self.asked);
        Some((self.asked, text.into()))
    }
    /// None when the request failed. Answers with the city, if Return was pressed meanwhile.
    pub fn found(&mut self, request: u64, found: Option<Vec<Match>>) -> Option<Place> {
        if self.waiting != Some(request) {
            return None;
        }
        self.waiting = None;
        self.matches = found.unwrap_or_default();
        self.matches.truncate(5);
        self.failed = self.matches.is_empty();
        if self.submits_when_ready {
            self.choose(0)
        } else {
            None
        }
    }
    pub fn step(&mut self, delta: isize) -> bool {
        let Some(last) = self.matches.len().checked_sub(1) else { return false };
        self.highlight = self.highlight.saturating_add_signed(delta).min(last);
        true
    }
    /// Return: the city that is lit, or the first one as soon as there is one. A failed search is made again.
    pub fn submit(&mut self) -> (Option<Place>, Option<(u64, String)>) {
        let again = if self.failed { self.search() } else { None };
        if self.is_busy() {
            self.submits_when_ready = true;
            return (None, again);
        }
        (self.choose(self.highlight), again)
    }
    pub fn choose(&mut self, index: usize) -> Option<Place> {
        let place = self.matches.get(index)?.0.clone();
        self.matches.clear();
        Some(place)
    }
}
