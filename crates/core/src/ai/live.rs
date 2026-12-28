//! Chats being written: what each one shows while its reply arrives, and which surface holds which chat.

use super::attachments::{self, Kind};
use super::chat::*;
use super::history::History;
use super::policy::{resumes, NewChatAfter, OpensTo};
use super::presets::Preset;
use super::{admits, Document, Event, Image, Request, Role, Selection, ToolScope, Usage};
use super::{MAX_ATTACHMENTS, MAX_INLINED_TEXT_BYTES};
use crate::brand;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

/// Why the composer would not take another file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    Count,
    Size,
    TextTooLong,
    Undecodable,
    Unreadable,
    Unsupported(String),
    Images,
    Documents,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::Count => tr!("%@ attachments is all one message can carry.", MAX_ATTACHMENTS.to_string()),
            Self::Size => tr!("This file is too large to attach."),
            Self::TextTooLong => {
                let limit = MAX_INLINED_TEXT_BYTES / 1_024;
                tr!("That text file is too big to attach — %@ KB is the limit.", limit.to_string())
            }
            Self::Undecodable => tr!("That file isn't text %@ can read.", brand!()),
            Self::Unreadable => tr!("That file could not be read."),
            Self::Unsupported(ext) => tr!("Can't attach .%@ files — only images, PDFs and text.", ext),
            Self::Images => tr!("This model can't read images. Switch model to attach one."),
            Self::Documents => tr!("This model can't read PDFs. Switch model or paste the text."),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Payload {
    Image(Image),
    Document(Document),
}

/// A staged file with the name and picture its chip shows; neither ever goes out.
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    pub id: Uuid,
    pub payload: Payload,
    pub name: String,
    /// A small picture, as a data URL.
    pub preview: Option<String>,
}

impl Attachment {
    pub fn new(payload: Payload, name: &str) -> Self {
        Self { id: Uuid::new_v4(), payload, name: name.into(), preview: None }
    }
    pub fn size(&self) -> usize {
        match &self.payload {
            Payload::Image(image) => image.data.len(),
            Payload::Document(document) => document.data.len(),
        }
    }
    pub fn kind(&self) -> Kind {
        match &self.payload {
            Payload::Image(_) => Kind::Image,
            Payload::Document(d) if d.mime == attachments::PDF => Kind::Pdf,
            Payload::Document(_) => Kind::Text,
        }
    }
}

/// How the next reply is asked for.
#[derive(Clone, Debug)]
pub struct Asking {
    pub model: Option<Selection>,
    pub web_search: bool,
    pub instructions: Option<String>,
    pub budget: usize,
    pub tool_scope: Option<String>,
}

impl Default for Asking {
    fn default() -> Self {
        Self { model: None, web_search: false, instructions: None, budget: TEXT_BUDGET, tool_scope: None }
    }
}

pub struct Live {
    pub session: Session,
    pub is_streaming: bool,
    pub is_thinking: bool,
    pub notice: Option<String>,
    /// Files for the next message; they go out with whatever is typed next.
    pub staged: Vec<Attachment>,
    /// The window's unsent text; Quick AI's lives in the palette's own field.
    pub draft: String,
    pub tool_scope: ToolScope,
    /// Moves on whenever the staged files are used or dropped, so a late read knows it is late.
    pub staging: u64,
    /// Which reply is the current one; events of an earlier one are ignored.
    pub generation: u64,
    thinking_since: Option<f64>,
}

