//! Extensions as data: the manifest, preferences, links, the store, the schedule and the screens.

use ajar_core::extensions::compat::{uses_mac, Fit};
use ajar_core::extensions::manifest::{interval, Values};
use ajar_core::extensions::refresh::Refresh;
use ajar_core::extensions::screen::{Keys, Screen, ScreenKind};
use ajar_core::extensions::source::{RaycastLink, Repository};
use ajar_core::extensions::store_page::{self, Listing};
use ajar_core::extensions::{id_of, CommandRef, Manifest, Mode, PreferenceKind};
use ajar_core::hotkeys::HotKeyAction;
use serde_json::json;

fn manifest() -> Manifest {
    let v = json!({
        "$schema": "https://www.raycast.com/schemas/extension.json",
        "name": "color-tools", "title": "Color Tools", "description": "Work with colors", "icon": "icon.png",
        "author": "jane_doe", "platforms": ["macOS", "Windows"],
        "preferences": [
            { "name": "token", "type": "password", "required": true, "title": "Token", "description": "Yours" },
            { "name": "folder", "type": "directory", "required": false, "title": "Folder", "default": { "macOS": "~/Pictures", "Windows": "C:\\Pictures" } },
            { "name": "loud", "type": "checkbox", "required": true, "label": "Be loud" },
            { "name": "odd", "type": "hologram" }
        ],
        "commands": [
            { "name": "search", "title": "Search Colors", "subtitle": "Tools", "mode": "view", "interval": "1m", "keywords": ["hue"],
              "arguments": [
                { "name": "q", "type": "text", "placeholder": "Color", "required": true },
                { "name": "space", "type": "dropdown", "placeholder": "Space", "data": [{ "title": "sRGB", "value": "s" }, { "value": "p3" }] },
                { "name": "secret", "type": "password" }, { "name": "fourth", "type": "text" }
              ],
              "preferences": [
                { "name": "format", "type": "dropdown", "required": true, "title": "Format", "data": [{ "title": "Hex", "value": "hex" }, { "title": "RGB", "value": "rgb" }] },
                { "name": "suffix", "type": "textfield", "required": false, "title": "Suffix" }
              ] },
            { "name": "sync", "title": "Sync", "mode": "no-view", "interval": "10s" },
            { "name": "menu", "title": "Menu", "mode": "menu-bar", "interval": "12h", "disabledByDefault": true },
            { "name": "../../evil", "title": "Out", "mode": "view" }
        ]
    });
    Manifest::parse(&v.to_string()).unwrap()
}

