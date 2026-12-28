//! The two sounds of a recording, made here: a rising pair of notes when it starts, a falling one when it stops.

use ajar_core::dictation::wire::SAMPLE_RATE;
use std::f32::consts::TAU;
use std::sync::LazyLock;

pub static START: LazyLock<Vec<u8>> = LazyLock::new(|| wave(&[(587.33, 0.0), (880.0, 0.075)], 0.26));
pub static STOP: LazyLock<Vec<u8>> = LazyLock::new(|| wave(&[(880.0, 0.0), (587.33, 0.075)], 0.3));

/// Each note by its pitch and when it is struck. It fades like a bell.
fn wave(notes: &[(f32, f32)], seconds: f32) -> Vec<u8> {
    let count = (SAMPLE_RATE as f32 * seconds) as usize;
    let at = |n: usize| {
        let now = n as f32 / SAMPLE_RATE as f32;
        let note = |&(pitch, from): &(f32, f32)| {
            let since = now - from;
            if since < 0.0 {
                return 0.0;
            }
            let loud = (since / 0.004).min(1.0) * (-since * 22.0).exp();
            loud * ((TAU * pitch * since).sin() + 0.2 * (TAU * 2.0 * pitch * since).sin())
        };
        let end = ((seconds - now) / 0.02).min(1.0);
        0.22 * end * notes.iter().map(note).sum::<f32>()
    };
    let bytes = count as u32 * 2;
    let rate = SAMPLE_RATE as u32;
    let mut all = vec![];
    all.extend(b"RIFF");
    all.extend((36 + bytes).to_le_bytes());
    all.extend(b"WAVEfmt ");
    all.extend(16u32.to_le_bytes());
    for part in [1u16, 1] {
        all.extend(part.to_le_bytes());
    }
    all.extend(rate.to_le_bytes());
    all.extend((rate * 2).to_le_bytes());
    for part in [2u16, 16] {
        all.extend(part.to_le_bytes());
    }
    all.extend(b"data");
    all.extend(bytes.to_le_bytes());
    all.extend((0..count).flat_map(|n| ((at(n) * f32::from(i16::MAX)) as i16).to_le_bytes()));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_are_whole_and_quiet_files_that_end_in_silence() {
        for cue in [&START, &STOP] {
            let length = u32::from_le_bytes(cue[40..44].try_into().unwrap()) as usize;
            assert_eq!((&cue[..4], cue.len()), (&b"RIFF"[..], 44 + length));
            let samples: Vec<i16> = cue[44..].chunks(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
            let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((3000..12000).contains(&peak), "{peak}");
            assert!(samples[samples.len() - 5..].iter().all(|s| s.unsigned_abs() < 40));
        }
        assert_ne!(*START, *STOP);
    }
}
