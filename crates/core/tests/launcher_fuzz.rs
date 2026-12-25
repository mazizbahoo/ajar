//! Ported from Tinycast's `FuzzTests`: same inputs, same expected results.

use ajar_core::launcher::fuzzy::{match_str, Candidate};
use ajar_core::launcher::matching::{match_text, Outcome, SearchSensitivity, SearchText};
use ajar_core::launcher::order::{by_usage, ranked, CategoryQuery, OrderQuery, Signals};
use ajar_core::launcher::ranking::{anchor_for, normalize, usage_of, LauncherUsage, LauncherVisit};
use ajar_core::launcher::suggestions::{select, Traits, LIMIT};
use ajar_core::launcher::{EntryNaming, SearchProfile, Tier};

const NOW: f64 = 2_000_000_000.0;

#[derive(Clone)]
struct Entry {
    naming: EntryNaming,
    profile: SearchProfile,
    signals: Signals,
}

fn e(name: &str) -> Entry {
    let naming = EntryNaming::new(name);
    let profile = naming.profile();
    let signals = Signals { priority: 3, title: name.into(), ..Default::default() };
    Entry { naming, profile, signals }
}

impl Entry {
    fn rebuilt(mut self) -> Self {
        self.profile = self.naming.profile();
        self
    }
    fn alt(mut self, names: &[&str]) -> Self {
        self.naming.alternate_titles = names.iter().map(|s| s.to_string()).collect();
        self.rebuilt()
    }
    fn sub(mut self, text: &str) -> Self {
        self.naming.subtitle = Some(text.into());
        self.rebuilt()
    }
    fn kw(mut self, names: &[&str]) -> Self {
        self.naming.keywords = names.iter().map(|s| s.to_string()).collect();
        self.rebuilt()
    }
    fn alias(mut self, alias: &str) -> Self {
        self.signals.alias = Some(SearchText::new(alias, false));
        self
    }
    fn used(mut self, frecency: f64, terms: &[&str]) -> Self {
        let search_terms = terms.iter().map(|s| s.to_string()).collect();
        self.signals.usage = LauncherUsage { frecency, search_terms };
        self
    }
    fn pri(mut self, priority: i32) -> Self {
        self.signals.priority = priority;
        self
    }
    fn boost(mut self, terms: &'static [&'static str]) -> Self {
        self.signals.boosted_terms = terms;
        self
    }
}

fn rank(query: &str, entries: &[Entry]) -> Vec<String> {
    ranked(
        entries,
        &OrderQuery::new(query),
        SearchSensitivity::High,
        200,
        |e| &e.profile,
        |e| e.signals.clone(),
    )
    .into_iter()
    .map(|i| entries[i].signals.title.clone())
    .collect()
}

fn text_match(query: &str, title: &str) -> Option<Outcome> {
    match_text(&SearchText::new(query, true), &SearchText::new(title, true))
}

#[test]
fn the_alignment_produces_the_pinned_score() {
    for (query, title, expected) in [
        ("s", "Safari", 4), ("s", "Clipboard History", 2), ("sa", "Safari", 6), ("sa", "Slack", 5),
        ("vsc", "Visual Studio Code", 8), ("gc", "Google Chrome", 6), ("ss", "System Settings", 6),
        ("settings", "System Settings", 17), ("settings", "Tinycast Settings", 17),
        ("sett", "System Settings", 9), ("chrome", "Google Chrome", 13),
        ("chrome", "Chrome Remote Desktop", 14), ("olu", "Set Volume", 6), ("code", "Xcode", 8),
        ("code", "Visual Studio Code", 9), ("sfr", "Safari", 6), ("notes", "Search Notes", 11),
        ("google chrome", "Google-Chrome", 28), ("vs code", "Visual Studio Code", 16),
        ("p", "TablePlus", 3), ("p", "1Password", 3), ("e", "HTMLEditor", 3),
        ("l", "HTMLEditor", 2), ("s", "CaféStack", 2),
    ] {
        match text_match(query, title) {
            Some(Outcome::Scored { score, .. }) => assert_eq!(score, expected, "{query} in {title}"),
            other => panic!("{query} in {title}: {other:?}"),
        }
    }
}

