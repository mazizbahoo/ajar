//! Output levels from 0 to 1, on a grid of 5% steps, so every level is round.

pub const STEPS: f64 = 20.0;

/// `50` or `50%`, as a deep link writes it.
pub fn from_percent(text: &str) -> Option<f64> {
    let text = text.trim();
    let percent: f64 = text.strip_suffix('%').unwrap_or(text).parse().ok()?;
    (0.0..=100.0).contains(&percent).then_some(percent / 100.0)
}
/// From the nearest line, since a device may store a level slightly off the one it was given.
pub fn stepped(level: f64, up: bool) -> f64 {
    let line = (level.clamp(0.0, 1.0) * STEPS).round() + if up { 1.0 } else { -1.0 };
    (line / STEPS).clamp(0.0, 1.0)
}
/// `pattern` is how the region writes a percentage, numbered as Windows does: `45 %`, `45%`, `%45` or `% 45`.
pub fn percentage(level: f64, pattern: u8) -> String {
    let n = (level.clamp(0.0, 1.0) * 100.0).round();
    match pattern {
        0 => format!("{n}\u{a0}%"),
        2 => format!("%{n}"),
        3 => format!("%\u{a0}{n}"),
        _ => format!("{n}%"),
    }
}
/// Shared by every readout, so one level never draws two different icons.
pub fn symbol(level: f64, muted: bool) -> &'static str {
    match level {
        l if muted || l <= 0.0 => "speaker.slash.fill",
        l if l < 0.5 => "speaker.wave.1.fill",
        _ => "speaker.wave.2.fill",
    }
}
