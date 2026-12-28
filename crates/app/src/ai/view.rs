//! What a page is told of a chat: only the messages that moved, so a reply that streams stays small.

use super::chats::Surface;
use crate::{pictures, Core};
use ajar_core::ai::chat::{completed_label, failed_count, running_call, ChatMessage, Segment, Session, State, UseState};
use ajar_core::ai::live::Live;
use ajar_core::ai::{attachments, choices, references, Role};
use ajar_core::settings::Key;
use ajar_core::tr;
use serde_json::{json, Value};
use std::hash::{DefaultHasher, Hash, Hasher};
use uuid::Uuid;

/// What one page was told last.
#[derive(Default)]
pub struct Told {
    session: Option<Uuid>,
    seen: Vec<(Uuid, u64)>,
    rest: Value,
}

/// Whatever changes how a message is drawn, without drawing it.
fn mark(m: &ChatMessage) -> u64 {
    let mut h = DefaultHasher::new();
    (m.text.len(), m.state.raw(), m.images.len(), m.documents.len()).hash(&mut h);
    for s in &m.searches {
        (s.is_complete, &s.query).hash(&mut h);
    }
    for u in &m.uses {
        (&u.call_id, u.state == UseState::Running, u.state == UseState::Failed).hash(&mut h);
    }
    for t in &m.thoughts {
        (t.text.len(), t.duration.is_some()).hash(&mut h);
    }
    h.finish()
}

fn segment(message: &ChatMessage, segment: Segment, arriving: bool) -> Value {
    match segment {
        Segment::Text(text) => json!({ "t": "text", "text": choices::split(&text).0, "arriving": arriving }),
        Segment::Search(s) => json!({ "t": "search", "query": s.query, "done": s.is_complete }),
        Segment::Thought(thought) => {
            let thinks = message.state == State::Streaming && thought.duration.is_none();
            let title = match thought.duration {
                _ if thinks => tr!("Thinking…"),
                None => tr!("Thoughts"),
                Some(seconds) => tr!("Thought for %@", tr!("%@s", (seconds.round().max(1.0) as u64).to_string())),
            };
            json!({ "t": "thought", "text": thought.text.trim(), "title": title, "thinks": thinks })
        }
        Segment::Tools(uses) => {
            let state = |s: UseState| match s {
                UseState::Running => "running",
                UseState::Completed => "completed",
                UseState::Failed => "failed",
            };
            let running = running_call(&uses).and_then(|r| uses.iter().position(|u| u.call_id == r.call_id));
            let all: Vec<_> = uses.iter().map(|u| json!({ "id": u.call_id, "label": u.label(), "state": state(u.state) })).collect();
            json!({ "t": "tools", "uses": all, "running": running, "title": completed_label(&uses), "failed": failed_count(&uses) > 0 })
        }
    }
}
fn message(m: &ChatMessage) -> Value {
    let documents: Vec<_> = m.documents.iter().map(|d| json!({ "name": d.name, "symbol": document_symbol(&d.mime) })).collect();
    let mut view = json!({
        "id": m.id, "mine": m.role == Role::User, "at": m.sent_at, "state": m.state.raw(), "images": m.images.len(), "documents": documents,
    });
    if m.role == Role::User {
        view["text"] = json!(m.text);
        return view;
    }
    let segments = m.segments();
    let count = segments.len();
    view["segments"] = segments.into_iter().enumerate().map(|(i, s)| segment(m, s, m.is_arriving(i, count))).collect();
    // A half-written link is no source yet.
    if m.state != State::Streaming {
        let (text, options) = choices::split(&m.text);
        let sources = references::extract(&text).into_iter().map(|r| {
            let host = references::short_host(&r.url).filter(|h| *h != r.title);
            json!({ "title": r.title, "host": host, "url": r.url, "key": references::key(&r.url) })
        });
        view["sources"] = sources.collect();
        view["choices"] = json!(options);
    }
    view
}
pub fn document_symbol(mime: &str) -> &'static str {
    if mime == attachments::PDF { "doc.richtext" } else { "doc.plaintext" }
}

