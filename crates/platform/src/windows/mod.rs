//! Windows 11, through documented APIs only.

mod appearance;
mod apps;
mod clipboard;
mod icons;
mod input;
mod net;
mod ocr;
mod region;
mod settings;
mod shell;
mod windows_of;

use crate::*;
use ::windows::Win32::System::Com::{
    CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};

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
    fn download(
        &self,
        url: &str,
        timeout: std::time::Duration,
    ) -> std::result::Result<Vec<u8>, NetError> {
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
    fn front_app(&self) -> Option<FrontApp> {
        input::front()
    }
    fn watch_clipboard(&self, changed: Box<dyn Fn() + Send>) -> Box<dyn Send> {
        Box::new(clipboard::Watch::start(changed))
    }
    fn clipboard_change(&self) -> u32 {
        clipboard::change()
    }
    fn read_clipboard(&self) -> Option<Copy> {
        clipboard::read()
    }
    fn write_clipboard(&self, clip: &Clip, marked: bool) -> Result<u32> {
        clipboard::write(clip, marked)
    }
    fn paste(&self, into: &FrontApp, change: u32) -> Result<()> {
        input::paste(into, change)
    }
    fn file_facts(&self, path: &str) -> FileFacts {
        com();
        shell::facts(path)
    }
    fn thumbnail(&self, path: &str, pixels: u32) -> Option<Vec<u8>> {
        com();
        icons::thumbnail(path, pixels)
    }
    fn volatile_folders(&self) -> (Vec<String>, Option<String>) {
        shell::volatile_folders()
    }
    fn recognize_text(&self, path: &str, is_pdf: bool) -> Result<String> {
        // Its results arrive on other threads, which a single-threaded home would have to pump for.
        let path = path.to_owned();
        std::thread::spawn(move || ocr::read(&path, is_pdf))
            .join()
            .unwrap_or_else(|_| unavailable("Text recognition"))
    }
    fn idle_seconds(&self) -> f64 {
        input::idle_seconds()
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
        let notepad = apps
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("notepad"))
            .or(apps.first())
            .unwrap();
        assert!(!notepad.target.is_empty());
        let icon = Windows::new().icon(&notepad.id, 48).expect("an icon");
        assert_eq!(&icon[1..4], b"PNG");
    }
    #[test]
    fn a_file_is_described_and_drawn() {
        let w = Windows::new();
        let dir = std::env::var("WINDIR").unwrap();
        let facts = w.file_facts(&format!("{dir}\\win.ini"));
        assert!(
            facts.exists
                && !facts.is_directory
                && facts.size.is_some()
                && facts.type_name.is_some(),
            "{facts:?}"
        );
        assert!(w.file_facts(&dir).is_directory);
        assert_eq!(w.file_facts("C:\\nothing\\here"), FileFacts::default());
        assert!(w.thumbnail("C:\\nothing\\here.png", 64).is_none());
        let (temporary, packages) = w.volatile_folders();
        assert!(
            temporary
                .iter()
                .chain(&packages)
                .all(|f| f.ends_with('\\') && !f.contains('~')),
            "{temporary:?}"
        );
    }
    #[test]
    fn a_missing_target_is_told_in_one_sentence() {
        let e = Windows::new().open("C:\\nothing\\here.exe").unwrap_err();
        assert!(e.0.ends_with('.') && !e.0.contains('\n'), "{e}");
    }
    #[test]
    fn opens_sees_and_quits_an_app() {
        let w = Windows::new();
        let exe = format!(
            "{}\\System32\\charmap.exe",
            std::env::var("WINDIR").unwrap()
        );
        w.open(&exe).unwrap();
        let id = exe.to_lowercase();
        let wait = |on: bool| {
            (0..100).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                w.running().contains(&id) == on
            })
        };
        assert!(wait(true), "never showed a window: {:?}", w.running());
        w.quit(&id, QuitMode::Polite).unwrap();
        assert!(wait(false), "never closed");
    }
}
