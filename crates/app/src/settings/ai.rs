//! The AI page, and what opens over it: the providers, one API connection, a chat preset and an MCP server.

use super::quick_actions::ActionDraft;
use super::{Act, Line, Page};
use crate::ai::command::has_managed_policy;
use crate::ai::state::{brand_icon, headers_name, key_name, launch_name, local_title, values};
use crate::dialog::{Dialog, Role, Tone};
use crate::mcp::{connection, oauth};
use crate::Core;
use ajar_core::ai::brand::Brand;
use ajar_core::ai::connection::{check_address, check_headers, is_loopback, resolve_key, same_destination, KeyOutcome};
use ajar_core::ai::discovery::{self, Footer, Model, Problem, State};
use ajar_core::ai::installed::{is_variable_name, Effort, Phase};
use ajar_core::ai::plan_usage::duration_text;
use ajar_core::ai::policy::{NewChatAfter, OpensTo, Retention};
use ajar_core::ai::presets::{Preset, SYMBOL};
use ajar_core::ai::routes::{kept_variables, opens_to, Routes};
use ajar_core::ai::{Connection, Installed, ProviderKind, Selection, Source, ToolRounds};
use ajar_core::custom_commands::raycast;
use ajar_core::launcher::entry::Icon;
use ajar_core::mcp::oauth::{resource, Credentials, Status as SignIn};
use ajar_core::mcp::{self, Secrets, Server, Transport, Trust, DEFAULT_HEADER};
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::{brand, counted, tr};
use ajar_platform::commands::Stop;
use ajar_platform::web::Ask;
use ajar_platform::Choose;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

/// The symbols a chat preset can carry.
const SYMBOLS: [&str; 28] = [
    "text.bubble", "bubble.left.and.bubble.right", "person.crop.circle", "brain", "lightbulb", "sparkles", "graduationcap", "book",
    "doc.text", "pencil.and.outline", "magnifyingglass", "chart.bar", "globe", "character.bubble", "curlybraces", "terminal", "ladybug",
    "hammer", "paintbrush", "megaphone", "envelope", "briefcase", "cart", "heart", "star", "flag", "leaf", "bolt",
];
/// More than this and the list of models can be searched.
const FILTERED: usize = 8;
/// Typing rests this long before a provider is asked for its models.
const PAUSE: Duration = Duration::from_millis(450);

/// What is open over the page. One of them may stand over the providers.
#[derive(Default)]
pub(super) struct Panels {
    /// Tells one opening from the next, so nothing typed in the last one stays.
    id: u64,
    providers: Option<Providers>,
    pub(super) over: Option<Over>,
    /// Why a server could not be removed.
    refused: Option<String>,
}
pub(super) enum Over {
    Connection(Box<ConnectionDraft>),
    Preset(Box<PresetDraft>),
    Server(Box<ServerDraft>),
    Action(Box<ActionDraft>),
}
#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Overview,
    Models,
    Advanced,
}
struct Providers {
    route: Source,
    tab: Tab,
    query: String,
    /// Whether each connection has a key, and headers of its own. Looked up once: a page never waits for Windows.
    keys: HashMap<Uuid, (bool, bool)>,
    is_managed: bool,
    variables: Vec<Row>,
    failed: bool,
}
#[derive(Clone, PartialEq)]
struct Row {
    id: u64,
    name: String,
    value: String,
}
impl Row {
    fn pair(&self) -> (String, String) {
        (self.name.trim().into(), self.value.clone())
    }
}
pub(super) struct ConnectionDraft {
    now: Connection,
    was: Connection,
    is_new: bool,
    has_key: bool,
    key: String,
    headers: Vec<Row>,
    query: String,
    /// Counts the times the search field was emptied for the user.
    cleared: u64,
    found: State,
    turn: u64,
    error: Option<String>,
}
pub(super) struct PresetDraft {
    now: Preset,
    is_new: bool,
    title: String,
    error: Option<String>,
}
#[derive(PartialEq)]
enum Probe {
    Idle,
    Running,
    Found(usize),
    Failed(String),
}
pub(super) struct ServerDraft {
    server: Server,
    is_new: bool,
    is_command: bool,
    has_oauth: bool,
    client_id: String,
    client_secret: String,
    stored: Option<Credentials>,
    url: String,
    header: String,
    value: String,
    command: String,
    arguments: String,
    environment: String,
    probe: Probe,
    is_busy: bool,
    /// Counts what makes an answer that is still out worthless.
    turn: u64,
    error: Option<String>,
}

impl ServerDraft {
    fn new(server: Option<Server>, secrets: Secrets) -> Self {
        let is_new = server.is_none();
        let http = Transport::Http { url: String::new(), header_name: DEFAULT_HEADER.into() };
        let server = server.unwrap_or_else(|| Server::new("", http));
        let (mut url, mut header, mut command, mut arguments) = (String::new(), DEFAULT_HEADER.to_owned(), String::new(), String::new());
        match &server.transport {
            Transport::Http { url: u, header_name } => (url, header) = (u.clone(), header_name.clone()),
            Transport::Stdio { command: c, arguments: a, .. } => {
                command = c.clone();
                arguments = a.iter().map(|a| quoted(a)).collect::<Vec<_>>().join(" ");
            }
        }
        let environment: Vec<String> = secrets.environment.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let own = secrets.oauth.clone().unwrap_or_default();
        Self {
            is_new,
            is_command: matches!(server.transport, Transport::Stdio { .. }),
            has_oauth: server.oauth == Some(true),
            client_id: own.client_id,
            client_secret: own.client_secret,
            stored: secrets.oauth,
            url,
            header,
            value: secrets.header_value,
            command,
            arguments,
            environment: environment.join("\n"),
            probe: Probe::Idle,
            is_busy: false,
            turn: 0,
            error: None,
            server,
        }
    }
    fn supplied(&self) -> Credentials {
        Credentials::supplied(&self.client_id, &self.client_secret)
    }
    fn finished(&self) -> (Server, Secrets) {
        let mut server = self.server.clone();
        if self.is_command {
            let environment = mcp::environment(&self.environment);
            server.oauth = None;
            server.transport = Transport::Stdio {
                command: self.command.trim().into(),
                arguments: mcp::arguments(&self.arguments),
                environment_keys: environment.keys().cloned().collect(),
            };
            return (server, Secrets { environment, ..Secrets::default() });
        }
        server.oauth = self.has_oauth.then_some(true);
        server.transport = Transport::Http { url: self.url.trim().into(), header_name: self.header.trim().into() };
        let secrets = match self.has_oauth {
            true => Secrets { oauth: Some(self.supplied()), ..Secrets::default() },
            false => Secrets { header_value: self.value.clone(), ..Secrets::default() },
        };
        (server, secrets)
    }
    fn problem(&self) -> Option<String> {
        match self.is_command {
            false => check_address(&self.url).err().map(|e| e.to_string()),
            true if self.command.trim().is_empty() => Some(tr!("Enter the command that starts this server.")),
            true => None,
        }
    }
}
/// As it has to be typed to come out as one word again.
fn quoted(word: &str) -> String {
    match word {
        w if !w.is_empty() && !w.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'') => w.into(),
        w if w.contains('"') => format!("'{w}'"),
        w => format!("\"{w}\""),
    }
}