/// The only addresses a reply may send anyone to.
fn opens(url: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|start| url.get(..start.len()).is_some_and(|s| s.eq_ignore_ascii_case(start)))
}

impl Told {
    pub fn forget(&mut self) {
        *self = Self::default();
    }
    /// What the page doesn't know yet. None when it knows it all.
    pub fn news(&mut self, on: &str, session: &Session, live: Option<&Live>, more: Value) -> Option<Value> {
        let is_new = self.session != Some(session.id);
        if is_new {
            self.session = Some(session.id);
            self.seen.clear();
        }
        let now: Vec<_> = session.messages.iter().map(|m| (m.id, mark(m))).collect();
        let mut rest = more;
        rest["streaming"] = json!(live.is_some_and(|l| l.is_streaming));
        rest["status"] = json!(live.filter(|l| l.is_thinking).map(|_| tr!("Thinking…")));
        rest["tokens"] = json!(live.and_then(Live::usage).and_then(|u| u.total_tokens()));
        if !is_new && self.seen == now && self.rest == rest {
            return None;
        }
        let changed: Vec<_> = session.messages.iter().zip(&now).filter(|(_, n)| !self.seen.contains(n)).map(|(m, _)| message(m)).collect();
        let ids: Vec<_> = now.iter().map(|n| n.0).collect();
        self.seen = now;
        self.rest = rest.clone();
        rest["on"] = json!(on);
        rest["session"] = json!(session.id);
        rest["ids"] = json!(ids);
        rest["changed"] = json!(changed);
        Some(rest)
    }
}

impl Core {
    /// How the chats of a surface are drawn, whatever is in them.
    pub(crate) fn transcript_look(&self, surface: Surface) -> Value {
        let is_window = surface == Surface::Window;
        json!({
            "expands": self.defaults.bool(Key::AiExpandsReasoning),
            "regenerates": is_window,
            // The window has its own row for them, over the composer.
            "chooses": !is_window && self.defaults.bool(Key::AiChoices),
        })
    }
    fn message(&self, id: Uuid) -> Option<&ChatMessage> {
        let chats = [self.ai.chat(Surface::Quick), self.ai.chat(Surface::Window)].map(|l| &l.session);
        let all = chats.into_iter().chain(self.ai.preview.as_ref());
        all.flat_map(|s| &s.messages).find(|m| m.id == id)
    }
    /// The PNG behind `<message>/<place>` in a chat that is shown.
    pub(crate) fn chat_picture(&self, at: &str, pixels: u32) -> Option<Vec<u8>> {
        let (id, place) = at.split_once('/')?;
        let image = self.message(id.parse().ok()?)?.images.get(place.parse::<usize>().ok()?)?;
        pictures::bounded(&image.data, pixels)
    }

    /// What can be done with a message on every surface.
    pub(crate) fn chat_intent(&mut self, window: &str, command: &str, args: &Value) -> Option<Value> {
        let surface = if window == "chat" { Surface::Window } else { Surface::Quick };
        match command {
            "copy" => {
                let m = self.message(args["id"].as_str()?.parse().ok()?)?;
                let text = if m.role == Role::User { m.text.clone() } else { choices::split(&m.text).0 };
                self.act(move |p| p.copy_text(&text));
            }
            "copyText" => {
                let text = args["text"].as_str()?.to_owned();
                self.act(move |p| p.copy_text(&text));
            }
            "regenerate" => self.regenerate_chat(surface),
            "choose" => {
                let text = args["text"].as_str()?;
                self.send_chat(surface, text);
            }
            "open" => {
                let url = args["url"].as_str().filter(|u| opens(u))?.to_owned();
                self.act(move |p| p.open(&url));
            }
            "configure" => self.show_ai_settings(),
            "paste" => self.paste_into_chat(surface),
            _ if surface == Surface::Window => return self.chat_window_intent(command, args),
            _ => return None,
        }
        Some(Value::Null)
    }
}
