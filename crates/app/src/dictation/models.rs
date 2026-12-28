//! The models on this PC: fetching one when asked to, taking it away again, and the program that holds the one in use.

use crate::Core;
use ajar_core::dictation::wire::Request;
use ajar_core::dictation::{Failure, Model};
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::speech::Transcriber;
use ajar_platform::{NetError, Platform};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

const LOCK: &str = ".download-lock";
/// Before the name of a folder something is being fetched into.
const STAGING: &str = ".fetch-";

pub(crate) struct Models {
    root: PathBuf,
    pub installed: BTreeSet<Model>,
    /// What each takes on the disk, once it was measured.
    pub sizes: BTreeMap<Model, u64>,
    pub downloading: Option<Download>,
    pub removing: Option<Model>,
    pub is_transcribing: bool,
    worker: Option<Arc<dyn Transcriber>>,
    loaded: Option<Model>,
    /// Counts the uses, so that only the last one's rest ends it.
    turn: u64,
}
pub(crate) struct Download {
    pub model: Model,
    /// Bytes that came, of how many.
    pub progress: Option<(u64, u64)>,
    stop: Arc<AtomicBool>,
}

impl Models {
    pub fn new(root: PathBuf) -> Self {
        let mut models = Self {
            root,
            installed: BTreeSet::new(),
            sizes: BTreeMap::new(),
            downloading: None,
            removing: None,
            is_transcribing: false,
            worker: None,
            loaded: None,
            turn: 0,
        };
        models.look();
        models
    }
    /// Installed is what has all its files.
    fn look(&mut self) {
        let is_whole = |m: &Model| m.files().iter().all(|f| self.folder(*m).join(f).is_file());
        self.installed = Model::ALL.into_iter().filter(is_whole).collect();
        self.sizes.retain(|m, _| self.installed.contains(m));
    }
    fn folder(&self, model: Model) -> PathBuf {
        self.root.join(model.folder_name())
    }
    pub fn stop_download(&self) {
        if let Some(d) = &self.downloading {
            d.stop.store(true, SeqCst);
        }
    }
    /// The program goes, and the memory of its model with it.
    pub fn release(&mut self) {
        (self.turn, self.loaded) = (self.turn + 1, None);
        if let Some(worker) = self.worker.take() {
            std::thread::spawn(move || worker.end());
        }
    }
    /// For when we go.
    pub fn end(&mut self) {
        self.stop_download();
        if let Some(worker) = self.worker.take() {
            worker.end();
        }
    }
}

