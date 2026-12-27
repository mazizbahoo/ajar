//! Everything a person made, in one file: what goes in, what stays out, and what is said after a way back in.

pub mod archive;
pub mod raycast;
pub mod report;
pub mod settings;

use crate::launcher::tint::IconTint;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Configuration,
    Clipboard,
    Snippets,
    Notes,
    Quicklinks,
    CustomCommands,
    WindowManagement,
    Learning,
}
impl Category {
    /// As every list of them shows them.
    pub const ALL: [Self; 8] = {
        use Category::*;
        [Configuration, Clipboard, Snippets, Notes, Quicklinks, CustomCommands, WindowManagement, Learning]
    };
    /// Settings last: its favorites and aliases may name something another one brings.
    pub const SLICES: [Self; 4] = [Self::Quicklinks, Self::CustomCommands, Self::WindowManagement, Self::Configuration];
    pub fn label(self) -> String {
        match self {
            Self::Configuration => tr!("Settings & Shortcuts"),
            Self::Clipboard => tr!("Clipboard History"),
            Self::Snippets => tr!("Snippets"),
            Self::Notes => tr!("Notes"),
            Self::Quicklinks => tr!("Quicklinks"),
            Self::CustomCommands => tr!("Custom Commands"),
            Self::WindowManagement => tr!("Window Management"),
            Self::Learning => tr!("Launcher Learning"),
        }
    }
    pub fn tile(self) -> (&'static str, IconTint) {
        match self {
            Self::Configuration => ("slider.horizontal.3", IconTint::Gray),
            Self::Clipboard => ("list.clipboard.fill", IconTint::Indigo),
            Self::Snippets => ("curlybraces", IconTint::Brown),
            Self::Notes => ("text.page.fill", IconTint::Yellow),
            Self::Quicklinks => ("link", IconTint::Blue),
            Self::CustomCommands => ("terminal.fill", IconTint::Graphite),
            Self::WindowManagement => ("macwindow", IconTint::Mint),
            Self::Learning => ("chart.line.uptrend.xyaxis", IconTint::Gray),
        }
    }
    /// Its file in the archive, or its folder.
    pub fn place(self) -> &'static str {
        match self {
            Self::Configuration => "settings.json",
            Self::Clipboard => "clipboard",
            Self::Snippets => "snippets",
            Self::Notes => "notes",
            Self::Quicklinks => "quicklinks.json",
            Self::CustomCommands => "custom-commands.json",
            Self::WindowManagement => "window-management.json",
            Self::Learning => "learning",
        }
    }
    /// None where a number would say nothing.
    pub fn count(self, n: usize) -> Option<String> {
        match self {
            Self::Configuration => None,
            Self::Clipboard => Some(counted!(n, "%@ clip", "%@ clips")),
            Self::Snippets => Some(counted!(n, "%@ snippet", "%@ snippets")),
            Self::Notes => Some(counted!(n, "%@ note", "%@ notes")),
            Self::Quicklinks => Some(counted!(n, "%@ quicklink", "%@ quicklinks")),
            Self::CustomCommands => Some(counted!(n, "%@ custom command", "%@ custom commands")),
            Self::WindowManagement => Some(counted!(n, "%@ layout, room or size", "%@ layouts, rooms and sizes")),
            Self::Learning => Some(counted!(n, "%@ record", "%@ records")),
        }
    }
}

/// What is left out on purpose, listed so that nothing looks forgotten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exclusion {
    QuickActions,
    ChatPresets,
    ChatHistory,
    McpServers,
    Dictation,
    Credentials,
}
impl Exclusion {
    pub const ALL: [Self; 6] =
        [Self::QuickActions, Self::ChatPresets, Self::ChatHistory, Self::McpServers, Self::Dictation, Self::Credentials];
    pub fn title(self) -> String {
        match self {
            Self::QuickActions => tr!("Quick Actions"),
            Self::ChatPresets => tr!("Chat Presets"),
            Self::ChatHistory => tr!("AI Chat History"),
            Self::McpServers => tr!("MCP Servers"),
            Self::Dictation => tr!("Dictation"),
            Self::Credentials => tr!("Passwords & API Keys"),
        }
    }
    pub fn tile(self) -> (&'static str, IconTint) {
        match self {
            Self::QuickActions => ("wand.and.sparkles", IconTint::Indigo),
            Self::ChatPresets => ("text.bubble.fill", IconTint::Purple),
            Self::ChatHistory => ("bubble.left.fill", IconTint::Purple),
            Self::McpServers => ("server.rack", IconTint::Purple),
            Self::Dictation => ("waveform", IconTint::Pink),
            Self::Credentials => ("key.fill", IconTint::Gray),
        }
    }
    pub fn detail(self) -> String {
        match self {
            Self::QuickActions => tr!("An import must never change what an action does to your text."),
            Self::ChatPresets => tr!("Standing instructions must never arrive on another PC unread."),
            Self::ChatHistory => tr!("Conversations stay on the PC that had them."),
            Self::McpServers => tr!("A server runs code and depends on credentials saved on this PC."),
            Self::Dictation => tr!("Models and microphone access belong to this PC."),
            Self::Credentials => tr!("Kept in this PC’s Credential Manager and never written to a file."),
        }
    }
}

/// The archive's table of contents, which a reader must agree with before it touches anything else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    /// A reader takes only its own number. Not a place to convert older ones from.
    pub format: i64,
    /// For a person who looks into the file; nothing depends on it.
    pub app_version: String,
    /// Unix seconds.
    pub created_at: f64,
    /// A category that is missing here is not in the file.
    pub counts: BTreeMap<Category, usize>,
}
impl Manifest {
    pub const FORMAT: i64 = 1;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupError {
    /// No archive of ours, or a damaged one.
    Unreadable,
    OtherFormat(i64),
    Unwritable(String),
    ClipboardUnavailable,
    QuicklinksUnavailable,
    Folder(String, String),
}
impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let name = crate::brand::NAME;
        f.write_str(&match self {
            Self::Unreadable => tr!("This file isn’t a backup made by %@, or it’s damaged.", name),
            Self::OtherFormat(found) => tr!(
                "This backup was made by a different version of %@ (format %@, expected %@). Export again from the PC that has your setup.",
                name,
                found.to_string(),
                Manifest::FORMAT.to_string()
            ),
            Self::Unwritable(why) => tr!("Couldn’t write the backup file: %@", why),
            Self::ClipboardUnavailable => tr!("Couldn’t read Clipboard History."),
            Self::QuicklinksUnavailable => crate::quicklinks::QuicklinkError::StorageUnavailable.to_string(),
            Self::Folder(folder, why) => tr!("Couldn’t read %@: %@", folder, why),
        })
    }
}