#[test]
fn a_manifest_says_what_there_is_to_run() {
    let m = manifest();
    assert_eq!((m.id.as_str(), m.title.as_str(), m.owner.as_str()), ("jane_doe.color-tools", "Color Tools", "jane_doe"));
    let names: Vec<_> = m.commands.iter().map(|c| (c.name.as_str(), c.mode, c.interval)).collect();
    // A view never runs by itself, nothing runs more than once a minute, and a name stays in its folder.
    assert_eq!(names, [("search", Mode::View, None), ("sync", Mode::NoView, Some(60)), ("menu", Mode::MenuBar, Some(43200))]);
    assert!(m.commands[2].disabled_by_default);
    let arguments: Vec<_> = m.commands[0].arguments.iter().map(|a| (a.placeholder.as_str(), a.is_required, a.is_password, a.options.len())).collect();
    assert_eq!(arguments, [("Color", true, false, 0), ("Space", false, false, 2), ("secret", false, true, 0)]);
    assert_eq!(m.commands[0].arguments[1].options[1], ("p3".to_string(), "p3".to_string()));
    assert!(Manifest::parse(r#"{"name":"left-pad","version":"1.0.0"}"#).is_none());
    assert!(Manifest::parse("nonsense").is_none());
}
#[test]
fn preferences_answer_with_what_was_set_or_a_default() {
    let (m, mut set) = (manifest(), Values::default());
    let search = m.command("search").unwrap();
    assert_eq!(m.preferences.iter().map(|p| p.kind).collect::<Vec<_>>(), [PreferenceKind::Password, PreferenceKind::Folder, PreferenceKind::Check]);
    let missing = |set: &Values| m.missing(search, set).iter().map(|p| p.title.clone()).collect::<Vec<_>>();
    assert_eq!(missing(&set), ["Token"]);
    let values = json!(m.values(search, &set));
    assert_eq!(values, json!({ "folder": "C:\\Pictures", "loud": false, "format": "hex", "suffix": "" }));
    set.set("", "token", Some(json!("abc")));
    set.set("", "loud", Some(json!(true)));
    set.set("search", "format", Some(json!("rgb")));
    let set = Values::from_json(&set.to_json());
    assert!(missing(&set).is_empty());
    assert_eq!(json!(m.values(search, &set)), json!({ "token": "abc", "folder": "C:\\Pictures", "loud": true, "format": "rgb", "suffix": "" }));
    // Another command has no preferences of its own.
    assert_eq!(m.values(m.command("sync").unwrap(), &set).len(), 3);
}
#[test]
fn intervals_are_read_as_raycast_writes_them() {
    let all = ["90s", "1m", "12h", "1d", "5s", "", "m", "0m", "1w", "-1m"].map(interval);
    assert_eq!(all, [Some(90), Some(60), Some(43200), Some(86400), Some(60), None, None, None, None, None]);
}
#[test]
fn a_command_is_known_by_its_extension_and_name() {
    let id = CommandRef::new(id_of("Jane Doe!", "Color.Tools"), "searchColors");
    assert_eq!(id.entry_id(), "extension-command:jane-doe.color-tools/searchColors");
    assert_eq!(CommandRef::from_entry_id(&id.entry_id()), Some(id.clone()));
    for bad in ["extension-command:a/b", "extension-command:a.b/", "extension-command:a.b/../c", "extension-command:../a.b/c", "a.b/c"] {
        assert_eq!(CommandRef::from_entry_id(bad), None, "{bad}");
    }
    let action = HotKeyAction::ExtensionCommand(id.clone());
    assert_eq!(action.key(), "hotkey.extensionCommand.jane-doe.color-tools/searchColors");
    assert_eq!(HotKeyAction::from_key(&action.key()), Some(action.clone()));
    assert_eq!(HotKeyAction::from_entry_id(&id.entry_id()), Some(action));
}

#[test]
fn raycast_links_run_install_and_sign_in() {
    let link = "raycast://extensions/jane/colors/search?arguments=%7B%22q%22%3A%22red%22%2C%22n%22%3A2%7D&fallbackText=blue&context=%7B%22a%22%3A%5B1%5D%7D&launchType=background";
    let Some(RaycastLink::Command { command, given }) = RaycastLink::parse(link) else { panic!() };
    assert_eq!(command, CommandRef::new("jane.colors", "search"));
    assert_eq!((given.arguments["q"].as_str(), given.arguments["n"].as_str()), ("red", "2"));
    assert_eq!((given.context, given.fallback_text.as_deref(), given.in_background), (Some(json!({ "a": [1] })), Some("blue"), true));
    let install = RaycastLink::Install { owner: "jane".into(), extension: "colors".into() };
    assert_eq!(RaycastLink::parse("raycast://extensions/jane/colors?source=webstore"), Some(install));
    let signed = RaycastLink::SignedIn { state: "s1".into(), code: Ok("a b".into()) };
    assert_eq!(RaycastLink::parse("raycast://oauth?package_name=Extension&code=a%20b&state=s1"), Some(signed.clone()));
    assert_eq!(RaycastLink::parse("com.raycast:/oauth?package_name=Extension&state=s1&code=a+b"), Some(signed));
    let refused = RaycastLink::SignedIn { state: "s1".into(), code: Err("No".into()) };
    assert_eq!(RaycastLink::parse("raycast://oauth?error=x&error_description=No&state=s1"), Some(refused));
    for other in ["raycast://confetti", "raycast://extensions/jane/../x", "raycast://extensions/jane/colors/search?context=%7Bbroken"] {
        assert_eq!(RaycastLink::parse(other), Some(RaycastLink::Other), "{other}");
    }
    assert_eq!(RaycastLink::parse("https://raycast.com"), None);
}
#[test]
fn a_folder_on_github_is_named_in_several_ways() {
    let r = |owner: &str, name: &str, branch: Option<&str>, folder: &str| {
        Some(Repository { owner: owner.into(), name: name.into(), branch: branch.map(Into::into), folder: folder.into() })
    };
    assert_eq!(Repository::parse(" jane/colors "), r("jane", "colors", None, ""));
    assert_eq!(Repository::parse("https://github.com/jane/colors.git"), r("jane", "colors", None, ""));
    assert_eq!(Repository::parse("https://github.com/raycast/extensions/tree/main/extensions/lucide/?tab=x#y"), r("raycast", "extensions", Some("main"), "extensions/lucide"));
    assert_eq!(Repository::parse("github.com/raycast/extensions/extensions/lucide"), r("raycast", "extensions", None, "extensions/lucide"));
    for bad in ["", "jane", "https://gitlab.com/a/b", "https://github.com/a/b/issues/1", "a/b/../../c", "https://github.com/a/b/tree/main/%2e%2e/x"] {
        assert_eq!(Repository::parse(bad), None, "{bad}");
    }
}
#[test]
fn the_store_answers_with_listings() {
    let one = json!({ "name": "colors", "title": "Colors", "description": "Pick", "author": { "name": "Jane Doe", "handle": "jane" },
        "owner": { "name": "Team", "handle": "team" }, "icons": { "light": "https://x.example/i.png", "dark": null }, "download_count": 1200,
        "commands": [{}, {}], "commit_sha": "abc", "download_url": "https://x.example/e.zip", "platforms": ["macOS"] });
    let body = json!({ "data": [one, { "name": "bad", "download_url": "http://x.example" }] }).to_string();
    let all = Listing::parse_all(body.as_bytes()).unwrap();
    assert_eq!(all.len(), 1);
    let l = &all[0];
    assert_eq!((l.id().as_str(), l.author.as_str(), l.downloads, l.commands, l.version.as_str(), l.fit), ("team.colors", "Jane Doe", 1200, 2, "abc", Fit::MacOnly));
    assert_eq!(Listing::parse_one(one.to_string().as_bytes()).as_ref(), Some(l));
    assert!(Listing::parse_all(b"<html>").is_none());
    assert!(store_page::search("a b&c").contains("/search?q=a%20b%26c&"));
}
#[test]
fn a_mac_is_told_by_the_manifest_first_and_then_by_the_code() {
    let mut m = manifest();
    let mac = || ["exec('osascript -e \"beep\"')".to_string()];
    assert_eq!(Fit::of(&m, mac()), Fit::Made);
    m.platforms = Some(vec!["macOS".into()]);
    assert_eq!(Fit::of(&m, []), Fit::MacOnly);
    m.platforms = None;
    assert_eq!((Fit::of(&m, mac()), Fit::of(&m, ["fetch('https://x')".into()])), (Fit::UsesMac, Fit::Untold));
    assert!(!uses_mac("open('https://example.com')"));
}

#[test]
fn a_refresh_waits_longer_after_every_failure() {
    let mut r = Refresh::default();
    assert!(!r.is_on());
    r.ran_by_hand();
    assert!(r.is_on());
    assert_eq!(r.due(60, 1000.0), 1000.0);
    r.finished(1000.0, None);
    assert_eq!(r.due(60, 1001.0), 1060.0);
    r.finished(1060.0, Some("No".into()));
    r.finished(1180.0, Some("No".into()));
    assert_eq!((r.due(60, 1181.0), r.error.as_deref()), (1180.0 + 240.0, Some("No")));
    r.failures = 90;
    assert_eq!((r.wait(60), r.wait(2 * 86400)), (86400.0, 2.0 * 86400.0));
    // The clock was set back.
    assert_eq!(r.due(60, 5.0), 5.0);
    r.finished(2000.0, None);
    assert_eq!((r.wait(60), r.error.clone()), (60.0, None));
    r.is_on = Some(false);
    r.ran_by_hand();
    assert!(!r.is_on());
}

fn list(items: serde_json::Value, more: serde_json::Value) -> serde_json::Value {
    let mut v = json!({ "screen": 1, "depth": 0, "kind": "list", "key": 2, "search": { "filters": true },
        "sections": [{ "title": "One", "items": [10, 11] }, { "title": "Two", "items": [12] }], "items": items });
    v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    v
}
fn titles(s: &Screen, q: &str) -> Vec<String> {
    s.shown(q).iter().map(|s| format!("{}: {}", s.title.clone().unwrap_or_default(), s.items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>().join(", "))).collect()
}
#[test]
fn a_screen_keeps_the_items_a_message_leaves_out() {
    let mut s = Screen::default();
    let items = json!([
        { "key": 10, "id": "a", "title": "Amber glass", "subtitle": "warm" },
        { "key": 11, "id": "b", "title": "Glass", "keywords": ["window"], "detail": { "markdown": "![](https://x.example/p.png)" } },
        { "key": 12, "id": "c", "title": "Looking glass", "icon": { "file": "C:\\a.png" } }
    ]);
    s.told(list(items, json!({})));
    assert_eq!(s.kind, ScreenKind::List);
    assert_eq!(titles(&s, ""), ["One: Amber glass, Glass", "Two: Looking glass"]);
    // The best match leads its section, and a keyword finds too.
    assert_eq!(titles(&s, "glass"), ["One: Glass, Amber glass", "Two: Looking glass"]);
    assert_eq!(titles(&s, "look"), ["Two: Looking glass"]);
    assert_eq!(titles(&s, "wind"), ["One: Glass"]);
    assert!(titles(&s, "zzz").is_empty());
    assert!(s.draws("C:\\a.png") && s.draws("https://x.example/p.png") && !s.draws("C:\\b.png"));
    s.told(list(json!([{ "key": 11, "id": "b", "title": "Mirror" }]), json!({ "sections": [{ "items": [11, 12] }] })));
    assert_eq!(titles(&s, ""), [": Mirror, Looking glass"]);
    // Nothing of an item that went stays, and another screen starts with nothing.
    s.told(list(json!([]), json!({})));
    assert_eq!(titles(&s, ""), ["One: Mirror", "Two: Looking glass"]);
    s.told(list(json!([]), json!({ "screen": 5 })));
    assert!(s.is_empty());
}
#[test]
fn the_best_section_comes_first_unless_the_order_is_kept() {
    let items = json!([{ "key": 10, "title": "Big apple" }, { "key": 11, "title": "x" }, { "key": 12, "title": "Apple" }]);
    let mut s = Screen::default();
    s.told(list(items.clone(), json!({})));
    assert_eq!(titles(&s, "apple"), ["Two: Apple", "One: Big apple"]);
    s.told(list(items.clone(), json!({ "search": { "filters": true, "keepsOrder": true } })));
    assert_eq!(titles(&s, "apple"), ["One: Big apple", "Two: Apple"]);
    // The extension searches by itself.
    s.told(list(items, json!({ "search": { "filters": false } })));
    assert_eq!(titles(&s, "apple").len(), 2);
    assert_eq!(titles(&s, "zzz").len(), 2);
}
#[test]
fn actions_are_found_by_their_keys() {
    let mut s = Screen::default();
    let copy = json!({ "key": 21, "title": "Copy", "shortcut": { "modifiers": ["ctrl", "shift"], "key": "." } });
    let more = json!({ "key": 22, "title": "More", "opens": true, "submenu": [{ "items": [{ "key": 23, "title": "Delete", "destructive": true, "shortcut": { "modifiers": ["ctrl"], "key": "backspace" } }] }] });
    s.told(json!({ "screen": 1, "kind": "detail", "actions": { "title": "Color", "sections": [{ "title": "Main", "items": [copy, more] }] } }));
    let panel = s.actions.clone().unwrap();
    assert_eq!(panel.actions().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Copy", "More"]);
    assert_eq!(panel.with_keys(&Keys::pressed(true, false, true, ">")).unwrap().key, 21);
    let deleting = panel.with_keys(&Keys::pressed(true, false, false, "Backspace")).unwrap();
    assert!(deleting.is_destructive);
    assert_eq!(deleting.keys.as_ref().unwrap().caps(), ["Ctrl", "Backspace"]);
    assert!(panel.with_keys(&Keys::pressed(false, false, false, "a")).is_none());
}
#[test]
fn a_grid_cell_looks_as_its_section_says_or_else_the_grid() {
    let mut s = Screen::default();
    s.told(json!({ "screen": 1, "kind": "grid", "shape": { "columns": 5, "fit": "fill" }, "sections": [{ "items": [1], "columns": 3 }, { "items": [1] }], "items": [{ "key": 1, "title": "x" }] }));
    let shapes: Vec<_> = s.shown("").iter().map(|s| s.shape.clone()).collect();
    assert_eq!(shapes, [json!({ "columns": 3, "fit": "fill" }), json!({ "columns": 5, "fit": "fill" })]);
}
