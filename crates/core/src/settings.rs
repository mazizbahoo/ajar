//! Every preference, with the key it is stored under and the value it has when unset.

use crate::launcher::tint::IconTint;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::OnceLock;

macro_rules! settings {
    ($($(#[$m:meta])* $id:ident = $raw:literal, $default:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Key { $($(#[$m])* $id),* }

        impl Key {
            pub const ALL: &'static [Key] = &[$(Self::$id),*];
            /// Spelled out, so renaming a case can never rename a persisted key.
            pub fn raw(self) -> &'static str { match self { $(Self::$id => $raw),* } }
            pub fn from_raw(raw: &str) -> Option<Self> { match raw { $($raw => Some(Self::$id),)* _ => None } }
            pub fn default(self) -> &'static Value {
                static ALL: OnceLock<Vec<Value>> = OnceLock::new();
                let all = ALL.get_or_init(|| vec![$(serde_json::from_str($default).expect($raw)),*]);
                &all[self as usize]
            }
        }
    };
}

settings! {
    ClipboardEnabled = "clipboardEnabled", "true";
    ClipboardTextSearchEnabled = "clipboardTextSearchEnabled", "false";
    ClipboardRetention = "clipboardRetentionDays", "90";
    ClipboardDefaultAction = "clipboardDefaultAction", "\"paste\"";
    ClipboardDisabledApps = "clipboardDisabledApps", "[\"1Password.exe\", \"Bitwarden.exe\", \"KeePass.exe\", \"KeePassXC.exe\"]";
    HyperKey = "hyperKeyPhysicalKey", "\"none\"";
    HyperKeyIncludesShift = "hyperKeyIncludesShift", "true";
    HyperKeyQuickPress = "hyperKeyQuickPress", "\"none\"";
    HyperKeySecureInputCompatibility = "hyperKeySecureInputCompatibility", "false";
    EmojiEnabled = "emojiEnabled", "true";
    EmojiSkinTone = "emojiSkinTone", "\"none\"";
    EmojiGridColumns = "emojiGridColumns", "8";
    ShowInMenuBar = "showInMenuBar", "true";
    AutomaticallyCheckForUpdates = "automaticallyCheckForUpdates", "true";
    PopToRootTimeout = "popToRootTimeout", "0";
    EscapeKeyBehavior = "escapeKeyBehavior", "\"navigateBackOrClose\"";
    Appearance = "appearance", "\"system\"";
    Language = "language", "null";
    CalcNumberStyle = "calculatorNumberStyle", "\"system\"";
    InterfaceSize = "interfaceSize", "\"standard\"";
    CompactMode = "compactMode", "true";
    ShowWidgetsInCompactMode = "showWidgetsInCompactMode", "false";
    CompactBarCommands = "compactBarCommands", "[\"command:clipboard-history\", \"command:search-emoji\", \"command:search-files\", \"command:search-quicklinks\"]";
    WidgetLayout = "widgetLayout", "null";
    WeatherPlace = "weatherPlace", "null";
    WidgetFlight = "widgetFlight", "null";
    SearchScopes = "launcherSearchScopes", "null";
    LauncherShowsSuggestions = "launcherShowsSuggestions", "true";
    RootSearchSensitivity = "rootSearchSensitivity", "\"medium\"";
    OpenOnCursorScreen = "openOnCursorScreen", "true";
    AutoSwitchInputSource = "autoSwitchInputSource", "null";
    PaletteDraggable = "paletteDraggable", "false";
    AnimationsEnabled = "animationsEnabled", "true";
    IconStyle = "iconStyle", "\"system\"";
    PalettePosition = "palettePosition", "{}";
    PaletteExpandedCenterDisplays = "paletteExpandedCenterDisplays", "[]";
    FileSearchEnabled = "fileSearchEnabled", "false";
    FileSearchScopes = "fileSearchScopes", "null";
    FileSearchIgnorePatterns = "fileSearchIgnorePatterns", "[]";
    FileSearchRemovedDefaultPatterns = "fileSearchRemovedDefaultPatterns", "[]";
    FileSearchShowInLauncher = "fileSearchShowInLauncher", "false";
    FileSearchIncludesHiddenFiles = "fileSearchIncludesHiddenFiles", "false";
    NotesEnabled = "notesEnabled", "false";
    NotesRendersMarkdown = "notesRendersMarkdown", "true";
    NotesShowsFormattingBar = "notesShowsFormattingBar", "true";
    NotesShowsInMenuBar = "notesShowsInMenuBar", "false";
    NotesFolder = "notesFolder", "null";
    CustomCommandsEnabled = "customCommandsEnabled", "false";
    CustomCommandsShowInLauncher = "customCommandsShowInLauncher", "true";
    SnippetsEnabled = "snippetsEnabled", "false";
    SnippetsShowInLauncher = "snippetsShowInLauncher", "true";
    SnippetsFolder = "snippetsFolder", "null";
    SnippetDefaultAction = "snippetDefaultAction", "\"paste\"";
    NavigationEnabled = "navigationEnabled", "false";
    MenuSearchDisabledApps = "menuSearchDisabledApps", "[]";
    MenuSearchShowsAppleMenu = "menuSearchShowsAppleMenu", "false";
    WindowManagementEnabled = "windowManagementEnabled", "false";
    WindowManagementShowInLauncher = "windowManagementShowInLauncher", "true";
    WindowGap = "windowManagementGap", "0";
    WindowCycle = "windowManagementCycleMode", "\"off\"";
    WindowWrapsDisplays = "windowManagementWrapDisplays", "true";
    WindowKeepsProportions = "windowManagementKeepProportions", "true";
    WindowLayoutsShowInLauncher = "windowLayoutsShowInLauncher", "true";
    WindowRoomsShowInLauncher = "windowRoomsShowInLauncher", "true";
    QuicklinksEnabled = "quicklinksEnabled", "false";
    QuicklinksShowInLauncher = "quicklinksShowInLauncher", "true";
    QuicklinkOpensNewWindow = "quicklinkOpensNewWindow", "false";
    QuicklinkPassesSelectedText = "quicklinkPassesSelectedText", "false";
    QuicklinkConfirmsBeforeDelete = "quicklinkConfirmsBeforeDelete", "true";
    AppleShortcutsEnabled = "appleShortcutsEnabled", "false";
    CalendarEnabled = "calendarEnabled", "false";
    CalendarShowInLauncher = "calendarShowInLauncher", "true";
    CalendarLauncherLimit = "calendarLauncherLimit", "5";
    CalendarSpan = "calendarSpan", "2";
    JoinWindowMinutes = "joinWindowMinutes", "5";
    AutoJoinMeetings = "autoJoinMeetings", "false";
    AutoJoinConfirms = "autoJoinConfirms", "true";
    AutoJoinNamedProvidersOnly = "autoJoinNamedProvidersOnly", "false";
    CameraPreview = "cameraPreview", "false";
    MeetingBrowser = "meetingBrowser", "null";
    MenuBarEvents = "menuBarEvents", "0";
    CalendarMenuBarDisplay = "calendarMenuBarDisplay", "0";
    MenuBarLinkedEventsOnly = "menuBarLinkedEventsOnly", "true";
    CalendarMenuBarHidesWhenEmpty = "calendarMenuBarHidesWhenEmpty", "false";
    HideCurrentEvent = "hideCurrentEvent", "-1";
    AiEnabled = "aiEnabled", "false";
    AiInstalledProviders = "aiInstalledProviders", "null";
    AiConnections = "aiConnections", "null";
    AiDefaultModel = "aiDefaultModel", "null";
    AiLocalAddress = "aiLocalAddress", "\"http://localhost:11434/v1\"";
    AiWebSearch = "aiWebSearch", "false";
    AiChoices = "aiChoices", "true";
    AiExpandsReasoning = "aiExpandsReasoning", "false";
    AiUsageMenuBar = "aiUsageMenuBar", "false";
    AiUsageAlerts = "aiUsageAlerts", "true";
    AiSystemPrompt = "aiSystemPrompt", "\"\"";
    AiSystemPromptEnabled = "aiSystemPromptEnabled", "true";
    AiRetention = "aiRetentionDays", "-1";
    AiOpensTo = "aiOpensTo", "0";
    AiNewChatAfter = "aiNewChatAfterMinutes", "5";
    AiToolRounds = "aiToolRounds", "25";
    AiShownModels = "aiShownModels", "null";
    AiDisabledRoutes = "aiDisabledRoutes", "[]";
    AiInstalledOverrides = "aiInstalledOverrides", "null";
    McpEnabled = "mcpEnabled", "false";
    McpServers = "mcpServers", "[]";
    QuickActionsEnabled = "quickActionsEnabled", "false";
    QuickActionModel = "quickActionModel", "null";
    QuickActionModelOverrides = "quickActionModelOverrides", "null";
    QuickActionPreviews = "quickActionPreviews", "{}";
    QuickActionInstructions = "quickActionInstructions", "{}";
    QuickActionLanguage = "quickActionLanguage", "\"\"";
    ExtensionsEnabled = "extensionsEnabled", "false";
    ExtensionDeveloperMode = "extensionDeveloperMode", "false";
    ExtensionsShowInLauncher = "extensionsShowInLauncher", "true";
    ExtensionPackageManager = "extensionPackageManager", "\"automatic\"";
    ExtensionSearchPaths = "extensionSearchPaths", "\"\"";
    DictationEnabled = "dictationEnabled", "false";
    DictationMode = "dictationMode", "\"toggle\"";
    DictationModel = "dictationModel", "\"redux\"";
    DictationMicrophone = "dictationMicrophone", "null";
    DictationDestination = "dictationDestination", "\"paste\"";
    DictationAdaptsCapitalization = "dictationAdaptsCapitalization", "true";
    DictationLiveInsertion = "dictationLiveInsertion", "false";
    DictationPlaysSounds = "dictationPlaysSounds", "true";
    DictationIdleRelease = "dictationIdleReleaseMinutes", "1";
    DictationLanguage = "dictationLanguage", "null";
    SettingsFileEnabled = "settingsFileEnabled", "false";
    FolderSyncEnabled = "folderSyncEnabled", "false";
    FolderSyncDisabledCategories = "folderSyncDisabledCategories", "[]";
    FolderSyncOptedInCategories = "folderSyncOptedInCategories", "[]";
    AllowedDeepLinks = "allowedDeepLinks", "[]";
    // Ours: the one setting the original does not have.
    Background = "background", "\"followWindows\"";
    LaunchAtLogin = "launchAtLogin", "false";
    FolderSyncPath = "folderSyncPath", "null";
}

/// The persisted key-value store every feature's small state lives in, the original's user defaults.
#[derive(Debug, Default, Clone)]
pub struct Defaults {
    map: Map<String, Value>,
    /// Moves on every write, so the owner knows when to save.
    pub revision: u64,
}

impl Defaults {
    pub fn from_json(json: &str) -> Self {
        let map = match serde_json::from_str(json) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        };
        Self { map, revision: 0 }
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(&self.map).unwrap_or_default()
    }
    pub fn raw(&self, key: &str) -> Option<&Value> {
        self.map.get(key)
    }
    pub fn set_raw(&mut self, key: &str, value: Value) {
        if value.is_null() {
            return self.remove_raw(key);
        }
        if self.map.get(key) != Some(&value) {
            self.map.insert(key.to_owned(), value);
            self.revision += 1;
        }
    }
    pub fn remove_raw(&mut self, key: &str) {
        if self.map.shift_remove(key).is_some() {
            self.revision += 1;
        }
    }
    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.map.keys()
    }

    /// The stored value when it has the default's shape, else the default.
    pub fn get(&self, key: Key) -> &Value {
        let default = key.default();
        match self.map.get(key.raw()) {
            Some(v) if default.is_null() || std::mem::discriminant(v) == std::mem::discriminant(default) => v,
            _ => default,
        }
    }
    pub fn is_set(&self, key: Key) -> bool {
        self.map.contains_key(key.raw())
    }
    pub fn set(&mut self, key: Key, value: impl Into<Value>) {
        self.set_raw(key.raw(), value.into());
    }
    pub fn bool(&self, key: Key) -> bool {
        self.get(key).as_bool().unwrap_or(false)
    }
    pub fn int(&self, key: Key) -> i64 {
        self.get(key).as_i64().unwrap_or(0)
    }
    pub fn str(&self, key: Key) -> &str {
        self.get(key).as_str().unwrap_or("")
    }
    pub fn opt_str(&self, key: Key) -> Option<&str> {
        self.get(key).as_str().filter(|s| !s.is_empty())
    }
    pub fn list(&self, key: Key) -> Vec<String> {
        strings(self.get(key))
    }
    pub fn raw_list(&self, key: &str) -> Vec<String> {
        self.map.get(key).map(strings).unwrap_or_default()
    }
    pub fn set_list<S: Into<String>>(&mut self, key: &str, items: impl IntoIterator<Item = S>) {
        self.set_raw(key, Value::Array(items.into_iter().map(|s| Value::String(s.into())).collect()));
    }
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()
}

