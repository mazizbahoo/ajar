//! The file itself: a zip archive with readable text in it.

use super::{BackupError, Category, Manifest};
use crate::clipboard::store::ClipboardStore;
use crate::clipboard::{ClipItem, ClipKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, Write};
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

type Result<T> = std::result::Result<T, BackupError>;

const MANIFEST: &str = "manifest.json";
const CLIPS: &str = "clipboard/items.jsonl";
const PICTURES: &str = "clipboard/images";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Learning {
    Ranking,
    Emoji,
    Calculator,
}
impl Learning {
    fn place(self) -> &'static str {
        match self {
            Self::Ranking => "learning/ranking.json",
            Self::Emoji => "learning/emoji.json",
            Self::Calculator => "learning/calculator.json",
        }
    }
}

/// A clip without anything that is only true on one PC: its picture goes by a name inside the archive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableClip {
    pub kind: ClipKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_name: Option<String>,
    pub created_at: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned_at: Option<f64>,
}

/// A folder of Markdown files. The usual one may not be there yet; one the user chose has to be.
#[derive(Debug, Clone)]
pub struct Folder {
    pub path: PathBuf,
    pub may_be_missing: bool,
}
/// All that goes in, read from the app at once. Files are read while the archive is written.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub version: String,
    pub files: BTreeMap<Category, (Vec<u8>, usize)>,
    /// The history's database.
    pub clipboard: Option<PathBuf>,
    pub snippets: Option<Folder>,
    pub notes: Option<Folder>,
    pub learning: Vec<(Learning, String)>,
    pub learned: usize,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub manifest: Manifest,
    /// Clips whose picture or file has gone.
    pub unavailable: usize,
}

/// Writes beside the wanted place first, so a failure leaves neither half a backup nor a lost older one.
pub fn write(plan: &Plan, to: &Path, now: f64) -> Result<Written> {
    let mut name = to.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    let part = to.with_file_name(name);
    let unwritable = |e: io::Error| BackupError::Unwritable(e.to_string());
    let done = File::create(&part).map_err(unwritable).and_then(|file| {
        let mut zip = ZipWriter::new(BufWriter::new(file));
        let written = fill(plan, &mut zip, now)?;
        let mut file = zip.finish().map_err(|e| BackupError::Unwritable(e.to_string()))?;
        file.flush().and_then(|()| file.get_ref().sync_all()).map_err(unwritable)?;
        Ok(written)
    });
    let done = done.and_then(|written| std::fs::rename(&part, to).map(|()| written).map_err(unwritable));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done
}

struct Out<'a, W: Write + Seek>(&'a mut ZipWriter<W>);
impl<W: Write + Seek> Out<'_, W> {
    fn start(&mut self, name: &str, how: CompressionMethod) -> Result<()> {
        let options = SimpleFileOptions::default().compression_method(how).large_file(true);
        self.0.start_file(name, options).map_err(|e| BackupError::Unwritable(e.to_string()))
    }
    fn put(&mut self, name: &str, bytes: &[u8]) -> Result<()> {
        self.start(name, CompressionMethod::Deflated)?;
        self.0.write_all(bytes).map_err(|e| BackupError::Unwritable(e.to_string()))
    }
    fn folder(&mut self, name: &str) -> Result<()> {
        self.0.add_directory(name, SimpleFileOptions::default()).map_err(|e| BackupError::Unwritable(e.to_string()))
    }
}

fn fill<W: Write + Seek>(plan: &Plan, zip: &mut ZipWriter<W>, now: f64) -> Result<Written> {
    let mut out = Out(zip);
    let (mut counts, mut unavailable) = (BTreeMap::new(), 0);
    for (category, (bytes, count)) in &plan.files {
        out.put(category.place(), bytes)?;
        counts.insert(*category, *count);
    }
    if let Some(database) = &plan.clipboard {
        let (written, missing) = put_clips(database, &mut out)?;
        counts.insert(Category::Clipboard, written);
        unavailable = missing;
    }
    for (category, folder) in [(Category::Snippets, &plan.snippets), (Category::Notes, &plan.notes)] {
        let Some(folder) = folder else { continue };
        let failed = |e: io::Error| BackupError::Folder(folder.path.to_string_lossy().into_owned(), e.to_string());
        let files = markdown_files(&folder.path, folder.may_be_missing).map_err(failed)?;
        out.folder(category.place())?;
        for (name, path) in &files {
            out.put(&format!("{}/{name}", category.place()), &std::fs::read(path).map_err(failed)?)?;
        }
        counts.insert(category, files.len());
    }
    if !plan.learning.is_empty() {
        for (part, text) in &plan.learning {
            out.put(part.place(), text.as_bytes())?;
        }
        counts.insert(Category::Learning, plan.learned);
    }
    let manifest = Manifest { format: Manifest::FORMAT, app_version: plan.version.clone(), created_at: now, counts };
    out.put(MANIFEST, &serde_json::to_vec_pretty(&manifest).unwrap_or_default())?;
    Ok(Written { manifest, unavailable })
}

