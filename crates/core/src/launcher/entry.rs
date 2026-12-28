//! One launcher row's model: what it is, what it is called and what it draws.

use crate::l10n;
use super::actions::{SystemAction, WindowCommand};
use super::commands::CommandId;
use super::fuzzy::Candidate;
use super::naming::{EntryNaming, SearchProfile};
use super::order::CategoryQuery;
use super::ranking::Timestamp;
use super::tint::IconTint;
use crate::settings::SettingsTab;
use crate::text::fold;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Application,
    SystemSettings,
    Command,
    QuickAction,
    CustomCommand,
    Snippet,
    SystemAction,
    WindowCommand,
    WindowLayout,
    WindowRoom,
    Quicklink,
    AppleShortcut,
    ExtensionCommand,
    Meeting,
}

/// Fixed per kind: a new `Kind` case fails to build until it names every field.
pub struct KindDescriptor {
    pub label: &'static str,
    pub section_title: &'static str,
    pub open_verb: &'static str,
    /// Only where Settings lists a per-item checkbox to put it back: a hide is never one-way.
    pub can_hide: bool,
    pub can_reveal: bool,
    pub can_drag_out: bool,
    /// Breaks a full tie, apps first.
    pub rank_priority: i32,
}

impl Kind {
    pub const ALL: [Kind; 14] = [
        Kind::Application,
        Kind::SystemSettings,
        Kind::Command,
        Kind::QuickAction,
        Kind::CustomCommand,
        Kind::Snippet,
        Kind::SystemAction,
        Kind::WindowCommand,
        Kind::WindowLayout,
        Kind::WindowRoom,
        Kind::Quicklink,
        Kind::AppleShortcut,
        Kind::ExtensionCommand,
        Kind::Meeting,
    ];

    /// The launcher's section order; `AppIndex` publishes its slices in the same order.
    pub const SECTION_ORDER: [Kind; 14] = [
        Kind::Meeting,
        Kind::Application,
        Kind::SystemSettings,
        Kind::ExtensionCommand,
        Kind::Quicklink,
        Kind::AppleShortcut,
        Kind::Snippet,
        Kind::SystemAction,
        Kind::WindowLayout,
        Kind::WindowRoom,
        Kind::WindowCommand,
        Kind::CustomCommand,
        Kind::QuickAction,
        Kind::Command,
    ];

    pub fn raw(self) -> &'static str {
        match self {
            Kind::Application => "application",
            Kind::SystemSettings => "systemSettings",
            Kind::Command => "command",
            Kind::QuickAction => "quickAction",
            Kind::CustomCommand => "customCommand",
            Kind::Snippet => "snippet",
            Kind::SystemAction => "systemAction",
            Kind::WindowCommand => "windowCommand",
            Kind::WindowLayout => "windowLayout",
            Kind::WindowRoom => "windowRoom",
            Kind::Quicklink => "quicklink",
            Kind::AppleShortcut => "appleShortcut",
            Kind::ExtensionCommand => "extensionCommand",
            Kind::Meeting => "meeting",
        }
    }

    pub fn descriptor(self) -> KindDescriptor {
        let d = |label, section_title, open_verb, can_hide, can_reveal, can_drag_out, rank_priority| KindDescriptor {
            label,
            section_title,
            open_verb,
            can_hide,
            can_reveal,
            can_drag_out,
            rank_priority,
        };
        match self {
            Kind::Application => d("Application", "Applications", "Open Application", true, true, true, 4),
            Kind::SystemSettings => d("System Setting", "System Settings", "Open System Setting", true, false, false, 1),
            Kind::Command => d("Command", "Commands", "Run Command", true, false, false, 3),
            Kind::QuickAction => d("Quick Action", "Quick Actions", "Run Quick Action", true, false, false, 3),
            Kind::CustomCommand => d("Custom Command", "Custom Commands", "Run Custom Command", false, false, false, 3),
            Kind::Snippet => d("Snippet", "Snippets", "Paste Snippet", false, true, false, 3),
            Kind::SystemAction => d("System Action", "System Actions", "Run System Action", true, false, false, 3),
            Kind::WindowCommand => d("Window Command", "Window Management", "Move Window", true, false, false, 3),
            Kind::WindowLayout => d("Window Layout", "Window Layouts", "Arrange Windows", true, false, false, 3),
            Kind::WindowRoom => d("Room", "Rooms", "Enter Room", true, false, false, 3),
            Kind::Quicklink => d("Quicklink", "Quicklinks", "Open Quicklink", false, false, false, 2),
            Kind::AppleShortcut => d("Power Automate Flow", "Power Automate", "Run Flow", true, false, false, 3),
            Kind::ExtensionCommand => d("Extension Command", "Extensions", "Run Command", true, false, false, 3),
            Kind::Meeting => d("Meeting", "Meetings", "Join Meeting", false, false, false, 1),
        }
    }

    pub fn label(self) -> String {
        l10n::tr(self.descriptor().label)
    }
    pub fn section_title(self) -> String {
        l10n::tr(self.descriptor().section_title)
    }
    pub fn open_verb(self) -> String {
        l10n::tr(self.descriptor().open_verb)
    }

    pub fn named_by(query: &CategoryQuery) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| {
            let d = k.descriptor();
            [d.section_title, d.label].iter().any(|n| fold(n) == query.name || fold(&l10n::tr(n)) == query.name)
        })
    }

    pub fn matching(query: &CategoryQuery) -> BTreeSet<Kind> {
        if let Some(kind) = Kind::named_by(query) {
            return BTreeSet::from([kind]);
        }
        Kind::ALL
            .into_iter()
            .filter(|k| {
                let d = k.descriptor();
                [d.section_title, d.label].iter().any(|n| query.matches(&Candidate::new(n)) || query.matches(&Candidate::new(&l10n::tr(n))))
            })
            .collect()
    }
}

