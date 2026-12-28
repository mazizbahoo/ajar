//! The user's own actions, in one file.

use super::Custom;
use crate::brand;
use std::path::PathBuf;
use uuid::Uuid;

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
            Self::EmptyName => tr!("Give the action a name."),
            Self::EmptyInstructions => tr!("Tell the model what the action should do."),
            Self::InvalidCharacter => tr!("The name contains a character %@ can't store.", brand!()),
            Self::Storage => tr!("%@ couldn't save to its actions file.", brand!()),
        })
    }
}

impl Custom {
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

pub struct Actions {
    path: PathBuf,
    pub all: Vec<Custom>,
    /// False when the file wouldn't read; every change then refuses rather than pretends.
    pub is_available: bool,
    is_loaded: bool,
    /// Moves with every change.
    pub revision: u64,
}

fn sort(all: &mut [Custom]) {
    all.sort_by(|a, b| a.created_at.total_cmp(&b.created_at).then_with(|| a.id.cmp(&b.id)));
}

impl Actions {
    pub fn new(folder: &std::path::Path) -> Self {
        Self { path: folder.join("quick-actions.json"), all: vec![], is_available: true, is_loaded: false, revision: 0 }
    }
    /// Runs each time they are switched on, so it starts over rather than keep an old refusal.
    pub fn load(&mut self) {
        self.all = vec![];
        self.is_available = true;
        self.is_loaded = true;
        self.revision += 1;
        if !self.path.exists() {
            return;
        }
        // A file that won't read is something the user wrote: report it, never write over it.
        let read = std::fs::read(&self.path).ok().and_then(|d| serde_json::from_slice::<Vec<Custom>>(&d).ok());
        let Some(read) = read else {
            self.is_available = false;
            return;
        };
        for action in read.into_iter().filter_map(|p| p.validated().ok()) {
            if self.get(action.id).is_none() {
                self.all.push(action);
            }
        }
        sort(&mut self.all);
    }
    /// Off means off: nothing stays in memory, and the file stays as it is.
    pub fn close(&mut self) {
        self.all = vec![];
        self.is_loaded = false;
    }
    pub fn get(&self, id: Uuid) -> Option<&Custom> {
        self.all.iter().find(|p| p.id == id)
    }
    pub fn add(&mut self, draft: Custom) -> Result<Custom, Problem> {
        let value = draft.validated()?;
        let mut all = self.all.clone();
        all.push(value.clone());
        self.commit(all)?;
        Ok(value)
    }
    pub fn update(&mut self, draft: Custom) -> Result<(), Problem> {
        let Some(at) = self.all.iter().position(|p| p.id == draft.id) else { return Ok(()) };
        let mut all = self.all.clone();
        all[at] = draft.validated()?;
        self.commit(all)
    }
    pub fn remove(&mut self, id: Uuid) -> Result<Option<Custom>, Problem> {
        let Some(at) = self.all.iter().position(|p| p.id == id) else { return Ok(None) };
        let mut all = self.all.clone();
        let removed = all.remove(at);
        self.commit(all)?;
        Ok(Some(removed))
    }
    /// Written before the list moves, so what the user was told is saved is on disk.
    fn commit(&mut self, mut all: Vec<Custom>) -> Result<(), Problem> {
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
