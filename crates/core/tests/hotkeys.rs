//! The original's hotkey tests, on Windows' keys: Win where a Mac has Command. Globe and Secure Input have no
//! counterpart, so theirs are left out.

use ajar_core::hotkeys::*;
use ajar_core::launcher::{CommandId, SystemAction, WindowCommand};
use ajar_core::settings::Defaults;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

const CTRL: Modifiers = Modifiers::CTRL;
const ALT: Modifiers = Modifiers::ALT;
const SHIFT: Modifiers = Modifiers::SHIFT;
const WIN: Modifiers = Modifiers::WIN;
const G: u16 = b'G' as u16;
const K: u16 = b'K' as u16;
const SLASH: u16 = 0xBF;
const EQUAL: u16 = 0xBB;

fn names(hyper: Option<Modifiers>) -> KeyNames {
    let keys = [(K, "k"), (G, "g"), (0x31, "1"), (vk::KEYPAD_0 + 1, "1"), (SLASH, "/"), (EQUAL, "=")];
    KeyNames { characters: keys.map(|(k, c)| (k, c.to_owned())).into(), hyper }
}
fn plain() -> HotKeySpelling {
    HotKeySpelling::new(&names(None))
}
fn combo(key: u16, modifiers: Modifiers) -> HotKeyBinding {
    HotKeyBinding::Combo(KeyShortcut::new(key, modifiers))
}
fn chord(includes_shift: bool) -> Modifiers {
    Modifiers::hyper(includes_shift)
}
fn round_trip(b: HotKeyBinding) -> HotKeyBinding {
    serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap()
}

// ---- Spelling

#[test]
fn a_binding_spells_and_reads_back() {
    let all = chord(true);
    for (binding, text, has_hyper) in [
        (combo(vk::LEFT, CTRL | ALT), "ctrl+alt+left", false),
        (combo(K, SHIFT | WIN), "shift+win+k", false),
        (combo(vk::SPACE, ALT), "alt+space", false),
        (combo(vk::F1 + 4, Modifiers::NONE), "f5", false),
        (combo(SLASH, WIN), "win+/", false),
        (combo(vk::KEYPAD_0 + 1, WIN), "win+keypad-1", false),
        (combo(0x31, WIN), "win+1", false),
        (combo(93, CTRL), "ctrl+key-93", false),
        (HotKeyBinding::DoubleTap(Modifier::Win), "double-tap win", false),
        (HotKeyBinding::DoubleTap(Modifier::Control), "double-tap ctrl", false),
        (combo(K, all), "hyper+k", true),
        (combo(K, CTRL | ALT | WIN), "ctrl+alt+win+k", true),
    ] {
        let spelling = HotKeySpelling::new(&names(has_hyper.then_some(all)));
        assert_eq!(spelling.text(binding), text);
        assert_eq!(spelling.binding(text), Some(binding), "{text}");
    }
}
#[test]
fn modifiers_read_in_any_order_case_and_alias() {
    for (text, binding) in [
        (" Windows+Shift+K ", combo(K, SHIFT | WIN)),
        ("option+space", combo(vk::SPACE, ALT)),
        ("double-tap windows", HotKeyBinding::DoubleTap(Modifier::Win)),
    ] {
        assert_eq!(plain().binding(text), Some(binding));
    }
}
#[test]
fn without_a_hyper_key_the_chord_is_spelled_out() {
    assert_eq!(plain().text(combo(K, chord(true))), "ctrl+alt+shift+win+k");
    assert_eq!(plain().binding("hyper+k"), None);
}
#[test]
fn a_layouts_plus_key_is_spelled_after_the_separator() {
    let names = KeyNames { characters: BTreeMap::from([(EQUAL, "+".into())]), hyper: None };
    assert_eq!(HotKeySpelling::new(&names).binding("win++"), Some(combo(EQUAL, WIN)));
}
#[test]
fn what_the_recorder_refuses_does_not_read() {
    for text in ["k", "shift+k", "win+", "win+nope", "win+key-999", "double-tap fn", "left win+k"] {
        assert_eq!(plain().binding(text), None, "{text}");
    }
}

