//! One conversation: its messages, what a request carries of them, and how its parts are drawn.

use super::{attachments, bounded_attachments, choices, Document, Image, Message, Role, Selection, ToolScope, Usage};
use regex_lite::Regex;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Streaming,
    Complete,
    Failed,
}

impl State {
    pub fn raw(self) -> &'static str {
        ["streaming", "complete", "failed"][self as usize]
    }
    pub fn parse(raw: &str) -> Option<Self> {
        [Self::Streaming, Self::Complete, Self::Failed].into_iter().find(|s| s.raw() == raw)
    }
}

/// `offset` counts the characters of reply text that had arrived when the search began.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Search {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    pub is_complete: bool,
    #[serde(rename = "textOffset")]
    pub offset: usize,
    pub sequence: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UseState {
    Running,
    Completed,
    Failed,
}

/// One tool call inside a reply: live while it runs, a record of what ran once it is done.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolUse {
    #[serde(rename = "callID")]
    pub call_id: String,
    pub origin: String,
    pub title: String,
    pub state: UseState,
    #[serde(rename = "textOffset")]
    pub offset: usize,
    pub sequence: usize,
}

impl ToolUse {
    pub fn label(&self) -> String {
        let target = if self.origin.is_empty() {
            self.title.clone()
        } else {
            format!("{} · {}", self.origin, self.title)
        };
        if self.state == UseState::Running { tr!("Calling %@", target) } else { tr!("Called %@", target) }
    }
}

pub fn running_call(uses: &[ToolUse]) -> Option<&ToolUse> {
    uses.iter().rev().find(|u| u.state == UseState::Running)
}
pub fn failed_count(uses: &[ToolUse]) -> usize {
    uses.iter().filter(|u| u.state == UseState::Failed).count()
}
pub fn completed_label(uses: &[ToolUse]) -> String {
    match failed_count(uses) {
        0 => tr!("Called %@ tools", uses.len().to_string()),
        failed => tr!("Called %@ tools · %@ failed", uses.len().to_string(), failed.to_string()),
    }
}

/// One stretch of thinking: a reply may think, answer, then think again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Thought {
    pub text: String,
    #[serde(rename = "textOffset")]
    pub offset: usize,
    /// Until the answer resumed or the reply ended; none while it is still thinking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    Text(String),
    Search(Search),
    Tools(Vec<ToolUse>),
    Thought(Thought),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub id: Uuid,
    /// Only ever the user or the assistant.
    pub role: Role,
    pub text: String,
    pub state: State,
    pub sent_at: f64,
    pub images: Vec<Image>,
    /// Files sent, text ones included; those reached the model as text.
    pub documents: Vec<Document>,
    pub searches: Vec<Search>,
    pub uses: Vec<ToolUse>,
    pub thoughts: Vec<Thought>,
    /// What the route reported for this reply; the context card reads the latest one.
    pub usage: Option<Usage>,
    /// The server a question was addressed to with `@server`; the text is stored without it.
    pub tool_scope: Option<String>,
}

impl ChatMessage {
    pub fn new(role: Role, text: &str, sent_at: f64) -> Self {
        Self {
            id: Uuid::new_v4(),
            role,
            text: text.into(),
            state: State::Complete,
            sent_at,
            images: vec![],
            documents: vec![],
            searches: vec![],
            uses: vec![],
            thoughts: vec![],
            usage: None,
            tool_scope: None,
        }
    }
    /// Text still arrives only into the last of a streaming reply's segments.
    pub fn is_arriving(&self, at: usize, of: usize) -> bool {
        self.state == State::Streaming && at + 1 == of
    }
    /// The next search or call's place among the reply's: with no text between, offsets tie.
    pub fn next_sequence(&self) -> usize {
        self.searches.len() + self.uses.len()
    }
    /// The reply split around what it did, each thing where it happened.
    pub fn segments(&self) -> Vec<Segment> {
        // At one offset thinking comes first: a model thinks, then searches or calls.
        let mut stops: Vec<(usize, usize, Segment)> = vec![];
        stops.extend(self.thoughts.iter().map(|t| (t.offset, 0, Segment::Thought(t.clone()))));
        stops.extend(self.searches.iter().map(|s| (s.offset, s.sequence + 1, Segment::Search(s.clone()))));
        stops.extend(self.uses.iter().map(|u| (u.offset, u.sequence + 1, Segment::Tools(vec![u.clone()]))));
        stops.sort_by_key(|(offset, sequence, _)| (*offset, *sequence));
        let mut all: Vec<Segment> = vec![];
        let (mut rest, mut consumed) = (self.text.as_str(), 0);
        for (offset, _, segment) in stops {
            let wanted = offset.saturating_sub(consumed);
            let end = rest.char_indices().nth(wanted).map_or(rest.len(), |(at, _)| at);
            if end > 0 {
                consumed += rest[..end].chars().count();
                all.push(Segment::Text(rest[..end].into()));
                rest = &rest[end..];
            }
            match (all.last_mut(), segment) {
                (Some(Segment::Tools(run)), Segment::Tools(more)) => run.extend(more),
                (_, segment) => all.push(segment),
            }
        }
        if !rest.is_empty() {
            all.push(Segment::Text(rest.into()));
        }
        all
    }
}