impl Line {
    /// Words typed into the line. `more` says how: `secret`, `late` for only when it is left, `mono`, `short`.
    pub(super) fn typed(self, value: &str, prompt: impl Into<String>, label: &str, more: Value, act: impl Fn(&mut Core, &Value) + Send + Sync + 'static) -> Self {
        let mut view = json!({ "k": "field", "value": value, "prompt": prompt.into(), "label": label, "secret": false });
        if let Value::Object(more) = more {
            view.as_object_mut().unwrap().extend(more);
        }
        self.control(view, act)
    }
    pub(super) fn area(self, value: &str, prompt: impl Into<String>, label: &str, hides: bool, act: impl Fn(&mut Core, &str) + Send + Sync + 'static) -> Self {
        let view = json!({ "k": "area", "value": value, "prompt": prompt.into(), "label": label, "hides": hides });
        self.with("stacked", true).control(view, move |c, v| act(c, v.as_str().unwrap_or_default()))
    }
    fn segments(self, now: Value, options: Vec<(Value, String)>, act: impl Fn(&mut Core, &Value) + Send + Sync + 'static) -> Self {
        let options: Vec<Value> = options.into_iter().map(|(value, title)| json!({ "value": value, "title": title, "text": title })).collect();
        self.control(json!({ "k": "segments", "value": now, "options": options }), act)
    }
    /// A path or an address, cut in the middle where it doesn't fit.
    fn code(mut self, text: &str) -> Self {
        self.controls.push(super::Control { view: super::object(json!({ "k": "code", "text": text })), act: None });
        self
    }
    /// A sentence in the second colour, with a symbol before it.
    fn quiet(key: &str, symbol: &str, text: impl Into<String>) -> Self {
        Self::item(key, text).icon(Icon::plain(symbol)).with("says", "quiet")
    }
    fn warning(key: &str, text: impl Into<String>) -> Self {
        Self::item(key, text).icon(Icon::plain("exclamationmark.triangle")).with("says", "plain").with("tone", "warning")
    }
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn cancel() -> (String, String) {
    (tr!("Cancel"), tr!("Save"))
}
/// A model by itself, as the list names it.
fn key_of(m: &Selection) -> Value {
    serde_json::to_string(&m.with_effort(None)).unwrap_or_default().into()
}
pub(super) type Chosen = Arc<dyn Fn(&mut Core, Option<Selection>) + Send + Sync>;

impl Page<'_> {
    pub(super) fn ai(&mut self) {
        let c = self.c;
        let on = c.defaults.bool(Key::AiEnabled);
        self.untitled("AI").line(
            Line::new("Enable AI").lead(SettingsTab::Ai).sub(tr!("Nothing is loaded or sent while it is off.")).switch(c, Key::AiEnabled),
        );
        self.untitled("Providers").line(Line::new("Providers").sub(c.provider_summary()).button(tr!("Manage…"), Core::show_providers));
        self.feature_commands("Commands", on, &[]);

        self.group("Default").enabled(on);
        if let Phase::Failed(why) = &c.ai.local {
            if c.ai.routes.is_enabled(&Source::Local) {
                self.line(Line::quiet("local", "desktopcomputer", why.clone()).button(tr!("Check Again"), Core::check_local));
            }
        }
        let own = c.ai.routes.default_model.clone();
        let choose: Chosen = Arc::new(|c, m| {
            if let Some(m) = m {
                c.change_routes(|r| r.select(m));
            }
        });
        self.lines(c.model_lines(own.as_ref(), None, false, (Line::new("Default model"), Line::new("Reasoning effort")), choose));
        self.footer(match &own {
            Some(m) if m.is_on_device() => tr!("The local model runs on this PC. Nothing leaves it."),
            Some(_) => tr!("Only the selected provider is contacted."),
            None => tr!("Start a model server on this PC, such as Ollama, or add a provider above."),
        });

        let rounds = ToolRounds::ALL.map(|r| (r.raw().into(), r.title()));
        self.group("Chat")
            .enabled(on)
            .line(Line::new("Web search").sub(tr!("Codex and OpenRouter only. Prompts go to a search engine.")).switch(c, Key::AiWebSearch))
            .line(Line::new("Suggested replies").sub(tr!("Next steps the model offers as buttons after a reply.")).switch(c, Key::AiChoices))
            .line(Line::new("Expand thinking").sub(tr!("Thinking blocks start expanded instead of collapsed.")).switch(c, Key::AiExpandsReasoning))
            .line(
                Line::new("Tool call rounds")
                    .sub(tr!("A reply stops after this many; Unlimited runs until Stop. API connections, Codex and Claude."))
                    .choice(c, Key::AiToolRounds, rounds.into()),
            );

        self.group("Usage")
            .enabled(on)
            .line(
                Line::new("Show usage in system tray")
                    .sub(tr!("Claude and Codex plan limits, read from the commands signed in on this PC."))
                    .switch(c, Key::AiUsageMenuBar),
            )
            .line(
                Line::new("Usage alerts")
                    .sub(tr!("A notice when a limit reaches 80 or 95 percent, and when a nearly spent one resets."))
                    .dim(!c.defaults.bool(Key::AiUsageMenuBar))
                    .switch(c, Key::AiUsageAlerts),
            );

        let opens = OpensTo::ALL.map(|o| (o.raw().into(), o.title()));
        self.group("Conversations").enabled(on).footer(tr!("Conversations stay on this PC, outside settings backups.")).line(
            Line::new("Opens to").sub(tr!("What Quick AI and the AI Chat window show when you open them.")).choice(c, Key::AiOpensTo, opens.into()),
        );
        if opens_to(&c.defaults) == OpensTo::Recent {
            let after = NewChatAfter::ALL.map(|a| (a.raw().into(), a.title()));
            self.line(Line::new("Start a new conversation after").choice(c, Key::AiNewChatAfter, after.into()));
        }
        let kept = Retention::ALL.map(|r| (r.raw().into(), r.title()));
        self.line(Line::new("Keep conversations").sub(tr!("Older ones are deleted, except pinned chats.")).choice(c, Key::AiRetention, kept.into()));

        let prompt = c.defaults.str(Key::AiSystemPrompt);
        self.group("System prompt")
            .enabled(on)
            .footer(tr!("Sent before every message, after %@'s own. Both are billed each turn.", brand::NAME))
            .line(
                Line::new("Send a system prompt")
                    .sub(tr!("Off also skips %@'s own prompt.", brand::NAME))
                    .switch(c, Key::AiSystemPromptEnabled),
            )
            .line(Line::item("prompt", "").dim(!c.defaults.bool(Key::AiSystemPromptEnabled)).area(prompt, "", &tr!("System prompt"), true, |c, t| {
                c.set_setting(Key::AiSystemPrompt, t.into())
            }));

        self.group("Chat Presets").enabled(on).footer(tr!("A preset's instructions replace the system prompt in the chats it starts."));
        for preset in &c.ai.presets.all {
            let (id, gone, name) = (preset.id, preset.id, preset.name.clone());
            let mut line = Line::item(&id.to_string(), name.clone()).icon(Icon::plain(preset.symbol()));
            if let Some(model) = &preset.model {
                line = line.sub(c.ai.model_title(Some(model)));
            }
            self.line(
                line.glyph("pencil", tr!("Edit %@", name), move |c| c.edit_preset(Some(id)))
                    .delete(tr!("Delete %@", name), move |c| c.ask_to_delete_preset(gone)),
            );
        }
        self.line(Line::action("Add Chat Preset", |c| c.edit_preset(None)));

        let runs = c.defaults.bool(Key::McpEnabled);
        self.group("MCP Servers")
            .enabled(on)
            .footer(tr!("Type @slug to address one server. A chat asks before its first tool call."))
            .line(Line::new("Enable MCP servers").switch(c, Key::McpEnabled));
        if c.mcp.servers.is_empty() {
            self.line(Line::item("none", tr!("No MCP servers yet.")).with("says", "quiet").dim(!runs));
        }
        for server in &c.mcp.servers {
            let (id, name) = (server.id, server.title().to_owned());
            // The handle first: it is what has to be typed.
            let state = if server.is_enabled { c.mcp_status(id).label() } else { tr!("Disabled") };
            let sub = format!("@{} · {state} · {}", server.slug, server.transport.summary());
            self.line(
                Line::item(&id.to_string(), name.clone())
                    .icon(Icon::plain("wrench.and.screwdriver"))
                    .sub(sub)
                    .dim(!runs)
                    .glyph("pencil", tr!("Edit %@", name), move |c| c.edit_server(Some(id)))
                    .delete(tr!("Remove %@", name), move |c| c.ask_to_remove_server(id)),
            );
        }
        self.line(Line::action("Add MCP Server", |c| c.edit_server(None)).dim(!runs));
        if let Some(why) = &c.settings.ai.refused {
            self.line(Line::warning("refused", why.clone()));
        }
    }
}

impl Core {
    /// Changes the routes, keeps them, and looks at what that turned on.
    pub(crate) fn change_routes(&mut self, change: impl FnOnce(&mut Routes)) {
        change(&mut self.ai.routes);
        self.save_routes();
        self.apply_routes();
        self.prepare_models();
    }
    fn provider_summary(&self) -> String {
        let ready = Installed::ALL.into_iter().filter(|k| self.ai.status(*k).is_ready());
        let mut all: Vec<String> = ready.map(|k| k.title().into()).collect();
        if self.ai.local == Phase::Ready {
            all.insert(0, local_title());
        }
        let count = self.ai.routes.connections.len();
        if count > 0 {
            all.push(counted!(count, "%@ API connection", "%@ API connections"));
        }
        if all.is_empty() { tr!("No external providers ready") } else { all.join(", ") }
    }
    /// The two lines that choose a model. `inherited` offers none at all, under that name.
    pub(super) fn model_lines(&self, now: Option<&Selection>, inherited: Option<String>, off_device: bool, lines: (Line, Line), choose: Chosen) -> Vec<Line> {
        let mut options: Vec<Value> = inherited.map(|title| json!({ "value": null, "title": title })).into_iter().collect();
        let mut has_any = false;
        for group in self.ai.model_groups() {
            for option in group.options.iter().filter(|o| !off_device || !o.selection.is_on_device()) {
                has_any = true;
                options.push(json!({ "value": key_of(&option.selection), "title": option.title, "section": group.title }));
            }
        }
        if !has_any {
            return vec![Line::quiet("no model", "sparkles", tr!("No AI provider configured"))];
        }
        let value = now.map_or(Value::Null, key_of);
        if let Some(m) = now.filter(|_| !options.iter().any(|o| o["value"] == value)) {
            options.push(json!({ "value": value, "title": self.ai.model_title(Some(m)) }));
        }
        let then = choose.clone();
        let model = lines.0.pick(value, options, move |c, v| {
            let chosen = serde_json::from_str::<Selection>(text(v)).ok();
            let chosen = chosen.map(|m| c.ai.with_default_effort(&m));
            then(c, chosen);
        });
        let efforts = self.ai.efforts(now);
        let Some(now) = now.filter(|_| !efforts.is_empty()).cloned() else { return vec![model] };
        let options = efforts.iter().map(|e| json!({ "value": e.id, "title": e.title() })).collect();
        let effort = lines.1.pick(now.effort.clone().unwrap_or_default().into(), options, move |c, v| {
            choose(c, Some(now.with_effort(v.as_str().map(Into::into))));
        });
        vec![model, effort]
    }

    // ---- The panels

