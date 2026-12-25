//! The library, kept in order among the settings.

use super::{CommandError, CustomCommand};
use crate::settings::Defaults;
use serde_json::json;
use std::collections::HashSet;
use uuid::Uuid;

const KEY: &str = "customCommands";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommandStore {
    all: Vec<CustomCommand>,
}

impl CommandStore {
    pub fn load(d: &mut Defaults) -> Self {
        let stored = Self::stored(d);
        let store = Self { all: sanitized(&stored) };
        if store.all != stored {
            store.persist(d);
        }
        store
    }
    fn stored(d: &Defaults) -> Vec<CustomCommand> {
        d.raw(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }
    pub fn all(&self) -> &[CustomCommand] {
        &self.all
    }
    pub fn enabled(&self) -> impl Iterator<Item = &CustomCommand> {
        self.all.iter().filter(|c| c.is_enabled)
    }
    pub fn get(&self, id: Uuid) -> Option<&CustomCommand> {
        self.all.iter().find(|c| c.id == id)
    }
    /// By name only: a search for `rm` had better not list what deletes files.
    pub fn matching(&self, query: &str) -> Vec<CustomCommand> {
        let query = query.trim().to_lowercase();
        self.enabled().filter(|c| c.name.to_lowercase().contains(&query)).cloned().collect()
    }

    pub fn add(&mut self, d: &mut Defaults, draft: &CustomCommand) -> Result<CustomCommand, CommandError> {
        let value = validated(draft, &self.all)?;
        let mut all = self.all.clone();
        all.push(value.clone());
        self.commit(d, all);
        Ok(value)
    }
    /// A whole import in one go. Says how many were new.
    pub fn add_all(&mut self, d: &mut Defaults, drafts: &[CustomCommand]) -> usize {
        let mut all = self.all.clone();
        for draft in drafts {
            if let Ok(value) = validated(draft, &all) {
                all.push(value);
            }
        }
        let added = all.len() - self.all.len();
        self.commit(d, all);
        added
    }
    pub fn update(&mut self, d: &mut Defaults, draft: &CustomCommand) -> Result<(), CommandError> {
        if self.get(draft.id).is_none() {
            return Ok(());
        }
        let value = validated(draft, &self.all)?;
        self.change(d, draft.id, |c| *c = value);
        Ok(())
    }
    pub fn set_enabled(&mut self, d: &mut Defaults, id: Uuid, on: bool) {
        self.change(d, id, |c| c.is_enabled = on);
    }
    pub fn set_in_root_search(&mut self, d: &mut Defaults, id: Uuid, on: bool) {
        self.change(d, id, |c| c.in_root_search = on);
    }
    pub fn remove(&mut self, d: &mut Defaults, id: Uuid) {
        self.commit(d, self.all.iter().filter(|c| c.id != id).cloned().collect());
    }
    /// The whole set at once, as a backup brings it, without what is broken or there twice. Says how many are left.
    pub fn replace(&mut self, d: &mut Defaults, all: &[CustomCommand]) -> usize {
        self.commit(d, sanitized(all));
        self.all.len()
    }

    fn change(&mut self, d: &mut Defaults, id: Uuid, f: impl FnOnce(&mut CustomCommand)) {
        let mut all = self.all.clone();
        if let Some(c) = all.iter_mut().find(|c| c.id == id) {
            f(c);
            self.commit(d, all);
        }
    }
    fn commit(&mut self, d: &mut Defaults, all: Vec<CustomCommand>) {
        if all != self.all {
            self.all = all;
            self.persist(d);
        }
    }
    fn persist(&self, d: &mut Defaults) {
        d.set_raw(KEY, json!(self.all));
    }
}

/// `existing` is what the name must be unlike: the library, or a batch in progress.
fn validated(draft: &CustomCommand, existing: &[CustomCommand]) -> Result<CustomCommand, CommandError> {
    let value = draft.cleaned();
    if value.name.is_empty() {
        return Err(CommandError::EmptyName);
    }
    if value.command.is_empty() {
        return Err(CommandError::EmptyCommand);
    }
    if value.name.contains('\0') || value.command.contains('\0') {
        return Err(CommandError::InvalidCharacter);
    }
    let name = value.name.to_lowercase();
    if existing.iter().any(|c| c.id != value.id && c.name.to_lowercase() == name) {
        return Err(CommandError::DuplicateName);
    }
    Ok(value)
}
fn sanitized(all: &[CustomCommand]) -> Vec<CustomCommand> {
    let mut ids = HashSet::new();
    let mut out: Vec<CustomCommand> = vec![];
    for c in all {
        if let Ok(c) = validated(c, &out) {
            if ids.insert(c.id) {
                out.push(c);
            }
        }
    }
    out
}
