//! Ported from the original's FileIndexTests: a real folder, crawled, searched and changed.

use ajar_core::files::crawl::Progress;
use ajar_core::files::policy::DEFAULTS;
use ajar_core::files::query::prepare;
use ajar_core::files::*;
use ajar_platform::disk::{slashed, LocalDisk};
use ajar_platform::file_index::{build, open, Outcome};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const STAMP: u64 = 2_000_000_000;

fn write(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "x").unwrap();
    date(path, STAMP);
}
fn date(path: &Path, at: u64) {
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(at)).unwrap();
}
fn real(path: &Path) -> String {
    slashed(&fs::canonicalize(path).unwrap()).unwrap()
}
fn request(scopes: &[String], ignore: &[&str], hidden: bool, home: &str) -> Request {
    Request {
        scopes: scopes.to_vec(),
        ignore_patterns: ignore.iter().map(|s| s.to_string()).collect(),
        includes_hidden_files: hidden,
        home_directory: home.into(),
    }
}
fn index(request: Request, file: &Path) -> FileIndex {
    assert_eq!(build(request.clone(), file, &Progress::default()), Outcome::Built);
    let index = FileIndex::new(Arc::new(LocalDisk));
    let policy = Policy::new(request);
    let snapshot = open(file).unwrap();
    assert_eq!(snapshot.fingerprint, policy.fingerprint);
    index.replace(Some(Arc::new(snapshot)), Some(Arc::new(policy)));
    index
}
fn found(index: &FileIndex, query: &str, filter: Filter) -> Vec<FileResult> {
    index.search(&prepare(query).unwrap(), filter)
}
fn names(index: &FileIndex, query: &str, filter: Filter) -> Vec<String> {
    found(index, query, filter).into_iter().map(|r| r.name).collect()
}
fn shown(index: &FileIndex, query: &str) -> Vec<String> {
    found(index, query, Filter::All).into_iter().map(|r| format!("{}/{}", r.parent_path, r.name)).collect()
}

struct Home {
    scratch: tempfile::TempDir,
    root: PathBuf,
    home: String,
    index: FileIndex,
}
fn home() -> Home {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("home");
    for path in [
        "Documents/Annual Report.pdf",
        "Documents/notes.txt",
        "Documents/Résumé.pdf",
        "Developer/app/src/main.swift",
        "Developer/app/node_modules/pkg/index.js",
        "Developer/app/.git/config",
        "Movies/clip.mov",
        "Pictures/beach.png",
        "Documents/Archive/todo.md",
        "Pictures/todo.md",
    ] {
        write(&root.join(path));
    }
    let home = real(&root);
    let index =
        index(request(&["~".into()], &["node_modules", "~/Movies"], true, &home), &scratch.path().join("index.bin"));
    Home { scratch, root, home, index }
}