impl Live {
    pub fn new(now: f64) -> Self {
        Self {
            session: Session::new(now),
            is_streaming: false,
            is_thinking: false,
            notice: None,
            staged: vec![],
            draft: String::new(),
            tool_scope: ToolScope::default(),
            staging: 0,
            generation: 0,
            thinking_since: None,
        }
    }
    pub fn images(&self) -> Vec<Image> {
        let image = |a: &Attachment| if let Payload::Image(i) = &a.payload { Some(i.clone()) } else { None };
        self.staged.iter().filter_map(image).collect()
    }
    pub fn documents(&self) -> Vec<Document> {
        let document = |a: &Attachment| if let Payload::Document(d) = &a.payload { Some(d.clone()) } else { None };
        self.staged.iter().filter_map(document).collect()
    }
    /// The request to run, or nothing when there is nothing to say or a reply is still arriving.
    pub fn send(&mut self, input: &str, asking: Asking, history: &mut History, now: f64) -> Option<Request> {
        let text = input.trim();
        if self.is_streaming || (text.is_empty() && self.staged.is_empty()) {
            return None;
        }
        self.session.append(ChatMessage {
            images: self.images(),
            documents: self.documents(),
            tool_scope: asking.tool_scope.clone(),
            ..ChatMessage::new(Role::User, text, now)
        });
        self.clear_staged();
        Some(self.start(asking, history, now))
    }
    /// Asks again for the last reply; its question and files go out as they first did.
    pub fn regenerate(&mut self, asking: Asking, history: &mut History, now: f64) -> Option<Request> {
        let starts = !self.is_streaming && self.session.drop_trailing_reply();
        starts.then(|| self.start(asking, history, now))
    }
    fn start(&mut self, asking: Asking, history: &mut History, now: f64) -> Request {
        self.notice = None;
        if asking.model.is_some() {
            self.session.model = asking.model;
        }
        let request = Request {
            conversation: Some(self.session.id),
            instructions: asking.instructions,
            web_search: asking.web_search,
            ..Request::new(self.session.request_messages(asking.budget))
        };
        self.session.append(ChatMessage { state: State::Streaming, ..ChatMessage::new(Role::Assistant, "", now) });
        if let Some(preset) = &mut self.session.preset {
            preset.tool_scope = self.tool_scope.clone();
        }
        self.is_streaming = true;
        self.is_thinking = false;
        self.thinking_since = None;
        self.generation += 1;
        history.save(&self.session);
        request
    }
    /// A saved chat records its new route at once, a new one with its first message.
    pub fn set_model(&mut self, model: Selection, history: &mut History) {
        history.set_model(self.session.id, &model);
        self.session.model = Some(model);
    }
    /// Only an empty chat takes one; none hands it back to the default model and every tool.
    pub fn use_preset(&mut self, preset: Option<&Preset>) -> bool {
        if !self.session.messages.is_empty() || self.is_streaming {
            return false;
        }
        self.session.preset = preset.map(Preset::stamp);
        self.session.model = preset.and_then(|p| p.model.clone());
        self.tool_scope = preset.map(|p| p.tool_scope.clone()).unwrap_or_default();
        true
    }
    /// An empty chat follows its preset's changes; a started one keeps what it began with.
    pub fn follow_preset(&mut self, id: Uuid, to: Option<&Preset>) {
        if self.session.preset.as_ref().is_some_and(|p| p.preset == id) {
            self.use_preset(to);
        }
    }
    /// The same file twice is taken twice: pasting it again means it was wanted again.
    pub fn attach(&mut self, attachment: Attachment) -> Result<(), Refusal> {
        if self.staged.len() >= MAX_ATTACHMENTS {
            return Err(Refusal::Count);
        }
        if !admits(&self.images(), &self.documents(), attachment.size()) {
            return Err(Refusal::Size);
        }
        self.staged.push(attachment);
        Ok(())
    }
    pub fn clear_staged(&mut self) {
        self.staged = vec![];
        self.staging += 1;
    }
    pub fn cancel(&mut self, history: &mut History, now: f64) {
        self.generation += 1;
        if self.is_streaming {
            self.finish(State::Failed, tr!("Cancelled"), history, now);
        }
    }
    pub fn start_new(&mut self, history: &mut History, now: f64) {
        self.cancel(history, now);
        self.clear(now);
    }
    /// A preset's tools belong to its chat, so the plain one after it starts with every server on.
    fn clear(&mut self, now: f64) {
        if self.session.preset.is_some() {
            self.tool_scope = ToolScope::default();
        }
        self.session = Session::new(now);
        self.notice = None;
        self.clear_staged();
    }
    /// Staged files belong to the chat they were picked in; leaving it drops them.
    pub fn open(&mut self, id: Uuid, history: &mut History, now: f64) -> bool {
        if self.holds(id) {
            return true;
        }
        let Some(loaded) = history.session(id) else { return false };
        self.cancel(history, now);
        match &loaded.preset {
            Some(preset) => self.tool_scope = preset.tool_scope.clone(),
            None if self.session.preset.is_some() => self.tool_scope = ToolScope::default(),
            None => {}
        }
        self.session = loaded;
        self.notice = None;
        self.clear_staged();
        true
    }
    pub fn delete(&mut self, id: Uuid, history: &mut History, now: f64) {
        if self.session.id == id {
            self.cancel(history, now);
            self.clear(now);
        }
        history.remove(id);
    }
    pub fn holds(&self, id: Uuid) -> bool {
        self.session.id == id && !self.session.messages.is_empty()
    }
    /// The latest reply's report, so a reopened chat still knows what its last turn cost.
    pub fn usage(&self) -> Option<&Usage> {
        self.session.messages.iter().rev().filter(|m| m.role == Role::Assistant).find_map(|m| m.usage.as_ref())
    }
    pub fn last_reply(&self) -> Option<&str> {
        let is_reply = |m: &&ChatMessage| m.role == Role::Assistant && !m.text.is_empty();
        self.session.messages.iter().rfind(is_reply).map(|m| m.text.as_str())
    }

