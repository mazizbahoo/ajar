//! Which routes and models the user has, and the one a new chat takes.

use super::installed::{Launch, Model, Override};
use super::policy::{NewChatAfter, OpensTo, Retention};
use super::{Connection, Installed, Selection, Source, ToolRounds};
use crate::settings::{Defaults, Key};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Read from the settings, changed here and written back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Routes {
    pub connections: Vec<Connection>,
    pub default_model: Option<Selection>,
    /// For each route the models its picker lists. No entry lists all it offers, later ones too.
    pub shown: BTreeMap<String, Vec<String>>,
    /// The model on this PC and the connections that are off without being gone.
    pub disabled: BTreeSet<String>,
    pub installed: BTreeSet<Installed>,
    pub overrides: BTreeMap<Installed, Override>,
    /// What the server on this PC offers. Asked each time, never stored.
    pub local_models: Vec<String>,
}

fn read<T: serde::de::DeserializeOwned>(defaults: &Defaults, key: Key) -> Option<T> {
    serde_json::from_value(defaults.get(key).clone()).ok()
}
fn write<T: Serialize>(defaults: &mut Defaults, key: Key, value: Option<&T>) {
    defaults.set(key, value.and_then(|v| serde_json::to_value(v).ok()).unwrap_or(Value::Null));
}

