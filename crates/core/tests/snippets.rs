//! The original's `SnippetsTests`: templates, Markdown, the folder of files, keywords and the forms.
use ajar_core::calc::{Calendar, DateStyle, Timestamp};
use ajar_core::snippets::arguments::Form;
use ajar_core::snippets::editor::Draft;
use ajar_core::snippets::keywords::{standing, Input, Key, Keyword, Matcher, Standing, MAXIMUM_LENGTH};
use ajar_core::snippets::repository::{Change, Failure, Repository};
use ajar_core::snippets::template::{self, declared_arguments, Context, Declared, Encoding, Expanded, Missing, Values};
use ajar_core::snippets::{browser_rows, from_raycast, markdown, Revision, Snippet, Stored};
use serde_json::json;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

fn stored(path: &str, snippet: Snippet) -> Stored {
    Stored { path: path.into(), revision: Revision::of(&markdown::serialize(&snippet)), snippet }
}
fn record(path: &str, text: &str) -> Stored {
    named(path, text, "Subject", None)
}
fn named(path: &str, text: &str, name: &str, keyword: Option<&str>) -> Stored {
    stored(path, Snippet { keyword: keyword.map(Into::into), ..Snippet::new(name, text) })
}
fn context() -> Context {
    let french = |locale: &str| {
        let mut style = DateStyle { medium: "d MMM yyyy".into(), join: ", ".into(), clock: "HH:mm".into(), ..DateStyle::default() };
        style.short_months[6] = "juil.".into();
        locale.starts_with("fr").then_some(style)
    };
    Context {
        clipboard: ["  newest  ", "older", "oldest"].map(Into::into).into(),
        selection: "picked".into(),
        now: "2026-07-24T13:05:00Z".parse::<Timestamp>().unwrap(),
        calendar: Calendar::default(),
        style: Arc::new(french),
        uuid: Arc::new(|| "uuid".into()),
    }
}
fn url_context() -> Context {
    Context { clipboard: vec!["a b&c".into()], selection: "a b&c".into(), now: "2026-07-24T00:00:00Z".parse().unwrap(), ..context() }
}
fn values(pairs: &[(&str, &str)]) -> Values {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}
fn bare(text: &str, context: &Context, with: &[(&str, &str)]) -> Expanded {
    template::expand_text(text, context, &values(with), Encoding::None)
}
fn expand(root: &Stored, all: &[&Stored], context: &Context) -> Expanded {
    template::expand(root, &all.iter().map(|s| (*s).clone()).collect::<Vec<_>>(), context, &Values::new())
}
fn names(missing: &[Missing]) -> Vec<&str> {
    missing.iter().map(|m| m.name.as_str()).collect()
}

// ---- Templates

