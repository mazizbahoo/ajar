//! Switch Windows on the made-up desktop.
mod common;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding, KeyShortcut, Modifiers};
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use ajar_core::window_management::Rect;
use ajar_platform::AppInfo;
use common::Rig;
use serde_json::json;

const NEXT: KeyShortcut = KeyShortcut { key: 9, modifiers: Modifiers::ALT };

fn rig() -> Rig {
    let r = Rig::expanded();
    r.key("Escape");
    let app = |name: &str| AppInfo { id: name.into(), name: name.into(), target: format!("{name}.lnk"), identity: Some(name.into()), ..Default::default() };
    *r.fake.apps.lock().unwrap() = ["paint", "notes", "mail"].map(app).into();
    r.app.with(|c| {
        c.set_setting(Key::NavigationEnabled, true.into());
        c.refresh_apps();
        c.set_hotkey(HotKeyAction::Command(CommandId::SwitchWindows), Some(HotKeyBinding::Combo(NEXT)));
        let back = KeyShortcut::new(9, Modifiers::ALT | Modifiers::SHIFT);
        c.set_hotkey(HotKeyAction::Command(CommandId::SwitchWindowsBackwards), Some(HotKeyBinding::Combo(back)));
    });
    r.until(|r| r.app.with(|c| c.index.entries().iter().any(|e| e.name == "mail")));
    {
        let mut d = r.fake.desk.lock().unwrap();
        d.windows.clear();
        d.add(1, "paint", "Boats", Rect::new(0., 0., 800., 600.));
        d.add(2, "notes", "Tides", Rect::new(0., 0., 500., 400.));
        d.add(3, "paint", "", Rect::new(0., 0., 700., 500.));
        d.add(4, "mail", "Inbox", Rect::new(0., 0., 900., 700.));
        d.open.iter_mut().find(|w| w.window == 2).unwrap().is_minimized = true;
    }
    r.fake.take_calls();
    r
}
fn open(r: &Rig) {
    assert!(r.fake.presses(NEXT));
    r.until(|r| r.view()["mode"] == "switchWindows" && r.titles().len() == 4);
}

#[test]
fn windows_stand_by_app_as_last_used_and_the_minimized_at_the_end() {
    let r = rig();
    open(&r);
    assert_eq!(r.titles(), ["Boats", "paint", "Inbox", "Tides"]);
    let rows = r.shell.2.lock().unwrap()["sections"][0]["rows"].clone();
    assert_eq!((&rows[0]["trailing"], &rows[3]["trailing"]), (&json!("paint"), &json!("notes · Minimized")));
    r.send("palette.query", json!({ "text": "notes" }));
    assert_eq!(r.titles(), ["Tides"], "found by its app");
    r.key("Enter");
    assert_eq!(r.calls(1), ["focus 2"]);
    assert_eq!(r.view()["visible"], false);
    assert!(r.events().contains(&"hide false".into()));
}
#[test]
fn a_held_shortcut_steps_and_switches_when_it_is_let_go() {
    let r = rig();
    *r.fake.held.lock().unwrap() = Modifiers::ALT;
    open(&r);
    assert_eq!(r.selected(), "Boats");
    r.fake.presses(NEXT);
    r.until(|r| r.selected() == "paint");
    r.fake.presses(NEXT);
    r.until(|r| r.selected() == "Inbox");
    // Shift comes and goes with a step back and does not end it.
    *r.fake.held.lock().unwrap() = Modifiers::ALT | Modifiers::SHIFT;
    r.fake.presses(KeyShortcut::new(9, Modifiers::ALT | Modifiers::SHIFT));
    r.until(|r| r.selected() == "paint");
    *r.fake.held.lock().unwrap() = Modifiers::ALT;
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert_eq!(r.view()["visible"], true);
    *r.fake.held.lock().unwrap() = Modifiers::NONE;
    assert_eq!(r.calls(1), ["focus 3"]);
}
#[test]
fn a_single_press_and_escape_switch_nothing() {
    let r = rig();
    *r.fake.held.lock().unwrap() = Modifiers::ALT;
    open(&r);
    *r.fake.held.lock().unwrap() = Modifiers::NONE;
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert_eq!(r.view()["visible"], true);
    *r.fake.held.lock().unwrap() = Modifiers::ALT;
    r.fake.presses(KeyShortcut::new(9, Modifiers::ALT | Modifiers::SHIFT));
    r.until(|r| r.selected() == "Tides");
    r.app.with(|c| c.hide_palette(true));
    *r.fake.held.lock().unwrap() = Modifiers::NONE;
    std::thread::sleep(std::time::Duration::from_millis(60));
    assert!(r.fake.take_calls().is_empty());
}
#[test]
fn a_window_is_minimized_hidden_or_quit_from_the_list() {
    let r = rig();
    open(&r);
    r.key("ctrl+shift+m");
    assert_eq!(r.calls(1), ["minimize 1"]);
    r.until(|r| r.titles() == ["paint", "Inbox", "Boats", "Tides"]);
    let menu = |r: &Rig, i: usize| r.app.with(|c| {
        use ajar_app::screens::Screen;
        ajar_app::screens::switcher::Windows.actions(c, i).unwrap().items.iter().map(|m| m.title.to_string()).collect::<Vec<_>>()
    });
    assert_eq!(menu(&r, 0), ["Switch to Window", "Minimize Window", "Hide Application", "Quit Application"]);
    assert_eq!(menu(&r, 2), ["Switch to Window", "Hide Application", "Quit Application"]);
    r.send("palette.query", json!({ "text": "mail" }));
    r.key("ctrl+shift+q");
    assert_eq!(r.calls(1), ["quit mail Polite"]);
    // Its rows leave with it and not before.
    assert_eq!(r.titles(), ["Inbox"]);
    r.fake.desk.lock().unwrap().open.retain(|w| w.window != 4);
    r.until(|r| r.titles().is_empty());
    r.send("palette.query", json!({ "text": "" }));
    r.key("ctrl+alt+h");
    assert_eq!(r.calls(1), ["hide paint"]);
    assert_eq!(r.view()["visible"], false);
}
#[test]
fn a_window_that_closed_meanwhile_is_told_and_off_means_off() {
    let r = rig();
    open(&r);
    r.fake.desk.lock().unwrap().open.retain(|w| w.window != 1);
    r.key("Enter");
    r.until(|r| r.app.with(|c| c.dialog().is_some()));
    r.app.with(|c| {
        assert_eq!(&*c.dialog().unwrap().title, "Couldn’t Switch to “Boats”");
        c.choose(0);
        c.toggle_palette(Some(ajar_core::palette::PaletteMode::SwitchWindows));
        c.set_setting(Key::NavigationEnabled, false.into());
    });
    assert_eq!(r.view()["mode"], "launcher");
    r.send("palette.query", json!({ "text": "Switch Windows" }));
    assert!(!r.titles().contains(&"Switch Windows".into()));
    assert!(!r.fake.presses(NEXT));
}
