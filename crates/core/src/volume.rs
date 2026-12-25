//! Output levels from 0 to 1, on a grid of 5% steps, so every level is round.

const STEPS: f64 = 20.0;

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
pub fn percentage(level: f64) -> String {
    format!("{}%", (level.clamp(0.0, 1.0) * 100.0).round())
}
/// Shared by every readout, so one level never draws two different icons.
pub fn symbol(level: f64, muted: bool) -> &'static str {
    match level {
        l if muted || l <= 0.0 => "speaker.slash.fill",
        l if l < 0.5 => "speaker.wave.1.fill",
        _ => "speaker.wave.2.fill",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn levels_walk_the_grid_and_stop_at_its_ends() {
        assert_eq!((stepped(0.5, true), stepped(0.5, false)), (0.55, 0.45));
        assert_eq!((stepped(0.501, true), stepped(1.0, true), stepped(0.0, false)), (0.55, 1.0, 0.0));
        assert_eq!((from_percent(" 50% "), from_percent("101"), from_percent("nan"), from_percent("x")), (Some(0.5), None, None, None));
        assert_eq!((symbol(0.0, false), symbol(0.4, false), symbol(0.5, false)), ("speaker.slash.fill", "speaker.wave.1.fill", "speaker.wave.2.fill"));
    }
}
