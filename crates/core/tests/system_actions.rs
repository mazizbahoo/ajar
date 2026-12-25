//! The original's cases for the action catalog and the volume grid.
use ajar_core::launcher::{Confirmation, SystemAction};
use ajar_core::volume::{from_percent, percentage, stepped, symbol, STEPS};
use std::collections::HashSet;

const STEP: f64 = 0.05;
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn every_action_has_its_own_name_symbol_and_id() {
    let names: HashSet<_> = SystemAction::ALL.iter().map(|a| a.name().to_lowercase()).collect();
    assert_eq!((names.len(), SystemAction::ALL.len()), (32, 32));
    for a in SystemAction::ALL {
        assert!(!a.name().is_empty() && !a.symbol().is_empty());
        assert_eq!(a.entry_id(), format!("system-action:{}", a.raw()));
        assert_eq!(SystemAction::from_entry_id(&a.entry_id()), Some(*a));
    }
    assert_eq!(SystemAction::from_entry_id("system-action:unknown"), None);
    assert_eq!(SystemAction::from_raw("quit-all-apps-except-frontmost"), None);
    assert_eq!(SystemAction::offered().count(), 31);
}
#[test]
fn only_the_agreed_disruptive_actions_confirm() {
    use SystemAction::*;
    let asking: Vec<_> = SystemAction::ALL.iter().copied().filter(|a| a.confirmation() != Confirmation::None).collect();
    assert_eq!(asking, [Restart, ShutDown, LogOut, EmptyTrash, QuitAllApps]);
    for a in asking {
        match a.confirmation() {
            Confirmation::Required { title, message } => assert!(!title.is_empty() && !message.is_empty()),
            other => assert_eq!((a, other), (QuitAllApps, Confirmation::Computed)),
        }
    }
}
#[test]
fn microphone_mute_is_its_own_direct_row_apart_from_output_mute() {
    let m = SystemAction::ToggleMicrophoneMute;
    assert_eq!((m.name(), m.symbol()), ("Toggle Microphone Mute", "mic.slash.fill"));
    assert_eq!((m.entry_id().as_str(), m.confirmation()), ("system-action:toggle-microphone-mute", Confirmation::None));
    assert!(!m.shows_volume());
}

#[test]
fn a_link_percent_reads_as_a_level() {
    assert_eq!(["50", " 25% ", "0"].map(from_percent), [Some(0.5), Some(0.25), Some(0.0)]);
    for bad in ["101", "-1", "loud", "", "nan", "50%%"] {
        assert_eq!(from_percent(bad), None, "{bad}");
    }
}
#[test]
fn a_press_moves_one_line_of_the_grid() {
    for line in 0..20 {
        let level = line as f64 * STEP;
        assert!(near(stepped(level, true), level + STEP) && near(stepped(level + STEP, false), level));
    }
    for (level, up, expected) in [
        (0.37, true, 0.40), (0.37, false, 0.30), (0.01, false, 0.0), (0.99, true, 1.0), (0.021, true, 0.05),
        (0.0, false, 0.0), (1.0, true, 1.0), (-1.0, false, 0.0), (2.0, true, 1.0),
    ] {
        assert!(near(stepped(level, up), expected), "{level} {up}");
    }
    for (up, expected) in [(true, [0.40, 0.45, 0.50, 0.55]), (false, [0.30, 0.25, 0.20, 0.15])] {
        let mut level = 0.37;
        for want in expected {
            level = stepped(level, up);
            assert!(near(level, want));
        }
    }
}
#[test]
fn a_device_reading_off_the_line_still_reaches_the_end() {
    for (up, drift, end) in [(false, 0.01, 0.0), (true, -0.01, 1.0)] {
        let (mut stored, mut target) = (0.5, 0.5);
        for _ in 0..10 {
            target = stepped(stored, up);
            stored = target + drift;
        }
        assert!(near(target, end));
    }
}
#[test]
fn a_preset_sits_on_the_grid() {
    let presets: Vec<_> = SystemAction::ALL.iter().filter_map(|a| a.preset()).collect();
    assert_eq!(presets, [0.0, 0.25, 0.5, 0.75, 1.0]);
    assert!(presets.iter().all(|p| (p * STEPS).fract() == 0.0));
}
#[test]
fn the_speaker_follows_the_level() {
    for (level, muted, expected) in [
        (0.8, true, "speaker.slash.fill"), (0.0, false, "speaker.slash.fill"), (0.05, false, "speaker.wave.1.fill"),
        (0.5, false, "speaker.wave.2.fill"), (1.0, false, "speaker.wave.2.fill"),
    ] {
        assert_eq!(symbol(level, muted), expected);
    }
    assert_eq!(symbol(2.0, false), symbol(1.0, false));
    let bands: Vec<_> = (0..=20).map(|l| symbol(l as f64 * STEP, false)).collect();
    assert!(bands.is_sorted(), "a rising level never draws quieter");
    assert_eq!(bands.iter().collect::<HashSet<_>>().len(), 3);
}
#[test]
fn a_level_reads_as_a_whole_percent_the_way_the_region_writes_it() {
    for (level, expected) in [(0.0, "0%"), (0.45, "45%"), (1.0, "100%"), (1.4, "100%"), (-0.2, "0%")] {
        assert_eq!(percentage(level, 1), expected);
    }
    assert_eq!([0, 2, 3].map(|p| percentage(0.45, p)), ["45\u{a0}%", "%45", "%\u{a0}45"]);
    assert!((0..=20).all(|l| !percentage(l as f64 * STEP, 1).contains('.')));
}