#[test]
fn an_empty_folder_is_not_a_failed_listing() {
    let scratch = tempfile::tempdir().unwrap();
    let (root, out) = (scratch.path().join("scope"), scratch.path().join("index"));
    fs::create_dir(&root).unwrap();
    let request = request(&[real(&root)], &[], false, &real(scratch.path()));
    let run = || build(request.clone(), &out, &Progress::default());
    assert_eq!(run(), Outcome::Built);
    let snapshot = open(&out).unwrap();
    assert_eq!(snapshot.entry_count, snapshot.root_count);
    drop(snapshot);
    fs::remove_file(&out).unwrap();
    fs::remove_dir(&root).unwrap();
    fs::write(&root, "").unwrap();
    assert_eq!(run(), Outcome::Unavailable);
    fs::remove_file(&root).unwrap();
    assert_eq!(run(), Outcome::Unavailable);
    assert!(!out.exists());
}
#[test]
fn readable_roots_are_kept_when_another_is_gone() {
    let scratch = tempfile::tempdir().unwrap();
    let home = real(scratch.path());
    write(&scratch.path().join("first/folder/nested.txt"));
    write(&scratch.path().join("second/report.txt"));
    let scopes = ["blocked", "first", "second"].map(|n| format!("{home}/{n}"));
    let index = index(request(&scopes, &[], false, &home), &scratch.path().join("index"));
    assert_eq!(index.snapshot().unwrap().view().roots(), scopes[1..]);
    assert_eq!(shown(&index, "nested"), ["~/first/folder/nested.txt"]);
    assert_eq!(shown(&index, "report"), ["~/second/report.txt"]);
}
#[test]
fn a_damaged_index_is_refused() {
    let h = home();
    let file = h.scratch.path().join("index.bin");
    let whole = fs::read(&file).unwrap();
    let other = h.scratch.path().join("other.bin");
    for bytes in [&whole[..whole.len() - 8], &whole[..40], &[][..], &[0; 200][..]] {
        fs::write(&other, bytes).unwrap();
        assert!(open(&other).is_none());
    }
}
#[test]
fn the_index_keeps_the_tree_and_shares_repeated_names() {
    let h = home();
    let s = h.index.snapshot().unwrap();
    let v = s.view();
    assert_eq!(v.roots(), [h.home.clone()]);
    assert_eq!(s.entry_count - s.root_count, 15);
    assert_eq!(s.name_count, s.entry_count - 1);
    let at = |p: &str| v.lookup(&format!("{}/{p}", h.home));
    let main = at("Developer/app/src/main.swift").unwrap();
    assert_eq!(v.path(main), format!("{}/Developer/app/src/main.swift", h.home));
    assert!(v.subtree(at("Developer").unwrap()).contains(&main));
    assert!(at("Developer/app/.git/config").is_some());
    assert!(at("Developer/app/node_modules").is_none());
    assert!(at("Movies").is_none());
    let todo = at("Pictures/todo.md").unwrap();
    assert_eq!(v.path(todo), format!("{}/Pictures/todo.md", h.home));
    assert!(v.children(at("Documents/notes.txt").unwrap()).is_empty());
}
#[test]
fn searches_the_index() {
    let h = home();
    let cases: [(&str, Filter, &[&str]); 6] = [
        ("resume", Filter::All, &["Résumé.pdf"]),
        ("todo", Filter::All, &["todo.md", "todo.md"]),
        ("annual report", Filter::All, &["Annual Report.pdf"]),
        ("report", Filter::Images, &[]),
        ("beach", Filter::Images, &["beach.png"]),
        ("app", Filter::Folders, &["app"]),
    ];
    for (q, filter, expected) in cases {
        assert_eq!(names(&h.index, q, filter), expected, "{q}");
    }
    assert_eq!(names(&h.index, "main", Filter::All)[0], "main.swift");
}
#[test]
fn a_typed_path_may_be_whole_from_home_or_an_address() {
    let h = home();
    let (i, root) = (&h.index, &h.home);
    let slash = if root.starts_with('/') { "" } else { "/" };
    assert_eq!(shown(i, &format!("{root}/Documents/")), ["~/Documents"]);
    assert_eq!(shown(i, "~/Documents/notes.txt"), ["~/Documents/notes.txt"]);
    assert_eq!(shown(i, &format!("file://{slash}{root}/Movies")), ["~/Movies"]);
    assert!(shown(i, &format!("{root}/Missing")).is_empty());
    assert!(found(i, &format!("{root}/Pictures/beach.png"), Filter::Documents).is_empty());
    assert_eq!(shown(i, "Documents/Archive/todo"), ["~/Documents/Archive/todo.md"]);
    assert_eq!(found(i, "~/", Filter::All)[0].path, *root);
    assert_eq!(found(i, "/", Filter::All).len(), 1);
}
#[cfg(windows)]
#[test]
fn a_typed_path_takes_the_spelling_on_disk() {
    let h = home();
    assert_eq!(shown(&h.index, "~\\documents\\NOTES.TXT"), ["~/Documents/notes.txt"]);
}
#[cfg(unix)]
#[test]
fn a_typed_path_follows_links_before_it_goes_up() {
    let h = home();
    let base = real(h.scratch.path());
    write(&h.scratch.path().join("Actual/Report.txt"));
    write(&h.scratch.path().join("Report.txt"));
    fs::create_dir(h.scratch.path().join("Actual/Nested")).unwrap();
    std::os::unix::fs::symlink(h.scratch.path().join("Actual/Nested"), h.scratch.path().join("Link")).unwrap();
    assert_eq!(found(&h.index, &format!("{base}/Link/../Report.txt"), Filter::All)[0].path, format!("{base}/Actual/Report.txt"));
    assert_eq!(found(&h.index, &format!("{base}/Link"), Filter::All)[0].path, format!("{base}/Link"));
    assert!(found(&h.index, &format!("{base}/Missing/../Report.txt"), Filter::All).is_empty());
}
#[test]
fn a_typed_path_refuses_a_slash_after_a_file_zero_bytes_and_servers() {
    let h = home();
    let file = format!("{}/Documents/notes.txt", h.home);
    let slash = if file.starts_with('/') { "" } else { "/" };
    assert!(found(&h.index, &format!("{file}/"), Filter::All).iter().all(|r| r.path != file));
    assert!(found(&h.index, &format!("file://{slash}{file}%00extra"), Filter::All).is_empty());
    assert!(found(&h.index, &format!("file://other-pc.example{slash}{file}"), Filter::All).iter().all(|r| r.path != file));
}
#[test]
fn a_typed_path_works_before_the_first_index_but_not_while_off() {
    let h = home();
    let policy = Policy::new(request(&["~".into()], &[], true, &h.home));
    let index = FileIndex::new(Arc::new(LocalDisk));
    index.replace(None, Some(Arc::new(policy)));
    let file = format!("{}/Documents/notes.txt", h.home);
    assert_eq!(found(&index, &file, Filter::All)[0].path, file);
    assert!(found(&index, "Report", Filter::All).is_empty());
    index.replace(None, None);
    assert!(found(&index, &file, Filter::All).is_empty());
}
#[test]
fn recent_lists_visible_files_of_ones_own() {
    let h = home();
    let recent: Vec<_> = h.index.recent(Filter::All).into_iter().map(|r| r.name).collect();
    assert!(recent.contains(&"notes.txt".to_string()));
    assert!(!recent.contains(&"config".to_string()));
    assert_eq!(h.index.item_count(), 15);
}
#[test]
fn a_new_file_moves_recent_once_and_a_deleted_one_disappears() {
    let h = home();
    let (i, documents) = (&h.index, format!("{}/Documents", h.home));
    let before = i.recent_revision();
    write(&h.root.join("Documents/new-plan.md"));
    i.apply(&documents, false);
    assert_eq!(names(i, "new-plan", Filter::All), ["new-plan.md"]);
    let added = i.recent_revision();
    assert_ne!(added, before);
    i.apply(&documents, false);
    assert_eq!((i.item_count(), i.recent_revision()), (16, added));
    fs::remove_file(h.root.join("Documents/notes.txt")).unwrap();
    i.apply(&documents, false);
    assert!(names(i, "notes", Filter::All).is_empty());
}
#[test]
fn a_renamed_folder_takes_everything_in_it_and_an_unchanged_rescan_does_nothing() {
    let h = home();
    let (i, folder) = (&h.index, format!("{}/Developer", h.home));
    fs::rename(h.root.join("Developer/app"), h.root.join("Developer/application")).unwrap();
    i.apply(&folder, false);
    let parents: Vec<_> = found(i, "main.swift", Filter::All).into_iter().map(|r| r.parent_path).collect();
    assert_eq!(parents, ["~/Developer/application/src"]);
    let count = i.item_count();
    i.apply(&folder, true);
    assert_eq!(i.item_count(), count);
    assert!(!i.apply(&format!("{folder}/application/node_modules"), false));
}
#[test]
fn only_edits_to_visible_files_of_ones_own_move_recent() {
    let h = home();
    let i = &h.index;
    let before = i.recent_revision();
    date(&h.root.join("Documents/Annual Report.pdf"), STAMP + 3_600);
    i.apply(&format!("{}/Documents", h.home), false);
    assert_eq!(i.recent(Filter::All)[0].name, "Annual Report.pdf");
    assert_ne!(i.recent_revision(), before);

    fs::rename(h.root.join("Developer/app"), h.root.join("Developer/application")).unwrap();
    i.apply(&format!("{}/Developer", h.home), false);
    let git = h.root.join("Developer/application/.git");
    date(&git.join("config"), STAMP + 7_200);
    let (count, revision) = (i.item_count(), i.recent_revision());
    assert!(!i.apply(&real(&git), false));
    assert_eq!((i.item_count(), i.recent_revision()), (count, revision));
    write(&git.join("HEAD"));
    i.apply(&real(&git), false);
    assert_eq!((i.item_count(), i.recent_revision()), (count + 1, revision));
}
#[test]
fn live_changes_add_and_remove_what_is_beneath_a_folder() {
    let h = home();
    let (i, documents) = (&h.index, format!("{}/Documents", h.home));
    write(&h.root.join("Documents/Trip/Photos/sunset.jpg"));
    i.apply(&documents, false);
    assert_eq!(names(i, "sunset", Filter::All), ["sunset.jpg"]);
    fs::remove_dir_all(h.root.join("Documents/Trip")).unwrap();
    i.apply(&documents, false);
    assert!(names(i, "sunset", Filter::All).is_empty());
    assert!(names(i, "trip", Filter::All).is_empty());
}

