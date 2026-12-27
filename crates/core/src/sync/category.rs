use crate::launcher::tint::IconTint;
use serde::{Deserialize, Serialize};

/// What the Folder Sync page lists. Each one outside `Always` is this PC's own choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    AiCommands, AiChats, Dictation, McpServers, Quicklinks, Notes, Snippets, ClipboardText, ClipboardImages, WindowLayouts,
    LaunchAtLogin, ShowInMenuBar, Appearance, InterfaceSize, WindowMode,
    HotkeysAndAliases, FavoritesAndFallbacks, OtherSettings,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Content,
    General,
    Always,
}
use Category::*;

impl Category {
    pub const ALL: [Self; 18] = [
        AiCommands, AiChats, Dictation, McpServers, Quicklinks, Notes, Snippets, ClipboardText, ClipboardImages, WindowLayouts,
        LaunchAtLogin, ShowInMenuBar, Appearance, InterfaceSize, WindowMode,
        HotkeysAndAliases, FavoritesAndFallbacks, OtherSettings,
    ];
    pub fn raw(self) -> String {
        serde_json::to_value(self).ok().and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default()
    }
    /// Whether there is something of it to sync yet.
    pub fn is_ready(self) -> bool {
        !matches!(self, AiCommands | AiChats | Dictation | McpServers)
    }
    pub fn group(self) -> Group {
        match self {
            LaunchAtLogin | ShowInMenuBar | Appearance | InterfaceSize | WindowMode => Group::General,
            HotkeysAndAliases | FavoritesAndFallbacks | OtherSettings => Group::Always,
            _ => Group::Content,
        }
    }
    pub fn is_optional(self) -> bool {
        self.group() != Group::Always
    }
    /// What is copied can be private, so it syncs only once a PC turns it on.
    pub fn is_opt_in(self) -> bool {
        matches!(self, ClipboardText | ClipboardImages)
    }
    /// Whether the page counts its items: a setting is one value, not a collection.
    pub fn is_counted(self) -> bool {
        self.group() == Group::Content && !matches!(self, Dictation | WindowLayouts)
    }
    pub fn title(self) -> String {
        match self {
            AiCommands => tr!("AI Commands & Presets"),
            AiChats => tr!("AI Chat History"),
            Dictation => tr!("Dictation"),
            McpServers => tr!("MCP Servers"),
            Quicklinks => tr!("Quicklinks"),
            Notes => tr!("Notes"),
            Snippets => tr!("Snippets"),
            ClipboardText => tr!("Clipboard Text"),
            ClipboardImages => tr!("Clipboard Images"),
            WindowLayouts => tr!("Window Layouts"),
            LaunchAtLogin => tr!("Launch at login"),
            ShowInMenuBar => tr!("Show in system tray"),
            Appearance => tr!("Appearance"),
            InterfaceSize => tr!("Interface Size"),
            WindowMode => tr!("Window Mode"),
            HotkeysAndAliases => tr!("Hotkeys & Aliases"),
            FavoritesAndFallbacks => tr!("Favorites & Fallback Order"),
            OtherSettings => tr!("Other Settings"),
        }
    }
    /// A whole feature has its page's icon; a part of one only its tint.
    pub fn tile(self) -> (&'static str, IconTint) {
        use IconTint::*;
        match self {
            AiCommands => ("sparkles", Purple),
            AiChats => ("bubble.left.fill", Purple),
            Dictation => ("waveform", Pink),
            McpServers => ("server.rack", Purple),
            Quicklinks => ("link", Blue),
            Notes => ("text.page.fill", Yellow),
            Snippets => ("curlybraces", Brown),
            ClipboardText => ("text.alignleft", Indigo),
            ClipboardImages => ("photo.fill", Indigo),
            WindowLayouts => ("rectangle.split.2x2.fill", Mint),
            LaunchAtLogin => ("power", Gray),
            ShowInMenuBar => ("menubar.rectangle", Gray),
            Appearance => ("paintbrush.fill", Gray),
            InterfaceSize => ("textformat.size", Gray),
            WindowMode => ("macwindow", Gray),
            HotkeysAndAliases => ("keyboard.fill", Graphite),
            FavoritesAndFallbacks => ("star.fill", Gray),
            OtherSettings => ("gearshape.fill", Gray),
        }
    }
    /// None where the title says it all.
    pub fn detail(self) -> Option<String> {
        Some(match self {
            AiChats => tr!("Attachments stay on the PC they were added on."),
            McpServers => tr!("Credentials stay on each PC, and a new server asks before it runs."),
            Dictation => tr!("The model and microphone stay on each PC."),
            ClipboardImages => tr!("Images take up space in the folder."),
            HotkeysAndAliases => tr!("A shortcut whose app or item isn't on a PC yet waits until it is, and one that clashes there keeps that PC's choice."),
            OtherSettings => tr!("Feature switches, folders and language stay on each PC."),
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exclusion {
    CopiedFiles,
    CustomCommands,
    SearchRanking,
    Credentials,
    OfThisPc,
}
impl Exclusion {
    pub const ALL: [Self; 5] = [Self::CopiedFiles, Self::CustomCommands, Self::SearchRanking, Self::Credentials, Self::OfThisPc];
    pub fn title(self) -> String {
        match self {
            Self::CopiedFiles => tr!("Copied Files"),
            Self::CustomCommands => tr!("Custom Commands"),
            Self::SearchRanking => tr!("Search Ranking"),
            Self::Credentials => tr!("Passwords & API Keys"),
            Self::OfThisPc => tr!("PC-Specific Settings"),
        }
    }
    pub fn tile(self) -> (&'static str, IconTint) {
        match self {
            Self::CopiedFiles => ("doc.on.doc.fill", IconTint::Indigo),
            Self::CustomCommands => ("terminal.fill", IconTint::Graphite),
            Self::SearchRanking => ("magnifyingglass", IconTint::Gray),
            Self::Credentials => ("key.fill", IconTint::Gray),
            Self::OfThisPc => ("desktopcomputer", IconTint::Gray),
        }
    }
    pub fn detail(self) -> String {
        match self {
            Self::CopiedFiles => tr!("History keeps where a copied file is on this PC, not the file."),
            Self::CustomCommands => tr!("They run code, so each PC keeps its own."),
            Self::SearchRanking => tr!("%@ learns what you pick on each PC, so ranking stays there.", crate::brand::NAME),
            Self::Credentials => tr!("API keys and server credentials are never synced."),
            Self::OfThisPc => tr!("Feature switches, permissions, folders, language, search scopes and the palette's position stay on each PC."),
        }
    }
}
