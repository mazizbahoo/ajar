//! Global shortcuts, from the key to what it does.
mod common;
use ajar_core::hotkeys::*;
use ajar_core::launcher::{CommandId, Kind, SystemAction, Visibility};
use ajar_core::quicklinks::Quicklink;
use ajar_core::settings::Key;
use ajar_platform::{FrontApp, HotKeyEvent};
use common::Rig;
use std::time::Instant;

/// The Windows key on its own, which opens the launcher at first.
fn tap_win(r: &Rig) {
    r.fake.key_event(HotKeyEvent::Modifiers([ModifierKey::LeftWin].into()));
    r.fake.key_event(HotKeyEvent::Modifiers([].into()));
}
const ALT_SPACE: KeyShortcut = KeyShortcut { key: vk::SPACE, modifiers: Modifiers::ALT };
fn win(key: u8) -> KeyShortcut {
    KeyShortcut::new(key as u16, Modifiers::WIN | Modifiers::CTRL)
}
fn bind(r: &Rig, action: HotKeyAction, s: KeyShortcut) {
    r.app.with(|c| c.set_hotkey(action, Some(HotKeyBinding::Combo(s))));
}
fn holds(r: &Rig, action: &HotKeyAction) -> bool {
    r.fake.keyboard.lock().unwrap().held.contains_key(&action.key())
}
fn mode(r: &Rig) -> String {
    r.view()["mode"].as_str().unwrap_or_default().into()
}
fn visible(r: &Rig) -> bool {
    r.app.with(|c| c.palette.is_visible())
}

#[test]
fn the_windows_key_opens_the_palette_from_the_first_start_until_it_is_cleared() {
    let r = Rig::new();
    tap_win(&r);
    assert!(visible(&r));
    tap_win(&r);
    assert!(!visible(&r));
    // With another key it stays Windows' own.
    r.fake.key_event(HotKeyEvent::Modifiers([ModifierKey::LeftWin].into()));
    r.fake.key_event(HotKeyEvent::OtherInput);
    r.fake.key_event(HotKeyEvent::Modifiers([].into()));
    assert!(!visible(&r));
    r.app.with(|c| c.set_hotkey(HotKeyAction::TogglePalette, None));
    assert!(r.fake.keyboard.lock().unwrap().taps.is_empty());
    // It does not come back by itself.
    let again = r.app.with(|c| hotkeys_after_restart(&mut c.defaults));
    assert!(again.is_none());
}
fn hotkeys_after_restart(d: &mut ajar_core::settings::Defaults) -> Option<HotKeyBinding> {
    ajar_app::hotkeys::Shortcuts::load(d, KeyNames::default()).keys.get(&HotKeyAction::TogglePalette)
}

#[test]
fn the_shortcut_of_older_versions_moves_to_the_windows_key_once() {
    use ajar_core::settings::Defaults;
    let win = Some(HotKeyBinding::Modifier(ModifierKey::LeftWin));
    let old = |b: Option<HotKeyBinding>| {
        let mut d = Defaults::default();
        hotkeys_after_restart(&mut d);
        d.set_raw("hotkeysSeeded", true.into());
        HotKeys::load(&d).set(&mut d, HotKeyAction::TogglePalette, b);
        d
    };
    let mut d = old(Some(HotKeyBinding::Combo(ALT_SPACE)));
    assert_eq!(hotkeys_after_restart(&mut d), win);
    // Chosen again, it stays.
    HotKeys::load(&d).set(&mut d, HotKeyAction::TogglePalette, Some(HotKeyBinding::Combo(ALT_SPACE)));
    assert_eq!(hotkeys_after_restart(&mut d), Some(HotKeyBinding::Combo(ALT_SPACE)));
    // One's own choice, or none, was never the first one.
    let own = Some(HotKeyBinding::Combo(self::win(b'J')));
    assert_eq!(hotkeys_after_restart(&mut old(own)), own);
    assert_eq!(hotkeys_after_restart(&mut old(None)), None);
}

#[test]
fn a_commands_shortcut_opens_its_screen_and_closes_it_again() {
    let r = Rig::new();
    let action = HotKeyAction::Command(CommandId::SearchEmoji);
    bind(&r, action.clone(), win(b'E'));
    r.fake.presses(win(b'E'));
    assert_eq!(mode(&r), "emoji");
    r.fake.presses(win(b'E'));
    assert!(!visible(&r));
    // Hidden rows and a hidden category leave it; the feature's switch gives the key back to other apps.
    r.app.with(|c| Visibility::set_item_visible(&mut c.defaults, CommandId::SearchEmoji.raw(), false));
    r.app.with(|c| Visibility::set_kind_enabled(&mut c.defaults, Kind::Command, false));
    assert!(holds(&r, &action));
    r.app.with(|c| c.set_setting(Key::EmojiEnabled, false.into()));
    assert!(!holds(&r, &action));
    r.app.with(|c| c.set_setting(Key::EmojiEnabled, true.into()));
    assert!(holds(&r, &action));
}