    pub(super) fn open_ai_panel(&mut self) {
        self.ids += 1;
        self.settings.ai.id = self.ids;
    }
    pub(super) fn leave_ai_panels(&mut self) {
        self.close_over();
        self.settings.ai = Panels::default();
    }
    /// Closes the one on top, and puts the providers back if they are under it.
    pub(super) fn close_over(&mut self) {
        if let Some(Over::Server(d)) = self.settings.ai.over.take() {
            self.mcp_sessions().cancel_sign_in(d.server.id);
            if d.is_new {
                self.discard_unsaved_mcp(d.server.id);
            }
        }
        self.open_ai_panel();
    }
    pub(super) fn ai_panel(&self) -> (Value, HashMap<String, Act>) {
        let s = &self.settings.ai;
        let (mut view, acts, error, words) = match (&s.over, &s.providers) {
            (Some(Over::Connection(d)), _) => {
                let title = if d.is_new { tr!("Add API Connection") } else { tr!("Edit API Connection") };
                let (view, acts) = self.ai_lines(title, String::new(), |p| p.connection(d));
                (view, acts, &d.error, cancel())
            }
            (Some(Over::Preset(d)), _) => {
                let sub = tr!("Chats started from this preset use its instructions, model and tools.");
                let (mut view, acts) = self.ai_lines(d.title.clone(), sub, |p| p.preset(d));
                view["off"] = (d.now.name.trim().is_empty() || d.now.instructions.trim().is_empty()).into();
                (view, acts, &d.error, cancel())
            }
            (Some(Over::Server(d)), _) => {
                let title = if d.is_new { tr!("Add MCP Server") } else { tr!("Edit MCP Server") };
                let (mut view, acts) = self.ai_lines(title, String::new(), |p| p.server(d));
                view["off"] = d.is_busy.into();
                (view, acts, &d.error, cancel())
            }
            (Some(Over::Action(d)), _) => {
                let (mut view, acts) = self.ai_lines(d.title.clone(), d.subtitle(), |p| p.quick_action_panel(d));
                view["off"] = d.is_incomplete().into();
                let (name, button) = d.aside();
                view[name] = button;
                (view, acts, &d.error, cancel())
            }
            (None, Some(d)) => {
                let sub = tr!("Installed tools, API connections, and the models each one offers.");
                let (mut view, acts) = self.ai_lines(tr!("AI Providers"), sub, |p| p.providers(d));
                view["wide"] = true.into();
                (view, acts, &None, (tr!("Done"), String::new()))
            }
            (None, None) => return (Value::Null, HashMap::new()),
        };
        view["saves"] = s.over.is_some().into();
        view["enters"] = true.into();
        view["error"] = json!(error);
        view["words"] = json!({ "cancel": words.0, "save": words.1 });
        (view, acts)
    }
    fn ai_lines(&self, title: String, subtitle: String, fill: impl FnOnce(&mut Page)) -> (Value, HashMap<String, Act>) {
        let (page, acts) = self.lines_of(SettingsTab::Ai, fill);
        (json!({ "kind": "panel", "id": self.settings.ai.id, "title": title, "subtitle": subtitle, "groups": page["groups"] }), acts)
    }
    pub(super) fn edit_ai_panel(&mut self, what: &str) -> Option<Value> {
        match (what, &self.settings.ai.over) {
            ("save", Some(Over::Connection(_))) => self.save_connection(),
            ("save", Some(Over::Preset(_))) => self.finish_preset(),
            ("save", Some(Over::Server(_))) => self.save_server(),
            ("save", Some(Over::Action(_))) => self.finish_quick_action(),
            ("uninstall" | "reset", Some(Over::Action(_))) => self.reset_or_delete_quick_action(),
            ("cancel", Some(_)) => self.close_over(),
            ("cancel", None) => self.settings.ai.providers = None,
            _ => return None,
        }
        Some(Value::Null)
    }

    // ---- Providers

    fn show_providers(&mut self) {
        // Where the default model comes from, since that one is looked at most.
        let route = self.ai.routes.default_model.as_ref().map(|m| m.source.clone());
        self.settings.ai.providers = Some(Providers {
            route: Source::Local,
            tab: Tab::Overview,
            query: String::new(),
            keys: HashMap::new(),
            is_managed: has_managed_policy(),
            variables: vec![],
            failed: false,
        });
        self.open_ai_panel();
        self.look_for_keys();
        self.show_route(route.unwrap_or(Source::Installed(Installed::Codex)));
        self.prepare_models();
    }
    fn show_route(&mut self, route: Source) {
        let mut rows = vec![];
        if let Source::Installed(kind) = route {
            let names = self.ai.routes.override_of(kind).environment_names;
            if !names.is_empty() {
                let mut stored = values(&*self.cx.platform, &launch_name(kind));
                for name in names {
                    self.ids += 1;
                    rows.push(Row { id: self.ids, value: stored.remove(&name).unwrap_or_default(), name });
                }
            }
        }
        if let Some(d) = &mut self.settings.ai.providers {
            (d.route, d.variables, d.failed) = (route, rows, false);
            d.query.clear();
        }
    }
    fn look_for_keys(&mut self) {
        let p = &*self.cx.platform;
        let has = |id| (p.secret(&key_name(id)).is_some(), p.secret(&headers_name(id)).is_some());
        let keys = self.ai.routes.connections.iter().map(|c| (c.id, has(c.id))).collect();
        if let Some(d) = &mut self.settings.ai.providers {
            d.keys = keys;
        }
    }
    fn route_title(&self, route: &Source) -> String {
        match route {
            Source::Local => local_title(),
            Source::Installed(kind) => kind.title().into(),
            Source::Api(id) => self.ai.routes.connection(*id).map_or_else(|| tr!("API Connection"), |c| c.title()),
        }
    }
    fn route_icon(&self, route: &Source) -> Icon {
        let brand = match route {
            Source::Local => return Icon::symbol("desktopcomputer"),
            Source::Installed(Installed::Codex) => Some(Brand::OpenAi),
            Source::Installed(Installed::Claude) => Some(Brand::Claude),
            Source::Installed(Installed::Grok) => Some(Brand::Grok),
            Source::Installed(Installed::OpenCode) => Some(Brand::OpenCode),
            Source::Installed(Installed::Cursor) => Some(Brand::Cursor),
            Source::Api(id) => self.ai.routes.connection(*id).and_then(|c| match c.provider {
                // It is a brand of its own; by its models it would carry whichever vendor came first.
                ProviderKind::OpenRouter => Some(Brand::OpenRouter),
                p => Brand::of(p, c.models.first().map_or("", String::as_str)),
            }),
        };
        brand_icon(brand)
    }
    /// The one thing the list is read for: can it be used, and if not, why.
    fn route_caption(&self, route: &Source, d: &Providers) -> String {
        if !self.ai.routes.is_enabled(route) {
            return tr!("Off");
        }
        let count = |n: usize| counted!(n, "%@ model", "%@ models");
        let phase = |phase: &Phase| match phase {
            Phase::Idle | Phase::Checking | Phase::Ready => tr!("Checking…"),
            Phase::SignInRequired => tr!("Sign in required"),
            Phase::NotInstalled => tr!("Not installed"),
            Phase::Failed(_) => tr!("Check failed"),
        };
        match route {
            Source::Local => match &self.ai.local {
                Phase::Ready => tr!("Ready · Runs on this PC"),
                Phase::Idle | Phase::Checking => tr!("Checking…"),
                _ => tr!("Unavailable"),
            },
            Source::Installed(kind) => {
                let status = self.ai.status(*kind);
                match (&status.phase, &status.account) {
                    (Phase::Ready, Some(a)) if *kind == Installed::Codex => {
                        let plan = if a.uses_api_key() { a.codex_plan() } else { format!("ChatGPT {}", a.codex_plan()) };
                        format!("{plan} · {}", count(status.models.len()))
                    }
                    (Phase::Ready, _) => tr!("Ready · %@", count(status.models.len())),
                    (other, _) => phase(other),
                }
            }
            Source::Api(id) => {
                let Some(c) = self.ai.routes.connection(*id) else { return String::new() };
                if d.lacks_key(c) {
                    return tr!("Key missing");
                }
                let count = count(c.models.len());
                if c.name.is_empty() { count } else { format!("{} · {count}", c.provider.title()) }
            }
        }
    }
    /// Each model a route offers, by its id and its name.
    fn models_of(&self, route: &Source) -> Vec<(String, String)> {
        let same = |m: &String| (m.clone(), m.clone());
        match route {
            Source::Local => self.ai.routes.local_models.iter().map(same).collect(),
            Source::Installed(kind) => {
                let status = self.ai.status(*kind);
                let all = if status.is_ready() { status.models } else { vec![] };
                all.into_iter().map(|m| (m.id, m.name)).collect()
            }
            Source::Api(id) => self.ai.routes.connection(*id).map(|c| c.models.iter().map(same).collect()).unwrap_or_default(),
        }
    }
    fn ask_to_remove_connection(&mut self, id: Uuid) {
        let Some(title) = self.ai.routes.connection(id).map(Connection::title) else { return };
        let dialog = Dialog::confirm(tr!("Remove “%@”?", title), tr!("Remove Connection"), Role::Destructive)
            .message(tr!("Its saved API key will also be deleted from Credential Manager."))
            .symbol("trash", Tone::Danger);
        self.confirm(dialog, move |c| {
            let p = c.cx.platform.clone();
            let gone = p.set_secret(&key_name(id), None).and_then(|()| p.set_secret(&headers_name(id), None));
            match gone {
                Ok(()) => {
                    c.change_routes(|r| r.remove_connection(id));
                    c.look_for_keys();
                    c.show_route(Source::Installed(Installed::Codex));
                }
                Err(e) => c.report(&e.0),
            }
        });
    }

    // ---- How an installed tool starts

