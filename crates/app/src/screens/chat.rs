//! Quick AI, whose search field is where one writes, and the chats of before.

use super::Screen;
use crate::ai::chats::Surface;
use crate::calculator::date_bucket;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, HeaderButton, Row, Section};
use crate::Core;
use ajar_core::ai::attachments::Kind;
use ajar_core::ai::chat::Conversation;
use ajar_core::ai::live::Attachment;
use ajar_core::ai::Role;
use ajar_core::launcher::Icon;
use ajar_core::mcp::address;
use ajar_core::palette::{PaletteMode, Shortcut};
use ajar_core::tr;
use serde_json::{json, Value};
use uuid::Uuid;

pub const ATTACHMENTS: &str = "attachments";
const MODEL: &str = "model";
const REASONING: &str = "reasoning";

pub fn attachment_symbol(a: &Attachment) -> &'static str {
    match a.kind() {
        Kind::Image => "photo",
        Kind::Pdf => "doc.richtext",
        Kind::Text => "doc.plaintext",
    }
}

impl Core {
    /// What an empty chat says of itself: why it can't answer, or that it can.
    pub(crate) fn empty_chat(&self, surface: Surface) -> Value {
        let chat = self.ai.chat(surface);
        let trouble = chat.notice.clone().or_else(|| self.engine(self.ai.model(chat).as_ref()).err());
        json!({ "message": trouble })
    }
    pub(crate) fn can_regenerate(&self, surface: Surface) -> bool {
        let chat = self.ai.chat(surface);
        !chat.is_streaming && chat.session.messages.last().is_some_and(|m| m.role == Role::Assistant)
    }
    /// The server a line is addressed to, shown while it is typed.
    pub(crate) fn addressed(&self, line: &str) -> Option<String> {
        address(line, &self.mcp_slugs()).0.map(|slug| format!("@{slug}"))
    }
    fn loading_models() -> MenuItem {
        MenuItem::new(tr!("Loading models…"), "", |_| {}).enabled(false)
    }
    /// Every model there is, and the row to light.
    pub(crate) fn model_menu(&self, surface: Surface) -> (Menu, usize) {
        let chosen = self.ai.model(self.ai.chat(surface));
        let mut items = vec![];
        if self.ai.is_loading_models() {
            items.push(Self::loading_models());
        }
        let mut light = 0;
        for group in self.ai.model_groups() {
            for (i, option) in group.options.into_iter().enumerate() {
                let is_chosen = chosen.as_ref().is_some_and(|c| c.source == option.selection.source && c.model == option.selection.model);
                if is_chosen {
                    light = items.len();
                }
                let (title, icon) = (option.title.clone(), option.icon.clone());
                let mut item = MenuItem::new(title, "", move |c| c.select_model(surface, &option)).icon(Some(icon));
                if surface == Surface::Window {
                    item = item.checked(is_chosen);
                }
                items.push(if i == 0 { item.titled_section(&group.title) } else { item });
            }
        }
        if items.is_empty() {
            let title = if surface == Surface::Window { tr!("Configure AI…") } else { tr!("Configure AI") };
            items.push(MenuItem::new(title, "slider.horizontal.3", Core::show_ai_settings));
        }
        (Menu { header: None, items }, light)
    }
    pub(crate) fn effort_menu(&self, surface: Surface) -> (Menu, usize) {
        let model = self.ai.model(self.ai.chat(surface));
        let chosen = model.as_ref().and_then(|m| m.effort.clone());
        let efforts = self.ai.efforts(model.as_ref());
        let light = efforts.iter().position(|e| Some(&e.id) == chosen.as_ref());
        let items = efforts.into_iter().map(|e| {
            let is_chosen = Some(&e.id) == chosen.as_ref();
            MenuItem::new(e.title(), "", move |c| c.select_effort(surface, &e.id)).checked(is_chosen)
        });
        (Menu { header: None, items: items.collect() }, light.unwrap_or(0))
    }
    fn attachment_menu(&self) -> Menu {
        let staged = &self.ai.chat(Surface::Quick).staged;
        let mut items: Vec<_> = staged.iter().map(|a| {
            let id = a.id;
            let picture = a.preview.as_ref().map(|css| Icon::Preview { url: css.clone() });
            MenuItem::new(&a.name, attachment_symbol(a), move |c| c.remove_attachment(Surface::Quick, id)).icon(picture).detail("✕")
        }).collect();
        if items.len() > 1 {
            items.push(MenuItem::new(tr!("Remove All"), "xmark.circle", |c| c.ai.chat_mut(Surface::Quick).clear_staged()).section());
        }
        Menu::new(tr!("Attached"), items)
    }
    fn new_quick_chat(&mut self) {
        self.start_chat(Surface::Quick);
        self.palette.replace(PaletteMode::Ai);
    }
    pub(crate) fn show_chat_history(&mut self) {
        self.palette.push(PaletteMode::AiHistory);
    }
}

