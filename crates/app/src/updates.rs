//! Newer versions of this app: looking for one twice a day, offering it in a pill, and putting it in place on the way out.

use crate::dialog::{Dialog, Role, Tone};
use crate::view::{Glyph, Pill};
use crate::{store, App, Core};
use ajar_core::settings::Key;
use ajar_core::updates::{is_signed, newest, AppVersion, Channel, Release};
use ajar_core::{brand, tr};
use ajar_platform::{Fetch, NetError, Platform};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

pub fn feed() -> String {
    format!("{}/releases?per_page=20", brand::REPOSITORY.replacen("github.com", "api.github.com/repos", 1))
}
/// Counted from the last check, so a new start asks nobody again.
const REFRESH: f64 = 12.0 * 3600.0;
/// Sooner after a failure, as the PC may just have been offline.
const RETRY: f64 = 2.0 * 3600.0;
/// The first check stays clear of the rush after signing in.
pub(crate) const STARTUP: Duration = Duration::from_secs(30);
const CHECKS: &str = "update-check.json";
const PROGRAM: &str = "ajar.exe";
/// Marks the portable copy. The archive carries it, an installed copy must not get it.
const PORTABLE: &str = "portable";
/// What an update put beside the program, a name a line. The uninstaller knows only its own version's files and reads it.
const LIST: &str = ".ajar-files";