/// One line per clip. The pictures come after, for one file has to be finished before the next.
fn put_clips<W: Write + Seek>(database: &Path, out: &mut Out<W>) -> Result<(usize, usize)> {
    let (mut written, mut missing, mut failure) = (0, 0, None);
    let (mut names, mut pictures) = (HashSet::new(), vec![]);
    out.start(CLIPS, CompressionMethod::Deflated)?;
    // Nothing was ever copied while it was on.
    let complete = !database.exists()
        || ClipboardStore::for_each_stored(database, |item| {
            if failure.is_some() {
                return;
            }
            let Some(clip) = portable(item, &mut names, &mut pictures) else {
                missing += 1;
                return;
            };
            let mut line = serde_json::to_vec(&clip).unwrap_or_default();
            line.push(b'\n');
            match out.0.write_all(&line) {
                Ok(()) => written += 1,
                Err(e) => failure = Some(BackupError::Unwritable(e.to_string())),
            }
        });
    if let Some(failure) = failure {
        return Err(failure);
    }
    if !complete {
        return Err(BackupError::ClipboardUnavailable);
    }
    for (name, path) in pictures {
        // It is compressed already.
        out.start(&format!("{PICTURES}/{name}"), CompressionMethod::Stored)?;
        File::open(path).and_then(|mut f| io::copy(&mut f, out.0)).map_err(|e| BackupError::Unwritable(e.to_string()))?;
    }
    Ok((written, missing))
}
fn portable(item: ClipItem, names: &mut HashSet<String>, pictures: &mut Vec<(String, PathBuf)>) -> Option<PortableClip> {
    let mut image_name = None;
    if item.kind == ClipKind::Image {
        let path = PathBuf::from(item.image_path?);
        if !path.is_file() {
            return None;
        }
        // Its own name, so the same clip has the same one in every backup.
        let mut name = path.file_name()?.to_string_lossy().into_owned();
        if !is_safe_name(&name) || names.contains(&name) {
            name = format!("{}.png", uuid::Uuid::new_v4());
        }
        names.insert(name.clone());
        pictures.push((name.clone(), path));
        image_name = Some(name);
    }
    // A file goes in as its path: we never had what is in it.
    if item.kind == ClipKind::File && !item.text.as_deref().is_some_and(|p| Path::new(p).exists()) {
        return None;
    }
    let (text, source) = (item.text, item.source);
    Some(PortableClip { kind: item.kind, text, image_name, created_at: item.created_at, source, pinned_at: item.pinned_at })
}

#[cfg(windows)]
fn is_hidden(path: &Path) -> io::Result<bool> {
    Ok(std::os::windows::fs::MetadataExt::file_attributes(&path.symlink_metadata()?) & 2 != 0)
}
#[cfg(not(windows))]
fn is_hidden(_: &Path) -> io::Result<bool> {
    Ok(false)
}
/// What is in the folder and would be read as a document. A link counts as the file it leads to.
fn markdown_files(folder: &Path, may_be_missing: bool) -> io::Result<Vec<(String, PathBuf)>> {
    let entries = match std::fs::read_dir(folder) {
        Err(e) if may_be_missing && e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        entries => entries?,
    };
    let mut files = vec![];
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let is_markdown = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md"));
        if is_markdown && !name.starts_with('.') && !is_hidden(&path)? && path.metadata()?.is_file() {
            files.push((name, path));
        }
    }
    files.sort();
    Ok(files)
}

/// A single name, which cannot lead out of the folder it is put in.
pub fn is_safe_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', ':', '\\', '\0'])
}

