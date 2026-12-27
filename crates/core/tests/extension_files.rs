//! Extensions as files: unpacked, copied, kept and removed, and what they store.

use ajar_core::extensions::library::{size, Library};
use ajar_core::extensions::package::{self, unpack};
use ajar_core::extensions::source::Source;
use ajar_core::extensions::storage::Storage;
use ajar_core::extensions::tools::{build_words, entry_of, major, Download};
use serde_json::json;
use std::io::Write;
use std::path::Path;

fn write(folder: &Path, files: &[(&str, &str)]) {
    for (name, text) in files {
        let place = folder.join(name);
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(place, text).unwrap();
    }
}
fn manifest(version: &str) -> String {
    json!({ "name": "boats", "title": "Boats", "author": "jane", "description": version, "commands": [{ "name": "list", "title": "List Boats", "mode": "view" }] }).to_string()
}
fn zipped(files: &[(&str, &str)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (name, text) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(text.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}

#[test]
fn an_archive_stays_in_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("in");
    for bad in ["../out.js", "/out.js", "a/../../out.js", "c:out.js", "a\\..\\..\\out.js", "file.js:stream"] {
        assert!(unpack(&zipped(&[(bad, "x")]), &to).is_err(), "{bad}");
    }
    assert!(!dir.path().join("out.js").exists());
    assert!(unpack(b"no archive", &to).is_err());
    let mut link = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    link.add_symlink("way", "/etc", zip::write::SimpleFileOptions::default()).unwrap();
    assert!(unpack(&link.finish().unwrap().into_inner(), &to).is_err());
    unpack(&zipped(&[("boats/package.json", "{}"), ("boats/assets/icon.png", "png")]), &to).unwrap();
    assert_eq!(package::root(&to), Some(to.join("boats")));
}
#[test]
fn only_what_runs_is_copied() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("from"), dir.path().join("to"));
    write(&from, &[("package.json", &manifest("1"))]);
    assert!(package::copy(&from, &to).unwrap_err().0.contains("List Boats"), "says which one isn't built");
    write(&from, &[("dist/list.js", "1"), ("src/list.tsx", "no"), ("assets/icon.png", "png"), ("node_modules/a/index.js", "a"), ("node_modules/a/index.js.map", "no"), ("chunk.js", "c"), (".env", "no"), ("list.js.map", "no")]);
    assert_eq!(package::copy(&from, &to).unwrap().id, "jane.boats");
    let there = |name: &str| to.join(name).exists();
    assert!(["package.json", "list.js", "assets/icon.png", "node_modules/a/index.js", "chunk.js"].into_iter().all(there));
    assert!(!["src", "dist", ".env", "list.js.map", "node_modules/a/index.js.map"].into_iter().any(there));
}
#[test]
fn new_files_leave_the_rest_of_an_extension_alone() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library(dir.path().join("extensions"));
    let put = |version: &str, now: f64| {
        let made = library.making("jane.boats").unwrap();
        write(&made.join("package"), &[("package.json", &manifest(version)), ("list.js", version)]);
        let new = library.put(&made.join("package"), "jane.boats", Source::Store { version: version.into() }, now).unwrap();
        std::fs::remove_dir_all(made).unwrap();
        new
    };
    let first = put("one", 5.0);
    assert_eq!((first.record.installed, first.manifest.description.as_str()), (5.0, "one"));
    let folder = library.0.join("jane.boats");
    write(&folder, &[("support/own.txt", "kept"), ("preferences.json", r#"{"":{"token":"abc"}}"#)]);
    let second = put("two", 9.0);
    assert_eq!(second.manifest.description, "two");
    assert_eq!(second.values.own("", "token"), Some(&json!("abc")));
    assert!(folder.join("support/own.txt").exists());
    assert!(library.leftovers().is_empty());
    assert_eq!(library.scan().keys().collect::<Vec<_>>(), ["jane.boats"]);

    // Cut short: it is no extension, and it is found again.
    write(&library.making("jane.tides").unwrap(), &[("package/package.json", "12345")]);
    assert_eq!(library.scan().len(), 1);
    assert_eq!(library.leftovers().iter().map(|f| size(f)).sum::<u64>(), 5);

    library.remove("jane.boats", 10.0).unwrap();
    assert!(!folder.exists() && library.scan().is_empty());
}
#[test]
fn each_extension_has_a_store_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let s = Storage::new(dir.path().join("deep").join("storage.db"));
    assert_eq!(s.get("a.b", "x").unwrap(), None);
    s.set("a.b", "x", &json!("1")).unwrap();
    s.set("a.b", "x", &json!(2)).unwrap();
    s.set("a.b", "y", &json!(true)).unwrap();
    s.set("a.c", "x", &json!("other")).unwrap();
    assert_eq!(json!(s.all("a.b").unwrap()), json!({ "x": 2, "y": true }));
    s.remove("a.b", "y").unwrap();
    s.clear("a.c").unwrap();
    assert_eq!((s.get("a.b", "x").unwrap(), s.get("a.c", "x").unwrap()), (Some(json!(2)), None));
    assert_eq!(Storage::new(dir.path().join("deep").join("storage.db")).get("a.b", "x").unwrap(), Some(json!(2)));
}
#[test]
fn the_tools_are_the_ones_we_know() {
    assert_eq!([major("v22.24.0\n"), major("v20.1.0"), major("nonsense")], [Some(22), Some(20), None]);
    for d in [Download::node(), Download::esbuild()] {
        assert!(d.url.starts_with("https://nodejs.org/dist/v") || d.url.starts_with("https://registry.npmjs.org/@esbuild/win32-"), "{}", d.url);
        assert!(!d.is(b"something else"));
    }
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &[("src/list.tsx", ""), ("src/other/index.ts", "")]);
    assert_eq!(entry_of(dir.path(), "list"), Some(dir.path().join("src/list.tsx")));
    assert_eq!(entry_of(dir.path(), "none"), None);
    let words = build_words(&["src/list.tsx".into()], "out");
    assert!(words.contains(&"src/list.tsx".to_string()) && words.iter().any(|w| w.contains("@raycast/api")), "{words:?}");
}

