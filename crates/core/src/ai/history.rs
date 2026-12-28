//! Chats on disk. Summaries stay in memory; a transcript is read only when it is opened.

use super::chat::*;
use super::{Document, Image, Role, Usage};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS conversations(
  id TEXT PRIMARY KEY NOT NULL, title TEXT NOT NULL, preview TEXT NOT NULL,
  created_at REAL NOT NULL, updated_at REAL NOT NULL, message_count INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS messages(
  id TEXT PRIMARY KEY NOT NULL,
  conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  position INTEGER NOT NULL, role TEXT NOT NULL, text TEXT NOT NULL, state TEXT NOT NULL, sent_at REAL NOT NULL);
CREATE TABLE IF NOT EXISTS message_images(
  message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  position INTEGER NOT NULL, mime_type TEXT NOT NULL, data BLOB NOT NULL, PRIMARY KEY(message_id, position));
CREATE TABLE IF NOT EXISTS message_documents(
  message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  position INTEGER NOT NULL, name TEXT NOT NULL, mime_type TEXT NOT NULL, data BLOB NOT NULL,
  PRIMARY KEY(message_id, position));
CREATE TABLE IF NOT EXISTS message_searches(
  message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  position INTEGER NOT NULL, query TEXT, text_offset INTEGER NOT NULL, PRIMARY KEY(message_id, position));
CREATE TABLE IF NOT EXISTS message_tools(
  message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  position INTEGER NOT NULL, call_id TEXT NOT NULL, origin TEXT NOT NULL, title TEXT NOT NULL, state TEXT NOT NULL,
  text_offset INTEGER NOT NULL, PRIMARY KEY(message_id, position));
CREATE TABLE IF NOT EXISTS conversation_details(
  conversation_id TEXT PRIMARY KEY NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  custom_title TEXT, generated_title TEXT, pinned INTEGER NOT NULL DEFAULT 0, model TEXT);
CREATE TABLE IF NOT EXISTS conversation_presets(
  conversation_id TEXT PRIMARY KEY NOT NULL REFERENCES conversations(id) ON DELETE CASCADE, preset TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS message_details(
  message_id TEXT PRIMARY KEY NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  tool_scope TEXT, input_tokens INTEGER, output_tokens INTEGER, cached_tokens INTEGER, reasoning_tokens INTEGER,
  context_window INTEGER, cost_usd REAL);
CREATE TABLE IF NOT EXISTS message_thinking(
  message_id TEXT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
  position INTEGER NOT NULL, text TEXT NOT NULL, text_offset INTEGER NOT NULL, duration REAL,
  PRIMARY KEY(message_id, position));
CREATE INDEX IF NOT EXISTS messages_by_conversation ON messages(conversation_id, position);
CREATE INDEX IF NOT EXISTS conversations_by_recency ON conversations(updated_at DESC);";

const PINNED: &str = "SELECT conversation_id FROM conversation_details WHERE pinned = 1";
const TITLE_LIMIT: usize = 120;

pub struct History {
    path: PathBuf,
    db: Option<Connection>,
    pub conversations: Vec<Conversation>,
    pub is_available: bool,
    /// Moves with every change.
    pub revision: u64,
}

type Result<T> = rusqlite::Result<T>;

fn uuid(row: &Row, at: usize) -> Result<Uuid> {
    let text: String = row.get(at)?;
    text.parse().map_err(|e| rusqlite::Error::FromSqlConversionFailure(at, rusqlite::types::Type::Text, Box::new(e)))
}

impl History {
    pub fn new(folder: &std::path::Path) -> Self {
        Self { path: folder.join("ai-chats.sqlite3"), db: None, conversations: vec![], is_available: true, revision: 0 }
    }
    fn db(&mut self) -> Option<&mut Connection> {
        if self.db.is_none() {
            let open = || -> Result<Connection> {
                _ = std::fs::create_dir_all(self.path.parent().unwrap());
                let db = Connection::open(&self.path)?;
                db.busy_timeout(std::time::Duration::from_secs(2))?;
                db.pragma_update(None, "journal_mode", "WAL")?;
                db.pragma_update(None, "synchronous", "NORMAL")?;
                db.pragma_update(None, "foreign_keys", true)?;
                db.execute_batch(SCHEMA)?;
                Ok(db)
            };
            self.db = open().ok();
            self.is_available = self.db.is_some();
        }
        self.db.as_mut()
    }
    pub fn load(&mut self) {
        let Some(db) = self.db() else { return };
        let read = |db: &Connection| -> Result<Vec<Conversation>> {
            let mut all = db.prepare(
                "SELECT c.id, c.title, c.preview, c.created_at, c.updated_at, c.message_count, d.custom_title,
                   COALESCE(d.pinned, 0), d.generated_title
                 FROM conversations c LEFT JOIN conversation_details d ON d.conversation_id = c.id
                 ORDER BY c.updated_at DESC",
            )?;
            let rows = all.query_map([], |r| {
                Ok(Conversation {
                    id: uuid(r, 0)?,
                    title: r.get(1)?,
                    preview: r.get(2)?,
                    created_at: r.get(3)?,
                    updated_at: r.get(4)?,
                    count: r.get::<_, i64>(5)? as usize,
                    custom_title: r.get(6)?,
                    is_pinned: r.get(7)?,
                    generated_title: r.get(8)?,
                })
            })?;
            Ok(rows.flatten().collect())
        };
        if let Ok(all) = read(db) {
            self.conversations = all;
            self.revision += 1;
        }
    }
    /// Off means fully off: the handle and the summaries go, the file on disk stays.
    pub fn close(&mut self) {
        self.db = None;
        self.conversations = vec![];
    }
    pub fn search(&self, query: &str) -> Vec<Conversation> {
        let query = query.trim().to_lowercase();
        let found = |c: &&Conversation| {
            c.display_title().to_lowercase().contains(&query) || c.preview.to_lowercase().contains(&query)
        };
        self.conversations.iter().filter(found).cloned().collect()
    }
    pub fn get(&self, id: Uuid) -> Option<&Conversation> {
        self.conversations.iter().find(|c| c.id == id)
    }
    fn change(&mut self, id: Uuid, f: impl FnOnce(&mut Conversation)) {
        if let Some(conversation) = self.conversations.iter_mut().find(|c| c.id == id) {
            f(conversation);
            self.revision += 1;
        }
    }
    /// A blank name hands the title back to the first question.
    pub fn rename(&mut self, id: Uuid, title: &str) {
        let custom = Some(title.trim().chars().take(TITLE_LIMIT).collect::<String>()).filter(|t| !t.is_empty());
        if self.get(id).is_some() && self.write(id, "custom_title", &custom) {
            self.change(id, |c| c.custom_title = custom);
        }
    }
    /// Kept beside the chat, so a later save cannot derive it away.
    pub fn set_generated_title(&mut self, id: Uuid, title: &str) {
        if self.get(id).is_some() && self.write(id, "generated_title", &title) {
            self.change(id, |c| c.generated_title = Some(title.into()));
        }
    }
    pub fn set_pinned(&mut self, id: Uuid, pinned: bool) {
        if self.get(id).is_some_and(|c| c.is_pinned != pinned) && self.write(id, "pinned", &pinned) {
            self.change(id, |c| c.is_pinned = pinned);
        }
    }
    /// A chat not saved yet takes its model with its first message.
    pub fn set_model(&mut self, id: Uuid, model: &super::Selection) {
        if self.get(id).is_some() {
            self.write(id, "model", &serde_json::to_string(model).unwrap_or_default());
        }
    }
    /// One fact of a chat; writing one never touches the others.
    fn write(&mut self, id: Uuid, column: &str, value: &dyn rusqlite::ToSql) -> bool {
        self.db().is_some_and(|db| write_detail(db, id, column, value).is_ok())
    }

    pub fn session(&mut self, id: Uuid) -> Option<Session> {
        read_session(self.db()?, id).ok().flatten()
    }
    pub fn save(&mut self, session: &Session) -> bool {
        if session.messages.is_empty() {
            return false;
        }
        let Some(db) = self.db() else { return false };
        let save = |db: &mut Connection| -> Result<()> {
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            write_session(&tx, session)?;
            tx.commit()
        };
        if save(db).is_err() {
            return false;
        }
        // The summary is worked out afresh; a rename and a pin are the user's, so they carry over.
        let mut summary = session.summary();
        if let Some(old) = self.get(session.id) {
            summary.custom_title = old.custom_title.clone();
            summary.generated_title = old.generated_title.clone();
            summary.is_pinned = old.is_pinned;
        }
        self.put(summary);
        true
    }
    fn put(&mut self, conversation: Conversation) {
        self.revision += 1;
        self.conversations.retain(|c| c.id != conversation.id);
        self.conversations.push(conversation);
        self.conversations.sort_by(|a, b| b.updated_at.total_cmp(&a.updated_at));
    }
    pub fn apply_synced(&mut self, chat: &SyncedChat) -> bool {
        let local = self.session(chat.id);
        let session = chat.session(local.as_ref());
        if session.messages.is_empty() {
            return false;
        }
        let Some(db) = self.db() else { return false };
        let save = |db: &mut Connection| -> Result<()> {
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            tx.execute("DELETE FROM messages WHERE conversation_id = ?", [chat.id.to_string()])?;
            write_session(&tx, &session)?;
            write_detail(&tx, chat.id, "custom_title", &chat.custom_title)?;
            write_detail(&tx, chat.id, "pinned", &chat.is_pinned)?;
            if let Some(title) = &chat.generated_title {
                write_detail(&tx, chat.id, "generated_title", title)?;
            }
            tx.commit()
        };
        if save(db).is_err() {
            return false;
        }
        self.put(Conversation {
            custom_title: chat.custom_title.clone(),
            generated_title: chat.generated_title.clone(),
            is_pinned: chat.is_pinned,
            ..session.summary()
        });
        true
    }
    pub fn remove(&mut self, id: Uuid) {
        let Some(db) = self.db() else { return };
        if db.execute("DELETE FROM conversations WHERE id = ?", [id.to_string()]).is_ok() {
            self.conversations.retain(|c| c.id != id);
            self.revision += 1;
        }
    }
    /// Pinned chats are the ones the user asked to keep, so clearing the rest spares them.
    pub fn clear(&mut self) {
        let Some(db) = self.db() else { return };
        if db.execute(&format!("DELETE FROM conversations WHERE id NOT IN ({PINNED})"), []).is_ok() {
            self.conversations.retain(|c| c.is_pinned);
            self.revision += 1;
        }
    }
    /// Files kept inside make this the one store whose file has to be packed after a removal.
    pub fn prune(&mut self, cutoff: f64) -> usize {
        let Some(db) = self.db() else { return 0 };
        let sql = format!("DELETE FROM conversations WHERE updated_at < ? AND id NOT IN ({PINNED})");
        let removed = db.execute(&sql, [cutoff]).unwrap_or(0);
        if removed > 0 {
            _ = db.execute_batch("VACUUM");
            self.conversations.retain(|c| c.updated_at >= cutoff || c.is_pinned);
            self.revision += 1;
        }
        removed
    }
}

fn write_detail(db: &Connection, id: Uuid, column: &str, value: &dyn rusqlite::ToSql) -> Result<()> {
    let sql = format!(
        "INSERT INTO conversation_details(conversation_id, {column}) VALUES(?, ?)
         ON CONFLICT(conversation_id) DO UPDATE SET {column} = excluded.{column}"
    );
    db.execute(&sql, params![id.to_string(), value]).map(|_| ())
}

fn write_session(db: &Connection, session: &Session) -> Result<()> {
    let id = session.id.to_string();
    let summary = session.summary();
    db.execute(
        "INSERT INTO conversations(id, title, preview, created_at, updated_at, message_count) VALUES(?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET title = excluded.title, preview = excluded.preview,
           updated_at = excluded.updated_at, message_count = excluded.message_count",
        params![id, summary.title, summary.preview, summary.created_at, summary.updated_at, summary.count as i64],
    )?;
    // A chat only grows or replaces its last message, so a save writes the stored tail alone. More rows
    // than memory holds is someone else's state: written whole, never spliced.
    let stored: i64 = db.query_row("SELECT COUNT(*) FROM messages WHERE conversation_id = ?", [&id], |r| r.get(0))?;
    let stored = stored as usize;
    let from = if stored > session.messages.len() { 0 } else { stored.saturating_sub(1) };
    let kept: Vec<String> = db
        .prepare_cached("SELECT id FROM messages WHERE conversation_id = ? AND position < ? ORDER BY position")?
        .query_map(params![id, from as i64], |r| r.get(0))?
        .collect::<Result<_>>()?;
    let is_ours = kept.len() == from && kept.iter().zip(&session.messages).all(|(id, m)| *id == m.id.to_string());
    let from = if is_ours { from } else { 0 };
    db.execute("DELETE FROM messages WHERE conversation_id = ? AND position >= ?", params![id, from as i64])?;
    for (position, message) in session.messages.iter().enumerate().skip(from) {
        write_message(db, &id, position, message)?;
    }
    if let Some(model) = &session.model {
        write_detail(db, session.id, "model", &serde_json::to_string(model).unwrap_or_default())?;
    }
    if let Some(preset) = &session.preset {
        db.execute(
            "INSERT INTO conversation_presets(conversation_id, preset) VALUES(?, ?)
             ON CONFLICT(conversation_id) DO UPDATE SET preset = excluded.preset",
            params![id, serde_json::to_string(preset).unwrap_or_default()],
        )?;
    }
    Ok(())
}

fn write_message(db: &Connection, chat: &str, position: usize, message: &ChatMessage) -> Result<()> {
    let id = message.id.to_string();
    db.prepare_cached(
        "INSERT INTO messages(id, conversation_id, position, role, text, state, sent_at) VALUES(?, ?, ?, ?, ?, ?, ?)",
    )?
    .execute(params![id, chat, position as i64, message.role.raw(), message.text, message.state.raw(), message.sent_at])?;
    for (at, image) in message.images.iter().enumerate() {
        db.prepare_cached("INSERT INTO message_images(message_id, position, mime_type, data) VALUES(?, ?, ?, ?)")?
            .execute(params![id, at as i64, image.mime, image.data])?;
    }
    for (at, document) in message.documents.iter().enumerate() {
        db.prepare_cached(
            "INSERT INTO message_documents(message_id, position, name, mime_type, data) VALUES(?, ?, ?, ?, ?)",
        )?
        .execute(params![id, at as i64, document.name, document.mime, document.data])?;
    }
    for search in &message.searches {
        db.prepare_cached("INSERT INTO message_searches(message_id, position, query, text_offset) VALUES(?, ?, ?, ?)")?
            .execute(params![id, search.sequence as i64, search.query, search.offset as i64])?;
    }
    for call in &message.uses {
        let state = ["running", "completed", "failed"][call.state as usize];
        db.prepare_cached(
            "INSERT INTO message_tools(message_id, position, call_id, origin, title, state, text_offset)
             VALUES(?, ?, ?, ?, ?, ?, ?)",
        )?
        .execute(params![id, call.sequence as i64, call.call_id, call.origin, call.title, state, call.offset as i64])?;
    }
    for (at, thought) in message.thoughts.iter().enumerate() {
        db.prepare_cached(
            "INSERT INTO message_thinking(message_id, position, text, text_offset, duration) VALUES(?, ?, ?, ?, ?)",
        )?
        .execute(params![id, at as i64, thought.text, thought.offset as i64, thought.duration])?;
    }
    if message.tool_scope.is_some() || message.usage.is_some() {
        let usage = message.usage.clone().unwrap_or_default();
        let number = |n: Option<u64>| n.map(|n| n as i64);
        db.prepare_cached(
            "INSERT INTO message_details(message_id, tool_scope, input_tokens, output_tokens, cached_tokens,
               reasoning_tokens, context_window, cost_usd) VALUES(?, ?, ?, ?, ?, ?, ?, ?)",
        )?
        .execute(params![
            id,
            message.tool_scope,
            number(usage.input_tokens),
            number(usage.output_tokens),
            number(usage.cached_input_tokens),
            number(usage.reasoning_tokens),
            number(usage.context_window),
            usage.cost_usd
        ])?;
    }
    Ok(())
}

/// The rows of one table that belong to a chat's messages, by message.
fn by_message<T>(
    db: &Connection,
    chat: &str,
    table: &str,
    columns: &str,
    read: impl Fn(&Row) -> Result<T>,
) -> Result<HashMap<Uuid, Vec<T>>> {
    let order = if table == "message_details" { "" } else { "ORDER BY x.message_id, x.position" };
    let sql = format!(
        "SELECT x.message_id, {columns} FROM {table} x JOIN messages m ON m.id = x.message_id
         WHERE m.conversation_id = ? {order}"
    );
    let mut all: HashMap<Uuid, Vec<T>> = HashMap::new();
    let mut statement = db.prepare(&sql)?;
    let mut rows = statement.query([chat])?;
    while let Some(row) = rows.next()? {
        if let Ok(id) = uuid(row, 0) {
            all.entry(id).or_default().push(read(row)?);
        }
    }
    Ok(all)
}

fn read_session(db: &Connection, id: Uuid) -> Result<Option<Session>> {
    let chat = id.to_string();
    let times = db
        .query_row("SELECT created_at, updated_at FROM conversations WHERE id = ?", [&chat], |r| {
            Ok((r.get::<_, f64>(0)?, r.get::<_, f64>(1)?))
        })
        .optional()?;
    let Some((created_at, updated_at)) = times else { return Ok(None) };
    let size = |r: &Row, at: usize| -> Result<usize> { Ok(r.get::<_, i64>(at)? as usize) };
    let mut images = by_message(db, &chat, "message_images", "x.mime_type, x.data", |r| {
        Ok(Image { mime: r.get(1)?, data: r.get(2)? })
    })?;
    let mut documents = by_message(db, &chat, "message_documents", "x.name, x.mime_type, x.data", |r| {
        Ok(Document { name: r.get(1)?, mime: r.get(2)?, data: r.get(3)? })
    })?;
    // A stored search is always finished: only a live reply has one in progress.
    let mut searches = by_message(db, &chat, "message_searches", "x.query, x.text_offset, x.position", |r| {
        Ok(Search { query: r.get(1)?, is_complete: true, offset: size(r, 2)?, sequence: size(r, 3)? })
    })?;
    // A call left running belonged to a process that is gone, so it never reported back.
    let columns = "x.call_id, x.origin, x.title, x.state, x.text_offset, x.position";
    let mut uses = by_message(db, &chat, "message_tools", columns, |r| {
        let done = r.get::<_, String>(4)? == "completed";
        Ok(ToolUse {
            call_id: r.get(1)?,
            origin: r.get(2)?,
            title: r.get(3)?,
            state: if done { UseState::Completed } else { UseState::Failed },
            offset: size(r, 5)?,
            sequence: size(r, 6)?,
        })
    })?;
    let mut thoughts = by_message(db, &chat, "message_thinking", "x.text, x.text_offset, x.duration", |r| {
        Ok(Thought { text: r.get(1)?, offset: size(r, 2)?, duration: r.get(3)? })
    })?;
    let columns = "x.tool_scope, x.input_tokens, x.output_tokens, x.cached_tokens, x.reasoning_tokens,
        x.context_window, x.cost_usd";
    let mut details = by_message(db, &chat, "message_details", columns, |r| {
        let number = |at: usize| -> Result<Option<u64>> { Ok(r.get::<_, Option<i64>>(at)?.map(|n| n as u64)) };
        let usage = Usage {
            input_tokens: number(2)?,
            output_tokens: number(3)?,
            cached_input_tokens: number(4)?,
            reasoning_tokens: number(5)?,
            context_window: number(6)?,
            cost_usd: r.get(7)?,
        };
        Ok((r.get::<_, Option<String>>(1)?, Some(usage).filter(|u| *u != Usage::default())))
    })?;
    let mut messages = vec![];
    let mut statement =
        db.prepare("SELECT id, role, text, state, sent_at FROM messages WHERE conversation_id = ? ORDER BY position")?;
    let mut rows = statement.query([&chat])?;
    while let Some(row) = rows.next()? {
        let role = match row.get::<_, String>(1)?.as_str() {
            "user" => Role::User,
            "assistant" => Role::Assistant,
            _ => continue,
        };
        let (Ok(id), Some(mut state)) = (uuid(row, 0), State::parse(&row.get::<_, String>(3)?)) else { continue };
        let mut text: String = row.get(2)?;
        if state == State::Streaming {
            state = State::Failed;
            let note = tr!("Response interrupted.");
            text = if text.is_empty() { note } else { format!("{text}\n\n{note}") };
        }
        let (tool_scope, usage) = details.remove(&id).and_then(|mut all| all.pop()).unwrap_or_default();
        messages.push(ChatMessage {
            id,
            role,
            text,
            state,
            sent_at: row.get(4)?,
            images: images.remove(&id).unwrap_or_default(),
            documents: documents.remove(&id).unwrap_or_default(),
            searches: searches.remove(&id).unwrap_or_default(),
            uses: uses.remove(&id).unwrap_or_default(),
            thoughts: thoughts.remove(&id).unwrap_or_default(),
            usage,
            tool_scope,
        });
    }
    let one = |sql: &str| -> Result<Option<String>> {
        Ok(db.query_row(sql, [&chat], |r| r.get::<_, Option<String>>(0)).optional()?.flatten())
    };
    // An unreadable model or preset is simply absent.
    let model = one("SELECT model FROM conversation_details WHERE conversation_id = ?")?;
    let preset = one("SELECT preset FROM conversation_presets WHERE conversation_id = ?")?;
    Ok(Some(Session {
        id,
        created_at,
        updated_at,
        messages,
        model: model.and_then(|m| serde_json::from_str(&m).ok()),
        preset: preset.and_then(|p| serde_json::from_str(&p).ok()),
    }))
}
