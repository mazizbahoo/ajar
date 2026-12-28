//! AI Chat: the window with every saved chat beside the one that is open.

use crate::ai::chats::Surface;
use crate::ai::state::Ai;
use crate::ai::view::Told;
use crate::calculator::date_bucket;
use crate::menu::{ItemView, Menu, MenuItem};
use crate::screens::chat::attachment_symbol;
use crate::{Core, Window};
use ajar_core::ai::chat::{adjacent, pinned_first, State};
use ajar_core::ai::{choices, routes, Role};
use ajar_core::settings::Key;
use ajar_core::text::file_size;
use ajar_core::{brand, tr};
use serde_json::{json, Value};
use uuid::Uuid;

/// Of this window and not of the settings: whether its sidebar is shown, and how wide.
const SIDEBAR: &str = "aiChatSidebar";
const PRESET: &str = "text.bubble";

#[derive(Default)]
pub struct ChatWindow {
    is_open: bool,
    /// What the sidebar's own field looks for.
    query: String,
    renaming: Option<Uuid>,
    /// The control it hangs from, or the chat it is about, with the way into its submenus.
    menu: Option<(String, Option<Uuid>, Vec<usize>)>,
    /// What the page has in its field, and how often it had to take over another text.
    field: (u64, String),
    epoch: u64,
    /// The text before and after its caret, while someone dictates there.
    caret: Option<(String, String)>,
    told: Value,
    transcript: Told,
}

impl ChatWindow {
    pub fn is_open(&self) -> bool {
        self.is_open
    }
    pub fn caret(&self) -> Option<(String, String)> {
        self.caret.clone()
    }
}
impl Core {
    // ---- The window

    /// `applies_policy` lets the settings pick the chat, but only of a window that wasn't open.
    pub(crate) fn show_chat_window(&mut self, applies_policy: bool) {
        if !self.defaults.bool(Key::AiEnabled) {
            return;
        }
        self.prepare_for_chat();
        if applies_policy && !self.ai.window.is_open {
            let now = self.now();
            let (opens, after) = (routes::opens_to(&self.defaults), routes::new_chat_after(&self.defaults));
            let Ai { chats, history, .. } = &mut self.ai;
            chats.apply_open_policy(opens, after, history, now);
        }
        self.hide_palette(false);
        self.ai.window.is_open = true;
        self.open_window(Window { name: "chat", title: tr!("AI Chat"), arg: None, size: (960.0, 660.0), is_resizable: true, frame: None });
    }
    /// The command. While the window has the keyboard, it closes it.
    pub(crate) fn toggle_chat_window(&mut self) {
        if self.ai.window.is_open && self.cx.host.has_focus("chat") {
            return self.close_chat_window();
        }
        self.show_chat_window(true);
    }
    pub(crate) fn close_chat_window(&mut self) {
        self.cx.host.close_window("chat");
    }
    /// A link's text joins the line that wasn't sent. Sending it stays with the reader.
    pub(crate) fn show_chat_with(&mut self, text: &str) {
        self.show_chat_window(true);
        let draft = &mut self.ai.chat_mut(Surface::Window).draft;
        if !draft.is_empty() {
            draft.push('\n');
        }
        draft.push_str(text);
    }
    fn offers_presets(&self) -> bool {
        !self.ai.model(self.ai.chat(Surface::Window)).is_some_and(|m| m.is_on_device())
    }
    fn toggle_pin(&mut self, id: Uuid) {
        if let Some(is_pinned) = self.ai.history.get(id).map(|c| c.is_pinned) {
            self.ai.history.set_pinned(id, !is_pinned);
        }
    }
    fn copy_chat_link(&mut self, id: Uuid) {
        let link = format!("{}://chat/{id}", brand::SCHEME);
        self.act(move |p| p.copy_text(&link));
        self.hud("success", &tr!("Deeplink copied"));
    }

    // ---- Its menus