    fn set_command_path(&mut self, kind: Installed, path: &str) {
        let mut own = self.ai.routes.override_of(kind);
        own.command_path = path.trim().into();
        let mut is_new = false;
        self.change_routes(|r| is_new = r.set_override(kind, own));
        if is_new {
            self.check_installed(kind);
        }
    }
    fn choose_command(&mut self, kind: Installed) {
        self.background(
            |p| p.choose_file(&Choose::any()).map(|path| raycast::short(&path, &p.home_folder())),
            move |c, path| {
                if let Some(path) = path {
                    c.set_command_path(kind, &path);
                }
            },
        );
    }
    fn change_variable(&mut self, kind: Installed, id: u64, change: impl FnOnce(&mut Row)) {
        let rows = self.settings.ai.providers.as_mut().map(|d| &mut d.variables);
        if let Some(row) = rows.and_then(|all| all.iter_mut().find(|r| r.id == id)) {
            change(row);
            self.save_variables(kind);
        }
    }
    /// The values first: names without them would start the tool half set up.
    fn save_variables(&mut self, kind: Installed) {
        let Some(d) = &self.settings.ai.providers else { return };
        let kept = kept_variables(&d.variables.iter().map(Row::pair).collect::<Vec<_>>());
        let names: Vec<String> = kept.iter().map(|(name, _)| name.clone()).collect();
        let now: BTreeMap<String, String> = kept.into_iter().collect();
        let mut own = self.ai.routes.override_of(kind);
        let p = self.cx.platform.clone();
        if own.environment_names == names && values(&*p, &launch_name(kind)) == now {
            return;
        }
        let secret = (!now.is_empty()).then(|| serde_json::to_string(&now).unwrap_or_default());
        let failed = p.set_secret(&launch_name(kind), secret.as_deref()).is_err();
        if let Some(d) = &mut self.settings.ai.providers {
            d.failed = failed;
        }
        if !failed {
            own.environment_names = names;
            self.change_routes(|r| {
                r.set_override(kind, own);
            });
            self.check_installed(kind);
        }
    }

    // ---- One connection

    fn draft_connection(&mut self) -> Option<&mut ConnectionDraft> {
        match &mut self.settings.ai.over {
            Some(Over::Connection(d)) => Some(d),
            _ => None,
        }
    }
    fn edit_connection(&mut self, connection: Connection, is_new: bool) {
        let p = self.cx.platform.clone();
        let stored = if is_new { BTreeMap::new() } else { values(&*p, &headers_name(connection.id)) };
        let headers = stored.into_iter().map(|(name, value)| {
            self.ids += 1;
            Row { id: self.ids, name, value }
        });
        let headers = headers.collect();
        self.settings.ai.over = Some(Over::Connection(Box::new(ConnectionDraft {
            has_key: !is_new && p.secret(&key_name(connection.id)).is_some(),
            was: connection.clone(),
            now: connection,
            is_new,
            key: String::new(),
            headers,
            query: String::new(),
            cleared: 0,
            found: State::WaitingForKey,
            turn: 0,
            error: None,
        })));
        self.open_ai_panel();
        self.look_for_models(Duration::ZERO);
    }
    /// Something the list of models hangs on was changed.
    fn change_connection(&mut self, change: impl FnOnce(&mut ConnectionDraft)) {
        if let Some(d) = self.draft_connection() {
            change(d);
            self.look_for_models(PAUSE);
        }
    }
    fn look_for_models(&mut self, wait: Duration) {
        let Some(d) = self.draft_connection() else { return };
        d.turn += 1;
        let (id, turn) = (d.now.id, d.turn);
        let is_same = move |c: &mut Core| c.draft_connection().is_some_and(|d| d.now.id == id && d.turn == turn);
        self.later(wait, move |c| {
            if !is_same(c) {
                return;
            }
            let p = c.cx.platform.clone();
            let Some(d) = c.draft_connection() else { return };
            let failed = |message: String| State::Failed { message, allows_manual_entry: false };
            let rows: Vec<_> = d.headers.iter().map(Row::pair).collect();
            let headers = match check_headers(&rows) {
                Ok(headers) => headers,
                Err(why) => return d.found = failed(why),
            };
            let entered = d.key.trim().to_owned();
            let key = if !entered.is_empty() {
                entered
            } else if d.keeps_key() {
                match p.secret(&key_name(d.now.id)) {
                    Some(key) => key,
                    None => return d.found = failed(tr!("The saved key could not be read from Credential Manager.")),
                }
            } else if is_loopback(&d.now.base_url) || !headers.is_empty() {
                String::new()
            } else {
                return d.found = State::WaitingForKey;
            };
            let address = match check_address(&d.now.base_url) {
                Ok(address) => address,
                Err(why) => return d.found = failed(why.to_string()),
            };
            d.found = State::Loading;
            let provider = d.now.provider;
            c.background(
                move |p| {
                    let query = discovery::query(provider, &address, &key, brand::NAME, &headers);
                    let ask = query.headers.iter().fold(Ask::new("GET", &query.url), |ask, (name, value)| ask.header(name, value));
                    let mut body = vec![];
                    let head = p.ask(&ask, &Stop::default(), &mut |_, bytes| {
                        body.extend(bytes);
                        body.len() < 16 << 20
                    });
                    match head.map_err(|_| Problem::Unavailable)?.status {
                        200 => discovery::decode(&body, query.is_gemini).map_err(|_| Problem::Malformed),
                        401 | 403 => Err(Problem::RejectedKey),
                        404 | 405 | 501 => Err(Problem::Unsupported),
                        _ => Err(Problem::Unavailable),
                    }
                },
                move |c, found| {
                    if !is_same(c) {
                        return;
                    }
                    let Some(d) = c.draft_connection() else { return };
                    d.found = match found {
                        Ok(models) => {
                            d.now.adopt(&models);
                            State::Loaded(models)
                        }
                        Err(why) => State::Failed { message: why.to_string(), allows_manual_entry: why != Problem::RejectedKey },
                    };
                },
            );
        });
    }
    fn save_connection(&mut self) {
        let Some(Over::Connection(d)) = &self.settings.ai.over else { return };
        let done = self.try_connection(d);
        match done {
            Ok(connection) => {
                let id = connection.id;
                self.change_routes(|r| r.save_connection(connection));
                self.close_over();
                self.look_for_keys();
                self.show_route(Source::Api(id));
            }
            Err(why) => {
                if let Some(d) = self.draft_connection() {
                    d.error = Some(why);
                }
            }
        }
    }
    fn try_connection(&self, d: &ConnectionDraft) -> Result<Connection, String> {
        let headers = check_headers(&d.headers.iter().map(Row::pair).collect::<Vec<_>>())?;
        if matches!(d.found, State::Failed { allows_manual_entry: false, .. }) {
            return Err(tr!("Resolve the API key or endpoint error before saving."));
        }
        if d.now.models.is_empty() {
            return Err(tr!("Select or add at least one model."));
        }
        check_address(&d.now.base_url).map_err(|e| e.to_string())?;
        let p = &*self.cx.platform;
        let refused = |_| match d.is_new {
            true => tr!("The key could not be saved to Credential Manager."),
            false => tr!("The saved key could not be updated in Credential Manager."),
        };
        let name = key_name(d.now.id);
        match resolve_key(&d.key, &d.now, self.ai.routes.connection(d.now.id), d.has_key, !headers.is_empty()) {
            KeyOutcome::Store(key) => p.set_secret(&name, Some(&key)).map_err(refused)?,
            KeyOutcome::Remove => p.set_secret(&name, None).map_err(refused)?,
            KeyOutcome::Keep => {}
            KeyOutcome::Reject(why) => return Err(why),
        }
        let headers = (!headers.is_empty()).then(|| serde_json::to_string(&headers).unwrap_or_default());
        p.set_secret(&headers_name(d.now.id), headers.as_deref()).map_err(refused)?;
        Ok(d.now.clone())
    }

    // ---- A preset

    fn draft_preset(&mut self) -> Option<&mut PresetDraft> {
        match &mut self.settings.ai.over {
            Some(Over::Preset(d)) => Some(d),
            _ => None,
        }
    }
    fn edit_preset(&mut self, id: Option<Uuid>) {
        let own = id.and_then(|id| self.ai.presets.get(id)).cloned();
        let title = own.as_ref().map_or_else(|| tr!("New Chat Preset"), |p| tr!("Edit %@", p.name));
        let is_new = own.is_none();
        let now = own.unwrap_or_else(|| Preset::new("", "", self.now()));
        self.settings.ai.over = Some(Over::Preset(Box::new(PresetDraft { now, is_new, title, error: None })));
        self.open_ai_panel();
    }
    fn finish_preset(&mut self) {
        let Some(d) = self.draft_preset() else { return };
        let (now, is_new) = (d.now.clone(), d.is_new);
        match self.save_preset(now, is_new) {
            Ok(()) => self.close_over(),
            Err(why) => {
                if let Some(d) = self.draft_preset() {
                    d.error = Some(why);
                }
            }
        }
    }
    fn ask_to_delete_preset(&mut self, id: Uuid) {
        let Some(name) = self.ai.presets.get(id).map(|p| p.name.clone()) else { return };
        let dialog = Dialog::confirm(tr!("Delete “%@”?", name), tr!("Delete"), Role::Destructive)
            .message(tr!("Chats it started keep their instructions."))
            .symbol("trash", Tone::Danger);
        self.confirm(dialog, move |c| c.delete_preset(id));
    }

    // ---- A server

