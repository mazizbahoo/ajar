//! What both surfaces of the chat do: send, stop, ask again, name, hand over and delete.

use super::codex::{self, Codex};
use super::state::{Ai, Engine, ModelOption};
use super::{command, http, Toolbox};
use crate::dialog::{Dialog, Role, Tone};
use crate::{mcp, App, Core};
use ajar_core::ai::chat::{self, SyncedChat, TITLE_INSTRUCTIONS};
use ajar_core::ai::live::{Asking, Live};
use ajar_core::ai::policy::resumes;
use ajar_core::ai::presets::Preset;
use ajar_core::ai::rounds::Loop;
use ajar_core::ai::{instructions, routes, Event, Installed, Message, Request, Role as Speaker, Selection, Source, ToolRounds, ToolServer, Trouble};
use ajar_core::mcp::address;
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::commands::Stop;
use ajar_platform::{Choose, Platform};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::sync::{Arc, Weak};
use std::time::Duration;
use uuid::Uuid;

/// How often a reply that arrives is drawn.
const FLUSH: Duration = Duration::from_millis(40);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    Quick,
    Window,
}

/// What one reply needs, taken along off the lock.
pub(crate) struct Job {
    engine: Engine,
    request: Request,
    /// Whose servers and grants count. None asks without any.
    chat: Option<Uuid>,
    servers: Option<Box<dyn FnOnce(&dyn Platform) -> Vec<ToolServer> + Send>>,
    toolbox: Option<Toolbox>,
    rounds: ToolRounds,
    folder: PathBuf,
    codex: Codex,
    version: String,
    app: Weak<App>,
}
impl Job {
    fn run(self, p: &dyn Platform, stop: &Stop, out: &mut dyn FnMut(Event)) -> Result<(), Trouble> {
        let (engine, request) = (self.engine, &self.request);
        let consent = self.chat.map(|chat| mcp::consent(self.app.clone(), chat));
        let servers = self.servers.map(|ask| ask(p)).unwrap_or_default();
        match engine {
            Engine::Http { route, key } => {
                let mut ask = |request: &Request, out: &mut dyn FnMut(Event)| http::stream(p, &route, &key, &self.version, request, stop, out);
                let Some(toolbox) = self.toolbox else { return ask(request, out) };
                let mut invoke = |call: &_| (toolbox.invoke)(call, stop);
                let tools = Loop { ask: &mut ask, tools: toolbox.tools, max_rounds: toolbox.most, invoke: &mut invoke, is_stopped: &|| stop.is_set() };
                tools.run(request, out)
            }
            Engine::Installed { kind: Installed::Codex, model, effort, launch } => {
                let turn = codex::Turn { model: &model, effort: effort.as_deref(), launch: &launch, servers, rounds: self.rounds.limit(), consent };
                self.codex.run(p, turn, request, stop, out)
            }
            Engine::Installed { kind, model, effort, launch } => {
                let turn = command::Turn {
                    kind,
                    model: &model,
                    effort: effort.as_deref(),
                    launch: &launch,
                    folder: &self.folder,
                    servers,
                    rounds: self.rounds.limit(),
                    consent,
                    toolbox: self.toolbox,
                };
                command::run(p, turn, request, stop, out)
            }
        }
    }
}

impl Ai {
    pub fn key(&self, surface: Surface) -> u64 {
        match surface {
            Surface::Quick => self.chats.quick,
            Surface::Window => self.chats.window,
        }
    }
    pub fn chat(&self, surface: Surface) -> &Live {
        match surface {
            Surface::Quick => self.chats.quick_ref(),
            Surface::Window => self.chats.window_ref(),
        }
    }
    pub fn chat_mut(&mut self, surface: Surface) -> &mut Live {
        match surface {
            Surface::Quick => self.chats.quick(),
            Surface::Window => self.chats.window(),
        }
    }
    /// The name it has in the history, or else its first question.
    pub fn title(&self, chat: &Live) -> String {
        self.history.get(chat.session.id).map_or_else(|| chat.session.title(), |c| c.display_title().into())
    }
}

