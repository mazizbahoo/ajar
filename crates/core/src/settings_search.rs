//! What Settings offers to search, and the way back and forth between its pages.

use crate::l10n::tr;
use crate::launcher::fuzzy::{match_str, FuzzyQuery};
use crate::settings::SettingsTab;

/// Browser semantics: choosing a page truncates what was ahead, and choosing it again is not a move.
#[derive(Debug, Clone)]
pub struct History {
    current: SettingsTab,
    back: Vec<SettingsTab>,
    forward: Vec<SettingsTab>,
}
impl History {
    pub fn new(current: SettingsTab) -> Self {
        Self { current, back: vec![], forward: vec![] }
    }
    pub fn current(&self) -> SettingsTab {
        self.current
    }
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
    pub fn select(&mut self, tab: SettingsTab) {
        if tab != self.current {
            self.back.push(std::mem::replace(&mut self.current, tab));
            self.forward.clear();
        }
    }
    pub fn go_back(&mut self) {
        if let Some(tab) = self.back.pop() {
            self.forward.push(std::mem::replace(&mut self.current, tab));
        }
    }
    pub fn go_forward(&mut self) {
        if let Some(tab) = self.forward.pop() {
            self.back.push(std::mem::replace(&mut self.current, tab));
        }
    }
}

/// Where a result lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    /// The page itself.
    Page,
    /// A whole group, by its title.
    Section(&'static str),
    /// One setting, by its group and its own title.
    Row(&'static str),
}
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub tab: SettingsTab,
    pub target: Target,
    pub title: &'static str,
    pub keywords: &'static [&'static str],
}
impl Entry {
    pub fn section(&self) -> Option<&'static str> {
        match self.target {
            Target::Page => None,
            Target::Section(s) | Target::Row(s) => Some(s),
        }
    }
    pub fn title(&self) -> String {
        tr(self.title)
    }
    pub fn breadcrumb(&self) -> String {
        match self.section().filter(|s| *s != self.tab.title()) {
            Some(section) => format!("{} › {}", tr(self.tab.title()), tr(section)),
            None => tr(self.tab.title()),
        }
    }
    /// Every term must land somewhere; one in the title outranks one found off it.
    fn score(&self, terms: &[&str]) -> Option<i64> {
        let (title, breadcrumb) = (self.title(), self.breadcrumb());
        let (mut score, mut in_title) = (0, 0);
        for term in terms {
            if let Some(m) = match_str(term, &title) {
                in_title += 1;
                score += m.score();
                continue;
            }
            let hits = |text: &str| match_str(term, text).is_some();
            if !(self.keywords.iter().any(|k| hits(k)) || hits(self.title) || hits(&breadcrumb)) {
                return None;
            }
        }
        let band = match in_title {
            n if n == terms.len() => 2_000_000,
            0 => 0,
            _ => 1_000_000,
        };
        // A page outranks its own rows, so a bare "clipboard" lands on the page.
        Some(band + score + if self.target == Target::Page { 500_000 } else { 0 })
    }
}

/// The best matches among the pages there are. The catalog's order breaks a tie, so nothing reshuffles.
pub fn results(raw: &str, has: impl Fn(SettingsTab) -> bool) -> Vec<Entry> {
    let terms: Vec<&str> = raw.split_whitespace().filter(|t| !FuzzyQuery::new(t).is_empty()).collect();
    if terms.is_empty() {
        return vec![];
    }
    let mut all: Vec<(i64, Entry)> = entries().filter(|e| has(e.tab)).filter_map(|e| Some((e.score(&terms)?, e))).collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.0));
    all.into_iter().take(50).map(|e| e.1).collect()
}

macro_rules! catalog {
    (@one $tab:ident, $s:literal, group $title:literal $($k:literal)*) => {
        Entry { tab: SettingsTab::$tab, target: Target::Section($s), title: $title, keywords: &[$($k),*] }
    };
    (@one $tab:ident, $s:literal, row $title:literal $($k:literal)*) => {
        Entry { tab: SettingsTab::$tab, target: Target::Row($s), title: $title, keywords: &[$($k),*] }
    };
    ($($tab:ident [$($page:literal)*] { $($s:literal: $kind:ident $title:literal [$($k:literal)*];)* })*) => {
        /// Page by page, and section by section within one, so this reads as a table of contents.
        const CATALOG: &[(SettingsTab, &[&str], &[Entry])] = &[$(
            (SettingsTab::$tab, &[$($page),*], &[$(catalog!(@one $tab, $s, $kind $title $($k)*)),*]),
        )*];
    };
}
pub fn entries() -> impl Iterator<Item = Entry> {
    CATALOG.iter().flat_map(|(tab, keywords, rows)| {
        let page = Entry { tab: *tab, target: Target::Page, title: tab.title(), keywords };
        std::iter::once(page).chain(rows.iter().copied())
    })
}