#[test]
fn an_apps_shortcut_starts_it_shows_it_and_puts_it_away() {
    let r = Rig::new();
    bind(&r, HotKeyAction::App("notepad".into()), win(b'N'));
    r.fake.take_calls();
    r.fake.presses(win(b'N'));
    assert_eq!(r.calls(1), ["open C:\\ProgramData\\Start Menu\\Notepad.lnk"]);
    r.fake.running.lock().unwrap().insert("notepad".into());
    r.fake.presses(win(b'N'));
    assert_eq!(r.calls(1), ["show notepad"]);
    *r.fake.front.lock().unwrap() = Some(FrontApp { identity: "notepad".into(), name: "Notepad".into(), ..Default::default() });
    r.fake.presses(win(b'N'));
    assert_eq!(r.calls(1), ["hide notepad"]);
    r.app.with(|c| Visibility::set_kind_enabled(&mut c.defaults, Kind::Application, false));
    assert!(!r.fake.presses(win(b'N')));
}

#[test]
fn a_system_action_still_asks_and_a_switched_off_link_keeps_quiet() {
    let r = Rig::new();
    bind(&r, HotKeyAction::SystemAction(SystemAction::Restart), win(b'R'));
    r.events();
    r.fake.presses(win(b'R'));
    assert!(r.events().iter().any(|e| e.starts_with("dialog") && e.contains("Restart")));
    let link = Quicklink::new("Harbour", "https://harbour.example");
    let action = HotKeyAction::Quicklink(link.id);
    r.app.with(|c| c.set_setting(Key::QuicklinksEnabled, true.into()));
    r.app.with(|c| c.replace_quicklinks(std::slice::from_ref(&link)));
    bind(&r, action.clone(), win(b'H'));
    assert!(holds(&r, &action));
    // Deleting it takes the shortcut along.
    r.app.with(|c| c.replace_quicklinks(&[]));
    assert!(!holds(&r, &action));
    assert!(r.app.with(|c| c.defaults.raw(&action.key()).is_none()));
}

#[test]
fn a_key_another_app_has_is_reported_once_and_named() {
    let r = Rig::new();
    r.fake.keyboard.lock().unwrap().taken.insert(win(b'T'));
    r.events();
    let emoji = HotKeyAction::Command(CommandId::SearchEmoji);
    let taken = HotKeyBinding::Combo(win(b'T'));
    assert_eq!(r.app.with(|c| c.hotkey_owner(taken, &emoji)).as_deref(), Some("Windows or another app"));
    let ours = HotKeyBinding::Modifier(ModifierKey::LeftWin);
    assert_eq!(r.app.with(|c| c.hotkey_owner(ours, &emoji)).as_deref(), Some("App Launcher"));
    bind(&r, emoji, win(b'T'));
    r.app.with(|_| ());
    let said: Vec<_> = r.events().into_iter().filter(|e| e.contains("Another app uses Ctrl+Win+T")).collect();
    assert_eq!(said.len(), 1, "{said:?}");
}

#[test]
fn settings_change_a_shortcut_by_its_spelling() {
    let r = Rig::new();
    let set = |action: &str, text: Option<&str>| r.app.handle("settings", "hotkeys.set", serde_json::json!({ "action": action, "text": text }));
    let emoji = "hotkey.command:search-emoji";
    assert_eq!(set(emoji, Some("double-tap right ctrl")).unwrap()["owner"], serde_json::Value::Null);
    let all = r.app.handle("settings", "hotkeys.get", serde_json::Value::Null).unwrap();
    assert_eq!(all[emoji]["caps"], serde_json::json!(["Ctrl", "Ctrl"]));
    assert_eq!(all["hotkey.togglePalette"]["text"], "left win");
    assert_eq!(set(emoji, Some("left win")).unwrap()["owner"], "App Launcher");
    assert!(set(emoji, Some("k")).is_err() && set("hotkey.command:quit", Some("ctrl+k")).is_err());
    set(emoji, None).unwrap();
    assert!(r.app.handle("settings", "hotkeys.get", serde_json::Value::Null).unwrap()[emoji].is_null());
}

#[test]
fn a_recorder_silences_every_shortcut() {
    let r = Rig::new();
    bind(&r, HotKeyAction::TogglePalette, ALT_SPACE);
    r.app.with(|c| c.pause_hotkeys(true));
    assert!(!r.fake.presses(ALT_SPACE));
    // Start and the menus would take the keys that are being recorded.
    let masked = r.fake.keyboard.lock().unwrap().taps.clone();
    assert!([ModifierKey::LeftWin, ModifierKey::RightWin, ModifierKey::LeftAlt].iter().all(|k| masked.contains(&HotKeyBinding::Modifier(*k))));
    tap_win(&r);
    assert!(!visible(&r));
    r.app.with(|c| c.pause_hotkeys(false));
    assert!(r.fake.keyboard.lock().unwrap().taps.is_empty());
    assert!(r.fake.presses(ALT_SPACE) && visible(&r));
}

