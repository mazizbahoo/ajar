//! Links, with the original's cases.

use ajar_core::deeplink::*;
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::{CommandId, SystemAction, WindowCommand};
use ajar_core::settings::SettingsTab;
use ajar_core::window_management::sizes::{CustomWindowSize, Dimension, Offset, Position, Unit};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

const SCHEME: &str = "ajar";
const NOTES: &str = "C:\\Users\\me\\Snippets\\Sign off ✍️.md";
const STORED: [(&str, fn(Uuid) -> HotKeyAction); 5] = [
    ("window-size:", HotKeyAction::CustomWindowSize),
    ("window-layout:", HotKeyAction::WindowLayout),
    ("window-room:", HotKeyAction::WindowRoom),
    ("custom-command:", HotKeyAction::CustomCommand),
    ("quicklink:", HotKeyAction::Quicklink),
];

fn parse(link: &str) -> Option<DeepLink> {
    DeepLink::parse(link, SCHEME)
}
fn resolve(link: &str) -> Option<HotKeyAction> {
    match parse(link)? {
        DeepLink::Entry(action, _) => Some(action),
        _ => None,
    }
}
fn plain(entry: &str) -> Option<String> {
    DeepLink::of_entry(entry, SCHEME, &Input::default())
}
fn round_trip(entry: &str) -> Option<HotKeyAction> {
    resolve(&plain(entry)?)
}
fn input(query: &str) -> Option<Input> {
    match parse(&format!("ajar://command/clipboard-history?{query}"))? {
        DeepLink::Entry(_, input) => Some(input),
        _ => None,
    }
}
fn texts(all: &[(&str, &str)]) -> BTreeMap<String, String> {
    all.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

// ---- Rows

#[test]
fn every_row_round_trips() {
    for command in CommandId::ALL {
        let expected = HotKeyAction::command(*command);
        assert_eq!(round_trip(command.raw()), expected, "{command:?}");
        assert_eq!(expected.and_then(|a| a.entry_id()).as_deref(), command.accepts_hotkey().then_some(command.raw()));
    }
    let actions = SystemAction::ALL.iter().map(|a| HotKeyAction::SystemAction(*a));
    let commands = WindowCommand::ALL.iter().map(|c| HotKeyAction::WindowCommand(*c));
    for action in actions.chain(commands).chain([HotKeyAction::Snippet(NOTES.into())]) {
        let entry = action.entry_id().unwrap();
        assert_eq!(HotKeyAction::from_entry_id(&entry), Some(action.clone()));
        assert_eq!(round_trip(&entry), Some(action));
    }
    for (prefix, action) in STORED {
        let id = Uuid::new_v4();
        assert_eq!(round_trip(&format!("{prefix}{id}")), Some(action(id)));
        assert_eq!(action(id).entry_id(), Some(format!("{prefix}{id}")));
    }
}
#[test]
fn an_action_without_a_row_has_no_link() {
    for action in [
        HotKeyAction::TogglePalette,
        HotKeyAction::App("c:\\apps\\notes.exe".into()),
        HotKeyAction::SettingsPane("ms-settings:display".into()),
        HotKeyAction::Command(CommandId::Quit),
    ] {
        assert_eq!(action.entry_id(), None);
    }
    for entry in ["C:\\Apps\\Notes.exe", "command:nope", "extension-command:hello"] {
        assert_eq!(plain(entry), None, "{entry}");
    }
}
#[test]
fn a_link_reads_as_its_row() {
    assert_eq!(plain("command:clipboard-history").as_deref(), Some("ajar://command/clipboard-history"));
    let other = DeepLink::of_entry("window-command:left-half", "ajar-dev", &Input::default());
    assert_eq!(other.as_deref(), Some("ajar-dev://window-command/left-half"));
    assert_eq!(resolve("AJAR://Window-Command/left-half"), Some(HotKeyAction::WindowCommand(WindowCommand::LeftHalf)));
    let id = Uuid::new_v4();
    assert_eq!(resolve(&format!("ajar://quicklink/{}", id.to_string().to_uppercase())), Some(HotKeyAction::Quicklink(id)));
}

// ---- Refusals and routes

#[test]
fn what_leads_nowhere_is_refused() {
    assert_eq!(DeepLink::parse("ajar-dev://command/clipboard-history", "ajar"), None);
    assert_eq!(DeepLink::parse("ajar://command/clipboard-history", "ajar-dev"), None);
    for link in [
        "ajar://command",
        "ajar://command/",
        "ajar://command/nope",
        "ajar://search/more",
        "ajar://settings",
        "ajar://settings/ai/providers",
        "ajar://note/a/b.md",
        "ajar://note/.",
        "ajar://note/..",
        "ajar://note/%2E%2E",
        // Ours: Windows splits folders with the other slash too.
        "ajar://note/..%5Csecret.md",
        "ajar://chat/nope",
        "ajar://window-size",
    ] {
        assert_eq!(parse(link), None, "{link}");
    }
}
#[test]
fn a_route_leads_where_it_says() {
    assert_eq!(parse("ajar://"), Some(DeepLink::Launcher(None)));
    assert_eq!(parse("ajar://search?fallbackText=2%2B2"), Some(DeepLink::Launcher(Some("2+2".into()))));
    // Browsers and Windows add the slash.
    assert_eq!(parse("ajar://search/?fallbackText=2%2B2"), Some(DeepLink::Launcher(Some("2+2".into()))));
    assert_eq!(parse("ajar://settings/Permissions"), Some(DeepLink::Settings("permissions".into())));
    let history = DeepLink::Entry(HotKeyAction::Command(CommandId::ClipboardHistory), Input::default());
    assert_eq!(parse("ajar://command/clipboard-history"), Some(history));
    let volume = DeepLink::Entry(HotKeyAction::SystemAction(SystemAction::SetVolume), Input::text("40"));
    assert_eq!(parse("ajar://system-action/set-volume?fallbackText=40"), Some(volume));
}
#[test]
fn notes_and_chats_read_back() {
    let note = "Groceries & plans?.md";
    assert_eq!(parse(&DeepLink::of_note(note, SCHEME)), Some(DeepLink::Note(note.into())));
    let chat = Uuid::new_v4();
    assert_eq!(parse(&DeepLink::of_chat(chat, SCHEME)), Some(DeepLink::Chat(chat)));
}
#[test]
fn only_a_link_from_outside_may_open_a_quicklink() {
    let quicklink = HotKeyAction::Quicklink(Uuid::new_v4());
    assert!(Source::Outside.may_run(&quicklink));
    assert!(!Source::Own.may_run(&quicklink));
    assert!(Source::Own.may_run(&HotKeyAction::Command(CommandId::SearchFiles)));
}

// ---- Input

#[test]
fn text_is_decoded_under_any_case() {
    for (query, expected) in [("fallbackText=caf%C3%A9%20%F0%9F%98%80", "café 😀"), ("FALLBACKTEXT=hi", "hi")] {
        assert_eq!(input(query).unwrap().fallback_text.as_deref(), Some(expected));
    }
    for query in ["fallbackText=", "launchType=background"] {
        assert!(input(query).unwrap().is_empty());
    }
}
#[test]
fn arguments_decode_as_the_text_a_field_would_hold() {
    let arguments = |q: &str| input(q).unwrap().arguments.unwrap();
    assert_eq!(arguments("arguments=%7B%22Query%22%3A%22rust%22%7D"), Arguments::Named(texts(&[("Query", "rust")])));
    assert_eq!(arguments("arguments=%5B%22a%22%2C%22b%22%5D"), Arguments::Positional(vec!["a".into(), "b".into()]));
    assert_eq!(
        arguments("arguments=%7B%22n%22%3A3%2C%22x%22%3A1.5%2C%22b%22%3Atrue%2C%22z%22%3Anull%7D"),
        Arguments::Named(texts(&[("n", "3"), ("x", "1.5"), ("b", "true"), ("z", "")]))
    );
}
#[test]
fn context_is_an_object_or_a_batch_of_them() {
    let context = |q: &str| input(q).unwrap().context.unwrap();
    assert_eq!(context("context=%7B%22name%22%3A%22Docs%22%7D"), Context::Fields(texts(&[("name", "Docs")])));
    assert_eq!(
        context("context=%5B%7B%22name%22%3A%22A%22%7D%2C%7B%22name%22%3A%22B%22%7D%5D"),
        Context::List(vec![texts(&[("name", "A")]), texts(&[("name", "B")])])
    );
}
#[test]
fn malformed_or_oversized_input_refuses_the_link() {
    let long = format!("fallbackText={}", "a".repeat(MOST_BYTES + 1));
    // One character with ever more marks on it is still counted in bytes.
    let marks = format!("fallbackText=a{}", "\u{301}".repeat(MOST_BYTES));
    for query in [
        "arguments=nope",
        "arguments=%7B%22a%22%3A%7B%7D%7D",
        "context=%5B%22a%22%5D",
        "context=%5B%7B%22a%22%3A%5B%5D%7D%5D",
        &long,
        &marks,
    ] {
        assert_eq!(input(query), None);
    }
    let long = Input::text(&"a".repeat(MOST_BYTES + 1));
    assert_eq!(DeepLink::of_entry("command:search-files", SCHEME, &long), None);
}

// ---- Fields

const FIELDS: [&str; 3] = ["Branch", "Message", "Branch"];
fn position(i: usize) -> String {
    format!("${}", i + 1)
}
#[test]
fn values_find_their_fields() {
    let all = Input { fallback_text: Some("ignored".into()), ..Input::positional(["main", "fix", "x", "extra"]) };
    assert_eq!(all.field_values(&FIELDS, position), texts(&[("$1", "main"), ("$2", "fix"), ("$3", "x")]));
    let named = Input::named([("Branch", "main"), ("Other", "y")]);
    assert_eq!(named.field_values(&FIELDS, position), texts(&[("$1", "main")]));
    let names = ["Query", "Site"];
    assert_eq!(Input::text("rust").field_values(&names, |i| names[i].into()), texts(&[("Query", "rust")]));
    assert!(Input::default().field_values(&FIELDS, position).is_empty());
}

// ---- Settings

#[test]
fn each_slug_opens_its_own_page() {
    let slugs: HashSet<_> = SettingsTab::ALL.iter().map(|t| t.slug()).collect();
    assert_eq!(slugs.len(), SettingsTab::ALL.len());
    for tab in SettingsTab::ALL {
        assert_eq!(SettingsTab::from_slug(tab.slug()), Some(*tab));
    }
    assert_eq!(SettingsTab::from_slug("nope"), None);
}

// ---- Encoding

#[test]
fn a_built_link_reads_back_as_its_input() {
    for input in [
        Input::text("a & b = c + d # é 😀 %20"),
        Input::named([("Query", "x/y?z"), ("Site", "")]),
        Input::positional(["a", "", "c"]),
        Input { context: Some(Context::Fields(texts(&[("name", "Docs"), ("link", "https://a.b/?q=1")]))), ..Input::default() },
        Input { context: Some(Context::List(vec![texts(&[("name", "A")]), texts(&[("name", "B")])])), ..Input::text("t") },
    ] {
        let link = DeepLink::of_entry("command:search-files", SCHEME, &input).unwrap();
        assert_eq!(parse(&link), Some(DeepLink::Entry(HotKeyAction::Command(CommandId::SearchFiles), input)));
    }
    assert!(!plain("command:search-files").unwrap().contains('?'));
}
#[test]
fn a_summary_shows_the_input_as_it_was_sent() {
    assert_eq!(Input::named([("q", "rust")]).summary(), r#"{"q":"rust"}"#);
    let long = Input::text(&"x".repeat(500)).summary();
    assert!(long.chars().count() == 161 && long.ends_with('…'));
}

#[test]
fn a_summary_begins_with_what_is_used_and_hides_nothing_behind_a_gap() {
    let sent = input(&format!("fallbackText={}&arguments=%7B%22Command%22%3A%22format%20c%3A%22%7D", "a".repeat(300))).unwrap();
    assert!(sent.summary().starts_with(r#"{"Command":"format c:"}"#));
    assert_eq!(sent.unshown(), 23 + 3 + 300 - 160);
    let gap = Input::text(&format!("harmless{}format c:", " ".repeat(400)));
    assert_eq!((gap.summary().as_str(), gap.unshown()), ("harmless format c:", 0));
}

// ---- Window sizes

const SIDES: [(&str, &str); 2] = [("width", "800"), ("height", "600")];
fn size(fields: &[(&str, &str)]) -> Option<CustomWindowSize> {
    window_size(&texts(fields))
}
#[test]
fn a_size_is_spelled_out_in_its_link() {
    let input = Input::named([("width", "1200"), ("height", "60%"), ("anchor", "top-left"), ("x", "10"), ("y", "-20")]);
    let Some(DeepLink::WindowSize(s)) = parse(&format!("ajar://window-size?{}", input.query())) else { panic!() };
    assert_eq!((s.width, s.height), (Dimension::new(1200.0, Unit::Points), Dimension::new(60.0, Unit::Percent)));
    assert_eq!((s.anchor, s.offset), (Position::TopLeft, Offset::new(10, -20)));
    let s = size(&[("width", "33.3333%"), ("height", "66.6667%")]).unwrap();
    assert_eq!((s.width, s.height), (Dimension::new(33.3333, Unit::Percent), Dimension::new(66.6667, Unit::Percent)));
    let s = size(&SIDES).unwrap();
    assert_eq!((s.anchor, s.offset), (Position::Center, Offset::default()));
}
#[test]
fn a_field_out_of_range_is_refused_not_clamped() {
    for (field, value) in [
        ("width", "0"),
        ("width", "101%"),
        ("width", "100.01%"),
        ("height", "0.99%"),
        ("width", "800.5"),
        ("height", "big"),
        ("anchor", "middle"),
        ("x", "5000"),
    ] {
        let mut fields = texts(&SIDES);
        fields.insert(field.into(), value.into());
        assert_eq!(window_size(&fields), None, "{field} {value}");
    }
    assert_eq!(size(&SIDES[..1]), None);
}

// ---- Asking first

const ROW: &str = "snippet:C:/Users/me/What?.md";
fn downloads() -> Input {
    Input::text("~/Downloads/")
}
#[test]
fn only_what_reaches_outside_asks() {
    let none = Input::default();
    for (action, expected) in [
        (HotKeyAction::Command(CommandId::ClipboardHistory), false),
        (HotKeyAction::Command(CommandId::CreateQuicklink), false),
        (HotKeyAction::Command(CommandId::SearchFiles), false),
        (HotKeyAction::Command(CommandId::PasteSequentially), true),
        (HotKeyAction::Command(CommandId::OpenCamera), true),
        (HotKeyAction::WindowCommand(WindowCommand::LeftHalf), true),
        (HotKeyAction::CustomCommand(Uuid::new_v4()), true),
    ] {
        assert_eq!(asks(&action, &none), expected, "{action:?}");
    }
    assert!(asks(&HotKeyAction::Command(CommandId::SearchFiles), &downloads()));
}
#[test]
fn a_grant_covers_its_exact_input_and_no_other() {
    let key = consent_key(ROW, &downloads());
    assert_ne!(key, consent_key(ROW, &Input::default()));
    assert_ne!(key, consent_key(ROW, &Input::text("~/")));
    assert_eq!(consent_parts(&key), Some((ROW.into(), downloads())));
    assert_eq!(consent_parts("system-action:lock-screen"), Some(("system-action:lock-screen".into(), Input::default())));
}

// ---- Extension commands

mod extension_commands {
    use ajar_core::deeplink::{Arguments, Context, DeepLink, Input, MOST_BYTES};
    use ajar_core::extensions::{Command, CommandRef, Manifest};
    use ajar_core::hotkeys::HotKeyAction;
    use serde_json::json;
    use std::collections::BTreeMap;

    fn command(arguments: serde_json::Value) -> Command {
        let m = json!({ "name": "example", "title": "Example", "author": "jane", "commands": [{ "name": "search", "title": "Search", "mode": "view", "arguments": arguments }] });
        Manifest::parse(&m.to_string()).unwrap().commands.remove(0)
    }
    fn search() -> Command {
        command(json!([
            { "name": "query", "placeholder": "Query", "type": "text", "required": true },
            { "name": "mode", "placeholder": "Mode", "type": "dropdown", "data": [{ "title": "All", "value": "all" }, { "title": "Exact", "value": "exact" }] },
            { "name": "token", "placeholder": "Token", "type": "password", "required": true }
        ]))
    }
    fn map(all: &[(&str, &str)]) -> BTreeMap<String, String> {
        all.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }
    fn id() -> CommandRef {
        CommandRef::new("jane.example", "search")
    }

    #[test]
    fn links_carry_only_the_declared_public_values() {
        let draft = map(&[("query", " C++ & café "), ("mode", "Exact"), ("token", "secret"), ("other", "private")]);
        let values = search().link_arguments(&draft);
        assert_eq!(values, map(&[("query", " C++ & café "), ("mode", "Exact")]));
        assert!(search().link_arguments(&map(&[("query", "  "), ("token", "secret")])).is_empty());
        let input = Input::named(values);
        let url = DeepLink::of_entry(&id().entry_id(), "ajar", &input).unwrap();
        assert_eq!(DeepLink::parse(&url, "ajar"), Some(DeepLink::Entry(HotKeyAction::ExtensionCommand(id()), input.clone())));
        // The extension hears the choice's value.
        assert_eq!(search().arguments_of(&input), Some(map(&[("query", " C++ & café "), ("mode", "exact")])));
        assert_eq!(search().arguments_of(&Input::default()), Some(map(&[])));
    }
    #[test]
    fn copied_arguments_respect_the_size_of_the_whole_parameter() {
        let text = "a".repeat(MOST_BYTES - r#"{"query":""}"#.len());
        let full = Input::named([("query", text.as_str())]);
        let url = DeepLink::of_entry(&id().entry_id(), "ajar", &full).unwrap();
        assert_eq!(DeepLink::parse(&url, "ajar"), Some(DeepLink::Entry(HotKeyAction::ExtensionCommand(id()), full)));
        assert_eq!(DeepLink::of_entry(&id().entry_id(), "ajar", &Input::named([("query", text + "a")])), None);
    }
    #[test]
    fn plain_text_fills_only_the_one_text_field() {
        let input = Input::text("C++ & café");
        assert_eq!(search().arguments_of(&input), Some(map(&[("query", "C++ & café")])));
        let two = command(json!([{ "name": "query", "type": "text" }, { "name": "next", "type": "text" }]));
        let none = command(json!([{ "name": "token", "type": "password" }]));
        assert_eq!((two.arguments_of(&input), none.arguments_of(&input)), (None, None));
    }
    #[test]
    fn one_wrong_value_spoils_the_whole_input() {
        for bad in [&[("other", "x")][..], &[("query", "ok"), ("token", "secret")], &[("token", "")], &[("mode", "invalid")], &[("mode", "")]] {
            assert_eq!(search().arguments_of(&Input::named(bad.iter().copied())), None, "{bad:?}");
        }
    }
    #[test]
    fn a_link_smuggles_nothing_in() {
        for query in ["fallbackText=first&fallbackText=second", "arguments=%7B%7D&other=value", "context=%7B%7D", "fallbackText=x&arguments=%7B%7D", "launchType=background"] {
            assert_eq!(DeepLink::parse(&format!("ajar://extension-command/jane.example/search?{query}"), "ajar"), None, "{query}");
        }
    }
    #[test]
    fn nothing_positional_and_no_private_context() {
        let positional = Input { arguments: Some(Arguments::Positional(vec!["value".into()])), ..Input::default() };
        let context = Input { context: Some(Context::Fields(map(&[("query", "private")]))), ..Input::default() };
        assert_eq!((search().arguments_of(&positional), search().arguments_of(&context)), (None, None));
    }
}
