//! Ported from the original's FileSearchTests and FileSearchSessionTests.

use ajar_core::files::policy::DEFAULTS;
use ajar_core::files::query::*;
use ajar_core::files::session::{Job, Phase, Session};
use ajar_core::files::*;

const HOME: &str = "/Users/test";

fn row(path: &str, is_directory: bool) -> FileResult {
    FileResult::new(&format!("{HOME}/{path}"), is_directory, HOME)
}
fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}
fn points(query: &str, name: &str, prior: i8) -> Option<i32> {
    score(&prepare(query).unwrap(), name.as_bytes(), name_mask(name.as_bytes()), prior)
}
fn points_holding(query: &str, name: &str, held: u8) -> Option<i32> {
    score_holding(&prepare(query).unwrap(), name.as_bytes(), name_mask(name.as_bytes()), held, 2)
}

// ---- Queries

#[test]
fn launcher_threshold_counts_trimmed_characters_and_admits_bare_paths() {
    for (q, expected) in [
        ("ab", false),
        ("abc", true),
        ("  ab \n", false),
        ("/", true),
        ("~", true),
        ("~/", true),
        ("/a", false),
        ("C:", true),
        ("c:\\", true),
    ] {
        assert_eq!(answers_launcher(q), expected, "{q:?}");
    }
}
#[test]
fn the_launcher_lists_the_exact_root_for_a_path_without_words() {
    let file = row("Documents/Résumé Final.pdf", false);
    let root = FileResult::new("/", true, HOME);
    assert_eq!(launcher_results("/", &[file], &[root.clone()]), [root]);
}
#[test]
fn the_launcher_searches_only_favorites_for_short_queries() {
    let favorites = [row("Documents/Résumé", true), row("Documents/Résumé Final.pdf", false)];
    let indexed = [row("Downloads/Resume.txt", false)];
    assert_eq!(launcher_results("", &favorites, &indexed), []);
    assert_eq!(launcher_results("ré", &favorites, &indexed), favorites);
}
#[test]
fn the_launcher_merges_indexed_rows_without_repeating_favorites() {
    let (folder, file) = (row("Documents/Résumé", true), row("Documents/Résumé Final.pdf", false));
    let downloaded = row("Downloads/Resume.txt", false);
    assert_eq!(
        launcher_results("resume", &[folder.clone(), file.clone()], &[file.clone(), downloaded.clone()]),
        [folder, file, downloaded]
    );
}
#[test]
fn every_term_must_match_the_favorite_and_the_section_is_capped() {
    let file = row("Documents/Résumé Final.pdf", false);
    let favorites = [row("Documents/Résumé", true), file.clone()];
    assert_eq!(launcher_results("resume final", &favorites, &[]), [file]);
    assert_eq!(launcher_results("documents", &favorites, &[]), []);
    let notes: Vec<_> = (0..10).map(|i| row(&format!("Note {i}.txt"), false)).collect();
    assert_eq!(launcher_results("note", &notes, &[]).len(), LAUNCHER_LIMIT);
}
#[test]
fn query_terms_split_at_whitespace_and_slashes_and_skip_the_home_prefix() {
    let cases: [(&str, &[&str]); 6] = [
        ("  annual\treport  ", &["annual", "report"]),
        ("Dev/tinycast/App", &["Dev", "tinycast", "App"]),
        ("~/.claude/skills", &[".claude", "skills"]),
        ("~", &[]),
        ("~\\Work\\plans", &["Work", "plans"]),
        ("C:\\Users\\me", &["Users", "me"]),
    ];
    for (q, expected) in cases {
        assert_eq!(terms(q), expected, "{q:?}");
    }
}
#[test]
fn whole_query_folds_case_and_collapses_whitespace() {
    assert!(prepare(" \n ").is_none());
    assert_eq!(prepare("Annual  Report").unwrap().whole, b"annual report");
}
#[test]
fn every_folded_term_must_be_a_contiguous_substring() {
    for (q, name, expected) in [
        ("annual report", "My Annual Report.pdf", true),
        ("annual report", "Annual Notes.pdf", false),
        ("readme", "README.md", true),
        ("resume final", "Résumé Final.pdf", true),
        ("RÉSUMÉ", "resume.txt", true),
        ("report", "rep-ort.txt", false),
    ] {
        assert_eq!(points(q, name, 2).is_some(), expected, "{q} in {name}");
    }
}
#[test]
fn the_name_mask_includes_folded_letters_and_flags_non_ascii() {
    let mask = name_mask("Résumé".as_bytes());
    let query = prepare("resume").unwrap();
    assert_eq!(mask & query.mask, query.mask);
    assert_ne!(mask & NON_ASCII, 0);
}
#[test]
fn literal_byte_search_finds_the_first_occurrence_in_any_case() {
    assert_eq!(find(b"abc", b"xxABCabc"), Some(2));
}
#[test]
fn local_paths_keep_decoded_names_slashes_and_dot_segments() {
    for (q, expected) in [
        (" ~/.claude \n", "~/.claude"),
        ("~", "~"),
        ("/Users/test/My Notes", "/Users/test/My Notes"),
        ("file:///Users/test/My%20Notes/", "/Users/test/My Notes/"),
        ("FILE://LOCALHOST/Users/test", "/Users/test"),
        ("/private/tmp/../tmp/x", "/private/tmp/../tmp/x"),
        ("C:\\Users\\me\\My Notes", "C:/Users/me/My Notes"),
        ("d:", "d:/"),
        ("~\\Documents", "~/Documents"),
        ("file:///C:/Users/me/a%20b.txt", "C:/Users/me/a b.txt"),
    ] {
        assert_eq!(prepare(q).unwrap().location.as_deref(), Some(expected), "{q:?}");
    }
}
#[test]
fn relative_remote_and_malformed_paths_name_no_place() {
    for q in [
        "Dev/tinycast",
        "~report",
        "https://example.com/a",
        "file://other-mac.example/Users/test",
        "file://%FF/Users/test",
        "file:////other-mac/path",
        "file:///Users/test%2Ffoo",
        "file:///Users/test#other",
        "file:///Users/test?%FF",
        "\\\\server\\share",
        "//server/share",
        "C:notes",
    ] {
        assert_eq!(prepare(q).and_then(|p| p.location), None, "{q:?}");
    }
}
#[test]
fn root_paths_prepare_a_place_without_terms() {
    for q in ["/", "~/"] {
        let p = prepare(q).unwrap();
        assert!(p.terms.is_empty());
        assert_eq!(p.location.as_deref(), Some(q));
    }
}
#[test]
fn only_representable_queries_of_several_terms_reach_folders() {
    for (q, expected) in [("claude surge skill", true), ("skill", false), ("a b c d e f g h i", false)] {
        assert_eq!(prepare(q).unwrap().reaches_folders(), expected);
    }
    assert_eq!(prepare("claude surge skill").unwrap().every_term(), 0b111);
}
#[test]
fn term_masks_track_all_occurrences_and_word_starts() {
    let cases: [(&str, &str, Option<u8>, Option<u8>); 5] = [
        ("claude surge skill", ".claude", Some(0b001), Some(0b001)),
        ("claude surge skill", "skills", Some(0b100), Some(0b100)),
        ("laude skill", ".claude", Some(0b01), Some(0)),
        ("map", "bitmap-map", None, Some(1)),
        ("projects resume", "Résumé", Some(0b10), None),
    ];
    for (q, name, held, starts) in cases {
        let h = hits(&prepare(q).unwrap(), name.as_bytes(), name_mask(name.as_bytes()));
        assert!(held.is_none_or(|v| v == h.held), "{q} in {name}: {h:?}");
        assert!(starts.is_none_or(|v| v == h.starting_words), "{q} in {name}: {h:?}");
    }
}
#[test]
fn a_name_that_completes_its_folders_terms_ranks_by_its_own_word_boundaries() {
    let exact = points_holding("claude skills", "skills", 0b10).unwrap();
    let word = points_holding("claude skill", "SKILL.md", 0b10).unwrap();
    let prefix = points_holding("claude skill", "skillful.md", 0b10).unwrap();
    assert!(exact > word && word > prefix);
    assert_eq!(points_holding("claude skill", "notes.md", 0b10), None);
}
#[test]
fn exact_names_rank_before_prefixes_word_starts_and_inner_matches() {
    let of = |name| points("report", name, 2).unwrap();
    assert!(of("report") > of("report.pdf"));
    assert!(of("report.pdf") > of("Annual report.pdf"));
    assert!(of("Annual report.pdf") > of("misreported.txt"));
}
#[test]
fn word_boundaries_term_order_and_alignment_break_ties() {
    for (q, higher, lower, prior) in [
        ("report", "report.pdf", "reporting.pdf", 2),
        ("index", "fileIndex.swift", "reindexer.swift", 2),
        ("annual report", "Annual Report 2024.pdf", "Report Annual.pdf", 2),
        ("notes", "notes.txt", "my notes.txt", 0),
    ] {
        assert!(points(q, higher, prior) > points(q, lower, prior), "{q}");
    }
}
#[test]
fn where_a_file_is_changes_its_score_by_the_weight() {
    assert_eq!(points("notes", "notes.txt", 2).unwrap() - points("notes", "notes.txt", 0).unwrap(), 3_000);
}