    fn draft_server(&mut self) -> Option<&mut ServerDraft> {
        match &mut self.settings.ai.over {
            Some(Over::Server(d)) => Some(d),
            _ => None,
        }
    }
    fn edit_server(&mut self, id: Option<Uuid>) {
        let own = id.and_then(|id| self.mcp_server(id)).cloned();
        let secrets = own.as_ref().map(|s| oauth::secrets(&*self.cx.platform, s.id)).unwrap_or_default();
        self.settings.ai.refused = None;
        self.settings.ai.over = Some(Over::Server(Box::new(ServerDraft::new(own, secrets))));
        self.open_ai_panel();
    }
    /// Another address or another client: whatever was tried says nothing about it.
    fn change_server(&mut self, change: impl FnOnce(&mut ServerDraft)) {
        if let Some(d) = self.draft_server() {
            change(d);
            self.cancel_server();
        }
    }
    fn cancel_server(&mut self) {
        let Some(d) = self.draft_server() else { return };
        d.turn += 1;
        (d.probe, d.is_busy) = (Probe::Idle, false);
        let id = d.server.id;
        self.mcp_sessions().cancel_sign_in(id);
    }
    /// Takes the draft to work on, or says in the panel what is wrong with it.
    fn try_server(&mut self) -> Option<(Server, Secrets, u64)> {
        let d = self.draft_server()?;
        d.error = d.problem();
        if d.error.is_some() || d.is_busy {
            return None;
        }
        d.turn += 1;
        let (server, secrets) = d.finished();
        Some((server, secrets, d.turn))
    }
    fn server_after(&mut self, id: Uuid, turn: u64) -> Option<&mut ServerDraft> {
        self.draft_server().filter(|d| d.server.id == id && d.turn == turn)
    }
    fn save_server(&mut self) {
        let Some((server, secrets, _)) = self.try_server() else { return };
        match self.save_mcp(server, secrets) {
            Ok(()) => self.close_over(),
            Err(_) => {
                if let Some(d) = self.draft_server() {
                    d.error = Some(tr!("The credentials could not be saved to Credential Manager."));
                }
            }
        }
    }
    /// A real greeting, so a typing error shows here and not in the middle of a chat.
    fn test_server(&mut self) {
        let Some((server, secrets, turn)) = self.try_server() else { return };
        if let Some(d) = self.draft_server() {
            (d.probe, d.is_busy) = (Probe::Running, true);
        }
        let id = server.id;
        self.test_mcp(server, secrets, move |c, status| {
            let Some(d) = c.server_after(id, turn) else { return };
            d.is_busy = false;
            d.probe = match status {
                connection::Status::Ready(tools) => Probe::Found(tools),
                connection::Status::Failed(why) => Probe::Failed(why),
                connection::Status::SignInRequired => Probe::Failed(tr!("Sign-in required")),
                _ => Probe::Failed(tr!("The server did not answer.")),
            };
        });
    }
    fn sign_in_server(&mut self) {
        let Some((server, secrets, turn)) = self.try_server() else { return };
        if let Some(d) = self.draft_server() {
            d.is_busy = true;
        }
        let id = server.id;
        self.sign_in_mcp(server, secrets, move |c, done| {
            let stored = oauth::secrets(&*c.cx.platform, id).oauth;
            let Some(d) = c.server_after(id, turn) else { return };
            d.is_busy = false;
            d.stored = stored;
            d.error = done.err();
        });
    }
    fn sign_out_server(&mut self) {
        let Some(id) = self.draft_server().map(|d| d.server.id) else { return };
        let done = self.sign_out_mcp(id);
        let Some(d) = self.draft_server() else { return };
        match done {
            Ok(()) => {
                if let Some(own) = &mut d.stored {
                    own.token = None;
                }
                (d.probe, d.error) = (Probe::Idle, None);
            }
            Err(_) => d.error = Some(tr!("The credentials could not be removed from Credential Manager.")),
        }
    }
    fn sign_in_status(&self, d: &ServerDraft) -> SignIn {
        let status = self.mcp.sessions().and_then(|s| s.status(d.server.id));
        let status = status.unwrap_or_else(|| SignIn::stored(&d.url, d.stored.as_ref(), self.now()));
        let (now, was) = (d.supplied(), d.stored.clone().unwrap_or_default());
        let at = was.registration.as_ref().map(|r| r.resource.clone());
        let is_same = was.client_id == now.client_id && was.client_secret == now.client_secret && at.is_some() && at == resource(&d.url).ok();
        match status {
            s @ (SignIn::SigningIn | SignIn::Failed(_)) => s,
            s if is_same => s,
            _ => SignIn::SignedOut,
        }
    }
    fn ask_to_remove_server(&mut self, id: Uuid) {
        let Some(title) = self.mcp_server(id).map(|s| s.title().to_owned()) else { return };
        let dialog = Dialog::confirm(tr!("Remove %@?", title), tr!("Remove"), Role::Destructive)
            .message(tr!("Its tools stop being offered, and its stored credentials are deleted."))
            .symbol("trash", Tone::Danger);
        self.confirm(dialog, move |c| {
            let kept = tr!("%@ was kept: its credentials could not be removed from Credential Manager.", title);
            c.settings.ai.refused = c.remove_mcp(id).err().map(|_| kept);
        });
    }
}

impl Providers {
    fn lacks_key(&self, c: &Connection) -> bool {
        self.keys.get(&c.id).is_none_or(|k| !k.0 && !k.1) && !is_loopback(&c.base_url)
    }
}
impl ConnectionDraft {
    /// The saved key is only for the address it was saved with.
    fn keeps_key(&self) -> bool {
        self.has_key && same_destination(&self.now, &self.was)
    }
    fn add_model(&mut self, id: &str) {
        let id = id.trim().to_owned();
        if id.is_empty() {
            return;
        }
        if !self.now.models.contains(&id) {
            self.now.models.push(id.clone());
        }
        if let State::Loaded(all) = &self.found {
            if let Some(model) = all.iter().find(|m| m.id == id) {
                if model.accepts_images() == Some(true) && !self.now.vision_models.contains(&id) {
                    self.now.vision_models.push(id);
                }
                self.now.adopt(std::slice::from_ref(model));
            }
        }
        self.query.clear();
        self.cleared += 1;
    }
    fn remove_model(&mut self, id: &str) {
        let now = &mut self.now;
        now.models.retain(|m| m != id);
        now.vision_models.retain(|m| m != id);
        if let Some(all) = &mut now.reasoning_options {
            all.remove(id);
        }
        if let Some(all) = &mut now.output_limits {
            all.remove(id);
        }
    }
}

