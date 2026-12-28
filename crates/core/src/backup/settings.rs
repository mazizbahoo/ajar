//! Settings, shortcuts and the libraries kept with them, as readable text. Everything is optional, so an import merges.

use super::archive::Bundle;
use super::{BackupError, Category};
use crate::custom_commands::CustomCommand;
use crate::hotkeys::{HotKeyAction, HotKeyBinding, HotKeys};
use crate::launcher::stores::{Aliases, Favorites, Visibility};
use crate::launcher::{CommandId, SystemAction, WindowCommand};
use crate::quicklinks::{store::QuicklinkStore, Quicklink};
use crate::settings::{Defaults, Key};
use crate::settings_file::{FileKey, Rule};
use crate::widgets::Layout;
use crate::window_management::layouts::WindowLayout;
use crate::window_management::rooms::Room;
use crate::window_management::sizes::CustomWindowSize;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

/// The settings a backup carries.
pub const CARRIED: &[Key] = {
    use Key::*;
    &[
        ClipboardEnabled, ClipboardRetention, ClipboardDefaultAction, ClipboardDisabledApps, HyperKey,
        HyperKeyIncludesShift, HyperKeyQuickPress, HyperKeySecureInputCompatibility, ShowInMenuBar,
        AutomaticallyCheckForUpdates, EmojiEnabled, EmojiSkinTone, EmojiGridColumns, PopToRootTimeout,
        EscapeKeyBehavior, Appearance, Language, CalcNumberStyle, InterfaceSize, CompactMode,
        ShowWidgetsInCompactMode, WidgetLayout, CompactBarCommands, SearchScopes, LauncherShowsSuggestions,
        RootSearchSensitivity, OpenOnCursorScreen, PaletteDraggable, AnimationsEnabled, IconStyle, FileSearchEnabled,
        FileSearchScopes, FileSearchIgnorePatterns, FileSearchRemovedDefaultPatterns, FileSearchShowInLauncher,
        FileSearchIncludesHiddenFiles, NotesEnabled, NotesRendersMarkdown, NotesShowsFormattingBar,
        NotesShowsInMenuBar, CustomCommandsEnabled, CustomCommandsShowInLauncher, SnippetsShowInLauncher,
        SnippetDefaultAction, NavigationEnabled, MenuSearchDisabledApps, MenuSearchShowsAppleMenu,
        WindowManagementEnabled, WindowManagementShowInLauncher, WindowGap, WindowCycle, WindowWrapsDisplays,
        WindowKeepsProportions, WindowLayoutsShowInLauncher, WindowRoomsShowInLauncher, QuicklinksEnabled,
        ExtensionsShowInLauncher, QuicklinksShowInLauncher, QuicklinkOpensNewWindow, QuicklinkPassesSelectedText, QuicklinkConfirmsBeforeDelete,
        AppleShortcutsEnabled, CalendarShowInLauncher, CalendarLauncherLimit, CalendarSpan, JoinWindowMinutes,
        AutoJoinConfirms, AutoJoinNamedProvidersOnly, MenuBarEvents, CalendarMenuBarDisplay, MenuBarLinkedEventsOnly,
        CalendarMenuBarHidesWhenEmpty, HideCurrentEvent, LaunchAtLogin, Background,
    ]
};
/// Those kept out on purpose, each with the reason. A new setting has to go into one of the two lists.
pub const EXCLUDED: &[(Key, &str)] = {
    use Key::*;
    &[
        (ExtensionsEnabled, "Running extensions requires local consent."),
        (DictationEnabled, "Microphone capture is an opt-in capability on this PC; a backup must not enable it."),
        (DictationMode, "Dictation preferences stay local until backup supports them."),
        (DictationModel, "Downloaded models are local to this PC."),
        (DictationLanguage, "Dictation preferences stay local until backup supports them."),
        (DictationMicrophone, "Names a microphone attached to this PC."),
        (DictationDestination, "An import must not change where dictated text is sent."),
        (DictationAdaptsCapitalization, "Dictation preferences stay local until backup supports them."),
        (DictationLiveInsertion, "Dictation preferences stay local until backup supports them."),
        (DictationPlaysSounds, "Dictation preferences stay local until backup supports them."),
        (DictationIdleRelease, "Dictation memory use stays a device-local preference."),
        (ClipboardTextSearchEnabled, "Background OCR is an opt-in processing choice on this PC; a backup must not enable it."),
        (SnippetsEnabled, "Doubles as keyword-expansion consent; an import must not enable keystroke listening."),
        (AllowedDeepLinks, "Each entry lets a web page or app run a command unasked; an import must not grant that."),
        (PalettePosition, "Machine-local geometry: every entry names a display this PC has, and no other one."),
        (PaletteExpandedCenterDisplays, "Machine-local geometry: every entry names a display this PC has, and no other one."),
        (AutoSwitchInputSource, "Names a keyboard input source installed on this PC; another PC may not have it."),
        (MeetingBrowser, "Names a browser installed on this PC; another PC may not have it."),
        (CalendarEnabled, "Doubles as consent to read your calendar; an import must not grant calendar access."),
        (AutoJoinMeetings, "Arms the app to open meeting links unattended; an import must not switch that on."),
        (CameraPreview, "Turns the camera on before a meeting; an import must not grant that."),
        (AiEnabled, "No other AI setting travels in a backup, so an import would arm a feature it cannot configure."),
        (AiInstalledProviders, "Installed commands and their accounts belong to this PC; an import must not enable their discovery on another one."),
        (AiConnections, "AI connection metadata stays on the PC with the Credential Manager credentials it describes."),
        (AiDefaultModel, "The default model names an external AI destination; importing must not choose one."),
        (AiLocalAddress, "Names a model server that runs on this PC, and no other AI setting travels."),
        (AiWebSearch, "Whether prompts may reach a search engine is a choice each PC makes for itself."),
        (AiChoices, "Changes the instructions every turn carries, and no other AI setting travels."),
        (AiExpandsReasoning, "How much of a reply a reader sees unasked is this PC's own choice, and no other AI setting travels."),
        (AiUsageMenuBar, "Reads the limits of commands signed in on this PC, and no other AI setting travels."),
        (AiUsageAlerts, "Accompanies the menu bar switch it serves, which stays on the PC that set it."),
        (AiSystemPrompt, "Standing instructions to a model are the one AI setting that changes every answer; an import must not carry them onto another PC unseen."),
        (AiSystemPromptEnabled, "Governs whether a turn carries standing instructions at all, so it changes every answer the same way the prompt it gates does."),
        (AiRetention, "How long conversations survive is a decision about the chats on this PC, and an import must never arrive carrying an instruction to delete them."),
        (AiOpensTo, "Whether chat reopens on an existing conversation depends on the history this PC holds, which no other PC has."),
        (AiNewChatAfter, "Paces the same decision as the setting it accompanies, against conversations that stay on the PC that had them."),
        (AiToolRounds, "Decides how much a tool-driven reply may spend on this PC's own connections; no other AI setting travels, and an import must not raise a spending limit unasked."),
        (AiShownModels, "Names the models of this PC's own installed tools and connections, which another PC may not have."),
        (AiDisabledRoutes, "Names this PC's own API connections and local models, which travel in no backup."),
        (AiInstalledOverrides, "Names a command to run and the variables to run it with; an import must never decide which program this PC launches."),
        (McpEnabled, "Doubles as consent to run third-party MCP servers, one of which is a local process; a flag that grants a capability is never carried by a backup."),
        (McpServers, "An MCP server is a source of executable code and a destination for chat context, and it is meaningless without the machine-local Credential Manager secrets it describes."),
        (QuickActionsEnabled, "Grants keystroke delivery into other apps through the accessibility interface, and a flag that grants a capability is never carried by a backup."),
        (QuickActionModel, "Names an external AI destination for text taken from whatever app is frontmost; an import must not choose one."),
        (QuickActionModelOverrides, "Sends one action's text to its own AI destination, some keyed by actions that exist only on the PC that made them."),
        (QuickActionPreviews, "Says which actions may rewrite a document without showing the result first, which is a decision each PC makes about its own text."),
        (QuickActionInstructions, "Custom model instructions change transformed results and must not move unseen."),
        (QuickActionLanguage, "Follows the language the person at this PC reads, not the one who wrote the backup."),
        (SnippetsFolder, "Names a folder on this PC; the one a backup lands on may not have it."),
        (WeatherPlace, "A city sent to the weather service is chosen locally."),
        (WidgetFlight, "The flight number is chosen on each PC."),
        (NotesFolder, "Names a folder on this PC; the one a backup lands on may not have it."),
        (SettingsFileEnabled, "Lets a file on this PC change its settings; an import must not hand that to another."),
        (ExtensionDeveloperMode, "Runs extensions without a check, so an import must not turn it on."),
        (ExtensionPackageManager, "Names a program on this PC; another one may not have it."),
        (ExtensionSearchPaths, "Names folders on this PC; another one may not have them."),
        (FolderSyncEnabled, "Copies this PC's data to a shared folder; only the Folder Sync page may turn that on."),
        (FolderSyncDisabledCategories, "Which categories sync is each PC's own choice, made on its Folder Sync page."),
        (FolderSyncOptedInCategories, "Which categories sync is each PC's own choice, made on its Folder Sync page."),
        (FolderSyncPath, "Names a folder on this PC; the one a backup lands on may not have it."),
    ]
};

