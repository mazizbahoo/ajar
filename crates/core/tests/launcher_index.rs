//! Stores, fallbacks and the launcher's order. Fallback, favorites and compact-bar cases are the original's.
use ajar_core::launcher::commands::CommandId;
use ajar_core::launcher::index::Context;
use ajar_core::launcher::ranking::LauncherRankingStore;
use ajar_core::launcher::stores::favorite_digit;
use ajar_core::launcher::*;
use ajar_core::settings::{Defaults, Key, SettingsTab, SETTINGS_SECTIONS};

const NOW: f64 = 1_790_000_000.0;

fn app(name: &str) -> AppEntry {
    AppEntry::new(format!("app:{name}"), name, Kind::Application, Icon::symbol("app"))
}
fn index() -> AppIndex {
    let mut ix = AppIndex::default();
    ix.set(Kind::Application, ["Calculator", "Calendar", "Notepad", "Paint", "Terminal"].map(app).into());
    ix.set(Kind::Command, CommandId::ALL.iter().map(|c| AppEntry::command(*c)).collect());
    ix
}
fn names(r: &Results) -> Vec<&str> {
    r.entries.iter().map(|e| e.name.as_str()).collect()
}
fn run(ix: &AppIndex, d: &Defaults, rank: &LauncherRankingStore, q: &str) -> Results {
    ix.ordered(q, &Context { defaults: d, ranking: rank, now: NOW, has_hot_key: &|_| false })
}

#[test]
fn every_default_parses_and_every_key_round_trips() {
    for k in Key::ALL {
        let _ = k.default();
        assert_eq!(Key::from_raw(k.raw()), Some(*k));
    }
    let mut d = Defaults::default();
    assert!(d.bool(Key::CompactMode));
    d.set(Key::CompactMode, false);
    assert!(!Defaults::from_json(&d.to_json()).bool(Key::CompactMode));
    d.set_raw("compactMode", "nonsense".into());
    assert!(d.bool(Key::CompactMode), "a value of the wrong shape reads as the default");
    let listed: usize = SETTINGS_SECTIONS.iter().map(|s| s.1.len()).sum();
    assert_eq!(listed, SettingsTab::ALL.len());
}

#[test]
fn favorites_lead_then_the_rest_and_hidden_entries_vanish() {
    let (ix, rank, mut d) = (index(), LauncherRankingStore::new(Default::default(), NOW), Defaults::default());
    d.set(Key::LauncherShowsSuggestions, false);
    Favorites::toggle(&mut d, "app:Terminal");
    Favorites::toggle(&mut d, "app:Notepad");
    let r = run(&ix, &d, &rank, "");
    assert_eq!(r.favorites, 2);
    assert_eq!(&names(&r)[..3], ["Terminal", "Notepad", "Calculator"]);
    Favorites::exchange(&mut d, "app:Terminal", "app:Notepad");
    assert_eq!(&names(&run(&ix, &d, &rank, ""))[..2], ["Notepad", "Terminal"]);
    Visibility::set_item_visible(&mut d, "app:Notepad", false);
    let r = run(&ix, &d, &rank, "");
    assert_eq!(r.favorites, 1);
    assert!(!names(&r).contains(&"Notepad"));
    assert!(run(&ix, &d, &rank, "notepad").entries.iter().all(|e| e.name != "Notepad"));
    Visibility::set_kind_enabled(&mut d, Kind::Application, false);
    assert!(run(&ix, &d, &rank, "").entries.iter().all(|e| e.kind != Kind::Application));
}

#[test]
fn an_alias_wins_and_usage_breaks_ties() {
    let (ix, mut rank, mut d) = (index(), LauncherRankingStore::new(Default::default(), NOW), Defaults::default());
    Aliases::set(&mut d, "app:Paint", "cal");
    assert_eq!(names(&run(&ix, &d, &rank, "cal"))[0], "Paint");
    Aliases::set(&mut d, "app:Paint", "  ");
    assert_eq!(Aliases::get(&d, "app:Paint"), None);
    rank.visit("app:Calendar", Some("cal"), NOW);
    assert_eq!(names(&run(&ix, &d, &rank, "cal"))[0], "Calendar");
}

