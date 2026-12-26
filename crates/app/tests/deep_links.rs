//! Links from outside and from the user's own quicklinks, on the made-up computer.

mod common;
use ajar_app::App;
use ajar_core::custom_commands::{Argument, CustomCommand};
use ajar_core::deeplink::Input;
use ajar_core::palette::PaletteMode;
use ajar_core::quicklinks::Quicklink;
use ajar_core::settings::Key;
use ajar_platform::FrontApp;
use common::Rig;
use serde_json::{json, Value};
use std::time::Duration;

fn rig() -> Rig {
    let r = Rig::new();
    *r.fake.front.lock().unwrap() = Some(FrontApp { identity: "notepad".into(), name: "Notepad".into(), ..Default::default() });
    r.app.with(|c| {
        for key in [
            Key::FileSearchEnabled,
            Key::QuicklinksEnabled,
            Key::CustomCommandsEnabled,
            Key::SnippetsEnabled,
            Key::NotesEnabled,
            Key::WindowManagementEnabled,
        ] {
            c.set_setting(key, true.into());
        }
        c.set_setting(Key::CompactMode, false.into());
    });
    r.app.start(true);
    std::thread::sleep(Duration::from_millis(50));
    r.app.with(|c| c.dismiss_dialog());
    r.events();
    r.fake.take_calls();
    r
}
fn open(r: &Rig, link: &str) {
    App::open_link(&r.app, link);
}
/// The question on the screen: its title and what it says.
fn question(r: &Rig) -> Option<(String, String)> {
    r.app.with(|c| c.dialog().map(|d| (d.title.clone(), d.message.clone().unwrap_or_default())))
}
fn answer(r: &Rig, i: usize) {
    r.app.with(|c| c.choose(i));
}
fn told(r: &Rig, text: &str) {
    r.until(|r| r.events().iter().any(|e| e.contains(text)));
}
fn mode(r: &Rig) -> (bool, PaletteMode, String) {
    r.app.with(|c| (c.palette.is_visible(), c.palette.mode(), c.palette.query().to_owned()))
}
const ALWAYS: usize = 0;
const ONCE: usize = 1;
const CANCEL: usize = 2;