#[test]
fn alignment_distinguishes_exact_names_missing_letters_and_separators() {
    assert_eq!(text_match("brew", "Brew"), Some(Outcome::Exact));
    assert_eq!(text_match("微信", "微信"), Some(Outcome::Exact));
    assert_eq!(text_match("xyz", "Safari"), None);
    assert_eq!(text_match("safarix", "Safari"), None);
    assert_eq!(text_match("", "Safari"), None);
    assert_eq!(text_match("vs-code", "vscode"), Some(Outcome::Scored { score: 14, skipped: 1 }));
    assert_eq!(text_match("a--", "a---"), Some(Outcome::Scored { score: 8, skipped: 0 }));
}

#[test]
fn joining_search_text_preserves_camel_case_word_starts() {
    let joined = SearchText::new("Search", true).joined(&SearchText::new("OrbStack", true));
    assert_eq!(joined.humps, vec![10]);
}

#[test]
fn sensitivity_filters_the_alignment() {
    use SearchSensitivity::{High, Low, Medium};
    for (query, title, level, accepted) in [
        ("olu", "Set Volume", High, false), ("olu", "Set Volume", Medium, true),
        ("code", "Xcode", High, false), ("code", "Xcode", Medium, true),
        ("pec", "Accessibility Inspector", SearchSensitivity::default(), true),
        ("vsc", "Visual Studio Code", High, true), ("chrome", "Google Chrome", High, true),
        ("stack", "OrbStack", High, true), ("password", "1Password", High, true),
        ("edit", "BBEdit", High, true), ("s", "Clipboard History", Medium, false),
        ("s", "Clipboard History", Low, true), ("sfr", "Safari", Low, true),
        ("wx", "微信", High, true), ("weixin", "微信", High, true),
    ] {
        let length = SearchText::new(query, true).units.len();
        let result = text_match(query, title).is_some_and(|o| level.accepts(o, length));
        assert_eq!(result, accepted, "{query} in {title} at {level:?}");
    }
    assert!(High.accepts(Outcome::Exact, 99));
}

#[test]
fn search_text_folds_and_romanizes_names() {
    for (name, expected) in [
        ("微信", "wei xin"), ("网易云音乐", "wang yi yun yin le"), ("Safari浏览器", "safari liu lan qi"),
        ("Телеграм", "telegram"), ("メモ帳", "memo"), ("Café Noir", "cafe noir"), ("ｃａｆｅ", "cafe"),
        ("Visual Studio Code", "visual studio code"), ("\u{200E}Safari", "safari"),
        ("Ελληνικά", "ellinika"),
    ] {
        assert_eq!(SearchText::new(name, true).string(), expected);
    }
}

#[test]
fn profile_drops_repeated_names_and_placeholders_and_keeps_alternate_scripts() {
    let settings = e("System Settings")
        .alt(&["System Settings", "系统设置"])
        .kw(&["ALTERNATE_NAME_1", "System Settings", "Preferences"])
        .profile;
    assert_eq!(settings.alternate_titles.len(), 1);
    assert_eq!(settings.alternate_titles[0].string(), "系统设置");
    let keywords: Vec<_> = settings.keywords.iter().map(SearchText::string).collect();
    assert_eq!(keywords, ["preferences"]);
}

#[test]
fn a_distinct_subtitle_is_searchable_in_both_orders() {
    let command = e("Search").sub("Brew").profile;
    assert_eq!(command.subtitle.unwrap().string(), "brew");
    let keywords: Vec<_> = command.keywords.iter().map(SearchText::string).collect();
    assert_eq!(keywords, ["search brew", "brew search"]);
    assert!(e("Zed").sub("zed").profile.subtitle.is_none());
    assert!(SearchProfile::default().title.is_empty());
}

#[test]
fn aliases_and_subtitles_have_their_own_ranking_signals() {
    assert_eq!(rank("fig", &[e("Fig"), e("Figma").alias("fig")])[0], "Figma");
    assert_eq!(rank("brew", &[e("Brewer"), e("Search").sub("Brew")])[0], "Search");
    assert_eq!(rank("sp", &[e("Spotify"), e("Arc").alias("spaces")])[0], "Arc");
    assert_eq!(rank("ma", &[e("Search").sub("Maps"), e("Maps")])[0], "Maps");
}