// ---- One side's modifiers

type Keys = BTreeSet<ModifierKey>;
fn up() -> Keys {
    Keys::new()
}
fn released(key: ModifierKey, double_tap: bool, held: bool) -> Option<ModifierEvent> {
    Some(ModifierEvent::Released { key, double_tap, held })
}

#[test]
fn a_sided_key_comes_from_its_own_code() {
    for (code, key) in [(0xA2, ModifierKey::LeftControl), (0xA3, ModifierKey::RightControl), (0x5C, ModifierKey::RightWin)] {
        assert_eq!(ModifierKey::from_vk(code), Some(key));
    }
    assert_eq!(ModifierKey::from_vk(vk::CAPS_LOCK), None);
}
#[test]
fn sided_bindings_keep_their_side_in_both_files() {
    for key in ModifierKey::ALL {
        for b in [HotKeyBinding::Modifier(key), HotKeyBinding::DoubleModifier(key)] {
            assert_eq!(round_trip(b), b);
            assert_eq!(plain().binding(&plain().text(b)), Some(b));
        }
    }
}
#[test]
fn a_sided_key_presses_at_once_and_taps_on_release() {
    for key in ModifierKey::ALL {
        let mut d = ModifierKeyDetector::default();
        assert_eq!(d.handle([key].into(), 0.0), Some(ModifierEvent::Pressed(key)));
        assert_eq!(d.handle(up(), 0.05), released(key, false, false));
        d.handle([key].into(), 0.2);
        assert_eq!(d.handle(up(), 0.25), released(key, true, false));
        // Held instead, it is told as held.
        d.handle([key].into(), 1.0);
        assert_eq!(d.handle(up(), 2.0), released(key, false, true));
        // A chord cannot finish as a hold, and neither can what a reset forgot.
        d.handle([key].into(), 3.0);
        d.cancel();
        assert_eq!(d.handle(up(), 4.0), None);
        d.handle([key].into(), 5.0);
        d.reset();
        assert_eq!(d.handle(up(), 6.0), None);
    }
}
#[test]
fn opposite_sides_cannot_complete_each_others_double_tap() {
    let mut d = ModifierKeyDetector::default();
    d.handle([ModifierKey::LeftWin].into(), 0.0);
    d.handle(up(), 0.05);
    d.handle([ModifierKey::RightWin].into(), 0.1);
    assert_eq!(d.handle(up(), 0.15), released(ModifierKey::RightWin, false, false));
}
#[test]
fn holding_both_win_keys_cancels_the_lone_press() {
    let (left, right) = (ModifierKey::LeftWin, ModifierKey::RightWin);
    let mut d = ModifierKeyDetector::default();
    d.handle([left].into(), 1.0);
    assert_eq!(d.handle([left, right].into(), 1.1), Some(ModifierEvent::Cancelled));
    assert_eq!(d.handle([right].into(), 1.2), Some(ModifierEvent::Cancelled), "unwinding starts no fresh hold");
    assert_eq!(d.handle(up(), 1.3), None, "the chord's release triggers no tap");
}
#[test]
fn conflicts_follow_the_keys_that_take_part() {
    use HotKeyBinding as B;
    let left = ModifierKey::LeftWin;
    assert_eq!(B::Modifier(left).caps(&names(None)), ["Left", "Win"]);
    assert!(!B::Modifier(left).conflicts(B::Modifier(ModifierKey::RightWin), false));
    assert!(B::DoubleTap(Modifier::Win).conflicts(B::DoubleModifier(left), false));
    assert!(!B::Modifier(left).conflicts(B::DoubleModifier(left), false));
    assert!(B::Modifier(left).conflicts(B::DoubleModifier(left), true));
    assert!(B::Modifier(left).conflicts(B::DoubleTap(Modifier::Win), true), "nor a generic double tap");
}

// ---- Commands

