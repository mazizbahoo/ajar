//! Window commands from a row or a shortcut to the window, on the made-up desktop.
mod common;
use ajar_core::hotkeys::{vk, HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::launcher::WindowCommand as C;
use ajar_core::settings::Key;
use ajar_core::window_management::presets::ShortcutPreset;
use ajar_core::window_management::sizes::CustomWindowSize;
use ajar_core::window_management::Rect;
use common::Rig;
use serde_json::json;

fn rig() -> Rig {
    let r = Rig::new();
    r.app.with(|c| c.set_setting(Key::WindowManagementEnabled, true.into()));
    r.fake.take_calls();
    r
}
/// Runs it and answers what was done to windows.
fn runs(r: &Rig, c: C, n: usize) -> Vec<String> {
    r.app.with(|core| core.run_window_command(c));
    r.calls(n)
}
/// Nothing happens, and nothing is said.
fn stays(r: &Rig, c: C) {
    r.events();
    r.app.with(|core| core.run_window_command(c));
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert!(r.fake.take_calls().is_empty() && !r.events().iter().any(|e| e.starts_with("hud")), "{c:?}");
}
fn says(r: &Rig, c: C, text: &str) {
    r.events();
    r.app.with(|core| core.run_window_command(c));
    r.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.contains(text)));
    assert!(r.fake.take_calls().is_empty());
}

