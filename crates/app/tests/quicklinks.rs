//! Quicklinks from the launcher, their own screen and their shortcuts, on the made-up computer.
mod common;
use ajar_core::launcher::{Aliases, CommandId, Favorites};
use ajar_core::palette::PaletteMode;
use ajar_core::quicklinks::Quicklink;
use ajar_core::settings::Key;
use ajar_core::snippets::template::Values;
use ajar_platform::FrontApp;
use common::Rig;
use serde_json::{json, Value};
use uuid::Uuid;

const SELECTION: &str = "https://example.com/?q={selection}";
const SITE: &str = r#"https://example.com/?q={selection}&site={argument name="Site"}"#;
const QUERY: &str = r#"https://example.com/?q={argument name="Query"}"#;
const EDGE: &str = "microsoft edge";

struct Scenario {
    r: Rig,
    id: Uuid,
}
impl std::ops::Deref for Scenario {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.r
    }
}
/// The feature on, one plain quicklink, and Wikipedia with `template`, saved for Edge.
fn scenario(template: &str) -> Scenario {
    let r = Rig::new();
    let mut wiki = Quicklink::new("Wikipedia", template);
    wiki.open_with = Some(EDGE.into());
    let id = wiki.id;
    *r.fake.front.lock().unwrap() = Some(FrontApp { identity: "notepad".into(), name: "Notepad".into(), ..Default::default() });
    *r.fake.selection.lock().unwrap() = (String::new(), true);
    r.app.with(|c| {
        c.set_setting(Key::CompactMode, false.into());
        c.set_setting(Key::QuicklinksEnabled, true.into());
        c.quicklink_store().add(&Quicklink::new("A different quicklink", "https://example.com/")).unwrap();
        c.quicklink_store().add(&wiki).unwrap();
        c.set_setting(Key::QuicklinksShowInLauncher, false.into());
        c.set_setting(Key::QuicklinksShowInLauncher, true.into());
    });
    r.events();
    r.fake.take_calls();
    Scenario { r, id }
}
impl Scenario {
    fn select(&self, text: &str) {
        *self.fake.selection.lock().unwrap() = (text.into(), false);
    }
    fn select_for_copy(&self, text: &str) {
        *self.fake.selection.lock().unwrap() = (text.into(), true);
    }
    fn open(&self, values: &[(&str, &str)]) {
        let values: Values = values.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        self.app.with(|c| c.open_quicklink(self.id, false, values));
    }
    fn press_hotkey(&self) {
        self.app.with(|c| c.open_quicklink_from_hotkey(self.id));
    }
    fn set(&self, key: Key, on: bool) {
        self.app.with(|c| c.set_setting(key, on.into()));
    }
    /// Every call up to the first that opens something.
    fn opened(&self) -> Vec<String> {
        self.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.starts_with("open ")));
        self.fake.take_calls()
    }
    fn quiet(&self) {
        std::thread::sleep(std::time::Duration::from_millis(120));
        let calls = self.fake.take_calls();
        assert!(calls.iter().all(|c| !c.starts_with("open ")), "{calls:?}");
    }
    fn told(&self, words: &str) {
        self.until(|r| r.shell.0.lock().unwrap().iter().any(|e| e.starts_with("hud ") && e.contains(words)));
    }
    fn dialog(&self) -> Value {
        let find = |r: &Rig| r.shell.0.lock().unwrap().iter().rev().find_map(|e| e.strip_prefix("dialog ").map(str::to_owned));
        self.until(|r| find(r).is_some_and(|d| d != "null"));
        serde_json::from_str(&find(self).unwrap()).unwrap()
    }
    fn answer(&self, button: usize) {
        let id = self.dialog()["id"].clone();
        self.app.handle("dialog", "dialog.choose", json!({ "id": id, "i": button })).unwrap();
    }
    fn mode(&self) -> Option<PaletteMode> {
        self.app.with(|c| c.palette.is_visible().then(|| c.palette.mode()))
    }
    fn asks_in(&self, mode: PaletteMode) {
        self.until(|_| self.mode() == Some(mode));
    }
    fn focus(&self) -> Value {
        self.view()["strip"]["focus"].clone()
    }
    fn saved(&self) -> Option<Quicklink> {
        self.app.with(|c| c.quicklink(self.id).cloned())
    }
    fn browse(&self) {
        self.app.with(|c| c.run_command(CommandId::SearchQuicklinks));
    }
    fn form(&self, field: &str, value: impl Into<Value>) {
        self.send("palette.form", json!({ "field": field, "value": value.into() }));
    }
    fn argument(&self, field: &str, value: &str) {
        self.send("palette.argument", json!({ "field": field, "value": value }));
    }
}