/// What a started chat keeps of its preset, and the tools it last sent with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    #[serde(rename = "presetID")]
    pub preset: Uuid,
    pub name: String,
    pub symbol: String,
    pub instructions: String,
    pub tool_scope: ToolScope,
}

pub const TEXT_BUDGET: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub id: Uuid,
    pub created_at: f64,
    pub updated_at: f64,
    pub messages: Vec<ChatMessage>,
    /// The route this chat talks to, so coming back to it comes back to the same model.
    pub model: Option<Selection>,
    /// Can change only until the first message is sent.
    pub preset: Option<Stamp>,
}

fn summary(text: &str, limit: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(limit).collect()
}

impl Session {
    pub fn new(now: f64) -> Self {
        Self { id: Uuid::new_v4(), created_at: now, updated_at: now, messages: vec![], model: None, preset: None }
    }
    pub fn title(&self) -> String {
        let first = self.messages.iter().find(|m| m.role == Role::User);
        first.map_or_else(|| tr!("New Chat"), |m| summary(&m.text, 72))
    }
    pub fn preview(&self) -> String {
        self.messages.iter().rfind(|m| !m.text.is_empty()).map_or(String::new(), |m| summary(&m.text, 120))
    }
    pub fn summary(&self) -> Conversation {
        Conversation {
            id: self.id,
            title: self.title(),
            preview: self.preview(),
            created_at: self.created_at,
            updated_at: self.updated_at,
            count: self.messages.len(),
            custom_title: None,
            is_pinned: false,
            generated_title: None,
        }
    }
    /// A failed or unfinished reply never goes out again.
    pub fn history(&self) -> impl DoubleEndedIterator<Item = &ChatMessage> {
        self.messages.iter().filter(|m| m.role == Role::User || m.state == State::Complete)
    }
    pub fn history_bytes(&self) -> usize {
        self.history().map(|m| m.text.len()).sum()
    }
    /// The budget is the route's: a small local window holds far less than a cloud one.
    pub fn request_messages(&self, budget: usize) -> Vec<Message> {
        let all = self.history().map(|m| Message {
            images: m.images.clone(),
            documents: m.documents.clone(),
            ..Message::new(m.role, &m.text)
        });
        bounded_context(all.collect(), budget)
    }
    /// How many turns `request_messages` would send, counted without building them.
    pub fn sent_count(&self, budget: usize) -> usize {
        let turns: Vec<_> = self.history().map(|m| (m.role, m.text.len())).collect();
        kept(&turns, budget).map_or(turns.len(), |(from, _)| turns.len() - from)
    }
    pub fn append(&mut self, message: ChatMessage) {
        self.updated_at = self.updated_at.max(message.sent_at);
        self.messages.push(message);
    }
    pub fn replace_last(&mut self, message: ChatMessage, now: f64) {
        if let Some(last) = self.messages.last_mut() {
            *last = message;
            self.updated_at = self.updated_at.max(now);
        }
    }
    /// Regenerate's first half: only a trailing reply goes, so its question stays.
    pub fn drop_trailing_reply(&mut self) -> bool {
        let drops = self.messages.len() > 1 && self.messages.last().is_some_and(|m| m.role == Role::Assistant);
        if drops {
            self.messages.pop();
        }
        drops
    }
    pub fn transcript(&self, title: &str) -> String {
        let mut parts = vec![format!("# {title}")];
        for message in &self.messages {
            if message.text.is_empty() && message.documents.is_empty() && message.images.is_empty() {
                continue;
            }
            let is_user = message.role == Role::User;
            let mut turn = format!("**{}**", if is_user { tr!("You") } else { tr!("AI") });
            let names: Vec<String> = message
                .documents
                .iter()
                .map(|d| d.name.clone())
                .chain(message.images.iter().map(|_| tr!("Image")))
                .collect();
            if !names.is_empty() {
                turn += &format!(" _({})_", tr!("attached: %@", names.join(", ")));
            }
            // The choices drew buttons; in a pasted transcript they are only markup.
            let text = if is_user { message.text.clone() } else { choices::split(&message.text).0 };
            parts.push(format!("{turn}\n\n{text}"));
        }
        parts.join("\n\n")
    }
}