    /// Takes one event of the current reply; true once it has ended whole.
    pub fn receive(&mut self, event: Event, history: &mut History, now: f64) -> bool {
        if !self.is_streaming {
            return false;
        }
        let Some(message) = self.session.messages.last_mut().filter(|m| m.role == Role::Assistant) else {
            return false;
        };
        let offset = |m: &ChatMessage| m.text.chars().count();
        match event {
            Event::Text(text) => {
                self.is_thinking = false;
                // Text after a search means the search is over, whether or not the route says so.
                message.searches.iter_mut().for_each(|s| s.is_complete = true);
                close_thought(message, &mut self.thinking_since, now);
                message.text += &text;
            }
            Event::Thinking => self.is_thinking = true,
            Event::Reasoning(text) => {
                self.is_thinking = true;
                let at = offset(message);
                match message.thoughts.last_mut().filter(|t| t.offset == at && t.duration.is_none()) {
                    Some(open) => open.text += &text,
                    // What separates blocks on the wire is not text a stretch should begin with.
                    None => {
                        let opening = text.trim_start();
                        if !opening.is_empty() {
                            self.thinking_since = Some(now);
                            message.thoughts.push(Thought { text: opening.into(), offset: at, duration: None });
                        }
                    }
                }
            }
            Event::Searching(query) => {
                self.is_thinking = false;
                let (offset, sequence) = (offset(message), message.next_sequence());
                message.searches.push(Search { query, is_complete: false, offset, sequence });
            }
            Event::Searched(query) => {
                if let Some(search) = message.searches.iter_mut().rfind(|s| !s.is_complete) {
                    search.query = search.query.take().or(query);
                }
                message.searches.iter_mut().for_each(|s| s.is_complete = true);
            }
            Event::Call { id, origin, title } => {
                self.is_thinking = false;
                let (offset, sequence) = (offset(message), message.next_sequence());
                message.uses.push(ToolUse {
                    call_id: id,
                    origin,
                    title,
                    state: UseState::Running,
                    offset,
                    sequence,
                });
            }
            Event::Result { id, is_error } => {
                if let Some(call) = message.uses.iter_mut().rfind(|u| u.call_id == id) {
                    call.state = if is_error { UseState::Failed } else { UseState::Completed };
                }
            }
            Event::Usage(usage) => message.usage = Some(usage),
            Event::CallRequested(_) | Event::ResponseOutput(_) => {}
            Event::Finished => {
                self.finish(State::Complete, tr!("No response"), history, now);
                return true;
            }
        }
        false
    }
    /// The stream is over; without an end of its own that is a failure, and so is any trouble.
    pub fn ended(&mut self, trouble: Option<String>, history: &mut History, now: f64) {
        if self.is_streaming {
            let said = trouble.unwrap_or_else(|| tr!("The response ended unexpectedly."));
            self.finish(State::Failed, said, history, now);
        }
    }
    fn finish(&mut self, state: State, fallback: String, history: &mut History, now: f64) {
        self.is_streaming = false;
        self.is_thinking = false;
        let Some(message) = self.session.messages.last_mut().filter(|m| m.role == Role::Assistant) else { return };
        if message.text.is_empty() {
            message.text = fallback;
        } else if state == State::Failed {
            message.text += &format!("\n\n{fallback}");
        }
        message.state = state;
        close_thought(message, &mut self.thinking_since, now);
        message.searches.iter_mut().for_each(|s| s.is_complete = true);
        // A call still running when the turn ends never reported back, whatever ended the turn.
        message.uses.iter_mut().filter(|u| u.state == UseState::Running).for_each(|u| u.state = UseState::Failed);
        self.session.updated_at = self.session.updated_at.max(now);
        history.save(&self.session);
    }
}