#[test]
fn a_category_name_lists_the_category() {
    let (ix, rank, d) = (index(), LauncherRankingStore::new(Default::default(), NOW), Defaults::default());
    let r = run(&ix, &d, &rank, "applications");
    assert!(r.entries.len() >= 5);
    assert!(r.entries.iter().filter(|e| e.kind == Kind::Application).count() == 5);
}

#[test]
fn five_thousand_entries_answer_well_inside_a_frame() {
    let mut ix = AppIndex::default();
    ix.set(Kind::Application, (0..5000).map(|i| app(&format!("Sample Program {i} Studio"))).collect());
    let (rank, d) = (LauncherRankingStore::new(Default::default(), NOW), Defaults::default());
    let start = std::time::Instant::now();
    for q in ["s", "sa", "sam", "samp", "stu 49", "prog", "zz"] {
        run(&ix, &d, &rank, q);
    }
    let each = start.elapsed().as_secs_f64() * 1000.0 / 7.0;
    println!("average keystroke over 5,000 entries: {each:.2} ms");
    if !cfg!(debug_assertions) {
        assert!(each < 16.0, "{each} ms");
    }
}

#[test]
fn fallback_identity_and_order() {
    let b = |x| Fallback::Builtin(x);
    let link = Fallback::Quicklink("ABCD-1".into());
    use BuiltinFallback::*;
    for f in BuiltinFallback::ALL {
        assert_eq!(b(f).id(), f.command().raw());
    }
    assert_eq!(link.id(), "quicklink:abcd-1");
    let (ai, files, shell) = (b(QuickAi), b(SearchFiles), b(RunShellCommand));
    let unknown = vec![CommandId::About.raw().to_owned(), "banana".into(), "abcd-1".into()];
    assert_eq!(Fallback::ordered(&[files.clone(), link.clone()], &unknown), [files.clone(), link.clone()]);
    let with = [unknown, vec![link.id()]].concat();
    assert_eq!(Fallback::ordered(&[files.clone(), link.clone()], &with), [link.clone(), files.clone()]);
    let all = [ai.clone(), files.clone(), shell.clone()];
    assert_eq!(Fallback::ordered(&all, &[]), all);
    assert_eq!(Fallback::ordered(&all, &[shell.id(), ai.id(), files.id()]), [shell, ai.clone(), files.clone()]);
    assert_eq!(Fallback::ordered(&[ai.clone(), link.clone(), files.clone()], &[files.id(), ai.id()]), [files.clone(), ai.clone(), link.clone()]);
    assert_eq!(Fallback::ordered(&[ai.clone(), files.clone()], &[link.id(), files.id(), ai.id()]), [files, ai.clone()]);
    assert!(Fallback::ordered(&[], &[ai.id()]).is_empty());
}

#[test]
fn the_fallback_header_elides_the_middle() {
    let url = "https://github.com/vgnshiyer/py-apple-books.git";
    assert_eq!(Fallback::section_title(url, 72), format!("Use “{url}” with…"));
    let b = "b".repeat(20);
    assert_eq!(Fallback::section_title(&b, 20), format!("Use “{b}” with…"));
    let t = Fallback::section_title(&"a".repeat(200), 20);
    assert!(t.ends_with("” with…") && t.contains("…a") && t.chars().count() <= 33);
}

#[test]
fn slots_and_the_compact_bar_list() {
    assert_eq!(favorite_digit(0), Some('1'));
    assert_eq!(favorite_digit(9), Some('0'));
    assert_eq!(favorite_digit(10), None);
    let parse = |ids: &[&str]| CommandId::compact_bar_commands(&ids.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert_eq!(CommandId::COMPACT_BAR_OPTIONS.len(), 8);
    assert_eq!(parse(&[]), Some(vec![]));
    assert_eq!(parse(&["unknown"]), None);
    assert_eq!(parse(&[CommandId::Quit.raw()]), None);
    let files = CommandId::SearchFiles.raw();
    assert_eq!(parse(&[files, files]), None);
    let five: Vec<&str> = CommandId::COMPACT_BAR_OPTIONS[..5].iter().map(|c| c.raw()).collect();
    assert_eq!(parse(&five), None);
    let d = Defaults::default();
    let chosen = CommandId::compact_bar_commands(&d.list(Key::CompactBarCommands)).unwrap();
    use CommandId::*;
    assert_eq!(chosen, [ClipboardHistory, SearchEmoji, SearchFiles, SearchQuicklinks]);
}