fn agents(hidden: bool) -> Home {
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path().join("agents");
    for path in [
        ".claude/skills/surge/SKILL.md",
        ".claude/skills/review/SKILL.md",
        ".codex/skills/surge/SKILL.md",
        "Projects/surge-skill.md",
        "Projects/app/.claude/worktrees/copy/skills/surge/SKILL.md",
        ".zshrc",
        ".bashrc",
        ".claude/skills/surge/notes.md",
    ] {
        write(&root.join(path));
    }
    let home = real(&root);
    let index = index(request(std::slice::from_ref(&home), &DEFAULTS, hidden, &home), &scratch.path().join("index.bin"));
    Home { scratch, root, home, index }
}
#[test]
fn hidden_files_stay_out_of_the_crawl_and_of_live_changes() {
    let h = agents(false);
    assert_eq!(h.index.item_count(), 3);
    assert!(shown(&h.index, "claude surge skill").is_empty());
    write(&h.root.join(".profile"));
    h.index.apply(&h.home, false);
    assert!(!h.index.apply(&format!("{}/.claude/skills/surge", h.home), false));
    assert_eq!(h.index.item_count(), 3);
}
#[test]
fn folders_complete_queries_of_several_terms_and_names_rank_first() {
    let h = agents(true);
    let i = &h.index;
    assert_eq!(shown(i, "claude surge skill"), ["~/.claude/skills/surge", "~/.claude/skills/surge/SKILL.md"]);
    assert!(shown(i, "laude surge skill").is_empty());
    assert!(shown(i, "worktrees skill").is_empty());
    let mut surge = shown(i, "surge skill");
    assert_eq!(surge.remove(0), "~/Projects/surge-skill.md");
    surge.sort();
    assert_eq!(
        surge,
        ["~/.claude/skills/surge", "~/.claude/skills/surge/SKILL.md", "~/.codex/skills/surge", "~/.codex/skills/surge/SKILL.md"]
    );
    assert!(shown(i, "skill").iter().all(|p| p.to_lowercase().contains("skill")));
    write(&h.root.join(".claude/skills/forge/SKILL.md"));
    i.apply(&format!("{}/.claude/skills", h.home), false);
    assert_eq!(shown(i, "claude forge skill"), ["~/.claude/skills/forge", "~/.claude/skills/forge/SKILL.md"]);
}

/// Not a test of right or wrong: `cargo test --release -- --ignored speed --nocapture` prints how long it takes.
#[test]
#[ignore]
fn speed() {
    let root = std::env::var("AJAR_SPEED_ROOT").unwrap_or_else(|_| "/usr".into());
    let scratch = tempfile::tempdir().unwrap();
    let started = SystemTime::now();
    let index = index(request(std::slice::from_ref(&root), &[], true, &root), &scratch.path().join("index.bin"));
    println!("{} items listed in {:?}", index.item_count(), started.elapsed().unwrap());
    for q in ["a", "report", "lib python", "share doc readme", "zzzz"] {
        let started = SystemTime::now();
        let n = found(&index, q, Filter::All).len();
        println!("{q:?}: {n} rows in {:?}", started.elapsed().unwrap());
    }
}
