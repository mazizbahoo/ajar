use serde::{Deserialize, Serialize};

/// Kept on disk while other sound is turned down, so that even a crash gives the volume back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub device: String,
    pub original: f32,
    pub last_set: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<f32>,
}
impl Snapshot {
    pub fn is_valid(&self) -> bool {
        let is_level = |v: f32| (0.0..=1.0).contains(&v);
        !self.device.is_empty() && is_level(self.original) && is_level(self.last_set) && self.previous.is_none_or(is_level)
    }
    /// Whether the volume is still the one we set. Otherwise the user changed it, and it stays.
    pub fn matches(&self, volume: f32) -> bool {
        let is_near = |v: f32| (volume - v).abs() < 0.01;
        self.is_valid() && (is_near(self.last_set) || self.previous.is_some_and(is_near))
    }
}
