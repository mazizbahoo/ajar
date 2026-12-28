//! What the AI features hold: the routes and what is known of them, the chats, and the replies under way.

use super::codex::Codex;
use super::command;
use super::view::Told;
use crate::{Core, Ctx};
use ajar_core::ai::connection::{check_address, is_loopback};
use ajar_core::ai::chat::{Session, TEXT_BUDGET};
use ajar_core::ai::history::History;
use ajar_core::ai::installed::{Effort, Phase, Status};
use ajar_core::ai::live::{Live, Surfaces};
use ajar_core::ai::presets::Presets;
use ajar_core::ai::routes::{self, Routes};
use ajar_core::ai::{brand::Brand, Capabilities, HttpRoute, Installed, ProviderKind, Selection, Source, NO_EFFORT};
use ajar_core::ai::{discovery, installed::Launch};
use ajar_core::launcher::{CommandId, Icon};
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::commands::Stop;
use ajar_platform::web::Ask;
use ajar_platform::Platform;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

/// The model on this PC has a far smaller window than any other.
const LOCAL_BUDGET: usize = 6_000;
const MAX_MODEL_TITLE: usize = 26;

pub struct Ai {
    pub routes: Routes,
    pub chats: Surfaces,
    pub history: History,
    pub presets: Presets,
    statuses: BTreeMap<Installed, Status>,
    /// Counts the checks of each command, for a late answer to an older one to be left alone.
    checks: HashMap<Installed, u64>,
    /// The server on this PC.
    pub local: Phase,
    local_checks: u64,
    codex: Option<Codex>,
    pub(super) folder: PathBuf,
    /// The replies under way, by their chat and its count of them.
    pub(super) replies: HashMap<(u64, u64), Arc<Stop>>,
    /// Chats whose title is being asked for, so a quick second reply never asks twice.
    pub(super) naming: HashMap<Uuid, Arc<Stop>>,
    pub(crate) window: crate::chat_window::ChatWindow,
    /// The chat the history shows beside its list.
    pub(crate) preview: Option<Session>,
    pub(crate) quick_told: Told,
    pub(crate) history_told: Told,
}