type Bindings = BTreeMap<String, HotKeyBinding>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HotkeyBackup {
    /// Apart from the commands: the one action that has no row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toggle_palette: Option<HotKeyBinding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apps: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panes: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_commands: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_actions: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_commands: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quicklinks: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_layouts: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_rooms: Option<Bindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_window_sizes: Option<Bindings>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SettingsBackup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hotkeys: Option<HotkeyBackup>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_commands: Option<Vec<CustomCommand>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quicklinks: Option<Vec<Quicklink>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_layouts: Option<Vec<WindowLayout>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_rooms: Option<Vec<Room>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_window_sizes: Option<Vec<CustomWindowSize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favorite_apps: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_launcher_items: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden_launcher_kinds: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub launcher_aliases: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_emoji: Option<Vec<String>>,
}

/// A stored value as the setting may have it, by the rule settings.json holds it to.
fn accepted(key: Key, value: &Value, home: &str) -> Option<Value> {
    let mut d = Defaults::default();
    d.set(key, value.clone());
    if value.is_null() || d.get(key) != value || key == Key::WidgetLayout && Layout::from_stored(value).is_none() {
        return None;
    }
    match rule(key) {
        Some(rule) => rule.accept(&rule.read(&d), home),
        None => Some(value.clone()),
    }
}
fn rule(key: Key) -> Option<Rule> {
    FileKey::ALL.iter().map(|k| k.rule()).find(|r| r.setting() == Some(key))
}

