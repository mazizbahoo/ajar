//! The installed extensions. Each has a folder: `package` with its files, `support` and `cache` for its own, and what
//! is remembered of it in `record.json` and `preferences.json`.

use super::compat::Fit;
use super::refresh::Refresh;
use super::source::Source;
use super::{is_id, package, Command, CommandRef, Manifest, Mode, Values};
use crate::launcher::entry::Icon;
use crate::launcher::tint::IconTint;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Folders that are no extension: one being made, and one on its way out.
const MAKING: &str = ".making-";
const LEAVING: &str = ".leaving-";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tile {
    pub symbol: String,
    pub tint: IconTint,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Record {
    pub source: Source,
    /// When its files came here.
    pub installed: f64,
    /// In place of its own picture.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<Tile>,
    pub commands: BTreeMap<String, CommandRecord>,
    /// Questions the user wants no more of, by their words.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub settled: Vec<String>,
    /// What Windows keeps for it, by name, for it all to go when the extension goes.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub secrets: BTreeSet<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
}
impl Default for Record {
    fn default() -> Self {
        Self { source: Source::Folder, installed: 0.0, icon: None, commands: BTreeMap::new(), settled: vec![], secrets: BTreeSet::new(), fit: None }
    }
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CommandRecord {
    #[serde(flatten)]
    pub refresh: Refresh,
    /// Its icon stands in the notification area.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub is_in_tray: bool,
    /// What its menu showed last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub menu: Option<Value>,
    /// Fields and dropdowns that asked to be kept.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stored: BTreeMap<String, Value>,
    /// A form that was left half filled in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub folder: PathBuf,
    pub manifest: Manifest,
    pub record: Record,
    pub values: Values,
}
impl Installed {
    pub fn load(folder: &Path) -> Option<Self> {
        let manifest = package::manifest(&folder.join("package")).ok()?;
        // The folder's name is what everything else knows it by.
        (folder.file_name()?.to_str()? == manifest.id).then_some(())?;
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap_or_default();
        let record = serde_json::from_str(&read("record.json")).unwrap_or_default();
        Some(Self { folder: folder.into(), values: Values::from_json(&read("preferences.json")), manifest, record })
    }
    pub fn id(&self) -> &str {
        &self.manifest.id
    }
    pub fn package(&self) -> PathBuf {
        self.folder.join("package")
    }
    pub fn assets(&self) -> PathBuf {
        self.package().join("assets")
    }
    pub fn command(&self, name: &str) -> Option<(&Command, CommandRecord)> {
        Some((self.manifest.command(name)?, self.record.commands.get(name).cloned().unwrap_or_default()))
    }
    pub fn command_record(&mut self, name: &str) -> &mut CommandRecord {
        self.record.commands.entry(name.into()).or_default()
    }
    pub fn refs(&self) -> impl Iterator<Item = CommandRef> + '_ {
        self.manifest.commands.iter().map(|c| CommandRef::new(self.id(), &*c.name))
    }
    /// The picture's file for a dark or a light palette, where it has one.
    pub fn icon_file(&self, command: Option<&str>, dark: bool) -> Option<PathBuf> {
        let own = command.and_then(|c| self.manifest.command(c)?.icon.clone());
        own.into_iter().chain(self.manifest.icon.clone()).find_map(|name| asset(&self.assets(), &name, dark))
    }
    /// An emoji given in place of a picture.
    fn emoji(&self, command: &str) -> Option<String> {
        let icon = self.manifest.command(command).and_then(|c| c.icon.clone()).or(self.manifest.icon.clone())?;
        (icon.chars().count() <= 8 && !icon.contains('.') && !icon.is_ascii()).then_some(icon)
    }
    pub fn icon(&self, command: &str) -> Icon {
        if let Some(t) = &self.record.icon {
            return Icon::tile(&t.symbol, t.tint);
        }
        match self.emoji(command) {
            Some(text) => Icon::Emoji { text },
            // The time of its install, so an update shows a new picture.
            None => Icon::Picture { key: format!("ext-icon:{}/{command}?{}", self.id(), self.record.installed as u64), symbol: SYMBOL.into() },
        }
    }
    /// Runs on its own: a menu that is shown, or a command that was allowed to.
    pub fn interval(&self, name: &str) -> Option<u64> {
        let (c, r) = self.command(name)?;
        let is_on = match c.mode {
            Mode::View => false,
            Mode::MenuBar => r.is_in_tray && r.refresh.is_on != Some(false),
            Mode::NoView => r.refresh.is_on(),
        };
        c.interval.filter(|_| is_on)
    }
}
pub const SYMBOL: &str = "puzzlepiece.extension.fill";

/// A picture among its assets, by its name. The one made for the dark is called `name@dark.png`.
pub fn asset(assets: &Path, name: &str, dark: bool) -> Option<PathBuf> {
    let is_inside = Path::new(name).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    if name.is_empty() || !is_inside || name.contains(':') {
        return None;
    }
    let of = dark.then(|| name.rsplit_once('.').map(|(stem, end)| assets.join(format!("{stem}@dark.{end}")))).flatten();
    of.into_iter().chain([assets.join(name)]).find(|p| p.is_file())
}

/// The folder they all stand in.
#[derive(Debug, Clone)]
pub struct Library(pub PathBuf);
impl Library {
    pub fn scan(&self) -> BTreeMap<String, Installed> {
        let all = std::fs::read_dir(&self.0).into_iter().flatten().flatten();
        all.filter(|e| e.file_name().to_str().is_some_and(is_id)).filter_map(|e| Installed::load(&e.path())).map(|i| (i.id().to_owned(), i)).collect()
    }
    /// An empty folder to put one together in.
    pub fn making(&self, id: &str) -> std::io::Result<PathBuf> {
        let folder = self.0.join(format!("{MAKING}{id}"));
        // One that was cut short may have left files there.
        match std::fs::remove_dir_all(&folder) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        std::fs::create_dir_all(&folder)?;
        Ok(folder)
    }
    /// Puts new files in the old ones' place, and leaves everything else of the extension as it was.
    pub fn put(&self, package: &Path, id: &str, source: Source, now: f64) -> std::io::Result<Installed> {
        let folder = self.0.join(id);
        std::fs::create_dir_all(&folder)?;
        let (place, old) = (folder.join("package"), self.0.join(format!("{LEAVING}{id}-{}", now as u64)));
        let had = place.exists();
        if had {
            moved(&place, &old)?;
        }
        if let Err(e) = moved(package, &place) {
            if had {
                let _ = moved(&old, &place);
            }
            return Err(e);
        }
        let _ = std::fs::remove_dir_all(old);
        let mut new = Installed::load(&folder).ok_or(std::io::ErrorKind::InvalidData)?;
        (new.record.source, new.record.installed) = (source, now);
        new.record.fit = Some(package::fit(&place, &new.manifest));
        Ok(new)
    }
    /// Out of the way at once, for deleting takes a while and can fail halfway.
    pub fn remove(&self, id: &str, now: f64) -> std::io::Result<()> {
        let old = self.0.join(format!("{LEAVING}{id}-{}", now as u64));
        moved(&self.0.join(id), &old)?;
        let _ = std::fs::remove_dir_all(old);
        Ok(())
    }
    /// What an install or an uninstall that was cut short left here.
    pub fn leftovers(&self) -> Vec<PathBuf> {
        let is_left = |n: &str| n.starts_with(MAKING) || n.starts_with(LEAVING);
        std::fs::read_dir(&self.0).into_iter().flatten().flatten().filter(|e| e.file_name().to_str().is_some_and(is_left)).map(|e| e.path()).collect()
    }
}
/// Windows moves no folder that a program still stands in or reads from, and one that was just told to stop needs a moment.
fn moved(from: &Path, to: &Path) -> std::io::Result<()> {
    let start = std::time::Instant::now();
    loop {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && cfg!(windows) && start.elapsed().as_secs() < 3 => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            done => return done,
        }
    }
}
/// How much a folder holds.
pub fn size(folder: &Path) -> u64 {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    all.map(|e| match e.file_type() {
        Ok(t) if t.is_dir() => size(&e.path()),
        Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
        _ => 0,
    })
    .sum()
}