impl Core {
    pub(crate) fn prepare_for_chat(&mut self) {
        self.warm_models();
        self.warm_mcp();
    }

    // ---- Asking

    fn asking(&self, chat: &Live, model: Option<Selection>, scope: Option<String>) -> Asking {
        let on = |key| self.defaults.bool(key);
        let (preamble, choices) = (on(Key::AiSystemPromptEnabled), on(Key::AiChoices));
        let instructions = match &chat.session.preset {
            None => instructions::compose(self.defaults.str(Key::AiSystemPrompt), preamble, choices, model.as_ref()),
            Some(preset) => instructions::compose_preset(&preset.instructions, preamble, choices, model.as_ref()),
        };
        Asking {
            web_search: on(Key::AiWebSearch) && self.ai.capabilities(model.as_ref()).web_search,
            instructions,
            budget: Ai::budget(model.as_ref()),
            tool_scope: scope,
            model,
        }
    }
    /// A leading `@server` narrows the turn to it. False leaves the text where it was typed.
    pub fn send_chat(&mut self, surface: Surface, input: &str) -> bool {
        if !self.defaults.bool(Key::AiEnabled) {
            return false;
        }
        let slugs = self.mcp_slugs();
        let (scope, text) = address(input, &slugs);
        let text = text.to_owned();
        let sent = self.begin_answer(surface, scope, |live, asking, history, now| live.send(&text, asking, history, now));
        if sent {
            // While the answer arrives, so the list has a name before it ends.
            self.name_chat(self.ai.key(surface));
        }
        sent
    }
    /// The same question to whichever model is chosen now, with the server it named.
    pub fn regenerate_chat(&mut self, surface: Surface) {
        if self.defaults.bool(Key::AiEnabled) {
            let asked = self.ai.chat(surface).session.messages.iter().rfind(|m| m.role == Speaker::User);
            let scope = asked.and_then(|m| m.tool_scope.clone());
            self.begin_answer(surface, scope, Live::regenerate);
        }
    }
    fn begin_answer(&mut self, surface: Surface, scope: Option<String>, begin: impl FnOnce(&mut Live, Asking, &mut ajar_core::ai::history::History, f64) -> Option<Request>) -> bool {
        let (key, now) = (self.ai.key(surface), self.now());
        let chat = self.ai.chat(surface);
        let model = self.ai.model(chat);
        let engine = match self.engine(model.as_ref()) {
            Ok(engine) => engine,
            Err(why) => {
                self.ai.chat_mut(surface).notice = Some(why);
                return false;
            }
        };
        let asking = self.asking(chat, model.clone(), scope.clone());
        let Ai { chats, history, .. } = &mut self.ai;
        let live = chats.get_mut(key).unwrap();
        let Some(request) = begin(live, asking, history, now) else { return false };
        let generation = live.generation;
        let (chat, tools) = (live.session.id, live.tool_scope.clone());
        let can = self.ai.capabilities(model.as_ref());
        let mut job = self.job(engine, request);
        job.chat = Some(chat);
        if can.tools && model.as_ref().is_some_and(Selection::runs_its_own_tools) {
            job.servers = Some(Box::new(self.mcp_tool_servers(scope.as_deref(), &tools)));
        } else if can.tools {
            let tools = self.mcp_tools(scope.as_deref(), &tools);
            let app = self.cx.app.clone();
            let invoke = Arc::new(move |call: &_, stop: &Stop| mcp::invoke(&app, chat, call, stop));
            job.toolbox = (!tools.is_empty()).then(|| Toolbox { tools, most: job.rounds.limit(), invoke });
        }
        self.start_reply(key, generation, job);
        true
    }
    pub(crate) fn job(&mut self, engine: Engine, request: Request) -> Job {
        Job {
            engine,
            request,
            chat: None,
            servers: None,
            toolbox: None,
            rounds: routes::tool_rounds(&self.defaults),
            folder: self.ai.workspace(),
            codex: self.ai.codex(&self.cx),
            version: self.version.clone(),
            app: self.cx.app.clone(),
        }
    }
    fn start_reply(&mut self, key: u64, generation: u64, job: Job) {
        let goes_on = move |c: &mut Core, some| c.reply_goes_on(key, generation, some);
        let stop = self.stream(job, goes_on, move |c, trouble| c.reply_ended(key, generation, trouble));
        self.ai.replies.insert((key, generation), stop);
    }
    /// Tells of the events as they come, and of the end with what went wrong. The answer stops it.
    pub(crate) fn stream(
        &self,
        job: Job,
        goes_on: impl Fn(&mut Core, Vec<Event>) + Send + 'static,
        ended: impl FnOnce(&mut Core, Option<String>) + Send + 'static,
    ) -> Arc<Stop> {
        let stop = Arc::new(Stop::default());
        let asked_to = stop.clone();
        let (platform, app) = (self.cx.platform.clone(), self.cx.app.clone());
        std::thread::spawn(move || {
            let (told, events) = channel();
            let halt = stop.clone();
            let asked = std::thread::spawn(move || job.run(&*platform, &halt, &mut |event| drop(told.send(event))));
            // The first word is shown at once, and what follows it in steps no finer than a screen needs.
            while let Ok(first) = events.recv() {
                let Some(app) = app.upgrade() else { return stop.set() };
                let some: Vec<Event> = std::iter::once(first).chain(events.try_iter()).collect();
                app.with(|c| goes_on(c, some));
                drop(app);
                std::thread::sleep(FLUSH);
            }
            let trouble = asked.join().unwrap_or(Err(Trouble::Malformed)).err();
            if let Some(app) = app.upgrade() {
                app.with(|c| ended(c, trouble.map(|t| t.to_string())));
            }
        });
        asked_to
    }
    fn is_current(&self, key: u64, generation: u64) -> bool {
        self.ai.chats.get(key).is_some_and(|live| live.generation == generation && live.is_streaming)
    }
    fn reply_goes_on(&mut self, key: u64, generation: u64, events: Vec<Event>) {
        if !self.is_current(key, generation) {
            return;
        }
        let now = self.now();
        let mut is_whole = false;
        for event in events {
            let Ai { chats, history, .. } = &mut self.ai;
            is_whole |= chats.get_mut(key).unwrap().receive(event, history, now);
        }
        if is_whole {
            self.reply_is_over(key);
        }
    }
    fn reply_ended(&mut self, key: u64, generation: u64, trouble: Option<String>) {
        self.ai.replies.remove(&(key, generation));
        if self.is_current(key, generation) {
            let now = self.now();
            let Ai { chats, history, .. } = &mut self.ai;
            chats.get_mut(key).unwrap().ended(trouble, history, now);
            self.reply_is_over(key);
        }
    }
    fn reply_is_over(&mut self, key: u64) {
        let model = self.ai.chats.get(key).and_then(|chat| self.ai.model(chat));
        self.usage_after_reply(model.as_ref());
        self.name_chat(key);
        self.ai.chats.tidy();
    }
    /// Stops whatever no chat waits for any more. Called after every change that may have left a reply behind.
    pub(crate) fn stop_replies(&mut self) {
        let all: Vec<_> = self.ai.replies.keys().copied().collect();
        for (key, generation) in all {
            if !self.is_current(key, generation) || !self.defaults.bool(Key::AiEnabled) {
                self.ai.replies.remove(&(key, generation)).unwrap().set();
            }
        }
    }
    pub fn stop_response(&mut self, surface: Surface) {
        let (key, now) = (self.ai.key(surface), self.now());
        let Ai { chats, history, .. } = &mut self.ai;
        chats.get_mut(key).unwrap().cancel(history, now);
        self.stop_replies();
    }

