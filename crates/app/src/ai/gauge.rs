//! The little ring in the notification area that fills as a plan is used.

use ajar_core::ai::plan_usage::{Level, Provider};
use image::RgbaImage;

/// What the ring shows, without anything of how it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Gauge {
    /// Whose mark stands in it; the sparkle while nothing is known.
    pub provider: Option<Provider>,
    pub fraction: f64,
    pub level: Level,
    pub tip: String,
}

/// Its measures on a square of 18, as the original's.
const SIDE: f64 = 18.0;
const LINE: f64 = 2.0;
const GLYPH: f64 = 10.0;
const TRACK: f64 = 0.3;
/// Points looked at along each side of a pixel.
const FINE: usize = 4;

/// The plain ink of the taskbar while the limit is comfortable, as its neighbours have it.
fn fill(level: Level, dark: bool) -> [f64; 3] {
    match (level, dark) {
        (Level::Normal, true) => [255.0; 3],
        (Level::Normal, false) => [0.0; 3],
        (Level::High, true) => [255.0, 146.0, 48.0],
        (Level::High, false) => [255.0, 141.0, 40.0],
        (Level::Critical, true) => [255.0, 66.0, 69.0],
        (Level::Critical, false) => [255.0, 56.0, 60.0],
    }
}
fn mark(provider: Option<Provider>) -> RgbaImage {
    let file: &[u8] = match provider {
        Some(Provider::Claude) => include_bytes!("marks/claude.png"),
        Some(Provider::ChatGpt) => include_bytes!("marks/openai.png"),
        None => include_bytes!("marks/sparkles.png"),
    };
    image::load_from_memory(file).expect("the marks are part of the program").into_rgba8()
}

impl Gauge {
    /// `size` by `size` points of RGBA, for a taskbar that is dark or light.
    pub fn draw(&self, dark: bool, size: u32) -> Vec<u8> {
        let mark = mark(self.provider);
        let ink = fill(Level::Normal, dark);
        let tint = fill(self.level, dark);
        let (middle, radius) = (SIDE / 2.0, (SIDE - LINE) / 2.0);
        let end = self.fraction.clamp(0.0, 1.0) * std::f64::consts::TAU;
        // The round ends of the arc.
        let cap = |angle: f64| (middle + radius * angle.sin(), middle - radius * angle.cos());
        let caps = [cap(0.0), cap(end)];
        let at = |x: f64, y: f64| -> ([f64; 3], f64) {
            let (dx, dy) = (x - middle, y - middle);
            let is_arc = end > 0.0 && {
                let on_ring = (dx.hypot(dy) - radius).abs() <= LINE / 2.0;
                let angle = dx.atan2(-dy).rem_euclid(std::f64::consts::TAU);
                on_ring && angle <= end || caps.iter().any(|c| (x - c.0).hypot(y - c.1) <= LINE / 2.0)
            };
            if is_arc {
                return (tint, 1.0);
            }
            if (dx.hypot(dy) - radius).abs() <= LINE / 2.0 {
                return (ink, TRACK);
            }
            let inside = |v: f64| ((v + GLYPH / 2.0) / GLYPH * f64::from(mark.width())).floor();
            let (mx, my) = (inside(dx), inside(dy));
            let is_on = (0.0..f64::from(mark.width())).contains(&mx) && (0.0..f64::from(mark.height())).contains(&my);
            (ink, if is_on { f64::from(mark.get_pixel(mx as u32, my as u32)[3]) / 255.0 } else { 0.0 })
        };
        let scale = SIDE / f64::from(size);
        let mut out = Vec::with_capacity((size * size * 4) as usize);
        for py in 0..size {
            for px in 0..size {
                let (mut color, mut alpha) = ([0.0; 3], 0.0);
                for i in 0..FINE * FINE {
                    let step = |n: usize| (n as f64 + 0.5) / FINE as f64;
                    let (c, a) = at((f64::from(px) + step(i % FINE)) * scale, (f64::from(py) + step(i / FINE)) * scale);
                    (0..3).for_each(|n| color[n] += c[n] * a);
                    alpha += a;
                }
                out.extend(color.map(|c| if alpha > 0.0 { (c / alpha).round() as u8 } else { 0 }));
                out.push((alpha / (FINE * FINE) as f64 * 255.0).round() as u8);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(points: &[u8], x: usize, y: usize) -> [u8; 4] {
        points[(y * 36 + x) * 4..][..4].try_into().unwrap()
    }
    #[test]
    fn the_ring_fills_from_the_top_and_takes_colour_only_near_the_end() {
        let gauge = |fraction, level| Gauge { provider: Some(Provider::Claude), fraction, level, tip: String::new() };
        let half = gauge(0.5, Level::Normal).draw(true, 36);
        // Right is filled, left is the track, and the corners are bare.
        assert_eq!(at(&half, 34, 18), [255, 255, 255, 255]);
        // Three tenths of 255 is a half between two whole numbers, and either is right.
        let is_track = |alpha: u8| (f64::from(alpha) - TRACK * 255.0).abs() < 0.51;
        assert!(is_track(at(&half, 1, 18)[3]));
        assert_eq!(at(&half, 0, 0)[3], 0);
        let ending = gauge(0.96, Level::Critical).draw(false, 36);
        assert_eq!(at(&ending, 34, 18), [255, 56, 60, 255]);
        let none = Gauge { provider: None, fraction: 0.0, level: Level::Normal, tip: String::new() }.draw(false, 36);
        assert_eq!(at(&none, 34, 18)[..3], [0, 0, 0]);
        assert!(is_track(at(&none, 34, 18)[3]));
        assert!((10..26).any(|x| (10..26).any(|y| at(&none, x, y)[3] > 200)), "the sparkle stands in it");
    }
}
