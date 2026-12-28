//! Every key the file has, in its order, and what may stand there.

use crate::dictation::Language;
use crate::files;
use crate::hotkeys::HotKeyAction;
use crate::launcher::scopes;
use crate::launcher::{CommandId, Kind};
use crate::settings::{Defaults, Key, SettingsTab};
use crate::widgets::Layout;
use serde_json::Value;

const HYPER_KEYS: &[&str] =
    &["none", "capsLock", "leftControl", "rightControl", "leftAlt", "rightAlt", "leftShift", "rightShift", "leftWin", "rightWin"];
const DICTATION_MODELS: &[&str] = &["redux", "ultra", "qwen-0.6b"];
const QUICK_PRESSES: &[&str] = &["none", "originalKey", "escape"];

/// Where a key's value lives and which values it takes.
#[derive(Debug, Clone, Copy)]
pub enum Rule {
    Bool(Key),
    Text(Key),
    /// Text, or null for none.
    Maybe(Key),
    /// All or nothing: a wrong one in it would otherwise make the list shorter without a word.
    List(Key),
    OneOf(Key, &'static [&'static str]),
    Number(Key, &'static [i64]),
    Range(Key, i64, i64),
    /// Numbers, and words for those that mean something else.
    Special(Key, &'static [i64], &'static [(&'static str, i64)]),
    /// Absolute or under `~/`; null is the usual place.
    Folder(Key),
    Scopes,
    CompactBar,
    Widgets,
    SpokenLanguage,
    Shortcut(&'static str),
    Category(Kind),
    Apps,
    Panes,
    SystemActions,
    /// The commands one page of Settings lists.
    Commands(Option<SettingsTab>),
    WindowShortcuts,
    WindowAliases,
    WindowSizes,
    WindowLayouts,
    WindowRooms,
}

macro_rules! keys {
    ($($id:ident = $path:literal, $rule:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum FileKey { $($id),* }
        impl FileKey {
            pub const ALL: &'static [FileKey] = &[$(Self::$id),*];
            pub fn path(self) -> &'static str { match self { $(Self::$id => $path),* } }
            pub fn from_path(path: &str) -> Option<Self> { match path { $($path => Some(Self::$id),)* _ => None } }
            pub fn rule(self) -> Rule {
                use Rule::*;
                match self { $(Self::$id => $rule),* }
            }
        }
    };
}

keys! {
    LauncherShortcut = "general.launcherShortcut", Shortcut("hotkey.togglePalette");
    ShowInMenuBar = "general.showInMenuBar", Bool(Key::ShowInMenuBar);
    AutomaticallyCheckForUpdates = "general.automaticallyCheckForUpdates", Bool(Key::AutomaticallyCheckForUpdates);
    PopToRootTimeout = "general.popToRootSeconds", Number(Key::PopToRootTimeout, &[0, 5, 15, 30, 60, 90]);
    EscapeKeyBehavior = "general.escapeKeyBehavior", OneOf(Key::EscapeKeyBehavior, &["navigateBackOrClose", "closeAndPopToRoot"]);
    AutoSwitchInputSource = "general.autoSwitchInputSource", Maybe(Key::AutoSwitchInputSource);
    Language = "general.language", OneOf(Key::Language, &["en", "de", "es", "fr", "ja", "ko", "pt", "ru", "zh-Hans"]);
    Appearance = "appearance.theme", OneOf(Key::Appearance, &["system", "light", "dark"]);
    Background = "appearance.background", OneOf(Key::Background, &["followWindows", "translucent", "solid"]);
    AnimationsEnabled = "appearance.animations", Bool(Key::AnimationsEnabled);
    IconStyle = "appearance.iconStyle", OneOf(Key::IconStyle, &["system", "colorful"]);
    InterfaceSize = "appearance.interfaceSize", OneOf(Key::InterfaceSize, &["standard", "large", "larger"]);
    CompactMode = "appearance.compactMode", Bool(Key::CompactMode);
    ShowWidgetsInCompactMode = "appearance.showWidgetsInCompactMode", Bool(Key::ShowWidgetsInCompactMode);
    WidgetLayout = "appearance.widgets", Widgets;
    CompactBarCommands = "appearance.compactBarCommands", CompactBar;
    OpenOnCursorScreen = "appearance.followCursorAcrossDisplays", Bool(Key::OpenOnCursorScreen);
    PaletteDraggable = "appearance.dragToReposition", Bool(Key::PaletteDraggable);
    HyperKey = "hyperKey.key", OneOf(Key::HyperKey, HYPER_KEYS);
    HyperKeyIncludesShift = "hyperKey.includesShift", Bool(Key::HyperKeyIncludesShift);
    HyperKeyQuickPress = "hyperKey.quickPress", OneOf(Key::HyperKeyQuickPress, QUICK_PRESSES);
    CalcNumberStyle = "calculator.numberStyle", OneOf(Key::CalcNumberStyle, &["system", "english"]);
    LauncherShowsSuggestions = "search.showsSuggestions", Bool(Key::LauncherShowsSuggestions);
    RootSearchSensitivity = "search.sensitivity", OneOf(Key::RootSearchSensitivity, &["low", "medium", "high"]);
    ApplicationsEnabled = "applications.enabled", Category(Kind::Application);
    SearchScopes = "applications.searchScopes", Scopes;
    Applications = "applications.apps", Apps;
    SystemSettingsEnabled = "systemSettings.enabled", Category(Kind::SystemSettings);
    SystemSettings = "systemSettings.panes", Panes;
    SystemActionsEnabled = "systemActions.enabled", Category(Kind::SystemAction);
    SystemActions = "systemActions.actions", SystemActions;
    BuiltInCommandsEnabled = "commands.builtInEnabled", Category(Kind::Command);
    BuiltInCommands = "commands.builtIn", Commands(None);
    CustomCommandsEnabled = "commands.enabled", Bool(Key::CustomCommandsEnabled);
    CustomCommandsShowInLauncher = "commands.showInLauncher", Bool(Key::CustomCommandsShowInLauncher);
    QuicklinksEnabled = "quicklinks.enabled", Bool(Key::QuicklinksEnabled);
    QuicklinksShowInLauncher = "quicklinks.showInLauncher", Bool(Key::QuicklinksShowInLauncher);
    QuicklinkOpensNewWindow = "quicklinks.opensNewWindow", Bool(Key::QuicklinkOpensNewWindow);
    QuicklinkPassesSelectedText = "quicklinks.passesSelectedText", Bool(Key::QuicklinkPassesSelectedText);
    QuicklinkConfirmsBeforeDelete = "quicklinks.confirmsBeforeDelete", Bool(Key::QuicklinkConfirmsBeforeDelete);
    QuicklinkCommands = "quicklinks.commands", Commands(Some(SettingsTab::Quicklinks));
    AppleShortcutsEnabled = "appleShortcuts.enabled", Bool(Key::AppleShortcutsEnabled);
    AiEnabled = "ai.enabled", Bool(Key::AiEnabled);
    AiWebSearch = "ai.webSearch", Bool(Key::AiWebSearch);
    AiChoices = "ai.choices", Bool(Key::AiChoices);
    AiExpandsReasoning = "ai.expandsReasoning", Bool(Key::AiExpandsReasoning);
    AiUsageMenuBar = "ai.usageMenuBar", Bool(Key::AiUsageMenuBar);
    AiUsageAlerts = "ai.usageAlerts", Bool(Key::AiUsageAlerts);
    AiSystemPrompt = "ai.systemPrompt", Text(Key::AiSystemPrompt);
    AiSystemPromptEnabled = "ai.systemPromptEnabled", Bool(Key::AiSystemPromptEnabled);
    AiRetention = "ai.retentionDays", Special(Key::AiRetention, &[7, 30, 90], &[("forever", -1)]);
    AiOpensTo = "ai.opensTo", Special(Key::AiOpensTo, &[], &[("recent", 0), ("newConversation", 1)]);
    AiNewChatAfter = "ai.newChatAfterMinutes", Special(Key::AiNewChatAfter, &[2, 5, 10, 30], &[("never", -1)]);
    AiToolRounds = "ai.toolRounds", Special(Key::AiToolRounds, &[10, 25, 50, 100], &[("unlimited", -1)]);
    AiCommands = "ai.commands", Commands(Some(SettingsTab::Ai));
    QuickActionLanguage = "quickActions.targetLanguage", Text(Key::QuickActionLanguage);
    QuickActionCommands = "quickActions.commands", Commands(Some(SettingsTab::QuickActions));
    DictationMode = "dictation.mode", OneOf(Key::DictationMode, &["pushToTalk", "toggle"]);
    DictationShortcut = "dictation.shortcut", Shortcut("hotkey.dictation");
    DictationPlaysSounds = "dictation.playsSounds", Bool(Key::DictationPlaysSounds);
    DictationModel = "dictation.model", OneOf(Key::DictationModel, DICTATION_MODELS);
    DictationMicrophone = "dictation.microphone", Maybe(Key::DictationMicrophone);
    DictationDestination = "dictation.destination", OneOf(Key::DictationDestination, &["paste", "copy", "both"]);
    DictationAdaptsCapitalization = "dictation.adaptsCapitalization", Bool(Key::DictationAdaptsCapitalization);
    DictationLiveInsertion = "dictation.liveInsertion", Bool(Key::DictationLiveInsertion);
    DictationIdleRelease = "dictation.releaseAfterMinutes", Number(Key::DictationIdleRelease, &[0, 1, 2, 5, 10, 15, 20, 30, 60]);
    DictationLanguage = "dictation.language", SpokenLanguage;
    FileSearchEnabled = "fileSearch.enabled", Bool(Key::FileSearchEnabled);
    FileSearchScopes = "fileSearch.scopes", List(Key::FileSearchScopes);
    FileSearchIncludesHiddenFiles = "fileSearch.includesHiddenFiles", Bool(Key::FileSearchIncludesHiddenFiles);
    FileSearchIgnorePatterns = "fileSearch.ignorePatterns", List(Key::FileSearchIgnorePatterns);
    FileSearchRemovedDefaultPatterns = "fileSearch.removedDefaultPatterns", List(Key::FileSearchRemovedDefaultPatterns);
    FileSearchShowInLauncher = "fileSearch.showInLauncher", Bool(Key::FileSearchShowInLauncher);
    FileSearchCommands = "fileSearch.commands", Commands(Some(SettingsTab::FileSearch));
    NotesEnabled = "notes.enabled", Bool(Key::NotesEnabled);
    NotesRendersMarkdown = "notes.rendersMarkdown", Bool(Key::NotesRendersMarkdown);
    NotesShowsFormattingBar = "notes.showsFormattingBar", Bool(Key::NotesShowsFormattingBar);
    NotesShowsInMenuBar = "notes.showsInMenuBar", Bool(Key::NotesShowsInMenuBar);
    NotesFolder = "notes.folder", Folder(Key::NotesFolder);
    NotesCommands = "notes.commands", Commands(Some(SettingsTab::Notes));
    SnippetsShowInLauncher = "snippets.showInLauncher", Bool(Key::SnippetsShowInLauncher);
    SnippetsFolder = "snippets.folder", Folder(Key::SnippetsFolder);
    SnippetDefaultAction = "snippets.defaultAction", OneOf(Key::SnippetDefaultAction, &["paste", "copy"]);
    SnippetsCommands = "snippets.commands", Commands(Some(SettingsTab::Snippets));
    NavigationEnabled = "navigation.enabled", Bool(Key::NavigationEnabled);
    MenuSearchDisabledApps = "navigation.menuSearchDisabledApps", List(Key::MenuSearchDisabledApps);
    NavigationCommands = "navigation.commands", Commands(Some(SettingsTab::Navigation));
    WindowManagementEnabled = "windowManagement.enabled", Bool(Key::WindowManagementEnabled);
    WindowManagementShowInLauncher = "windowManagement.showInLauncher", Bool(Key::WindowManagementShowInLauncher);
    WindowGap = "windowManagement.gap", Range(Key::WindowGap, 0, 64);
    WindowCycle = "windowManagement.cycle", OneOf(Key::WindowCycle, &["off", "sizes", "displays"]);
    WindowWrapsDisplays = "windowManagement.wrapDisplays", Bool(Key::WindowWrapsDisplays);
    WindowKeepsProportions = "windowManagement.keepProportions", Bool(Key::WindowKeepsProportions);
    WindowLayoutsShowInLauncher = "windowManagement.layoutsShowInLauncher", Bool(Key::WindowLayoutsShowInLauncher);
    WindowRoomsShowInLauncher = "windowManagement.roomsShowInLauncher", Bool(Key::WindowRoomsShowInLauncher);
    WindowShortcuts = "windowManagement.shortcuts", WindowShortcuts;
    WindowAliases = "windowManagement.aliases", WindowAliases;
    CustomWindowSizes = "windowManagement.customSizes", WindowSizes;
    WindowLayouts = "windowManagement.layouts", WindowLayouts;
    WindowRooms = "windowManagement.rooms", WindowRooms;
    WindowManagementCommands = "windowManagement.commands", Commands(Some(SettingsTab::WindowManagement));
    ClipboardEnabled = "clipboard.enabled", Bool(Key::ClipboardEnabled);
    ClipboardRetention = "clipboard.retentionDays", Special(Key::ClipboardRetention, &[1, 7, 30, 90, 180, 365], &[("forever", -1)]);
    ClipboardDefaultAction = "clipboard.defaultAction", OneOf(Key::ClipboardDefaultAction, &["paste", "copy", "pastePlainText"]);
    ClipboardDisabledApps = "clipboard.disabledApps", List(Key::ClipboardDisabledApps);
    ClipboardCommands = "clipboard.commands", Commands(Some(SettingsTab::Clipboard));
    EmojiEnabled = "emoji.enabled", Bool(Key::EmojiEnabled);
    EmojiSkinTone = "emoji.skinTone", OneOf(Key::EmojiSkinTone, &["none", "light", "mediumLight", "medium", "mediumDark", "dark"]);
    EmojiGridColumns = "emoji.gridColumns", Number(Key::EmojiGridColumns, &[6, 7, 8, 9, 10]);
    EmojiCommands = "emoji.commands", Commands(Some(SettingsTab::Emoji));
    CalendarShowInLauncher = "calendar.showInLauncher", Bool(Key::CalendarShowInLauncher);
    CalendarLauncherLimit = "calendar.launcherLimit", Special(Key::CalendarLauncherLimit, &[1, 3, 5], &[("all", 0)]);
    CalendarSpan = "calendar.span", Special(Key::CalendarSpan, &[], &[("today", 1), ("todayAndTomorrow", 2), ("nextSevenDays", 7)]);
    JoinWindowMinutes = "calendar.joinWindowMinutes", Number(Key::JoinWindowMinutes, &[1, 2, 5, 10, 15]);
    AutoJoinConfirms = "calendar.autoJoinConfirms", Bool(Key::AutoJoinConfirms);
    AutoJoinNamedProvidersOnly = "calendar.autoJoinNamedProvidersOnly", Bool(Key::AutoJoinNamedProvidersOnly);
    MeetingBrowser = "calendar.meetingBrowser", Maybe(Key::MeetingBrowser);
    CalendarMenuBarDisplay = "calendar.menuBar", Special(Key::CalendarMenuBarDisplay, &[], &[("disabled", 0), ("meetingIcon", 1), ("meetingTitle", 2)]);
    MenuBarEvents = "calendar.menuBarUpcomingEvents", Special(Key::MenuBarEvents, &[2, 5, 10, 30], &[("today", 0)]);
    MenuBarLinkedEventsOnly = "calendar.menuBarLinkedEventsOnly", Bool(Key::MenuBarLinkedEventsOnly);
    CalendarMenuBarHidesWhenEmpty = "calendar.menuBarHidesWhenEmpty", Bool(Key::CalendarMenuBarHidesWhenEmpty);
    HideCurrentEvent = "calendar.hideCurrentEventAfterMinutes", Special(Key::HideCurrentEvent, &[0, 5, 10, 30], &[("never", -1)]);
    CalendarCommands = "calendar.commands", Commands(Some(SettingsTab::Calendar));
}

impl FileKey {
    pub fn section(self) -> &'static str {
        self.path().split_once('.').map_or("", |p| p.0)
    }
    pub fn name(self) -> &'static str {
        self.path().split_once('.').map_or("", |p| p.1)
    }
}

impl Rule {
    /// The setting behind it, when it is a single one.
    pub fn setting(self) -> Option<Key> {
        match self {
            Self::Bool(k) | Self::Text(k) | Self::Maybe(k) | Self::List(k) | Self::Folder(k) => Some(k),
            Self::OneOf(k, _) | Self::Number(k, _) | Self::Range(k, ..) | Self::Special(k, ..) => Some(k),
            Self::Scopes => Some(Key::SearchScopes),
            Self::CompactBar => Some(Key::CompactBarCommands),
            Self::Widgets => Some(Key::WidgetLayout),
            Self::SpokenLanguage => Some(Key::DictationLanguage),
            _ => None,
        }
    }
    pub fn action(self) -> Option<HotKeyAction> {
        if let Self::Shortcut(key) = self { HotKeyAction::from_key(key) } else { None }
    }
    /// A setting's value as the file spells it.
    pub fn read(self, d: &Defaults) -> Value {
        let Some(key) = self.setting() else { return Value::Null };
        let value = d.get(key);
        match self {
            Self::Special(_, _, words) => {
                let word = words.iter().find(|w| Some(w.1) == value.as_i64());
                word.map_or_else(|| value.clone(), |w| w.0.into())
            }
            Self::Scopes if !value.is_array() => scopes::defaults().into(),
            Self::List(Key::FileSearchScopes) if !value.is_array() => files::DEFAULT_SCOPES.map(String::from).to_vec().into(),
            Self::OneOf(Key::Language, _) if value.is_null() => "en".into(),
            Self::Widgets => Layout::from_stored(value).unwrap_or_default().to_settings(),
            _ => value.clone(),
        }
    }
    /// What the file says as the setting keeps it. None refuses it rather than guess.
    pub fn accept(self, value: &Value, home: &str) -> Option<Value> {
        let texts = || value.as_array()?.iter().map(|v| v.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>();
        match self {
            Self::Bool(_) => value.as_bool().map(Value::from),
            Self::Text(_) => value.as_str().map(Value::from),
            Self::Maybe(_) => (value.is_null() || value.is_string()).then(|| value.clone()),
            Self::List(_) => texts().map(Value::from),
            Self::OneOf(_, all) => value.as_str().filter(|v| all.contains(v)).map(Value::from),
            Self::Number(_, all) => super::int(value).filter(|v| all.contains(v)).map(Value::from),
            Self::Range(_, least, most) => super::int(value).filter(|v| (least..=most).contains(v)).map(Value::from),
            Self::Special(_, numbers, words) => match value.as_str() {
                Some(word) => words.iter().find(|w| w.0 == word).map(|w| w.1.into()),
                None => super::int(value).filter(|v| numbers.contains(v)).map(Value::from),
            },
            Self::Folder(_) => (value.is_null() || value.as_str().is_some_and(files::is_folder_path)).then(|| value.clone()),
            Self::Scopes => texts().map(|all| scopes::normalize(&all, home).into()),
            Self::CompactBar => texts().filter(|all| CommandId::compact_bar_commands(all).is_some()).map(Value::from),
            Self::SpokenLanguage => (value.is_null() || Language::from_raw(value.as_str()?).is_some()).then(|| value.clone()),
            Self::Widgets => Layout::from_settings(value).map(|l| l.to_stored()),
            _ => None,
        }
    }
}