    // ---- Its name

    /// Asked for with the first message, again after an answer if that failed, and never over the user's own.
    fn name_chat(&mut self, key: u64) {
        let Some(chat) = self.ai.chats.get(key) else { return };
        let id = chat.session.id;
        let is_named = self.ai.history.get(id).is_none_or(|c| c.custom_title.is_some() || c.generated_title.is_some());
        if is_named || self.ai.naming.contains_key(&id) {
            return;
        }
        let Some(description) = chat::title_request(&chat.session) else { return };
        let Some(model) = self.ai.model(chat) else { return };
        let asked = chat.session.messages.iter().find(|m| m.role == Speaker::User);
        let (scope, tools) = (asked.and_then(|m| m.tool_scope.clone()), chat.tool_scope.clone());
        let Ok(engine) = self.engine(Some(&model)) else { return };
        let own = match &engine {
            Engine::Installed { kind: kind @ Installed::Claude, launch, .. } => {
                self.ai.status(*kind).executable.map(|program| (PathBuf::from(program), launch.clone()))
            }
            _ => None,
        };
        let message = Message::new(Speaker::User, &description);
        let mut job = self.job(engine, Request { instructions: Some(TITLE_INSTRUCTIONS.into()), ..Request::new(vec![message]) });
        if model.source == Source::Installed(Installed::Codex) {
            // What it runs is settled when it starts, so a title borrows the reply's servers and may call none.
            job.servers = Some(Box::new(self.mcp_tool_servers(scope.as_deref(), &tools)));
        }
        let stop = Arc::new(Stop::default());
        self.ai.naming.insert(id, stop.clone());
        let halt = stop.clone();
        self.background(
            move |p| {
                let by_claude = own.and_then(|(program, launch)| command::claude_title(&program, &launch, &job.folder, &description));
                by_claude.or_else(|| {
                    let mut text = String::new();
                    let done = job.run(p, &halt, &mut |event| if let Event::Text(more) = event { text += &more });
                    done.ok().and_then(|()| chat::sanitize_title(&text))
                })
            },
            move |c, title| {
                // Whoever stopped it has cleared the place, which may be a newer one's by now.
                if stop.is_set() {
                    return;
                }
                c.ai.naming.remove(&id);
                if let Some(title) = title {
                    c.ai.history.set_generated_title(id, &title);
                }
            },
        );
    }