/// The libraries the backup reads besides the preferences.
pub struct Libraries<'a> {
    pub commands: &'a [CustomCommand],
    pub sizes: &'a [CustomWindowSize],
    pub layouts: &'a [WindowLayout],
    pub rooms: &'a [Room],
    pub pinned_emoji: &'a [String],
}

impl SettingsBackup {
    /// Everything but the quicklinks, which come from a database: `gather_quicklinks`.
    pub fn gather(d: &Defaults, keys: &HotKeys, all: &Libraries, home: &str) -> Self {
        let value = |key: Key| match rule(key).filter(|_| d.get(key).is_null()) {
            // One that was never set goes in as what it stands for.
            Some(rule) => rule.accept(&rule.read(d), home).unwrap_or_default(),
            None => d.get(key).clone(),
        };
        let settings = CARRIED.iter().map(|k| (k.raw().to_owned(), value(*k))).filter(|v| !v.1.is_null()).collect();
        let visible = Visibility::load(d);
        Self {
            settings: Some(settings),
            hotkeys: Some(HotkeyBackup::gather(keys)),
            custom_commands: Some(all.commands.to_vec()),
            quicklinks: None,
            window_layouts: Some(all.layouts.to_vec()),
            window_rooms: Some(all.rooms.to_vec()),
            custom_window_sizes: Some(all.sizes.to_vec()),
            favorite_apps: Some(Favorites::keys(d)),
            hidden_launcher_items: Some(visible.hidden_items.into_iter().collect()),
            hidden_launcher_kinds: Some(visible.disabled_kinds.into_iter().collect()),
            launcher_aliases: Some(Aliases::all(d)),
            pinned_emoji: Some(all.pinned_emoji.to_vec()),
        }
    }
    /// Never an empty list for a library that could not be read: that would empty the one it is brought to.
    pub fn gather_quicklinks(&mut self, store: &QuicklinkStore) -> Result<(), BackupError> {
        if !store.is_available() {
            return Err(BackupError::QuicklinksUnavailable);
        }
        self.quicklinks = Some(store.all().to_vec());
        Ok(())
    }

