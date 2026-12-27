//! Whether an extension can work on Windows. Most were written for a Mac, and few of them say what they need.

use super::Manifest;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fit {
    /// It says that it runs on Windows.
    Made,
    /// It doesn't say, and nothing of a Mac was found in it.
    Untold,
    /// It says that it needs a Mac.
    MacOnly,
    /// Its code calls on a part of macOS.
    UsesMac,
}
impl Fit {
    pub fn of_platforms(platforms: Option<&[String]>) -> Self {
        match platforms {
            None | Some([]) => Self::Untold,
            Some(all) if all.iter().any(|p| p.eq_ignore_ascii_case("windows")) => Self::Made,
            Some(_) => Self::MacOnly,
        }
    }
    pub fn of(manifest: &Manifest, code: impl IntoIterator<Item = String>) -> Self {
        match Self::of_platforms(manifest.platforms.as_deref()) {
            Self::Untold if code.into_iter().any(|c| uses_mac(&c)) => Self::UsesMac,
            fit => fit,
        }
    }
}

/// Programs and folders only macOS has. A built file holds them as plain text.
const MAC: &[&str] = &[
    "osascript",
    "/usr/bin/open",
    "/usr/sbin/screencapture",
    "/usr/bin/defaults",
    "/usr/bin/pbcopy",
    "/usr/bin/mdfind",
    "/usr/bin/shortcuts",
    "Library/Application Support/",
    "Library/Containers/",
    "Library/Group Containers/",
    "tell application \"",
    "tell application \\\"",
];
pub fn uses_mac(code: &str) -> bool {
    MAC.iter().any(|m| code.contains(m))
}