    // ---- Quick AI

    pub(crate) fn toggle_quick_ai(&mut self) {
        if !self.defaults.bool(Key::AiEnabled) {
            return;
        }
        // The open policy picks a chat only on the way in.
        if self.palette.is_visible() && self.palette.mode() == PaletteMode::Ai {
            return self.hide_palette(true);
        }
        self.open_quick_ai(None);
    }
    /// A link's text is typed and not sent: whether to ask is still the reader's call.
    pub(crate) fn open_quick_ai(&mut self, draft: Option<&str>) {
        self.apply_quick_policy();
        self.show_palette(PaletteMode::Ai, false, draft);
        self.prepare_for_chat();
    }
    /// Tab and the fallback: a fresh chat with the question already asked.
    pub(crate) fn ask_quick_ai(&mut self, prompt: &str) {
        if !self.defaults.bool(Key::AiEnabled) {
            return;
        }
        if prompt.trim().is_empty() {
            // A summon, and no question.
            return self.toggle_quick_ai();
        }
        self.start_chat(Surface::Quick);
        self.show_palette(PaletteMode::Ai, false, None);
        self.prepare_for_chat();
        if !self.send_chat(Surface::Quick, prompt) {
            self.palette.set_query(prompt);
        }
    }
    /// The one place that decides whether a summon resumes; Pop to Root only forgets the screen.
    fn apply_quick_policy(&mut self) {
        let now = self.now();
        let chat = self.ai.chat(Surface::Quick);
        if chat.is_streaming {
            return;
        }
        let recent = self.ai.history.conversations.first().map(|c| (c.id, c.updated_at));
        let has_transcript = !chat.session.messages.is_empty();
        let has_staging = !chat.staged.is_empty();
        // From the history when nothing is held, so it is the same after a new start.
        let last = if has_transcript { Some(chat.session.updated_at) } else { recent.map(|r| r.1) };
        if resumes(routes::opens_to(&self.defaults), routes::new_chat_after(&self.defaults), last, now) {
            if let Some((id, _)) = recent.filter(|_| !has_transcript && !has_staging) {
                // The window may have it, and then this summon starts fresh.
                let Ai { chats, history, .. } = &mut self.ai;
                chats.open_in_quick(id, history, now);
            }
        } else if has_transcript {
            // An empty chat is new already; starting over would only drop what is staged in it.
            self.start_chat(Surface::Quick);
        }
    }
    pub(crate) fn start_chat(&mut self, surface: Surface) {
        let now = self.now();
        match surface {
            Surface::Quick => {
                let Ai { chats, history, .. } = &mut self.ai;
                chats.quick().start_new(history, now);
                self.stop_replies();
            }
            Surface::Window => self.ai.chats.new_window_chat(now),
        }
    }
    /// The window takes the chat over with its reply, its files and the half-typed line.
    pub(crate) fn continue_in_window(&mut self) {
        let (draft, now) = (self.palette.query().to_owned(), self.now());
        self.palette.set_query("");
        self.hide_palette(false);
        self.ai.chats.continue_in_window(&draft, now);
        self.show_chat_window(false);
    }
    /// From the history. One the window holds opens there, since two writers would each save over the other.
    pub(crate) fn open_in_quick_ai(&mut self, id: Uuid) {
        let now = self.now();
        let Ai { chats, history, .. } = &mut self.ai;
        if !chats.open_in_quick(id, history, now) {
            return self.open_in_chat_window(id);
        }
        self.stop_replies();
        // The history is left behind and not stacked under, so one step back leaves the chat for good.
        self.palette.pop(false);
        self.palette.replace(PaletteMode::Ai);
        self.prepare_for_chat();
    }
    pub(crate) fn open_in_chat_window(&mut self, id: Uuid) {
        self.hide_palette(false);
        self.open_chat(id);
        self.show_chat_window(false);
    }

