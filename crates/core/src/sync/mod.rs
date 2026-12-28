//! Folder sync: what this PC and others keep the same through a folder they share.
//!
//! The app side hands in one `Source` for each kind of item. Everything here is plain logic and plain files.

mod category;
mod files;
mod folder;
mod ledger;
mod session;
mod setup;
mod source;
mod state;

pub use category::{Category, Exclusion, Group};
pub use files::{FileStore, Library};
pub use folder::{Folder, Item, Problem, SCHEMA};
pub use ledger::{Counts, Deletion, Entry, Incoming, Ledger, Overview, Pending};
pub use session::{Arrival, Outcome, Session, Status, StopReason};
pub use setup::setup_features;
pub use source::{Changes, DeviceSource, Source, Versions};
pub use state::{Deferred, State, StateStore};

use crate::files as paths;
use crate::quick_actions::Custom;
use crate::quicklinks::Quicklink;
use crate::settings_file::FileKey;
use crate::snippets::Stored;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Equal bytes, equal version, on every PC.
pub fn version_of(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().flat_map(|b| [b >> 4, b & 15]).map(|d| b"0123456789abcdef"[d as usize] as char).collect()
}

macro_rules! sources {
    ($($id:ident = $raw:literal),* $(,)?) => {
        /// One kind of synced item. The raw text begins every record's name, so it never changes.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum SourceId { $(#[serde(rename = $raw)] $id),* }
        impl SourceId {
            pub const ALL: &'static [SourceId] = &[$(Self::$id),*];
            pub fn raw(self) -> &'static str { match self { $(Self::$id => $raw),* } }
        }
    };
}
sources! {
    Device = "device", Settings = "settings", LauncherShortcuts = "launcherShortcuts", LauncherLists = "launcherLists",
    Snippets = "snippets", Notes = "notes", Quicklinks = "quicklinks", Chats = "chats", ChatPresets = "chatPresets",
    QuickActions = "quickActions", McpServers = "mcpServers", ClipboardText = "clipboardText", ClipboardImages = "clipboardImages",
}
impl SourceId {
    pub fn from_raw(raw: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.raw() == raw)
    }
    /// A PC is always shared. Settings and shortcuts of a kind not known here stay as they are.
    pub fn category(self, key: &str) -> Option<Category> {
        Some(match self {
            Self::Device => return None,
            Self::Settings => return setting_category(key),
            Self::LauncherShortcuts if is_content_shortcut(key) => Category::HotkeysAndAliases,
            Self::LauncherShortcuts => return None,
            Self::LauncherLists => Category::FavoritesAndFallbacks,
            Self::Snippets => Category::Snippets,
            Self::Notes => Category::Notes,
            Self::Quicklinks => Category::Quicklinks,
            Self::Chats => Category::AiChats,
            Self::ChatPresets | Self::QuickActions => Category::AiCommands,
            Self::McpServers => Category::McpServers,
            Self::ClipboardText => Category::ClipboardText,
            Self::ClipboardImages => Category::ClipboardImages,
        })
    }
    /// Hashed, so that a file's name or a path is not to be read off the folder's listing.
    pub fn record_name(self, key: &str) -> String {
        record_name(self.raw(), key)
    }
    pub fn of_record(name: &str) -> Option<Self> {
        Self::from_raw(name.split('.').next()?)
    }
}
fn record_name(source: &str, key: &str) -> String {
    format!("{source}.{}", hex(&Sha256::digest(format!("{source}\0{key}"))[..20]))
}

/// Has no key in settings.json: Windows' own list holds it.
pub const LAUNCH_AT_LOGIN: &str = "general.launchAtLogin";

