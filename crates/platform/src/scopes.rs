//! Puts the apps of every search scope into one list.

use crate::AppInfo;
use ajar_core::launcher::scopes::{expand, programs, START_MENU};
use std::collections::HashSet;
use std::path::Path;

/// One row for each installation, the first scope's.
pub fn gather(
    scopes: &[String],
    home: &str,
    start_menu: impl Fn() -> Vec<AppInfo>,
    version: &dyn Fn(&Path) -> Option<String>,
    describe: impl Fn(&Path) -> Option<AppInfo>,
) -> Vec<AppInfo> {
    let mut out: Vec<AppInfo> = vec![];
    let (mut ids, mut programs_seen) = (HashSet::new(), HashSet::new());
    for scope in scopes {
        let scope = expand(scope, home);
        let found = if scope == START_MENU {
            start_menu()
        } else {
            let found = programs(Path::new(&ajar_core::files::native(&scope)), version);
            // The Start menu may list one program twice, each time with other arguments. A file has none.
            found.iter().filter_map(|p| describe(p)).filter(|a| !programs_seen.contains(&a.identity)).collect()
        };
        for app in found {
            if ids.insert(app.id.to_lowercase()) {
                programs_seen.extend(app.identity.is_some().then(|| app.identity.clone()));
                out.push(app);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, program: &str) -> AppInfo {
        AppInfo { id: id.into(), name: id.into(), identity: Some(program.into()), ..Default::default() }
    }
    #[test]
    fn overlapping_scopes_keep_one_row_for_each_installation() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().to_str().unwrap().replace('\\', "/");
        for name in ["new.exe", "old.exe"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        let list = |scopes: &[&str]| -> Vec<String> {
            let scopes: Vec<String> = scopes.iter().map(|s| s.to_string()).collect();
            // The same browser twice, with two profiles, and a program that also lies in the folder.
            let start = || vec![app("Work", "browser"), app("Home", "browser"), app("Old", "old")];
            let describe = |p: &Path| Some(app(p.to_str()?, p.file_stem()?.to_str()?));
            let all = gather(&scopes, "/home", start, &|_| None, describe);
            all.into_iter().map(|a| Path::new(&a.id).file_name().unwrap().to_str().unwrap().to_owned()).collect()
        };
        assert_eq!(list(&[START_MENU, &folder]), ["Work", "Home", "Old", "new.exe"]);
        assert_eq!(list(&[&folder, &folder]), ["new.exe", "old.exe"]);
        assert_eq!(list(&[&format!("{folder}/old.exe"), &folder]), ["old.exe", "new.exe"]);
        assert!(list(&[]).is_empty());
    }
}