pub struct QuickAi;

impl Screen for QuickAi {
    fn rows(&self, _: &Core) -> usize {
        1
    }
    fn body(&self, c: &Core) -> Body {
        let chat = c.ai.chat(Surface::Quick);
        let is_empty = chat.session.messages.is_empty();
        let newest = chat.staged.last().map(attachment_symbol);
        let names: Vec<_> = chat.staged.iter().map(|a| a.name.as_str()).collect();
        let data = json!({
            "empty": is_empty.then(|| c.empty_chat(Surface::Quick)),
            "server": c.addressed(c.palette.query()),
            "attached": newest.map(|symbol| json!({ "symbol": symbol, "more": names.len() - 1, "names": names.join("\n") })),
        });
        Body::Page { page: "chat".into(), data }
    }
    fn primary(&self, c: &Core, _: usize) -> Option<String> {
        Some(if c.ai.chat(Surface::Quick).is_streaming { tr!("Stop") } else { tr!("Send") })
    }
    fn activate(&self, c: &mut Core, _: usize) {
        if c.ai.chat(Surface::Quick).is_streaming {
            return c.stop_response(Surface::Quick);
        }
        let line = c.palette.query().to_owned();
        if c.send_chat(Surface::Quick, &line) {
            c.palette.rewrite_query("");
        }
    }
    fn header_buttons(&self, c: &Core) -> Vec<HeaderButton> {
        let model = c.ai.model(c.ai.chat(Surface::Quick));
        let mut all = vec![HeaderButton {
            id: MODEL,
            title: c.ai.model_title(model.as_ref()),
            icon: Some(c.ai.model_icon(model.as_ref())),
            help: tr!("Switch AI model  Ctrl P"),
            open: c.header_is_open(MODEL),
        }];
        if !c.ai.efforts(model.as_ref()).is_empty() {
            all.push(HeaderButton {
                id: REASONING,
                title: c.ai.effort_title(model.as_ref()),
                icon: Some(Icon::symbol("brain")),
                help: tr!("Change reasoning effort"),
                open: c.header_is_open(REASONING),
            });
        }
        all
    }
    fn header_menu(&self, c: &Core, id: &str) -> Option<(Menu, usize)> {
        match id {
            MODEL => Some(c.model_menu(Surface::Quick)),
            REASONING => Some(c.effort_menu(Surface::Quick)),
            ATTACHMENTS if !c.ai.chat(Surface::Quick).staged.is_empty() => Some((c.attachment_menu(), 0)),
            _ => None,
        }
    }
    fn perform(&self, c: &mut Core, s: Shortcut, _: usize) -> bool {
        let chat = c.ai.chat(Surface::Quick);
        match s {
            Shortcut::ContinueInChat => c.continue_in_window(),
            Shortcut::NewItem => c.new_quick_chat(),
            Shortcut::Restart if c.can_regenerate(Surface::Quick) => c.regenerate_chat(Surface::Quick),
            Shortcut::CopyFile if chat.last_reply().is_some() => c.copy_last_response(Surface::Quick),
            Shortcut::QuickLook => c.show_chat_history(),
            Shortcut::Pin if chat.is_streaming => c.stop_response(Surface::Quick),
            Shortcut::Settings => c.show_ai_settings(),
            _ => return false,
        }
        true
    }
    fn actions(&self, c: &Core, _: usize) -> Option<Menu> {
        let chat = c.ai.chat(Surface::Quick);
        let mut items = vec![];
        if chat.is_streaming {
            items.push(MenuItem::new(tr!("Stop Response"), "stop.fill", |c| c.stop_response(Surface::Quick)).key(Shortcut::Pin));
        }
        let onward = if chat.session.messages.is_empty() { tr!("Open AI Chat") } else { tr!("Continue in AI Chat") };
        items.push(MenuItem::new(onward, "bubble.left.and.bubble.right", Core::continue_in_window).key(Shortcut::ContinueInChat));
        items.push(MenuItem::new(tr!("New Chat"), "plus.bubble", Core::new_quick_chat).key(Shortcut::NewItem));
        if c.can_regenerate(Surface::Quick) {
            let again = |c: &mut Core| c.regenerate_chat(Surface::Quick);
            items.push(MenuItem::new(tr!("Regenerate Response"), "arrow.clockwise", again).key(Shortcut::Restart));
        }
        let has_reply = chat.last_reply().is_some();
        if has_reply {
            let copy = |c: &mut Core| c.copy_last_response(Surface::Quick);
            items.push(MenuItem::new(tr!("Copy Last Response"), "doc.on.doc", copy).key(Shortcut::CopyFile).section());
        }
        if !chat.staged.is_empty() {
            let clear = MenuItem::new(tr!("Remove Attachments"), "paperclip", |c| c.ai.chat_mut(Surface::Quick).clear_staged());
            items.push(if has_reply { clear } else { clear.section() });
        }
        items.push(MenuItem::new(tr!("Chat History"), "clock.arrow.circlepath", Core::show_chat_history).key(Shortcut::QuickLook).section());
        items.push(MenuItem::new(tr!("AI Settings"), "slider.horizontal.3", Core::show_ai_settings).key(Shortcut::Settings));
        Some(Menu::new(c.ai.title(chat), items))
    }
}

