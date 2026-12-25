//! What every system needs to run a user's command.

use ajar_core::custom_commands::shell::Launch;
use ajar_core::tr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub launch: Launch,
    /// Where it starts. None is the home folder.
    pub folder: Option<String>,
}

/// Ends a shown run. Only the user's own button sets it: letting go of it leaves the command running.
#[derive(Default)]
pub struct Stop {
    is_set: AtomicBool,
    act: Mutex<Option<Box<dyn Fn() + Send>>>,
}
impl Stop {
    pub fn set(&self) {
        let act = self.act.lock().unwrap();
        if !self.is_set.swap(true, Ordering::SeqCst) {
            if let Some(act) = &*act {
                act();
            }
        }
    }
    pub fn is_set(&self) -> bool {
        self.is_set.load(Ordering::SeqCst)
    }
    /// What stopping does, at once if it was asked for already.
    pub fn on_set(&self, f: impl Fn() + Send + 'static) {
        let mut act = self.act.lock().unwrap();
        if self.is_set() {
            f();
        }
        *act = Some(Box::new(f));
    }
}

/// Refuses a folder that has gone: running somewhere unexpected is worse than not running.
pub fn folder(path: Option<&str>, home: &str) -> Result<String, String> {
    let Some(path) = path.filter(|p| !p.is_empty()) else { return Ok(home.into()) };
    let full = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => format!("{home}{rest}"),
        _ => path.into(),
    };
    if std::path::Path::new(&full).is_dir() {
        Ok(full)
    } else {
        Err(tr!("The folder “%@” no longer exists.", path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_folder_that_has_gone_is_reported_and_a_file_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_str().unwrap();
        std::fs::write(dir.path().join("hosts"), "").unwrap();
        std::fs::create_dir(dir.path().join("sites")).unwrap();
        assert_eq!(folder(None, home).as_deref(), Ok(home));
        assert_eq!(folder(Some("~/"), home), Ok(format!("{home}/")));
        assert_eq!(folder(Some("~/sites"), home), Ok(format!("{home}/sites")));
        assert_eq!(folder(Some("/nope/not/there"), home), Err("The folder “/nope/not/there” no longer exists.".into()));
        assert!(folder(Some("~/hosts"), home).is_err());
    }
    #[test]
    fn stopping_early_still_stops() {
        let stop = Stop::default();
        stop.set();
        let (told, heard) = std::sync::mpsc::channel();
        stop.on_set(move || told.send(()).unwrap());
        assert!(heard.try_recv().is_ok());
    }
}