// ---- Kinds

#[test]
fn type_filters_admit_matching_types() {
    for (f, name, is_directory, expected) in [
        (Filter::All, "x", false, true),
        (Filter::Folders, "x", true, true),
        (Filter::Folders, "a.png", false, false),
        (Filter::Images, "a.PNG", false, true),
        (Filter::Images, "a.mp3", false, false),
        (Filter::Documents, "a.swift", false, true),
        (Filter::Documents, "a.docx", false, true),
        (Filter::Folders, "v1.2", true, true),
        (Filter::Images, "photos.png", true, false),
        (Filter::Archives, "a.zip", false, true),
        (Filter::Video, "a.mkv", false, true),
        (Filter::Audio, "a.flac", false, true),
        (Filter::Documents, ".txt", false, false),
    ] {
        assert_eq!(f.accepts(name, is_directory), expected, "{f:?} {name}");
    }
}
#[test]
fn unambiguous_extensions_determine_the_preview() {
    for (name, expected) in [
        ("a.swift", Some(PreviewKind::Text)),
        ("a.pdf", Some(PreviewKind::Pdf)),
        ("a.mov", Some(PreviewKind::Media)),
        ("a.png", Some(PreviewKind::Picture)),
        ("a.docx", Some(PreviewKind::Picture)),
        ("a.unheard", None),
        ("LICENSE", None),
        ("a.ts", None),
    ] {
        assert_eq!(PreviewKind::of(name), expected, "{name}");
    }
}
#[test]
fn inspection_tells_text_from_other_files() {
    assert_eq!(PreviewKind::inspect("export const x = () => <div>é</div>\n".as_bytes(), true), PreviewKind::Text);
    assert_eq!(PreviewKind::inspect(&[0x47, 0x40, 0x00, 0x10], false), PreviewKind::Picture);
    assert_eq!(PreviewKind::inspect(&[0xFF, 0x00], true), PreviewKind::Picture);
}
#[test]
fn only_partial_reads_may_end_in_half_a_letter() {
    let cut = &"café".as_bytes()[..4];
    assert!(is_text(cut, false));
    assert!(!is_text(cut, true));
    assert!(!is_text(b"abc\xFF", false));
}
#[test]
fn quick_look_opens_only_on_what_it_can_draw() {
    for (name, is_directory, expected) in [
        ("a.png", false, true),
        ("a.pdf", false, true),
        ("a.txt", false, true),
        ("a.mp4", false, true),
        ("a.ts", false, false),
        ("a.zip", false, false),
        ("a.png", true, false),
        ("LICENSE", false, false),
    ] {
        assert_eq!(quick_looks(name, is_directory), expected, "{name}");
    }
}