    /// Cut again when read: a file made by hand may have commands where the settings are.
    pub fn read(category: Category, bundle: &Bundle) -> Option<Self> {
        serde_json::from_slice::<Self>(&bundle.file(category)?).ok()?.slice(category)
    }
    /// What belongs to one category.
    pub fn slice(&self, category: Category) -> Option<Self> {
        let hot = self.hotkeys.clone().unwrap_or_default();
        let none = Self::default();
        let part = |hotkeys: HotkeyBackup| self.hotkeys.is_some().then_some(hotkeys);
        match category {
            Category::Configuration => Some(Self {
                settings: self.settings.clone(),
                hotkeys: part(HotkeyBackup {
                    custom_commands: None,
                    quicklinks: None,
                    window_layouts: None,
                    window_rooms: None,
                    custom_window_sizes: None,
                    ..hot
                }),
                favorite_apps: self.favorite_apps.clone(),
                hidden_launcher_items: self.hidden_launcher_items.clone(),
                hidden_launcher_kinds: self.hidden_launcher_kinds.clone(),
                launcher_aliases: self.launcher_aliases.clone(),
                pinned_emoji: self.pinned_emoji.clone(),
                ..none
            }),
            Category::Quicklinks => Some(Self {
                quicklinks: self.quicklinks.clone(),
                hotkeys: part(HotkeyBackup { quicklinks: hot.quicklinks, ..Default::default() }),
                ..none
            }),
            Category::CustomCommands => Some(Self {
                custom_commands: self.custom_commands.clone(),
                hotkeys: part(HotkeyBackup { custom_commands: hot.custom_commands, ..Default::default() }),
                ..none
            }),
            Category::WindowManagement => Some(Self {
                window_layouts: self.window_layouts.clone(),
                window_rooms: self.window_rooms.clone(),
                custom_window_sizes: self.custom_window_sizes.clone(),
                hotkeys: part(HotkeyBackup {
                    window_layouts: hot.window_layouts,
                    window_rooms: hot.window_rooms,
                    custom_window_sizes: hot.custom_window_sizes,
                    ..Default::default()
                }),
                ..none
            }),
            Category::Clipboard | Category::Snippets | Category::Notes | Category::Learning => None,
        }
    }
    pub fn encoded(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }
    pub fn content_count(&self) -> usize {
        fn count<T>(all: &Option<Vec<T>>) -> usize {
            all.as_ref().map_or(0, Vec::len)
        }
        let windows = count(&self.window_layouts) + count(&self.window_rooms) + count(&self.custom_window_sizes);
        count(&self.custom_commands) + count(&self.quicklinks) + windows
    }
    /// The settings that may be set, which leaves out a wrong value and every setting that is not carried.
    pub fn settings(&self, home: &str) -> Vec<(Key, Value)> {
        let one = |(name, value): (&String, &Value)| {
            let key = Key::from_raw(name).filter(|k| CARRIED.contains(k))?;
            Some((key, accepted(key, value, home)?))
        };
        self.settings.iter().flatten().filter_map(one).collect()
    }
}