pub fn setting_category(key: &str) -> Option<Category> {
    if key == LAUNCH_AT_LOGIN { Some(Category::LaunchAtLogin) } else { category_of(FileKey::from_path(key)?) }
}
pub fn synced_settings() -> impl Iterator<Item = &'static str> {
    std::iter::once(LAUNCH_AT_LOGIN).chain(FileKey::ALL.iter().filter(|k| category_of(**k).is_some()).map(|k| k.path()))
}
/// Which category carries each setting. None keeps it on this PC.
pub fn category_of(key: FileKey) -> Option<Category> {
    use FileKey::*;
    Some(match key {
        // A feature is switched on at each PC, and a folder, a scope or a device names this one.
        Language | ApplicationsEnabled | SearchScopes | SystemSettingsEnabled | SystemActionsEnabled | BuiltInCommandsEnabled
        | CustomCommandsEnabled | QuicklinksEnabled | AppleShortcutsEnabled | AiEnabled | FileSearchEnabled | FileSearchScopes
        | NotesEnabled | NotesFolder | SnippetsFolder | NavigationEnabled | WindowManagementEnabled | ClipboardEnabled | EmojiEnabled
        | DictationModel | DictationMicrophone => return None,
        ShowInMenuBar => Category::ShowInMenuBar,
        Appearance | Background | AnimationsEnabled | IconStyle => Category::Appearance,
        InterfaceSize => Category::InterfaceSize,
        CompactMode | ShowWidgetsInCompactMode | CompactBarCommands | WidgetLayout => Category::WindowMode,
        AiSystemPrompt | AiSystemPromptEnabled => Category::AiCommands,
        AiRetention => Category::AiChats,
        DictationMode | DictationPlaysSounds | DictationDestination | DictationAdaptsCapitalization | DictationLiveInsertion
        | DictationIdleRelease | DictationLanguage => Category::Dictation,
        CustomWindowSizes | WindowLayouts | WindowRooms => Category::WindowLayouts,
        LauncherShortcut | DictationShortcut | HyperKey | HyperKeyIncludesShift | HyperKeyQuickPress | Applications | SystemSettings | SystemActions
        | BuiltInCommands | QuicklinkCommands | AiCommands | QuickActionCommands | FileSearchCommands | NotesCommands
        | SnippetsCommands | NavigationCommands | WindowShortcuts | WindowAliases | WindowManagementCommands | ClipboardCommands
        | EmojiCommands | CalendarCommands => Category::HotkeysAndAliases,
        AutomaticallyCheckForUpdates | PopToRootTimeout | EscapeKeyBehavior | AutoSwitchInputSource | OpenOnCursorScreen
        | PaletteDraggable | CalcNumberStyle | LauncherShowsSuggestions | RootSearchSensitivity | CustomCommandsShowInLauncher
        | QuicklinksShowInLauncher | QuicklinkOpensNewWindow | QuicklinkPassesSelectedText | QuicklinkConfirmsBeforeDelete
        | AiWebSearch | AiChoices | AiExpandsReasoning | AiUsageMenuBar | AiUsageAlerts | AiOpensTo | AiNewChatAfter | AiToolRounds
        | QuickActionLanguage | FileSearchIncludesHiddenFiles | FileSearchIgnorePatterns | FileSearchRemovedDefaultPatterns
        | FileSearchShowInLauncher | NotesRendersMarkdown | NotesShowsFormattingBar | NotesShowsInMenuBar | SnippetsShowInLauncher
        | SnippetDefaultAction | MenuSearchDisabledApps | WindowManagementShowInLauncher | WindowGap | WindowCycle
        | WindowWrapsDisplays | WindowKeepsProportions | WindowLayoutsShowInLauncher | WindowRoomsShowInLauncher
        | ClipboardRetention | ClipboardDefaultAction | ClipboardDisabledApps | EmojiSkinTone | EmojiGridColumns
        | CalendarShowInLauncher | CalendarLauncherLimit | CalendarSpan | JoinWindowMinutes | AutoJoinConfirms
        | AutoJoinNamedProvidersOnly | MeetingBrowser | CalendarMenuBarDisplay | MenuBarEvents | MenuBarLinkedEventsOnly
        | CalendarMenuBarHidesWhenEmpty | HideCurrentEvent => Category::OtherSettings,
    })
}

const HOME: &str = "~";
const SNIPPET_KEY: &str = Stored::PREFIX;

/// Rows of content, whose shortcuts settings.json leaves out. A custom command runs code, so it is none of them.
pub fn is_content_shortcut(key: &str) -> bool {
    Quicklink::id_of(key).is_some() || Custom::id_of(key).is_some() || Stored::from_entry_id(key).is_some()
}

/// Keys that name a place on this PC, spelled so that the same item is found on another one: a snippet by its file,
/// and an app of this user alone, which Windows knows by where it is installed.
#[derive(Debug, Clone)]
pub struct EntryKeys {
    snippets: PathBuf,
    home: String,
}
impl EntryKeys {
    pub fn new(snippets: &Path, home: &str) -> Self {
        let home = home.trim_end_matches(['/', '\\']);
        let home = if paths::is_windows(home) { home.replace('/', "\\").to_lowercase() } else { home.into() };
        Self { snippets: snippets.into(), home }
    }
    pub fn portable(&self, key: &str) -> String {
        if let Some(path) = Stored::from_entry_id(key) {
            return match inside(path, &self.snippets.to_string_lossy()) {
                Some(name) => format!("{}{}", Stored::PREFIX, &name[1..]),
                None => key.into(),
            };
        }
        inside(key, &self.home).map_or(key.into(), |rest| format!("{HOME}{rest}"))
    }
    pub fn local(&self, key: &str) -> String {
        match Stored::from_entry_id(key) {
            Some(name) if name.contains(['/', '\\', ':']) => key.into(),
            Some(name) => format!("{}{}", Stored::PREFIX, self.snippets.join(name).to_string_lossy()),
            None => match key.strip_prefix(HOME).filter(|r| r.starts_with(['/', '\\'])) {
                Some(rest) => format!("{}{rest}", self.home),
                None => key.into(),
            },
        }
    }
}
/// What follows the folder, with the slash. Windows doesn't care about the case.
fn inside<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let head = path.get(..folder.len()).filter(|_| !folder.is_empty())?;
    let same = if paths::is_windows(folder) { head.replace('/', "\\").eq_ignore_ascii_case(&folder.replace('/', "\\")) } else { head == folder };
    let rest = &path[folder.len()..];
    (same && rest.len() > 1 && rest.starts_with(['/', '\\'])).then_some(rest)
}

/// A Markdown file's name another PC sent, checked before it may name a file here.
pub fn is_file_name(name: &str) -> bool {
    let bad = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    name.to_lowercase().ends_with(".md") && name.len() > 3 && name.len() < 255 && !name.starts_with('.') && !name.contains(bad)
}
/// Leaves room for what is put behind it: the words, a number and the ending.
pub fn conflict_stem(name: &str) -> String {
    let stem = name.rsplit_once('.').map_or(name, |p| p.0);
    let mut end = stem.len().min(200);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    stem[..end].into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub app_version: String,
    /// Unix seconds.
    pub last_seen: f64,
}
impl Device {
    /// Whole hours, so that starting the app again and again doesn't write the record each time.
    pub fn seen(at: f64) -> f64 {
        (at / 3600.0).floor() * 3600.0
    }
}
