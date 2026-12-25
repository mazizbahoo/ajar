//! Search scopes. The cases are the original's, with programs and shortcuts where it has app bundles.
#![cfg(unix)]

use ajar_core::launcher::scopes::*;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

struct Folders(tempfile::TempDir);
impl Folders {
    fn new() -> Self {
        let f = Self(tempfile::tempdir().unwrap());
        for path in ["Alpha.exe", "Beta.lnk", "Notes.txt", ".Hidden.exe", "Vendor/Nested.exe", "Vendor/Deeper/TooDeep.exe"] {
            f.file(&format!("Apps/{path}"), "");
        }
        f
    }
    fn at(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }
    fn file(&self, path: &str, text: &str) {
        fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
        fs::write(self.at(path), text).unwrap();
    }
    fn paths(&self, scope: &str) -> Vec<String> {
        // The version stands in the file.
        let version = |p: &Path| fs::read_to_string(p).ok().filter(|v| !v.is_empty());
        let found = programs(&self.at(scope), &version);
        found.iter().map(|p| p.strip_prefix(self.0.path()).unwrap().to_str().unwrap().to_owned()).collect()
    }
}

#[test]
fn scanning_keeps_visible_apps_at_the_allowed_depth() {
    let f = Folders::new();
    assert_eq!(f.paths("Apps"), ["Apps/Alpha.exe", "Apps/Beta.lnk", "Apps/Vendor/Nested.exe"]);
    assert_eq!(f.paths("Apps/Vendor/Deeper"), ["Apps/Vendor/Deeper/TooDeep.exe"]);
}
#[test]
fn linked_scopes_keep_their_own_paths() {
    let f = Folders::new();
    symlink(f.at("Apps"), f.at("LinkedApps")).unwrap();
    symlink(f.at("LinkedApps"), f.at("LinkedAgain")).unwrap();
    assert_eq!(f.paths("LinkedApps"), ["LinkedApps/Alpha.exe", "LinkedApps/Beta.lnk", "LinkedApps/Vendor/Nested.exe"]);
    assert_eq!(f.paths("LinkedAgain"), ["LinkedAgain/Alpha.exe", "LinkedAgain/Beta.lnk", "LinkedAgain/Vendor/Nested.exe"]);
    f.file("Replacement/Updated.exe", "");
    fs::remove_file(f.at("LinkedAgain")).unwrap();
    symlink(f.at("Replacement"), f.at("LinkedAgain")).unwrap();
    assert_eq!(f.paths("LinkedAgain"), ["LinkedAgain/Updated.exe"]);
}
#[test]
fn app_links_stay_leaves_and_folder_links_keep_the_rules() {
    let f = Folders::new();
    fs::create_dir(f.at("Links")).unwrap();
    symlink(f.at("Apps/Alpha.exe"), f.at("Links/Renamed.exe")).unwrap();
    assert_eq!(f.paths("Links"), ["Links/Renamed.exe"]);
    assert_eq!(f.paths("Links/Renamed.exe"), ["Links/Renamed.exe"]);
    symlink(f.at("Apps/Vendor"), f.at("Links/Vendor")).unwrap();
    symlink(f.at("Apps/Vendor"), f.at("Links/.HiddenVendor")).unwrap();
    symlink(f.at("Nope"), f.at("Links/Missing")).unwrap();
    assert_eq!(f.paths("Links"), ["Links/Renamed.exe", "Links/Vendor/Nested.exe"]);
    symlink(f.at("Links"), f.at("Links/Back")).unwrap();
    symlink(f.at("Links/Cycle"), f.at("Links/Cycle")).unwrap();
    assert!(f.paths("Links/Cycle").is_empty());
    assert_eq!(f.paths("Links").len(), 2);
    symlink(f.at("Apps/Vendor"), f.at("Links/OtherVendor")).unwrap();
    assert_eq!(f.paths("Links"), ["Links/OtherVendor/Nested.exe", "Links/Renamed.exe", "Links/Vendor/Nested.exe"]);
}
#[test]
fn one_program_can_be_a_scope_and_missing_ones_are_skipped() {
    let f = Folders::new();
    assert_eq!(f.paths("Apps/Alpha.exe"), ["Apps/Alpha.exe"]);
    assert!(f.paths("Apps/Gone.exe").is_empty() && f.paths("Nope").is_empty());
}
#[test]
fn the_newest_version_comes_first_and_then_the_name() {
    let f = Folders::new();
    for (folder, versions, expected) in [
        ("Rising", vec![("A", "9.4"), ("B", "26.6"), ("C", "27.0")], ["C", "B", "A"].as_slice()),
        ("Falling", vec![("A", "27.0"), ("B", "26.6"), ("C", "9.4")], &["A", "B", "C"]),
        ("Ties", vec![("Studio-beta", "26.0"), ("Studio", "26.0")], &["Studio", "Studio-beta"]),
        ("Unreadable", vec![("Aardvark", ""), ("Zebra", "1.0")], &["Zebra", "Aardvark"]),
    ] {
        versions.iter().for_each(|(name, version)| f.file(&format!("{folder}/{name}.exe"), version));
        let expected: Vec<String> = expected.iter().map(|n| format!("{folder}/{n}.exe")).collect();
        assert_eq!(f.paths(folder), expected);
    }
}
#[test]
fn the_list_is_kept_short_and_in_order() {
    let list = |paths: &[&str]| normalize(&paths.iter().map(|p| p.to_string()).collect::<Vec<_>>(), "C:/Users/me");
    assert_eq!(list(&["D:/Apps", "D:/Apps/", "C:/Users/me/Apps", "~/Apps"]), ["D:/Apps", "~/Apps"]);
    assert_eq!(list(&["/B", "/A"]), ["/B", "/A"]);
    assert_eq!(list(&["  ", "/A"]), ["/A"]);
    assert_eq!(normalize(&defaults(), "C:/Users/me"), defaults());
    assert_eq!(expand("~/Apps", "C:/Users/me"), "C:/Users/me/Apps");
}