/// One route, ready to be asked.
#[derive(Clone)]
pub enum Engine {
    Http { route: HttpRoute, key: String },
    Installed { kind: Installed, model: String, effort: Option<String>, launch: Launch },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelOption {
    pub selection: Selection,
    pub title: String,
    pub icon: Icon,
}
pub struct ModelGroup {
    pub title: String,
    pub options: Vec<ModelOption>,
}

pub fn key_name(id: Uuid) -> String {
    format!("ai-key/{id}")
}
pub fn headers_name(id: Uuid) -> String {
    format!("ai-headers/{id}")
}
pub fn launch_name(kind: Installed) -> String {
    format!("ai-launch/{}", kind.raw())
}
/// Names and their values, as one secret.
pub fn values(p: &dyn Platform, name: &str) -> BTreeMap<String, String> {
    p.secret(name).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

/// An unknown model keeps the plain sparkle rather than borrowing someone's mark.
pub fn brand_icon(brand: Option<Brand>) -> Icon {
    brand.map_or_else(|| Icon::symbol("sparkles"), |b| Icon::Brand { name: b.raw().into() })
}
pub fn local_title() -> String {
    tr!("Local Model")
}
fn command_icon(kind: Installed, model: &str) -> Icon {
    brand_icon(match kind {
        Installed::Codex => Some(Brand::OpenAi),
        Installed::Claude => Some(Brand::Claude),
        Installed::Grok => Some(Brand::Grok),
        Installed::Cursor => Some(Brand::Cursor),
        Installed::OpenCode => Brand::of_model(model),
    })
}
/// Shortened here and not by the layout: a label that gives way would take the row from the search field.
pub fn short_title(title: &str) -> String {
    let all: Vec<char> = title.chars().collect();
    if all.len() <= MAX_MODEL_TITLE {
        return title.into();
    }
    let keep = MAX_MODEL_TITLE / 2;
    let part = |p: &[char]| p.iter().collect::<String>();
    format!("{}…{}", part(&all[..keep]), part(&all[all.len() - keep..]))
}

impl Ai {
    pub fn new(data: &Path, now: f64) -> Self {
        Self {
            routes: Routes::default(),
            chats: Surfaces::new(now),
            history: History::new(data),
            presets: Presets::new(data),
            statuses: BTreeMap::new(),
            checks: HashMap::new(),
            local: Phase::Idle,
            local_checks: 0,
            codex: None,
            folder: data.join("ai"),
            replies: HashMap::new(),
            naming: HashMap::new(),
            window: Default::default(),
            preview: None,
            quick_told: Told::default(),
            history_told: Told::default(),
        }
    }
    pub(super) fn workspace(&self) -> PathBuf {
        self.folder.join("workspace")
    }
    pub(crate) fn codex(&mut self, cx: &Ctx) -> Codex {
        let make = || {
            let own = std::env::current_exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            let app = cx.app.clone();
            Codex::new(&self.folder.join("codex"), &own, env!("CARGO_PKG_VERSION"), move || {
                if let Some(app) = app.upgrade() {
                    app.with(|c| c.check_installed(Installed::Codex));
                }
            })
        };
        self.codex.get_or_insert_with(make).clone()
    }
    pub fn status(&self, kind: Installed) -> Status {
        self.statuses.get(&kind).cloned().unwrap_or_default()
    }

    // ---- Models

    /// All that can be asked now, the one on this PC first: it is the one nobody has to set up an account for.
    pub fn model_groups(&self) -> Vec<ModelGroup> {
        let r = &self.routes;
        let mut groups = vec![];
        let mut add = |title: String, source: Source, models: Vec<(String, String, Icon)>| {
            let options = models.into_iter().filter(|(id, ..)| r.is_offered(id, &source));
            let options = options.map(|(model, title, icon)| ModelOption {
                selection: Selection { source: source.clone(), model, effort: None },
                title,
                icon,
            });
            let options: Vec<_> = options.collect();
            if !options.is_empty() {
                groups.push(ModelGroup { title, options });
            }
        };
        if r.is_enabled(&Source::Local) {
            let models = r.local_models.iter().map(|m| (m.clone(), m.clone(), brand_icon(Brand::of_model(m)))).collect();
            add(tr!("On This PC"), Source::Local, models);
        }
        for kind in Installed::ALL.into_iter().filter(|k| r.installed.contains(k)) {
            let status = self.status(kind);
            if status.is_ready() {
                let models = status.models.iter().map(|m| (m.id.clone(), m.name.clone(), command_icon(kind, &m.id))).collect();
                add(kind.title().into(), Source::Installed(kind), models);
            }
        }
        for c in r.connections.iter().filter(|c| r.is_enabled(&Source::Api(c.id))) {
            let models = c.models.iter().map(|m| (m.clone(), m.clone(), brand_icon(Brand::of(c.provider, m)))).collect();
            add(c.title(), Source::Api(c.id), models);
        }
        groups
    }
    pub fn is_loading_models(&self) -> bool {
        let checks = |kind: &Installed| self.status(*kind).phase == Phase::Checking;
        self.routes.installed.iter().any(checks) || (self.local == Phase::Checking && self.routes.local_models.is_empty())
    }
    /// A route taken away in the settings falls back to the default rather than failing the chat.
    fn is_reachable(&self, chosen: &Selection) -> bool {
        match chosen.source {
            Source::Local => true,
            Source::Api(id) => self.routes.connection(id).is_some_and(|c| c.models.contains(&chosen.model)),
            Source::Installed(kind) => self.routes.installed.contains(&kind),
        }
    }
    /// The chat's own while it can be reached, or else the one a new chat takes.
    pub fn model(&self, chat: &Live) -> Option<Selection> {
        let own = chat.session.model.as_ref().filter(|m| self.is_reachable(m));
        own.or(self.routes.default_model.as_ref()).cloned()
    }
    pub fn capabilities(&self, model: Option<&Selection>) -> Capabilities {
        let Some(chosen) = model else { return Capabilities::NONE };
        match chosen.source {
            Source::Local => Capabilities::LOCAL,
            Source::Installed(Installed::Codex) => Capabilities::CODEX,
            Source::Installed(Installed::Claude) => Capabilities::CLAUDE_COMMAND,
            Source::Installed(kind @ Installed::OpenCode) => {
                let status = self.status(kind);
                let own = status.model(&chosen.model);
                Capabilities { images: own.is_some_and(|m| m.accepts_images), tools: own.is_some_and(|m| m.supports_tools), ..Capabilities::NONE }
            }
            Source::Installed(_) => Capabilities::NONE,
            Source::Api(id) => self.routes.connection(id).map_or(Capabilities::NONE, |c| c.capabilities(&chosen.model)),
        }
    }
    pub fn budget(model: Option<&Selection>) -> usize {
        if model.is_some_and(Selection::is_on_device) { LOCAL_BUDGET } else { TEXT_BUDGET }
    }
    pub fn efforts(&self, model: Option<&Selection>) -> Vec<Effort> {
        let Some(chosen) = model else { return vec![] };
        match chosen.source {
            Source::Local => vec![],
            Source::Installed(kind) => self.status(kind).model(&chosen.model).map(|m| m.efforts.clone()).unwrap_or_default(),
            Source::Api(id) => {
                let options = self.routes.connection(id).and_then(|c| c.options_for(&chosen.model));
                options.map(|o| o.efforts.iter().map(|e| Effort::new(e)).collect()).unwrap_or_default()
            }
        }
    }
    /// The list only names a model; the effort it comes with is the one its route starts from.
    pub fn with_default_effort(&self, chosen: &Selection) -> Selection {
        chosen.with_effort(match chosen.source {
            Source::Local => None,
            Source::Installed(kind) => self.status(kind).model(&chosen.model).and_then(|m| m.resolved(None)),
            Source::Api(id) => {
                let options = self.routes.connection(id).and_then(|c| c.options_for(&chosen.model));
                options.and_then(|o| o.resolved(None))
            }
        })
    }
    pub fn model_title(&self, model: Option<&Selection>) -> String {
        let Some(chosen) = model else { return tr!("Choose Model") };
        let named = match chosen.source {
            Source::Installed(kind) => self.status(kind).model(&chosen.model).map(|m| m.name.clone()),
            _ => None,
        };
        short_title(&named.unwrap_or_else(|| chosen.model.clone()))
    }
    /// From the choice and not from the list, which comes after the first picture of it.
    pub fn model_icon(&self, model: Option<&Selection>) -> Icon {
        let Some(chosen) = model else { return brand_icon(None) };
        match chosen.source {
            Source::Local => brand_icon(Brand::of_model(&chosen.model)),
            Source::Installed(kind) => command_icon(kind, &chosen.model),
            Source::Api(id) => brand_icon(self.routes.connection(id).and_then(|c| Brand::of(c.provider, &chosen.model))),
        }
    }
    pub fn effort_title(&self, model: Option<&Selection>) -> String {
        let chosen = model.and_then(|m| m.effort.as_deref());
        let own = chosen.and_then(|id| self.efforts(model).into_iter().find(|e| e.id == id));
        own.map_or_else(|| tr!("Reasoning"), |e| e.title())
    }
}

impl Core {
    // ---- The switch

    pub(crate) fn load_ai(&mut self) {
        let known = std::mem::take(&mut self.ai.routes.local_models);
        self.ai.routes = Routes::load(&self.defaults, &known);
    }
    /// Keeps what was changed in the routes.
    pub(crate) fn save_routes(&mut self) {
        self.ai.routes.save(&mut self.defaults);
    }
    pub(crate) fn apply_ai_enabled(&mut self) {
        let now = self.now();
        if !self.defaults.bool(Key::AiEnabled) {
            self.ai.naming.drain().for_each(|(_, stop)| stop.set());
            // Before the history closes: a reply that is cancelled saves the chat it ends.
            self.stop_replies();
            self.ai.chats.reset(&mut self.ai.history, now);
            self.close_chat_window();
            self.apply_routes();
            self.ai.history.close();
            if matches!(self.palette.mode(), PaletteMode::Ai | PaletteMode::AiHistory) {
                self.palette.prepare(PaletteMode::Launcher);
            }
            return;
        }
        command::remove_old_files(&self.ai.workspace());
        self.ai.presets.load();
        self.ai.history.load();
        // Only while it is on: off means the file is left alone, however old it gets.
        self.apply_ai_retention();
        self.apply_routes();
    }
    pub(crate) fn apply_ai_retention(&mut self) {
        let cutoff = routes::retention(&self.defaults).cutoff(self.now());
        if let Some(cutoff) = cutoff.filter(|_| self.defaults.bool(Key::AiEnabled)) {
            self.ai.history.prune(cutoff);
        }
    }
    pub(crate) fn ai_setting_changed(&mut self, key: Key) {
        match key {
            Key::AiEnabled => {
                self.apply_ai_enabled();
                self.apply_mcp();
            }
            Key::AiConnections | Key::AiDefaultModel | Key::AiShownModels | Key::AiDisabledRoutes | Key::AiInstalledProviders | Key::AiInstalledOverrides => {
                self.load_ai();
                self.apply_routes();
            }
            Key::AiRetention => self.apply_ai_retention(),
            Key::McpEnabled => self.apply_mcp(),
            Key::AiLocalAddress => {
                self.ai.routes.local_models.clear();
                self.ai.local = Phase::Idle;
            }
            _ => {}
        }
    }

    // ---- What is known of the routes

    /// Nothing is started or asked here but what the user switched on.
    fn uses_routes(&self) -> bool {
        self.defaults.bool(Key::AiEnabled) || self.defaults.bool(Key::QuickActionsEnabled)
    }
    /// Lets go of the commands that are off, and looks at those that are on the first time.
    pub(crate) fn apply_routes(&mut self) {
        let uses = self.uses_routes();
        for kind in Installed::ALL {
            if !uses || !self.ai.routes.installed.contains(&kind) {
                *self.ai.checks.entry(kind).or_default() += 1;
                self.ai.statuses.remove(&kind);
                if kind == Installed::Codex {
                    if let Some(codex) = &self.ai.codex {
                        let codex = codex.clone();
                        std::thread::spawn(move || codex.stop());
                    }
                }
            }
        }
        if !uses {
            self.ai.local_checks += 1;
            self.ai.local = Phase::Idle;
        }
        self.repair_quick_models();
    }
    /// Asks what is not known yet, for the picker and for a model's name in the header.
    pub(crate) fn prepare_models(&mut self) {
        if !self.uses_routes() {
            return;
        }
        for kind in self.ai.routes.installed.clone() {
            if self.ai.status(kind).phase == Phase::Idle {
                self.check_installed(kind);
            }
        }
        if self.ai.local != Phase::Ready {
            self.check_local();
        }
    }
    /// On the way into a chat. Only a command has to be looked at; every other route is settled on the disk.
    pub(crate) fn warm_models(&mut self) {
        match self.ai.routes.default_model.as_ref().map(|m| &m.source) {
            Some(Source::Api(_)) => {}
            _ => self.prepare_models(),
        }
    }
    pub(crate) fn launch_of(&self, kind: Installed) -> Launch {
        self.ai.routes.launch(kind, || values(&*self.cx.platform, &launch_name(kind)))
    }
    pub(crate) fn check_installed(&mut self, kind: Installed) {
        if !self.uses_routes() || !self.ai.routes.installed.contains(&kind) {
            return;
        }
        let turn = self.ai.checks.entry(kind).or_default();
        *turn += 1;
        let turn = *turn;
        self.ai.statuses.insert(kind, Status { phase: Phase::Checking, ..Status::default() });
        let (launch, folder, codex) = (self.launch_of(kind), self.ai.workspace(), self.ai.codex(&self.cx));
        self.background(
            move |p| if kind == Installed::Codex { codex.check(p, &launch) } else { command::probe(p, kind, &launch, &folder) },
            move |c, status| {
                if c.ai.checks.get(&kind) != Some(&turn) {
                    return;
                }
                if status.is_ready() || status.is_gone() {
                    let before = c.ai.routes.default_model.clone();
                    c.ai.routes.reconcile(kind, &status.models, status.is_gone());
                    if c.ai.routes.default_model != before {
                        c.save_routes();
                    }
                }
                c.ai.statuses.insert(kind, status);
                c.command_checked(kind);
                c.repair_quick_models();
            },
        );
    }
    /// Asks the server on this PC for its models.
    pub(crate) fn check_local(&mut self) {
        if !self.uses_routes() || self.ai.local == Phase::Checking || !self.ai.routes.is_enabled(&Source::Local) {
            return;
        }
        self.ai.local = Phase::Checking;
        self.ai.local_checks += 1;
        let (turn, address) = (self.ai.local_checks, self.defaults.str(Key::AiLocalAddress).to_owned());
        self.background(
            move |p| {
                let missing = || tr!("No model server answers at %@. Start Ollama, or change the address in AI Settings.", address);
                // A model of another computer would not be one on this PC.
                if check_address(&address).is_err() || !is_loopback(&address) {
                    return Err(tr!("The local model's address has to be on this PC."));
                }
                let query = discovery::query(ProviderKind::Compatible, &address, "", ajar_core::brand::NAME, &BTreeMap::new());
                let ask = query.headers.iter().fold(Ask::new("GET", &query.url), |ask, (name, value)| ask.header(name, value));
                let mut body = vec![];
                let head = p.ask(&ask, &Stop::default(), &mut |_, bytes| {
                    body.extend(bytes);
                    body.len() < 4 << 20
                });
                let head = head.map_err(|_| missing())?;
                let models = (head.status == 200).then(|| discovery::decode(&body, false).ok()).flatten().ok_or_else(missing)?;
                Ok(models.into_iter().map(|m| m.id).collect::<Vec<_>>())
            },
            move |c, found| {
                if c.ai.local_checks != turn {
                    return;
                }
                match found {
                    Ok(models) if models.is_empty() => {
                        c.ai.local = Phase::Failed(tr!("The model server on this PC has no models yet. Add one, for instance with `ollama pull`."));
                        c.ai.routes.local_models.clear();
                    }
                    Ok(models) => {
                        c.ai.local = Phase::Ready;
                        c.ai.routes.local_models = models;
                        c.ai.routes.resolve_default();
                    }
                    Err(why) => {
                        c.ai.local = Phase::Failed(why);
                        c.ai.routes.local_models.clear();
                    }
                }
                c.local_checked();
            },
        );
    }

    // ---- One route, ready

    /// Why it can't be asked, in one sentence.
    pub(crate) fn engine(&self, model: Option<&Selection>) -> Result<Engine, String> {
        let chosen = model.ok_or_else(|| match &self.ai.local {
            // With nothing set up, the way that needs no account is the one worth naming.
            Phase::Failed(why) if self.ai.routes.connections.is_empty() && self.ai.routes.installed.is_empty() => why.clone(),
            _ => tr!("Choose a default AI model in Settings."),
        })?;
        let off = |title: &str| tr!("%@ is disabled in AI Settings.", title);
        let is_on = self.ai.routes.is_enabled(&chosen.source);
        match chosen.source {
            Source::Local if !is_on => Err(off(&local_title())),
            Source::Local => match &self.ai.local {
                Phase::Failed(why) => Err(why.clone()),
                _ => {
                    let route = HttpRoute::new(ProviderKind::Compatible, self.defaults.str(Key::AiLocalAddress), &chosen.model);
                    Ok(Engine::Http { route, key: String::new() })
                }
            },
            Source::Installed(kind) if !is_on => Err(off(kind.title())),
            Source::Installed(kind) => {
                match self.ai.status(kind).phase {
                    Phase::NotInstalled if kind != Installed::Codex => return Err(tr!("Install %@ before using this model.", kind.title())),
                    Phase::SignInRequired if kind != Installed::Codex => return Err(tr!("Sign in with `%@` first.", kind.sign_in_command())),
                    _ => {}
                }
                Ok(Engine::Installed { kind, model: chosen.model.clone(), effort: chosen.effort.clone(), launch: self.launch_of(kind) })
            }
            Source::Api(id) => {
                let connection = self.ai.routes.connection(id).ok_or_else(|| tr!("Choose an API connection in Settings."))?;
                if !is_on {
                    return Err(off(&connection.title()));
                }
                let base_url = check_address(&connection.base_url).map_err(|e| e.to_string())?;
                let p = &*self.cx.platform;
                let (key, headers) = (p.secret(&key_name(id)).unwrap_or_default(), values(p, &headers_name(id)));
                if !is_loopback(&base_url) && key.is_empty() && headers.is_empty() {
                    return Err(tr!("Add an API key in Settings."));
                }
                let effort = connection.offered_effort(chosen.effort.as_deref(), &chosen.model);
                let disables_thinking = effort.as_deref() == Some(NO_EFFORT) && connection.takes_thinking_field();
                let max_output_tokens = connection.output_limits.as_ref().and_then(|all| all.get(&chosen.model)).copied();
                let route = HttpRoute::new(connection.provider, &base_url, &chosen.model);
                Ok(Engine::Http { route: HttpRoute { effort, disables_thinking, max_output_tokens, headers, ..route }, key })
            }
        }
    }
    /// We run a local server ourselves only while some chat's route can't.
    pub(crate) fn every_chat_runs_its_own_tools(&mut self) -> bool {
        let models: Vec<_> = self.ai.chats.all().map(|live| live.session.model.clone()).collect();
        let reachable = |m: Option<Selection>| m.filter(|m| self.ai.is_reachable(m)).or(self.ai.routes.default_model.clone());
        models.into_iter().all(|m| reachable(m).is_some_and(|m| m.runs_its_own_tools()))
    }
    pub(crate) fn ai_is_on(&self) -> bool {
        self.defaults.bool(Key::AiEnabled) && self.offers(CommandId::QuickAI)
    }
}