// ---- Rules

fn excludes(patterns: &[&str], name: &str, path: &str) -> (bool, usize) {
    let mut asked = 0;
    let found = IgnoreList::new(&strings(patterns), HOME).excludes(name, || {
        asked += 1;
        path.into()
    });
    (found, asked)
}
#[test]
fn ignore_rules_fold_case_and_match_whole_names_or_scoped_paths() {
    let patterns = ["*.tmp", "**/[Cc]ache/**", "Archive", "~/Movies", "  ", "with\0nul"];
    for (name, path, expected) in [
        ("notes.TMP", "/Users/test/notes.TMP", true),
        ("archive", "/x/archive", true),
        ("Archived", "/x/Archived", false),
        ("tmp-notes.txt", "/x/tmp-notes.txt", false),
        ("blob", "/Users/test/Developer/Cache/blob", true),
        ("Movies", "/Users/test/Movies", true),
        ("Movies", "/Users/test/Documents/Movies", false),
    ] {
        assert_eq!(excludes(&patterns, name, path).0, expected, "{path}");
    }
}
#[test]
fn shipped_name_rules_exclude_what_they_name() {
    for name in DEFAULTS.iter().filter(|d| !d.contains('/')) {
        assert!(excludes(&DEFAULTS, name, &format!("/x/{name}")).0, "{name}");
    }
}
#[test]
fn shipped_path_rules_leave_ordinary_folders_searchable() {
    let home = "C:/Users/test";
    let rules = IgnoreList::new(&strings(&DEFAULTS), home);
    for (path, expected) in [
        ("C:/$Recycle.Bin", true),
        ("C:/Users/test/AppData/Local", true),
        ("C:/Users/test/AppData/Roaming", true),
        ("C:/Users/test/.npm", true),
        ("D:/Windows/Temp", true),
        ("C:/Users/test/Developer/AppData/Local", false),
        ("C:/Users/test/.config", false),
        ("C:/Users/test/Developer/Caches", false),
        ("C:/Users/test/Developer/app/.claude/worktrees", true),
        ("C:/Users/test/conductor/workspaces", true),
    ] {
        assert_eq!(rules.excludes(name_of(path), || path.into()), expected, "{path}");
    }
}
#[test]
fn edits_add_unique_patterns_after_the_defaults_and_can_remove_one() {
    let edited = IgnoreList::patterns(&strings(&["*.log", "node_modules", "*.log"]), &strings(&[".git", "*.log"]));
    assert!(!edited.contains(&".git".to_string()));
    assert_eq!(edited.iter().filter(|p| *p == "node_modules").count(), 1);
    assert_eq!(edited.last().unwrap(), "*.log");
    assert_eq!(IgnoreList::patterns(&[], &[]), strings(&DEFAULTS));
}
#[test]
fn the_whole_path_is_made_only_when_a_path_rule_could_match() {
    let cases: [(&[&str], &str, &str, bool, usize); 12] = [
        (&DEFAULTS, "notes.txt", "/Users/test/notes.txt", false, 0),
        (&["Archive", "/x/Caches"], "Archive", "/x/Archive", true, 0),
        (&["*.tmp", "/x/Caches"], "scratch.tmp", "/x/scratch.tmp", true, 0),
        (&["/Users/*/Library/Caches"], "Caches", "/Users/test/Library/Caches", true, 1),
        (&["**/Cache/*.bin"], "blob.bin", "/x/Cache/nested/blob.bin", true, 1),
        (&["**/.claude/worktrees"], "WorkTrees", "/x/repo/.claude/WorkTrees", true, 1),
        (&["**/.claude/worktrees"], "worktrees", "/x/repo/worktrees", false, 1),
        (&["**/.claude/worktrees"], "notes.txt", "/x/repo/notes.txt", false, 0),
        (&["/x/[a/b]"], "a", "/x/a", true, 1),
        (&["/x/cache\\?"], "cache?", "/x/cache?", true, 1),
        (&["/x/\\*/cache"], "cache", "/x/*/cache", true, 1),
        (&["/x/Reports/"], "Reports", "/x/Reports", false, 1),
    ];
    for (patterns, name, path, expected, asked) in cases {
        assert_eq!(excludes(patterns, name, path), (expected, asked), "{path} against {patterns:?}");
    }
    assert_eq!(excludes(&["~/library/caches"], "CACHES", "/users/TEST/library/CACHES"), (true, 1));
}
#[test]
fn a_typed_pattern_may_use_windows_slashes() {
    assert_eq!(IgnoreList::typed(" ~\\Downloads\\*.iso "), "~/Downloads/*.iso");
    assert_eq!(IgnoreList::typed("D:\\a\\\\[x\\]"), "D:/a/\\[x\\]");
}