impl Core {
    pub(crate) fn dictation_model(&self) -> Model {
        Model::from_raw(self.defaults.str(Key::DictationModel))
    }
    pub(crate) fn has_dictation_model(&self) -> bool {
        self.dictation.models.installed.contains(&self.dictation_model())
    }
    pub(crate) fn look_at_models(&mut self) {
        self.dictation.models.look();
        let models = &self.dictation.models;
        let unknown: Vec<_> = models.installed.iter().filter(|m| !models.sizes.contains_key(m)).map(|m| (*m, models.folder(*m))).collect();
        if !unknown.is_empty() {
            self.background(
                |_| unknown.into_iter().map(|(m, folder)| (m, size(&folder))).collect::<Vec<_>>(),
                |c, sizes| c.dictation.models.sizes.extend(sizes.into_iter().filter(|s| c.dictation.models.installed.contains(&s.0))),
            );
        }
    }
    pub(crate) fn download_model(&mut self, model: Model) {
        let models = &mut self.dictation.models;
        if models.installed.contains(&model) {
            return;
        }
        if models.downloading.is_some() || models.removing == Some(model) {
            return self.report(&Failure::Busy.message());
        }
        let stop = Arc::new(AtomicBool::new(false));
        models.downloading = Some(Download { model, progress: None, stop: stop.clone() });
        let (root, app) = (models.root.clone(), self.cx.app.clone());
        self.background(
            move |p| {
                let done = fetch(p, model.archive(), model, &root, &stop, &|came, all| {
                    if let Some(app) = app.upgrade() {
                        app.with(|c| c.dictation.models.downloading.iter_mut().for_each(|d| d.progress = Some((came, all))));
                    }
                });
                if stop.load(SeqCst) { Ok(()) } else { done }
            },
            |c, done| {
                c.dictation.models.downloading = None;
                c.look_at_models();
                if let Err(why) = done {
                    c.report(&why);
                }
            },
        );
    }
    pub(crate) fn remove_model(&mut self, model: Model) {
        let models = &mut self.dictation.models;
        if models.is_transcribing || models.removing.is_some() || models.downloading.as_ref().is_some_and(|d| d.model == model) {
            return self.report(&Failure::Busy.message());
        }
        models.removing = Some(model);
        let worker = if models.loaded == Some(model) { models.worker.take() } else { None };
        let folder = models.folder(model);
        self.background(
            move |_| {
                // Windows deletes nothing that is still open.
                if let Some(worker) = worker {
                    worker.end();
                }
                if folder.exists() { std::fs::remove_dir_all(folder) } else { Ok(()) }
            },
            |c, done| {
                c.dictation.models.removing = None;
                c.look_at_models();
                if done.is_err() {
                    c.report(&tr!("The model couldn’t be removed."));
                }
            },
        );
    }
    /// One recording at a time; `then` hears what was said, or why that can't be told.
    pub(super) fn transcribe(&mut self, samples: Vec<f32>, then: impl FnOnce(&mut Core, Result<String, Failure>) + Send + 'static) {
        let model = self.dictation_model();
        let language = self.defaults.opt_str(Key::DictationLanguage).filter(|_| model.is_qwen()).map(str::to_owned);
        let models = &mut self.dictation.models;
        if models.is_transcribing || models.removing == Some(model) {
            return then(self, Err(Failure::Busy));
        }
        if !models.installed.contains(&model) {
            return then(self, Err(Failure::NotInstalled));
        }
        if models.loaded != Some(model) {
            models.release();
        }
        (models.is_transcribing, models.turn) = (true, models.turn + 1);
        let (turn, worker) = (models.turn, models.worker.clone());
        let request = Request { id: Uuid::new_v4(), model, directory: models.folder(model), sample_count: samples.len(), language };
        let app = self.cx.app.clone();
        self.background(
            move |p| {
                let worker = match worker {
                    Some(worker) => worker,
                    None => {
                        let new = p.transcriber().map_err(|_| Failure::Unavailable)?;
                        // Known to the others before it is busy, or nobody could stop it.
                        let is_wanted = app.upgrade().is_some_and(|a| a.with(|c| c.dictation.models.keep(turn, model, new.clone())));
                        if !is_wanted {
                            new.end();
                            return Err(Failure::Unavailable);
                        }
                        new
                    }
                };
                worker.transcribe(&samples, &request)
            },
            move |c, said| {
                let models = &mut c.dictation.models;
                models.is_transcribing = false;
                if models.turn == turn {
                    if said.is_err() {
                        models.release();
                    }
                    c.release_model_later();
                }
                then(c, said);
            },
        );
    }
    /// The model stays in memory for a while, as the next recording may come soon.
    pub(super) fn release_model_later(&mut self) {
        let models = &mut self.dictation.models;
        let minutes = self.defaults.int(Key::DictationIdleRelease);
        if models.worker.is_none() || models.is_transcribing {
            return;
        }
        models.turn += 1;
        let turn = models.turn;
        if minutes > 0 {
            self.later(Duration::from_secs(minutes as u64 * 60), move |c| {
                if c.dictation.models.turn == turn {
                    c.dictation.models.release();
                }
            });
        }
    }
}
impl Models {
    fn keep(&mut self, turn: u64, model: Model, worker: Arc<dyn Transcriber>) -> bool {
        let is_wanted = self.turn == turn;
        if is_wanted {
            (self.worker, self.loaded) = (Some(worker), Some(model));
        }
        is_wanted
    }
}

fn size(folder: &Path) -> u64 {
    let Ok(all) = std::fs::read_dir(folder) else { return 0 };
    all.flatten().map(|e| e.metadata().map_or(0, |m| if m.is_dir() { size(&e.path()) } else { m.len() })).sum()
}