#[test]
fn the_switches_decide_what_the_launcher_holds() {
    let r = Rig::expanded();
    let listed = |name: &str| {
        r.send("palette.query", json!({ "text": name }));
        r.titles().contains(&name.to_owned())
    };
    r.app.with(|c| c.save_window_size(&CustomWindowSize::new("Reading Column"))).unwrap();
    assert!(!listed("Left Half") && !listed("Reading Column"), "off to begin with");
    r.app.with(|c| c.set_setting(Key::WindowManagementEnabled, true.into()));
    assert!(listed("Left Half") && listed("Reading Column"));
    r.app.with(|c| c.set_setting(Key::WindowManagementShowInLauncher, false.into()));
    assert!(!listed("Left Half") && !listed("Reading Column"));
}
#[test]
fn a_row_moves_the_window_behind_the_palette() {
    let r = Rig::expanded();
    r.app.with(|c| c.set_setting(Key::WindowManagementEnabled, true.into()));
    // Whatever comes to the front meanwhile, the command is for the one the user was in.
    r.fake.desk.lock().unwrap().front = None;
    r.fake.take_calls();
    r.events();
    r.send("palette.query", json!({ "text": "Left Half" }));
    r.key("Enter");
    assert_eq!(r.calls(1), ["place 1 at 0 0 800 960"]);
    assert!(r.events().contains(&"hide true".into()), "the focus goes back to it");
}
#[test]
fn a_shortcut_moves_the_window_in_front_and_only_while_it_is_on() {
    let r = rig();
    let key = KeyShortcut::new(vk::LEFT, Modifiers::CTRL | Modifiers::ALT);
    r.app.with(|c| c.set_hotkey(HotKeyAction::WindowCommand(C::RightHalf), Some(HotKeyBinding::Combo(key))));
    assert!(r.fake.presses(key));
    assert_eq!(r.calls(1), ["place 1 at 800 0 800 960"]);
    r.app.with(|c| c.set_setting(Key::WindowManagementEnabled, false.into()));
    assert!(!r.fake.presses(key), "given back to other apps");
}
#[test]
fn the_gap_the_cycle_and_the_way_back_are_kept_to() {
    let r = rig();
    r.app.with(|c| c.set_setting(Key::WindowGap, 10.into()));
    r.app.with(|c| c.set_setting(Key::WindowCycle, "sizes".into()));
    assert_eq!(runs(&r, C::Maximize, 1), ["place 1 at 10 10 1580 940"]);
    r.app.with(|c| c.set_setting(Key::WindowGap, 0.into()));
    assert_eq!(runs(&r, C::Maximize, 1), ["place 1 at 0 0 1600 960 whole"]);
    assert_eq!(runs(&r, C::LeftHalf, 1), ["place 1 at 0 0 800 960"]);
    assert_eq!(runs(&r, C::LeftHalf, 1), ["place 1 at 0 0 533 960"]);
    assert_eq!(runs(&r, C::LeftHalf, 1), ["place 1 at 0 0 1067 960"]);
    assert_eq!(runs(&r, C::Restore, 1), ["place 1 at 100 100 800 600"]);
}
#[test]
fn a_move_to_the_next_display_wraps_only_when_asked_to() {
    let r = rig();
    runs(&r, C::LeftHalf, 1);
    assert_eq!(runs(&r, C::NextDisplay, 1), ["place 1 at 1600 0 600 800"], "still the left half");
    r.app.with(|c| c.set_setting(Key::WindowWrapsDisplays, false.into()));
    stays(&r, C::NextDisplay);
    r.app.with(|c| c.set_setting(Key::WindowWrapsDisplays, true.into()));
    assert_eq!(runs(&r, C::NextDisplay, 1), ["place 1 at 0 0 800 960"]);
}
#[test]
fn fullscreen_is_left_for_a_move_and_come_back_to() {
    let r = rig();
    assert_eq!(runs(&r, C::ToggleFullscreen, 1), ["fullscreen 1 true"]);
    let moved = runs(&r, C::NextDisplay, 3);
    assert_eq!((&*moved[0], moved[1].starts_with("place 1 at "), &*moved[2]), ("fullscreen 1 false", true, "fullscreen 1 true"));
    assert_eq!(runs(&r, C::LeftHalf, 2), ["fullscreen 1 false", "place 1 at 1600 0 600 800"]);
    assert_eq!(runs(&r, C::Restore, 1), ["fullscreen 1 true"]);
    stays(&r, C::Restore);
    // One display only: the window is not taken out of fullscreen for a move that leads nowhere.
    r.fake.desk.lock().unwrap().screens.pop();
    stays(&r, C::NextDisplay);
    assert_eq!(runs(&r, C::ToggleFullscreen, 1), ["fullscreen 1 false"]);
}
#[test]
fn a_stubborn_window_keeps_its_side_and_a_fixed_one_only_moves() {
    let r = rig();
    r.fake.desk.lock().unwrap().least = (900.0, 0.0);
    assert_eq!(runs(&r, C::RightHalf, 1), ["place 1 at 700 0 900 960"]);
    let mut desk = r.fake.desk.lock().unwrap();
    let w = desk.windows.get_mut(&1).unwrap();
    (w.can_resize, w.frame) = (false, Rect::new(50.0, 50.0, 300.0, 200.0));
    drop(desk);
    assert_eq!(runs(&r, C::RightHalf, 1), ["place 1 at 1300 0 300 200"]);
    stays(&r, C::ToggleFullscreen);
}
#[test]
fn what_cannot_be_moved_is_said() {
    let r = rig();
    r.fake.desk.lock().unwrap().windows.get_mut(&1).unwrap().can_move = false;
    says(&r, C::LeftHalf, "can’t be moved");
    r.fake.desk.lock().unwrap().locked.insert(1);
    says(&r, C::LeftHalf, "runs as administrator");
    // With no window at all there is nothing to say.
    r.fake.desk.lock().unwrap().front = None;
    stays(&r, C::LeftHalf);
}
#[test]
fn switching_desktops_does_not_pull_the_old_one_back() {
    let r = rig();
    r.app.toggle_palette();
    r.events();
    assert_eq!(runs(&r, C::NextSpace, 1), ["desktop next"]);
    assert!(r.events().contains(&"hide false".into()));
    assert_eq!(runs(&r, C::PreviousSpace, 1), ["desktop previous"]);
}
#[test]
fn a_size_of_ones_own_runs_is_undone_and_deleted_with_its_shortcut() {
    let r = rig();
    let size = r.app.with(|c| c.save_window_size(&CustomWindowSize::new("Column"))).unwrap();
    let key = KeyShortcut::new(vk::LEFT, Modifiers::CTRL | Modifiers::ALT);
    let action = HotKeyAction::CustomWindowSize(size.id);
    assert_eq!(HotKeyAction::from_key(&action.key()), Some(action.clone()));
    assert_eq!(r.app.with(|c| c.hotkey_name(&action)), "Column");
    r.app.with(|c| c.set_hotkey(action, Some(HotKeyBinding::Combo(key))));
    assert!(r.fake.presses(key));
    assert!(r.calls(1)[0].starts_with("place 1 at "));
    assert_eq!(runs(&r, C::Restore, 1), ["place 1 at 100 100 800 600"]);
    r.events();
    r.app.with(|c| c.delete_window_size(size.id));
    let all = r.events();
    let dialog = all.iter().find_map(|e| e.strip_prefix("dialog ")).unwrap();
    let dialog: serde_json::Value = serde_json::from_str(dialog).unwrap();
    r.app.handle("dialog", "dialog.choose", json!({ "id": dialog["id"], "i": 0 })).unwrap();
    assert!(!r.fake.presses(key));
    assert!(r.app.with(|c| c.windows.sizes.all().is_empty()));
}