fn close_thought(message: &mut ChatMessage, since: &mut Option<f64>, now: f64) {
    if let Some(open) = message.thoughts.last_mut().filter(|t| t.duration.is_none()) {
        open.duration = since.take().map(|since| (now - since).max(0.0));
    }
}

/// Which chat each surface shows. A chat is live in one place, and leaving it never cancels it.
pub struct Surfaces {
    all: BTreeMap<u64, Live>,
    next: u64,
    pub quick: u64,
    pub window: u64,
}

impl Surfaces {
    pub fn new(now: f64) -> Self {
        let all = BTreeMap::from([(1, Live::new(now)), (2, Live::new(now))]);
        Self { all, next: 3, quick: 1, window: 2 }
    }
    pub fn get(&self, key: u64) -> Option<&Live> {
        self.all.get(&key)
    }
    pub fn get_mut(&mut self, key: u64) -> Option<&mut Live> {
        self.all.get_mut(&key)
    }
    pub fn quick(&mut self) -> &mut Live {
        self.all.get_mut(&self.quick).expect("Quick AI always has a chat")
    }
    pub fn window(&mut self) -> &mut Live {
        self.all.get_mut(&self.window).expect("the window always has a chat")
    }
    pub fn window_ref(&self) -> &Live {
        &self.all[&self.window]
    }
    pub fn quick_ref(&self) -> &Live {
        &self.all[&self.quick]
    }
    fn make(&mut self, live: Live) -> u64 {
        self.next += 1;
        self.all.insert(self.next, live);
        self.next
    }
    /// A chat left mid-reply lives on until its reply has ended and been saved.
    pub fn tidy(&mut self) {
        let shown = [self.quick, self.window];
        self.all.retain(|key, live| shown.contains(key) || live.is_streaming);
    }
    pub fn answering(&self) -> HashSet<Uuid> {
        self.all.values().filter(|l| l.is_streaming).map(|l| l.session.id).collect()
    }
    /// Whoever holds a chat now, so a second surface never edits the same transcript.
    pub fn holder(&self, id: Uuid) -> Option<u64> {
        self.all.iter().find(|(_, live)| live.holds(id)).map(|(key, _)| *key)
    }
    /// A chat was changed or removed by another PC, so whoever holds it takes what is stored now.
    pub fn reload(&mut self, id: Uuid, history: &mut History, now: f64) {
        for live in self.all.values_mut().filter(|l| l.holds(id) && !l.is_streaming) {
            match history.session(id) {
                Some(session) => live.session = session,
                None => live.clear(now),
            }
        }
    }
    pub fn all(&mut self) -> impl Iterator<Item = &mut Live> {
        self.all.values_mut()
    }

