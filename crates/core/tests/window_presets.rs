//! After the original's WindowPresetTests.
use ajar_core::hotkeys::{vk, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::launcher::WindowCommand as C;
use ajar_core::window_management::presets::{PresetPlan, ShortcutPreset as P};

fn combo(key: u16, m: Modifiers) -> HotKeyBinding {
    HotKeyBinding::Combo(KeyShortcut::new(key, m))
}
fn own() -> HotKeyBinding {
    combo(b'L'.into(), Modifiers::hyper(false))
}
fn unrelated() -> HotKeyBinding {
    combo(b'H'.into(), Modifiers::hyper(false))
}

#[test]
fn a_preset_binds_distinct_keys_windows_does_not_need() {
    for p in P::ALL {
        let all = p.bindings();
        assert!(!all.is_empty());
        assert_eq!(all.values().collect::<std::collections::BTreeSet<_>>().len(), all.len());
        for (c, b) in all {
            let m = b.shortcut().unwrap().modifiers;
            assert_ne!(m.without(Modifiers::SHIFT), Modifiers::NONE, "{c:?} has a modifier");
            assert!(m != (Modifiers::CTRL | Modifiers::WIN) && m != Modifiers::WIN, "{c:?} is a shortcut of Windows");
        }
    }
    let main = Modifiers::CTRL | Modifiers::ALT;
    assert_eq!(P::Rectangle.bindings()[&C::LeftHalf], combo(vk::LEFT, main));
    assert_eq!(P::Spectacle.bindings()[&C::Restore], combo(b'Z'.into(), main));
}
#[test]
fn a_plan_asks_only_about_what_it_replaces() {
    let plan = PresetPlan::new(P::Rectangle, &Default::default());
    assert_eq!((plan.assignments, plan.displaced.len(), plan.overwritten.len()), (P::Rectangle.bindings(), 0, 0));
    assert_eq!(PresetPlan::new(P::Spectacle, &P::Spectacle.bindings()), PresetPlan::default());

    let preset = P::Rectangle.bindings();
    let plan = PresetPlan::new(P::Rectangle, &[(C::LeftHalf, own()), (C::RightHalf, preset[&C::RightHalf])].into());
    assert_eq!(plan.assignments.get(&C::LeftHalf), preset.get(&C::LeftHalf));
    assert_eq!((plan.assignments.get(&C::RightHalf), plan.overwritten), (None, vec![C::LeftHalf]));

    let preset = P::Spectacle.bindings();
    assert!(!preset.contains_key(&C::MoveLeft));
    let plan = PresetPlan::new(P::Spectacle, &[(C::MoveLeft, preset[&C::LeftHalf])].into());
    assert_eq!((plan.displaced, plan.overwritten), (vec![C::MoveLeft], vec![C::MoveLeft]));
    let plan = PresetPlan::new(P::Spectacle, &[(C::MoveLeft, unrelated())].into());
    assert!(plan.displaced.is_empty() && plan.overwritten.is_empty() && !plan.assignments.contains_key(&C::MoveLeft));
}
#[test]
fn a_preset_is_recognised_until_one_key_changes() {
    assert_eq!(P::matching(&Default::default()), None);
    let mut all = P::Rectangle.bindings();
    all.insert(C::MoveLeft, unrelated());
    assert_eq!(P::matching(&all), Some(P::Rectangle));
    all.insert(C::LeftHalf, own());
    assert_eq!(P::matching(&all), None);
    all.remove(&C::LeftHalf);
    assert_eq!(P::matching(&all), None);
}