pub struct History;

fn found(c: &Core) -> Vec<Conversation> {
    c.ai.history.search(c.palette.query())
}
impl History {
    pub fn at(c: &Core, i: usize) -> Option<Uuid> {
        found(c).get(i).map(|chat| chat.id)
    }
}
impl Screen for History {
    fn rows(&self, c: &Core) -> usize {
        found(c).len()
    }
    fn body(&self, c: &Core) -> Body {
        let now = c.now();
        let mut sections: Vec<Section> = vec![];
        for chat in found(c) {
            let title = date_bucket(&c.calc.calendar, chat.updated_at, now);
            let row = Row {
                id: chat.id.to_string(),
                icon: Some(Icon::symbol("bubble.left")),
                title: chat.display_title().into(),
                subtitle: Some(chat.preview).filter(|p| !p.is_empty()),
                at: Some(chat.updated_at),
                style: Some("chat"),
                ..Default::default()
            };
            match sections.last_mut() {
                Some(s) if s.title.as_ref() == Some(&title) => s.rows.push(row),
                _ => sections.push(Section { title: Some(title), rows: vec![row], ..Default::default() }),
            }
        }
        let empty = match &c.ai.history {
            h if !h.is_available => tr!("Chat history is unavailable"),
            h if h.conversations.is_empty() => tr!("No chats yet"),
            _ => tr!("No matching chats"),
        };
        Body::List { sections, empty: empty.into() }
    }
    fn detail(&self, c: &Core, i: usize) -> Option<Value> {
        Self::at(c, i).map(|id| json!({ "kind": "chat", "id": id }))
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Open Chat"))
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, i: usize) {
        if let Some(id) = Self::at(c, i) {
            c.open_in_quick_ai(id);
        }
    }
    fn perform(&self, c: &mut Core, s: Shortcut, i: usize) -> bool {
        match s {
            Shortcut::CommandDelete | Shortcut::Delete => {
                if let Some(id) = Self::at(c, i) {
                    c.delete_chat(id);
                }
            }
            Shortcut::DeleteAll => c.confirm_deleting_all_chats(),
            Shortcut::ContinueInChat => match Self::at(c, i) {
                Some(id) => c.open_in_chat_window(id),
                None => return false,
            },
            _ => return false,
        }
        true
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let chat = found(c).into_iter().nth(i)?;
        let id = chat.id;
        let items = vec![
            MenuItem::new(tr!("Open Chat"), "sparkles", move |c| c.open_in_quick_ai(id)).caps(&["↵"]),
            MenuItem::new(tr!("Continue in AI Chat"), "bubble.left.and.bubble.right", move |c| c.open_in_chat_window(id))
                .key(Shortcut::ContinueInChat),
            MenuItem::new(tr!("Delete Chat"), "trash", move |c| c.delete_chat(id)).key(Shortcut::Delete).section().destructive(),
            MenuItem::new(tr!("Delete All Chats"), "trash", Core::confirm_deleting_all_chats).key(Shortcut::DeleteAll).destructive(),
        ];
        Some(Menu::new(chat.display_title(), items))
    }
}

impl Core {
    /// Tells the palette of the chat it shows, whichever screen does.
    pub(crate) fn sync_quick_chat(&mut self) {
        let mode = self.palette.mode();
        if !matches!(mode, PaletteMode::Ai | PaletteMode::AiHistory) || !self.palette.is_visible() {
            if self.ai.preview.is_some() && mode != PaletteMode::AiHistory {
                self.ai.preview = None;
            }
            return;
        }
        let look = self.transcript_look(Surface::Quick);
        let news = if mode == PaletteMode::Ai {
            let ai = &mut self.ai;
            let live = ai.chats.quick_ref();
            ai.quick_told.news("quick", &live.session, Some(live), look)
        } else {
            let at = History::at(self, self.selection());
            let Some(id) = at else { return };
            let is_held = self.ai.chat(Surface::Quick).holds(id);
            if !is_held && self.ai.preview.as_ref().map(|s| s.id) != Some(id) {
                self.ai.preview = self.ai.history.session(id);
            }
            let ai = &mut self.ai;
            let live = Some(ai.chats.quick_ref()).filter(|_| is_held);
            let Some(session) = live.map(|l| &l.session).or(ai.preview.as_ref()) else { return };
            let look = json!({ "expands": look["expands"], "regenerates": false, "chooses": false });
            ai.history_told.news("history", session, live, look)
        };
        if let Some(news) = news {
            self.cx.host.emit("palette", "chat", news);
        }
    }
}
