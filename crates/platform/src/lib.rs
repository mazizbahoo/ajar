//! Everything Ajar asks of the operating system. `windows` answers for real, `fake` answers in tests.

pub mod fake;
#[cfg(windows)]
pub mod windows;

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

/// A failure the user can be told about, in one sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

pub fn unavailable<T>(what: &str) -> Result<T> {
    Err(Error(format!("{what} is not available here.")))
}

/// Something the launcher can open: an installed app or a settings page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AppInfo {
    /// Unique and stable: a shortcut path, `appx:<AUMID>` or a settings URI.
    pub id: String,
    pub name: String,
    /// Handed back to `open`.
    pub target: String,
    /// The same product across installs: an AUMID, or the lowercased executable path.
    pub identity: Option<String>,
    /// The executable, where there is one, to tell whether the app is running.
    pub executable: Option<PathBuf>,
    pub version: Option<String>,
    pub folder: Option<String>,
    pub alternate_titles: Vec<String>,
    pub keywords: Vec<String>,
    /// Unix seconds, when the disk knows it.
    pub installed_at: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuitMode {
    /// Ask every window to close, as the user would.
    Polite,
    Force,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Appearance {
    pub dark: bool,
    /// The taskbar's own theme, which the tray icon follows.
    pub taskbar_dark: bool,
    pub transparency: bool,
    pub high_contrast: bool,
    pub reduced_motion: bool,
}

/// How the user's region writes things.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub decimal: String,
    pub grouping: Option<String>,
    /// Digits in the last group, then in each before it where that differs.
    pub primary: usize,
    pub secondary: Option<usize>,
    /// ISO 4217.
    pub currency: Option<String>,
    /// An IANA zone, such as `Europe/Rome`.
    pub zone: String,
    /// 1 is Sunday.
    pub first_weekday: i64,
    /// The days of January a year's first week needs.
    pub first_week_days: i64,
    /// `h:mm tt` or `HH:mm`.
    pub clock: String,
    pub am: String,
    pub pm: String,
}
impl Default for Region {
    fn default() -> Self {
        Self {
            decimal: ".".into(),
            grouping: Some(",".into()),
            primary: 3,
            secondary: None,
            currency: Some("USD".into()),
            zone: "UTC".into(),
            first_weekday: 1,
            first_week_days: 1,
            clock: "h:mm tt".into(),
            am: "AM".into(),
            pm: "PM".into(),
        }
    }
}

/// Why a request came back with nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetError {
    /// The computer has no connection at all.
    Offline,
    TimedOut,
    Failed,
    /// The server answered with this instead of 200.
    Status(u16),
}

pub trait Platform: Send + Sync + 'static {
    fn apps(&self) -> Vec<AppInfo>;
    fn settings_pages(&self) -> Vec<AppInfo>;
    /// Identities, as `AppInfo::identity` spells them, of apps that show a window.
    fn running(&self) -> HashSet<String>;
    /// A PNG for an `Icon::File` key.
    fn icon(&self, key: &str, pixels: u32) -> Option<Vec<u8>>;
    fn open(&self, target: &str) -> Result<()>;
    /// Shows the file selected in its folder.
    fn reveal(&self, path: &str) -> Result<()>;
    fn quit(&self, identity: &str, mode: QuitMode) -> Result<()>;
    fn copy_text(&self, text: &str) -> Result<()>;
    fn appearance(&self) -> Appearance;
    fn region(&self) -> Region;
    /// Reads one small public page over HTTPS.
    fn download(&self, url: &str, timeout: std::time::Duration) -> std::result::Result<Vec<u8>, NetError>;
    /// Unix seconds.
    fn now(&self) -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
    }
}
