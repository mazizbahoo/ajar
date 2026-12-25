//! Shell commands the user keeps under a name.

pub mod console;
pub mod editor;
pub mod raycast;
pub mod shell;
pub mod store;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

/// One glyph for every custom command without its own, so every surface reads as the same thing.
pub const SYMBOL: &str = "terminal";
pub const ENTRY_PREFIX: &str = "custom-command:";
/// What keeps the fields beside the search field on screen.
pub const MAX_ARGUMENTS: usize = 3;

/// A value handed to the command by its place, so what the user types is never read as code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Argument {
    pub name: String,
    /// May be left empty; a required one holds Enter until it has a value.
    #[serde(rename = "isOptional")]
    pub is_optional: bool,
}
impl Argument {
    pub fn new(name: &str, is_optional: bool) -> Self {
        Self { name: name.into(), is_optional }
    }
    /// The field that holds `$n`. By place, since two arguments may share a name.
    pub fn field_id(at: usize) -> String {
        format!("${}", at + 1)
    }
    /// A blank name is dropped rather than refused, so an import can't lose the whole command.
    pub fn sanitized(all: &[Self]) -> Vec<Self> {
        let clean = all.iter().map(|a| Self::new(a.name.trim(), a.is_optional));
        clean.filter(|a| !a.name.is_empty() && !a.name.contains('\0')).take(MAX_ARGUMENTS).collect()
    }
}

/// The names in a file are the original's, so a backup goes either way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomCommand {
    #[serde(serialize_with = "crate::quicklinks::capital")]
    pub id: Uuid,
    pub name: String,
    pub command: String,
    /// Off keeps it and everything attached to it, but nothing may offer or run it.
    #[serde(default = "yes")]
    pub is_enabled: bool,
    #[serde(rename = "showsInRootSearch", default = "yes")]
    pub in_root_search: bool,
    /// Loads the PowerShell profile first. Asked for by hand, as a heavy one costs more.
    #[serde(rename = "loadsShellEnvironment", default)]
    pub loads_profile: bool,
    #[serde(default)]
    pub requires_confirmation: bool,
    #[serde(default)]
    pub shows_confirmation: bool,
    #[serde(default)]
    pub arguments: Vec<Argument>,
    /// Opens a window with what it prints.
    #[serde(default)]
    pub shows_output: bool,
    /// Kept with its `~`, so it survives a home folder that moves.
    #[serde(rename = "workingDirectory", default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(rename = "iconSymbol", default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}
fn yes() -> bool {
    true
}

impl CustomCommand {
    pub fn new(name: &str, command: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            command: command.into(),
            is_enabled: true,
            in_root_search: true,
            loads_profile: false,
            requires_confirmation: false,
            shows_confirmation: false,
            arguments: vec![],
            shows_output: false,
            folder: None,
            icon: None,
        }
    }
    pub fn symbol(&self) -> &str {
        self.icon.as_deref().unwrap_or(SYMBOL)
    }
    pub fn entry_id(&self) -> String {
        format!("{ENTRY_PREFIX}{}", self.id)
    }
    pub fn id_of(entry: &str) -> Option<Uuid> {
        entry.strip_prefix(ENTRY_PREFIX)?.parse().ok()
    }
    /// The values in order, from the fields that held them. None while a required one is empty.
    pub fn positional(&self, typed: &BTreeMap<String, String>) -> Option<Vec<String>> {
        let value = |(i, a): (usize, &Argument)| {
            let value = typed.get(&Argument::field_id(i)).cloned().unwrap_or_default();
            (a.is_optional || !value.is_empty()).then_some(value)
        };
        self.arguments.iter().enumerate().map(value).collect()
    }
    /// Trimmed all over, with nothing dropped but what can't be used.
    pub(crate) fn cleaned(&self) -> Self {
        let kept = |s: &Option<String>| {
            s.as_ref().map(|s| s.trim()).filter(|s| !s.is_empty() && !s.contains('\0')).map(str::to_owned)
        };
        Self {
            name: self.name.trim().into(),
            command: self.command.trim().into(),
            arguments: Argument::sanitized(&self.arguments),
            folder: kept(&self.folder),
            icon: kept(&self.icon),
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandError {
    EmptyName,
    EmptyCommand,
    DuplicateName,
    InvalidCharacter,
}
impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::EmptyName => tr!("Enter a name for the command."),
            Self::EmptyCommand => tr!("Enter a command to run."),
            Self::DuplicateName => tr!("A custom command with this name already exists."),
            Self::InvalidCharacter => tr!("Names and commands cannot contain null characters."),
        })
    }
}