#[test]
fn nothing_of_a_try_that_was_cut_short_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let library = Library(dir.path().into());
    let folder = library.making("jane.boats").unwrap();
    std::fs::write(folder.join("old.js"), "").unwrap();
    let again = library.making("jane.boats").unwrap();
    assert_eq!((again.clone(), std::fs::read_dir(again).unwrap().count()), (folder, 0));
}
#[test]
fn only_the_same_place_or_a_known_name_replaces_one() {
    use ajar_core::extensions::source::{PackageManager, Source};
    let github = |link: &str| Source::GitHub { link: link.into() };
    let store = Source::Store { version: "1".into() };
    assert!(github("https://github.com/Sam/Tides/tree/new").may_replace(&github("sam/tides")));
    assert!(!github("eve/tides").may_replace(&github("sam/tides")) && !github("sam/tides").may_replace(&store) && !Source::Folder.may_replace(&store));
    assert!(store.may_replace(&github("sam/tides")) && Source::Folder.may_replace(&Source::Folder));
    assert!(PackageManager::Pnpm.arguments().contains(&"--ignore-pnpmfile"));
    assert_eq!(PackageManager::Yarn.arguments_of("4.9.1\n"), ["install", "--mode=skip-build"]);
    assert_eq!(PackageManager::Yarn.arguments_of("1.22.22"), ["install", "--ignore-scripts"]);
    for file in [".pnpmfile.cjs", ".pnpmfile.mjs", ".yarnrc.yml", ".yarn/releases/yarn.cjs", ".npmrc", "bunfig.toml"] {
        assert!(PackageManager::reads(file), "{file}");
    }
    assert!(!PackageManager::reads("src/npmrc.ts") && !PackageManager::reads("package.json"));
}