    // ---- Chats of the history

    pub(crate) fn open_chat(&mut self, id: Uuid) {
        let now = self.now();
        let Ai { chats, history, .. } = &mut self.ai;
        if !chats.open_in_window(id, history, now) {
            self.report(&tr!("That chat could not be opened."));
        }
    }
    pub(crate) fn delete_chat(&mut self, id: Uuid) {
        let now = self.now();
        self.ai.codex(&self.cx).forget(id);
        if let Some(stop) = self.ai.naming.remove(&id) {
            stop.set();
        }
        let Ai { chats, history, .. } = &mut self.ai;
        chats.delete(id, history, now);
        self.stop_replies();
    }
    pub(crate) fn confirm_deleting_chat(&mut self, id: Uuid) {
        let title = self.ai.history.get(id).map_or_else(|| tr!("This chat"), |c| c.display_title().into());
        let dialog = Dialog::confirm(tr!("Delete chat?"), tr!("Delete"), Role::Destructive)
            .message(tr!("“%@” will be removed. This can't be undone.", title))
            .symbol("trash", Tone::Danger);
        self.confirm(dialog, move |c| c.delete_chat(id));
    }
    pub(crate) fn confirm_deleting_all_chats(&mut self) {
        let dialog = Dialog::confirm(tr!("Delete all chats?"), tr!("Delete All"), Role::Destructive)
            .message(tr!("Every saved conversation except pinned ones will be removed. This can't be undone."))
            .symbol("trash", Tone::Danger);
        self.confirm(dialog, |c| {
            let now = c.now();
            let codex = c.ai.codex(&c.cx);
            for chat in c.ai.history.conversations.iter().filter(|chat| !chat.is_pinned) {
                codex.forget(chat.id);
                if let Some(stop) = c.ai.naming.remove(&chat.id) {
                    stop.set();
                }
            }
            let Ai { chats, history, .. } = &mut c.ai;
            chats.delete_all(history, now);
            c.stop_replies();
        });
    }
    /// As it is now where a surface holds it, with an answer that still arrives.
    fn transcript(&mut self, id: Uuid) -> Option<(String, String)> {
        let live = self.ai.chats.holder(id).and_then(|key| self.ai.chats.get(key)).map(|l| l.session.clone());
        let session = live.or_else(|| self.ai.history.session(id))?;
        let title = self.ai.history.get(id).map_or_else(|| session.title(), |c| c.display_title().into());
        let text = session.transcript(&title);
        Some((title, text))
    }
    pub(crate) fn copy_chat(&mut self, id: Uuid) {
        if let Some((_, text)) = self.transcript(id) {
            self.background(
                move |p| p.copy_text(&text),
                |c, done| match done {
                    Ok(()) => c.hud("success", &tr!("Chat copied")),
                    Err(e) => c.report(&e.0),
                },
            );
        }
    }
    pub(crate) fn export_chat(&mut self, id: Uuid) {
        let Some((title, text)) = self.transcript(id) else { return };
        // A title may hold what no file name can.
        let name: String = title.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
        let how = Choose { save_as: Some(format!("{}.md", name.trim_end_matches([' ', '.']))), kind: "Markdown".into(), extension: "md", folder: None, at: None };
        self.background(
            move |p| p.choose_file(&how).map(|path| std::fs::write(path, text).is_ok()),
            |c, done| {
                if done == Some(false) {
                    c.report(&tr!("The chat could not be exported."));
                }
            },
        );
    }
    pub(crate) fn copy_last_response(&mut self, surface: Surface) {
        if let Some(text) = self.ai.chat(surface).last_reply().map(str::to_owned) {
            self.act(move |p| p.copy_text(&text));
        }
    }
    /// A chat from another PC. True if it changed anything here.
    pub fn apply_synced_chat(&mut self, chat: &SyncedChat) -> bool {
        self.ai.history.apply_synced(chat)
    }