catalog! {
    General ["preferences" "settings"] {
        "Global Shortcuts": row "Show Launcher" ["hotkey" "shortcut" "summon" "palette"];
        "General": row "Language" ["localization" "translation" "locale" "region"];
        "General": row "Launch at login" ["startup" "login item" "start" "boot" "sign in"];
        "General": row "Show in system tray" ["taskbar" "notification area" "status item" "icon" "hide"];
        "General": row "Automatically check for updates" ["software" "update" "automatic" "disable" "popup"];
        "General": row "Pop to Root Search" ["reset" "timeout" "back"];
        "General": row "Escape Key Behavior" ["escape" "esc" "back" "close" "navigate"];
        "General": row "Auto-switch input source" ["keyboard" "layout" "language" "abc"];
        "General": row "Welcome guide" ["onboarding" "welcome" "setup" "first run" "intro" "tour"];
        "Appearance": row "Appearance" ["dark" "light" "mode" "theme"];
        "Appearance": row "Background" ["translucent" "transparency" "acrylic" "solid" "blur" "opaque" "glass"];
        "Appearance": row "Icon style" ["icons" "colorful" "clear" "tinted" "dark" "widget" "theme"];
        "Appearance": row "Show animations" ["motion" "transitions" "reduce motion" "effects" "instant"];
        "Appearance": row "Interface size" ["text size" "font size" "scale" "zoom" "bigger" "larger" "legible"];
        "Appearance": row "Window mode" ["compact" "expanded" "slim" "search bar" "small"];
        "Compact Shortcuts": group "Compact Shortcuts" ["slots" "buttons" "reorder" "clipboard" "emoji" "notes" "schedule" "quick ai"];
        "Appearance": row "Follow the cursor across displays" ["monitor" "screen" "pointer" "multi display"];
        "Appearance": row "Drag to move the launcher" ["move" "position" "window"];
        "Hyper Key": row "Hyper Key" ["modifier" "remap" "caps lock" "capslock"];
        "Hyper Key": row "Quick Press" ["tap" "escape" "single press"];
        "Hyper Key": row "Include Shift" ["modifier" "chord"];
        "Calculator": row "Number format" ["decimal" "comma" "separator" "locale" "region" "thousands"];
        "Search": row "Show suggestions" ["frequent" "recent" "recommended" "empty" "root search"];
        "Search": row "Search sensitivity" ["fuzzy" "strict" "loose" "matching" "typo" "root search"];
        "Search": row "Learned ranking" ["reset" "history" "order" "privacy"];
        "Deeplinks": group "Deeplinks" ["link" "url" "ajar://" "allow" "autohotkey" "shortcuts" "automation"];
    }
    FolderSync ["onedrive" "dropbox" "sync" "cloud" "other computers" "icloud"] {
        "Folder Sync": row "Sync with a folder" ["turn on" "enable" "sync"];
        "Content": group "Synced Content" ["notes" "snippets" "quicklinks" "chats" "presets" "clipboard" "images"];
        "General Settings": group "Synced Settings" ["appearance" "login" "tray"];
        "Always Synced": group "Always Synced" ["hotkeys" "aliases" "favorites" "fallbacks"];
        "Not Synced": group "Not Synced" ["copied files" "passwords" "excluded"];
        "Computers": group "Synced Computers" ["devices" "remove" "rename" "computers"];
        "Synced Data": row "Delete Synced Data" ["reset" "erase" "remove" "cloud data"];
    }
    Applications ["apps" "index" "launcher"] {
        "Applications": row "Enable Applications" ["hide apps" "visibility"];
        "Search Scopes": group "Search Scopes" ["folders" "indexed" "locations" "add folder"];
        "Applications": group "Aliases and shortcuts" ["alias" "hotkey" "per app" "hide"];
    }
    SystemSettings ["panes" "preferences" "windows" "control panel"] {
        "System Settings": row "Enable System Settings" ["hide panes" "visibility"];
    }
    SystemActions ["sleep" "lock" "restart" "shut down" "empty recycle bin"] {
        "System Actions": row "Enable System Actions" ["hide" "visibility"];
    }
    Commands ["custom" "script" "shell" "terminal" "powershell"] {
        "Commands": row "Enable Commands" ["hide" "visibility"];
        "Custom Commands": row "Enable custom commands" ["script" "shell"];
        "Custom Commands": row "Add Custom Command" ["new" "script" "shell" "shortcut"];
        "Custom Commands": row "Import Raycast Scripts" ["raycast" "script" "folder" "directory" "migrate"];
    }
    Quicklinks ["url" "bookmark" "link"] {
        "Quicklinks": row "Enable quicklinks" ["url" "bookmark"];
        "Quicklinks": row "Add Quicklink" ["new" "url" "bookmark" "alias"];
        "Commands": group "Quicklink commands" ["shortcut" "launcher" "search" "import" "export"];
        "Behaviour": row "Open in a new window" ["browser" "tab"];
        "Behaviour": row "Pass selected text as argument" ["selection" "hotkey" "shortcut" "argument"];
        "Behaviour": row "Confirm before deleting" ["ask" "delete" "prompt"];
        "Import & Export": row "Import quicklinks" ["json" "restore"];
        "Import & Export": row "Export quicklinks" ["json" "backup"];
    }
    AppleShortcuts ["flows" "automation" "workflow"] {
        "Power Automate": row "Enable Power Automate" ["flows" "automation" "workflow"];
        "Flows": group "Aliases and shortcuts" ["alias" "hotkey" "hide"];
    }
    Fallbacks ["no results" "empty" "search web" "order"] {}
    Widgets ["weather" "clocks" "agenda" "memory" "network" "cpu" "now playing" "flight number" "flight tracker" "Show Widgets in Compact Mode" "compact mode"] {}
    Clipboard ["paste" "history" "copy" "pasteboard"] {
        "Clipboard": row "Enable Clipboard History" ["disable" "turn off" "monitor" "record" "privacy"];
        "Commands": group "Clipboard commands" ["shortcut" "hotkey" "launcher" "paste" "browser"];
        "History": row "Keep history for" ["retention" "delete" "privacy" "expire"];
        "History": row "Search text in images and PDFs" ["OCR" "recognize" "scan" "screenshot" "background" "idle"];
        "History": row "Default action" ["enter" "return" "paste" "copy" "primary"];
        "Excluded Applications": group "Excluded Applications" ["exclude" "password manager" "ignore" "privacy"];
        "Excluded Applications": row "Clear history" ["delete" "erase" "wipe"];
    }
    Permissions ["privacy" "access" "grant" "administrator"] {
        "App Control": row "App Control" ["administrator" "elevated" "uac" "paste" "keystrokes" "privacy" "accessibility"];
        "Microphone": row "Microphone" ["dictation" "recording" "privacy" "grant"];
        "Camera": row "Camera" ["webcam" "video" "privacy" "grant"];
    }
    Snippets ["expansion" "keyword" "text replacement" "template"] {
        "Snippets": row "Enable snippets" ["expansion" "keystrokes" "accessibility"];
        "Snippets": row "Default action" ["enter" "return" "paste" "copy" "primary"];
        "Commands": group "Snippet commands" ["shortcut" "hotkey" "launcher" "browser"];
        "Library": row "New Snippet" ["add" "keyword" "expansion"];
        "Library": row "Snippets Folder" ["reveal" "explorer" "markdown" "files" "location" "path" "dotfiles"];
    }
    FileSearch ["files" "folders" "find" "disk"] {
        "File Search": row "Enable File Search" ["index" "disk" "show in launcher" "root search"];
        "File Search": row "Include file results in the launcher" ["show" "search" "results" "launcher"];
        "Index": group "File index" ["rebuild" "refresh" "reindex" "indexed files"];
        "Commands": group "File search commands" ["shortcut" "launcher"];
        "Search Scopes": group "Search Scopes" ["folders" "locations" "home" "whole disk" "add folder"];
        "Search Scopes": row "Include hidden files" ["dotfiles" "dot folders" "invisible"];
        "Ignore Patterns": group "Ignore Patterns" ["exclude" "glob" "node_modules" "skip" "ignore folder"];
    }
    WindowManagement ["tile" "halves" "thirds" "maximize" "snap" "layouts" "arrangement"] {
        "Window Management": row "Enable window management" ["tile" "accessibility"];
        "Options": row "Cycling" ["repeat" "thirds" "halves" "displays" "monitor" "screens"];
        "Options": row "Gap between windows" ["padding" "spacing" "margin" "points"];
        "Options": row "Wrap around displays" ["next display" "previous display" "monitor" "screens" "loop"];
        "Options": row "Keep aspect ratio" ["next display" "previous display" "monitor" "scale" "resize"];
        "Options": row "Shortcut preset" ["rectangle" "magnet" "spectacle" "defaults" "import" "shortcuts"];
        "Options": group "Window commands" ["shortcut" "alias" "left half" "maximize" "center"];
        "Layout and Room Commands": group "Layout and room commands" ["shortcut" "launcher" "create layout" "capture" "switch room" "create room"];
        "Window Layouts": group "Window Layouts" ["layout" "arrangement" "workspace" "preset" "restore windows" "multi display" "monitor" "alias"];
        "Window Layouts": row "Show layouts in launcher" ["hide" "visibility" "search"];
        "Window Layouts": row "New Layout" ["add" "create" "arrangement" "preset"];
        "Window Layouts": row "Create Layout from Current Windows" ["capture" "snapshot" "current" "save arrangement"];
        "Rooms": group "Rooms" ["room" "project" "workspace" "tile" "focus" "columns" "grid" "stack" "hide other apps" "switch project" "alias"];
        "Rooms": row "Show rooms in launcher" ["hide" "visibility" "search"];
        "Rooms": row "New Room" ["add" "create" "project" "windows"];
        "Custom Sizes": group "Custom Sizes" ["custom" "size" "resize" "dimensions" "pixels" "points" "percent" "alias"];
        "Custom Sizes": row "New Custom Size" ["add" "create" "resize" "window size"];
    }
    Navigation ["window" "switch" "menu bar" "focus" "raise"] {
        "Navigation": row "Enable navigation" ["window switcher" "menu bar" "accessibility"];
        "Commands": group "Navigation commands" ["shortcut" "hotkey" "alias" "launcher"];
        "Search Menu Bar Items": row "Show window menu items" ["system menu" "restore" "minimize" "maximize" "close"];
        "Search Menu Bar Items": row "Excluded Applications" ["exclude" "password manager" "ignore" "privacy" "menu bar"];
    }
    Notes ["markdown" "scratchpad" "floating"] {
        "Notes": row "Enable Notes" ["markdown" "scratchpad"];
        "Options": row "Render Markdown" ["markdown" "formatting" "preview" "raw" "source"];
        "Options": row "Show Formatting Bar" ["toolbar" "format bar" "buttons" "bold" "heading" "markdown"];
        "Options": row "Show in System Tray" ["taskbar" "tray icon" "status item" "toolbar icon"];
        "Options": row "Notes Folder" ["location" "path" "dotfiles" "files" "markdown"];
        "Commands": group "Notes commands" ["shortcut" "new note" "search notes"];
    }
    Calendar ["meetings" "events" "zoom" "join" "schedule"] {
        "Calendar": row "Join meetings from Ajar" ["zoom" "meet" "teams" "permission"];
        "Calendar": row "Upcoming meetings in launcher" ["count" "limit" "events"];
        "Joining": row "Show the meeting card" ["hud" "timing" "early" "reminder"];
        "Joining": row "Auto Join Meetings" ["automatic" "start"];
        "Joining": row "Only join known meeting services" ["zoom" "meet" "teams" "links" "placeholder" "skip"];
        "Joining": row "Confirm before joining" ["ask" "prompt"];
        "Joining": row "Camera Preview" ["webcam" "mirror" "video" "check"];
        "Joining": row "Open Meeting Links In" ["browser" "chrome" "edge" "firefox" "meet" "web"];
        "System Tray": row "Calendar in System Tray" ["status item" "taskbar" "date"];
        "System Tray": row "Days to Show" ["tomorrow" "week" "next 7 days" "range" "agenda" "schedule"];
        "System Tray": row "Show Upcoming Events" ["tray" "next event" "title"];
        "System Tray": row "Only show events with meetings" ["links" "filter" "tray"];
        "System Tray": row "Hide when there are no upcoming events" ["empty" "idle" "tray" "space"];
        "System Tray": row "Hide Current Event" ["started" "time left" "tray"];
        "Commands": group "Calendar commands" ["shortcut" "launcher" "join" "schedule" "create event"];
        "Calendars": group "Calendars" ["accounts" "sources" "choose" "caldav" "ics" "google"];
    }
    Emoji ["picker" "character" "unicode" "smiley"] {
        "Emoji & Symbols": row "Enable Emoji Search" ["disable" "turn off" "picker" "symbols"];
        "Commands": group "Emoji commands" ["shortcut" "hotkey" "launcher" "picker"];
        "Appearance": row "Emoji Skin Tone" ["colour" "color" "fitzpatrick" "default"];
        "Appearance": row "Column Count" ["columns" "density" "zoom" "six" "eight" "ten"];
    }
    Ai ["chat" "quick ai" "llm" "model" "openai" "anthropic"] {
        "AI": row "Enable AI" ["chat" "llm"];
        "Providers": row "Providers" ["sign in" "connect" "codex" "claude" "grok" "xai" "opencode" "cursor" "agent" "api key" "connection" "base url" "openai" "anthropic" "ollama" "models" "hide models"];
        "Default": row "Default model" ["llm" "gpt" "claude" "grok"];
        "Default": row "Reasoning effort" ["thinking" "effort" "deepseek"];
        "Chat": row "Web search" ["browse" "internet"];
        "Chat": row "Suggested replies" ["choices" "chips" "follow-up" "buttons"];
        "Chat": row "Expand thinking" ["reasoning" "thoughts" "collapse" "fold" "unfold"];
        "Chat": row "Tool call rounds" ["mcp" "tools" "limit" "loop" "agent" "unlimited"];
        "Usage": row "Show usage in system tray" ["limits" "rate limit" "quota" "claude" "chatgpt" "codex" "status item"];
        "Usage": row "Usage alerts" ["limits" "notify" "warning" "reset"];
        "Conversations": row "Opens to" ["new chat" "last" "summon" "resume" "window" "quick ai"];
        "Conversations": row "Start a new conversation after" ["idle" "timeout" "fresh"];
        "Conversations": row "Keep conversations" ["retention" "delete" "history" "privacy"];
        "System prompt": row "Send a system prompt" ["instructions" "persona"];
        "Chat Presets": group "Chat Presets" ["persona" "instructions" "system prompt"];
        "Chat Presets": row "Add Chat Preset" ["new" "persona" "instructions" "system prompt"];
        "MCP Servers": row "Enable MCP servers" ["tools" "model context protocol"];
        "MCP Servers": row "Add MCP Server" ["tools" "model context protocol" "stdio"];
        "Commands": group "AI commands" ["shortcut" "launcher" "chat"];
    }
    QuickActions ["selected text" "rewrite" "translate" "summarize"] {
        "Quick Actions": row "Enable Quick Actions" ["selected text" "accessibility"];
        "Actions": group "Actions" ["shortcut" "replace" "preview" "customize"];
        "Actions": row "Add Quick Action" ["new" "custom" "prompt" "instructions" "alias"];
        "Model": row "Model" ["llm" "ai" "default"];
        "Translate": row "Translate to" ["language" "locale"];
    }
    Dictation ["speech" "voice" "transcription" "microphone"] {
        "Dictation": row "Enable Dictation" [];
        "Commands": row "Shortcut behavior" [];
        "Commands": row "Shortcut" [];
        "Commands": row "Play sounds" ["sound" "chime" "beep" "audio" "feedback"];
        "Model": row "Model" [];
        "Model": row "Engine" ["parakeet" "whisper"];
        "Model": row "Language" [];
        "Memory": row "Release model from memory" [];
        "Output": row "Microphone" [];
        "Output": row "When finished" [];
        "Output": row "Adapt capitalization" ["uppercase" "lowercase" "sentence"];
        "Output": row "Insert while recording" ["live" "streaming" "chunk" "pause"];
    }
    Extensions ["plugins" "add-ons" "store"] {
        "Extensions": row "Enable Extensions" ["plugins" "add-ons"];
        "Installed": group "Installed extensions" ["preferences" "permissions" "uninstall" "tray" "background" "update"];
        "Commands": group "Aliases and shortcuts" ["alias" "hotkey" "hide"];
    }
    Backup ["export" "import" "restore" "migrate" "raycast"] {
        "Export": row "Export Backup" ["save" "backup file" "archive"];
        "Not Included": group "Not Included" ["excluded" "chats" "passwords" "api keys"];
        "Import": row "Backup File" ["restore" "choose"];
        "Import from Raycast": row "Raycast Export" ["migrate" "rayconfig" "passphrase"];
        "Settings File": row "Sync settings file" ["settings.json" "config" "json" "dotfiles" ".config" "edit"];
    }
    About ["version" "licence" "license" "credits"] {
        "About": row "Check for Updates" ["version" "upgrade" "release"];
        "Links": group "Links" ["github" "source" "issues" "website"];
    }
}