// ---- Opening

#[test]
fn a_missing_selection_tries_one_copy_and_says_it_failed() {
    for token in ["selection", "selectedText"] {
        let s = scenario(&format!("https://de.wikipedia.org/w/index.php?search={{{token}}}"));
        s.press_hotkey();
        s.told("Couldn’t get the selected text");
        assert_eq!(s.fake.take_calls(), ["copy the selection"]);
        assert_eq!(s.mode(), None);
    }
}
#[test]
fn a_readable_selection_opens_in_the_saved_browser_and_asks_for_nothing() {
    let s = scenario(SELECTION);
    s.select("selected text");
    s.open(&[]);
    assert_eq!(s.opened(), ["open https://example.com/?q=selected%20text with microsoft edge"]);
    assert_eq!(s.mode(), None);
    s.browse();
    s.key("down");
    assert_eq!(s.view()["strip"], Value::Null);
}
#[test]
fn the_palette_goes_before_the_selection_is_copied() {
    let s = scenario(SELECTION);
    s.select_for_copy("Swift & macOS");
    s.app.toggle_palette();
    s.open(&[]);
    assert_eq!(s.opened(), ["copy the selection", "open https://example.com/?q=Swift%20%26%20macOS with microsoft edge"]);
    assert!(s.events().contains(&"hide false".into()));
}
#[test]
fn required_arguments_are_asked_for_before_the_selection() {
    let s = scenario(SITE);
    s.open(&[]);
    s.asks_in(PaletteMode::Quicklinks);
    assert_eq!((s.selected().as_str(), s.focus()), ("Wikipedia", json!("Site")));
    assert!(s.fake.take_calls().is_empty());
    s.open(&[("Site", "swift.org")]);
    s.told("Couldn’t get the selected text");
    s.quiet();
    s.select("Swift");
    s.open(&[("Site", "swift.org")]);
    assert_eq!(s.opened(), ["open https://example.com/?q=Swift&site=swift.org with microsoft edge"]);
}
#[test]
fn passing_by_the_saved_browser_survives_the_question() {
    let s = scenario(SITE);
    s.select("Swift");
    s.app.with(|c| c.open_quicklink(s.id, true, Values::new()));
    s.asks_in(PaletteMode::Quicklinks);
    s.open(&[("Site", "swift.org")]);
    assert_eq!(s.opened(), ["open https://example.com/?q=Swift&site=swift.org"]);
    // Only that once.
    s.open(&[("Site", "swift.org")]);
    assert_eq!(s.opened(), ["open https://example.com/?q=Swift&site=swift.org with microsoft edge"]);
}
#[test]
fn only_a_shortcut_passes_the_selected_text_and_only_when_allowed() {
    let s = scenario(QUERY);
    s.select("  Swift & macOS\n");
    s.press_hotkey();
    s.asks_in(PaletteMode::Quicklinks);
    s.set(Key::QuicklinkPassesSelectedText, true);
    s.open(&[]);
    s.quiet();
    s.app.with(|c| c.hide_palette(false));
    s.press_hotkey();
    assert_eq!(s.opened(), ["open https://example.com/?q=Swift%20%26%20macOS with microsoft edge"]);
    s.select(" \n");
    s.press_hotkey();
    s.asks_in(PaletteMode::Quicklinks);
    s.quiet();
}
#[test]
fn a_shortcut_fills_only_the_first_argument() {
    let s = scenario(r#"https://example.com/?a={argument name="A"}&b={argument name="B"}"#);
    s.set(Key::QuicklinkPassesSelectedText, true);
    s.select("Swift");
    s.press_hotkey();
    s.asks_in(PaletteMode::Quicklinks);
    let fields = s.view()["strip"]["fields"].clone();
    assert_eq!((&fields[0]["value"], &fields[1]["value"]), (&json!("Swift"), &json!("")));
    assert_eq!(s.focus(), "B");
}
#[test]
fn a_shortcut_leaves_a_choice_alone() {
    let s = scenario(r#"https://example.com/?e={argument name="Engine" options="web, news"}&q={argument}"#);
    s.set(Key::QuicklinkPassesSelectedText, true);
    s.select("Swift");
    s.press_hotkey();
    s.asks_in(PaletteMode::Quicklinks);
    assert!(s.app.with(|c| c.palette.arguments.is_empty()));
}
#[test]
fn a_shortcut_copies_at_most_once() {
    let s = scenario(QUERY);
    s.set(Key::QuicklinkPassesSelectedText, true);
    s.select_for_copy("Swift");
    s.press_hotkey();
    assert_eq!(s.opened(), ["copy the selection", "open https://example.com/?q=Swift with microsoft edge"]);

    let s = scenario(r#"https://example.com/?q={argument name="Query" default="swift"}&t={selection}"#);
    s.set(Key::QuicklinkPassesSelectedText, true);
    s.press_hotkey();
    s.told("Couldn’t get the selected text");
    assert_eq!(s.fake.take_calls(), ["copy the selection"]);
}
#[test]
fn a_shortcut_closes_the_palette_only_on_its_own_row() {
    let s = scenario("https://example.com/?q={argument}");
    s.press_hotkey();
    s.asks_in(PaletteMode::Quicklinks);
    s.press_hotkey();
    assert_eq!(s.mode(), None);
    s.press_hotkey();
    s.asks_in(PaletteMode::Quicklinks);
    s.app.with(|c| c.palette.selection = 0);
    assert_eq!(s.selected(), "A different quicklink");
    s.press_hotkey();
    s.until(|_| s.selected() == "Wikipedia");
    assert_eq!(s.mode(), Some(PaletteMode::Quicklinks));
    s.send("palette.query", json!({ "text": "wiki" }));
    s.press_hotkey();
    assert_eq!(s.mode(), None);
}
#[test]
fn a_plain_link_opens_only_while_the_feature_is_on() {
    let s = scenario("https://example.com/");
    s.set(Key::QuicklinksEnabled, false);
    s.open(&[]);
    s.quiet();
    assert_eq!(s.mode(), None);
    s.set(Key::QuicklinksEnabled, true);
    s.set(Key::QuicklinkOpensNewWindow, true);
    s.open(&[]);
    assert_eq!(s.opened(), ["open https://example.com/ with microsoft edge in a new window"]);
}
#[test]
fn what_cannot_open_is_explained() {
    let s = scenario("{argument}");
    s.open(&[("Argument", "not a link")]);
    let d = s.dialog();
    assert_eq!(d["title"], "Couldn’t Open Wikipedia");
    assert_eq!(d["message"], "“not%20a%20link” isn't a URL, file path, or deeplink.");

    let s = scenario("C:\\Gone\\notes.txt");
    s.open(&[]);
    assert_eq!(s.dialog()["message"], "Nothing exists at C:\\Gone\\notes.txt any more.");

    let s = scenario("https://example.com/");
    s.fake.apps.lock().unwrap().retain(|a| a.identity.as_deref() != Some(EDGE));
    s.open(&[]);
    let d = s.dialog();
    assert_eq!(d["message"], "Microsoft Edge isn’t installed any more.");
    assert_eq!(d["actions"][0]["title"], "Open with Default");
    s.answer(0);
    assert_eq!(s.opened(), ["open https://example.com/"]);
}

// ---- The strip in the header

#[test]
fn the_launcher_asks_for_arguments_right_after_the_typed_text() {
    let s = scenario(QUERY);
    s.app.toggle_palette();
    s.send("palette.query", json!({ "text": "wikip" }));
    let strip = s.view()["strip"].clone();
    assert_eq!((&strip["afterQuery"], &strip["focus"]), (&json!(true), &Value::Null));
    assert_eq!(strip["fields"][0]["title"], "Query");
    // Enter moves into the field that still has to be filled.
    s.key("Enter");
    assert_eq!(s.focus(), "Query");
    s.quiet();
    s.argument("Query", "rust lang");
    s.key("Enter");
    assert_eq!(s.opened(), ["open https://example.com/?q=rust%20lang with microsoft edge"]);
}
#[test]
fn tab_walks_the_fields_and_back_to_the_search_field() {
    let s = scenario(r#"https://example.com/?a={argument name="A"}&b={argument name="B" options="x, y"}"#);
    s.browse();
    s.key("ArrowDown");
    let mut walked = vec![];
    for key in ["Tab", "Tab", "Tab", "shift+Tab", "shift+Tab", "shift+Tab"] {
        s.key(key);
        walked.push(s.focus().as_str().unwrap_or("search").to_owned());
    }
    assert_eq!(walked, ["A", "B", "search", "B", "A", "search"]);
    assert_eq!(s.mode(), Some(PaletteMode::Quicklinks));
    // Escape goes back to the search field first, and an arrow leaves the row with its fields.
    s.key("Tab");
    s.key("Escape");
    assert_eq!((s.focus(), s.mode()), (Value::Null, Some(PaletteMode::Quicklinks)));
    s.key("Tab");
    s.key("ArrowUp");
    assert_eq!((s.selected().as_str(), s.view()["strip"].clone()), ("A different quicklink", Value::Null));
}
#[test]
fn a_choice_is_made_in_a_menu() {
    let s = scenario(r#"https://example.com/?e={argument name="Engine" options="web, news"}"#);
    s.browse();
    s.key("ArrowDown");
    s.key("Tab");
    s.key(" ");
    let menu = s.view()["menu"].clone();
    assert_eq!((&menu["anchor"], &menu["header"]), (&json!("argument"), &json!("Engine")));
    s.key("ArrowDown");
    s.key("Enter");
    assert_eq!(s.view()["strip"]["fields"][0]["value"], "news");
    assert_eq!((s.focus(), s.view()["menu"].clone()), (json!("Engine"), Value::Null));
    // Chosen, so Enter now opens it.
    s.key("Enter");
    assert_eq!(s.opened(), ["open https://example.com/?e=news with microsoft edge"]);
}

// ---- The launcher

#[test]
fn quicklinks_stand_in_the_launcher_until_hidden_from_it() {
    let s = scenario("https://example.com/wiki");
    s.app.toggle_palette();
    s.send("palette.query", json!({ "text": "wikip" }));
    assert_eq!(s.selected(), "Wikipedia");
    s.key("ctrl+alt+shift+c");
    s.told("Link copied");
    assert_eq!(s.fake.clipboard_now(), "https://example.com/wiki");
    s.app.toggle_palette();
    s.send("palette.query", json!({ "text": "wikip" }));
    s.key("ctrl+e");
    assert_eq!(s.mode(), Some(PaletteMode::QuicklinkEditor));
    s.key("Escape");
    s.send("palette.query", json!({ "text": "wikip" }));
    s.key("ctrl+shift+h");
    assert!(!s.saved().unwrap().in_root_search);
    assert!(!s.titles().contains(&"Wikipedia".into()));
}
#[test]
fn a_typed_address_leads_and_opens_in_the_browser() {
    let s = scenario(QUERY);
    s.app.toggle_palette();
    s.send("palette.query", json!({ "text": "example.com/docs" }));
    assert_eq!(s.titles()[0], "Open in Browser");
    s.key("Enter");
    assert_eq!(s.opened(), ["open https://example.com/docs"]);
}
#[test]
fn a_query_can_go_into_a_quicklink() {
    let s = scenario(QUERY);
    s.app.toggle_palette();
    s.send("palette.query", json!({ "text": "zebra crossing" }));
    let i = s.titles().iter().position(|t| t == "Wikipedia").expect("no fallback");
    s.send("palette.activate", json!({ "i": i, "twice": false }));
    assert_eq!(s.opened(), ["open https://example.com/?q=zebra%20crossing with microsoft edge"]);
}

// ---- The browser

#[test]
fn the_browser_pins_duplicates_copies_and_reveals() {
    let s = scenario("C:\\Work");
    s.browse();
    s.send("palette.query", json!({ "text": "wiki" }));
    s.key("ctrl+.");
    assert!(s.saved().unwrap().is_pinned());
    s.key("ctrl+d");
    assert_eq!(s.app.with(|c| c.quicklink_store().all().len()), 3);
    s.key("ctrl+f");
    s.until(|r| r.fake.calls.lock().unwrap().contains(&"reveal C:\\Work".into()));
    assert_eq!(s.mode(), None);
    for link in ["https://example.com/", "~/Notes/{date}.md"] {
        let s = scenario(link);
        s.browse();
        s.key("ArrowDown");
        s.key("ctrl+f");
        assert_eq!(s.mode(), Some(PaletteMode::Quicklinks));
        s.quiet();
    }
}
#[test]
fn copying_writes_the_template_and_says_how_it_went() {
    let template = "https://example.com/?q={argument}&selection={selection}";
    for fails in [false, true] {
        let s = scenario(template);
        *s.fake.copy_fails.lock().unwrap() = fails;
        s.app.toggle_palette();
        s.app.with(|c| c.copy_quicklink(s.id));
        s.told(if fails { "Couldn’t copy link" } else { "Link copied" });
        assert_eq!(s.fake.clipboard_now(), if fails { "" } else { template });
        assert_eq!(s.mode(), None);
    }
}
#[test]
fn deleting_asks_and_takes_everything_kept_about_it() {
    let s = scenario("https://example.com/");
    let entry = s.saved().unwrap().entry_id();
    s.app.with(|c| {
        Favorites::toggle(&mut c.defaults, &entry);
        Aliases::set(&mut c.defaults, &entry, "w");
        c.set_setting(Key::QuicklinkConfirmsBeforeDelete, false.into());
        c.delete_quicklink(s.id, true);
    });
    assert_eq!(s.dialog()["title"], "Delete “Wikipedia”?");
    s.answer(1);
    assert!(s.saved().is_some());
    s.app.with(|c| c.delete_quicklink(s.id, false));
    assert!(s.saved().is_none());
    s.app.with(|c| {
        assert!(!Favorites::contains(&c.defaults, &entry));
        assert_eq!(Aliases::get(&c.defaults, &entry), None);
    });
}

// ---- The editor

#[test]
fn saving_keeps_the_current_switch_and_returns_where_it_came_from() {
    for from_palette in [false, true] {
        let s = scenario(SELECTION);
        if from_palette {
            s.app.toggle_palette();
            s.send("palette.query", json!({ "text": "wiki" }));
        }
        s.app.with(|c| c.edit_quicklink(c.quicklink(s.id).cloned()));
        assert_eq!(s.mode(), Some(PaletteMode::QuicklinkEditor));
        s.form("name", "Updated name");
        s.app.with(|c| c.enable_quicklink(s.id, false));
        s.key("ctrl+Enter");
        s.told("Quicklink saved");
        let saved = s.saved().unwrap();
        assert_eq!((saved.name.as_str(), saved.is_enabled), ("Updated name", false));
        assert_eq!(s.mode(), from_palette.then_some(PaletteMode::Launcher));
        assert_eq!(s.app.with(|c| c.palette.query().to_owned()), if from_palette { "wiki" } else { "" });
    }
}
#[test]
fn the_feature_off_opens_no_editor() {
    let s = scenario(SELECTION);
    s.set(Key::QuicklinksEnabled, false);
    s.app.with(|c| c.edit_quicklink(None));
    assert_eq!(s.mode(), None);
    s.set(Key::QuicklinksEnabled, true);
    s.app.with(|c| c.edit_quicklink(None));
    s.form("name", "New link");
    s.form("link", "https://example.com/new");
    s.set(Key::QuicklinksEnabled, false);
    s.app.with(|c| c.save_quicklink());
    s.set(Key::QuicklinksEnabled, true);
    assert_eq!(s.app.with(|c| c.quicklink_store().all().len()), 2);
}
#[test]
fn a_quicklink_deleted_meanwhile_keeps_its_draft() {
    let s = scenario(SELECTION);
    s.app.with(|c| c.edit_quicklink(None));
    s.form("name", "New link");
    s.form("link", "https://example.com/new");
    s.key("ctrl+Enter");
    s.told("Quicklink created");
    s.app.with(|c| c.edit_quicklink(c.quicklink(s.id).cloned()));
    s.app.with(|c| c.quicklink_store().remove(s.id)).unwrap();
    s.key("ctrl+Enter");
    let body = s.shell.2.lock().unwrap().clone();
    assert_eq!(body["data"]["error"], "This quicklink was deleted. Copy your changes before closing.");
    assert_eq!(s.mode(), Some(PaletteMode::QuicklinkEditor));
}
#[test]
fn the_editor_says_where_the_link_leads() {
    let s = scenario(SELECTION);
    s.app.with(|c| c.edit_quicklink(None));
    let preview = |link: &str| {
        s.form("link", link);
        s.shell.2.lock().unwrap()["data"]["columns"][0][0]["preview"].clone()
    };
    assert_eq!(preview("example.com")["text"], "https://example.com");
    assert_eq!(preview("example.com/{argument}")["text"], "Resolved when you open it — placeholders are filled in first.");
    assert_eq!(preview("t")["warns"], true);
    assert_eq!(preview(""), Value::Null);
}

// ---- Files

#[test]
fn exporting_and_importing_go_through_a_file() {
    let s = scenario(QUERY);
    let file = s._dir.path().join("out.json");
    *s.fake.chosen.lock().unwrap() = Some(file.to_str().unwrap().into());
    s.app.with(|c| c.run_command(CommandId::ExportQuicklinks));
    s.told("Exported 2 Quicklinks");
    let asked = s.fake.take_calls().into_iter().find(|c| c.starts_with("choose ")).unwrap();
    let day = asked.strip_prefix("choose Ajar-Quicklinks-").and_then(|n| n.strip_suffix(".json")).unwrap();
    assert!(day.len() == 10 && day.split('-').all(|n| n.parse::<u32>().is_ok()), "{asked}");
    s.app.with(|c| c.run_command(CommandId::ImportQuicklinks));
    assert_eq!(s.dialog()["title"], "Nothing to Import");
    s.answer(0);
    s.events();
    s.app.with(|c| c.quicklink_store().remove(s.id)).unwrap();
    s.app.with(|c| c.run_command(CommandId::ImportQuicklinks));
    assert_eq!(s.dialog()["message"], "Imported 1 quicklinks. Skipped 1 already in your library.");
    assert_eq!(s.app.with(|c| c.quicklink_store().all().len()), 2);
    // Turning away does nothing.
    *s.fake.chosen.lock().unwrap() = None;
    s.events();
    s.app.with(|c| c.run_command(CommandId::ExportQuicklinks));
    s.quiet();
    assert!(!s.events().iter().any(|e| e.starts_with("hud ")));
}
#[test]
fn quicklinks_from_a_link_wait_for_a_yes() {
    let s = scenario(QUERY);
    let new = Quicklink::new("Docs", "https://docs.example.com/");
    s.app.with(|c| c.offer_quicklinks(vec![new.clone()]));
    let d = s.dialog();
    assert_eq!((&d["title"], &d["message"]), (&json!("Add 1 quicklinks from a link?"), &json!("Docs — https://docs.example.com/")));
    assert_eq!(s.app.with(|c| c.quicklink_store().all().len()), 2);
    s.answer(0);
    s.told("Imported 1 quicklinks.");
}