/// Where the turns that fit begin, and the newest question, which is never trimmed.
fn kept(turns: &[(Role, usize)], budget: usize) -> Option<(usize, usize)> {
    let newest = turns.iter().rposition(|(role, _)| *role == Role::User)?;
    let mut remaining = budget as i64 - turns[newest + 1..].iter().map(|(_, size)| *size as i64).sum::<i64>();
    let mut from = newest;
    while from > 0 {
        remaining -= turns[from - 1].1 as i64;
        if remaining < 0 {
            break;
        }
        from -= 1;
    }
    // The slice opens with the turn that prompted it; an orphaned reply reads as noise.
    while from < newest && turns[from].0 == Role::Assistant {
        from += 1;
    }
    Some((from, newest))
}

/// Older turns come back as text inside the budget, so a request stops growing with its chat.
pub fn bounded_context(messages: Vec<Message>, budget: usize) -> Vec<Message> {
    let turns: Vec<_> = messages.iter().map(|m| (m.role, m.text.len())).collect();
    let Some((from, newest)) = kept(&turns, budget) else { return messages };
    let bounded = |(at, message): (usize, Message)| {
        if at != newest {
            return Message::new(message.role, &message.text);
        }
        let (images, documents) = bounded_attachments(&message.images, &message.documents);
        // Put in here and not in the chat's own text: a transcript's title is its first question.
        let text = attachments::prompt(&message.text, &documents);
        let documents = documents.into_iter().filter(|d| d.mime == attachments::PDF).collect();
        Message { images, documents, ..Message::new(message.role, &text) }
    };
    messages.into_iter().enumerate().skip(from).map(bounded).collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conversation {
    pub id: Uuid,
    /// From the first question; a rename lives beside it and never writes over it.
    pub title: String,
    pub preview: String,
    pub created_at: f64,
    pub updated_at: f64,
    pub count: usize,
    pub custom_title: Option<String>,
    pub is_pinned: bool,
    /// What the chat's model named it; a rename still wins.
    pub generated_title: Option<String>,
}

impl Conversation {
    pub fn display_title(&self) -> &str {
        self.custom_title.as_deref().or(self.generated_title.as_deref()).unwrap_or(&self.title)
    }
}

/// The sidebar's order; each part keeps the newest first.
pub fn pinned_first(all: &[Conversation]) -> Vec<Conversation> {
    let (pinned, rest): (Vec<_>, Vec<_>) = all.iter().cloned().partition(|c| c.is_pinned);
    [pinned, rest].concat()
}

/// Wraps at either end; a chat with no row yet enters from the top, or the bottom going back.
pub fn adjacent(all: &[Conversation], id: Uuid, step: i64) -> Option<&Conversation> {
    match all.iter().position(|c| c.id == id) {
        None if step > 0 => all.first(),
        None => all.last(),
        Some(at) => Some(&all[(at as i64 + step).rem_euclid(all.len() as i64) as usize]).filter(|c| c.id != id),
    }
}

// ---- Titles

pub const TITLE_LENGTH: usize = 60;
/// Enough of the first exchange to name it, never a whole pasted document.
const EXCERPT: usize = 800;
pub const TITLE_INSTRUCTIONS: &str = "Name this conversation in three to six words. Reply with the title only: no \
quotes, no trailing punctuation, no preamble.";

/// The first question, and its answer once there is one.
pub fn title_request(session: &Session) -> Option<String> {
    let cut = |text: &str| text.chars().take(EXCERPT).collect::<String>();
    let question = session.messages.iter().find(|m| m.role == Role::User)?;
    if question.text.trim().is_empty() {
        return None;
    }
    let asked = format!("User: {}", cut(&question.text));
    let is_answer = |m: &&ChatMessage| m.role == Role::Assistant && m.state == State::Complete && !m.text.is_empty();
    let answer = session.messages.iter().find(is_answer);
    Some(match answer {
        Some(answer) => format!("{asked}\nAssistant: {}", cut(&choices::split(&answer.text).0)),
        None => asked,
    })
}

/// A model asked for a title still wraps it in quotes, a heading or a full stop now and then.
pub fn sanitize_title(raw: &str) -> Option<String> {
    let line = raw.lines().map(str::trim).find(|l| !l.is_empty())?;
    let label = Regex::new(r"^(?i:title)\s*:\s*").ok()?;
    let line = label.replace(line, "");
    let title = line.trim_matches(|c| "#*_\"'“”‘’` ".contains(c)).trim_end_matches(['.', ':', ';', ',', '!']);
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return None;
    }
    if title.chars().count() <= TITLE_LENGTH {
        return Some(title);
    }
    Some(title.chars().take(TITLE_LENGTH - 1).collect::<String>() + "…")
}