/// What a row draws. `File` is resolved to a bitmap by the platform; symbols are drawn by the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Icon {
    Tile {
        symbol: String,
        tint: IconTint,
    },
    Symbol {
        symbol: String,
    },
    /// A key the icon endpoint resolves: an executable, a shortcut or an image file.
    File {
        key: String,
    },
    Emoji {
        text: String,
    },
    Color {
        css: String,
    },
    /// A glyph on the plain tile that marks content and not an app.
    Plain {
        symbol: String,
    },
    /// What the entry itself shows, by a key only the core can resolve; the plain tile until it is there.
    Picture {
        key: String,
        symbol: String,
    },
    /// A small picture that came along, as a data URL.
    Preview {
        url: String,
    },
    /// The mark of the company behind a model, by its short name.
    Brand {
        name: String,
    },
    /// As an extension described it.
    Drawn {
        picture: serde_json::Value,
    },
}

impl Icon {
    pub fn tile(symbol: impl Into<String>, tint: IconTint) -> Self {
        Icon::Tile { symbol: symbol.into(), tint }
    }
    pub fn symbol(symbol: impl Into<String>) -> Self {
        Icon::Symbol { symbol: symbol.into() }
    }
    pub fn plain(symbol: impl Into<String>) -> Self {
        Icon::Plain { symbol: symbol.into() }
    }
    pub fn file(key: impl Into<String>) -> Self {
        Icon::File { key: key.into() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppEntry {
    /// A file path, a shell id or a `command:…` id; always unique.
    pub id: String,
    pub name: String,
    /// What opening it hands the platform: a path, a URL or an app user model id.
    pub target: String,
    /// The app's stable identity across installs, the original's bundle id.
    pub bundle_id: Option<String>,
    pub kind: Kind,
    /// Set when a feature pane, not this entry's category pane, lists its controls and gates it.
    pub settings_owner: Option<SettingsTab>,
    pub subtitle: Option<String>,
    /// Ranked like the name: a translation, a rename.
    pub alternate_titles: Vec<String>,
    /// Found by, never ranked by.
    pub keywords: Vec<String>,
    pub icon: Icon,
    /// When it landed on disk, so a fresh install can be suggested before its first open.
    pub installed_at: Option<Timestamp>,
    pub search: SearchProfile,
}

impl AppEntry {
    pub fn new(id: impl Into<String>, name: impl Into<String>, kind: Kind, icon: Icon) -> Self {
        let id = id.into();
        let mut entry = Self {
            target: id.clone(),
            id,
            name: name.into(),
            bundle_id: None,
            kind,
            settings_owner: None,
            subtitle: None,
            alternate_titles: vec![],
            keywords: vec![],
            icon,
            installed_at: None,
            search: EntryNaming::new("").profile(),
        };
        entry.build_search_profile();
        entry
    }

    pub fn command(id: CommandId) -> Self {
        let mut entry = Self::ours(id.raw(), id.name(), id.entry_kind(), Icon::tile(id.symbol(), id.tint()));
        entry.settings_owner = id.owner();
        entry
    }
    /// Under its name in the interface's language, and found by the English one in all of them.
    fn ours(id: impl Into<String>, english: &str, kind: Kind, icon: Icon) -> Self {
        let mut entry = Self::new(id, l10n::name(english), kind, icon);
        if entry.name != english {
            entry.alternate_titles.push(english.to_owned());
            entry.build_search_profile();
        }
        entry
    }

    pub fn system_action(id: SystemAction) -> Self {
        Self::ours(id.entry_id(), id.name(), Kind::SystemAction, Icon::tile(id.symbol(), id.tint()))
    }

    pub fn window_command(id: WindowCommand) -> Self {
        let mut entry = Self::ours(id.entry_id(), id.name(), Kind::WindowCommand, Icon::tile(id.symbol(), IconTint::Mint));
        // Whoever comes from a Mac still finds a desktop by the word used there.
        let mac = match id {
            WindowCommand::PreviousSpace => Some("Switch to Previous Space"),
            WindowCommand::NextSpace => Some("Switch to Next Space"),
            _ => None,
        };
        entry.alternate_titles.extend(mac.map(str::to_owned));
        entry.build_search_profile();
        entry
    }

    /// Stable identity for learned ranking, favorites, and other per-entry preferences.
    pub fn preference_key(&self) -> &str {
        self.bundle_id.as_deref().unwrap_or(&self.id)
    }

    /// A query-driven row answers one query, so learning or pinning it would misrank a URL.
    pub fn is_query_driven(&self) -> bool {
        CommandId::from_raw(&self.id).is_some_and(CommandId::is_query_driven)
    }

    pub fn build_search_profile(&mut self) {
        let mut naming = EntryNaming::new(&self.name);
        naming.alternate_titles = self.alternate_titles.clone();
        naming.subtitle = self.subtitle.clone();
        naming.keywords = self.keywords.clone();
        self.search = naming.profile();
    }
}

impl CommandId {
    pub fn entry_kind(self) -> Kind {
        match self {
            CommandId::FixGrammar | CommandId::Rewrite | CommandId::Translate | CommandId::Summarize => Kind::QuickAction,
            _ => Kind::Command,
        }
    }
    /// Queries this command wins until the user opens a rival more.
    pub fn boosted_terms(self) -> &'static [&'static str] {
        match self {
            CommandId::QuickAI => &["ai"],
            CommandId::AiChat => &["chat"],
            _ => &[],
        }
    }
    pub fn suggestion_priority(self) -> Option<i32> {
        match self {
            CommandId::ClipboardHistory => Some(80),
            CommandId::SearchFiles => Some(70),
            CommandId::MySchedule => Some(60),
            CommandId::SearchEmoji => Some(50),
            CommandId::CreateQuicklink | CommandId::CreateSnippet => Some(30),
            _ => None,
        }
    }
    /// Query-driven: the typed text is their input, so they are built where offered, never listed.
    pub fn is_query_driven(self) -> bool {
        matches!(self, CommandId::OpenInBrowser | CommandId::RunShellCommand)
    }
    /// A chord carries no query, and none should be able to terminate the app outright.
    pub fn accepts_hotkey(self) -> bool {
        !self.is_query_driven() && self != CommandId::Quit
    }
    /// What the compact bar may hold, in the order Settings offers them.
    pub const COMPACT_BAR: [CommandId; 8] = [
        CommandId::ClipboardHistory,
        CommandId::SearchEmoji,
        CommandId::SearchFiles,
        CommandId::SearchQuicklinks,
        CommandId::SearchSnippets,
        CommandId::ShowNotes,
        CommandId::MySchedule,
        CommandId::QuickAI,
    ];
}

impl CommandId {
    pub const COMPACT_BAR_OPTIONS: &'static [CommandId] = &Self::COMPACT_BAR;
    pub const COMPACT_BAR_LIMIT: usize = 4;

    /// The stored list, or none when any part of it is invalid: it is rejected whole, never trimmed.
    pub fn compact_bar_commands(ids: &[String]) -> Option<Vec<CommandId>> {
        let commands: Vec<CommandId> = ids.iter().map(|id| CommandId::from_raw(id)).collect::<Option<_>>()?;
        let unique = commands.iter().enumerate().all(|(i, c)| !commands[..i].contains(c));
        let known = commands.iter().all(|c| Self::COMPACT_BAR.contains(c));
        (commands.len() <= Self::COMPACT_BAR_LIMIT && unique && known).then_some(commands)
    }
}
