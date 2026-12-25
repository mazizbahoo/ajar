//! A made-up computer: fixed apps, recorded calls. Tests and the browser preview run on it.

use crate::*;
use std::sync::Mutex;

#[derive(Default)]
pub struct Fake {
    /// Every side effect in order, such as `open notepad`.
    pub calls: Mutex<Vec<String>>,
    pub apps: Mutex<Vec<AppInfo>>,
    pub running: Mutex<HashSet<String>>,
    pub appearance: Mutex<Appearance>,
    pub clock: Mutex<Option<f64>>,
    pub region: Mutex<Region>,
    /// What each address answers; any other one is offline.
    pub pages: Mutex<std::collections::HashMap<String, Vec<u8>>>,
}

impl Fake {
    pub fn sample() -> Self {
        let apps = [
            ("Windows Terminal", "console shell cmd powershell"),
            ("Microsoft Edge", "browser web"),
            ("Visual Studio Code", "editor"),
            ("Calculator", ""),
            ("Calendar", ""),
            ("Notepad", "text editor"),
            ("Paint", "draw image"),
            ("Photos", "pictures"),
            ("Snipping Tool", "screenshot"),
            ("Spotify", "music"),
            ("Task Manager", "processes"),
            ("File Explorer", "files folders"),
        ];
        let apps = apps
            .iter()
            .map(|(name, keywords)| AppInfo {
                id: format!("C:\\ProgramData\\Start Menu\\{name}.lnk"),
                name: name.to_string(),
                target: format!("C:\\ProgramData\\Start Menu\\{name}.lnk"),
                identity: Some(name.to_lowercase()),
                keywords: keywords.split_whitespace().map(str::to_owned).collect(),
                installed_at: Some(1.0),
                ..Default::default()
            })
            .collect();
        Self {
            apps: Mutex::new(apps),
            running: Mutex::new(["microsoft edge", "visual studio code"].map(String::from).into()),
            appearance: Mutex::new(Appearance { dark: true, taskbar_dark: true, transparency: true, ..Default::default() }),
            ..Default::default()
        }
    }
    pub fn log(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }
    pub fn take_calls(&self) -> Vec<String> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

impl Platform for Fake {
    fn apps(&self) -> Vec<AppInfo> {
        self.apps.lock().unwrap().clone()
    }
    fn settings_pages(&self) -> Vec<AppInfo> {
        [("Display", "display"), ("Sound", "sound"), ("Bluetooth & devices", "bluetooth"), ("Personalization", "personalization")]
            .iter()
            .map(|(name, page)| AppInfo {
                id: format!("ms-settings:{page}"),
                name: name.to_string(),
                target: format!("ms-settings:{page}"),
                ..Default::default()
            })
            .collect()
    }
    fn running(&self) -> HashSet<String> {
        self.running.lock().unwrap().clone()
    }
    fn icon(&self, _: &str, _: u32) -> Option<Vec<u8>> {
        None
    }
    fn open(&self, target: &str) -> Result<()> {
        self.log(format!("open {target}"));
        Ok(())
    }
    fn reveal(&self, path: &str) -> Result<()> {
        self.log(format!("reveal {path}"));
        Ok(())
    }
    fn quit(&self, identity: &str, mode: QuitMode) -> Result<()> {
        self.log(format!("quit {identity} {mode:?}"));
        self.running.lock().unwrap().remove(identity);
        Ok(())
    }
    fn copy_text(&self, text: &str) -> Result<()> {
        self.log(format!("copy {text}"));
        Ok(())
    }
    fn appearance(&self) -> Appearance {
        self.appearance.lock().unwrap().clone()
    }
    fn region(&self) -> Region {
        self.region.lock().unwrap().clone()
    }
    fn download(&self, url: &str, _: std::time::Duration) -> std::result::Result<Vec<u8>, NetError> {
        self.log(format!("download {url}"));
        self.pages.lock().unwrap().get(url).cloned().ok_or(NetError::Offline)
    }
    fn now(&self) -> f64 {
        self.clock.lock().unwrap().unwrap_or_else(|| {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
        })
    }
}
