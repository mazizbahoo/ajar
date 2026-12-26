//! The original's HyperKeyEngineTests. There a press rewrites the flags of the events that follow; here it presses keys
//! of its own, so the same inputs are asked for the keys that go down and up.
use ajar_core::hotkeys::*;
use ModifierKey::*;

const G: u16 = 0x47;

fn setup(key: HyperKey, includes_shift: bool) -> HyperSetup {
    HyperSetup { key, includes_shift, quick_press: QuickPress::Nothing }
}
fn all() -> Vec<HyperSetup> {
    HyperKey::all().flat_map(|k| [false, true].map(|s| setup(k, s))).collect()
}
fn pressed(s: HyperSetup) -> (HyperEngine, HyperStep) {
    let mut e = HyperEngine::new(s);
    let step = e.handle(s.key.vk(), true, 0.0);
    (e, step)
}
fn chord(includes_shift: bool) -> Vec<ModifierKey> {
    if includes_shift { vec![LeftControl, LeftAlt, LeftShift, LeftWin] } else { vec![LeftControl, LeftAlt, LeftWin] }
}
fn caps() -> HyperEngine {
    HyperEngine::new(setup(HyperKey::CapsLock, true))
}
const CAPS: u16 = vk::CAPS_LOCK;

#[test]
fn pressing_holds_the_chord_and_hides_the_key_itself() {
    assert_eq!(all().len(), 18);
    for s in all() {
        let (e, step) = pressed(s);
        assert_eq!(step, HyperStep { swallows: true, presses: chord(s.includes_shift), ..Default::default() }, "{s:?}");
        assert!(e.is_active());
    }
}
#[test]
fn keys_go_through_and_releasing_after_one_is_no_quick_press() {
    for s in all() {
        let (mut e, _) = pressed(s);
        assert_eq!(e.handle(G, true, 0.05), HyperStep::default());
        let up = e.handle(s.key.vk(), false, 0.1);
        assert_eq!(up, HyperStep { swallows: true, releases: chord(s.includes_shift), ..Default::default() }, "{s:?}");
        assert!(!e.is_active());
        assert_eq!(e.handle(G, true, 0.2), HyperStep::default());
    }
}
#[test]
fn a_modifier_someone_holds_stays_down_after_the_release() {
    let mut e = HyperEngine::new(setup(HyperKey::Modifier(RightWin), true));
    assert!(!e.handle(LeftAlt.vk(), true, 0.0).swallows);
    assert_eq!(e.handle(RightWin.vk(), true, 1.0).presses, [LeftControl, LeftShift, LeftWin]);
    assert_eq!(e.handle(RightWin.vk(), false, 1.1).releases, [LeftControl, LeftShift, LeftWin]);
    assert!(!e.handle(LeftAlt.vk(), false, 1.2).swallows);
}
#[test]
fn letting_go_of_a_modifier_leaves_the_chord_whole() {
    let mut e = caps();
    e.handle(LeftControl.vk(), true, 0.0);
    e.handle(CAPS, true, 0.1);
    assert!(e.handle(LeftControl.vk(), false, 0.2).swallows, "or the chord would lose its Ctrl");
    assert!(e.handle(LeftAlt.vk(), true, 0.3).swallows);
    // Alt is under a finger now, so only that finger lets go of it.
    assert_eq!(e.handle(CAPS, false, 0.4).releases, [LeftControl, LeftShift, LeftWin]);
    assert!(!e.handle(LeftAlt.vk(), false, 0.5).swallows);
}
#[test]
fn a_shift_key_without_include_shift_drops_shift_but_not_the_other_one() {
    let (mut e, step) = pressed(setup(HyperKey::Modifier(LeftShift), false));
    assert!(step.swallows && !step.presses.contains(&LeftShift));
    assert_eq!(e.handle(RightShift.vk(), true, 0.2), HyperStep::default());
}
#[test]
fn an_unused_press_tells_how_long_it_was_held() {
    for held in [0.01, 0.1, 0.8] {
        let mut e = caps();
        e.handle(CAPS, true, 0.0);
        assert_eq!(e.handle(CAPS, false, held).unused, Some(held));
    }
}
#[test]
fn a_repeat_is_swallowed_and_never_starts_the_press_anew() {
    let mut e = caps();
    e.handle(CAPS, true, 0.0);
    assert_eq!(e.handle(CAPS, true, 0.5), HyperStep { swallows: true, ..Default::default() });
    assert_eq!(e.handle(CAPS, false, 1.0).unused, Some(1.0));
}
#[test]
fn a_modifier_has_no_quick_press() {
    let (mut e, _) = pressed(setup(HyperKey::Modifier(RightAlt), true));
    assert_eq!(e.handle(RightAlt.vk(), false, 0.1).unused, None);
}
#[test]
fn a_quick_press_goes_by_how_long_the_key_was_held() {
    use QuickPressEffect::*;
    for (quick, held, on, expected) in [
        (QuickPress::OriginalKey, 0.01, true, Some(SetCapsLock(false))), (QuickPress::OriginalKey, 0.074, false, None),
        (QuickPress::OriginalKey, 0.076, false, Some(SetCapsLock(true))), (QuickPress::Escape, 5.0, true, Some(Escape)),
        (QuickPress::Nothing, 0.5, false, None),
    ] {
        assert_eq!(quick.effect(held, on), expected, "{quick:?} {held}");
    }
}
#[test]
fn an_interrupted_press_lets_go_of_the_chord_once() {
    let mut e = caps();
    e.handle(CAPS, true, 0.0);
    assert_eq!(e.reset(), chord(true));
    assert!(e.reset().is_empty());
}
#[test]
fn a_release_after_an_interruption_is_swallowed_and_the_next_press_recovers() {
    let mut e = caps();
    e.handle(CAPS, true, 0.0);
    e.reset();
    assert_eq!(e.handle(CAPS, true, 0.05), HyperStep { swallows: true, ..Default::default() }, "still the same press");
    assert_eq!(e.handle(CAPS, false, 0.1), HyperStep { swallows: true, ..Default::default() });
    e.handle(CAPS, true, 1.0);
    assert!(e.is_active());
    // One whose release was never heard ends with the pause after it.
    e.reset();
    assert_eq!(e.handle(CAPS, true, 60.0).presses, chord(true));
}
#[test]
fn a_key_that_was_down_before_we_listened_comes_up() {
    assert!(!HyperEngine::new(setup(HyperKey::Modifier(LeftControl), true)).handle(LeftControl.vk(), false, 0.0).swallows);
}
#[test]
fn a_key_is_read_from_its_setting() {
    for key in HyperKey::all() {
        assert_eq!(HyperKey::from_raw(key.raw()), Some(key));
    }
    assert_eq!(HyperKey::from_raw("rightCommand"), Some(HyperKey::Modifier(RightWin)));
    assert_eq!(HyperKey::from_raw("leftOption"), Some(HyperKey::Modifier(LeftAlt)));
    assert_eq!((HyperKey::from_raw("none"), HyperKey::from_raw("f13")), (None, None));
    assert_eq!(QuickPress::from_raw("escape"), QuickPress::Escape);
}
