//! The hourly forecast of MET Norway for the city the user chose.

use crate::calc::Zone;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const ENDPOINT: &str = "https://api.met.no/weatherapi/locationforecast/2.0/compact";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub city: String,
    pub latitude: f64,
    pub longitude: f64,
    pub zone: String,
}
impl Place {
    /// Rounded to about a hundred metres, which is all the forecast is told.
    pub fn new(city: &str, latitude: f64, longitude: f64, zone: &str) -> Self {
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        Self { city: city.into(), latitude: round(latitude), longitude: round(longitude), zone: zone.into() }
    }
    pub fn is_valid(&self) -> bool {
        !self.city.trim().is_empty()
            && (-90.0..=90.0).contains(&self.latitude)
            && (-180.0..=180.0).contains(&self.longitude)
            && Zone::get(&self.zone).is_some()
    }
    pub fn from_value(value: &Value) -> Option<Self> {
        serde_json::from_value(value.clone()).ok().filter(Self::is_valid)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hour {
    /// Unix seconds.
    pub date: f64,
    pub celsius: f64,
    pub condition: String,
}
impl Hour {
    pub fn symbol(&self) -> &'static str {
        let c = self.condition.as_str();
        let night = c.ends_with("_night");
        match () {
            () if c.contains("thunder") => "cloud.bolt.rain.fill",
            () if c.contains("snow") => "cloud.snow.fill",
            () if c.contains("sleet") => "cloud.sleet.fill",
            () if c.contains("rain") => "cloud.rain.fill",
            () if c.contains("fog") => "cloud.fog.fill",
            () if c.starts_with("clearsky") => {
                if night {
                    "moon.stars.fill"
                } else {
                    "sun.max.fill"
                }
            }
            () if c == "cloudy" => "cloud.fill",
            () => {
                if night {
                    "cloud.moon.fill"
                } else {
                    "cloud.sun.fill"
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    pub place: Place,
    pub hours: Vec<Hour>,
    pub fetched: f64,
    pub next_request: f64,
    pub last_modified: Option<String>,
}
impl Forecast {
    pub fn remaining(&self, now: f64) -> &[Hour] {
        if self.fetched > now || now - self.fetched >= 6.0 * 3600.0 {
            return &[];
        }
        let gone = self.hours.iter().take_while(|h| h.date + 3600.0 <= now).count();
        &self.hours[gone..]
    }
    pub fn refreshed(&self, now: f64, expires: Option<f64>, modified: Option<String>) -> Self {
        Self {
            fetched: now,
            next_request: (now + 3.0 * 3600.0).max(expires.unwrap_or(now)),
            last_modified: modified.or_else(|| self.last_modified.clone()),
            ..self.clone()
        }
    }
}

/// Only the steps an hour long; the later ones span six.
pub fn hours(json: &[u8]) -> Option<Vec<Hour>> {
    let reply: Value = serde_json::from_slice(json).ok()?;
    let steps = reply["properties"]["timeseries"].as_array()?;
    let hour = |step: &Value| {
        let data = &step["data"];
        Some(Hour {
            date: step["time"].as_str()?.parse::<Timestamp>().ok()?.as_second() as f64,
            celsius: data["instant"]["details"]["air_temperature"].as_f64()?,
            condition: data["next_1_hours"]["summary"]["symbol_code"].as_str()?.into(),
        })
    };
    Some(steps.iter().filter_map(hour).collect())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub url: String,
    pub if_modified_since: Option<String>,
}
pub fn request(place: &Place, previous: Option<&Forecast>) -> Option<Request> {
    place.is_valid().then(|| Request {
        url: format!("{ENDPOINT}?lat={}&lon={}", place.latitude, place.longitude),
        if_modified_since: previous.filter(|p| p.place == *place).and_then(|p| p.last_modified.clone()),
    })
}
/// The moment in an `Expires` header.
pub fn http_date(text: &str) -> Option<f64> {
    jiff::fmt::rfc2822::parse(text).ok().map(|z| z.timestamp().as_second() as f64)
}