#[test]
fn a_tapped_modifier_runs_its_action_and_is_only_then_listened_for() {
    let r = Rig::new();
    let key = ModifierKey::RightControl;
    let tap = |r: &Rig| {
        r.fake.key_event(HotKeyEvent::Modifiers([key].into()));
        r.fake.key_event(HotKeyEvent::Modifiers([].into()));
    };
    r.app.with(|c| c.set_hotkey(HotKeyAction::TogglePalette, None));
    assert!(r.fake.keyboard.lock().unwrap().taps.is_empty());
    r.app.with(|c| c.set_hotkey(HotKeyAction::Command(CommandId::SearchEmoji), Some(HotKeyBinding::DoubleModifier(key))));
    assert_eq!(r.fake.keyboard.lock().unwrap().taps.len(), 1);
    tap(&r);
    assert!(!visible(&r));
    tap(&r);
    assert_eq!(mode(&r), "emoji");
    // With a single tap bound too, that one waits for a second.
    r.app.with(|c| c.set_hotkey(HotKeyAction::TogglePalette, Some(HotKeyBinding::Modifier(key))));
    r.app.with(|c| c.hide_palette(true));
    tap(&r);
    assert!(!visible(&r));
    let since = Instant::now();
    r.until(visible);
    assert!(since.elapsed().as_secs_f64() > RESOLUTION_WINDOW - 0.1);
    r.app.with(|c| c.set_hotkey(HotKeyAction::Command(CommandId::SearchEmoji), None));
    r.app.with(|c| c.set_hotkey(HotKeyAction::TogglePalette, None));
    assert!(r.fake.keyboard.lock().unwrap().taps.is_empty());
}

#[test]
fn a_row_shows_its_shortcut() {
    let r = Rig::expanded();
    bind(&r, HotKeyAction::App("paint".into()), win(b'P'));
    r.send("palette.query", serde_json::json!({ "text": "paint" }));
    let row = r.shell.2.lock().unwrap()["sections"][0]["rows"][0].clone();
    assert_eq!(row["title"], "Paint");
    assert!(row.to_string().contains(r#"["Ctrl","Win","P"]"#), "{row}");
}

#[test]
fn a_shortcut_goes_with_an_app_that_was_removed() {
    let r = Rig::new();
    let gone = HotKeyAction::App("gone.exe".into());
    bind(&r, gone.clone(), win(b'G'));
    bind(&r, HotKeyAction::App("paint".into()), win(b'P'));
    r.app.with(|c| c.refresh_apps());
    r.until(|r| !holds(r, &gone));
    assert!(holds(&r, &HotKeyAction::App("paint".into())));
}

#[test]
fn many_shortcuts_cost_a_keystroke_next_to_nothing() {
    let r = Rig::new();
    for (i, a) in SystemAction::ALL.iter().enumerate() {
        bind(&r, HotKeyAction::SystemAction(*a), KeyShortcut::new(0x30 + i as u16, Modifiers::ALT | Modifiers::WIN));
    }
    let start = Instant::now();
    for _ in 0..1000 {
        r.app.with(|_| ());
    }
    let each = start.elapsed().as_micros() / 1000;
    assert!(each < 1000, "{each} µs");
    println!("{each} µs for {} shortcuts", SystemAction::ALL.len());
}

#[test]
fn the_hyper_key_is_turned_on_shown_and_moved_with_its_shift() {
    use ajar_app::hotkeys::HyperStatus;
    let r = Rig::new();
    let action = HotKeyAction::Command(CommandId::SearchEmoji);
    let star = |shift| KeyShortcut::new(b'E' as u16, Modifiers::hyper(shift));
    bind(&r, action.clone(), star(true));
    let caps = |r: &Rig| r.app.with(|c| c.shortcuts.caps(&action).unwrap());
    let running = |r: &Rig| r.fake.keyboard.lock().unwrap().hyper;
    assert_eq!((caps(&r).len(), running(&r)), (5, None));
    r.app.with(|c| c.set_setting(Key::HyperKey, "capsLock".into()));
    r.app.with(|c| c.set_setting(Key::HyperKeyQuickPress, "escape".into()));
    assert_eq!(caps(&r), ["✦", "E"]);
    assert_eq!(running(&r), Some(HyperSetup { key: HyperKey::CapsLock, includes_shift: true, quick_press: QuickPress::Escape }));
    r.app.with(|c| c.set_setting(Key::HyperKeyIncludesShift, false.into()));
    assert_eq!(caps(&r), ["✦", "E"]);
    assert!(!r.fake.presses(star(true)) && r.fake.presses(star(false)));
    r.app.with(|c| c.set_setting(Key::HyperKey, "none".into()));
    assert_eq!((caps(&r).len(), running(&r)), (4, None));
    r.app.with(|c| c.set_setting(Key::HyperKeyIncludesShift, true.into()));
    assert_eq!(caps(&r).len(), 4, "without a Hyper Key the chord means nothing");
    r.fake.keyboard.lock().unwrap().refuses_hyper = true;
    r.app.with(|c| c.set_setting(Key::HyperKey, "rightAlt".into()));
    assert_eq!(r.app.with(|c| c.shortcuts.hyper_status), HyperStatus::Unavailable);
}