#[test]
fn a_screen_opens_unasked_and_toggles_as_its_shortcut_would() {
    let r = rig();
    open(&r, "ajar://");
    assert_eq!(mode(&r), (true, PaletteMode::Launcher, "".into()));
    open(&r, "ajar://command/clipboard-history");
    assert_eq!(mode(&r).1, PaletteMode::Clipboard);
    open(&r, "ajar://command/clipboard-history");
    assert!(!mode(&r).0 && question(&r).is_none());
}
#[test]
fn input_asks_and_cancel_is_the_default() {
    let r = rig();
    let link = "ajar://search?fallbackText=2%2B2";
    open(&r, link);
    let (title, message) = question(&r).unwrap();
    assert_eq!(title, "Run “App Launcher” from a link?");
    assert_eq!(message, "An app or web page asked Ajar to run this with “2+2”. Allow only links you trust.");
    r.app.with(|c| assert_eq!(c.dialog().unwrap().default_index, CANCEL));
    answer(&r, CANCEL);
    assert!(!mode(&r).0);
    open(&r, link);
    answer(&r, ONCE);
    assert_eq!(mode(&r), (true, PaletteMode::Launcher, "2+2".into()));
    // Once is once, and always covers this very text alone.
    open(&r, link);
    answer(&r, ALWAYS);
    open(&r, link);
    assert!(question(&r).is_none());
    open(&r, "ajar://search?fallbackText=3");
    assert!(question(&r).is_some());
}
#[test]
fn a_seeded_screen_never_toggles_shut() {
    let r = rig();
    for _ in 0..2 {
        open(&r, "ajar://command/search-emoji?fallbackText=boat");
        answer(&r, ONCE);
        assert_eq!(mode(&r), (true, PaletteMode::Emoji, "boat".into()));
    }
}
#[test]
fn what_is_unknown_or_switched_off_says_so_before_any_question() {
    let r = rig();
    for link in [
        "ajar://command/nope",
        "ajar://settings/nope",
        "ajar://quicklink/11111111-2222-3333-4444-555555555555",
        "ajar://system-action/set-volume?fallbackText=140",
        "ajar://command/search-files?arguments=nope",
    ] {
        open(&r, link);
        assert!(question(&r).is_none());
        told(&r, "Ajar can’t open this link");
    }
    r.app.with(|c| c.set_setting(Key::NotesEnabled, false.into()));
    open(&r, "ajar://note/Plans.md");
    told(&r, "“Show Notes” is turned off");
    r.app.with(|c| c.set_setting(Key::WindowManagementEnabled, false.into()));
    open(&r, "ajar://window-size?arguments=%7B%22width%22%3A800%2C%22height%22%3A600%7D");
    told(&r, "“Custom Size” is turned off");
    assert!(question(&r).is_none());
}
#[test]
fn one_question_at_a_time_and_a_feature_switched_off_meanwhile_wins() {
    let r = rig();
    open(&r, "ajar://system-action/set-volume?fallbackText=40");
    open(&r, "ajar://window-command/left-half");
    assert_eq!(question(&r).unwrap().0, "Run “Set Volume…” from a link?");
    r.fake.take_calls();
    answer(&r, ONCE);
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("0.4")));
    assert!(question(&r).is_none(), "the second was dropped");

    let command = CustomCommand::new("Greet", "echo hi");
    let id = r.app.with(|c| c.add_custom_command(&command).unwrap().id);
    open(&r, &format!("ajar://custom-command/{id}"));
    r.app.with(|c| c.set_setting(Key::CustomCommandsEnabled, false.into()));
    r.fake.take_calls();
    answer(&r, ONCE);
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(r.fake.take_calls(), Vec::<String>::new());
}
#[test]
fn a_link_that_starts_us_waits() {
    let r = Rig::new();
    open(&r, "ajar://command/clipboard-history");
    assert!(!mode(&r).0);
    r.app.start(true);
    assert_eq!(mode(&r).1, PaletteMode::Clipboard);
}
#[test]
fn a_quicklink_of_ours_runs_unasked_but_never_reaches_another() {
    let r = rig();
    let site = Quicklink::new("Site", "https://example.com/");
    let hop = Quicklink::new("Hop", &format!("ajar://quicklink/{}", site.id));
    let find = Quicklink::new("Find", "ajar://command/search-files?fallbackText={argument}");
    r.app.with(|c| [&site, &hop, &find].map(|q| c.quicklink_store().add(q).unwrap()));
    let name =
        r.app.with(|c| ajar_core::snippets::template::declared_arguments(&c.quicklink(find.id).unwrap().link)[0].name.clone());
    r.app.with(|c| c.open_quicklink(find.id, false, [(name.clone(), "boat".to_owned())].into()));
    r.until(|r| mode(r) == (true, PaletteMode::FileSearch, "boat".into()));
    assert!(question(&r).is_none());
    r.app.with(|c| c.open_quicklink(hop.id, false, Default::default()));
    told(&r, "A quicklink can’t open another quicklink");
    // From outside it may, once someone agrees.
    r.fake.take_calls();
    open(&r, &format!("ajar://quicklink/{}", site.id));
    answer(&r, ONCE);
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("example.com")));
}
#[test]
fn values_reach_a_command_and_what_is_missing_is_asked_for() {
    let r = rig();
    let mut command = CustomCommand::new("Commit", "echo $1 $2");
    command.arguments = vec![Argument::new("Branch", false), Argument::new("Message", false)];
    let id = r.app.with(|c| c.add_custom_command(&command).unwrap().id);
    let link = |i: &Input| format!("ajar://custom-command/{id}?{}", i.query());
    open(&r, &link(&Input::named([("Message", "fix")])));
    answer(&r, ONCE);
    assert_eq!(mode(&r).2, "Commit");
    r.app.with(|c| assert_eq!(c.typed_arguments(&command_entry(id))["$2"], "fix"));
    // The row's own link carries what is typed, in order.
    let row = r.app.with(|c| c.index.entries().iter().find(|e| e.name == "Commit").cloned().unwrap());
    let copied = r.app.with(|c| c.deep_link(&row).unwrap());
    assert_eq!(copied, link(&Input::positional(["", "fix"])));
    r.fake.take_calls();
    open(&r, &link(&Input::positional(["main", "fix"])));
    answer(&r, ONCE);
    r.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.contains("main") && c.contains("fix")));
}
fn command_entry(id: uuid::Uuid) -> String {
    format!("custom-command:{id}")
}
#[test]
fn create_links_fill_an_editor_or_offer_a_batch() {
    let r = rig();
    let context = |v: Value| {
        Input::from_query(&format!("context={}", v.to_string().replace('%', "%25").replace('&', "%26"))).unwrap().query()
    };
    open(
        &r,
        &format!("ajar://command/create-snippet?{}", context(json!({ "name": "Bye", "text": "See you", "keyword": ";bye" }))),
    );
    answer(&r, ONCE);
    assert_eq!(mode(&r).1, PaletteMode::SnippetEditor);
    r.app.with(|c| c.hide_palette(false));
    open(
        &r,
        &format!(
            "ajar://command/create-quicklink?{}",
            context(
                json!([{ "name": "A", "link": "https://a.example/" }, { "name": "B", "link": "https://b.example/", "openWith": "gone" }])
            )
        ),
    );
    answer(&r, ONCE);
    r.until(|r| question(r).is_some_and(|q| q.0 == "Add 2 quicklinks from a link?"));
    assert_eq!(question(&r).unwrap().1, "A — https://a.example/\nB — https://b.example/");
    answer(&r, 0);
    told(&r, "Imported 2 quicklinks.");
    r.app.with(|c| assert!(c.quicklink_rows().iter().all(|q| q.open_with.is_none())));
}
#[test]
fn a_note_opens_by_its_name() {
    let r = rig();
    let folder = r.app.with(|c| c.notes_folder());
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Plans.md"), "Tide table").unwrap();
    open(&r, "ajar://note/Plans.md");
    told(&r, "Tide table");
    assert!(question(&r).is_none());
}
#[test]
fn rows_and_settings_copy_their_links() {
    let r = rig();
    r.app.toggle_palette();
    r.send("palette.query", json!({ "text": "clipboard history" }));
    r.fake.take_calls();
    r.key("ctrl+shift+c");
    told(&r, "Deeplink copied");
    assert!(r.fake.take_calls().iter().any(|c| c.contains("ajar://command/clipboard-history")));
    assert!(!mode(&r).0);
    r.app.handle("settings", "settings.ready", json!({})).unwrap();
    r.app.handle("settings", "settings.copyLink", json!({ "action": "hotkey.command:search-emoji" })).unwrap();
    told(&r, "Deeplink copied");
    assert!(r.fake.take_calls().iter().any(|c| c.contains("ajar://command/search-emoji")));
}
#[test]
fn settings_name_what_was_allowed() {
    let r = rig();
    open(&r, "ajar://window-command/left-half");
    answer(&r, ALWAYS);
    open(&r, "ajar://search?fallbackText=2%2B2");
    answer(&r, ALWAYS);
    r.app.handle("settings", "settings.ready", json!({})).unwrap();
    r.events();
    r.app.handle("settings", "settings.select", json!({ "tab": "general" })).unwrap();
    r.app.handle("settings", "settings.ready", json!({})).unwrap();
    told(&r, "App Launcher · 2+2");
    r.app.with(|c| assert_eq!(c.defaults.list(Key::AllowedDeepLinks), ["window-command:left-half", "search?fallbackText=2%2B2"]));
}
