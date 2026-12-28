use crate::custom_commands::CustomCommand;
use crate::extensions::CommandRef;
use crate::launcher::{AppEntry, CommandId, Kind, SystemAction, WindowCommand};
use crate::quicklinks::Quicklink;
use crate::snippets::Stored;
use crate::window_management::layouts::WindowLayout;
use crate::window_management::rooms::Room;
use crate::window_management::sizes::CustomWindowSize;
use uuid::Uuid;

/// What a shortcut does.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HotKeyAction {
    /// Has no row of its own.
    TogglePalette,
    /// Has none either: it starts a recording, or lasts as long as one.
    Dictation,
    /// Any command, so a new one can be bound without a case here.
    Command(CommandId),
    App(String),
    SettingsPane(String),
    CustomCommand(Uuid),
    SystemAction(SystemAction),
    WindowCommand(WindowCommand),
    CustomWindowSize(Uuid),
    WindowLayout(Uuid),
    WindowRoom(Uuid),
    Quicklink(Uuid),
    /// One of the user's own.
    QuickAction(Uuid),
    /// By its file.
    Snippet(String),
    ExtensionCommand(CommandRef),
}
const PREFIX: &str = "hotkey.";
const PALETTE: &str = "togglePalette";
const DICTATION: &str = "dictation";

impl HotKeyAction {
    /// Where its binding is kept, and what it is registered as: one per action.
    pub fn key(&self) -> String {
        let rest = match self {
            Self::TogglePalette => PALETTE.into(),
            Self::Dictation => DICTATION.into(),
            Self::Command(id) => id.raw().to_owned(),
            Self::App(id) => format!("app.{id}"),
            Self::SettingsPane(id) => format!("pane.{id}"),
            Self::CustomCommand(id) => format!("customCommand.{id}"),
            Self::SystemAction(id) => format!("systemAction.{}", id.raw()),
            Self::WindowCommand(id) => format!("windowCommand.{}", id.raw()),
            Self::CustomWindowSize(id) => format!("customWindowSize.{id}"),
            Self::WindowLayout(id) => format!("windowLayout.{id}"),
            Self::WindowRoom(id) => format!("windowRoom.{id}"),
            Self::Quicklink(id) => format!("quicklink.{id}"),
            Self::QuickAction(id) => format!("quickAction.{id}"),
            Self::Snippet(id) => format!("snippet.{id}"),
            Self::ExtensionCommand(id) => format!("extensionCommand.{}", id.path()),
        };
        format!("{PREFIX}{rest}")
    }
    pub fn from_key(key: &str) -> Option<Self> {
        let rest = key.strip_prefix(PREFIX)?;
        if rest == PALETTE {
            return Some(Self::TogglePalette);
        }
        if rest == DICTATION {
            return Some(Self::Dictation);
        }
        if let Some(command) = CommandId::from_raw(rest) {
            return Self::command(command);
        }
        let (kind, id) = rest.split_once('.')?;
        let uuid = || id.parse::<Uuid>().ok();
        match kind {
            "app" => Some(Self::App(id.into())),
            "pane" => Some(Self::SettingsPane(id.into())),
            "customCommand" => uuid().map(Self::CustomCommand),
            "systemAction" => SystemAction::from_raw(id).map(Self::SystemAction),
            "windowCommand" => WindowCommand::from_raw(id).map(Self::WindowCommand),
            "customWindowSize" => uuid().map(Self::CustomWindowSize),
            "windowLayout" => uuid().map(Self::WindowLayout),
            "windowRoom" => uuid().map(Self::WindowRoom),
            "quicklink" => uuid().map(Self::Quicklink),
            "quickAction" => uuid().map(Self::QuickAction),
            "snippet" => Some(Self::Snippet(id.into())),
            "extensionCommand" => CommandRef::from_path(id).map(Self::ExtensionCommand),
            _ => None,
        }
    }
    pub fn command(id: CommandId) -> Option<Self> {
        id.accepts_hotkey().then_some(Self::Command(id))
    }
    /// A row's action from its id alone. Apps and settings pages go by what identifies them instead.
    pub fn from_entry_id(id: &str) -> Option<Self> {
        if let Some(command) = CommandId::from_raw(id) {
            return Self::command(command);
        }
        SystemAction::from_entry_id(id)
            .map(Self::SystemAction)
            .or_else(|| WindowCommand::from_entry_id(id).map(Self::WindowCommand))
            .or_else(|| CustomWindowSize::id_of(id).map(Self::CustomWindowSize))
            .or_else(|| WindowLayout::id_of(id).map(Self::WindowLayout))
            .or_else(|| Room::id_of(id).map(Self::WindowRoom))
            .or_else(|| CustomCommand::id_of(id).map(Self::CustomCommand))
            .or_else(|| Quicklink::id_of(id).map(Self::Quicklink))
            .or_else(|| crate::quick_actions::Custom::id_of(id).map(Self::QuickAction))
            .or_else(|| Stored::from_entry_id(id).map(|s| Self::Snippet(s.into())))
            .or_else(|| CommandRef::from_entry_id(id).map(Self::ExtensionCommand))
    }
    pub fn from_entry(e: &AppEntry) -> Option<Self> {
        match e.kind {
            Kind::Application => e.bundle_id.clone().map(Self::App),
            Kind::SystemSettings => e.bundle_id.clone().map(Self::SettingsPane),
            _ => Self::from_entry_id(&e.id),
        }
    }
}