#[test]
fn a_later_alias_word_helps_only_when_its_score_is_strong_enough() {
    let appearance = e("Toggle System Appearance").alias("toggle light / dark");
    assert_eq!(rank("dark", &[e("Safari"), appearance.clone()]), ["Toggle System Appearance"]);
    assert_eq!(rank("dark", &[appearance, e("Darkroom")]), ["Darkroom", "Toggle System Appearance"]);
    assert!(rank("term", &[e("Ghostty").alias("myterm")]).is_empty());
}

#[test]
fn boosts_and_learned_terms_compete_with_the_name() {
    assert_eq!(rank("chat", &[e("ChatGPT"), e("AI Chat").boost(&["ai", "chat"])])[0], "AI Chat");
    let used = [e("ChatGPT").used(300., &[]), e("AI Chat").used(101., &[]).boost(&["chat"])];
    assert_eq!(rank("chat", &used)[0], "ChatGPT");
    assert_eq!(rank("notes", &[e("Search Notes").used(900., &["notes"]), e("Notes")])[0], "Notes");
    assert_eq!(rank("not", &[e("Not"), e("Notes").used(200., &["not"])])[0], "Notes");
    assert_eq!(rank("sa", &[e("Safari"), e("Slack").used(150., &["sa"])])[0], "Slack");
    let s = [e("Slack").used(400., &[]), e("Safari").used(101., &["safari"])];
    assert_eq!(rank("s", &s)[0], "Safari");
    let cal = |term: &'static str| {
        [e("Calendar"), e("Fantastical").kw(&["calendar"]).used(150., &[term])]
    };
    assert_eq!(rank("cale", &cal("cal"))[0], "Fantastical");
    assert_eq!(rank("cale", &cal("ca"))[0], "Calendar");
}

#[test]
fn alignment_frecency_and_kind_break_ties_in_order() {
    let chrome = [e("Google Chrome").used(800., &[]), e("Chrome Remote Desktop")];
    assert_eq!(rank("chrome", &chrome)[0], "Chrome Remote Desktop");
    assert_eq!(rank("s", &[e("Safari"), e("Slack").used(200., &[])])[0], "Slack");
    assert_eq!(rank("ap", &[e("AirPort Utility"), e("App Store")])[0], "App Store");
    assert_eq!(rank("dev", &[e("Desk View").pri(4), e("Device Hub").pri(1)])[0], "Device Hub");
    let ap = [e("App Store"), e("AirPort Utility").used(200., &[])];
    assert_eq!(rank("ap", &ap)[0], "AirPort Utility");
    let settings = [e("Tinycast Settings").pri(3), e("System Settings").pri(4)];
    assert_eq!(rank("settings", &settings)[0], "System Settings");
}

#[test]
fn names_and_alternate_titles_rank_while_keywords_only_find() {
    assert_eq!(rank("item", &[e("Item 10"), e("Item 2")]), ["Item 2", "Item 10"]);
    let ical = [e("Calendar").kw(&["iCal"]), e("iCal Import")];
    assert_eq!(rank("ical", &ical), ["iCal Import", "Calendar"]);
    let sys = [e("Utility").kw(&["sysadmin"]), e("系统设置").alt(&["System Settings"])];
    assert_eq!(rank("sys", &sys), ["系统设置", "Utility"]);
}

#[test]
fn browse_order_prefers_usage_then_alias_then_kind_then_title() {
    let entries = [e("Zed"), e("Arc").alias("a"), e("Maps").used(300., &[]), e("Mail").pri(4)];
    let order: Vec<_> = by_usage(&entries, |e| e.signals.clone())
        .into_iter()
        .map(|i| entries[i].signals.title.as_str())
        .collect();
    assert_eq!(order, ["Maps", "Arc", "Mail", "Zed"]);
}

fn category_matches(query: &str) -> Vec<String> {
    let category = CategoryQuery::new(query);
    ["Window Management", "Window Command", "Window Layouts", "Window Layout"]
        .into_iter()
        .map(Candidate::new)
        .filter(|c| category.matches(c))
        .map(|c| c.text)
        .collect()
}

