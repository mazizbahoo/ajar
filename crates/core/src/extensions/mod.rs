//! Extensions: what one says about itself, what the user set for it, and what its running command shows.
//! Running one is `ajar-app`'s job and that of the Node program under `crates/extension/host`.

pub mod compat;
pub mod library;
pub mod manifest;
pub mod package;
pub mod refresh;
pub mod screen;
pub mod source;
pub mod storage;
pub mod store_page;
pub mod tools;

pub use library::Installed;
pub use manifest::{Argument, Command, Manifest, Mode, Preference, PreferenceKind, Values};

pub const ENTRY_PREFIX: &str = "extension-command:";

/// A command of an extension: `owner.name` and the command's own name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandRef {
    pub extension: String,
    pub command: String,
}
impl CommandRef {
    pub fn new(extension: impl Into<String>, command: impl Into<String>) -> Self {
        Self { extension: extension.into(), command: command.into() }
    }
    pub fn from_entry_id(id: &str) -> Option<Self> {
        Self::from_path(id.strip_prefix(ENTRY_PREFIX)?)
    }
    pub fn from_path(path: &str) -> Option<Self> {
        let (extension, command) = path.split_once('/')?;
        (is_id(extension) && is_name(command)).then(|| Self::new(extension, command))
    }
    pub fn entry_id(&self) -> String {
        format!("{ENTRY_PREFIX}{}", self.path())
    }
    pub fn path(&self) -> String {
        format!("{}/{}", self.extension, self.command)
    }
}

/// Safe as the name of a folder or a file on every system: no separator, no device name's colon, no leading dot.
pub fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}
pub fn is_id(id: &str) -> bool {
    is_name(id) && id.contains('.')
}
/// Whose it is and what it is called, which together no other extension has.
pub fn id_of(owner: &str, name: &str) -> String {
    let clean = |s: &str| -> String {
        let s = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '-' }).collect::<String>();
        s.trim_matches('-').to_owned()
    };
    let or = |s: String, other: &str| if s.is_empty() { other.to_owned() } else { s };
    format!("{}.{}", or(clean(owner), "unknown"), or(clean(name), "extension"))
}