    fn chat_menu(&self) -> Option<Menu> {
        let (anchor, chat, path) = self.ai.window.menu.as_ref()?;
        let menu = match anchor.as_str() {
            "add" => self.add_menu(),
            "preset" => self.preset_menu(),
            "model" => self.model_menu(Surface::Window).0,
            "reasoning" => self.effort_menu(Surface::Window).0,
            "actions" => self.window_actions(),
            "row" => self.row_menu((*chat)?)?,
            _ => return None,
        };
        menu.at(path)
    }
    /// Files, the search and tools are chosen now and then, so one + holds them all.
    fn add_menu(&self) -> Menu {
        let model = self.ai.model(self.ai.chat(Surface::Window));
        let mut items = vec![MenuItem::new(tr!("Attach Files…"), "paperclip", |c| c.choose_attachments(Surface::Window))];
        if self.ai.capabilities(model.as_ref()).web_search {
            let is_on = self.defaults.bool(Key::AiWebSearch);
            let toggle = move |c: &mut Core| c.set_setting(Key::AiWebSearch, json!(!is_on));
            items.push(MenuItem::new(tr!("Web Search"), "globe", toggle).checked(is_on).section());
        }
        let tools = self.tools_item();
        items.push(if items.len() == 1 { tools.section() } else { tools });
        Menu { header: None, items }
    }
    /// The servers of this chat: all of them, some or none. Its model has to be one that calls tools.
    fn tools_item(&self) -> MenuItem {
        let chat = self.ai.chat(Surface::Window);
        let takes = self.ai.capabilities(self.ai.model(chat).as_ref()).tools;
        let (servers, scope) = (self.mcp_servers(), &chat.tool_scope);
        let active = servers.iter().filter(|s| scope.allows(&s.slug)).count();
        let title = match () {
            _ if !takes => tr!("Tools · Not with this model"),
            _ if servers.is_empty() || !scope.is_enabled => tr!("Tools · Off"),
            _ => tr!("Tools · %@ of %@", active.to_string(), servers.len().to_string()),
        };
        let mut items = vec![];
        if servers.is_empty() {
            items.push(MenuItem::new(tr!("No MCP servers are connected"), "", |_| {}).enabled(false));
        } else {
            let is_on = scope.is_enabled;
            let toggle = move |c: &mut Core| c.ai.chat_mut(Surface::Window).tool_scope.is_enabled = !is_on;
            items.push(MenuItem::new(tr!("Use Tools"), "", toggle).checked(is_on));
            for (i, server) in servers.iter().enumerate() {
                let slug = server.slug.clone();
                let name = if server.name.is_empty() { &server.slug } else { &server.name };
                let item = MenuItem::new(name, "", move |c| c.ai.chat_mut(Surface::Window).tool_scope.toggle(&slug));
                let item = item.checked(scope.allows(&server.slug)).enabled(is_on);
                items.push(if i == 0 { item.titled_section(&tr!("Servers")) } else { item });
            }
        }
        items.push(MenuItem::new(tr!("MCP Settings…"), "", Core::show_ai_settings).section());
        MenuItem::new(title, "wrench.and.screwdriver", |_| {}).submenu(Menu { header: None, items }).enabled(takes)
    }
    fn preset_menu(&self) -> Menu {
        let all = &self.ai.presets.all;
        if all.is_empty() {
            return Menu { header: None, items: vec![MenuItem::new(tr!("Add Chat Preset…"), "", Core::show_preset_settings)] };
        }
        let chosen = self.ai.chat(Surface::Window).session.preset.as_ref().map(|p| p.preset);
        let none = MenuItem::new(tr!("No Preset"), "", |c| {
            c.ai.chat_mut(Surface::Window).use_preset(None);
        });
        let mut items = vec![none.checked(chosen.is_none())];
        for (i, preset) in all.iter().enumerate() {
            let id = preset.id;
            let item = MenuItem::new(&preset.name, preset.symbol(), move |c| {
                let preset = c.ai.presets.get(id).cloned();
                if preset.is_some() {
                    c.ai.chat_mut(Surface::Window).use_preset(preset.as_ref());
                }
            });
            let item = item.checked(chosen == Some(id));
            items.push(if i == 0 { item.section() } else { item });
        }
        items.push(MenuItem::new(tr!("Manage Presets…"), "", Core::show_preset_settings).section());
        Menu { header: None, items }
    }
    fn show_preset_settings(&mut self) {
        self.show_ai_settings();
    }
    fn window_actions(&self) -> Menu {
        let chat = self.ai.chat(Surface::Window);
        let id = chat.session.id;
        let saved = self.ai.history.get(id);
        let mut items = vec![];
        if chat.is_streaming {
            items.push(MenuItem::new(tr!("Stop Response"), "stop.fill", |c| c.stop_response(Surface::Window)).caps(&["Ctrl", "."]));
        }
        items.push(MenuItem::new(tr!("New Chat"), "square.and.pencil", |c| c.start_chat(Surface::Window)).caps(&["Ctrl", "N"]));
        if self.can_regenerate(Surface::Window) {
            let again = |c: &mut Core| c.regenerate_chat(Surface::Window);
            items.push(MenuItem::new(tr!("Regenerate Response"), "arrow.clockwise", again).caps(&["Ctrl", "R"]));
        }
        let mut next = vec![];
        if chat.last_reply().is_some() {
            let copy = |c: &mut Core| c.copy_last_response(Surface::Window);
            next.push(MenuItem::new(tr!("Copy Last Response"), "doc.on.doc", copy).caps(&["Ctrl", "Shift", "C"]));
        }
        if saved.is_some() {
            next.push(MenuItem::new(tr!("Copy Chat"), "text.bubble", move |c| c.copy_chat(id)));
            next.push(MenuItem::new(tr!("Copy Deeplink"), "link", move |c| c.copy_chat_link(id)));
        }
        if !chat.staged.is_empty() {
            next.push(MenuItem::new(tr!("Remove Attachments"), "paperclip", |c| c.ai.chat_mut(Surface::Window).clear_staged()));
        }
        let begin = |items: &mut Vec<MenuItem>, next: Vec<MenuItem>| {
            items.extend(next.into_iter().enumerate().map(|(i, item)| if i == 0 { item.section() } else { item }));
        };
        begin(&mut items, next);
        if let Some(saved) = saved {
            let pin = if saved.is_pinned { tr!("Unpin Chat") } else { tr!("Pin Chat") };
            begin(&mut items, vec![
                MenuItem::new(pin, "pin", move |c| c.toggle_pin(id)),
                MenuItem::new(tr!("Delete Chat…"), "trash", move |c| c.confirm_deleting_chat(id)),
            ]);
        }
        begin(&mut items, vec![
            MenuItem::new(tr!("Find in Chat"), "magnifyingglass", |c| c.cx.host.emit("chat", "find", Value::Null)).caps(&["Ctrl", "F"]),
            MenuItem::new(tr!("AI Settings"), "slider.horizontal.3", Core::show_ai_settings).caps(&["Ctrl", "Alt", ","]),
        ]);
        Menu { header: None, items }
    }
    fn row_menu(&self, id: Uuid) -> Option<Menu> {
        let is_pinned = self.ai.history.get(id)?.is_pinned;
        let (pin, symbol) = if is_pinned { (tr!("Unpin Chat"), "pin.slash") } else { (tr!("Pin Chat"), "pin") };
        let items = vec![
            MenuItem::new(pin, symbol, move |c| c.toggle_pin(id)),
            MenuItem::new(tr!("Rename…"), "pencil", move |c| c.ai.window.renaming = Some(id)),
            MenuItem::new(tr!("Copy Chat"), "doc.on.doc", move |c| c.copy_chat(id)).section(),
            MenuItem::new(tr!("Copy Deeplink"), "link", move |c| c.copy_chat_link(id)),
            MenuItem::new(tr!("Export as Markdown…"), "square.and.arrow.up", move |c| c.export_chat(id)),
            MenuItem::new(tr!("Delete Chat…"), "trash", move |c| c.confirm_deleting_chat(id)).section().destructive(),
            MenuItem::new(tr!("Delete All Chats…"), "trash.slash", Core::confirm_deleting_all_chats).destructive(),
        ];
        Some(Menu { header: None, items })
    }