// ---- Scopes

fn policy(hidden: bool, ignore: &[&str]) -> Policy {
    Policy::new(Request {
        scopes: strings(&["~/Developer", "~", "/Volumes/Work", "~/Developer"]),
        ignore_patterns: strings(ignore),
        includes_hidden_files: hidden,
        home_directory: HOME.into(),
    })
}
#[test]
fn crawl_roots_deduplicate_and_drop_nested_scopes() {
    assert_eq!(policy(false, &[]).roots, ["/Users/test", "/Volumes/Work"]);
    assert_eq!(roots(&strings(&["/", "~"]), HOME), ["/"]);
    assert_eq!(roots(&strings(&["C:\\", "~"]), "C:/Users/test"), ["C:/"]);
    assert!(roots(&[], HOME).is_empty());
}
#[test]
fn the_fingerprint_tracks_the_settings_a_crawl_uses() {
    let first = policy(false, &["*.log"]);
    let same = policy(false, &["*.log"]);
    let hidden = policy(true, &["*.log"]);
    assert!(first.ignore.excludes("run.log", || "/Volumes/Work/run.log".into()));
    assert!(!first.ignore.excludes("node_modules", || "/Volumes/Work/node_modules".into()));
    assert!(first == same && first.fingerprint == same.fingerprint);
    assert_ne!(first.fingerprint, policy(false, &["*.txt"]).fingerprint);
    assert!(first != hidden && first.fingerprint != hidden.fingerprint);
}
#[test]
fn a_place_favors_personal_files_over_the_systems() {
    let p = Policy::new(Request { scopes: vec!["~".into()], home_directory: "C:\\Users\\test".into(), ..Default::default() });
    for (path, expected) in [
        ("C:/Users/test", 2),
        ("C:/Users/test/Documents/Work", 2),
        ("C:/Users/test/.config", 1),
        ("C:/Users/test/OneDrive/Team", 2),
        ("C:/Users/test/OneDrive/.cache", 1),
        ("C:/Users/test/AppData/Local/App", 0),
        ("C:/Program Files", 0),
        ("C:/Users/Public", 1),
        ("C:/WINDOWS/System32", 0),
        ("D:/Projects", 1),
    ] {
        assert_eq!(p.prior(path), expected, "{path}");
    }
}
#[test]
fn stored_scopes_deduplicate_without_folding_nested_ones() {
    for (scopes, expected) in [
        (["/Users/test/Developer", "~/Developer", "/etc", "/etc"], &["~/Developer", "/etc"][..]),
        (["~/a", "/", "~", "/Users/test/a"], &["~/a", "/", "~"][..]),
    ] {
        assert_eq!(normalize_scopes(&strings(&scopes), HOME), expected);
    }
    assert_eq!(normalize_scopes(&strings(&["C:\\Users\\test\\Work\\"]), "C:/Users/test"), ["~/Work"]);
}
#[test]
fn scope_expansion_and_containment_respect_path_parts() {
    assert_eq!(expand("~", HOME), HOME);
    assert!(contains("/", "/Users"));
    assert!(!contains("/Users/a", "/Users/ab"));
    assert!(contains("C:/", "C:/Users"));
    assert_eq!(standardize("C:\\a\\..\\b\\"), "C:/b");
    assert_eq!(standardize("\\\\server\\share\\x\\"), "//server/share/x");
}

