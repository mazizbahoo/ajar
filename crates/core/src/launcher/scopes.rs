//! The places the launcher looks for apps, listed by the user: the Start menu, folders, and single programs.

use crate::files;
use crate::text::natural_compare;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The shell's own list of what the Start menu and the Microsoft Store installed.
pub const START_MENU: &str = "shell:AppsFolder";

pub fn defaults() -> Vec<String> {
    vec![START_MENU.into()]
}
pub fn expand(scope: &str, home: &str) -> String {
    match scope.trim() {
        START_MENU => START_MENU.into(),
        path => files::expand(path, home),
    }
}
/// Drops blanks and what is listed already, and keeps the order.
pub fn normalize(scopes: &[String], home: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let paths = scopes.iter().filter(|s| !s.trim().is_empty()).map(|s| files::abbreviate(&expand(s, home), home));
    paths.filter(|p| seen.insert(p.clone())).collect()
}

fn is_program(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("lnk"))
}
#[cfg(windows)]
fn is_hidden(item: &std::fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    item.metadata().is_ok_and(|m| m.file_attributes() & 2 != 0)
}
#[cfg(not(windows))]
fn is_hidden(item: &std::fs::DirEntry) -> bool {
    item.file_name().to_string_lossy().starts_with('.')
}

/// Every program one scope points at, one subfolder deep: deeper ones need a scope of their own.
pub fn programs(scope: &Path, version: &dyn Fn(&Path) -> Option<String>) -> Vec<PathBuf> {
    let mut out = vec![];
    if is_program(scope) {
        out.extend(scope.exists().then(|| scope.to_owned()));
    } else {
        walk(scope, 1, &[], version, &mut out);
    }
    out
}
fn walk(folder: &Path, deeper: u32, above: &[PathBuf], version: &dyn Fn(&Path) -> Option<String>, out: &mut Vec<PathBuf>) {
    let Ok(real) = folder.canonicalize() else { return };
    // A link back to a folder this one is in would never end.
    if above.contains(&real) {
        return;
    }
    let Ok(items) = std::fs::read_dir(&real) else { return };
    // Spelled as the scope is, so a link can change its target and the app stays the same one.
    let mut items: Vec<(PathBuf, String)> = items
        .flatten()
        .filter(|i| !is_hidden(i))
        .map(|i| folder.join(i.file_name()))
        .map(|p| (p.clone(), Some(p).filter(|p| is_program(p)).and_then(|p| version(&p)).unwrap_or_default()))
        .collect();
    // Newest first, and by name where that decides nothing.
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    items.sort_by(|(a, va), (b, vb)| natural_compare(vb, va).then_with(|| natural_compare(&stem(a), &stem(b))));
    let above = [above, &[real]].concat();
    for (path, _) in items {
        if is_program(&path) {
            out.push(path);
        } else if deeper > 0 {
            walk(&path, deeper - 1, &above, version, out);
        }
    }
}
