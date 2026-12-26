//! The original's cases for the files, titles and search of notes: NotesTests.

use ajar_core::notes::*;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

struct Files(TempDir);
impl Files {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn folder(&self) -> PathBuf {
        self.0.path().join("Notes")
    }
    fn repository(&self) -> Repository<'_> {
        let bin = self.0.path().join("Bin");
        fs::create_dir_all(&bin).unwrap();
        Repository::new(self.folder(), move |p: &Path| fs::rename(p, bin.join(p.file_name().unwrap())).map_err(|e| e.to_string()))
    }
}
fn find(files: &Repository, query: &str, limit: usize) -> Vec<String> {
    search(files, &SearchQuery::new(query), &files.list().unwrap(), limit).into_iter().map(|s| s.id).collect()
}

#[test]
fn an_existing_note_is_found_and_an_empty_folder_gets_none() {
    let f = Files::new();
    let r = f.repository();
    assert_eq!(r.open(None).unwrap(), (vec![], None));
    assert_eq!(fs::read_dir(f.folder()).unwrap().count(), 0);
    fs::write(f.folder().join("Floating Note.md"), "existing").unwrap();
    let (_, document) = r.open(None).unwrap();
    assert_eq!(document, Some(Document { id: "Floating Note.md".into(), source: "existing".into() }));
}
#[test]
fn names_are_claimed_past_case_and_accents() {
    let f = Files::new();
    let r = f.repository();
    let make = |title: &str| r.create(title, "").unwrap().id;
    assert_eq!([make("Untitled"), make("Untitled")], ["Untitled.md", "Untitled 2.md"]);
    assert_eq!([make("Plan"), make("plán")], ["Plan.md", "plán 2.md"]);
    assert_eq!(r.rename("Untitled 2.md", "Plan").unwrap(), "Plan 3.md");
    // Its own name is never in the way.
    assert_eq!(r.rename("Plan 3.md", "PLAN 3").unwrap(), "PLAN 3.md");
    assert_eq!(r.rename("PLAN 3.md", "Plán 3").unwrap(), "Plán 3.md");
    assert_eq!(r.rename("Plán 3.md", "Plán 3").unwrap(), "Plán 3.md");
    assert!(!r.list().unwrap().iter().any(|n| n.id == "Plan 3.md"));
}
#[test]
fn a_title_must_be_a_name_windows_can_keep() {
    let f = Files::new();
    let r = f.repository();
    for title in ["../escape", "a\\b", "C:x", "What?", "", " ", ".hidden", "con", "LPT1.txt", "a\nb"] {
        assert_eq!(r.create(title, ""), Err(Failure::InvalidTitle(title.into())), "{title}");
    }
    assert_eq!(r.create(" Console.MD ", "").unwrap().id, "Console.md");
    assert_eq!(Failure::InvalidTitle("a/b".into()).to_string(), "“a/b” can't be used as a note title.");
}
#[test]
fn the_text_is_kept_to_the_letter_over_what_others_wrote() {
    let f = Files::new();
    let r = f.repository();
    let id = r.create("Untitled", "Call Sam ☎️\n").unwrap().id;
    assert_eq!(r.load(&id).unwrap().source, "Call Sam ☎️\n");
    let source = "# Heading\r\n\nLiteral **Markdown** and café snow\n";
    for _ in 0..2 {
        r.save(&id, source).unwrap();
        assert_eq!(r.load(&id).unwrap().source, source);
        fs::write(f.folder().join(&id), "external").unwrap();
    }
    fs::write(f.folder().join(&id), [0xff]).unwrap();
    assert_eq!(r.load(&id), Err(Failure::Unreadable(f.folder().join(&id))));
    assert_eq!(fs::read_dir(f.folder()).unwrap().count(), 1);
}
#[test]
fn a_note_goes_to_the_recycle_bin() {
    let f = Files::new();
    let r = f.repository();
    let id = r.create("Plan", "").unwrap().id;
    r.recycle(&id).unwrap();
    assert!(f.0.path().join("Bin").join(id).exists() && r.list().unwrap().is_empty());
}
#[test]
fn hidden_files_folders_and_other_kinds_are_no_notes() {
    let f = Files::new();
    let r = f.repository();
    r.create("Plan", "").unwrap();
    fs::create_dir(f.folder().join("Folder.md")).unwrap();
    for name in [".Draft.md", "Plan.txt"] {
        fs::write(f.folder().join(name), "").unwrap();
    }
    assert_eq!(r.list().unwrap().len(), 1);
    for id in ["../outside.md", "Plan.txt"] {
        assert_eq!(r.load(id), Err(Failure::InvalidLocation(f.folder().join(id))));
    }
}
#[cfg(unix)]
#[test]
fn a_link_out_of_the_folder_is_neither_listed_nor_read() {
    let f = Files::new();
    let r = f.repository();
    r.list().unwrap();
    let outside = f.0.path().join("outside.md");
    fs::write(&outside, "outside").unwrap();
    std::os::unix::fs::symlink(&outside, f.folder().join("Linked.md")).unwrap();
    assert_eq!(r.load("Linked.md"), Err(Failure::InvalidLocation(f.folder().join("Linked.md"))));
    assert_eq!(r.list().unwrap(), []);
}
#[test]
fn titles_come_before_text_in_a_search() {
    let f = Files::new();
    let r = f.repository();
    r.create("Untitled", "# Heading\n\nLiteral **Markdown** and café snow\n").unwrap();
    for title in ["Plan", "plán", "Plán 3"] {
        r.create(title, "").unwrap();
    }
    r.create("Other", "Plan").unwrap();
    assert_eq!(find(&r, "cafe snow", 10), ["Untitled.md"]);
    assert_eq!(find(&r, "heading snow", 10), ["Untitled.md"]);
    let found = find(&r, "Plan", 10);
    assert_eq!((found.len(), &*found[3]), (4, "Other.md"));
    assert_eq!(find(&r, "Plan", 1).len(), 1);
    assert!(find(&r, " ", 10).is_empty() && find(&r, "plan snow", 10).is_empty());
}
#[test]
fn a_note_without_a_name_goes_by_its_first_line() {
    let f = Files::new();
    let r = f.repository();
    let unnamed = r.create("Untitled", "# Groceries\n\nmilk\n").unwrap().id;
    r.create("Plan", "# Ignored heading\n").unwrap();
    let of = |id: &str| r.list().unwrap().into_iter().find(|n| n.id == id).unwrap();
    assert_eq!((of(&unnamed).display_title(), of(&unnamed).title), ("Groceries".into(), "Untitled".into()));
    assert_eq!((of("Plan.md").display_title(), of("Plan.md").first_line), ("Plan".into(), None));
    assert_eq!(find(&r, "Grcrs", 10), [unnamed.clone()]);
    assert_eq!(of(&r.rename(&unnamed, "Shopping").unwrap()).first_line, None);
    // A letter that the look inside cuts in two.
    let long = r.create("Untitled", &format!("a{}", "é".repeat(4000))).unwrap().id;
    assert!(of(&long).first_line.unwrap().starts_with("aéé"));
}
#[test]
fn only_our_own_names_count_as_none() {
    for (title, unnamed) in [("Untitled", true), ("Untitled 12", true), ("Plan", false), ("untitled", false), ("Untitled notes", false), ("Untitled 2b", false)] {
        assert_eq!(is_unnamed(title), unnamed, "{title}");
        assert_eq!(display_name(title), title);
    }
}
#[test]
fn a_title_is_the_first_line_one_can_read() {
    let all: serde_json::Value = serde_json::from_str(include_str!("../../../ui/tests/notes-parsing.json")).unwrap();
    for case in all["titles"].as_array().unwrap() {
        assert_eq!(first_line(case[0].as_str().unwrap()).as_deref(), case[1].as_str(), "{case}");
    }
    assert_eq!(first_line(&"a".repeat(400)).unwrap().len(), 120);
}
/// The interface's own cases for what is syntax, through the title of a note that holds nothing else.
#[test]
fn titles_and_the_editor_agree_on_what_is_syntax() {
    for (source, title) in [
        ("**a** _b_ ***c*** ~~d~~", "a b c d"),
        ("**bold _both_**", "bold both"),
        ("**open and * alone ~~no", "**open and * alone ~~no"),
        ("snake_case_name", "snake_case_name"),
        ("a * b * c", "a * b * c"),
        ("\\*not\\* *yes*", "\\*not\\* yes"),
        ("``a ` **b**`` `c`", "a ` **b** c"),
        ("`open **b**", "`open b"),
        ("see [**a** b](https://x.com/(y)) now", "see a b now"),
        ("![alt **x**](a.png)", "![alt **x**](a.png)"),
        ("[a](b c)", "[a](b c)"),
        ("go https://a.com/_x_. *or*", "go https://a.com/_x_. or"),
        ("| **a** | b |\n| --- | --- |", "| **a** | b |"),
        ("| **a** | b |", "| a | b |"),
        ("- - -\n***\n12) e", "e"),
        ("```\n# **x**\n```", "# **x**"),
        ("    # no heading", "# no heading"),
        (">> *r*", "r"),
        ("-\n- \n- a", "-"),
    ] {
        assert_eq!(first_line(source).as_deref(), Some(title), "{source}");
    }
}
#[test]
fn the_nearest_row_takes_the_selection() {
    let rows = |n: usize| ["First.md", "Second.md", "Third.md"][..n].iter().map(|s| s.to_string()).collect::<Vec<_>>();
    for (removed, n, expected) in [("Second.md", 3, "Third.md"), ("Third.md", 3, "Second.md"), ("First.md", 1, "Untitled.md")] {
        assert_eq!(nearest_after_removing(removed, &rows(n), Some("Untitled.md".into())).as_deref(), Some(expected));
    }
}
/// The original's cases, with the screen's top at the top.
#[test]
fn the_window_goes_to_the_corner() {
    let (visible, external) = ([0.0, 0.0, 1440.0, 850.0], [-1920.0, 30.0, 1880.0, 1020.0]);
    assert_eq!(top_right((440.0, 312.0), visible, 40.0), (960.0, 40.0));
    assert_eq!(top_right((440.0, 312.0), external, 40.0), (-520.0, 70.0));
    assert_eq!(top_right((1420.0, 830.0), visible, 40.0), (0.0, 20.0));
    assert_eq!(top_right((1600.0, 1000.0), visible, 40.0), (-160.0, 0.0));
}
#[test]
fn the_window_fits_its_note_on_the_screen() {
    let fit = |top, height| fitted(top, height, HEIGHTS, 0.0, 850.0);
    assert_eq!(fit(220.0, 300.0), (220.0, 300.0));
    assert_eq!(fit(488.0, 500.0), (350.0, 500.0));
    assert_eq!(fit(220.0, 2000.0), (0.0, 850.0));
    assert_eq!(fitted(88.0, 2000.0, HEIGHTS, 0.0, 1400.0), (88.0, 860.0));
    assert_eq!(fit(488.0, 200.0), (488.0, 200.0));
    assert_eq!(fit(488.0, 40.0), (488.0, 180.0));
    assert_eq!(fitted(170.0, 300.2, HEIGHTS, 30.0, 1020.0), (170.0, 301.0));
}