// ---- Rows

#[test]
fn rows_keep_their_whole_name_and_abbreviate_their_folder() {
    let (report, notes) = (row("Documents/Annual Report.pdf", false), row("Notes.txt", false));
    assert_eq!(report.path, "/Users/test/Documents/Annual Report.pdf");
    assert_eq!((report.name.as_str(), report.parent_path.as_str()), ("Annual Report.pdf", "~/Documents"));
    assert_eq!(report.parent_name, "Documents");
    assert_eq!((notes.parent_path.as_str(), notes.parent_name.as_str()), ("~", "test"));
    let shown = FileResult::new("C:/Users/test/Work/a.txt", false, "C:/Users/test");
    assert_eq!((shown.native(), shown.shown_parent()), ("C:\\Users\\test\\Work\\a.txt".into(), "~\\Work".into()));
}
#[test]
fn a_folder_at_the_root_has_no_parent_name() {
    for path in ["/Applications", "/", "C:/Games", "C:/"] {
        assert_eq!(FileResult::new(path, true, HOME).parent_name, "", "{path}");
    }
    assert_eq!(FileResult::new("C:/", true, HOME).name, "C:\\");
}
#[test]
fn favorite_keys_keep_the_whole_path_and_whether_it_is_a_folder() {
    let rows = [
        row("Documents/Annual Report.pdf", false),
        row("Documents/Résumé #1? 100%.txt", false),
        row("Projects", true),
        FileResult::new("C:/Users/test/a b", true, HOME),
        FileResult::new("C:/", true, HOME),
    ];
    for r in rows {
        let key = r.favorite_key();
        assert_eq!(FileResult::from_favorite_key(&key, HOME), Some(r), "{key}");
    }
    for key in
        ["com.apple.finder", "/Users/test/Documents/Annual Report.pdf", "https://example.com/file", "file:///tmp/file?query=1"]
    {
        assert_eq!(FileResult::from_favorite_key(key, HOME), None);
    }
}