    // ---- What the page is told

    fn chat_sidebar(&self) -> Value {
        let (now, w) = (self.now(), &self.ai.window);
        let (answering, open) = (self.ai.chats.answering(), self.ai.chat(Surface::Window).session.id);
        let mut sections: Vec<(String, Vec<Value>)> = vec![];
        for chat in pinned_first(&self.ai.history.search(&w.query)) {
            let title = if chat.is_pinned { tr!("Pinned") } else { date_bucket(&self.calc.calendar, chat.updated_at, now) };
            let rename = (w.renaming == Some(chat.id)).then(|| json!({ "text": chat.custom_title.clone().unwrap_or_default(), "prompt": chat.title }));
            let row = json!({
                "id": chat.id, "title": chat.display_title(), "answering": answering.contains(&chat.id), "pinned": chat.is_pinned,
                "selected": chat.id == open, "rename": rename,
            });
            match sections.last_mut() {
                Some(s) if s.0 == title => s.1.push(row),
                _ => sections.push((title, vec![row])),
            }
        }
        let told = |title: String, detail: String, symbol: &str| json!({ "title": title, "detail": detail, "symbol": symbol });
        let empty = match () {
            _ if !sections.is_empty() => Value::Null,
            _ if !self.ai.history.is_available => {
                told(tr!("History Unavailable"), tr!("Chats can't be saved on this PC right now."), "exclamationmark.triangle")
            }
            _ if !w.query.is_empty() => told(
                tr!("No Results for “%@”", w.query),
                tr!("Check the spelling or try a new search."),
                "magnifyingglass",
            ),
            _ => told(tr!("No Chats Yet"), tr!("Conversations stay on this PC."), "bubble.left.and.bubble.right"),
        };
        let sections: Vec<_> = sections.into_iter().map(|(title, rows)| json!({ "title": title, "rows": rows })).collect();
        let kept = self.defaults.raw(SIDEBAR).cloned().unwrap_or(json!({}));
        json!({
            "sections": sections, "empty": empty, "query": w.query,
            "shown": kept["shown"].as_bool().unwrap_or(true), "width": kept["width"].as_f64().unwrap_or(240.0),
        })
    }
    fn context_view(&self) -> Value {
        let chat = self.ai.chat(Surface::Window);
        let model = self.ai.model(chat);
        let (can, budget) = (self.ai.capabilities(model.as_ref()), Ai::budget(model.as_ref()));
        let (history, usage) = (chat.session.history_bytes(), chat.usage());
        let tokens = usage.and_then(|u| u.context_tokens());
        let fill = match (tokens, usage.and_then(|u| u.context_window)) {
            // The model's own window where the route told it, or else the budget we keep to.
            (Some(tokens), Some(window)) if window > 0 => tokens as f64 / window as f64,
            _ => history as f64 / budget.max(1) as f64,
        };
        let servers = self.mcp_servers().iter().filter(|s| chat.tool_scope.allows(&s.slug)).count();
        let tokens = tokens.zip(usage).map(|(tokens, u)| json!({
            "tokens": tokens, "window": u.context_window, "input": u.input_tokens.unwrap_or(0) + u.cached_input_tokens.unwrap_or(0),
            "cached": u.cached_input_tokens, "output": u.output_tokens.unwrap_or(0), "thinking": u.reasoning_tokens, "cost": u.cost_usd,
        }));
        json!({
            "fill": fill, "isOver": history > budget, "usage": tokens, "model": self.ai.model_title(model.as_ref()),
            "history": file_size(history as u64), "budget": file_size(budget as u64),
            "sent": chat.session.sent_count(budget), "total": chat.session.history().count(), "files": chat.staged.len(),
            "bytes": file_size(chat.staged.iter().map(|a| a.size()).sum::<usize>() as u64),
            "prompt": chat.session.preset.is_some() || self.defaults.bool(Key::AiSystemPromptEnabled),
            "search": can.web_search && self.defaults.bool(Key::AiWebSearch),
            "servers": if can.tools && chat.tool_scope.is_enabled { servers } else { 0 },
        })
    }
    /// The last reply's options, once it has ended.
    fn suggestions(&self) -> Vec<String> {
        let chat = self.ai.chat(Surface::Window);
        let last = chat.session.messages.last().filter(|m| m.role == Role::Assistant && m.state == State::Complete);
        let offers = self.defaults.bool(Key::AiChoices) && !chat.is_streaming;
        last.filter(|_| offers).map(|m| choices::split(&m.text).1).unwrap_or_default()
    }
    fn chat_window_view(&self) -> Value {
        let chat = self.ai.chat(Surface::Window);
        let model = self.ai.model(chat);
        let (can, efforts) = (self.ai.capabilities(model.as_ref()), self.ai.efforts(model.as_ref()));
        let is_new = chat.session.messages.is_empty();
        let stamp = chat.session.preset.as_ref();
        let can_change = is_new && !chat.is_streaming;
        let preset = (self.offers_presets() && (stamp.is_some() || can_change)).then(|| json!({
            "title": stamp.map_or_else(|| tr!("Preset"), |s| s.name.clone()), "symbol": stamp.map_or(PRESET, |s| &s.symbol), "changes": can_change,
        }));
        let attached: Vec<_> = chat.staged.iter().map(|a| {
            json!({ "id": a.id, "name": a.name, "symbol": attachment_symbol(a), "preview": a.preview })
        }).collect();
        let menu = self.chat_menu().map(|m| {
            let (anchor, row, path) = self.ai.window.menu.as_ref().unwrap();
            let items: Vec<_> = m.items.iter().map(ItemView::from).collect();
            json!({ "anchor": anchor, "row": row, "depth": path.len(), "items": items })
        });
        json!({
            "title": self.ai.title(chat), "session": chat.session.id, "sidebar": self.chat_sidebar(),
            "empty": is_new.then(|| self.empty_chat(Surface::Window)), "notice": chat.notice.as_ref().filter(|_| !is_new),
            "draft": chat.draft, "epoch": self.ai.window.epoch, "server": self.addressed(&chat.draft), "attached": attached,
            "streaming": chat.is_streaming, "searches": can.web_search && self.defaults.bool(Key::AiWebSearch), "preset": preset,
            "model": { "title": self.ai.model_title(model.as_ref()), "icon": self.ai.model_icon(model.as_ref()) },
            "reasoning": (!efforts.is_empty()).then(|| self.ai.effort_title(model.as_ref())),
            "dictation": self.chat_dictation(chat.session.id), "context": self.context_view(), "suggestions": self.suggestions(), "menu": menu, "attachHelp": attach_help(can.images, can.documents),
        })
    }
    pub(crate) fn sync_chat_window(&mut self) {
        if !self.ai.window.is_open {
            return;
        }
        let held = (self.ai.chats.window, self.ai.chat(Surface::Window).draft.clone());
        if self.ai.window.field != held {
            self.ai.window.field = held;
            self.ai.window.epoch += 1;
        }
        let look = self.transcript_look(Surface::Window);
        let live = self.ai.chats.window_ref();
        if let Some(news) = self.ai.window.transcript.news("window", &live.session, Some(live), look) {
            self.cx.host.emit("chat", "chat", news);
        }
        let view = self.chat_window_view();
        if self.ai.window.told != view {
            self.cx.host.emit("chat", "window", view.clone());
            self.ai.window.told = view;
        }
    }

