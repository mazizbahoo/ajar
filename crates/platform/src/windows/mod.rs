//! Windows 11, through documented APIs only.

mod appearance;
mod apps;
mod icons;
mod net;
mod region;
mod settings;
mod shell;
mod windows_of;

use crate::*;
use ::windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};

/// The shell's objects need COM on every thread that touches them. Threads here live briefly.
pub(crate) fn com() {
    thread_local!(static READY: () = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    });
    READY.with(|_| ());
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[derive(Default)]
pub struct Windows {
    watch: std::sync::Mutex<Option<appearance::Watch>>,
}

impl Windows {
    pub fn new() -> Self {
        Self::default()
    }
    /// Calls back on any change of theme, transparency or accent, for as long as this lives.
    pub fn watch_appearance(&self, changed: impl Fn() + Send + Sync + 'static) {
        *self.watch.lock().unwrap() = appearance::Watch::start(changed).ok();
    }
}

impl Platform for Windows {
    fn apps(&self) -> Vec<AppInfo> {
        com();
        apps::installed()
    }
    fn region(&self) -> Region {
        region::read()
    }
    fn download(&self, url: &str, timeout: std::time::Duration) -> std::result::Result<Vec<u8>, NetError> {
        net::download(url, timeout)
    }
    fn settings_pages(&self) -> Vec<AppInfo> {
        settings::pages()
    }
    fn running(&self) -> HashSet<String> {
        windows_of::running()
    }
    fn icon(&self, key: &str, pixels: u32) -> Option<Vec<u8>> {
        com();
        icons::png(key, pixels)
    }
    fn open(&self, target: &str) -> Result<()> {
        com();
        shell::open(target)
    }
    fn reveal(&self, path: &str) -> Result<()> {
        com();
        shell::reveal(path)
    }
    fn quit(&self, identity: &str, mode: QuitMode) -> Result<()> {
        windows_of::quit(identity, mode)
    }
    fn copy_text(&self, text: &str) -> Result<()> {
        shell::copy_text(text)
    }
    fn appearance(&self) -> Appearance {
        appearance::current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_apps_with_names_and_icons() {
        let apps = Windows::new().apps();
        assert!(apps.len() > 5, "only {} apps", apps.len());
        let notepad = apps.iter().find(|a| a.name.eq_ignore_ascii_case("notepad")).or(apps.first()).unwrap();
        assert!(!notepad.target.is_empty());
        let icon = Windows::new().icon(&notepad.id, 48).expect("an icon");
        assert_eq!(&icon[1..4], b"PNG");
    }
    #[test]
    fn copies_text() {
        Windows::new().copy_text("ajar ✓").unwrap();
        assert_eq!(shell::read_text().as_deref(), Some("ajar ✓"));
    }
    #[test]
    fn a_missing_target_is_told_in_one_sentence() {
        let e = Windows::new().open("C:\\nothing\\here.exe").unwrap_err();
        assert!(e.0.ends_with('.') && !e.0.contains('\n'), "{e}");
    }
    #[test]
    fn opens_sees_and_quits_an_app() {
        let w = Windows::new();
        let exe = format!("{}\\System32\\charmap.exe", std::env::var("WINDIR").unwrap());
        w.open(&exe).unwrap();
        let id = exe.to_lowercase();
        let wait = |on: bool| (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            w.running().contains(&id) == on
        });
        assert!(wait(true), "never showed a window: {:?}", w.running());
        w.quit(&id, QuitMode::Polite).unwrap();
        assert!(wait(false), "never closed");
    }
}