// ---- The open screen's search

/// Answers as the original's log does: a row named after the query, and Recent's by their number.
#[derive(Default)]
struct Log(Vec<String>);
impl Log {
    fn answer(&mut self, job: &Job) -> Vec<FileResult> {
        let shown = if job.filter == Filter::All { job.query.clone() } else { format!("{} [{}]", job.query, job.filter.title()) };
        self.0.push(shown);
        let blanks = self.0.iter().filter(|c| c.is_empty()).count();
        vec![row(&if job.query.is_empty() { format!("recent {blanks}") } else { job.query.clone() }, false)]
    }
    fn run(&mut self, s: &mut Session, job: Option<Job>) {
        let mut next = job;
        while let Some(job) = next {
            let found = self.answer(&job);
            next = s.finish(&job, found);
        }
    }
    fn all(&mut self, s: &mut Session, jobs: Vec<Job>) {
        jobs.into_iter().for_each(|j| self.run(s, Some(j)));
    }
}
fn first(s: &Session) -> &str {
    s.results.first().map_or("", |r| r.name.as_str())
}

#[test]
fn a_changed_index_withdraws_shown_and_kept_rows_before_the_refresh() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let job = s.search("", Filter::All);
    log.run(&mut s, job);
    assert!(!s.results.is_empty());
    let refresh = s.refresh(true);
    assert!(s.results.is_empty());
    s.cancel();
    let recent = s.search("", Filter::All);
    assert!(s.results.is_empty() && recent.is_none());
    log.all(&mut s, refresh);
    assert!(first(&s).starts_with("recent"));
    assert_eq!(s.phase, Phase::Ready);
}
#[test]
fn a_running_search_keeps_only_the_newest_that_waits() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let a = s.search("a", Filter::All);
    assert!(s.search("an", Filter::All).is_none());
    assert!(s.search("annual", Filter::All).is_none());
    log.run(&mut s, a);
    assert_eq!(log.0, ["a", "annual"]);
    assert_eq!((s.phase, first(&s)), (Phase::Ready, "annual"));
}
#[test]
fn cancel_drops_what_waits_and_discards_the_running_result() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let running = s.search("running", Filter::All);
    s.search("queued", Filter::All);
    s.cancel();
    log.run(&mut s, running);
    assert_eq!(log.0, ["running"]);
    assert_eq!(s.phase, Phase::Idle);
    assert!(s.results.is_empty());
}
#[test]
fn cancel_can_be_repeated_and_the_same_query_runs_again() {
    let (mut s, mut log) = (Session::default(), Log::default());
    s.cancel();
    assert_eq!(s.phase, Phase::Idle);
    for _ in 0..2 {
        let job = s.search("report", Filter::All);
        log.run(&mut s, job);
        assert_eq!((s.phase, first(&s)), (Phase::Ready, "report"));
        s.cancel();
        s.cancel();
        assert_eq!(s.phase, Phase::Idle);
        assert!(s.results.is_empty());
    }
    assert_eq!(log.0, ["report", "report"]);
}
#[test]
fn refresh_reloads_recents_and_reruns_the_shown_query() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let jobs = s.refresh(false);
    log.all(&mut s, jobs);
    let job = s.search("report", Filter::All);
    log.run(&mut s, job);
    let jobs = s.refresh(false);
    log.all(&mut s, jobs);
    assert_eq!(s.phase, Phase::Ready);
    log.0.sort();
    assert_eq!(log.0, ["", "", "report", "report"]);
}
#[test]
fn a_late_recent_refresh_never_replaces_a_newer_one() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let job = s.search("report", Filter::All);
    log.run(&mut s, job);
    let mut jobs = s.refresh(false);
    let older = jobs.pop().unwrap();
    log.all(&mut s, jobs);
    let older_rows = log.answer(&older);
    let newer = s.refresh_recent();
    log.run(&mut s, Some(newer));
    s.finish(&older, older_rows);
    s.cancel();
    s.search("", Filter::All);
    assert_eq!(first(&s), "recent 2");
}
#[test]
fn a_typed_query_and_a_recent_refresh_never_wait_for_each_other() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let job = s.search("report", Filter::All);
    log.run(&mut s, job);
    let mut jobs = s.refresh(false).into_iter();
    let (rerun, recents) = (jobs.next().unwrap(), jobs.next().unwrap());
    s.search("reports", Filter::All);
    log.run(&mut s, Some(rerun));
    assert_eq!(first(&s), "reports");
    log.run(&mut s, Some(recents));
    assert_eq!(first(&s), "reports");
}
#[test]
fn kept_recents_open_at_once_even_after_cancel() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let jobs = s.refresh(false);
    log.all(&mut s, jobs);
    let job = s.search("", Filter::All);
    assert_eq!(s.phase, Phase::Ready);
    assert!(!s.results.is_empty());
    log.run(&mut s, job);
    s.cancel();
    let reopened = s.search("", Filter::All);
    assert!(!s.results.is_empty());
    s.search("report", Filter::All);
    assert_ne!(first(&s), "report");
    log.run(&mut s, reopened);
    assert_eq!(first(&s), "report");
}
#[test]
fn refreshing_recents_leaves_the_open_results_alone() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let job = s.search("report", Filter::All);
    log.run(&mut s, job);
    let recent = s.refresh_recent();
    log.run(&mut s, Some(recent));
    assert_eq!(first(&s), "report");
    s.cancel();
    s.search("", Filter::All);
    assert!(!s.results.is_empty());
}
#[test]
fn changing_only_the_filter_reruns_the_query_once() {
    let (mut s, mut log) = (Session::default(), Log::default());
    for filter in [Filter::All, Filter::Images, Filter::Images] {
        let job = s.search("report", filter);
        log.run(&mut s, job);
        assert_eq!(s.phase, Phase::Ready);
    }
    assert_eq!(log.0, ["report", "report [Images]"]);
}
#[test]
fn a_file_in_the_recycle_bin_leaves_the_rows() {
    let (mut s, mut log) = (Session::default(), Log::default());
    let job = s.search("", Filter::All);
    log.run(&mut s, job);
    let path = s.results[0].path.clone();
    s.remove(&path);
    assert!(s.results.is_empty());
    s.cancel();
    s.search("", Filter::All);
    assert!(s.results.is_empty());
}