// ---- A chat as it travels to another PC

/// Everything but attachments, which stay where they were added.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncedChat {
    pub id: Uuid,
    pub created_at: f64,
    pub updated_at: f64,
    pub messages: Vec<SyncedMessage>,
    #[serde(default)]
    pub model: Option<Selection>,
    #[serde(default)]
    pub preset: Option<Stamp>,
    #[serde(default)]
    pub custom_title: Option<String>,
    #[serde(default)]
    pub generated_title: Option<String>,
    #[serde(default)]
    pub is_pinned: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncedMessage {
    pub id: Uuid,
    pub role: Role,
    pub text: String,
    pub state: State,
    pub sent_at: f64,
    pub searches: Vec<Search>,
    pub tool_uses: Vec<ToolUse>,
    pub reasoning: Vec<Thought>,
    #[serde(default)]
    pub usage: Option<Usage>,
    #[serde(default)]
    pub tool_scope: Option<String>,
}

impl SyncedChat {
    pub fn new(session: &Session, conversation: &Conversation) -> Self {
        let messages = session.messages.iter().map(|m| SyncedMessage {
            id: m.id,
            role: m.role,
            text: m.text.clone(),
            state: m.state,
            sent_at: m.sent_at,
            searches: m.searches.clone(),
            tool_uses: m.uses.clone(),
            reasoning: m.thoughts.clone(),
            usage: m.usage.clone(),
            tool_scope: m.tool_scope.clone(),
        });
        Self {
            id: session.id,
            created_at: session.created_at,
            updated_at: session.updated_at,
            messages: messages.collect(),
            model: session.model.clone(),
            preset: session.preset.clone(),
            custom_title: conversation.custom_title.clone(),
            generated_title: conversation.generated_title.clone(),
            is_pinned: conversation.is_pinned,
        }
    }
    /// Rebuilt over this PC's copy, so a file added here stays with its message.
    pub fn session(&self, local: Option<&Session>) -> Session {
        let messages = self.messages.iter().map(|m| {
            let own = local.and_then(|l| l.messages.iter().find(|own| own.id == m.id));
            ChatMessage {
                id: m.id,
                role: m.role,
                text: m.text.clone(),
                state: m.state,
                sent_at: m.sent_at,
                images: own.map(|o| o.images.clone()).unwrap_or_default(),
                documents: own.map(|o| o.documents.clone()).unwrap_or_default(),
                searches: m.searches.clone(),
                uses: m.tool_uses.clone(),
                thoughts: m.reasoning.clone(),
                usage: m.usage.clone(),
                tool_scope: m.tool_scope.clone(),
            }
        });
        Session {
            id: self.id,
            created_at: self.created_at,
            updated_at: self.updated_at,
            messages: messages.collect(),
            model: self.model.clone(),
            preset: self.preset.clone(),
        }
    }
}