    // ---- What the page asks for

    pub(crate) fn chat_window_intent(&mut self, command: &str, args: &Value) -> Option<Value> {
        let id = || args["id"].as_str()?.parse::<Uuid>().ok();
        match command {
            // A page made anew knows nothing yet.
            "ready" => {
                self.ai.window.is_open = true;
                self.ai.window.told = Value::Null;
                self.ai.window.transcript.forget();
            }
            "closed" => {
                let field = std::mem::take(&mut self.ai.window.field);
                self.ai.window = ChatWindow { field, epoch: self.ai.window.epoch, ..Default::default() };
            }
            "close" => self.close_chat_window(),
            "draft" => {
                let text = args["text"].as_str()?;
                // Typed into the chat before this one, on its way when that changed.
                if args["epoch"].as_u64()? == self.ai.window.epoch {
                    self.ai.chat_mut(Surface::Window).draft = text.into();
                    self.ai.window.field = (self.ai.chats.window, text.into());
                }
            }
            "caret" => self.ai.window.caret = Some((args["before"].as_str()?.into(), args["after"].as_str()?.into())),
            "dictate" => self.toggle_chat_dictation(),
            "send" => {
                if self.ai.chat(Surface::Window).is_streaming {
                    self.stop_response(Surface::Window);
                } else {
                    let line = self.ai.chat(Surface::Window).draft.clone();
                    if self.send_chat(Surface::Window, &line) {
                        self.ai.chat_mut(Surface::Window).draft.clear();
                    }
                }
            }
            "stop" => self.stop_response(Surface::Window),
            "new" => self.start_chat(Surface::Window),
            "copyLast" => self.copy_last_response(Surface::Window),
            "settings" => self.show_ai_settings(),
            "select" => self.open_chat(id()?),
            "adjacent" => {
                let open = self.ai.chat(Surface::Window).session.id;
                let all = pinned_first(&self.ai.history.conversations);
                if let Some(next) = adjacent(&all, open, args["step"].as_i64()?.signum()).map(|c| c.id) {
                    self.open_chat(next);
                }
            }
            "filter" => self.ai.window.query = args["text"].as_str()?.into(),
            "rename" => {
                // Once: leaving the field after Enter tells it again.
                if self.ai.window.renaming.take_if(|r| Some(*r) == id()).is_some() {
                    if let Some(text) = args["text"].as_str() {
                        self.ai.history.rename(id()?, text);
                    }
                }
            }
            "delete" => {
                if self.ai.history.get(id()?).is_some() {
                    self.confirm_deleting_chat(id()?);
                }
            }
            "sidebar" => {
                let mut kept = self.defaults.raw(SIDEBAR).cloned().unwrap_or(json!({}));
                if let Some(shown) = args["shown"].as_bool() {
                    kept["shown"] = json!(shown);
                }
                if let Some(width) = args["width"].as_f64() {
                    kept["width"] = json!(width.clamp(240.0, 340.0));
                }
                self.defaults.set_raw(SIDEBAR, kept);
            }
            "drop" => {
                let files = serde_json::from_value(args["files"].clone()).ok()?;
                self.attach_files(Surface::Window, files);
            }
            "remove" => self.remove_attachment(Surface::Window, id()?),
            "searchOff" => self.set_setting(Key::AiWebSearch, json!(false)),
            "menu" => {
                let anchor = args["anchor"].as_str()?.to_owned();
                let is_same = self.ai.window.menu.as_ref().is_some_and(|m| m.0 == anchor && anchor != "row");
                self.ai.window.menu = (!is_same).then(|| (anchor, id(), vec![]));
                if args["anchor"] == "model" {
                    self.prepare_models();
                }
            }
            "menuBack" => {
                if self.ai.window.menu.as_mut()?.2.pop().is_none() {
                    self.ai.window.menu = None;
                }
            }
            "menuClose" => self.ai.window.menu = None,
            "menuRun" => {
                let items = self.chat_menu()?.items;
                // The rows may have moved since the page drew them, as models are found.
                let is_it = |item: &MenuItem| args["title"].as_str().is_none_or(|t| t == item.title);
                let i = args["i"].as_u64()? as usize;
                let i = if items.get(i).is_some_and(is_it) { i } else { items.iter().position(is_it)? };
                let item = items.into_iter().nth(i).filter(|item| item.enabled)?;
                if item.submenu.is_some() {
                    self.ai.window.menu.as_mut()?.2.push(i);
                } else {
                    self.ai.window.menu = None;
                    (item.action)(self);
                }
            }
            _ => return None,
        }
        Some(Value::Null)
    }
}
/// What the chat's model can read, for the tooltip of the one entry for every kind.
fn attach_help(images: bool, documents: bool) -> String {
    match (images, documents) {
        (true, true) => tr!("Attach images, PDFs or text files"),
        (true, false) => tr!("Attach images or text files"),
        (false, true) => tr!("Attach PDFs or text files"),
        (false, false) => tr!("Attach text files"),
    }
}
