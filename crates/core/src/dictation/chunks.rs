//! Where recorded speech is cut: where it is quiet. Samples are 16 kHz, so 160 of them are 10 ms.

use std::ops::Range;

/// Audio shorter than this never leaves the microphone: a round trip costs more than it says.
pub const MINIMUM_LIVE: usize = 32_000;
/// Without a pause it goes at this length, which bounds the last pass and how stale the visible text gets.
pub const MAXIMUM_LIVE: usize = 8 * 16_000;
/// Heard again with every piece, so a word cut in two is rarely lost.
pub const LIVE_OVERLAP: usize = 32_000;
const WINDOW: usize = 3_200;

fn energy(samples: &[f32], at: usize) -> f32 {
    samples[at..at + WINDOW].iter().map(|s| s * s).sum()
}
/// The middle of the quietest window that ends by `end`, looking back three seconds at most.
fn quietest(samples: &[f32], start: usize, end: usize) -> usize {
    let (mut least, mut cut) = (f32::INFINITY, end);
    for at in (start.max(end.saturating_sub(48_000))..=end - WINDOW).step_by(160) {
        let e = energy(samples, at);
        if e <= least {
            (least, cut) = (e, at + WINDOW / 2);
        }
    }
    cut
}

pub fn live_overlap_start(samples: &[f32], start: usize) -> usize {
    if start <= LIVE_OVERLAP {
        return 0;
    }
    let mut cut = start - LIVE_OVERLAP;
    let mut best = energy(samples, cut);
    for at in (start.saturating_sub(48_000)..=start - WINDOW).step_by(160) {
        let e = energy(samples, at);
        if e < best {
            (best, cut) = (e, at + WINDOW / 2);
        }
    }
    cut
}
pub fn live_cut(samples: &[f32], start: usize, end: usize) -> usize {
    if end - start < MINIMUM_LIVE { start } else { quietest(samples, start, end) }
}
pub fn ends_in_pause(samples: &[f32], start: usize, end: usize) -> bool {
    if end - start < MINIMUM_LIVE {
        return false;
    }
    let windows = |from: usize| (from..=end - WINDOW).step_by(1_600).map(|at| energy(samples, at));
    let peak = windows(start).fold(0.0, f32::max);
    if peak <= 0.0 {
        return false;
    }
    let tail: Vec<f32> = windows(start.max(end.saturating_sub(8_000))).collect();
    !tail.is_empty() && tail.iter().sum::<f32>() / tail.len() as f32 <= peak * 0.05
}
/// Pieces no longer than `most` that cover everything.
pub fn ranges(samples: &[f32], most: usize) -> Vec<Range<usize>> {
    let (mut all, mut start) = (vec![], 0);
    while start < samples.len() {
        let mut end = (start + most).min(samples.len());
        if end < samples.len() && end - start >= WINDOW {
            end = quietest(samples, start, end);
        }
        all.push(start..end);
        start = end;
    }
    all
}