/// Where this copy came from. Without one, or without a key, it is a local build that never updates itself.
#[derive(Clone, Debug)]
pub struct Origin {
    pub channel: Channel,
    /// The public half of the release key.
    pub key: Option<[u8; 32]>,
    /// The folder the program lies in.
    pub folder: PathBuf,
    pub arch: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
enum Failure {
    Download(String),
    Extract(String),
    NoApp,
    Identity,
    Replace(String),
}
impl Failure {
    fn message(&self) -> String {
        let elsewhere = || tr!("Nothing was installed. Download the release from GitHub instead, so you can check it yourself.");
        match self {
            Self::Download(why) => tr!("The download did not finish. %@", why),
            Self::Extract(why) => tr!("The downloaded archive could not be expanded. %@", why),
            Self::NoApp => tr!("The downloaded archive does not contain %@.", brand::NAME),
            Self::Identity => format!("{} {}", tr!("The downloaded app is not signed by the identity this copy was signed with."), elsewhere()),
            Self::Replace(why) => {
                let hint = tr!("Nothing was installed. This usually means the folder of the app is not writable by your account.");
                format!("{} {hint}", tr!("%@ could not be replaced. %@", brand::NAME, why))
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// How much of the whole is here.
    Downloading(f64),
    Extracting,
    Verifying,
}
#[derive(Debug, Clone, PartialEq, Default)]
enum Stage {
    #[default]
    Idle,
    Checking,
    Available(Release),
    Installing(Release, Phase),
    Ready,
    Failed(Failure),
}

/// An archive that was found to be ours. Only these very bytes are installed.
struct Staged {
    archive: PathBuf,
    hash: [u8; 32],
    version: AppVersion,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    last_checked_at: Option<f64>,
    /// The newest release, whether or not it is newer than this one.
    latest: Option<Release>,
    /// What was put in place, for the next start to tell.
    installed_version: Option<AppVersion>,
}

pub(crate) struct Updates {
    origin: Option<(Origin, [u8; 32])>,
    running: Option<AppVersion>,
    cache: PathBuf,
    kept: Kept,
    stage: Stage,
    in_flight: u32,
    /// Offered unasked only once per version and start.
    announced: Option<AppVersion>,
    /// Moves when the automatic checks start or stop, so that older ones end.
    turn: u64,
    stop: Arc<AtomicBool>,
    /// Counts the downloads. A cancelled one may still be busy, so each has a folder of its own.
    attempt: u32,
    staged: Option<Staged>,
    /// The program's size and age at the start: another install meanwhile must not be undone.
    program: Option<(u64, SystemTime)>,
}
impl Updates {
    pub fn new(data: &store::DataDir, version: &str) -> Self {
        let cache = data.cache().to_path_buf();
        let kept = std::fs::read(cache.join(CHECKS)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let origin = data.origin.clone().filter(|o| o.channel.updates_itself()).and_then(|o| Some((o.clone(), o.key?)));
        let program = origin.as_ref().and_then(|o| stamp(&o.0.folder));
        if let Some((o, _)) = &origin {
            clear(&o.folder);
            let _ = std::fs::remove_dir_all(cache.join("Updates"));
        }
        Self {
            origin,
            running: AppVersion::parse(version),
            cache,
            kept,
            stage: Stage::Idle,
            in_flight: 0,
            announced: None,
            turn: 0,
            stop: Default::default(),
            attempt: 0,
            staged: None,
            program,
        }
    }
    pub fn updates_itself(&self) -> bool {
        self.origin.is_some() && self.running.is_some()
    }
    /// Newer than this one.
    fn offer(&self) -> Option<&Release> {
        self.kept.latest.as_ref().filter(|r| self.running.is_some_and(|v| r.version > v))
    }
    fn save(&self) {
        if let Ok(text) = serde_json::to_vec(&self.kept) {
            let _ = store::replace(&self.cache.join(CHECKS), &text);
        }
    }
    pub fn pill(&self) -> Option<Pill> {
        let pill = |tone, glyph, title: String, action: Option<String>, close: String| Some(Pill { tone, glyph, title, detail: None, action, close });
        match &self.stage {
            Stage::Idle | Stage::Checking => None,
            Stage::Available(r) => pill("progress", Glyph::Symbol("arrow.down.circle"), format!("v{}", r.version), Some(tr!("Update")), tr!("Later")),
            Stage::Installing(_, Phase::Downloading(part)) => {
                // Whole steps, so that the palette is drawn a hundred times at most.
                let percent = (part * 100.0).floor().clamp(0.0, 100.0);
                let mut pill = pill("progress", Glyph::Ring(percent / 100.0), tr!("Downloading…"), None, tr!("Cancel"));
                pill.iter_mut().for_each(|p| p.detail = Some(format!("{percent}%")));
                pill
            }
            Stage::Installing(_, Phase::Extracting) => pill("progress", Glyph::Spinner, tr!("Expanding…"), None, tr!("Cancel")),
            Stage::Installing(_, Phase::Verifying) => pill("progress", Glyph::Spinner, tr!("Verifying…"), None, tr!("Cancel")),
            Stage::Ready => pill("success", Glyph::Symbol("checkmark.circle.fill"), tr!("Update ready"), Some(tr!("Relaunch")), tr!("Later")),
            Stage::Failed(_) => {
                pill("destructive", Glyph::Symbol("exclamationmark.circle.fill"), tr!("Update failed"), Some(tr!("Details")), tr!("Close"))
            }
        }
    }
}

impl Core {
    /// The line in Settings › About.
    pub fn update_status(&self) -> String {
        let u = &self.updates;
        if !u.updates_itself() {
            tr!("This is a local build — rebuild it to move it forward.")
        } else if u.in_flight > 0 {
            tr!("Checking for updates…")
        } else if let Some(r) = u.offer() {
            tr!("Version %@ is available", r.version.to_string())
        } else if let Some(at) = u.kept.last_checked_at {
            tr!("Last checked %@", self.time_of(at))
        } else {
            tr!("Not checked yet")
        }
    }
    pub(crate) fn is_checking_for_updates(&self) -> bool {
        self.updates.in_flight > 0
    }
    pub(crate) fn update_setting_changed(&mut self, key: Key) {
        if key == Key::AutomaticallyCheckForUpdates {
            self.apply_update_checks(STARTUP);
        }
    }
    /// Starts the automatic checks, or ends them with whatever they were just asking.
    pub fn apply_update_checks(&mut self, after: Duration) {
        self.updates.turn += 1;
        if self.updates.updates_itself() && self.defaults.bool(Key::AutomaticallyCheckForUpdates) {
            let turn = self.updates.turn;
            self.later(after, move |c| c.advance_updates(turn));
        }
    }
    fn advance_updates(&mut self, turn: u64) {
        if self.updates.turn != turn {
            return;
        }
        // Not below zero, so that a check stamped in the future can't stop them for good.
        let age = self.updates.kept.last_checked_at.map_or(f64::INFINITY, |at| (self.now() - at).max(0.0));
        if age < REFRESH {
            return self.rest_updates(turn, REFRESH - age);
        }
        self.ask_for_releases(Some(turn), move |c, answered| c.rest_updates(turn, if answered { REFRESH } else { RETRY }));
    }
    fn rest_updates(&mut self, turn: u64, seconds: f64) {
        if self.updates.turn != turn {
            return;
        }
        if let Some(release) = self.updates.offer().filter(|r| self.updates.announced != Some(r.version)).cloned() {
            self.updates.announced = Some(release.version);
            let is_free = matches!(self.updates.stage, Stage::Idle | Stage::Available(_) | Stage::Failed(_));
            if is_free && self.updates.staged.is_none() {
                self.updates.stage = Stage::Available(release);
            }
        }
        self.later(Duration::from_secs_f64(seconds), move |c| c.advance_updates(turn));
    }
    /// `turn` is of an automatic check, whose answer counts only while they are still wanted.
    fn ask_for_releases(&mut self, turn: Option<u64>, then: impl FnOnce(&mut Core, bool) + Send + 'static) {
        let Some((origin, _)) = &self.updates.origin else { return then(self, false) };
        let (channel, arch) = (origin.channel, origin.arch);
        self.updates.in_flight += 1;
        self.background(
            |p| p.fetch(&request(&feed())).ok().filter(|r| r.status == 200),
            move |c, reply| {
                c.updates.in_flight -= 1;
                if turn.is_some_and(|t| t != c.updates.turn) {
                    return;
                }
                if let Some(reply) = &reply {
                    c.updates.kept.latest = newest(&reply.body, channel, brand::NAME, arch);
                    c.updates.kept.last_checked_at = Some(c.now());
                    c.updates.save();
                }
                then(c, reply.is_some());
            },
        );
    }

    /// Someone asks. What is under way is shown rather than offered anew, which would throw it away.
    pub(crate) fn check_for_updates(&mut self) {
        if !self.updates.updates_itself() {
            return self.hud("neutral", &tr!("This is a local build — rebuild it to move it forward."));
        }
        if self.updates.staged.is_some() {
            self.updates.stage = Stage::Ready;
        }
        match self.updates.stage {
            Stage::Installing(..) | Stage::Ready => self.show_update_pill(),
            Stage::Checking => {}
            Stage::Idle | Stage::Available(_) | Stage::Failed(_) => {
                self.updates.stage = Stage::Checking;
                self.hud("progress", &tr!("Checking for updates…"));
                self.ask_for_releases(None, |c, answered| {
                    if let Some(release) = c.updates.offer().cloned() {
                        c.cx.host.emit("hud", "hud", json!({ "gone": true }));
                        c.updates.stage = Stage::Available(release);
                        return c.show_update_pill();
                    }
                    c.updates.stage = Stage::Idle;
                    if answered {
                        c.hud("success", &tr!("%@ is up to date", brand::NAME));
                    } else {
                        c.hud("danger", &tr!("%@ could not reach GitHub.", brand::NAME));
                    }
                });
            }
        }
    }
    fn show_update_pill(&mut self) {
        if !self.palette.is_visible() {
            self.show_launcher();
        }
    }

    /// The pill's own button.
    pub(crate) fn act_on_update(&mut self) {
        match &self.updates.stage {
            Stage::Available(_) => self.install_update(),
            Stage::Ready => self.cx.host.relaunch(),
            Stage::Failed(why) => {
                let dialog = Dialog::confirm(tr!("Update failed"), tr!("Try Again"), Role::Standard).message(why.message()).symbol("arrow.down.circle", Tone::Danger);
                self.confirm(dialog, |c| {
                    if matches!(c.updates.stage, Stage::Failed(_)) {
                        c.install_update();
                    }
                });
            }
            _ => {}
        }
    }
    /// Means later: the offer comes back with the next start, and what is ready is still put in place on quitting.
    pub(crate) fn dismiss_update(&mut self) {
        match &self.updates.stage {
            Stage::Installing(release, _) => {
                self.updates.stop.store(true, SeqCst);
                self.updates.stage = Stage::Available(release.clone());
            }
            Stage::Available(_) | Stage::Ready | Stage::Failed(_) => self.updates.stage = Stage::Idle,
            Stage::Idle | Stage::Checking => {}
        }
    }
    fn install_update(&mut self) {
        let release = match &self.updates.stage {
            Stage::Available(r) => Some(r.clone()),
            _ => self.updates.offer().cloned(),
        };
        let (Some(release), Some((origin, key))) = (release, self.updates.origin.clone()) else { return };
        let stop = Arc::new(AtomicBool::new(false));
        self.updates.stop = stop.clone();
        self.updates.staged = None;
        self.updates.stage = Stage::Installing(release.clone(), Phase::Downloading(0.0));
        self.updates.attempt += 1;
        let (app, folder) = (self.cx.app.clone(), self.updates.cache.join("Updates").join(self.updates.attempt.to_string()));
        let (mine, version) = (stop.clone(), release.version);
        let tell = {
            let (release, stop) = (release.clone(), stop.clone());
            move |phase| {
                if let Some(app) = app.upgrade() {
                    app.with(|c| {
                        if !stop.load(SeqCst) {
                            c.updates.stage = Stage::Installing(release.clone(), phase);
                        }
                    });
                }
            }
        };
        self.background(
            move |p| prepare(p, &release, &origin.folder, &folder, &key, &stop, &tell),
            move |c, done| {
                // Cancelled, and perhaps begun again since.
                if mine.load(SeqCst) {
                    return;
                }
                match done {
                    Ok((archive, hash)) => {
                        c.updates.staged = Some(Staged { archive, hash, version });
                        c.updates.stage = Stage::Ready;
                    }
                    Err(why) => c.updates.stage = Stage::Failed(why),
                }
            },
        );
    }

    /// Tells once whether the last update got its place.
    pub(crate) fn report_update(&mut self) {
        let (Some(put), Some(running)) = (self.updates.kept.installed_version.take(), self.updates.running) else { return };
        self.updates.save();
        if put == running {
            self.hud("success", &tr!("Updated to %@ %@", brand::NAME, put.to_string()));
        } else if put > running {
            self.hud("danger", &tr!("%@ %@ could not be installed. Check for updates to try again.", brand::NAME, put.to_string()));
        }
    }
}

impl App {
    /// The last thing before we go: a program can't change while it is still at work.
    pub fn install_staged_update(&self) {
        let staged = self.with(|c| {
            let staged = c.updates.staged.take()?;
            // From here on it counts as tried, and the next start tells how it went.
            c.updates.kept.installed_version = Some(staged.version);
            c.updates.save();
            Some((staged, c.updates.origin.clone()?.0.folder, c.updates.program))
        });
        let Some((staged, folder, program)) = staged else { return };
        if stamp(&folder) == program && place(&staged, &folder).is_ok() {
            self.platform().installed_update(&folder, &staged.version.to_string());
        }
        let _ = std::fs::remove_file(&staged.archive);
    }
}

fn request(url: &str) -> Fetch {
    Fetch { url: url.into(), agent: brand::NAME.into(), if_modified_since: None, timeout: Duration::from_secs(20) }
}

/// Everything short of the change itself. A folder that can't be written to is told now, as nobody could later.
fn prepare(
    p: &dyn Platform,
    release: &Release,
    program: &Path,
    folder: &Path,
    key: &[u8; 32],
    stop: &AtomicBool,
    tell: &dyn Fn(Phase),
) -> Result<(PathBuf, [u8; 32]), Failure> {
    let probe = program.join(".ajar-update");
    std::fs::write(&probe, b"").map_err(|_| Failure::Replace(program.display().to_string()))?;
    let _ = std::fs::remove_file(probe);
    let broken = |e: std::io::Error| Failure::Extract(e.to_string());
    std::fs::create_dir_all(folder).map_err(broken)?;
    let archive = folder.join(&release.asset);
    let lost = |e| {
        Failure::Download(match e {
            NetError::Offline => tr!("There is no internet connection."),
            _ => tr!("%@ could not reach GitHub.", brand::NAME),
        })
    };
    let mut last = 0;
    p.save_file(&release.url, &archive, release.size, stop, &mut |came| {
        let percent = came * 100 / release.size.max(1);
        if percent > last {
            last = percent;
            tell(Phase::Downloading(came as f64 / release.size as f64));
        }
    })
    .map_err(lost)?;
    let checked = (|| {
        // Told to nobody, for it was cancelled.
        if stop.load(SeqCst) {
            return Err(Failure::Download(String::new()));
        }
        tell(Phase::Verifying);
        let bytes = std::fs::read(&archive).map_err(broken)?;
        let signature = release.signature_url.as_ref().and_then(|url| p.fetch(&request(url)).ok()).map(|r| r.body).unwrap_or_default();
        if !is_signed(&release.asset, &bytes, &signature, key) {
            return Err(Failure::Identity);
        }
        tell(Phase::Extracting);
        if !files_in(&bytes).map_err(Failure::Extract)?.iter().any(|f| f.0 == PROGRAM) {
            return Err(Failure::NoApp);
        }
        Ok(Sha256::digest(&bytes).into())
    })();
    match checked {
        Ok(hash) => Ok((archive, hash)),
        Err(why) => {
            let _ = std::fs::remove_file(archive);
            Err(why)
        }
    }
}

/// What belongs beside the program. All of it lies at the top of the archive.
fn files_in(archive: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut zip = zip::ZipArchive::new(Cursor::new(archive)).map_err(|e| e.to_string())?;
    let mut files = vec![];
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = file.name().to_owned();
        if name == PORTABLE || name.starts_with('.') || name.contains(['/', '\\', ':']) {
            continue;
        }
        let mut bytes = vec![];
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        files.push((name, bytes));
    }
    // The program goes last: until then the old one still stands there whole.
    files.sort_by_key(|(name, _)| (name == PROGRAM, name.clone()));
    Ok(files)
}

/// Puts the new files where the old ones are, or leaves all as it was. Windows lets a running program be renamed, not changed.
fn place(staged: &Staged, folder: &Path) -> Result<(), String> {
    let bytes = std::fs::read(&staged.archive).map_err(|e| e.to_string())?;
    // Anything can write to the cache while the update waits.
    if <[u8; 32]>::from(Sha256::digest(&bytes)) != staged.hash {
        return Err("the archive has changed".into());
    }
    let files = files_in(&bytes)?;
    let (new, old) = (|n: &str| folder.join(format!("{n}.new")), |n: &str| folder.join(format!("{n}.old")));
    let written = files.iter().try_for_each(|(name, bytes)| write_through(&new(name), bytes));
    let mut moved = vec![];
    let done = written.and_then(|()| {
        files.iter().try_for_each(|(name, _)| {
            let place = folder.join(name);
            let _ = std::fs::remove_file(old(name));
            let had = place.exists();
            if had {
                rename(&place, &old(name))?;
            }
            moved.push((name, had));
            rename(&new(name), &place)
        })
    });
    if done.is_err() {
        for (name, had) in moved.iter().rev() {
            let _ = std::fs::remove_file(folder.join(name));
            if *had {
                let _ = rename(&old(name), &folder.join(name));
            }
        }
        files.iter().for_each(|(name, _)| drop(std::fs::remove_file(new(name))));
    } else {
        // The program itself is still open; the next start clears it away.
        files.iter().for_each(|(name, _)| drop(std::fs::remove_file(old(name))));
        let list: String = files.iter().map(|(name, _)| format!("{name}\r\n")).collect();
        let _ = std::fs::write(folder.join(LIST), list);
    }
    done.map_err(|e| e.to_string())
}
/// On the disk before anything old goes away, in case the power does.
fn write_through(to: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(to)?;
    file.write_all(bytes)?;
    file.sync_all()
}
/// A virus scanner holds a new file for a moment.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if tries < 15 && e.kind() == std::io::ErrorKind::PermissionDenied => tries += 1,
            done => return done,
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
fn clear(folder: &Path) {
    for name in [PROGRAM, "ajar-dictation.exe"] {
        let old = folder.join(format!("{name}.old"));
        if old.exists() && folder.join(name).exists() {
            let _ = std::fs::remove_file(old);
        }
    }
}
fn stamp(folder: &Path) -> Option<(u64, SystemTime)> {
    let facts = std::fs::metadata(folder.join(PROGRAM)).ok()?;
    Some((facts.len(), facts.modified().ok()?))
}