macro_rules! tabs {
    ($($id:ident = $slug:literal, $title:literal, $symbol:literal, $tint:ident;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub enum SettingsTab { $(#[serde(rename = $slug)] $id),* }
        impl SettingsTab {
            pub const ALL: &'static [SettingsTab] = &[$(Self::$id),*];
            /// `ajar://settings/<slug>`; spelled out, so renaming a case never breaks a saved link.
            pub fn slug(self) -> &'static str { match self { $(Self::$id => $slug),* } }
            pub fn from_slug(slug: &str) -> Option<Self> { match slug { $($slug => Some(Self::$id),)* _ => None } }
            pub fn title(self) -> &'static str { match self { $(Self::$id => $title),* } }
            pub fn symbol(self) -> &'static str { match self { $(Self::$id => $symbol),* } }
            pub fn tint(self) -> IconTint { match self { $(Self::$id => IconTint::$tint),* } }
        }
    };
}

tabs! {
    General = "general", "General", "switch.2", Gray;
    FolderSync = "folder-sync", "Folder Sync", "icloud.fill", Cyan;
    Applications = "applications", "Applications", "square.grid.2x2.fill", Cyan;
    SystemSettings = "system-settings", "System Settings", "gearshape.fill", Gray;
    SystemActions = "system-actions", "System Actions", "bolt.fill", Orange;
    Commands = "commands", "Commands", "terminal.fill", Graphite;
    Quicklinks = "quicklinks", "Quicklinks", "link", Blue;
    AppleShortcuts = "power-automate", "Power Automate", "square.2.layers.3d.fill", Pink;
    Fallbacks = "fallbacks", "Fallbacks", "arrow.turn.down.right", Gray;
    Widgets = "widgets", "Widgets", "rectangle.3.group.fill", Indigo;
    Clipboard = "clipboard", "Clipboard", "list.clipboard.fill", Indigo;
    Snippets = "snippets", "Snippets", "curlybraces", Brown;
    FileSearch = "file-search", "File Search", "doc.text.magnifyingglass", Blue;
    WindowManagement = "window-management", "Window Management", "macwindow", Mint;
    Navigation = "navigation", "Navigation", "arrow.left.arrow.right", Graphite;
    Notes = "notes", "Notes", "text.page.fill", Yellow;
    Calendar = "calendar", "Calendar", "calendar", Red;
    Emoji = "emoji", "Emoji & Symbols", "face.smiling.inverse", Orange;
    Dictation = "dictation", "Dictation", "waveform", Pink;
    Ai = "ai", "AI", "sparkles", Purple;
    QuickActions = "quick-actions", "Quick Actions", "wand.and.sparkles", Indigo;
    Extensions = "extensions", "Extensions", "puzzlepiece.extension.fill", Green;
    Permissions = "permissions", "Permissions", "lock.shield.fill", Blue;
    Backup = "backup", "Backup", "arrow.up.arrow.down.circle.fill", Cyan;
    About = "about", "About", "info.circle.fill", Gray;
}

/// The sidebar, in display order.
pub const SETTINGS_SECTIONS: &[(&str, &[SettingsTab])] = {
    use SettingsTab::*;
    &[
        ("General", &[General, FolderSync, Permissions]),
        ("Launcher", &[Applications, SystemSettings, SystemActions, Commands, Quicklinks, AppleShortcuts, Fallbacks, Widgets]),
        ("Features", &[
            Clipboard, Snippets, FileSearch, WindowManagement, Navigation, Notes, Calendar, Emoji, Dictation, Ai,
            QuickActions, Extensions,
        ]),
        ("Advanced", &[Backup, About]),
    ]
};
