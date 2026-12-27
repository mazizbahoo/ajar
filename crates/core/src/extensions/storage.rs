//! `LocalStorage`: what extensions keep between runs, each its own.

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// Opened by the first command that asks. Answers on any thread.
pub struct Storage {
    path: PathBuf,
    open: Mutex<Option<Connection>>,
}
type Asked<T> = Result<T, String>;
fn say(e: rusqlite::Error) -> String {
    e.to_string()
}
impl Storage {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), open: Mutex::default() }
    }
    fn with<T>(&self, work: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Asked<T> {
        let mut open: MutexGuard<Option<Connection>> = self.open.lock().unwrap_or_else(|e| e.into_inner());
        if open.is_none() {
            *open = Some(connect(&self.path).map_err(say)?);
        }
        work(open.as_ref().expect("just opened")).map_err(say)
    }
    pub fn all(&self, extension: &str) -> Asked<Map<String, Value>> {
        self.with(|c| {
            let mut found = c.prepare_cached("SELECT key, value FROM storage WHERE extension = ?1 ORDER BY key")?;
            let rows = found.query_map([extension], |r| Ok((r.get::<_, String>(0)?, read(r.get(1)?))))?;
            rows.collect()
        })
    }
    pub fn get(&self, extension: &str, key: &str) -> Asked<Option<Value>> {
        self.with(|c| {
            let mut found = c.prepare_cached("SELECT value FROM storage WHERE extension = ?1 AND key = ?2")?;
            found.query_row([extension, key], |r| r.get::<_, String>(0)).optional().map(|v| v.map(read))
        })
    }
    pub fn set(&self, extension: &str, key: &str, value: &Value) -> Asked<()> {
        self.with(|c| {
            c.prepare_cached("INSERT OR REPLACE INTO storage (extension, key, value) VALUES (?1, ?2, ?3)")?
                .execute(params![extension, key, value.to_string()])
                .map(drop)
        })
    }
    pub fn remove(&self, extension: &str, key: &str) -> Asked<()> {
        self.with(|c| c.execute("DELETE FROM storage WHERE extension = ?1 AND key = ?2", [extension, key]).map(drop))
    }
    /// Everything of one extension, also when it goes.
    pub fn clear(&self, extension: &str) -> Asked<()> {
        if !self.path.exists() {
            return Ok(());
        }
        self.with(|c| c.execute("DELETE FROM storage WHERE extension = ?1", [extension]).map(drop))
    }
}
fn read(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}
fn connect(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let c = Connection::open(path)?;
    c.busy_timeout(Duration::from_secs(5))?;
    c.execute_batch(
        "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS storage (extension TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL,
         PRIMARY KEY (extension, key)) WITHOUT ROWID;",
    )?;
    Ok(c)
}
