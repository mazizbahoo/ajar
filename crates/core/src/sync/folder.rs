//! The shared folder: one file for each item, and a marker that says whose folder it is.

use super::state::{write_whole, Seen};
use super::{hex, record_name, version_of, Category};
use serde::{Deserialize, Serialize};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const SCHEMA: u32 = 1;
const MARKER: &str = "ajar-sync.json";
const ENDING: &str = ".item";

#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// The chosen folder, or what was ours in it, isn't there.
    Missing,
    /// Some files are there and can't be read yet.
    Busy,
    Full,
    Other(String),
}
impl Problem {
    pub fn message(&self) -> String {
        match self {
            Self::Missing => tr!("Can't find the sync folder. Sync resumes when it's back."),
            Self::Busy => tr!("Some files in the folder can't be read yet. Sync will retry shortly."),
            Self::Full => tr!("There is no space left for the sync folder. Free up space to keep syncing."),
            Self::Other(detail) => detail.clone(),
        }
    }
}
impl From<io::Error> for Problem {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            ErrorKind::NotFound => Self::Missing,
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::Full,
            _ => Self::Other(e.to_string()),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Marker {
    id: String,
    schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deleted_at: Option<f64>,
}
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Zone {
    /// Nobody has synced here.
    None,
    Open(String),
    /// Someone deleted everything on purpose.
    Deleted,
    Newer,
}

/// The first line of a file. What the item holds follows it as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub schema_version: u32,
    pub source: String,
    pub key: String,
    pub modified_at: f64,
    /// A deletion stays as a file: one that is only missing may be on its way.
    #[serde(default)]
    pub is_deleted: bool,
    /// The version of what follows, which tells a file that is still being copied from a whole one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<String>,
    #[serde(skip)]
    pub payload: Vec<u8>,
}
impl Item {
    pub fn record_name(&self) -> String {
        record_name(&self.source, &self.key)
    }
    fn to_bytes(&self) -> Vec<u8> {
        let head = Self { holds: Some(version_of(&self.payload)), payload: vec![], ..self.clone() };
        let mut bytes = serde_json::to_vec(&head).unwrap_or_default();
        bytes.push(b'\n');
        bytes.extend(&self.payload);
        bytes
    }
    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let end = bytes.iter().position(|b| *b == b'\n')?;
        let item: Self = serde_json::from_slice(&bytes[..end]).ok()?;
        Some(Self { payload: bytes[end + 1..].to_vec(), ..item })
    }
}

pub struct Folder {
    root: PathBuf,
}
pub(super) struct Listed {
    pub file: String,
    pub len: u64,
    pub time: u64,
}

impl Folder {
    /// Ours lies in a folder of our own name inside the one the user chose.
    pub fn new(chosen: &Path) -> Self {
        Self { root: chosen.join(format!("{} Sync", crate::brand::NAME)) }
    }
    pub fn path(&self) -> &Path {
        &self.root
    }
    fn items(&self) -> PathBuf {
        self.root.join("Items")
    }
    fn at(&self, name: &str) -> PathBuf {
        self.items().join(format!("{name}{ENDING}"))
    }
    fn chosen_is_there(&self) -> Result<(), Problem> {
        if self.root.parent().is_some_and(Path::is_dir) { Ok(()) } else { Err(Problem::Missing) }
    }