#[test]
fn a_preset_asks_before_it_replaces_and_skips_what_is_taken() {
    let r = rig();
    let combo = |key: u16, m: Modifiers| KeyShortcut::new(key, m);
    let main = Modifiers::CTRL | Modifiers::ALT;
    let own = combo(b'L'.into(), main);
    r.app.with(|c| c.set_hotkey(HotKeyAction::WindowCommand(C::LeftHalf), Some(HotKeyBinding::Combo(own))));
    r.fake.keyboard.lock().unwrap().taken.insert(combo(b'C'.into(), main));
    r.events();
    r.app.with(|c| c.apply_window_preset(ShortcutPreset::Rectangle));
    let all = r.events();
    let dialog: serde_json::Value = serde_json::from_str(all.iter().find_map(|e| e.strip_prefix("dialog ")).unwrap()).unwrap();
    assert_eq!(dialog["title"], "Replace 1 shortcuts?");
    assert_eq!(dialog["message"], "Left Half will use the Rectangle / Magnet keys instead of the ones you set.");
    assert!(r.fake.presses(own), "nothing changes before the answer");
    r.calls(1);
    r.app.handle("dialog", "dialog.choose", json!({ "id": dialog["id"], "i": 0 })).unwrap();
    assert!(!r.fake.presses(own));
    assert!(r.fake.presses(combo(vk::LEFT, main)) && !r.fake.presses(combo(b'C'.into(), main)));
    assert!(r.events().iter().any(|e| e.contains("Applied Rectangle / Magnet shortcuts — 1 skipped, keys in use")));
    assert_eq!(r.app.with(|c| c.window_preset()), None);
    // The next one takes over the keys they share without a clash.
    r.fake.keyboard.lock().unwrap().taken.clear();
    r.app.with(|c| c.apply_window_preset(ShortcutPreset::Spectacle));
    let all = r.events();
    let dialog: serde_json::Value = serde_json::from_str(all.iter().find_map(|e| e.strip_prefix("dialog ")).unwrap()).unwrap();
    r.app.handle("dialog", "dialog.choose", json!({ "id": dialog["id"], "i": 0 })).unwrap();
    assert_eq!(r.app.with(|c| c.window_preset()), Some(ShortcutPreset::Spectacle));
    r.app.with(|c| c.apply_window_preset(ShortcutPreset::Spectacle));
    assert!(r.events().iter().any(|e| e.contains("Spectacle shortcuts already set")));
}