    pub fn open_in_window(&mut self, id: Uuid, history: &mut History, now: f64) -> bool {
        let next = match self.holder(id) {
            Some(key) if key == self.window => return true,
            Some(key) => {
                if key == self.quick {
                    self.quick = self.make(Live::new(now));
                }
                key
            }
            None => {
                let mut live = Live::new(now);
                if !live.open(id, history, now) {
                    return false;
                }
                self.make(live)
            }
        };
        self.window = next;
        self.tidy();
        true
    }
    /// An empty chat is already new, so it only drops a preset picked in it; staged files stay.
    pub fn new_window_chat(&mut self, now: f64) {
        if self.window().session.messages.is_empty() {
            if self.window().session.preset.is_some() {
                self.window().use_preset(None);
            }
            return;
        }
        self.window = self.make(Live::new(now));
        self.tidy();
    }
    pub fn apply_open_policy(&mut self, opens: OpensTo, after: NewChatAfter, history: &mut History, now: f64) {
        let window = self.window_ref();
        let has_transcript = !window.session.messages.is_empty();
        let is_busy = window.is_streaming || !window.draft.is_empty() || !window.staged.is_empty();
        if is_busy || (!has_transcript && window.session.preset.is_some()) {
            return;
        }
        let recent = history.conversations.first().map(|c| (c.id, c.updated_at));
        let last = if has_transcript { Some(window.session.updated_at) } else { recent.map(|r| r.1) };
        if !resumes(opens, after, last, now) {
            self.new_window_chat(now);
        } else if let Some((id, _)) = recent.filter(|(id, _)| !has_transcript && !self.quick_ref().holds(*id)) {
            self.open_in_window(id, history, now);
        }
    }
    /// Quick AI's chat moves over whole, its reply and staged files included.
    pub fn continue_in_window(&mut self, draft: &str, now: f64) -> bool {
        let quick = self.quick_ref();
        if quick.session.messages.is_empty() && quick.staged.is_empty() {
            // Nothing moves, so the line joins the window's own unsent text rather than replace it.
            let window = self.window();
            if !draft.is_empty() {
                window.draft =
                    if window.draft.is_empty() { draft.into() } else { format!("{}\n{draft}", window.draft) };
            }
            return false;
        }
        self.window = self.quick;
        self.quick = self.make(Live::new(now));
        self.tidy();
        if !draft.is_empty() {
            self.window().draft = draft.into();
        }
        true
    }
    /// Refused while another surface has it: two writers would each save over the other.
    pub fn open_in_quick(&mut self, id: Uuid, history: &mut History, now: f64) -> bool {
        match self.holder(id) {
            Some(key) => key == self.quick,
            None => self.quick().open(id, history, now),
        }
    }
    pub fn follow_preset(&mut self, id: Uuid, to: Option<&Preset>) {
        self.all().for_each(|live| live.follow_preset(id, to));
    }
    pub fn delete(&mut self, id: Uuid, history: &mut History, now: f64) {
        let key = self.holder(id).unwrap_or(self.window);
        self.all.get_mut(&key).unwrap().delete(id, history, now);
        self.tidy();
    }
    /// Every doomed reply is cancelled before the clear: a cancel saves, which would bring it back.
    pub fn delete_all(&mut self, history: &mut History, now: f64) {
        let is_doomed = |live: &Live, history: &History| !history.get(live.session.id).is_some_and(|c| c.is_pinned);
        let doomed: Vec<u64> = self.all.iter().filter(|(_, l)| is_doomed(l, history)).map(|(key, _)| *key).collect();
        for key in &doomed {
            self.all.get_mut(key).unwrap().cancel(history, now);
        }
        history.clear();
        for key in &doomed {
            self.all.get_mut(key).unwrap().start_new(history, now);
        }
        self.tidy();
    }
    /// Off, or quitting: every reply stops and saves, and both surfaces start over.
    pub fn reset(&mut self, history: &mut History, now: f64) {
        for live in self.all.values_mut() {
            live.start_new(history, now);
        }
        self.tidy();
    }
}
