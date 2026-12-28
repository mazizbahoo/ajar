//! Which model does the work: one for all the actions, apart from the chat's, and any action may have its own.

use super::Action;
use crate::ai::{Connection, Selection, Source};
use crate::settings::{Defaults, Key};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Models {
    /// A grammar fix is asked for far oftener than a chat's turn, so it doesn't start out on a route that bills.
    pub shared: Option<Selection>,
    /// By the action's id. One without an entry follows `shared`.
    overrides: BTreeMap<String, Selection>,
}

fn reaches(chosen: &Selection, connections: &[Connection]) -> bool {
    match chosen.source {
        Source::Api(id) => connections.iter().any(|c| c.id == id && c.models.contains(&chosen.model)),
        _ => true,
    }
}
/// `gone` are the commands that answer nothing any more.
fn repaired(chosen: Selection, available: &[Selection], gone: &[Source], fallback: Option<&Selection>) -> Option<Selection> {
    if !matches!(chosen.source, Source::Installed(_)) {
        return Some(chosen);
    }
    let mut same = available.iter().filter(|m| m.source == chosen.source).peekable();
    if let Some(first) = same.peek().cloned().cloned() {
        return Some(if same.any(|m| m.model == chosen.model) { chosen } else { first });
    }
    if !gone.contains(&chosen.source) {
        return Some(chosen);
    }
    fallback.filter(|f| !gone.contains(&f.source) && **f != chosen).cloned()
}

impl Models {
    pub fn load(d: &Defaults) -> Self {
        let read = |key| d.get(key).clone();
        Self {
            shared: serde_json::from_value(read(Key::QuickActionModel)).ok(),
            overrides: serde_json::from_value(read(Key::QuickActionModelOverrides)).unwrap_or_default(),
        }
    }
    pub fn save(&self, d: &mut Defaults) {
        let some = |is_empty: bool, value: serde_json::Result<Value>| if is_empty { Value::Null } else { value.unwrap_or_default() };
        d.set(Key::QuickActionModel, some(self.shared.is_none(), serde_json::to_value(&self.shared)));
        d.set(Key::QuickActionModelOverrides, some(self.overrides.is_empty(), serde_json::to_value(&self.overrides)));
    }
    pub fn of(&self, action: &Action) -> Option<&Selection> {
        self.own(action).or(self.shared.as_ref())
    }
    pub fn own(&self, action: &Action) -> Option<&Selection> {
        self.overrides.get(&action.id())
    }
    pub fn set_own(&mut self, action: &Action, chosen: Option<Selection>) {
        match chosen {
            _ if action.translates() => {}
            Some(own) => drop(self.overrides.insert(action.id(), own)),
            None => drop(self.overrides.remove(&action.id())),
        }
    }
    /// With nothing chosen, takes the model on this PC, which needs no account, or else the chat's.
    pub fn resolve(&mut self, local: Option<&str>, fallback: Option<&Selection>) {
        if self.shared.is_none() {
            self.shared = local.map(Selection::local).or_else(|| fallback.cloned());
        }
    }
    /// A connection that was removed must not leave a choice nothing can answer.
    pub fn repair(&mut self, connections: &[Connection], fallback: Option<&Selection>) {
        if self.shared.as_ref().is_some_and(|m| !reaches(m, connections)) {
            self.shared = fallback.cloned();
        }
        self.overrides.retain(|_, m| reaches(m, connections));
    }
    /// An action's own choice that is dead goes, rather than become another, so the action follows the rest again.
    pub fn repair_installed(&mut self, available: &[Selection], gone: &[Source], fallback: Option<&Selection>) {
        self.shared = self.shared.take().and_then(|m| repaired(m, available, gone, fallback));
        let all = std::mem::take(&mut self.overrides).into_iter();
        self.overrides = all.filter_map(|(id, m)| Some((id, repaired(m, available, gone, None)?))).collect();
    }
}