#[test]
fn a_double_tap_shows_its_key_twice() {
    for m in Modifier::ALL {
        assert_eq!(HotKeyBinding::DoubleTap(m).caps(&names(None)), [m.cap(), m.cap()]);
    }
    let raw: Vec<String> = Modifier::ALL.iter().map(|m| serde_json::to_string(m).unwrap()).collect();
    assert_eq!(raw, ["\"control\"", "\"alt\"", "\"shift\"", "\"win\""]);
}
#[test]
fn microphone_mute_persists_under_its_own_key() {
    let microphone = HotKeyAction::SystemAction(SystemAction::ToggleMicrophoneMute).key();
    assert_eq!(microphone, "hotkey.systemAction.toggle-microphone-mute");
    assert_ne!(microphone, HotKeyAction::SystemAction(SystemAction::ToggleMute).key());
}
#[test]
fn only_the_query_driven_pair_and_quit_are_unbindable() {
    let refused: Vec<_> = CommandId::ALL.iter().filter(|c| HotKeyAction::command(**c).is_none()).collect();
    assert_eq!(refused.len(), 3);
    for c in [CommandId::OpenInBrowser, CommandId::RunShellCommand, CommandId::Quit] {
        assert!(refused.contains(&&c));
    }
}
#[test]
fn every_action_has_a_key_of_its_own_that_reads_back() {
    let id = Uuid::new_v4();
    let mut all: Vec<HotKeyAction> = CommandId::ALL.iter().filter_map(|c| HotKeyAction::command(*c)).collect();
    assert!(all.iter().all(|a| matches!(a, HotKeyAction::Command(c) if a.key() == format!("hotkey.{}", c.raw()))));
    all.extend(SystemAction::ALL.iter().map(|a| HotKeyAction::SystemAction(*a)));
    all.extend(WindowCommand::ALL.iter().map(|a| HotKeyAction::WindowCommand(*a)));
    all.extend([
        HotKeyAction::TogglePalette,
        HotKeyAction::App("c.o.m".into()),
        HotKeyAction::SettingsPane("ms-settings:display".into()),
        HotKeyAction::CustomCommand(id),
        HotKeyAction::Quicklink(id),
        HotKeyAction::Snippet("C:\\s\\a.b.md".into()),
    ]);
    let keys: BTreeSet<String> = all.iter().map(HotKeyAction::key).collect();
    assert_eq!(keys.len(), all.len());
    for a in all {
        assert_eq!(HotKeyAction::from_key(&a.key()), Some(a));
    }
}

// ---- The Hyper chord