#[test]
fn category_queries_expand_by_word_prefix() {
    for query in ["win", "window", "WINDOW", "ｗｉｎｄｏｗ", "wíndow", " \twindow\n"] {
        assert_eq!(category_matches(query).len(), 4, "{query}");
    }
    for (query, expected) in [
        ("window man", vec!["window management"]), ("window \t\n man", vec!["window management"]),
        ("manage", vec!["window management"]), ("window com", vec!["window command"]),
        ("lay", vec!["window layouts", "window layout"]),
    ] {
        assert_eq!(category_matches(query), expected);
    }
    for query in ["", " \t\n", "w", "wi", "ind", "wnd", "windowx", "window manager"] {
        assert!(category_matches(query).is_empty(), "{query}");
    }
    assert!(CategoryQuery::new("AI").matches(&Candidate::new("AI")));
    assert_eq!(CategoryQuery::new(" \nＳＹＳＴＥＭ\tSettings ").name, "system settings");
}

fn launcher_index() -> Vec<Entry> {
    let mut all: Vec<Entry> = [
        "Screen Sharing", "Calculator", "Xcode", "Google Chrome", "AirPort Utility", "Notes",
        "微信", "网易云音乐", "Телеграм", "Café Noir",
    ]
    .into_iter()
    .map(|n| e(n).pri(4))
    .collect();
    all.extend([
        e("Safari").alt(&["浏览器"]).pri(4),
        e("Slack").alt(&["Work Chat"]).pri(4),
        e("System Settings").alt(&["System Preferences", "Preferences", "Settings"]).pri(4),
        e("Calendar").alt(&["iCal"]).pri(4),
        e("Contacts").alt(&["Address Book"]).pri(4),
        e("Visual Studio Code").kw(&["Code"]).pri(4),
        e("Game Center").pri(1), e("Sound").pri(1), e("Tinycast Settings"), e("Calculator History"),
        e("AI Chat").boost(&["ai", "chat"]), e("Search Files"), e("Switch Windows"),
        e("Search Notes"), e("Show Notes"), e("Set Volume"), e("Search").sub("Brew"),
        e("Upgrade").sub("Brew"), e("Signature Block").alt(&["sig"]),
    ]);
    all
}

#[test]
fn dense_index() {
    let index = launcher_index();
    for (query, expected) in [
        ("settings", "System Settings"), ("sett", "System Settings"),
        ("preferences", "System Settings"), ("ical", "Calendar"), ("address book", "Contacts"),
        ("work chat", "Slack"), ("vsc", "Visual Studio Code"), ("code", "Visual Studio Code"),
        ("gc", "Google Chrome"), ("calcu", "Calculator"), ("ai", "AI Chat"), ("notes", "Notes"),
        ("cafe", "Café Noir"), ("ｃａｆｅ", "Café Noir"), ("微信", "微信"), ("weixin", "微信"),
        ("wx", "微信"), ("wyyyl", "网易云音乐"), ("telegram", "Телеграм"), ("sig", "Signature Block"),
        ("brew", "Search"), ("window", "Switch Windows"),
    ] {
        assert_eq!(rank(query, &index).first().map(String::as_str), Some(expected), "{query}");
    }
    assert!(!rank("ll", &index).contains(&"Safari".to_string()));
    assert!(!rank("olu", &index).contains(&"Set Volume".to_string()));
}

#[test]
fn a_recent_pick_learns_the_typed_query_and_shorter_prefixes() {
    for (query, visited, typed, days_ago, expected) in [
        ("sa", "Slack", "sa", 0.0, "Slack"), ("s", "Slack", "sa", 0.0, "Slack"),
        ("sa", "Slack", "sa", 18.0, "Safari"), ("ss", "System Settings", "ss", 0.0, "System Settings"),
        ("c", "Contacts", "", 0.0, "Contacts"),
    ] {
        let at = NOW - days_ago * 86_400.0;
        let search_terms = if typed.is_empty() { vec![] } else { vec![normalize(typed)] };
        let visit = LauncherVisit { anchor: anchor_for(1.0, at), opened_at: at, search_terms };
        let mut entries = launcher_index();
        let entry = entries.iter_mut().find(|e| e.signals.title == visited).unwrap();
        entry.signals.usage = usage_of(Some(&visit), NOW);
        assert_eq!(rank(query, &entries)[0], expected, "{query}");
    }
}

fn s(title: &str) -> Traits {
    Traits { signals: e(title).signals, ..Default::default() }
}

