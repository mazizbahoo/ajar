//! The bars that move while someone speaks.

use std::f32::consts::PI;

pub const BARS: usize = 21;
const COUNT: usize = 512;

pub struct Spectrum {
    window: Vec<f32>,
    cos: Vec<f32>,
    sin: Vec<f32>,
    bands: Vec<std::ops::Range<usize>>,
}
impl Default for Spectrum {
    fn default() -> Self {
        let edge = |i: usize| (32.0 * (5000.0_f64 / 32.0).powf(i as f64 / BARS as f64) * COUNT as f64 / 16_000.0) as usize;
        let turn = |i: usize| 2.0 * PI * i as f32 / COUNT as f32;
        Self {
            window: (0..COUNT).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / (COUNT - 1) as f32).cos()).collect(),
            cos: (0..COUNT).map(|i| turn(i).cos()).collect(),
            sin: (0..COUNT).map(|i| turn(i).sin()).collect(),
            bands: (0..BARS).map(|i| edge(i)..edge(i + 1).max(edge(i) + 1)).collect(),
        }
    }
}
impl Spectrum {
    /// How loud each band is in the last samples, from 0 to 1.
    pub fn levels(&self, samples: &[f32]) -> [f32; BARS] {
        let recent = &samples[samples.len().saturating_sub(COUNT)..];
        let shaped: Vec<f32> = recent.iter().zip(&self.window).map(|(s, w)| s * w).collect();
        // Only the few bins that are shown are worth computing.
        let power = |bin: usize| {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, s) in shaped.iter().enumerate() {
                re += s * self.cos[i * bin % COUNT];
                im -= s * self.sin[i * bin % COUNT];
            }
            re * re + im * im
        };
        std::array::from_fn(|i| {
            let energy: f32 = self.bands[i].clone().map(power).sum();
            let level = (((energy.sqrt() / COUNT as f32).sqrt() - 0.025) * 15.0).max(0.0);
            level / (1.0 + level * level).sqrt()
        })
    }
}
/// Rises fast and falls slowly, as the eye likes it.
pub fn follow(shown: &mut [f32; BARS], levels: &[f32; BARS]) {
    for (s, l) in shown.iter_mut().zip(levels) {
        *s += (l - *s) * if l > s { 0.6 } else { 0.25 };
    }
}