impl Routes {
    pub fn load(defaults: &Defaults, local_models: &[String]) -> Self {
        let overrides: BTreeMap<String, Override> = read(defaults, Key::AiInstalledOverrides).unwrap_or_default();
        let mut routes = Self {
            connections: read(defaults, Key::AiConnections).unwrap_or_default(),
            default_model: read(defaults, Key::AiDefaultModel),
            shown: read(defaults, Key::AiShownModels).unwrap_or_default(),
            disabled: read(defaults, Key::AiDisabledRoutes).unwrap_or_default(),
            installed: read(defaults, Key::AiInstalledProviders).unwrap_or_default(),
            overrides: overrides.into_iter().filter_map(|(k, v)| Some((Installed::parse(&k)?, v))).collect(),
            local_models: local_models.to_vec(),
        };
        let is_lost = |routes: &Self| match &routes.default_model {
            None => true,
            Some(Selection { source: Source::Installed(_), .. }) => false,
            Some(chosen) => !routes.is_enabled(&chosen.source) || !routes.knows(chosen),
        };
        if is_lost(&routes) {
            routes.default_model = routes.first_available();
        }
        routes
    }
    pub fn save(&self, defaults: &mut Defaults) {
        let overrides: BTreeMap<&str, &Override> = self.overrides.iter().map(|(k, v)| (k.raw(), v)).collect();
        let some = |is_empty: bool| !is_empty;
        write(defaults, Key::AiConnections, some(self.connections.is_empty()).then_some(&self.connections));
        write(defaults, Key::AiDefaultModel, self.default_model.as_ref());
        write(defaults, Key::AiShownModels, some(self.shown.is_empty()).then_some(&self.shown));
        write(defaults, Key::AiDisabledRoutes, some(self.disabled.is_empty()).then_some(&self.disabled));
        write(defaults, Key::AiInstalledProviders, some(self.installed.is_empty()).then_some(&self.installed));
        write(defaults, Key::AiInstalledOverrides, some(overrides.is_empty()).then_some(&overrides));
    }
    pub fn connection(&self, id: uuid::Uuid) -> Option<&Connection> {
        self.connections.iter().find(|c| c.id == id)
    }
    fn knows(&self, chosen: &Selection) -> bool {
        match chosen.source {
            Source::Api(id) => self.connection(id).is_some_and(|c| c.models.contains(&chosen.model)),
            // A server that is not up now doesn't lose what was chosen on it.
            Source::Local | Source::Installed(_) => true,
        }
    }
    pub fn select(&mut self, chosen: Selection) {
        if self.knows(&chosen) {
            self.default_model = Some(chosen);
        }
    }
    fn first_of(connection: &Connection, model: &str, effort: Option<&str>) -> Selection {
        let effort = connection.options_for(model).and_then(|o| o.resolved(effort));
        Selection::api(connection.id, model, effort.as_deref())
    }
    pub fn save_connection(&mut self, connection: Connection) {
        let connection = tidy(connection);
        let first = connection.models.first().map(|model| Self::first_of(&connection, model, None));
        match &self.default_model {
            None => self.default_model = first,
            Some(chosen) if chosen.source == Source::Api(connection.id) => {
                let is_kept = connection.models.contains(&chosen.model);
                let kept = Self::first_of(&connection, &chosen.model, chosen.effort.as_deref());
                self.default_model = if is_kept { Some(kept) } else { first };
            }
            Some(_) => {}
        }
        match self.connections.iter_mut().find(|c| c.id == connection.id) {
            Some(old) => *old = connection,
            None => self.connections.push(connection),
        }
    }
    pub fn remove_connection(&mut self, id: uuid::Uuid) {
        let source = Source::Api(id);
        self.connections.retain(|c| c.id != id);
        self.shown.remove(&source.key());
        self.disabled.remove(&source.key());
        if self.default_model.as_ref().is_some_and(|m| m.source == source) {
            self.default_model = self.first_available();
        }
    }
    /// Moves the default to what its command now offers, or off it once that is gone.
    pub fn reconcile(&mut self, kind: Installed, models: &[Model], is_gone: bool) {
        let source = Source::Installed(kind);
        let Some(chosen) = self.default_model.clone().filter(|m| m.source == source) else { return };
        if is_gone {
            self.default_model = self.first_available();
        } else if let Some(model) = models.iter().find(|m| m.id == chosen.model) {
            self.default_model = Some(chosen.with_effort(model.resolved(chosen.effort.as_deref())));
        } else if let Some(model) = models.iter().find(|m| m.is_default).or(models.first()) {
            self.default_model = Some(Selection { model: model.id.clone(), effort: model.resolved(None), source });
        }
    }
    /// With nothing chosen yet, takes what needs no account. Whatever was chosen stays.
    pub fn resolve_default(&mut self) {
        if self.default_model.is_none() {
            self.default_model = self.first_available();
        }
    }
    pub fn is_enabled(&self, source: &Source) -> bool {
        match source {
            Source::Installed(kind) => self.installed.contains(kind),
            _ => !self.disabled.contains(&source.key()),
        }
    }
    pub fn set_enabled(&mut self, source: &Source, on: bool) {
        match source {
            Source::Installed(kind) if on => drop(self.installed.insert(*kind)),
            Source::Installed(kind) => drop(self.installed.remove(kind)),
            _ if on => {
                self.disabled.remove(&source.key());
                self.resolve_default();
            }
            _ => {
                self.disabled.insert(source.key());
                if self.default_model.as_ref().is_none_or(|m| m.source == *source) {
                    self.default_model = self.first_available();
                }
            }
        }
    }
    pub fn is_shown(&self, model: &str, source: &Source) -> bool {
        self.shown.get(&source.key()).is_none_or(|all| all.iter().any(|m| m == model))
    }
    /// The default stays listed even when unticked, or the picker could not show what is chosen.
    pub fn is_offered(&self, model: &str, source: &Source) -> bool {
        let is_default = self.default_model.as_ref().is_some_and(|m| m.source == *source && m.model == model);
        is_default || self.is_shown(model, source)
    }
    /// `available` is all the route offers, for the first time one of them is hidden.
    pub fn show_model(&mut self, model: &str, on: bool, source: &Source, available: &[String]) {
        let mut shown = self.shown.get(&source.key()).cloned().unwrap_or_else(|| available.to_vec());
        shown.retain(|m| m != model && available.contains(m));
        if on {
            shown.push(model.into());
        }
        // With all of them back the entry goes, so one that is added later shows too.
        if available.iter().all(|m| shown.contains(m)) {
            self.shown.remove(&source.key());
        } else {
            self.shown.insert(source.key(), shown);
        }
    }
    pub fn show_all(&mut self, source: &Source) {
        self.shown.remove(&source.key());
    }
    pub fn hide_all(&mut self, source: &Source) {
        let kept = self.default_model.iter().filter(|m| m.source == *source).map(|m| m.model.clone());
        let kept = kept.collect();
        self.shown.insert(source.key(), kept);
    }