    pub(super) fn zone(&self) -> Result<Zone, Problem> {
        self.chosen_is_there()?;
        let read = match std::fs::read(self.root.join(MARKER)) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Zone::None),
            read => read?,
        };
        let marker: Marker = serde_json::from_slice(&read).map_err(|_| Problem::Busy)?;
        Ok(if marker.schema_version > SCHEMA {
            Zone::Newer
        } else if marker.deleted_at.is_some() {
            Zone::Deleted
        } else {
            Zone::Open(marker.id)
        })
    }
    pub(super) fn create(&self) -> Result<String, Problem> {
        self.chosen_is_there()?;
        std::fs::create_dir_all(self.items())?;
        let id = uuid::Uuid::new_v4().to_string();
        self.mark(&Marker { id: id.clone(), schema_version: SCHEMA, deleted_at: None })?;
        Ok(id)
    }
    fn mark(&self, marker: &Marker) -> Result<(), Problem> {
        let text = serde_json::to_vec_pretty(marker).unwrap_or_default();
        Ok(write_whole(&self.root.join(MARKER), &text)?)
    }
    /// The marker first: a PC that reads the folder meanwhile then stops instead of uploading again.
    pub fn delete_all(&self, id: &str, now: f64) -> Result<(), Problem> {
        self.chosen_is_there()?;
        self.mark(&Marker { id: id.into(), schema_version: SCHEMA, deleted_at: Some(now) })?;
        let mut done = Ok(());
        for listed in self.list()? {
            done = done.and(std::fs::remove_file(self.items().join(listed.file)));
        }
        Ok(done?)
    }

    pub(super) fn list(&self) -> Result<Vec<Listed>, Problem> {
        let mut all = vec![];
        for entry in std::fs::read_dir(self.items())? {
            let entry = entry?;
            let file = entry.file_name().to_string_lossy().into_owned();
            if !file.ends_with(ENDING) || file.starts_with(['~', '.']) {
                continue;
            }
            // It may have gone since it was listed.
            let Ok(meta) = entry.metadata() else { continue };
            all.push(Listed { file, len: meta.len(), time: time_of(&meta) });
        }
        all.sort_by(|a, b| a.file.cmp(&b.file));
        Ok(all)
    }
    /// The item and its tag. None in the middle for a file that is none of ours, or was cut off.
    pub(super) fn read(&self, file: &str) -> io::Result<(Option<Item>, String)> {
        let bytes = std::fs::read(self.items().join(file))?;
        let item = Item::from_bytes(&bytes);
        let is_whole = item.as_ref().is_none_or(|i| i.holds.as_ref().is_none_or(|h| *h == version_of(&i.payload)));
        if !is_whole && !self.is_old(file) {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        Ok((item.filter(|_| is_whole), version_of(&bytes)))
    }
    /// Nobody copies one item for this long, so what is not whole by now is damaged.
    fn is_old(&self, file: &str) -> bool {
        let time = std::fs::metadata(self.items().join(file)).and_then(|m| m.modified()).ok();
        time.and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() > 86_400)
    }
    pub(super) fn file(name: &str) -> String {
        format!("{name}{ENDING}")
    }
    pub(super) fn tag(&self, name: &str) -> io::Result<Option<String>> {
        match std::fs::read(self.at(name)) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            read => Ok(Some(version_of(&read?))),
        }
    }
    pub(super) fn put(&self, item: &Item) -> Result<Seen, Problem> {
        let (bytes, path) = (item.to_bytes(), self.at(&item.record_name()));
        // Not made anew here: a folder that went away must stay away.
        if !self.items().is_dir() {
            return Err(Problem::Missing);
        }
        write_whole(&path, &bytes)?;
        let time = std::fs::metadata(&path).map_or(0, |m| time_of(&m));
        Ok(Seen { len: bytes.len() as u64, time, tag: version_of(&bytes) })
    }
    pub(super) fn remove(&self, file: &str) {
        let _ = std::fs::remove_file(self.items().join(file));
    }
}
fn time_of(meta: &std::fs::Metadata) -> u64 {
    let time = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    time.map_or(0, |t| t.as_nanos() as u64)
}

/// Tells one version's list of what it syncs from another's.
pub(super) fn catalog() -> String {
    let categories = Category::ALL.iter().filter(|c| c.is_ready()).map(|c| c.raw());
    let settings = super::synced_settings().map(str::to_owned);
    let sources = super::SourceId::ALL.iter().map(|s| s.raw().to_owned());
    let all: Vec<String> = sources.chain(settings).chain(categories).collect();
    hex(&<sha2::Sha256 as sha2::Digest>::digest(all.join(",")))
}
