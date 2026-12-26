//! The original's MenuSearchTests. Its shortcuts arrive as macOS' bits, ours as the text of a Windows menu.
use ajar_core::launcher::fuzzy::{FuzzyQuery, SearchRelevance};
use ajar_core::menu_search::*;

fn item(title: &str, parents: &[&str]) -> Item {
    Item::new(title, &parents.iter().map(|p| p.to_string()).collect::<Vec<_>>(), vec![])
}
fn leaf(title: &str) -> Node {
    Node { title: title.into(), ..Default::default() }
}
fn leaves(stem: &str, count: usize) -> Vec<Node> {
    (0..count).map(|i| leaf(&format!("{stem} {i}"))).collect()
}
fn branch(title: &str, children: Vec<Node>) -> Node {
    Node { children, ..leaf(title) }
}
fn all(roots: &[Node]) -> Vec<Item> {
    collect(roots, || false)
}
fn paths(items: &[Item]) -> Vec<String> {
    items.iter().map(Item::display_path).collect()
}
fn ranked(items: &[Item], query: &str) -> Vec<String> {
    rank(items, query).into_iter().map(|i| items[i].title.clone()).collect()
}

#[test]
fn only_enabled_visible_pressable_named_leaves_are_eligible() {
    let cases = [
        ("Export", true, false, false, true, true), ("Export", false, false, false, true, false),
        ("Export", true, true, false, true, false), ("Export", true, false, true, true, false),
        ("Export", true, false, false, false, false), ("", true, false, false, true, false),
        ("   ", true, false, false, true, false),
    ];
    for (title, is_enabled, is_hidden, is_separator, can_press, expected) in cases {
        let n = Node { is_enabled, is_hidden, is_separator, can_press, ..leaf(title) };
        assert_eq!(Item::is_eligible(&n), expected);
    }
}
#[test]
fn paths_separate_grouping_from_searching_and_disambiguate_identity() {
    let pdf = item("PDF", &["File", "Export as"]);
    assert_eq!(pdf.display_path(), "File → Export as → PDF");
    assert_ne!(pdf.id, item("PDF", &["Edit"]).id);
    assert_eq!((pdf.menu(), &*pdf.menu_path(), &*pdf.submenu_path()), ("File", "File → Export as", "Export as"));
    assert_eq!(item("About", &[]).display_path(), "About");
    assert!(item("About", &["Apple"]).submenu_path().is_empty());
}
#[test]
fn title_matches_fuzzily_and_parent_path_matches_literally() {
    let pdf = item("PDF", &["File", "Export as"]);
    for (query, expected) in [("pd", true), ("exp", true), ("fxa", false)] {
        assert_eq!(SearchRelevance::quality(&FuzzyQuery::new(query), &pdf.aliases()).is_some(), expected, "{query}");
    }
}
#[test]
fn a_title_hit_outranks_a_path_only_hit() {
    let (title, path) = (item("Export", &["File"]), item("PDF", &["File", "Export as"]));
    let quality = |i: &Item| SearchRelevance::quality(&FuzzyQuery::new("export"), &i.aliases()).unwrap();
    assert!(quality(&title) > quality(&path));
    assert_eq!(ranked(&[path, item("Export Panel", &["View"])], "export"), ["Export Panel", "PDF"]);
}
#[test]
fn a_label_is_a_title_and_its_shortcut() {
    let cases: [(&str, &str, &[&str]); 12] = [
        ("&Save\tCtrl+S", "Save", &["Ctrl", "S"]),
        ("Save &As...\tCtrl+Shift+S", "Save As...", &["Ctrl", "Shift", "S"]),
        ("E&xit", "Exit", &[]),
        ("Find && &Replace\tctrl+h", "Find & Replace", &["Ctrl", "H"]),
        ("Zoom In\tCtrl++", "Zoom In", &["Ctrl", "+"]),
        ("Plus\t+", "Plus", &["+"]),
        ("Close\tAlt+F4", "Close", &["Alt", "F4"]),
        ("Undo\tAlt+Backspace", "Undo", &["Alt", "⌫"]),
        ("Rename\t F2 ", "Rename", &["F2"]),
        ("Speichern\tStrg+S", "Speichern", &["Strg", "S"]),
        ("Move Up\tCtrl+Shift+Up", "Move Up", &["Ctrl", "Shift", "↑"]),
        ("Odd&", "Odd", &[]),
    ];
    for (text, title, caps) in cases {
        let caps: Vec<String> = caps.iter().map(|c| c.to_string()).collect();
        assert_eq!(read_label(text), (title.to_owned(), caps), "{text}");
    }
}
#[test]
fn exact_and_prefix_titles_lead_even_with_reversed_terms_in_the_results() {
    let all = ["Report Annual", "My Annual Report", "Annual Report", "Annual Reporting Notes"].map(|t| item(t, &["File"]));
    assert_eq!(ranked(&all, "annual report"), ["Annual Report", "Annual Reporting Notes", "My Annual Report", "Report Annual"]);
    assert!(rank(&all, "   ").is_empty());
}
#[test]
fn equal_titles_break_ties_by_path() {
    let all = ["Format", "Edit"].map(|p| item("Copy", &[p]));
    assert_eq!(rank(&all, "copy"), [1, 0]);
}
#[test]
fn ranking_caps_the_number_of_published_rows() {
    let all: Vec<Item> = (0..205).map(|i| item(&format!("Report {i}"), &["File"])).collect();
    assert_eq!(rank(&all, "report").len(), RESULT_LIMIT);
}
#[test]
fn collection_walks_every_eligible_leaf_and_skips_collapsed_submenus() {
    let file = branch("File", vec![
        leaf("New"),
        Node { is_enabled: false, ..leaf("Open…") },
        branch("Export as", vec![leaf("PDF"), Node { is_hidden: true, ..leaf("Hidden Draft") }]),
        Node { has_submenu: true, ..leaf("Recent") },
        Node { is_separator: true, ..leaf("") },
        Node { can_press: false, ..leaf("Reload") },
    ]);
    let items = all(&[branch("", vec![file, branch("Edit", vec![leaf("Copy")])])]);
    assert_eq!(paths(&items), ["File → New", "File → Export as → PDF", "Edit → Copy"]);
    assert!(items.iter().all(|i| i.keycaps.is_empty()));
}
#[test]
fn collection_enforces_the_depth_budget() {
    for (depth, expected) in [(10, 1), (25, 0)] {
        let menu = (1..=depth).rev().fold(leaf("Deep"), |child, level| branch(&format!("Level {level}"), vec![child]));
        assert_eq!(all(&[branch("", vec![menu])]).len(), expected);
    }
}
#[test]
fn the_global_budget_keeps_only_the_preorder_prefix() {
    let menus = (0..25).map(|m| branch(&format!("Menu {m}"), leaves("Item", 200))).collect();
    let items = all(&[branch("", menus)]);
    assert_eq!(items.len(), ITEM_LIMIT);
    assert_eq!(items[0].display_path(), "Menu 0 → Item 0");
    assert_eq!(items[ITEM_LIMIT - 1].display_path(), "Menu 19 → Item 199");
}
#[test]
fn a_single_submenu_has_its_own_preorder_budget() {
    let items = all(&[branch("", vec![branch("History", leaves("Item", 500))])]);
    assert_eq!((items.len(), &*items[0].title, &*items[199].title), (PER_SUBMENU_LIMIT, "Item 0", "Item 199"));
}
#[test]
fn a_nested_submenu_keeps_independent_capacity() {
    let with_more = |mut children: Vec<Node>, more: Vec<Node>| {
        children.push(branch("More", more));
        all(&[branch("", vec![branch("File", children)])])
    };
    assert_eq!(with_more(leaves("File", 150), leaves("Deep", 150)).len(), 300);
    let items = with_more(leaves("Item", 250), vec![leaf("Extra A"), leaf("Extra B")]);
    assert_eq!((items.len(), &*items.last().unwrap().title), (PER_SUBMENU_LIMIT + 2, "Extra B"));
}
#[test]
fn cancellation_always_returns_a_preorder_prefix() {
    for (nested, budget) in [(false, 5), (true, 9)] {
        let nodes = if nested { vec![branch("A", leaves("A", 5)), branch("B", leaves("B", 5))] } else { leaves("Item", 10) };
        let bar = [branch("", nodes)];
        let full = all(&bar);
        let mut visits = 0;
        let partial = collect(&bar, || {
            visits += 1;
            visits > budget
        });
        assert!(!partial.is_empty() && partial.len() < full.len());
        assert_eq!(partial, full[..partial.len()]);
    }
}
#[test]
fn duplicate_paths_collapse_while_different_parents_stay() {
    let menu = |title: &str| branch(title, vec![leaf("Eject")]);
    let items = all(&[branch("", vec![menu("File"), menu("Special"), menu("File")])]);
    assert_eq!(paths(&items), ["File → Eject", "Special → Eject"]);
}
#[test]
fn hiding_the_window_menu_removes_only_the_first_root() {
    let bar = [branch("Window", vec![leaf("Close")]), branch("File", vec![leaf("New")])];
    let titles = |roots: &[Node]| all(roots).into_iter().map(|i| i.title).collect::<Vec<_>>();
    assert_eq!(titles(&bar), ["Close", "New"]);
    assert_eq!(titles(without_window_menu(&bar)), ["New"]);
    assert!(without_window_menu(&[]).is_empty());
}
#[test]
fn self_and_exclusion_take_precedence_when_classifying_a_target() {
    let cases = [
        (Some("TextEdit"), false, true, false, Target::Searchable("TextEdit".into())),
        (Some("Ajar"), true, false, false, Target::Ourselves),
        (Some("Helper"), false, false, false, Target::Menuless("Helper".into())),
        (None, false, true, false, Target::Nothing),
        (Some("Passwords"), false, true, true, Target::Excluded("Passwords".into())),
        (Some("Helper"), false, false, true, Target::Excluded("Helper".into())),
        (Some("Ajar"), true, true, true, Target::Ourselves),
    ];
    for (name, is_self, has_bar, excluded, expected) in cases {
        assert_eq!(Target::classify(name, is_self, has_bar, excluded), expected);
    }
}
