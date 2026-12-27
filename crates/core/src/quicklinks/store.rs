//! Where quicklinks are kept. People wrote them, so a file that won't open is reported and never replaced.

use super::destination::{contains_placeholder, Destination};
use super::{capital_id, Quicklink, QuicklinkError};
use crate::text::fold;
use rusqlite::{params, Connection, Row};
use std::collections::HashSet;
use std::path::Path;
use uuid::Uuid;

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS quicklinks(
      id TEXT PRIMARY KEY NOT NULL,
      name TEXT NOT NULL,
      link TEXT NOT NULL,
      open_with TEXT,
      icon TEXT,
      in_root_search INTEGER NOT NULL DEFAULT 1,
      pinned_at REAL,
      created_at REAL NOT NULL,
      is_enabled INTEGER NOT NULL DEFAULT 1
    );
    CREATE INDEX IF NOT EXISTS quicklinks_pinned_at ON quicklinks(pinned_at) WHERE pinned_at IS NOT NULL;";
const COLUMNS: &str = "id, name, link, open_with, icon, is_enabled, in_root_search, pinned_at, created_at";

type Result<T> = std::result::Result<T, QuicklinkError>;

pub struct QuicklinkStore {
    db: Option<Connection>,
    all: Vec<Quicklink>,
    available: bool,
    /// Moves whenever what is kept does.
    pub revision: u64,
}

impl QuicklinkStore {
    pub fn new(folder: &Path) -> Self {
        let _ = std::fs::create_dir_all(folder);
        let db = open(&folder.join("quicklinks.sqlite3")).ok();
        Self { available: db.is_some(), db, all: vec![], revision: 0 }
    }
    /// A read must be whole: one that fails keeps the last list, and nothing changes until one succeeds.
    pub fn load(&mut self) {
        let Some(db) = &self.db else { return };
        let read = || -> rusqlite::Result<Vec<Quicklink>> {
            db.prepare_cached(&format!("SELECT {COLUMNS} FROM quicklinks"))?.query_map([], quicklink)?.collect()
        };
        let read = read();
        self.available = read.is_ok();
        if let Ok(all) = read {
            self.keep(all);
        }
    }
    /// False after a file that wouldn't open or read; the list is then no ground to forget anything on.
    pub fn is_available(&self) -> bool {
        self.available
    }
    pub fn all(&self) -> &[Quicklink] {
        &self.all
    }
    /// What anything offers: one that is switched off is offered nowhere.
    pub fn enabled(&self) -> impl Iterator<Item = &Quicklink> {
        self.all.iter().filter(|q| q.is_enabled)
    }
    pub fn matching(&self, query: &str) -> Vec<Quicklink> {
        let query = query.trim().to_lowercase();
        self.enabled().filter(|q| q.name.to_lowercase().contains(&query)).cloned().collect()
    }
    pub fn get(&self, id: Uuid) -> Option<&Quicklink> {
        self.all.iter().find(|q| q.id == id)
    }
    pub fn by_entry(&self, entry: &str) -> Option<&Quicklink> {
        self.get(Quicklink::id_of(entry)?)
    }

    pub fn add(&mut self, draft: &Quicklink) -> Result<Quicklink> {
        let value = self.validated(draft, &self.all)?;
        self.write(value.clone())?;
        Ok(value)
    }
    pub fn update(&mut self, draft: &Quicklink) -> Result<()> {
        if self.get(draft.id).is_none() {
            return Ok(());
        }
        self.write(self.validated(draft, &self.all)?)
    }
    /// One from another PC. A name leads to one quicklink, so of two made at once every PC keeps the one with the lower id.
    /// Hands back those that made way.
    pub fn take_in(&mut self, draft: &Quicklink) -> Result<Vec<Quicklink>> {
        let name = |q: &Quicklink| q.name.trim().to_lowercase();
        let (holders, rest): (Vec<_>, Vec<_>) = self.all.iter().cloned().partition(|h| h.id != draft.id && name(h) == name(draft));
        // Before anything goes: what can't be kept must not cost what is here.
        let value = self.validated(draft, &rest)?;
        if holders.iter().any(|h| h.id < value.id) {
            return Ok(vec![]);
        }
        holders.iter().try_for_each(|h| self.remove(h.id))?;
        self.write(value)?;
        Ok(holders)
    }
    pub fn remove(&mut self, id: Uuid) -> Result<()> {
        self.db()?
            .execute("DELETE FROM quicklinks WHERE id = ?", [capital_id(&id)])
            .map_err(|_| QuicklinkError::StorageUnavailable)?;
        self.keep(self.all.iter().filter(|q| q.id != id).cloned().collect());
        Ok(())
    }
    fn change(&mut self, id: Uuid, change: impl FnOnce(&mut Quicklink)) -> Result<()> {
        let Some(old) = self.get(id) else { return Ok(()) };
        let mut value = old.clone();
        change(&mut value);
        if &value == old {
            return Ok(());
        }
        self.write(value)
    }
    pub fn toggle_pinned(&mut self, id: Uuid, now: f64) -> Result<()> {
        self.change(id, |q| q.pinned_at = if q.is_pinned() { None } else { Some(now) })
    }
    pub fn set_enabled(&mut self, id: Uuid, on: bool) -> Result<()> {
        self.change(id, |q| q.is_enabled = on)
    }
    pub fn set_in_root_search(&mut self, id: Uuid, on: bool) -> Result<()> {
        self.change(id, |q| q.in_root_search = on)
    }
    /// Its shortcut, alias and ranking stay with the original.
    pub fn duplicate(&mut self, id: Uuid, now: f64) -> Result<Quicklink> {
        let source = self.get(id).cloned().ok_or(QuicklinkError::StorageUnavailable)?;
        let taken: HashSet<String> = self.all.iter().map(|q| fold(&q.name)).collect();
        let names = std::iter::once(format!("{} Copy", source.name)).chain((2..).map(|n| format!("{} Copy {n}", source.name)));
        let name = names.into_iter().find(|n| !taken.contains(&fold(n))).unwrap_or_default();
        self.add(&Quicklink { id: Uuid::new_v4(), name, pinned_at: None, created_at: Some(now), ..source })
    }
    pub fn append(&mut self, incoming: &[Quicklink]) -> Vec<Quicklink> {
        self.insert(incoming, false)
    }
    pub fn replace(&mut self, incoming: &[Quicklink]) -> usize {
        let mut seen = HashSet::new();
        let once: Vec<Quicklink> = incoming.iter().filter(|q| seen.insert(q.id)).cloned().collect();
        self.insert(&once, true).len()
    }