#[test]
fn hyper_is_exactly_ctrl_alt_win_with_shift_only_when_included() {
    assert_eq!(chord(false), CTRL | ALT | WIN);
    assert_eq!(chord(true), CTRL | ALT | SHIFT | WIN);
    for shift in [false, true] {
        assert_eq!(chord(shift).caps(Some(chord(shift))), ["✦"]);
        assert_eq!(chord(shift).caps(None).len(), 3 + shift as usize, "literal without a Hyper Key");
    }
}
#[test]
fn only_the_exact_chord_collapses() {
    assert_eq!((CTRL | ALT | WIN).caps(Some(chord(true))), ["Ctrl", "Alt", "Win"]);
    assert_eq!(chord(true).caps(Some(chord(false))), ["✦", "Shift"]);
    assert_eq!((WIN | SHIFT).caps(Some(chord(false))), ["Shift", "Win"]);
}
#[test]
fn unknown_bits_are_dropped() {
    assert_eq!(Modifiers::from(u8::MAX), chord(true));
    let read: KeyShortcut = serde_json::from_str(r#"{"key":71,"modifiers":255}"#).unwrap();
    assert_eq!(read, KeyShortcut::new(G, chord(true)));
}
#[test]
fn the_chord_follows_include_shift_both_ways() {
    let (narrow, wide) = (KeyShortcut::new(G, chord(false)), KeyShortcut::new(G, chord(true)));
    assert_eq!(narrow.retargeting_hyper(true), wide);
    assert_eq!(wide.retargeting_hyper(false), narrow);
    assert_eq!(narrow.retargeting_hyper(false), narrow);
    assert_eq!(wide.retargeting_hyper(true), wide);
    for m in [WIN | SHIFT, ALT, CTRL | ALT, Modifiers::NONE] {
        for shift in [false, true] {
            assert_eq!(KeyShortcut::new(G, m).retargeting_hyper(shift), KeyShortcut::new(G, m));
        }
    }
}

// ---- Recorder caps

#[test]
fn a_sided_key_shows_a_small_letter_and_one_cap() {
    let n = names(None);
    for key in ModifierKey::ALL {
        let (one, two) = (HotKeyBinding::Modifier(key), HotKeyBinding::DoubleModifier(key));
        let cap = key.modifier().cap();
        assert_eq!(one.recorder_prefix().as_deref(), Some(if key.is_left() { "L" } else { "R" }));
        assert_eq!(one.recorder_caps(&n), [cap]);
        assert_eq!(two.recorder_prefix(), None);
        assert_eq!(two.recorder_caps(&n), [cap, cap]);
    }
    for b in [HotKeyBinding::DoubleTap(Modifier::Win), combo(G, WIN | SHIFT)] {
        assert_eq!(b.recorder_prefix(), None);
        assert_eq!(b.recorder_caps(&n), b.caps(&n));
    }
}
#[test]
fn a_recorded_hyper_chord_shows_its_star() {
    for shift in [false, true] {
        let recorded = KeyShortcut::capture(G, chord(shift)).unwrap();
        assert_eq!(HotKeyBinding::Combo(recorded).recorder_caps(&names(Some(chord(shift)))), ["✦", "G"]);
    }
}

// ---- Hyper beside the sided modifiers

fn hyper_presses() -> Vec<Keys> {
    use ModifierKey::*;
    let mut all = vec![];
    for shift in [false, true] {
        for own in [None, Some(RightControl), Some(RightAlt), Some(RightWin), Some(RightShift).filter(|_| shift)] {
            let mut keys: Keys = [LeftControl, LeftAlt, LeftWin].into();
            keys.extend(shift.then_some(LeftShift));
            keys.extend(own);
            all.push(keys);
        }
    }
    all
}
#[test]
fn hyper_cannot_start_a_hold_or_complete_a_tap() {
    for keys in hyper_presses() {
        for duration in [0.05, 0.8] {
            let (mut sided, mut generic) = (ModifierKeyDetector::default(), DoubleTapDetector::default());
            let modifiers: BTreeSet<Modifier> = keys.iter().map(|k| k.modifier()).collect();
            for time in [0.0, 1.0] {
                assert_eq!(sided.handle(keys.clone(), time), Some(ModifierEvent::Cancelled));
                assert_eq!(sided.handle(keys.clone(), time + 0.01), None);
                assert_eq!(sided.handle(up(), time + duration), None);
                assert_eq!(generic.handle(modifiers.clone(), time), None);
                assert_eq!(generic.handle([].into(), time + duration), None);
            }
        }
    }
}
#[test]
fn hyper_cancels_and_interrupts_another_key() {
    for keys in hyper_presses() {
        for survivor in ModifierKey::ALL {
            let alone: Keys = [survivor].into();
            let mut d = ModifierKeyDetector::default();
            d.handle(alone.clone(), 0.0);
            let both: Keys = keys.union(&alone).copied().collect();
            assert_eq!(d.handle(both, 0.05), Some(ModifierEvent::Cancelled));
            assert_eq!(d.handle(alone.clone(), 0.1), Some(ModifierEvent::Cancelled));
            assert_eq!(d.handle(up(), 0.15), None);
            d.handle(alone.clone(), 0.2);
            assert_eq!(d.handle(up(), 0.25), released(survivor, false, false), "a fresh tap");
            d.handle(keys.clone(), 0.3);
            d.handle(up(), 0.35);
            d.handle(alone.clone(), 0.4);
            assert_eq!(d.handle(up(), 0.45), released(survivor, false, false), "Hyper interrupts an awaiting double tap");
        }
    }
}

// ---- Double taps

#[derive(Default)]
struct Taps {
    detector: DoubleTapDetector,
    fired: Vec<Modifier>,
}
impl Taps {
    fn press(&mut self, held: &[Modifier], at: f64) {
        self.fired.extend(self.detector.handle(held.iter().copied().collect(), at));
    }
    fn release(&mut self, at: f64) {
        self.press(&[], at);
    }
    fn hold(&mut self, m: Modifier, at: f64, hold: f64) {
        self.press(&[m], at);
        self.release(at + hold);
    }
    fn tap(&mut self, m: Modifier, at: f64) {
        self.hold(m, at, 0.05);
    }
}
use Modifier::{Alt, Shift, Win};

#[test]
fn a_clean_double_tap_fires_on_the_second_release() {
    for m in Modifier::ALL {
        let mut t = Taps::default();
        t.tap(m, 0.0);
        t.press(&[m], 0.15);
        assert!(t.fired.is_empty());
        t.release(0.20);
        assert_eq!(t.fired, [m]);
    }
}
#[test]
fn a_held_press_is_not_a_tap() {
    let mut first = Taps::default();
    first.hold(Win, 0.0, MAX_HOLD + 0.01);
    first.tap(Win, 0.5);
    assert!(first.fired.is_empty());
    let mut second = Taps::default();
    second.tap(Win, 0.0);
    second.hold(Win, 0.10, MAX_HOLD + 0.01);
    assert!(second.fired.is_empty());
}
#[test]
fn the_gap_has_an_end_and_the_slowest_pair_still_fires() {
    let mut late = Taps::default();
    late.tap(Win, 0.0);
    late.tap(Win, 0.05 + MAX_GAP + 0.01);
    assert!(late.fired.is_empty());
    let mut slow = Taps::default();
    slow.hold(Win, 0.0, MAX_HOLD - 0.001);
    slow.hold(Win, MAX_HOLD + MAX_GAP - 0.002, MAX_HOLD - 0.001);
    assert_eq!(slow.fired, [Win]);
}
#[test]
fn a_late_second_tap_seeds_the_next_pair() {
    let mut t = Taps::default();
    t.tap(Win, 0.0);
    t.tap(Win, 1.0);
    assert!(t.fired.is_empty());
    t.tap(Win, 1.15);
    assert_eq!(t.fired, [Win]);
}
#[test]
fn chords_are_no_taps() {
    let mut unwinding = Taps::default();
    unwinding.tap(Win, 0.0);
    unwinding.press(&[Win], 0.15);
    unwinding.press(&[Win, Shift], 0.17);
    unwinding.press(&[Win], 0.19);
    unwinding.release(0.21);
    assert!(unwinding.fired.is_empty());
    let mut twice = Taps::default();
    for at in [0.0, 0.10] {
        twice.press(&[Win, Shift], at);
        twice.release(at + 0.05);
    }
    assert!(twice.fired.is_empty());
}
#[test]
fn two_different_modifiers_are_no_pair_but_the_second_starts_its_own() {
    let mut t = Taps::default();
    t.tap(Win, 0.0);
    t.tap(Shift, 0.15);
    assert!(t.fired.is_empty());
    t.tap(Shift, 0.30);
    assert_eq!(t.fired, [Shift]);
}
#[test]
fn a_key_or_a_click_cancels_the_pair() {
    let mut between = Taps::default();
    between.tap(Alt, 0.0);
    between.detector.cancel();
    between.tap(Alt, 0.14);
    assert!(between.fired.is_empty());
    let mut shortcut = Taps::default();
    shortcut.press(&[Win], 0.0);
    shortcut.detector.cancel();
    shortcut.release(0.05);
    shortcut.tap(Win, 0.10);
    assert!(shortcut.fired.is_empty());
}
#[test]
fn a_triple_tap_fires_once_and_the_next_full_pair_fires_again() {
    let mut t = Taps::default();
    for (at, count) in [(0.0, 0), (0.15, 1), (0.30, 1), (0.45, 2)] {
        t.tap(Win, at);
        assert_eq!(t.fired.len(), count);
    }
}
#[test]
fn reset_forgets_the_waiting_tap_and_the_held_key() {
    let mut waiting = Taps::default();
    waiting.tap(Win, 0.0);
    waiting.detector.reset();
    waiting.tap(Win, 0.15);
    assert!(waiting.fired.is_empty());
    let mut held = Taps::default();
    held.press(&[Win], 0.0);
    held.detector.reset();
    held.tap(Win, 0.10);
    held.tap(Win, 0.25);
    assert_eq!(held.fired, [Win]);
}

// ---- What a tap runs

fn monitor(bound: &[HotKeyBinding]) -> TapMonitor {
    let mut m = TapMonitor::default();
    m.update(bound.iter().copied().collect(), None);
    m
}
fn tap(m: &mut TapMonitor, key: ModifierKey, at: f64) -> Option<HotKeyBinding> {
    assert_eq!(m.modifiers([key].into(), at), None);
    m.modifiers(up(), at + 0.05)
}
#[test]
fn a_single_tap_runs_at_once_unless_a_double_one_is_bound_too() {
    let (single, double) = (HotKeyBinding::Modifier(ModifierKey::RightControl), HotKeyBinding::DoubleModifier(ModifierKey::RightControl));
    let mut alone = monitor(&[single]);
    assert_eq!(tap(&mut alone, ModifierKey::RightControl, 0.0), Some(single));
    assert_eq!(tap(&mut alone, ModifierKey::LeftControl, 1.0), None);
    let mut both = monitor(&[single, double]);
    assert_eq!(tap(&mut both, ModifierKey::RightControl, 0.0), None);
    assert_eq!(both.tick(0.1), None);
    let due = both.deadline().unwrap();
    assert_eq!(both.tick(due), Some(single));
    assert_eq!(tap(&mut both, ModifierKey::RightControl, 2.0), None);
    assert_eq!(tap(&mut both, ModifierKey::RightControl, 2.15), Some(double));
    assert_eq!(both.deadline(), None);
}
#[test]
fn another_key_cancels_a_waiting_single_tap() {
    let key = ModifierKey::LeftAlt;
    let mut m = monitor(&[HotKeyBinding::Modifier(key), HotKeyBinding::DoubleTap(Modifier::Alt)]);
    tap(&mut m, key, 0.0);
    m.other_input();
    assert_eq!(m.deadline(), None);
    tap(&mut m, key, 1.0);
    m.modifiers([ModifierKey::LeftShift].into(), 1.2);
    assert_eq!(m.deadline(), None);
}
#[test]
fn a_generic_double_tap_takes_either_side() {
    let both = HotKeyBinding::DoubleTap(Modifier::Control);
    let mut m = monitor(&[both]);
    assert_eq!(tap(&mut m, ModifierKey::LeftControl, 0.0), None);
    assert_eq!(tap(&mut m, ModifierKey::RightControl, 0.15), Some(both));
}

// ---- What is kept

#[test]
fn bindings_survive_a_restart_and_clear_without_a_trace() {
    let mut d = Defaults::default();
    let mut keys = HotKeys::default();
    let (palette, link) = (HotKeyAction::TogglePalette, HotKeyAction::Quicklink(Uuid::new_v4()));
    keys.set(&mut d, palette.clone(), Some(combo(vk::SPACE, ALT)));
    keys.set(&mut d, link.clone(), Some(HotKeyBinding::DoubleTap(Modifier::Shift)));
    let mut again = HotKeys::load(&Defaults::from_json(&d.to_json()));
    assert_eq!(again.get(&palette), Some(combo(vk::SPACE, ALT)));
    assert_eq!(again.get(&link), Some(HotKeyBinding::DoubleTap(Modifier::Shift)));
    again.remove_where(&mut d, |a| *a == link);
    assert_eq!(d.raw(&link.key()), None);
    assert!(d.raw(&palette.key()).is_some());
}
#[test]
fn what_is_not_allowed_is_neither_registered_nor_listened_for() {
    let mut d = Defaults::default();
    let mut keys = HotKeys::default();
    let (one, two) = (HotKeyAction::WindowCommand(WindowCommand::LeftHalf), HotKeyAction::Snippet("sample".into()));
    keys.set(&mut d, one.clone(), Some(combo(K, WIN)));
    keys.set(&mut d, two.clone(), Some(HotKeyBinding::DoubleTap(Modifier::Shift)));
    assert_eq!(keys.combos(|_| true), BTreeMap::from([(one.key(), KeyShortcut::new(K, WIN))]));
    assert_eq!(keys.taps(|_| true).len(), 1);
    assert!(keys.combos(|_| false).is_empty() && keys.taps(|_| false).is_empty());
    assert_eq!(keys.action_of(HotKeyBinding::DoubleTap(Modifier::Shift)), Some(&two));
}
#[test]
fn a_shortcut_has_one_owner_until_it_is_cleared() {
    let mut d = Defaults::default();
    let mut keys = HotKeys::default();
    let (palette, other) = (HotKeyAction::TogglePalette, HotKeyAction::Command(CommandId::SearchEmoji));
    let b = combo(vk::SPACE, ALT);
    keys.set(&mut d, other.clone(), Some(b));
    assert_eq!(keys.owner(b, &palette), Some(&other));
    assert_eq!(keys.owner(b, &other), None);
    keys.set(&mut d, other, None);
    assert_eq!(keys.owner(b, &palette), None);
}
#[test]
fn moving_the_hyper_chord_leaves_a_collision_alone() {
    let mut d = Defaults::default();
    let mut keys = HotKeys::default();
    let (a, b, c) = (
        HotKeyAction::TogglePalette,
        HotKeyAction::Command(CommandId::SearchEmoji),
        HotKeyAction::Command(CommandId::ClipboardHistory),
    );
    keys.set(&mut d, a.clone(), Some(combo(G, chord(false))));
    keys.set(&mut d, b.clone(), Some(combo(G, chord(true))));
    keys.set(&mut d, c.clone(), Some(combo(K, chord(false))));
    keys.retarget_hyper(&mut d, true);
    assert_eq!(keys.get(&a), Some(combo(G, chord(false))));
    assert_eq!(keys.get(&b), Some(combo(G, chord(true))));
    assert_eq!(keys.get(&c), Some(combo(K, chord(true))));
}

// ---- A key that is held to talk

fn holder() -> TapMonitor {
    let mut m = TapMonitor::default();
    m.update([HotKeyBinding::Modifier(ModifierKey::RightControl)].into(), Some(ModifierKey::RightControl));
    m
}
fn press_to_talk(m: &mut TapMonitor) {
    assert_eq!(m.modifiers([ModifierKey::RightControl].into(), 0.0), None);
    assert_eq!(m.take_hold(), None, "not before it is clearly held");
    let due = m.deadline().unwrap();
    assert_eq!((due, m.tick(due), m.take_hold()), (MAX_HOLD, None, Some(Hold::Pressed)));
}
#[test]
fn holding_starts_after_a_quarter_second_and_ends_with_the_key() {
    let mut m = holder();
    press_to_talk(&mut m);
    // Return and Escape are the recording's own.
    m.end_key();
    assert_eq!(m.take_hold(), None);
    assert_eq!((m.modifiers(up(), 3.0), m.take_hold()), (None, Some(Hold::Released)));
    // A tap of it does nothing at all.
    assert_eq!(tap(&mut m, ModifierKey::RightControl, 5.0), None);
    assert_eq!((m.take_hold(), m.deadline()), (None, None));
}
#[test]
fn another_key_breaks_a_hold_off() {
    let mut m = holder();
    press_to_talk(&mut m);
    m.other_input();
    assert_eq!(m.take_hold(), Some(Hold::Cancelled));
    assert_eq!((m.modifiers(up(), 1.0), m.take_hold()), (None, None));
    // One that was part of a shortcut never starts.
    let mut m = holder();
    m.modifiers([ModifierKey::RightControl].into(), 0.0);
    m.end_key();
    assert_eq!((m.deadline(), m.tick(1.0), m.take_hold()), (None, None, None));
    let mut m = holder();
    press_to_talk(&mut m);
    m.modifiers([ModifierKey::RightControl, ModifierKey::LeftShift].into(), 1.0);
    assert_eq!(m.take_hold(), Some(Hold::Cancelled));
}