/// An archive that was unpacked to be read.
#[derive(Debug)]
pub struct Bundle {
    root: PathBuf,
    pub manifest: Manifest,
}
impl Drop for Bundle {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Far more than any history holds. A small archive can claim to unpack to anything.
const MOST_BYTES: u64 = 20 << 30;
const MOST_FILES: usize = 1_000_000;
const STAGING: &str = "backup-staging";
/// What a crash left behind goes after a day.
fn sweep(container: &Path) {
    let is_old = |e: &std::fs::DirEntry| {
        let age = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
        age.is_some_and(|a| a.as_secs() > 86_400)
    };
    for entry in std::fs::read_dir(container).into_iter().flatten().flatten().filter(is_old) {
        let _ = std::fs::remove_dir_all(entry.path());
    }
}

impl Bundle {
    /// `data` is the app's own folder: from there, a picture reaches the history without being copied.
    pub fn open(file: &Path, data: &Path) -> Result<Self> {
        let container = data.join(STAGING);
        sweep(&container);
        let root = container.join(uuid::Uuid::new_v4().to_string());
        // From here on it goes again, whatever happens.
        let nothing = Manifest { format: 0, app_version: String::new(), created_at: 0.0, counts: BTreeMap::new() };
        let mut bundle = Self { root, manifest: nothing };
        unpack(file, &bundle.root).ok_or(BackupError::Unreadable)?;
        let manifest = std::fs::read(bundle.root.join(MANIFEST)).ok().and_then(|b| serde_json::from_slice(&b).ok());
        bundle.manifest = manifest.ok_or(BackupError::Unreadable)?;
        if bundle.manifest.format != Manifest::FORMAT {
            return Err(BackupError::OtherFormat(bundle.manifest.format));
        }
        Ok(bundle)
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn categories(&self) -> BTreeSet<Category> {
        self.manifest.counts.keys().copied().collect()
    }
    pub fn file(&self, category: Category) -> Option<Vec<u8>> {
        std::fs::read(self.root.join(category.place())).ok()
    }
    pub fn learning(&self, part: Learning) -> Option<String> {
        std::fs::read_to_string(self.root.join(part.place())).ok()
    }
    /// Name and text of each document of a folder. One that is no text is left out.
    pub fn documents(&self, category: Category) -> Vec<(String, String)> {
        let files = markdown_files(&self.root.join(category.place()), true).unwrap_or_default();
        files.into_iter().filter_map(|(name, path)| Some((name, std::fs::read_to_string(path).ok()?))).collect()
    }
    /// Read as they are asked for: a history may be larger than the memory.
    pub fn clips(&self) -> impl Iterator<Item = PortableClip> {
        let file = File::open(self.root.join(CLIPS)).ok();
        let lines = file.into_iter().flat_map(|f| BufReader::new(f).split(b'\n')).map_while(io::Result::ok);
        lines.filter_map(|line| serde_json::from_slice(&line).ok())
    }
    /// The clips as the history keeps them, their pictures still in here. What names nothing on this PC is dropped.
    pub fn clip_items(&self) -> impl Iterator<Item = ClipItem> + '_ {
        self.clips().filter_map(|c| {
            let mut item = ClipItem {
                id: uuid::Uuid::new_v4().to_string(),
                kind: c.kind,
                text: None,
                image_path: None,
                created_at: c.created_at,
                source: c.source,
                pinned_at: c.pinned_at,
            };
            match c.kind {
                ClipKind::Text => item.text = Some(c.text?),
                ClipKind::File => item.text = Some(c.text.filter(|p| Path::new(p).exists())?),
                ClipKind::Image => {
                    let path = self.root.join(PICTURES).join(c.image_name.filter(|n| is_safe_name(n))?);
                    item.image_path = Some(path.is_file().then(|| path.to_string_lossy().into_owned())?);
                }
            }
            Some(item)
        })
    }
}

/// Leaves out what would land outside, and refuses an archive with a link in it.
fn unpack(file: &Path, root: &Path) -> Option<()> {
    let packed = file.metadata().ok()?.len();
    let mut zip = ZipArchive::new(BufReader::new(File::open(file).ok()?)).ok()?;
    if zip.len() > MOST_FILES {
        return None;
    }
    // Text gets smaller by some dozen times when it is packed, and pictures hardly at all.
    let mut left = MOST_BYTES.min(packed.saturating_mul(200) + (256 << 20));
    std::fs::create_dir_all(root).ok()?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).ok()?;
        if entry.is_symlink() {
            return None;
        }
        let name = entry.name().trim_end_matches('/').to_owned();
        if !name.split('/').all(is_safe_name) {
            continue;
        }
        let path = root.join(&name);
        if entry.is_dir() {
            std::fs::create_dir_all(path).ok()?;
            continue;
        }
        std::fs::create_dir_all(path.parent()?).ok()?;
        let written = io::copy(&mut (&mut entry).take(left + 1), &mut File::create(path).ok()?).ok()?;
        left = left.checked_sub(written)?;
    }
    Some(())
}