    // ---- How the commands are started

    pub fn override_of(&self, kind: Installed) -> Override {
        self.overrides.get(&kind).cloned().unwrap_or_default()
    }
    /// Answers whether anything changed.
    pub fn set_override(&mut self, kind: Installed, to: Override) -> bool {
        let is_new = to != self.override_of(kind);
        if to.is_empty() {
            self.overrides.remove(&kind);
        } else {
            self.overrides.insert(kind, to);
        }
        is_new
    }
    /// `values` holds what Windows keeps for this tool, and is only asked for when it has variables.
    pub fn launch(&self, kind: Installed, values: impl FnOnce() -> BTreeMap<String, String>) -> Launch {
        let own = self.override_of(kind);
        let mut environment = if own.environment_names.is_empty() { BTreeMap::new() } else { values() };
        environment.retain(|name, _| own.environment_names.contains(name));
        Launch { command_path: own.command_path, environment }
    }

    /// The model on this PC leads: it is free, private and needs no account, so never a surprise.
    fn first_available(&self) -> Option<Selection> {
        if self.is_enabled(&Source::Local) {
            if let Some(model) = self.local_models.first() {
                return Some(Selection::local(model));
            }
        }
        let mut on = self.connections.iter().filter(|c| self.is_enabled(&Source::Api(c.id)));
        on.find_map(|c| Some(Self::first_of(c, c.models.first()?, None)))
    }
}

/// The variables worth keeping: each real name once, in the user's order.
pub fn kept_variables(rows: &[(String, String)]) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    let is_kept = |(name, _): &&(String, String)| super::installed::is_variable_name(name) && seen.insert(name.clone());
    rows.iter().filter(is_kept).cloned().collect()
}

fn tidy(mut connection: Connection) -> Connection {
    connection.name = connection.name.trim().into();
    connection.base_url = connection.base_url.trim().into();
    let mut models: Vec<String> = vec![];
    for model in connection.models.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
        if !models.iter().any(|m| m == model) {
            models.push(model.into());
        }
    }
    let has = |model: &String| models.contains(model);
    connection.vision_models.retain(|m| has(m));
    let options = connection.reasoning_options.take().unwrap_or_default().into_iter();
    let options: BTreeMap<_, _> = options.filter(|(m, o)| has(m) && !o.efforts.is_empty()).collect();
    let limits = connection.output_limits.take().unwrap_or_default().into_iter();
    let limits: BTreeMap<_, _> = limits.filter(|(m, _)| has(m)).collect();
    connection.reasoning_options = (!options.is_empty()).then_some(options);
    connection.output_limits = (!limits.is_empty()).then_some(limits);
    connection.models = models;
    connection
}

// ---- What a number that is none of the steps reads as: the default

pub fn tool_rounds(defaults: &Defaults) -> ToolRounds {
    ToolRounds::parse(defaults.int(Key::AiToolRounds)).unwrap_or_default()
}
pub fn retention(defaults: &Defaults) -> Retention {
    let raw = defaults.int(Key::AiRetention);
    Retention::ALL.into_iter().find(|r| r.raw() == raw).unwrap_or_default()
}
pub fn opens_to(defaults: &Defaults) -> OpensTo {
    let raw = defaults.int(Key::AiOpensTo);
    OpensTo::ALL.into_iter().find(|r| r.raw() == raw).unwrap_or_default()
}
pub fn new_chat_after(defaults: &Defaults) -> NewChatAfter {
    let raw = defaults.int(Key::AiNewChatAfter);
    NewChatAfter::ALL.into_iter().find(|r| r.raw() == raw).unwrap_or_default()
}