impl Page<'_> {
    // ---- Providers

    fn providers(&mut self, d: &Providers) {
        let c = self.c;
        let place = |p: &mut Self, name: &str, place: &str| {
            p.untitled(name).set("place", place);
        };
        let row = |p: &mut Self, route: Source| {
            let (to, on) = (route.clone(), route == d.route);
            p.line(
                Line::item(&route.key(), c.route_title(&route))
                    .icon(c.route_icon(&route))
                    .sub(c.route_caption(&route, d))
                    .control(json!({ "k": "choose", "on": on }), move |c, _| c.show_route(to.clone())),
            );
        };
        place(self, "On This PC", "list");
        self.set("title", tr!("On This PC"));
        row(self, Source::Local);
        place(self, "Installed", "list");
        self.set("title", tr!("Installed"));
        Installed::ALL.into_iter().for_each(|kind| row(self, Source::Installed(kind)));
        place(self, "API Connections", "list");
        self.set("title", tr!("API Connections"));
        if c.ai.routes.connections.is_empty() {
            self.line(Line::item("none", tr!("None yet")));
        }
        c.ai.routes.connections.iter().for_each(|x| row(self, Source::Api(x.id)));

        place(self, "bar", "bar");
        let kinds = ProviderKind::ALL.map(|k| json!({ "value": k, "title": k.title() }));
        let add = json!({ "k": "pick", "symbol": "plus", "title": "", "label": tr!("Add API Connection"), "options": kinds });
        let chosen = match d.route {
            Source::Api(id) => Some(id),
            _ => None,
        };
        self.line(
            Line::bar("actions")
                .control(add, |c, v| {
                    if let Ok(kind) = serde_json::from_value(v.clone()) {
                        c.edit_connection(Connection::new(kind), true);
                    }
                })
                .glyph("minus", tr!("Remove API Connection"), move |c| chosen.into_iter().for_each(|id| c.ask_to_remove_connection(id)))
                .off(chosen.is_none()),
        );

        let route = &d.route;
        let kind = match route {
            Source::Local => tr!("On this PC · No account needed"),
            Source::Installed(kind) => tr!("Installed command · %@", kind.command()),
            Source::Api(id) => tr!("API connection · %@", c.ai.routes.connection(*id).map(|c| c.provider.title()).unwrap_or_default()),
        };
        let is_on = c.ai.routes.is_enabled(route);
        let title = c.route_title(route);
        place(self, "head", "head");
        let mut head = Line::item("head", title.clone()).icon(c.route_icon(route)).sub(kind);
        match route {
            Source::Installed(kind) if is_on => {
                if let Some(version) = c.ai.status(*kind).version {
                    head = head.text(format!("v{version}"));
                }
            }
            Source::Api(id) => {
                if let Some(x) = c.ai.routes.connection(*id).cloned() {
                    head = head.button(tr!("Edit…"), move |c| c.edit_connection(x.clone(), false));
                }
            }
            _ => {}
        }
        let of = route.clone();
        let switch = json!({ "k": "toggle", "on": is_on, "label": tr!("Enable %@", title) });
        self.line(head.control(switch, move |c, v| c.change_routes(|r| r.set_enabled(&of, v.as_bool().unwrap_or(false)))));

        let mut tabs = vec![("overview".into(), tr!("Overview")), ("models".into(), tr!("Models"))];
        if !matches!(route, Source::Api(_)) {
            tabs.push(("advanced".into(), tr!("Advanced")));
        }
        let tab = if d.tab == Tab::Advanced && tabs.len() < 3 { Tab::Overview } else { d.tab };
        let now = ["overview", "models", "advanced"][tab as usize];
        place(self, "tabs", "tabs");
        self.line(Line::bar("tabs").segments(now.into(), tabs, |c, v| {
            if let Some(d) = &mut c.settings.ai.providers {
                d.tab = match text(v) {
                    "models" => Tab::Models,
                    "advanced" => Tab::Advanced,
                    _ => Tab::Overview,
                };
            }
        }));

        let footer = match route {
            Source::Installed(kind) => Some(kind.caveat(d.is_managed).unwrap_or_else(|| {
                tr!("Uses the %@ command signed in on this PC. Its keys are never stored.", kind.command())
            })),
            _ => None,
        };
        if !is_on && tab != Tab::Advanced {
            self.untitled("off").line(
                Line::item("off", tr!("Turned off"))
                    .icon(Icon::plain("pause.circle"))
                    .sub(tr!("%@ leaves it alone, and its models stay out of every model picker.", brand::NAME))
                    .with("wrap", true),
            );
            if let Some(footer) = &footer {
                self.footer(footer.clone());
            }
            if matches!(route, Source::Installed(_)) {
                return;
            }
        }
        match (tab, route) {
            (Tab::Models, _) => self.route_models(d),
            (Tab::Advanced, Source::Installed(kind)) => self.tool_launch(*kind, d),
            (Tab::Advanced, _) => {
                self.group("Server").footer(tr!("Any server that speaks OpenAI's protocol will do: Ollama, LM Studio, llama.cpp. Only this PC is asked."));
                let address = c.defaults.str(Key::AiLocalAddress);
                self.line(Line::item("address", tr!("Address")).typed(address, "http://localhost:11434/v1", &tr!("Address"), json!({ "late": true, "mono": true }), |c, v| {
                    let address = Some(text(v).trim()).filter(|a| !a.is_empty());
                    c.set_setting(Key::AiLocalAddress, json!(address));
                    c.check_local();
                }));
            }
            (_, Source::Local) => {
                let line = match &c.ai.local {
                    Phase::Ready => Line::item("status", local_title()).sub(tr!("Runs on this PC. Nothing leaves it.")).text(tr!("Ready")),
                    Phase::Idle | Phase::Checking if is_on => checking(&local_title()),
                    Phase::Failed(why) => Line::item("status", local_title()).sub(why.clone()).with("wrap", true).button(tr!("Check Again"), Core::check_local),
                    _ => Line::item("status", local_title()).sub(tr!("Runs on this PC. Nothing leaves it.")),
                };
                self.group("Status").footer(tr!("Choose the default model on the AI page.")).line(line);
            }
            (_, Source::Installed(kind)) => {
                self.group("Status").footer(footer.unwrap_or_default());
                self.tool_status(*kind);
            }
            (_, Source::Api(id)) => {
                if let Some(x) = c.ai.routes.connection(*id) {
                    self.connection_facts(x, d);
                }
            }
        }
    }
    fn tool_status(&mut self, kind: Installed) {
        let c = self.c;
        let status = c.ai.status(kind);
        let again = move |c: &mut Core| c.check_installed(kind);
        let is_codex = kind == Installed::Codex;
        self.line(match &status.phase {
            Phase::Idle | Phase::Checking => checking(kind.title()),
            Phase::Ready => Line::item("status", tr!("Ready"))
                .sub(counted!(status.models.len(), "%@ model available", "%@ models available"))
                .button(tr!("Refresh"), again),
            Phase::SignInRequired => Line::item("status", tr!("Sign in required"))
                .sub(tr!("Run %@ in a terminal, then check again.", kind.sign_in_command()))
                .with("wrap", true)
                .button(tr!("Copy Sign-In Command"), move |c| {
                    c.copy(kind.sign_in_command());
                    c.hud("neutral", &tr!("Copied %@", kind.sign_in_command()));
                })
                .button(tr!("Check Again"), again),
            Phase::NotInstalled => Line::item("status", tr!("Not installed"))
                .sub(tr!("%@ could not find the %@ command.", brand::NAME, kind.command()))
                .with("wrap", true)
                .button(if is_codex { tr!("Install Codex CLI…") } else { tr!("Install…") }, move |c| c.act(move |p| p.open(kind.install_url())))
                .button(tr!("Check Again"), again),
            Phase::Failed(why) => Line::warning("status", tr!("Check failed")).sub(why.clone()).with("wrap", true).button(tr!("Try Again"), again),
        });
        if let Some(account) = status.account.as_ref().filter(|_| status.phase == Phase::Ready) {
            let plan = match is_codex {
                true if account.uses_api_key() => Some(tr!("Codex API key")),
                true => Some(format!("ChatGPT {}", account.codex_plan())),
                false => account.plan_title().map(|plan| format!("{} {plan}", kind.title())),
            };
            let mut line = Line::item("account", tr!("Account"));
            if let Some(email) = &account.email {
                let (show, hide) = (tr!("Click to reveal the signed-in account"), tr!("Click to hide the signed-in account"));
                line = line.with("redacted", json!({ "text": email, "show": show, "hide": hide }));
            }
            self.line(match plan {
                Some(plan) => line.text(plan),
                None => line,
            });
        }
        for w in c.known_limits(kind) {
            let left = (100.0 - w.used).round();
            let now = c.now();
            let mut line = Line::item(&format!("limit:{}", w.id), w.title.clone())
                .with("meter", json!({ "fraction": left / 100.0, "text": tr!("%@% left", (left as i64).to_string()) }));
            if let Some(at) = w.resets_at {
                line = line.sub(tr!("Resets %@", duration_text(at - now)));
            }
            self.line(line);
        }
        if let Some(path) = &status.executable {
            let path = raycast::short(path, &c.cx.platform.home_folder());
            self.line(Line::item("command", tr!("Command")).code(&path));
        }
    }
    fn connection_facts(&mut self, x: &Connection, d: &Providers) {
        let (has_key, has_headers) = d.keys.get(&x.id).copied().unwrap_or_default();
        let key = match (has_key, is_loopback(&x.base_url), has_headers) {
            (true, ..) => tr!("Stored in Credential Manager"),
            (_, true, _) => tr!("None needed locally"),
            (.., true) => tr!("Not set"),
            _ => tr!("Missing"),
        };
        let mut line = Line::item("key", tr!("API key")).text(key);
        if d.lacks_key(x) {
            line = line.with("tone", "warning");
        }
        self.group("Connection")
            .footer(tr!("Keys stay in Windows Credential Manager, tied to the endpoint they were saved for."))
            .line(Line::item("provider", tr!("Provider")).text(x.provider.title()))
            .line(Line::item("url", tr!("Base URL")).code(&x.base_url))
            .line(line);
        if has_headers {
            self.line(Line::item("headers", tr!("Request headers")).text(tr!("Stored in Credential Manager")));
        }
    }
    fn route_models(&mut self, d: &Providers) {
        let c = self.c;
        let (route, r) = (&d.route, &c.ai.routes);
        let models = c.models_of(route);
        self.untitled("models");
        if models.is_empty() {
            self.line(Line::item("none", tr!("Models are listed here once %@ is ready.", c.route_title(route))).with("says", "quiet"));
            return;
        }
        let shown = models.iter().filter(|(id, _)| r.is_shown(id, route)).count();
        let (all, none) = (route.clone(), route.clone());
        self.line(
            Line::item("count", tr!("%@ of %@ models in the model picker", shown.to_string(), models.len().to_string()))
                .button(tr!("Show All"), move |c| c.change_routes(|r| r.show_all(&all)))
                .off(shown == models.len())
                .button(tr!("Hide All"), move |c| c.change_routes(|r| r.hide_all(&none))),
        );
        self.footer(tr!("Ticked models appear in the model picker. The default model always does; choose it on the AI page."));
        if models.len() > FILTERED {
            self.line(Line::bar(&format!("filter {}", route.key())).typed(&d.query, tr!("Filter models"), &tr!("Filter models"), json!({}), |c, v| {
                if let Some(d) = &mut c.settings.ai.providers {
                    d.query = text(v).into();
                }
            }));
        }
        let query = d.query.trim().to_lowercase();
        let matches = |m: &&(String, String)| m.0.to_lowercase().contains(&query) || m.1.to_lowercase().contains(&query);
        let ids: Arc<Vec<String>> = Arc::new(models.iter().map(|m| m.0.clone()).collect());
        let mut has_any = false;
        for (id, name) in models.iter().filter(matches) {
            has_any = true;
            let is_default = r.default_model.as_ref().is_some_and(|m| m.source == *route && m.model == *id);
            let (of, model, ids) = (route.clone(), id.clone(), ids.clone());
            let line = Line::item(id, name.clone()).with("leads", true).check(is_default || r.is_shown(id, route), name.clone(), String::new(), move |c, on| {
                c.change_routes(|r| r.show_model(&model, on, &of, &ids))
            });
            self.line(if is_default { line.off(true).text(tr!("Default")) } else { line });
        }
        if !has_any {
            self.line(Line::item("none", tr!("No model matches “%@”.", d.query)).with("says", "quiet"));
        }
    }
    fn tool_launch(&mut self, kind: Installed, d: &Providers) {
        let c = self.c;
        let own = c.ai.routes.override_of(kind);
        let label = tr!("Command path");
        self.group("Command").line(
            Line::item("path", label.clone())
                .sub(tr!("Empty finds %@ the way a terminal does.", kind.command()))
                .with("wrap", true)
                .typed(&own.command_path, tr!("Automatic"), &label, json!({ "late": true, "mono": true }), move |c, v| c.set_command_path(kind, text(v)))
                .button(tr!("Choose…"), move |c| c.choose_command(kind)),
        );
        self.group("Environment").line(
            Line::item("variables", tr!("Variables")).sub(tr!("Set for %@ only, each time it starts.", kind.title())).button(tr!("Add Variable"), |c| {
                c.ids += 1;
                let id = c.ids;
                if let Some(d) = &mut c.settings.ai.providers {
                    d.variables.push(Row { id, name: String::new(), value: String::new() });
                }
            }),
        );
        for row in &d.variables {
            let id = row.id;
            self.line(name_and_value(
                row,
                "NAME",
                true,
                move |c, t| c.change_variable(kind, id, |r| r.name = t.into()),
                move |c, t| c.change_variable(kind, id, |r| r.value = t.into()),
                move |c| {
                    if let Some(d) = &mut c.settings.ai.providers {
                        d.variables.retain(|r| r.id != id);
                    }
                    c.save_variables(kind);
                },
            ));
            let name = row.name.trim();
            if !name.is_empty() && !is_variable_name(name) {
                self.line(Line::item("note", tr!("A name is letters, digits and underscores, and does not start with a digit.")).with("says", "quiet"));
            } else if kind.is_own_variable(name) {
                self.line(Line::item("note", tr!("%@ sets %@ itself, so this value is not used.", brand::NAME, name)).with("says", "quiet"));
            }
        }
        self.footer(match d.failed {
            true => tr!("The variables could not be saved to Credential Manager."),
            false => tr!("Values stay in Windows Credential Manager. A change applies the next time %@ starts.", kind.title()),
        });
    }

    // ---- One connection

    fn connection(&mut self, d: &ConnectionDraft) {
        let (now, is_local) = (&d.now, is_loopback(&d.now.base_url));
        let kinds = ProviderKind::ALL.map(|k| json!({ "value": k, "title": k.title() })).to_vec();
        let prompt = if d.keeps_key() {
            tr!("Leave blank to keep saved key")
        } else if !d.headers.is_empty() {
            tr!("Optional with request headers")
        } else if is_local {
            tr!("Optional for local endpoint")
        } else {
            tr!("Paste API key")
        };
        self.untitled("connection")
            .line(Line::item("name", tr!("Name")).typed(&now.name, tr!("Optional label"), &tr!("Name"), json!({}), |c, v| {
                if let Some(d) = c.draft_connection() {
                    d.now.name = text(v).into();
                }
            }))
            .line(Line::item("provider", tr!("Provider")).pick(json!(now.provider), kinds, |c, v| {
                let Ok(kind) = serde_json::from_value::<ProviderKind>(v.clone()) else { return };
                c.change_connection(|d| {
                    if d.now.base_url.is_empty() || d.now.base_url == d.now.provider.default_base_url() {
                        d.now.base_url = kind.default_base_url().into();
                    }
                    d.now.provider = kind;
                    (d.now.reasoning_options, d.now.output_limits) = (None, None);
                });
            }))
            .line(Line::item("url", tr!("Base URL")).typed(&now.base_url, now.provider.default_base_url(), &tr!("Base URL"), json!({}), |c, v| {
                c.change_connection(|d| {
                    d.now.base_url = text(v).into();
                    d.now.drop_declared_levels();
                    d.now.output_limits = None;
                })
            }))
            .line(Line::item("key", tr!("API Key")).typed(&d.key, prompt, &tr!("API Key"), json!({ "secret": true }), |c, v| {
                c.change_connection(|d| d.key = text(v).into())
            }));
        if d.keeps_key() {
            self.line(Line::quiet("stored", "lock.fill", tr!("A key is already stored in Credential Manager")));
        } else if d.has_key {
            self.line(Line::warning("other", tr!("The saved key stays with the endpoint it was saved for. Enter a key for this one.")));
        }

        self.untitled("headers").line(
            Line::item("headers", tr!("Request Headers"))
                .sub(tr!("Sent with every request, replacing a default header of the same name."))
                .with("wrap", true)
                .button(tr!("Add Header"), |c| {
                    c.ids += 1;
                    let id = c.ids;
                    c.change_connection(|d| d.headers.push(Row { id, name: String::new(), value: String::new() }));
                }),
        );
        for row in &d.headers {
            let id = row.id;
            let set = move |c: &mut Core, change: &dyn Fn(&mut Row)| {
                c.change_connection(|d| d.headers.iter_mut().filter(|r| r.id == id).for_each(change));
            };
            self.line(name_and_value(
                row,
                &tr!("Name"),
                false,
                move |c, t| set(c, &|r| r.name = t.into()),
                move |c, t| set(c, &|r| r.value = t.into()),
                move |c| c.change_connection(|d| d.headers.retain(|r| r.id != id)),
            ));
        }
        self.connection_models(d);
    }
    fn connection_models(&mut self, d: &ConnectionDraft) {
        let now = &d.now;
        let (found, footer) = d.found.present(&d.query, &now.models.iter().cloned().collect());
        self.group("Models");
        if !now.models.is_empty() {
            self.set("beside", counted!(now.models.len(), "%@ selected", "%@ selected"));
        }
        if let Some(footer) = footer {
            self.footer(match footer {
                Footer::Available(n) => counted!(n, "%@ model available", "%@ models available"),
                Footer::Filtered(n, all) => tr!("%@ of %@ models", n.to_string(), all.to_string()),
                Footer::AllAdded => tr!("All models added"),
                Footer::ManualEntry => tr!("Enter a model ID manually."),
            });
        }
        if let State::Failed { message, .. } = &d.found {
            self.line(Line::warning("failed", message.clone()).button(tr!("Try Again"), |c| c.look_for_models(Duration::ZERO)));
        }
        for model in &now.models {
            let mut line = Line::item(model, model.clone());
            if now.takes_declared_levels() {
                let declared = now.declared_levels(model);
                let options: Vec<Value> = now
                    .declarable_levels()
                    .iter()
                    .map(|l| json!({ "value": l, "title": Effort::new(l).title(), "on": declared.contains(*l) }))
                    .collect();
                let title = match declared.len() {
                    0 => tr!("Reasoning levels"),
                    n => counted!(n, "%@ level", "%@ levels"),
                };
                let of = model.clone();
                let view = json!({ "k": "pick", "title": title, "many": true, "label": tr!("Reasoning levels for %@", model), "options": options });
                line = line.control(view, move |c, v| {
                    if let Some(d) = c.draft_connection() {
                        let mut levels = d.now.declared_levels(&of);
                        if !levels.remove(text(v)) {
                            levels.insert(text(v).into());
                        }
                        let levels: Vec<String> = levels.into_iter().collect();
                        d.now.declare_levels(&levels, &of);
                    }
                });
            }
            let gone = model.clone();
            self.line(line.glyph("minus.circle", tr!("Remove %@", model), move |c| c.draft_connection().into_iter().for_each(|d| d.remove_model(&gone))).dangerous());
        }
        match &d.found {
            State::WaitingForKey if is_loopback(&now.base_url) => {
                self.line(Line::quiet("wait", "network", tr!("Checking this local endpoint for models…")));
            }
            State::WaitingForKey => {
                self.line(Line::quiet("wait", "key", tr!("Enter an API key to search its available models.")));
            }
            State::Loading => {
                self.line(Line::item("wait", tr!("Loading available models…")).with("says", "quiet").busy());
            }
            State::Loaded(all) if all.is_empty() => {
                self.line(Line::quiet("empty", "info.circle", tr!("No compatible text models were returned.")));
            }
            State::Loaded(all) => {
                if let Some(found) = found {
                    self.found_models(d, all, &found);
                }
            }
            State::Failed { .. } => {}
        }
        if d.found.allows_manual_entry() {
            let example = match now.provider {
                ProviderKind::OpenAi | ProviderKind::Compatible => "gpt-5.4-mini",
                ProviderKind::Anthropic => "claude-sonnet-4-6",
                ProviderKind::Gemini => "gemini-3.7-flash",
                ProviderKind::OpenRouter => "openai/gpt-5.4-mini",
            };
            self.line(search_line("manual", tr!("Model ID"), tr!("Model ID (e.g. %@)", example), d, |d| {
                let id = d.query.clone();
                d.add_model(&id);
            }));
        }
    }
    fn found_models(&mut self, d: &ConnectionDraft, all: &[Model], found: &discovery::Found) {
        let prompt = match d.now.provider {
            ProviderKind::OpenRouter => tr!("Search by model or company"),
            _ => tr!("Search available models"),
        };
        self.line(search_line("find", tr!("Find a model"), prompt, d, |d| {
            let State::Loaded(all) = &d.found else { return };
            if let Some(id) = discovery::exact(all, &d.query).map(|m| m.id.clone()) {
                d.add_model(&id);
            }
        }));
        let query = found.query.to_lowercase();
        let is_added = d.now.models.iter().any(|m| m.to_lowercase() == query);
        if found.matches.is_empty() && is_added {
            self.line(Line::quiet("added", "checkmark.circle", tr!("This model is already added.")));
        } else if found.matches.is_empty() && found.available > 0 {
            self.line(Line::quiet("nothing", "magnifyingglass", tr!("No available model matches this key.")));
        }
        if !found.matches.is_empty() {
            let options: Vec<Value> = found.matches.iter().map(|m| json!({ "value": m.id, "title": m.name, "label": tr!("Add %@", m.name) })).collect();
            let view = json!({ "k": "models", "label": tr!("Available models"), "options": options });
            self.line(Line::bar("models").control(view, |c, v| c.draft_connection().into_iter().for_each(|d| d.add_model(text(v)))));
        }
        // A gateway can list dated builds and still take a short name one of them holds.
        if !query.is_empty() && !is_added && discovery::exact(all, &found.query).is_none() {
            let id = found.query.clone();
            self.line(Line::bar("anyway").button(tr!("Use “%@” anyway", id), move |c| c.draft_connection().into_iter().for_each(|d| d.add_model(&id))));
        }
    }

    // ---- A preset

    fn preset(&mut self, d: &PresetDraft) {
        let c = self.c;
        let now = &d.now;
        let icon = json!({
            "k": "icon", "value": now.icon_symbol, "fallback": SYMBOL, "options": SYMBOLS.map(|s| json!({ "value": s, "title": s })),
            "automatic": tr!("Automatic"), "custom": tr!("Custom"), "label": tr!("Choose an icon"),
        });
        self.untitled("preset")
            .line(Line::item("name", tr!("Name")).typed(&now.name, tr!("Writing Assistant"), &tr!("Name"), json!({}), |c, v| {
                c.draft_preset().into_iter().for_each(|d| d.now.name = text(v).into())
            }))
            .line(Line::item("icon", tr!("Icon")).control(icon, |c, v| {
                c.draft_preset().into_iter().for_each(|d| d.now.icon_symbol = v.as_str().map(Into::into))
            }));
        let prompt = tr!("Describe the role, tone and format the model should follow in these chats.");
        self.group("Instructions")
            .footer(tr!("Sent even when the system prompt is off, but never to the local model."))
            .line(Line::item("instructions", "").with("tall", true).area(&now.instructions, prompt, &tr!("Instructions"), false, |c, t| {
                c.draft_preset().into_iter().for_each(|d| d.now.instructions = t.into())
            }));
        let choose: Chosen = Arc::new(|c, m| c.draft_preset().into_iter().for_each(|d| d.now.model = m.clone()));
        let lines = (Line::item("model", tr!("Model")), Line::item("effort", tr!("Reasoning effort")));
        self.group("Model").lines(c.model_lines(now.model.as_ref(), Some(tr!("Same as AI Chat")), true, lines, choose));
        let servers = c.mcp_servers();
        if !servers.is_empty() {
            let is_on = now.tool_scope.is_enabled;
            self.untitled("tools").line(Line::item("tools", tr!("Use Tools")).toggle(is_on, |c, on| {
                c.draft_preset().into_iter().for_each(|d| d.now.tool_scope.is_enabled = on)
            }));
            for s in servers {
                let slug = s.slug.clone();
                let line = Line::item(&s.slug, s.title()).dim(!is_on).with("leads", true);
                self.line(line.check(now.tool_scope.allows(&s.slug), s.title().into(), String::new(), move |c, _| {
                    c.draft_preset().into_iter().for_each(|d| d.now.tool_scope.toggle(&slug))
                }));
            }
        }
    }

    // ---- A server

    fn server(&mut self, d: &ServerDraft) {
        let field = |key: &str, title: String, value: &str, prompt: String, more: Value, set: fn(&mut ServerDraft, &str)| {
            Line::item(key, title.clone()).typed(value, prompt, &title, more, move |c, v| c.draft_server().into_iter().for_each(|d| set(d, text(v))))
        };
        // Another one of these makes what was tried worthless.
        let moving = |key: &str, title: String, value: &str, prompt: String, more: Value, set: fn(&mut ServerDraft, &str)| {
            Line::item(key, title.clone()).typed(value, prompt, &title, more, move |c, v| c.change_server(|d| set(d, text(v))))
        };
        let secret = json!({ "secret": true });
        let name = Some(&*d.server.name).filter(|n| !n.is_empty()).unwrap_or(&d.server.slug);
        let kinds = vec![(false.into(), "HTTP".into()), (true.into(), tr!("Command"))];
        self.untitled("server")
            .footer(match d.is_command {
                false => tr!("Remote endpoints must use HTTPS. Credentials are stored in Windows Credential Manager, never in preferences."),
                true => tr!("The command runs on this PC with your own account. One NAME=value per line; values are stored in Windows Credential Manager."),
            })
            .line(field("name", tr!("Name"), &d.server.name, "GitHub".into(), json!({}), |d, t| d.server.name = t.into()))
            .line(Line::item("handle", tr!("Handle")).text(format!("@{}", mcp::slug(name))))
            .line(Line::item("kind", tr!("Connection")).segments(d.is_command.into(), kinds, |c, v| {
                let is_command = v.as_bool().unwrap_or(false);
                c.change_server(|d| d.is_command = is_command)
            }));
        if d.is_command {
            let example = "-y @modelcontextprotocol/server-filesystem ~/Desktop";
            self.line(field("command", tr!("Command"), &d.command, "npx".into(), json!({}), |d, t| d.command = t.into()))
                .line(field("arguments", tr!("Arguments"), &d.arguments, example.into(), json!({}), |d, t| d.arguments = t.into()))
                .line(Line::item("environment", tr!("Environment")).area(&d.environment, "GITHUB_TOKEN=…", &tr!("Environment"), false, |c, t| {
                    c.draft_server().into_iter().for_each(|d| d.environment = t.into())
                }));
        } else {
            let ways = vec![json!({ "value": false, "title": tr!("Header") }), json!({ "value": true, "title": "OAuth" })];
            self.line(moving("url", "URL".into(), &d.url, "https://example.com/mcp".into(), json!({}), |d, t| d.url = t.into())).line(
                Line::item("authentication", tr!("Authentication")).pick(d.has_oauth.into(), ways, |c, v| {
                    let has = v.as_bool().unwrap_or(false);
                    c.change_server(|d| d.has_oauth = has)
                }),
            );
            if d.has_oauth {
                let optional = tr!("Optional — register automatically");
                self.line(moving("client", tr!("Client ID"), &d.client_id, optional, json!({}), |d, t| d.client_id = t.into()));
                self.line(moving("client secret", tr!("Client secret"), &d.client_secret, tr!("Optional"), secret, |d, t| d.client_secret = t.into()));
                let status = self.c.sign_in_status(d);
                let line = Line::item("sign in", tr!("Sign-in")).text(status.label());
                self.line(match status {
                    SignIn::SignedIn => line.button(tr!("Sign Out"), Core::sign_out_server).off(d.is_busy),
                    SignIn::SigningIn => line.button(tr!("Cancel"), Core::cancel_server),
                    _ => line.button(tr!("Sign In"), Core::sign_in_server).off(d.is_busy),
                });
            } else {
                self.line(field("header", tr!("Header"), &d.header, DEFAULT_HEADER.into(), json!({}), |d, t| d.header = t.into()));
                self.line(field("value", tr!("Value"), &d.value, "Bearer …".into(), secret, |d, t| d.value = t.into()));
            }
        }
        let trust = Trust::ALL.map(|t| json!({ "value": t, "title": t.title() })).to_vec();
        self.untitled("offer")
            .footer(tr!("Ask Each Chat puts the first tool call of every conversation through a confirmation. Never Allow withholds the server without removing it."))
            .line(Line::item("offer", tr!("Offer this server's tools")).toggle(d.server.is_enabled, |c, on| {
                c.draft_server().into_iter().for_each(|d| d.server.is_enabled = on)
            }))
            .line(Line::item("trust", tr!("Trust")).pick(json!(d.server.trust), trust, |c, v| {
                if let (Some(d), Ok(trust)) = (c.draft_server(), serde_json::from_value(v.clone())) {
                    d.server.trust = trust;
                }
            }));
        let test = Line::bar("test").button(tr!("Test Connection"), Core::test_server).off(d.is_busy);
        self.line(match &d.probe {
            Probe::Idle => test,
            Probe::Running => test.busy(),
            Probe::Found(tools) => test.status(connection::Status::Ready(*tools).label(), "success"),
            Probe::Failed(why) => test.status(why.clone(), "warning"),
        });
    }
}