    // ---- What a chat is asked with

    /// The chat keeps the pick, and the next new one starts there too.
    pub(crate) fn select_model(&mut self, surface: Surface, option: &ModelOption) {
        let chosen = self.ai.with_default_effort(&option.selection);
        self.choose_model(surface, chosen);
    }
    pub(crate) fn select_effort(&mut self, surface: Surface, effort: &str) {
        if let Some(model) = self.ai.model(self.ai.chat(surface)) {
            self.choose_model(surface, model.with_effort(Some(effort.into())));
        }
    }
    fn choose_model(&mut self, surface: Surface, chosen: Selection) {
        let key = self.ai.key(surface);
        let Ai { chats, history, routes, .. } = &mut self.ai;
        chats.get_mut(key).unwrap().set_model(chosen.clone(), history);
        routes.select(chosen);
        self.save_routes();
        // Another route may need the servers a command ran itself.
        self.warm_mcp();
    }

    // ---- Presets

    pub(crate) fn save_preset(&mut self, draft: Preset, is_new: bool) -> Result<(), String> {
        let id = draft.id;
        if is_new {
            self.ai.presets.add(draft).map_err(|e| e.to_string())?;
        } else {
            self.ai.presets.update(draft).map_err(|e| e.to_string())?;
            let saved = self.ai.presets.get(id).cloned();
            self.ai.chats.follow_preset(id, saved.as_ref());
        }
        Ok(())
    }
    /// Chats it started keep what they began with.
    pub(crate) fn delete_preset(&mut self, id: Uuid) {
        match self.ai.presets.remove(id) {
            Ok(_) => self.ai.chats.follow_preset(id, None),
            Err(e) => self.report(&e.to_string()),
        }
    }

    pub(crate) fn show_ai_settings(&mut self) {
        self.hide_palette(false);
        self.open_settings(Some("ai"));
    }
}