type Archive = (&'static str, u64, &'static str);
/// The model's folder appears whole or not at all.
pub(crate) fn fetch(
    p: &dyn Platform,
    (url, bytes, sum): Archive,
    model: Model,
    root: &Path,
    stop: &AtomicBool,
    came: &dyn Fn(u64, u64),
) -> Result<(), String> {
    let broken = |e: std::io::Error| tr!("The model couldn’t be saved: %@", e.to_string());
    std::fs::create_dir_all(root).map_err(broken)?;
    let lock = File::create(root.join(LOCK)).map_err(broken)?;
    // Another copy of the app may be at it.
    lock.try_lock().map_err(|_| tr!("Wait for the current model download to finish."))?;
    for old in std::fs::read_dir(root).map_err(broken)?.flatten() {
        if old.file_name().to_string_lossy().starts_with(STAGING) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    let staging = root.join(format!("{STAGING}{}", Uuid::new_v4()));
    let done = (|| {
        std::fs::create_dir(&staging).map_err(broken)?;
        let archive = staging.join("archive");
        came(0, bytes);
        let mut told = Instant::now();
        p.save_file(url, &archive, bytes, stop, &mut |there| {
            if there >= bytes || told.elapsed() > Duration::from_millis(100) {
                told = Instant::now();
                came(there.min(bytes), bytes);
            }
        })
        .map_err(|e| match e {
            NetError::Offline => tr!("There is no internet connection."),
            _ => tr!("The download failed. Try again."),
        })?;
        if sum_of(&archive).map_err(broken)? != sum {
            return Err(tr!("The download is damaged."));
        }
        let ready = staging.join("model");
        unpack(&archive, model, &ready, stop).map_err(broken)?;
        if stop.load(SeqCst) || !model.files().iter().all(|f| ready.join(f).is_file()) {
            return Err(tr!("The download is damaged."));
        }
        let place = root.join(model.folder_name());
        if place.exists() {
            std::fs::remove_dir_all(&place).map_err(broken)?;
        }
        std::fs::rename(ready, place).map_err(broken)
    })();
    let _ = std::fs::remove_dir_all(staging);
    done
}
fn sum_of(file: &Path) -> std::io::Result<String> {
    let (mut from, mut sum, mut part) = (File::open(file)?, Sha256::new(), vec![0; 1 << 20]);
    loop {
        match from.read(&mut part)? {
            0 => return Ok(sum.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => sum.update(&part[..n]),
        }
    }
}
/// Only the files the model needs come out, so nothing else in the archive can land anywhere.
fn unpack(archive: &Path, model: Model, to: &Path, stop: &AtomicBool) -> std::io::Result<()> {
    let from = bzip2::read::BzDecoder::new(BufReader::with_capacity(1 << 20, File::open(archive)?));
    for entry in tar::Archive::new(from).entries()? {
        let mut entry = entry?;
        let path = entry.path()?.to_string_lossy().replace('\\', "/");
        // Everything lies in one folder named after the release.
        let name = path.trim_start_matches("./").split_once('/').map(|p| p.1.to_owned());
        let Some(name) = name.filter(|n| model.files().contains(&n.as_str()) && entry.header().entry_type().is_file()) else { continue };
        let place = to.join(name);
        std::fs::create_dir_all(place.parent().unwrap_or(to))?;
        let (mut file, mut part) = (File::create(place)?, vec![0; 1 << 20]);
        loop {
            if stop.load(SeqCst) {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            match entry.read(&mut part)? {
                0 => break,
                n => file.write_all(&part[..n])?,
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ajar_platform::fake::Fake;
    use std::sync::Mutex;

    const URL: &str = "https://example.com/model.tar.bz2";

    /// An archive as the releases have it: one folder, with more in it than the model needs.
    fn archive(model: Model, extra: &[&str]) -> Vec<u8> {
        let mut tar = tar::Builder::new(bzip2::write::BzEncoder::new(vec![], bzip2::Compression::fast()));
        for name in model.files().iter().chain(extra) {
            let mut head = tar::Header::new_gnu();
            head.set_size(name.len() as u64);
            head.set_mode(0o644);
            // Written by hand, for the library itself refuses to go up.
            let path = format!("release/{name}");
            head.as_old_mut().name[..path.len()].copy_from_slice(path.as_bytes());
            head.set_cksum();
            tar.append(&head, name.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap()
    }
    struct Place {
        dir: tempfile::TempDir,
        fake: Fake,
        told: Mutex<Vec<(u64, u64)>>,
    }
    impl Place {
        fn with(bytes: Vec<u8>) -> Self {
            let fake = Fake::default();
            fake.pages.lock().unwrap().insert(URL.into(), bytes);
            Self { dir: tempfile::tempdir().unwrap(), fake, told: Mutex::default() }
        }
        fn root(&self) -> PathBuf {
            self.dir.path().join("Dictation")
        }
        fn fetch(&self, model: Model, sum: Option<&str>, stop: &AtomicBool) -> Result<(), String> {
            let bytes = self.fake.pages.lock().unwrap()[URL].clone();
            let real: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
            let sum = Box::leak(sum.map_or(real, str::to_owned).into_boxed_str());
            fetch(&self.fake, (URL, bytes.len() as u64, sum), model, &self.root(), stop, &|came, all| self.told.lock().unwrap().push((came, all)))
        }
        fn there(&self) -> Vec<String> {
            let mut all: Vec<String> = std::fs::read_dir(self.root()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            all.sort();
            all
        }
    }

    #[test]
    fn progress_rises_to_the_whole_size_and_the_model_installs_whole() {
        for model in [Model::Redux, Model::QwenSmall] {
            let place = Place::with(archive(model, &["test_wavs/en.wav", "README.md", "../../up"]));
            place.fetch(model, None, &AtomicBool::new(false)).unwrap();
            let told = place.told.lock().unwrap();
            assert!(told.is_sorted() && told[0].0 == 0 && told.last().is_some_and(|t| t.0 == t.1));
            assert_eq!(place.there(), [LOCK.to_owned(), model.folder_name()]);
            let models = Models::new(place.root());
            assert_eq!(models.installed, [model].into());
            // Nothing else came out of the archive.
            assert_eq!(size(&models.folder(model)), model.files().iter().map(|f| f.len() as u64).sum::<u64>());
            assert!(!place.dir.path().join("up").exists());
        }
    }
    #[test]
    fn what_is_damaged_or_incomplete_installs_nothing() {
        let place = Place::with(archive(Model::Redux, &[]));
        assert!(place.fetch(Model::Redux, Some("0"), &AtomicBool::new(false)).is_err());
        assert_eq!(place.there(), [LOCK]);
        // One that is whole, but another model's.
        assert!(place.fetch(Model::QwenSmall, None, &AtomicBool::new(false)).is_err());
        assert_eq!(place.there(), [LOCK]);
    }
    #[test]
    fn cancelling_clears_what_came_and_leaves_everything_else() {
        let place = Place::with(archive(Model::Redux, &[]));
        let (own, stale) = (place.root().join("notes.txt"), place.root().join(format!("{STAGING}old")));
        std::fs::create_dir_all(&stale).unwrap();
        std::fs::write(&own, "mine").unwrap();
        place.fake.speech.waits.store(true, SeqCst);
        assert!(place.fetch(Model::Redux, None, &AtomicBool::new(true)).is_err());
        assert_eq!(place.there(), [LOCK, "notes.txt"]);
        // Halfway there it was told how far it came.
        assert!(place.told.lock().unwrap().len() < 3);
    }
    #[test]
    fn one_download_at_a_time_holds_a_folder() {
        let place = Place::with(archive(Model::Redux, &[]));
        std::fs::create_dir_all(place.root()).unwrap();
        let other = File::create(place.root().join(LOCK)).unwrap();
        other.try_lock().unwrap();
        let said = place.fetch(Model::Redux, None, &AtomicBool::new(false)).unwrap_err();
        assert!(said.contains("Wait for"), "{said}");
        drop(other);
        place.fetch(Model::Redux, None, &AtomicBool::new(false)).unwrap();
    }
}