impl HotkeyBackup {
    fn gather(keys: &HotKeys) -> Self {
        let mut b = Self::default();
        for group in b.groups() {
            *group = Some(Bindings::new());
        }
        for (action, binding) in keys.all() {
            let (group, id) = match action {
                HotKeyAction::TogglePalette => {
                    b.toggle_palette = Some(binding);
                    continue;
                }
                HotKeyAction::Command(id) => (&mut b.commands, id.raw().to_owned()),
                HotKeyAction::App(id) => (&mut b.apps, id.clone()),
                HotKeyAction::SettingsPane(id) => (&mut b.panes, id.clone()),
                HotKeyAction::CustomCommand(id) => (&mut b.custom_commands, id.to_string()),
                HotKeyAction::SystemAction(id) => (&mut b.system_actions, id.raw().to_owned()),
                HotKeyAction::WindowCommand(id) => (&mut b.window_commands, id.raw().to_owned()),
                HotKeyAction::Quicklink(id) => (&mut b.quicklinks, id.to_string()),
                HotKeyAction::WindowLayout(id) => (&mut b.window_layouts, id.to_string()),
                HotKeyAction::WindowRoom(id) => (&mut b.window_rooms, id.to_string()),
                HotKeyAction::CustomWindowSize(id) => (&mut b.custom_window_sizes, id.to_string()),
                // Its feature stays on each PC.
                HotKeyAction::Dictation => continue,
                // Goes by its file, which gets a new name wherever it lands.
                HotKeyAction::Snippet(_) => continue,
                // Its action is never in a backup.
                HotKeyAction::QuickAction(_) => continue,
                // An import installs none.
                HotKeyAction::ExtensionCommand(_) => continue,
            };
            group.get_or_insert_default().insert(id, binding);
        }
        b
    }
    fn groups(&mut self) -> [&mut Option<Bindings>; 10] {
        [
            &mut self.commands,
            &mut self.apps,
            &mut self.panes,
            &mut self.custom_commands,
            &mut self.system_actions,
            &mut self.window_commands,
            &mut self.window_layouts,
            &mut self.window_rooms,
            &mut self.custom_window_sizes,
            &mut self.quicklinks,
        ]
    }
    /// In a fixed order, which decides who gets a chord that two ask for. None is for something that isn't known here.
    pub fn wanted(&self) -> Vec<(Option<HotKeyAction>, HotKeyBinding)> {
        let uuid = |id: &str, make: fn(Uuid) -> HotKeyAction| id.parse::<Uuid>().ok().map(make);
        let mut all: Vec<_> = self.toggle_palette.map(|b| (Some(HotKeyAction::TogglePalette), b)).into_iter().collect();
        type Make<'a> = &'a dyn Fn(&str) -> Option<HotKeyAction>;
        let groups: [(&Option<Bindings>, Make); 10] = [
            (&self.commands, &|id| HotKeyAction::command(CommandId::from_raw(id)?)),
            (&self.apps, &|id| Some(HotKeyAction::App(id.into()))),
            (&self.panes, &|id| Some(HotKeyAction::SettingsPane(id.into()))),
            (&self.custom_commands, &|id| uuid(id, HotKeyAction::CustomCommand)),
            (&self.system_actions, &|id| SystemAction::from_raw(id).map(HotKeyAction::SystemAction)),
            (&self.window_commands, &|id| WindowCommand::from_raw(id).map(HotKeyAction::WindowCommand)),
            (&self.window_layouts, &|id| uuid(id, HotKeyAction::WindowLayout)),
            (&self.window_rooms, &|id| uuid(id, HotKeyAction::WindowRoom)),
            (&self.custom_window_sizes, &|id| uuid(id, HotKeyAction::CustomWindowSize)),
            (&self.quicklinks, &|id| uuid(id, HotKeyAction::Quicklink)),
        ];
        for (group, make) in groups {
            all.extend(group.iter().flatten().map(|(id, binding)| (make(id), *binding)));
        }
        all
    }
}