fn defaults() -> Vec<Traits> {
    [
        ("Search Files", 70), ("Clipboard History", 80), ("My Schedule", 60),
        ("Search Emoji & Symbols", 50), ("Create Snippet", 30),
    ]
    .into_iter()
    .map(|(t, p)| Traits { priority: Some(p), ..s(t) })
    .collect()
}

fn used(title: &str, frecency: f64) -> Traits {
    Traits { signals: e(title).used(frecency, &[]).signals, ..Default::default() }
}

fn suggested(all: &[Traits]) -> Vec<String> {
    select(all, NOW).into_iter().map(|i| all[i].signals.title.clone()).collect()
}

#[test]
fn defaults_fill_suggestions_by_priority_after_frequently_used_apps() {
    assert_eq!(
        suggested(&defaults()),
        ["Clipboard History", "Search Files", "My Schedule", "Search Emoji & Symbols", "Create Snippet"]
    );
    let mut all = vec![used("Safari", 40.), used("Slack", 300.)];
    all.extend(defaults());
    assert_eq!(suggested(&all)[..3], ["Slack", "Safari", "Clipboard History"]);
}

#[test]
fn suggestions_are_capped_and_exclude_shortcuts_and_already_aliased_defaults() {
    let mut all: Vec<_> = (1..=8).map(|i| used(&format!("App {i}"), 100. + i as f64)).collect();
    all.extend(defaults());
    assert_eq!(suggested(&all).len(), LIMIT);
    let mut bound = vec![Traits { has_hot_key: true, ..used("Slack", 300.) }];
    bound.extend(defaults());
    assert!(!suggested(&bound).contains(&"Slack".to_string()));
    let aliased = Traits {
        signals: e("Clipboard History").alias("cb").signals,
        priority: Some(80),
        ..Default::default()
    };
    assert!(suggested(&[aliased]).is_empty());
}

#[test]
fn the_fresh_install_slots_come_before_frequently_used_apps() {
    let fresh = |t: &str, m: f64| Traits { installed_at: Some(NOW - m * 60.), ..s(t) };
    let all = vec![
        fresh("New One", 1.), fresh("New Two", 2.), fresh("New Three", 3.), fresh("Old", 30.),
        used("Safari", 40.), used("Slack", 300.),
    ];
    assert_eq!(suggested(&all), ["New One", "New Three", "Slack", "Safari"]);
}

#[test]
fn the_shared_matcher_classifies_each_alignment() {
    for (query, title, tier) in [
        ("chess", "Chess", Tier::Exact), ("che", "Chess", Tier::Prefix),
        ("chr", "Google Chrome", Tier::WordStart), ("hes", "Chess", Tier::Substring),
        ("css", "Chess", Tier::Subsequence),
    ] {
        assert_eq!(match_str(query, title).unwrap().tier, tier);
    }
}

#[test]
fn extending_a_query_narrows_matches_and_keeps_scores_bounded() {
    for title in [
        "Safari", "System Settings", "Visual Studio Code", "Google Chrome", "Clipboard History",
        "Search Emoji & Symbols", "Tinycast Settings", "Activity Monitor", "Wi-Fi", "Date & Time",
        "Move to Next Display", "1Password 7", "Set Volume to 25%", "微信", "Телеграм",
    ] {
        let lowered = title.to_lowercase();
        let initials: String =
            title.split(' ').filter_map(|w| w.chars().next()).collect::<String>().to_lowercase();
        for query in [lowered.as_str(), initials.as_str(), "qz", "saf", "vs-code"] {
            let mut missed = false;
            let chars: Vec<char> = query.chars().collect();
            for length in 1..=chars.len() {
                let prefix: String = chars[..length].iter().collect();
                let result = text_match(&prefix, title);
                if prefix == lowered {
                    assert_eq!(result, Some(Outcome::Exact));
                }
                if missed {
                    assert_eq!(result, None, "{prefix}");
                }
                if let Some(Outcome::Scored { score, .. }) = result {
                    let units = SearchText::new(&prefix, true).units.len() as i64;
                    assert!((1..=4 + 3 * (units - 1)).contains(&score), "{prefix}");
                }
                missed = result.is_none();
            }
        }
    }
}
