//! Saved ways to start a chat: their own instructions, and optionally their own model and tools.

use super::chat::Stamp;
use super::{Selection, ToolScope};
use crate::brand;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

pub const SYMBOL: &str = "text.bubble";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: Uuid,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_symbol: Option<String>,
    pub instructions: String,
    /// None follows AI Chat's default model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Selection>,
    #[serde(default)]
    pub tool_scope: ToolScope,
    pub created_at: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    EmptyName,
    EmptyInstructions,
    InvalidCharacter,
    Storage,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::EmptyName => tr!("Give the preset a name."),
            Self::EmptyInstructions => tr!("Tell the model what these chats are for."),
            Self::InvalidCharacter => tr!("The name contains a character %@ can't store.", brand!()),
            Self::Storage => tr!("%@ couldn't save to its presets file.", brand!()),
        })
    }
}

impl Preset {
    pub fn new(name: &str, instructions: &str, now: f64) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            icon_symbol: None,
            instructions: instructions.into(),
            model: None,
            tool_scope: ToolScope::default(),
            created_at: now,
        }
    }
    pub fn symbol(&self) -> &str {
        self.icon_symbol.as_deref().unwrap_or(SYMBOL)
    }
    pub fn stamp(&self) -> Stamp {
        Stamp {
            preset: self.id,
            name: self.name.clone(),
            symbol: self.symbol().into(),
            instructions: self.instructions.clone(),
            tool_scope: self.tool_scope.clone(),
        }
    }
    fn validated(mut self) -> Result<Self, Problem> {
        self.name = self.name.trim().into();
        self.icon_symbol = self.icon_symbol.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        self.instructions = self.instructions.trim().into();
        if self.name.is_empty() {
            Err(Problem::EmptyName)
        } else if self.name.contains('\0') {
            Err(Problem::InvalidCharacter)
        } else if self.instructions.is_empty() {
            Err(Problem::EmptyInstructions)
        } else {
            Ok(self)
        }
    }
}

pub struct Presets {
    path: PathBuf,
    pub all: Vec<Preset>,
    /// False when the file wouldn't read; every change then refuses rather than pretends.
    pub is_available: bool,
    is_loaded: bool,
    /// Moves with every change.
    pub revision: u64,
}

fn sort(all: &mut [Preset]) {
    all.sort_by(|a, b| a.created_at.total_cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
}

impl Presets {
    pub fn new(folder: &std::path::Path) -> Self {
        Self { path: folder.join("chat-presets.json"), all: vec![], is_available: true, is_loaded: false, revision: 0 }
    }
    /// Runs each time AI is switched on, so it starts over rather than keep an old refusal.
    pub fn load(&mut self) {
        self.all = vec![];
        self.is_available = true;
        self.is_loaded = true;
        self.revision += 1;
        if !self.path.exists() {
            return;
        }
        // A file that won't read is something the user wrote: report it, never write over it.
        let read = std::fs::read(&self.path).ok().and_then(|d| serde_json::from_slice::<Vec<Preset>>(&d).ok());
        let Some(read) = read else {
            self.is_available = false;
            return;
        };
        for preset in read.into_iter().filter_map(|p| p.validated().ok()) {
            if self.get(preset.id).is_none() {
                self.all.push(preset);
            }
        }
        sort(&mut self.all);
    }
    /// Off means off: nothing stays in memory, and the file stays as it is.
    pub fn close(&mut self) {
        self.all = vec![];
        self.is_loaded = false;
    }
    pub fn get(&self, id: Uuid) -> Option<&Preset> {
        self.all.iter().find(|p| p.id == id)
    }
    pub fn add(&mut self, draft: Preset) -> Result<Preset, Problem> {
        let value = draft.validated()?;
        let mut all = self.all.clone();
        all.push(value.clone());
        self.commit(all)?;
        Ok(value)
    }
    pub fn update(&mut self, draft: Preset) -> Result<(), Problem> {
        let Some(at) = self.all.iter().position(|p| p.id == draft.id) else { return Ok(()) };
        let mut all = self.all.clone();
        all[at] = draft.validated()?;
        self.commit(all)
    }
    pub fn remove(&mut self, id: Uuid) -> Result<Option<Preset>, Problem> {
        let Some(at) = self.all.iter().position(|p| p.id == id) else { return Ok(None) };
        let mut all = self.all.clone();
        let removed = all.remove(at);
        self.commit(all)?;
        Ok(Some(removed))
    }
    /// Written before the list moves, so what the user was told is saved is on disk.
    fn commit(&mut self, mut all: Vec<Preset>) -> Result<(), Problem> {
        if !self.is_loaded || !self.is_available {
            return Err(Problem::Storage);
        }
        sort(&mut all);
        if all == self.all {
            return Ok(());
        }
        let data = serde_json::to_vec_pretty(&all).map_err(|_| Problem::Storage)?;
        let temporary = self.path.with_extension("json.new");
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(self.path.parent().unwrap())?;
            std::fs::write(&temporary, data)?;
            std::fs::rename(&temporary, &self.path)
        };
        write().map_err(|_| Problem::Storage)?;
        self.all = all;
        self.revision += 1;
        Ok(())
    }
}