    /// All of it or nothing; what is no quicklink or has a taken name is left out.
    fn insert(&mut self, incoming: &[Quicklink], replacing: bool) -> Vec<Quicklink> {
        let mut library = if replacing { vec![] } else { self.all.clone() };
        let mut added = vec![];
        for q in incoming {
            let Ok(value) = self.validated(q, &library) else { continue };
            library.retain(|q| q.id != value.id);
            library.push(value.clone());
            added.push(value);
        }
        let Ok(db) = self.db() else { return vec![] };
        let write = || -> rusqlite::Result<()> {
            let t = db.unchecked_transaction()?;
            if replacing {
                t.execute("DELETE FROM quicklinks", [])?;
            }
            added.iter().try_for_each(|q| upsert(&t, q))?;
            t.commit()
        };
        if write().is_err() {
            return vec![];
        }
        self.keep(library);
        added
    }
    fn db(&self) -> Result<&Connection> {
        self.db.as_ref().filter(|_| self.available).ok_or(QuicklinkError::StorageUnavailable)
    }
    fn write(&mut self, value: Quicklink) -> Result<()> {
        upsert(self.db()?, &value).map_err(|_| QuicklinkError::StorageUnavailable)?;
        let mut all: Vec<Quicklink> = self.all.iter().filter(|q| q.id != value.id).cloned().collect();
        all.push(value);
        self.keep(all);
        Ok(())
    }
    fn keep(&mut self, mut all: Vec<Quicklink>) {
        all.sort_by(Quicklink::compare);
        if self.all != all {
            self.all = all;
            self.revision += 1;
        }
    }
    fn validated(&self, draft: &Quicklink, among: &[Quicklink]) -> Result<Quicklink> {
        self.db()?;
        let filled = |t: &Option<String>| t.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
        let value = Quicklink {
            name: draft.name.trim().into(),
            link: draft.link.trim().into(),
            icon: filled(&draft.icon),
            open_with: filled(&draft.open_with),
            created_at: draft.created_at.or(Some(0.0)),
            ..draft.clone()
        };
        if value.name.is_empty() {
            return Err(QuicklinkError::EmptyName);
        }
        if value.link.is_empty() {
            return Err(QuicklinkError::EmptyLink);
        }
        if value.name.contains('\0') || value.link.contains('\0') {
            return Err(QuicklinkError::InvalidCharacter);
        }
        // Where a template leads is known only once it is filled in.
        if !contains_placeholder(&value.link) && Destination::detect(&value.link, "").is_none() {
            return Err(QuicklinkError::UnresolvableLink);
        }
        let name = value.name.to_lowercase();
        if among.iter().any(|q| q.id != value.id && q.name.to_lowercase() == name) {
            return Err(QuicklinkError::DuplicateName);
        }
        Ok(value)
    }
}

fn open(path: &Path) -> rusqlite::Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(2))?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
    db.execute_batch(SCHEMA)?;
    db.prepare_cached(&format!("SELECT {COLUMNS} FROM quicklinks"))?;
    Ok(db)
}
fn upsert(db: &Connection, q: &Quicklink) -> rusqlite::Result<()> {
    db.prepare_cached(&format!(
        "INSERT INTO quicklinks({COLUMNS}) VALUES(?,?,?,?,?,?,?,?,?)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name, link = excluded.link, open_with = excluded.open_with, icon = excluded.icon,
           is_enabled = excluded.is_enabled, in_root_search = excluded.in_root_search, pinned_at = excluded.pinned_at"
    ))?
    .execute(params![
        capital_id(&q.id),
        q.name,
        q.link,
        q.open_with,
        q.icon,
        q.is_enabled,
        q.in_root_search,
        q.pinned_at,
        q.created_at.unwrap_or_default()
    ])
    .map(drop)
}
fn quicklink(r: &Row) -> rusqlite::Result<Quicklink> {
    let id: String = r.get(0)?;
    Ok(Quicklink {
        id: Uuid::parse_str(&id).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))?,
        name: r.get(1)?,
        link: r.get(2)?,
        open_with: r.get(3)?,
        icon: r.get(4)?,
        is_enabled: r.get(5)?,
        in_root_search: r.get(6)?,
        pinned_at: r.get(7)?,
        created_at: Some(r.get(8)?),
    })
}