#[test]
fn dates_use_the_requested_style_offset_and_locale() {
    for (template, expected) in [
        ("{datetime}", "Jul 24, 2026 at 1:05 PM"),
        ("{day}", "Friday"),
        (r#"{date offset="+1d"}"#, "Jul 25, 2026"),
        ("{day offset=-3d}", "Tuesday"),
        (r#"{date offset="+2y +5M"}"#, "Dec 24, 2028"),
        (r#"{time offset="+3h +30m"}"#, "4:35 PM"),
        (r#"{date locale="fr-FR"}"#, "24 juil. 2026"),
        (r#"{date offset="-1d" format="yyyy-MM-dd"}"#, "2026-07-23"),
        ("{date format=yyyy-MM-dd}", "2026-07-24"),
        ("{date format=MMMM d, yyyy}", "July 24, 2026"),
        ("{date format=MMM d offset=+1d}", "Jul 25"),
        ("{date offset=+1d format=MMM d}", "Jul 25"),
        (r#"{date format="yyyy|MM"}"#, "2026|07"),
        ("{date format=“yyyy|MM”}", "2026|07"),
    ] {
        assert_eq!(bare(template, &context(), &[]).text, expected, "{template}");
    }
}

#[test]
fn an_invalid_placeholder_stays_literal() {
    for template in [
        r#"{date offset="+1w"}"#, r#"{date offset="d"}"#, r#"{date format="yyyy" locale="fr-FR"}"#, "{date format=}",
        "{clipboard offset=-1}", "{clipboard | shout}", "{cursor | uppercase}", r#"{argument name="Tone" options=", "}"#,
        "{date format=“yyyy}", "{weather}", r#"{date style="long"}"#, r#"{date offset="+1d" offset="+2d"}"#,
        r#"{date format="yyyy}"#, "{uuid offset=1}",
    ] {
        assert_eq!(bare(template, &context(), &[]).text, template);
    }
}

#[test]
fn clipboard_history_and_selection_support_modifier_pipelines() {
    for (template, expected) in [
        ("{clipboard}", "  newest  "),
        ("{clipboard offset=1}|{clipboard offset=2}", "older|oldest"),
        ("{clipboard offset=9}", ""),
        ("{selection | uppercase}|{selection | lowercase}", "PICKED|picked"),
        ("{clipboard | trim}", "newest"),
        ("{clipboard | trim | uppercase}", "NEWEST"),
        ("{clipboard | raw}", "  newest  "),
    ] {
        assert_eq!(bare(template, &context(), &[]).text, expected, "{template}");
    }
}

#[test]
fn argument_modifiers_encode_values() {
    let out = bare(r#"{argument name="U" | percent-encode}"#, &context(), &[("U", "a b/c?d&e=f~g-h")]);
    assert_eq!(out.text, "a%20b%2Fc%3Fd%26e%3Df~g-h");
    let out = bare(r#"{argument name="J" | json-stringify}"#, &context(), &[("J", "a\"b\\c\nd")]);
    assert_eq!(out.text, "a\\\"b\\\\c\\nd");
}

#[test]
fn each_uuid_draws_its_own_value() {
    let n = AtomicUsize::new(0);
    let counting = Context { uuid: Arc::new(move || format!("uuid-{}", n.fetch_add(1, Ordering::SeqCst) + 1)), ..context() };
    assert_eq!(bare("{uuid}|{uuid}", &counting, &[]).text, "uuid-1|uuid-2");
}

#[test]
fn an_empty_clipboard_history_expands_to_nothing() {
    let empty = Context { clipboard: vec![], selection: String::new(), ..context() };
    assert_eq!(expand(&record("/tmp/ph-empty.md", "[{clipboard}]"), &[], &empty).text, "[]");
}

#[test]
fn an_argument_default_yields_to_what_was_typed() {
    let template = r#"{argument name="Tone" default="happy"}"#;
    for (with, expected) in [(&[][..], "happy"), (&[("Tone", "sad")], "sad")] {
        let out = bare(template, &context(), with);
        assert_eq!((out.text.as_str(), out.missing.len()), (expected, 0));
    }
}

#[test]
fn missing_arguments_carry_names_and_choices() {
    for (template, name, choices) in [
        (r#"{argument name="Tone" options="happy, sad, professional"}"#, "Tone", &["happy", "sad", "professional"][..]),
        ("{argument options=“a@x.dev, b@x.dev”}", "Argument", &["a@x.dev", "b@x.dev"]),
        (r#"{argument name="Repository"}"#, "Repository", &[]),
    ] {
        let expected = Missing { name: name.into(), options: choices.iter().map(|c| c.to_string()).collect() };
        assert_eq!(bare(template, &context(), &[]).missing, [expected]);
    }
}

#[test]
fn a_straight_quote_inside_curly_ones_is_part_of_the_name() {
    assert_eq!(bare("{argument name=“Say \"hi\"” default=x}", &context(), &[]).text, "x");
    assert_eq!(declared_arguments("{argument name=“Say \"hi\"”}")[0].name, "Say \"hi\"");
}

#[test]
fn declared_arguments_tell_what_is_required_and_offered() {
    let tone = |options: &[&str], is_optional| Declared {
        name: "Tone".into(),
        options: options.iter().map(|o| o.to_string()).collect(),
        is_optional,
    };
    assert_eq!(declared_arguments(r#"{argument name="Tone" default="happy"}"#), [tone(&[], true)]);
    assert_eq!(declared_arguments(r#"{argument name="Tone" default="happy"}/{argument name="Tone"}"#), [tone(&[], false)]);
    assert_eq!(declared_arguments(r#"{argument name="Tone" options="happy, sad"}"#), [tone(&["happy", "sad"], false)]);
    assert_eq!(declared_arguments("https://x.dev/?q={clipboard}"), []);
    let order = declared_arguments(r#"{argument name="Repo"}/{argument name="Branch"}?q={argument name="Repo"}"#);
    assert_eq!(order.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Repo", "Branch"]);
}

#[test]
fn snippets_expand_dates_inside_literal_braces() {
    for (template, expected) in [
        ("{date}|{time}", "Jul 24, 2026|1:05 PM"),
        (r#"{"generated":"{date}"}|struct { value: {time} }"#, r#"{"generated":"Jul 24, 2026"}|struct { value: 1:05 PM }"#),
    ] {
        let source = record("/tmp/date-values.md", template);
        assert_eq!(expand(&source, &[&source], &context()).text, expected);
    }
}

#[test]
fn missing_arguments_stay_literal_and_supplied_values_do_not_become_tokens() {
    let source = record(
        "/tmp/values.md",
        r#"C:{clipboard}|S:{selection}|D:{date format="yyyy-MM-dd HH:mm"}|{argument name="First"}|{argument}|{argument name="First"}"#,
    );
    let context = Context { clipboard: vec!["{date} 📋".into()], selection: "{cursor} selected".into(), ..context() };
    let missing = expand(&source, &[&source], &context);
    assert_eq!(names(&missing.missing), ["First", "Argument"]);
    assert!(missing.text.ends_with(r#"{argument name="First"}|{argument}|{argument name="First"}"#));
    let supplied = template::expand(
        &source,
        std::slice::from_ref(&source),
        &context,
        &values(&[("First", "{clipboard}"), ("Argument", "{cursor}")]),
    );
    assert_eq!(supplied.text, "C:{date} 📋|S:{cursor} selected|D:2026-07-24 13:05|{clipboard}|{cursor}|{clipboard}");
    assert_eq!((supplied.cursor_from_end, supplied.missing.len()), (None, 0));
}

#[test]
fn completing_a_prompt_uses_what_was_captured() {
    let template = r#"{clipboard}|{selection}|{date format="HH:mm"}|{argument name="Value"}"#;
    let before = bare(template, &context(), &[]);
    let after = bare(template, &context(), &[("Value", "Done")]);
    assert_eq!(after.text, before.text.replace(r#"{argument name="Value"}"#, "Done"));
}

#[test]
fn references_ignore_case_and_prefer_a_stable_file() {
    let source = record("/tmp/references.md", "{snippet:cHiLd}|{snippet:!kEy}|{snippet:missing}");
    let first = named("/tmp/z-child.md", "Z", "Child", None);
    let winner = named("/tmp/a-child.md", "A", "Child", Some("!CHILD"));
    let keyword = named("/tmp/keyword.md", "K", "Other", Some("!Key"));
    assert_eq!(expand(&source, &[&first, &keyword, &source, &winner], &context()).text, "A|K|{snippet:missing}");
    for template in [r#"{snippet name="Child"}"#, "{snippet:Child}"] {
        assert_eq!(expand(&record("/tmp/ph-root.md", template), &[&first], &context()).text, "Z");
    }
}

#[test]
fn disabled_snippets_stay_literal() {
    for (name, keyword, template) in [
        ("Disabled", Some("!disabled"), "{snippet:Disabled}|{snippet:!disabled}"),
        ("Off", None, r#"{snippet name="Off"}"#),
    ] {
        let mut child = named("/tmp/disabled-child.md", "Secret", name, keyword);
        child.snippet.is_enabled = false;
        assert_eq!(expand(&record("/tmp/disabled-references.md", template), &[&child], &context()).text, template);
    }
}

#[test]
fn the_first_nested_cursor_wins_and_every_one_disappears() {
    let child = named("/tmp/cursor-child.md", "👨‍👩‍👧‍👦{cursor}é{cursor}", "Cursor Child", None);
    let source = record("/tmp/cursor-root.md", "🙂{snippet:Cursor Child}終{cursor}");
    let out = expand(&source, &[&source, &child], &context());
    assert_eq!((out.text.as_str(), out.cursor_from_end), ("🙂👨‍👩‍👧‍👦é終", Some(2)));
}

#[test]
fn nested_arguments_follow_their_expanded_order() {
    let child = named("/tmp/nested-arguments.md", r#"{argument name="Nested"}|{argument name="Root"}"#, "Nested Arguments", None);
    let root = record("/tmp/argument-root.md", r#"{argument name="Root"}|{snippet:Nested Arguments}|{argument name="Last"}"#);
    assert_eq!(names(&expand(&root, &[&root, &child], &context()).missing), ["Root", "Nested", "Last"]);
}

#[test]
fn references_stop_at_a_cycle_and_at_the_depth_limit() {
    let a = named("/tmp/cycle-a.md", "{snippet:B}", "A", None);
    let b = named("/tmp/cycle-b.md", "{snippet:A}", "B", None);
    assert_eq!(expand(&a, &[&a, &b], &context()).text, "{snippet:A}");
    let chain: Vec<Stored> = (0..=6)
        .map(|i| {
            let text = if i == 6 { "End".into() } else { format!("{{snippet:S{}}}", i + 1) };
            named(&format!("/tmp/depth-{i}.md"), &text, &format!("S{i}"), None)
        })
        .collect();
    assert_eq!(template::expand(&chain[0], &chain, &context(), &Values::new()).text, "{snippet:S6}");
}

#[test]
fn bare_templates_and_selection_aliases_expand_without_a_record() {
    for (template, expected) in [
        ("q={clipboard}", "q=a b&c"),
        ("{snippet:Child}", "{snippet:Child}"),
        ("{clipboard}", "a b&c"),
        ("{selection}", "a b&c"),
        ("{selectedText}", "a b&c"),
        ("{SelectedText}", "a b&c"),
        ("{selectedText | trim | uppercase}", "A B&C"),
        ("{selectedText offset=1}", "{selectedText offset=1}"),
    ] {
        assert_eq!(bare(template, &url_context(), &[]).text, expected, "{template}");
    }
}

#[test]
fn percent_encoding_runs_after_modifiers_and_on_values_only() {
    for (template, with, expected) in [
        ("https://x.com/?q={clipboard}", &[][..], "https://x.com/?q=a%20b%26c"),
        ("https://x.com/a b?q={selection}", &[], "https://x.com/a b?q=a%20b%26c"),
        ("{clipboard | uppercase}", &[], "A%20B%26C"),
        ("{clipboard | raw}", &[], "a b&c"),
        ("{clipboard | percent-encode}", &[], "a%20b%26c"),
        (r#"{argument name="A"}"#, &[("A", "x y")], "x%20y"),
        ("{selectedText}", &[], "a%20b%26c"),
    ] {
        let out = template::expand_text(template, &url_context(), &values(with), Encoding::Percent);
        assert_eq!(out.text, expected, "{template}");
    }
}

#[test]
fn only_a_valid_token_reads_the_selection() {
    for (template, expected) in [
        ("a {selection} b", true),
        ("a {selectedText} b", true),
        ("{clipboard} {date}", false),
        ("{selection offset=1}", false),
    ] {
        assert_eq!(bare(template, &url_context(), &[]).reads_selection, expected, "{template}");
    }
    assert_eq!(expand(&record("/tmp/alias.md", "[{selectedText}]"), &[], &url_context()).text, "[a b&c]");
    let child = named("/tmp/quoting.md", "> {selection}", "Quoting", None);
    let root = record("/tmp/quoted.md", "{snippet:Quoting}");
    assert!(expand(&root, &[&child, &root], &url_context()).reads_selection);
}

#[test]
fn the_query_alias_keeps_argument_names() {
    for (template, with, expected) in [
        ("{query}", ("Argument", "hi"), "hi"),
        ("{Query}", ("Argument", "hi"), "hi"),
        (r#"{query name="Keyword"}"#, ("Keyword", "x"), "x"),
        (r#"{argument name="query"}"#, ("query", "kept"), "kept"),
    ] {
        assert_eq!(bare(template, &url_context(), &[with]).text, expected, "{template}");
    }
}

#[test]
fn a_medium_date_comes_out_of_windows_long_one() {
    for (long, medium) in [
        ("dddd, MMMM d, yyyy", "MMM d, yyyy"),
        ("dddd d MMMM yyyy", "d MMM yyyy"),
        ("dddd, d 'de' MMMM 'de' yyyy", "d 'de' MMM 'de' yyyy"),
        ("yyyy'年'M'月'd'日'", "yyyy'年'M'月'd'日'"),
        ("yyyy. MMMM d., dddd", "yyyy. MMM d."),
    ] {
        assert_eq!(DateStyle::medium_of(long), medium);
    }
}

// ---- Markdown

const CODEC: &str = "/tmp/codec.md";
fn parse(content: &str) -> Result<Snippet, String> {
    markdown::parse(content, Path::new(CODEC)).map_err(|e| e.0)
}

#[test]
fn markdown_round_trips_escapes_and_keeps_the_body() {
    let snippet = Snippet {
        keyword: Some("!\"\\\n\t".into()),
        is_enabled: false,
        shows_confirmation: true,
        ..Snippet::new("Quote \" slash \\ line\nreturn\rtab\t雪", "\nFirst body line\n\nLast body line\r\n")
    };
    let source = markdown::serialize(&snippet);
    let head = [
        "---", r#"name: "Quote \" slash \\ line\nreturn\rtab\t雪""#, r#"keyword: "!\"\\\n\t""#, "enabled: false",
        "show_confirmation: true", "---", "",
    ]
    .join("\n");
    assert!(source.starts_with(&head), "{source}");
    assert_eq!(parse(&source), Ok(snippet));
}

#[test]
fn quoted_values_cannot_add_lines() {
    for (name, keyword, forbidden) in [
        ("Safe\"\nenabled: false", None, "\nenabled: false\nenabled:"),
        ("Safe\r\nenabled: false", Some("!key\r\nshow_confirmation: false"), "Safe\r\nenabled"),
    ] {
        let snippet = Snippet { keyword: keyword.map(Into::into), ..Snippet::new(name, "Body") };
        let source = markdown::serialize(&snippet);
        assert!(!source.contains(forbidden));
        assert_eq!(parse(&source), Ok(snippet));
    }
}

#[test]
fn frontmatter_is_read_with_its_defaults() {
    let crlf = parse("---\r\nname: \"CRLF\"\r\nshow_confirmation: true\r\n---\r\n\r\nBody\r\n").unwrap();
    assert!(crlf.shows_confirmation && crlf.text == "\r\nBody\r\n");
    let plain = parse("---\nname: \"No HUD\"\n---\nBody").unwrap();
    assert!(!plain.shows_confirmation && !plain.is_pinned && !markdown::serialize(&plain).contains("pinned"));
    let pinned = Snippet { is_pinned: true, ..Snippet::new("Pinned", "Body") };
    let source = markdown::serialize(&pinned);
    assert!(source.starts_with("---\nname: \"Pinned\"\nenabled: true\nshow_confirmation: false\npinned: true\n---\n"));
    assert_eq!(parse(&source), Ok(pinned));
    let inner = parse("---\nname: \"Delimiter Body\"\nenabled: true\n---\nFirst\n---\nLast\n").unwrap();
    assert_eq!(inner.text, "First\n---\nLast\n");
}

#[test]
fn a_name_falls_back_to_the_file() {
    let source = "--- not frontmatter\n\nBody";
    let whole = markdown::parse(source, Path::new("/tmp/body-only-name.md")).unwrap();
    assert_eq!((whole.name.as_str(), whole.text.as_str()), ("Body Only Name", source));
    for source in ["---\nname: \" \\t \"\n---\nBody", "---\nname: \"\"\n---\nBody"] {
        assert_eq!(markdown::parse(source, Path::new("/tmp/blank-name-file.md")).unwrap().name, "Blank Name File");
    }
}

#[test]
fn invalid_frontmatter_names_the_file() {
    for source in [
        "---\r\nname: \"Safe\r\nenabled: false\"\r\n---\r\nBody", "---\npinned: yes\n---\n",
        "---\nshow_confirmation: TRUE\n---\n", "---\nname: \"Broken\"\n", "---\nname: \"Broken\"\n--- \n",
        "---\nname: Broken\n---\n", "---\nname: \"Bad\\q\"\n---\n", "---\nenabled: FALSE\n---\n",
        "---\nname: \"A\"\nname: \"B\"\n---\n", "---\nshowInLauncher: false\n---\n", "---\nunknown: \"value\"\n---\n",
        "---\ncategory: \"Work\"\n---\n", "---\nshow_in_launcher: true\n---\n", "---\nshow_hud: true\n---\n",
    ] {
        assert!(parse(source).is_err_and(|e| e.contains(CODEC)), "{source:?}");
    }
    assert_eq!(parse("---\n\nenabled: no\n---\n").unwrap_err(), "/tmp/codec.md:3: Boolean values must be exactly 'true' or 'false'");
}

#[test]
fn file_names_avoid_what_windows_keeps_for_devices() {
    for (name, slug) in [("Sign-off, 2nd!", "sign-off-2nd"), ("雪 Été", "雪-été"), ("…", "snippet"), ("CON", "snippet-con"), ("com1", "snippet-com1"), ("Common", "common")] {
        assert_eq!(markdown::slug(name), slug);
    }
}

// ---- The folder

struct Library(tempfile::TempDir);
impl Library {
    fn new() -> (Self, Repository) {
        let made = Self(tempfile::tempdir().unwrap());
        let repository = Repository::new(&made.0.path().join("Snippets"));
        (made, repository)
    }
}
fn ids(all: &[Stored]) -> Vec<&str> {
    all.iter().map(|s| s.id()).collect()
}

#[test]
fn libraries_start_empty_and_apart() {
    let (scratch, first) = Library::new();
    let other = Repository::new(&scratch.0.path().join("dotfiles/snippets"));
    let loaded = first.load().unwrap();
    assert!(loaded.snippets.is_empty() && loaded.issues.is_empty() && first.folder.is_dir() && !other.folder.exists());
    let made = other.create(&Snippet::new("Sign-off", "Thanks")).unwrap();
    assert_eq!(made.path.parent(), Some(other.folder.as_path()));
    assert_eq!((first.load().unwrap().snippets.len(), other.load().unwrap().snippets.len()), (0, 1));
}

#[test]
fn malformed_files_are_reported_and_still_count() {
    let (_scratch, repository) = Library::new();
    let valid = repository.create(&Snippet::new("Valid", "Body")).unwrap();
    let invalid = repository.folder.join("invalid.md");
    std::fs::write(&invalid, "---\nname: unquoted\n---\nBody").unwrap();
    std::fs::create_dir(repository.folder.join("folder.md")).unwrap();
    std::fs::write(repository.folder.join(".hidden.md"), "x").unwrap();
    let library = repository.load().unwrap();
    assert_eq!(ids(&library.snippets), [valid.id()]);
    assert_eq!(library.issues[0].path, invalid);
    assert_eq!(library.ids(), [valid.path, invalid].into());
}

#[cfg(unix)]
#[test]
fn a_link_to_a_file_loads_and_stays_a_link() {
    let (_scratch, repository) = Library::new();
    let valid = repository.create(&Snippet::new("Valid", "Body")).unwrap();
    let link = repository.folder.join("linked.md");
    std::os::unix::fs::symlink(&valid.path, &link).unwrap();
    let library = repository.load().unwrap();
    let linked = library.snippets.iter().find(|s| s.path == link).unwrap();
    repository.save(&Snippet::new("Valid", "New"), &link, linked.revision).unwrap();
    assert!(link.is_symlink() && std::fs::read_to_string(&valid.path).unwrap().ends_with("New"));
}

#[test]
fn an_import_keeps_same_names_and_skips_what_is_there() {
    let (_scratch, repository) = Library::new();
    let two = Snippet { keyword: Some("!two".into()), ..Snippet::new("Imported", "Two") };
    let made = repository.import(&[Snippet::new("Imported", "One"), two.clone(), two.clone()]).unwrap();
    assert_eq!(made.iter().map(Stored::file_name).collect::<Vec<_>>(), ["imported.md", "imported-2.md"]);
    let changed = Snippet { is_enabled: false, ..two.clone() };
    assert!(repository.import(&[changed]).unwrap().is_empty());
    assert_eq!(repository.create(&two).unwrap().file_name(), "imported-3.md", "the editor may still make twins");
}

#[test]
fn a_new_name_inside_keeps_the_file() {
    let (_scratch, repository) = Library::new();
    let first = repository.create(&Snippet::new("Same", "One")).unwrap();
    let second = repository.create(&Snippet::new("Same", "Two")).unwrap();
    assert_eq!([first.file_name(), second.file_name()], ["same.md", "same-2.md"]);
    let saved = repository.save(&Snippet::new("Renamed in Frontmatter", "Saved"), &first.path, first.revision).unwrap();
    assert_eq!(saved.id(), first.id());
    assert!(!repository.folder.join("renamed-in-frontmatter.md").exists());
}

#[test]
fn a_file_renamed_elsewhere_is_another_snippet() {
    let (_scratch, repository) = Library::new();
    let first = repository.create(&Snippet::new("Same", "One")).unwrap();
    let second = repository.create(&Snippet::new("Same", "Two")).unwrap();
    let renamed = repository.folder.join("external-rename.md");
    std::fs::rename(&second.path, &renamed).unwrap();
    let library = repository.load().unwrap();
    assert!(!ids(&library.snippets).contains(&second.id()) && ids(&library.snippets).contains(&renamed.to_str().unwrap()));
    repository.delete(&first.path, first.revision).unwrap();
    assert!(!first.path.exists() && renamed.exists());
    assert_eq!(repository.delete(&first.path, first.revision), Err(Failure::NotFound(first.path.clone())));
}

#[test]
fn nothing_outside_the_folder_is_written() {
    let (scratch, repository) = Library::new();
    let saved = repository.create(&Snippet::new("Inside", "Saved")).unwrap();
    for outside in [scratch.0.path().join("outside.md"), repository.folder.join("../outside.md"), repository.folder.join("a.txt")] {
        assert_eq!(repository.save(&saved.snippet, &outside, saved.revision), Err(Failure::Outside(outside.clone())));
        assert!(!outside.exists());
    }
}

#[test]
fn an_external_edit_rejects_an_old_revision() {
    let (_scratch, repository) = Library::new();
    let original = repository.create(&Snippet::new("Same", "One")).unwrap();
    let saved = repository.save(&Snippet::new("Renamed", "Saved"), &original.path, original.revision).unwrap();
    std::fs::write(&saved.path, "External change").unwrap();
    let conflict = Failure::Conflict { path: saved.path.clone(), expected: saved.revision, actual: Revision::of("External change") };
    assert_eq!(repository.save(&saved.snippet, &saved.path, saved.revision), Err(conflict.clone()));
    assert_eq!(repository.delete(&saved.path, saved.revision), Err(conflict));
}

#[test]
fn two_writers_at_once_keep_both_new_files_and_only_one_save() {
    for _ in 0..25 {
        let (scratch, repository) = Library::new();
        std::thread::scope(|s| {
            for name in ["First", "Second"] {
                let repository = &repository;
                s.spawn(move || repository.create(&Snippet::new(name, "x")).unwrap());
            }
        });
        assert_eq!(repository.load().unwrap().snippets.len(), 2);
        // The same folder, spelled another way.
        let detour = Repository::new(&scratch.0.path().join("Snippets/../Snippets"));
        let saved = repository.create(&Snippet::new("Race", "Original")).unwrap();
        let results: Vec<_> = std::thread::scope(|s| {
            let runs = [("First", &repository), ("Second", &detour)].map(|(text, r)| {
                let saved = &saved;
                s.spawn(move || r.save(&Snippet::new("Race", text), &r.folder.join("race.md"), saved.revision))
            });
            runs.map(|r| r.join().unwrap()).into()
        });
        assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
        assert_eq!(results.iter().filter(|r| matches!(r, Err(Failure::Conflict { .. }))).count(), 1);
    }
}

#[test]
fn the_file_is_checked_in_the_last_moment() {
    let (_scratch, repository) = Library::new();
    let original = repository.create(&Snippet::new("Boundary", "Original")).unwrap();
    let writes = Arc::new(Mutex::new(vec![]));
    let log = writes.clone();
    let competing = Repository::with_hook(
        &repository.folder,
        Arc::new(move |change, file| {
            let text = if change == Change::Save { "External before save" } else { "External before delete" };
            std::fs::write(file, text).unwrap();
            log.lock().unwrap().push(text);
        }),
    );
    let read = || std::fs::read_to_string(&original.path).unwrap();
    assert!(matches!(competing.save(&original.snippet, &original.path, original.revision), Err(Failure::Conflict { .. })));
    assert_eq!(read(), "External before save");
    let revision = repository.load().unwrap().snippets[0].revision;
    assert!(matches!(competing.delete(&original.path, revision), Err(Failure::Conflict { .. })));
    assert_eq!(read(), "External before delete");
    assert_eq!(writes.lock().unwrap().len(), 2);
}

#[test]
fn the_browser_filters_and_lists_pinned_snippets_first() {
    let mut all: Vec<Stored> = ["After Delete", "Burst 0", "Burst 1", "Burst 2"].map(|n| named(&format!("/{n}.md"), "", n, None)).into();
    all[3].snippet.is_pinned = true;
    all.push(Stored { snippet: Snippet { is_enabled: false, ..Snippet::new("Burst off", "") }, ..all[0].clone() });
    let list = |q: &str| browser_rows(&all, q).into_iter().map(|s| s.snippet.name).collect::<Vec<_>>();
    assert_eq!(list(""), ["Burst 2", "After Delete", "Burst 0", "Burst 1"]);
    assert_eq!(list(" burst "), ["Burst 2", "Burst 0", "Burst 1"]);
}

// ---- Keywords

fn matcher() -> Matcher {
    let long = "x".repeat(MAXIMUM_LENGTH + 1);
    let all = [("short", "bc"), ("long", "abc"), ("z-duplicate", "!dup"), ("a-duplicate", "!DUP"), ("trimmed", "  !trim  "), ("too-long", &long)];
    Matcher::new(all.map(|(id, value)| Keyword::new(id, value)).into())
}
fn typed(m: &mut Matcher, text: &str, now: f64) -> Option<String> {
    m.process(Input::Text(text.into()), now).map(|k| k.id)
}

#[test]
fn a_keyword_prefers_the_longest_ending_and_a_stable_file() {
    let mut m = matcher();
    assert_eq!(typed(&mut m, "abc", 1000.0).as_deref(), Some("long"));
    assert_eq!(typed(&mut m, "!DuP", 1001.0).as_deref(), Some("a-duplicate"));
    let trimmed = m.process(Input::Text("!trim".into()), 1001.5).unwrap();
    assert_eq!((trimmed.value.as_str(), trimmed.length), ("!trim", 5));
    assert!(m.keywords().iter().all(|k| k.id != "too-long"));
}

#[test]
fn only_real_typing_changes_what_is_remembered() {
    let down = |text: &str| Key { text: Some(text.into()), is_down: true, ..Key::default() };
    assert_eq!(Key { is_synthetic: true, ..down("p") }.input(), Input::Ignored);
    assert_eq!(Key { is_secret: true, ..down("x") }.input(), Input::Reset);
    assert_eq!(Key { has_command: true, ..down("x") }.input(), Input::Reset);
    assert_eq!(Key { is_modifier: true, is_down: true, ..Key::default() }.input(), Input::Ignored);
    let mut m = matcher();
    typed(&mut m, "!du", 1002.0);
    m.process(Input::Ignored, 1002.5);
    assert_eq!(typed(&mut m, "p", 1003.0).as_deref(), Some("a-duplicate"));
}

#[test]
fn pauses_backspace_and_resets_change_what_is_remembered() {
    let mut m = matcher();
    typed(&mut m, "a", 1040.0);
    assert_eq!(typed(&mut m, "bc", 1056.0).as_deref(), Some("short"));
    typed(&mut m, "!dux", 1060.0);
    m.process(Input::Backspace, 1061.0);
    assert_eq!(typed(&mut m, "p", 1062.0).as_deref(), Some("a-duplicate"));
    typed(&mut m, &"x".repeat(MAXIMUM_LENGTH + 20), 1070.0);
    assert_eq!(m.buffer().len(), MAXIMUM_LENGTH);
    m.process(Input::Reset, 1071.0);
    assert!(m.buffer().is_empty());
}

#[test]
fn a_keyword_is_deleted_only_where_it_stands() {
    for (text, expected) in [
        ("!si", Standing::Pending),
        ("Regards, !si", Standing::Rejected),
        ("Regards, !sig", Standing::Matched),
        ("Regards, !SIG", Standing::Matched),
        ("", Standing::Pending),
    ] {
        assert_eq!(standing(text, "!sig"), expected, "{text}");
    }
}

// ---- Forms and imports

#[test]
fn identity_is_the_file() {
    let first = record("/tmp/one.md", "Body");
    assert_eq!(first.id(), "/tmp/one.md");
    assert_eq!(Stored::from_entry_id(&first.entry_id()), Some(first.id()));
    assert_eq!(Stored::from_entry_id("quicklink:/tmp/one.md"), None);
    assert!(Revision::of("same") == Revision::of("same") && Revision::of("same") != Revision::of("same\n"));
}

#[test]
fn a_new_draft_needs_a_name_and_trims_only_its_facts() {
    let mut draft = Draft::new(None);
    assert!(!draft.can_save() && draft.is_enabled && !draft.shows_confirmation);
    (draft.name, draft.keyword, draft.text) = ("  Example \n".into(), "  !example  ".into(), "  First\nSecond\n".into());
    assert!(draft.can_save());
    let expected = Snippet { keyword: Some("!example".into()), ..Snippet::new("Example", "  First\nSecond\n") };
    assert_eq!(draft.snippet(), expected);
    draft.keyword = " \n".into();
    assert_eq!(draft.snippet().keyword, None);
    draft.is_saving = true;
    assert!(!draft.can_save());
}

#[test]
fn a_draft_keeps_the_record_it_began_with() {
    let original = stored(
        "/tmp/editor.md",
        Snippet { keyword: Some("!hello".into()), is_enabled: false, shows_confirmation: true, is_pinned: true, ..Snippet::new("Original", "Hello") },
    );
    let mut draft = Draft::new(Some(original.clone()));
    assert_eq!(draft.snippet(), original.snippet);
    draft.name = "Changed".into();
    assert_eq!(draft.record.unwrap(), original);
}

#[test]
fn a_raycast_import_keeps_valid_entries_in_order() {
    let imported = from_raycast(&json!([
        { "title": "Email", "text": "person@example.com", "keyword": "  !email  " },
        { "title": "Multiline 雪", "text": "First\nSecond" },
        { "title": "Blank Keyword", "text": "Body", "keyword": "   " },
        { "title": "   ", "text": "Skipped" },
        { "title": "Missing Text" },
        { "name": "Retired Key", "text": "Skipped" }
    ]));
    assert_eq!(imported.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Email", "Multiline 雪", "Blank Keyword"]);
    assert_eq!((imported[0].keyword.as_deref(), imported[2].keyword.as_deref()), (Some("!email"), None));
    assert!(imported.iter().all(|s| s.is_enabled && !s.shows_confirmation));
    assert!(from_raycast(&json!({ "snippets": [] })).is_empty());
}

fn ask(name: &str, options: &[&str]) -> Missing {
    Missing { name: name.into(), options: options.iter().map(|o| o.to_string()).collect() }
}

#[test]
fn a_form_of_choices_stays_within_them() {
    let mut form = Form::new(vec![ask("Argument", &["personal@x.dev", "company@x.dev", "third@x.dev"])]);
    assert_eq!(form.values(), values(&[("Argument", "personal@x.dev")]));
    assert!(form.asks_only_for_choices() && !form.shows_names() && form.focused.is_none());
    form.move_choice(0, -1);
    assert_eq!(form.choices, [0]);
    form.move_choice(0, 1);
    assert_eq!(form.values()["Argument"], "company@x.dev");
    form.move_choice(0, 5);
    assert_eq!(form.choices, [2]);
    let mut twins = Form::new(vec![ask("Tone", &["same", "other", "same"])]);
    twins.move_choice(0, 2);
    assert!(twins.choices == [2] && twins.shows_names());
}

#[test]
fn a_mixed_form_reads_text_and_choices_and_wraps_its_focus() {
    let mut form = Form::new(vec![ask("Tone", &["happy", "sad"]), ask("Recipient", &[]), ask("Sign-off", &["Best", "Cheers"])]);
    form.texts[1] = "Sam".into();
    form.choices[2] = 1;
    assert_eq!(form.values(), values(&[("Tone", "happy"), ("Recipient", "Sam"), ("Sign-off", "Cheers")]));
    assert!(!form.asks_only_for_choices());
    form.move_choice(1, 1);
    assert_eq!(form.choices, [0, 0, 1]);
    form.move_focus(false);
    assert_eq!(form.focused, Some(0));
    (0..3).for_each(|_| form.move_focus(false));
    assert_eq!(form.focused, Some(0));
    form.move_focus(true);
    assert_eq!(form.focused, Some(2));
    assert_eq!(Form::new(vec![ask("Recipient", &[])]).values(), values(&[("Recipient", "")]));
}