fn checking(title: &str) -> Line {
    Line::item("status", tr!("Checking %@…", title)).with("says", "quiet").busy()
}
fn search_line(key: &str, title: String, prompt: String, d: &ConnectionDraft, enter: fn(&mut ConnectionDraft)) -> Line {
    let more = json!({ "submits": true, "epoch": d.cleared });
    Line::item(key, title.clone()).typed(&d.query, prompt, &title, more, move |c, v| {
        let Some(d) = c.draft_connection() else { return };
        match v.as_str() {
            Some(t) => d.query = t.into(),
            None => enter(d),
        }
    })
}
/// Two fields side by side, and a way to be rid of them.
fn name_and_value(
    row: &Row,
    prompt: &str,
    late: bool,
    name: impl Fn(&mut Core, &str) + Send + Sync + 'static,
    value: impl Fn(&mut Core, &str) + Send + Sync + 'static,
    remove: impl Fn(&mut Core) + Send + Sync + 'static,
) -> Line {
    Line::bar(&row.id.to_string())
        .typed(&row.name, prompt, &tr!("Name"), json!({ "late": late, "mono": true, "short": true }), move |c, v| name(c, text(v)))
        .typed(&row.value, tr!("Value"), &tr!("Value of %@", row.name), json!({ "late": late, "mono": true, "secret": true }), move |c, v| value(c, text(v)))
        .glyph("minus.circle", tr!("Remove %@", row.name), remove)
}
