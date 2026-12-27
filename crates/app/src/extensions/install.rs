//! Getting extensions: from the store, from GitHub, from Raycast's own folder and from any folder. And newer ones.

use super::node::{offline, search_folders};
use crate::dialog::{Dialog, Role as Verb, Tone};
use crate::settings::extensions::Draft;
use crate::Core;
use ajar_core::extensions::compat::Fit;
use ajar_core::extensions::library::{self, Installed, Library, Tile};
use ajar_core::extensions::package::{self, MOST_DOWNLOAD};
use ajar_core::extensions::source::{PackageManager, Repository, Source};
use ajar_core::extensions::store_page::{self, Listing};
use ajar_core::extensions::tools::{build_words, entry_of, from_tgz, Download, ESBUILD_VERSION};
use ajar_core::extensions::{id_of, is_id, Manifest};
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::{counted, tr};
use ajar_platform::{process, Choose, Fetch, NetError, Platform};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Where Raycast keeps what it installed, below the home folder.
const RAYCAST: [&str; 2] = [".config/raycast/extensions", ".config/raycast-x/extensions"];
const AGENT: &str = "ajar";
/// An extension's folder never holds more, but someone may name a whole repository.
const MOST_SOURCES: usize = 2000;
const MOST_SOURCE: u64 = 50 << 20;
/// The wait after the last key before the store is asked.
const TYPING: Duration = Duration::from_millis(250);

type Stop = Arc<AtomicBool>;

/// What lies over the page.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Panel {
    /// The settings of one extension.
    One(String),
    /// The choice of its icon.
    Icon(String),
    Store,
    GitHub,
    Raycast,
}
/// One that Raycast has, and we could copy.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Found {
    pub folder: PathBuf,
    pub manifest: Manifest,
    pub fit: Fit,
    pub at: f64,
}
#[derive(Default)]
pub(crate) struct Install {
    pub panel: Option<Panel>,
    /// Tells one opening of a panel from the next.
    pub shown: u64,
    pub query: String,
    /// Counts the questions, for only the last one's answer to be taken.
    asked: u64,
    pub is_searching: bool,
    pub results: Option<Result<Vec<Listing>, String>>,
    /// The one extension a link of the store's website led to.
    pub only: Option<(String, String)>,
    /// Being installed or updated right now.
    pub working: BTreeSet<String>,
    /// The one whose files the build is putting in place.
    building: Option<String>,
    pub updates: BTreeMap<String, Listing>,
    pub raycast: Vec<Found>,
    pub link: String,
    pub managers: Option<Vec<(PackageManager, PathBuf)>>,
    /// What the build does right now, and the way to stop it.
    pub build: Option<(String, Stop)>,
    pub error: Option<String>,
    pub leftover: u64,
    pub draft: Draft,
}

fn ask(p: &dyn Platform, url: String) -> Result<Vec<u8>, String> {
    let request = Fetch { url, agent: AGENT.into(), if_modified_since: None, timeout: Duration::from_secs(20) };
    match p.fetch(&request) {
        Ok(reply) => Ok(reply.body),
        Err(NetError::Offline) => Err(tr!("There is no internet connection.")),
        Err(_) => Err(tr!("The Raycast Store didn’t answer. Try again.")),
    }
}
fn damaged() -> String {
    tr!("The download is damaged.")
}

/// Puts one together in a folder that is no extension yet, so that nothing half made is ever seen. Whatever goes wrong,
/// that folder goes too. `ready` hears its id just before it takes its place.
fn made(library: &Library, name: &str, source: Source, now: f64, ready: &dyn Fn(&str), make: impl FnOnce(&Path) -> Result<PathBuf, String>) -> Result<Installed, String> {
    let work = library.making(name).map_err(|e| e.to_string())?;
    let done = make(&work).and_then(|package| {
        let id = package::manifest(&package).map_err(|e| e.0)?.id;
        if !is_id(&id) {
            return Err(tr!("Its package.json doesn’t describe an extension."));
        }
        // Whoever wrote it chose the name, and with it would come the other one's passwords and data.
        if let Some(old) = Installed::load(&library.0.join(&id)).filter(|old| !source.may_replace(&old.record.source)) {
            return Err(tr!("“%@” is already installed from somewhere else. Uninstall it first.", old.manifest.title));
        }
        ready(&id);
        library.put(&package, &id, source, now).map_err(|e| e.to_string())
    });
    let _ = std::fs::remove_dir_all(work);
    done
}
fn from_folder(library: &Library, folder: &Path, source: Source, now: f64) -> Result<Installed, String> {
    made(library, &format!("folder-{}", now as u64), source, now, &|_| {}, |work| {
        let package = work.join("package");
        package::copy(folder, &package).map_err(|e| e.0)?;
        Ok(package)
    })
}
fn from_store(p: &dyn Platform, library: &Library, l: &Listing, source: Source, now: f64) -> Result<Installed, String> {
    let bytes = p.fetch_file(&l.download, MOST_DOWNLOAD, &AtomicBool::new(false)).map_err(offline)?;
    made(library, &l.id(), source, now, &|_| {}, |work| {
        let (raw, package) = (work.join("raw"), work.join("package"));
        package::unpack(&bytes, &raw).map_err(|e| e.0)?;
        let manifest = package::copy(&package::root(&raw).ok_or_else(damaged)?, &package).map_err(|e| e.0)?;
        // The store may not hand us one extension under another's name.
        (manifest.id == l.id()).then_some(package).ok_or_else(damaged)
    })
}
/// What the build needs beside a package manager.
fn esbuild(p: &dyn Platform, tools: &Path, folders: &[String], stop: &Stop) -> Result<PathBuf, String> {
    let own = tools.join(format!("esbuild-{ESBUILD_VERSION}.exe"));
    if own.is_file() {
        return Ok(own);
    }
    // Only for the tests, which run where there is no such file.
    if let Some(found) = cfg!(debug_assertions).then(|| p.tool("esbuild", folders)).flatten() {
        return Ok(found);
    }
    let from = Download::esbuild();
    let bytes = p.fetch_file(&from.url, MOST_DOWNLOAD, stop).map_err(offline)?;
    let file = from.is(&bytes).then(|| from_tgz(&bytes, "package/esbuild.exe")).flatten().ok_or_else(damaged)?;
    std::fs::create_dir_all(tools).map_err(|e| e.to_string())?;
    crate::store::replace(&own, &file).map_err(|e| e.to_string())?;
    Ok(own)
}
/// Fetches the one folder of the repository.
fn sources(p: &dyn Platform, r: &Repository, to: &Path, stop: &Stop) -> Result<(), String> {
    let e = |s: &str| ajar_core::deeplink::encoded(s, "/");
    let branch = r.branch.as_deref().unwrap_or("HEAD");
    let tree = match &*r.folder {
        "" => e(branch),
        folder => format!("{}:{}", e(branch), e(folder)),
    };
    let request = Fetch {
        url: format!("https://api.github.com/repos/{}/{}/git/trees/{tree}?recursive=1", r.owner, r.name),
        agent: AGENT.into(),
        if_modified_since: None,
        timeout: Duration::from_secs(30),
    };
    let reply = p.fetch(&request).map_err(|e| match e {
        NetError::Status(404) => tr!("GitHub has no such folder."),
        NetError::Status(403 | 429) => tr!("GitHub refuses more questions for now. Try again in an hour."),
        e => offline(e),
    })?;
    let listed: Value = serde_json::from_slice(&reply.body).map_err(|_| damaged())?;
    let files: Vec<&str> = listed["tree"].as_array().into_iter().flatten().filter(|f| f["type"] == "blob" && f["mode"] != "120000").filter_map(|f| f["path"].as_str()).collect();
    if !files.contains(&"package.json") {
        return Err(tr!("There is no package.json in this folder."));
    }
    if listed["truncated"] == true || files.len() > MOST_SOURCES {
        return Err(tr!("This extension is too large."));
    }
    for file in files {
        let is_clean = file.split('/').all(|s| !s.is_empty() && s != "." && s != ".." && !s.contains(['\\', ':']));
        if !is_clean {
            return Err(damaged());
        }
        // The store's pictures, which no build needs, and what could make the package manager run something.
        if file.starts_with("metadata/") || PackageManager::reads(file) {
            continue;
        }
        let path = if r.folder.is_empty() { e(file) } else { format!("{}/{}", e(&r.folder), e(file)) };
        let bytes = p.fetch_file(&format!("https://raw.githubusercontent.com/{}/{}/{}/{path}", r.owner, r.name, e(branch)), MOST_SOURCE, stop);
        let place = to.join(file);
        std::fs::create_dir_all(place.parent().unwrap_or(to)).map_err(|e| e.to_string())?;
        std::fs::write(place, bytes.map_err(offline)?).map_err(|e| e.to_string())?;
    }
    Ok(())
}
/// The last lines a tool printed, which say what went wrong.
fn last(said: &str) -> String {
    let lines: Vec<&str> = said.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}
/// A program and its first words: npm of our own Node is a script for that Node.
struct Manager {
    kind: PackageManager,
    program: PathBuf,
    before: Vec<PathBuf>,
}
struct Build {
    from: Repository,
    link: String,
    manager: Manager,
    tools: PathBuf,
    folders: Vec<String>,
    stop: Stop,
}
impl Build {
    fn run(self, p: &dyn Platform, library: &Library, now: f64, step: &dyn Fn(String), ready: &dyn Fn(&str)) -> Result<Installed, String> {
        let stop = self.stop.clone();
        let is_stopped = move || stop.load(Ordering::SeqCst);
        made(library, &format!("github-{}", now as u64), Source::GitHub { link: self.link }, now, ready, |work| {
            let (source, package) = (work.join("source"), work.join("package"));
            step(tr!("Downloading…"));
            sources(p, &self.from, &source, &self.stop)?;
            let manifest = package::manifest(&source).map_err(|e| e.0)?;
            let esbuild = esbuild(p, &self.tools, &self.folders, &self.stop)?;
            step(tr!("Installing its packages with %@…", self.manager.kind.raw()));
            let version = match self.manager.kind {
                PackageManager::Yarn => process::run(&self.manager.program, &["--version".as_ref()], &source, &self.stop).map_or_else(|_| String::new(), |(_, said)| said),
                _ => String::new(),
            };
            let words = self.manager.kind.arguments_of(&version).iter().map(OsStr::new);
            let words: Vec<&OsStr> = self.manager.before.iter().map(|b| b.as_os_str()).chain(words).collect();
            let went = |done: std::io::Result<(bool, String)>, failed: String| match done {
                Ok((true, _)) => Ok(()),
                Ok((false, said)) => Err(format!("{failed}\n{}", last(&said))),
                Err(e) => Err(format!("{failed}\n{e}")),
            };
            went(process::run(&self.manager.program, &words, &source, &self.stop), tr!("%@ couldn’t install its packages.", self.manager.kind.raw()))?;
            step(tr!("Building…"));
            let entries = manifest.commands.iter().map(|c| {
                let file = entry_of(&source, &c.name).ok_or_else(|| tr!("The source of “%@” is missing.", c.title))?;
                Ok(file.strip_prefix(&source).unwrap_or(&file).to_string_lossy().replace('\\', "/"))
            });
            let entries = entries.collect::<Result<Vec<String>, String>>()?;
            // Beside its sources, for it to find the settings and packages there.
            let words = build_words(&entries, "ajar-build");
            let words: Vec<&OsStr> = words.iter().map(OsStr::new).collect();
            went(process::run(&esbuild, &words, &source, &self.stop), tr!("It couldn’t be built."))?;
            let built = source.join("ajar-build");
            std::fs::copy(source.join("package.json"), built.join("package.json")).map_err(|e| e.to_string())?;
            if source.join("assets").is_dir() {
                std::fs::rename(source.join("assets"), built.join("assets")).map_err(|e| e.to_string())?;
            }
            package::copy(&built, &package).map_err(|e| e.0)?;
            if is_stopped() {
                return Err(String::new());
            }
            Ok(package)
        })
    }
}
/// npm comes with Node, in a place that depends on whose Node it is.
fn npm_of(node: &Path) -> Option<PathBuf> {
    let folder = node.parent()?;
    ["node_modules/npm/bin/npm-cli.js", "../lib/node_modules/npm/bin/npm-cli.js"].map(|p| folder.join(p)).into_iter().find(|p| p.is_file())
}

impl Install {
    /// Its files change under it right now.
    pub fn is_busy(&self, id: &str) -> bool {
        self.working.contains(id) || self.building.as_deref() == Some(id)
    }
}
impl Panel {
    fn extension(&self) -> Option<&str> {
        match self {
            Self::One(id) | Self::Icon(id) => Some(id),
            _ => None,
        }
    }
}

impl Core {
    // ---- The panels

    pub(crate) fn show_extension_panel(&mut self, panel: Panel) {
        self.cancel_extension_build();
        self.ids += 1;
        let i = &mut self.extensions.install;
        (i.shown, i.error) = (self.ids, None);
        // What was typed for one extension is not for another.
        if i.panel.as_ref().and_then(Panel::extension) != panel.extension() {
            i.draft = Draft::default();
        }
        if panel != Panel::Store {
            i.only = None;
        }
        i.panel = Some(panel.clone());
        match panel {
            Panel::Store => self.search_store(String::new(), true),
            Panel::GitHub => self.look_for_managers(),
            Panel::Raycast => self.look_at_raycast(),
            _ => {}
        }
    }
    pub(crate) fn close_extension_panel(&mut self) {
        self.cancel_extension_build();
        let i = &mut self.extensions.install;
        // The icon was chosen from the extension's own panel.
        i.panel = match i.panel.take() {
            Some(Panel::Icon(id)) => Some(Panel::One(id)),
            _ => {
                i.draft = Draft::default();
                None
            }
        };
        (i.results, i.only, i.error, i.is_searching) = (None, None, None, false);
        i.query.clear();
        i.asked += 1;
    }
    /// Another page, or the window went: nothing half done stays.
    pub(crate) fn leave_extension_panel(&mut self) {
        while self.extensions.install.panel.is_some() {
            self.close_extension_panel();
        }
    }
    /// The page was opened, or someone came back to it.
    pub(crate) fn look_after_extensions(&mut self) {
        let library = self.extensions.library.clone();
        let now = self.now();
        self.background(move |_| library.leftovers().iter().map(|f| library::size(f)).sum::<u64>(), |c, size| c.extensions.install.leftover = size);
        if self.extensions_are_on() {
            self.look_at_raycast();
            self.look_for_updates(now);
        }
    }
    fn put_extension(&mut self, new: Installed) {
        let id = new.id().to_owned();
        // What was set and learned meanwhile is newer than what the files say.
        let mut new = new;
        if let Some(old) = self.extensions.installed.get(&id) {
            let (source, installed, fit) = (new.record.source.clone(), new.record.installed, new.record.fit);
            new.record = old.record.clone();
            (new.record.source, new.record.installed, new.record.fit) = (source, installed, fit);
            new.values = old.values.clone();
        }
        let hides: Vec<String> = match self.extensions.installed.contains_key(&id) {
            true => vec![],
            false => new.manifest.commands.iter().filter(|c| c.disabled_by_default).map(|c| ajar_core::extensions::CommandRef::new(&*id, &*c.name).entry_id()).collect(),
        };
        self.extensions.installed.insert(id.clone(), new);
        for entry in hides {
            ajar_core::launcher::stores::Visibility::set_item_visible(&mut self.defaults, &entry, false);
        }
        self.extensions.install.updates.remove(&id);
        self.extensions.pictures.forget();
        self.keep_record(&id);
        self.publish_extensions();
        self.sync_trays();
        self.schedule_extensions();
    }
    /// Does `make` in the background and takes in what comes of it.
    fn install_extension(&mut self, id: &str, title: String, make: impl FnOnce(&dyn Platform, &Library, f64) -> Result<Installed, String> + Send + 'static) {
        if !self.extensions_are_on() || !self.extensions.install.working.insert(id.to_owned()) {
            return;
        }
        let was_there = self.extensions.installed.contains_key(id);
        self.stop_extension(id);
        let (library, now, id) = (self.extensions.library.clone(), self.now(), id.to_owned());
        self.background(
            move |p| make(p, &library, now),
            move |c, done| {
                c.extensions.install.working.remove(&id);
                match done {
                    Ok(new) if c.extensions_are_on() => {
                        let title = new.manifest.title.clone();
                        c.put_extension(new);
                        c.hud("success", &if was_there { tr!("Updated %@", title) } else { tr!("Installed %@", title) });
                    }
                    Ok(_) => {}
                    Err(e) => {
                        c.schedule_extensions();
                        let title = tr!("%@ couldn’t be installed.", title);
                        c.notice(title, e, "exclamationmark.triangle", Tone::Danger);
                    }
                }
            },
        );
    }

    // ---- The store

    pub(crate) fn show_in_store(&mut self, owner: &str, extension: &str) {
        self.open_settings(Some(SettingsTab::Extensions.slug()));
        if !self.extensions_are_on() {
            return;
        }
        self.extensions.install.only = Some((owner.into(), extension.into()));
        self.show_extension_panel(Panel::Store);
    }
    pub(crate) fn search_store(&mut self, query: String, at_once: bool) {
        let i = &mut self.extensions.install;
        if !at_once && query != i.query {
            i.only = None;
        }
        i.asked += 1;
        (i.query, i.is_searching) = (query, true);
        let asked = i.asked;
        let wait = if at_once { Duration::ZERO } else { TYPING };
        self.later(wait, move |c| {
            let i = &c.extensions.install;
            if i.asked != asked || i.panel != Some(Panel::Store) {
                return;
            }
            let (only, query) = (i.only.clone(), i.query.clone());
            c.background(
                move |p| match only {
                    Some((owner, name)) => {
                        let one = ask(p, store_page::page_of(&owner, &name))?;
                        Listing::parse_one(&one).map(|l| vec![l]).ok_or_else(|| tr!("The Raycast Store’s answer couldn’t be read."))
                    }
                    None => Listing::parse_all(&ask(p, store_page::search(&query))?).ok_or_else(|| tr!("The Raycast Store’s answer couldn’t be read.")),
                },
                move |c, found| {
                    let i = &mut c.extensions.install;
                    if i.asked == asked {
                        (i.results, i.is_searching) = (Some(found), false);
                    }
                },
            );
        });
    }
    /// Whether this picture stands in the list right now.
    pub(crate) fn store_shows(&self, url: &str) -> bool {
        self.extensions.install.results.iter().flatten().flatten().any(|l| l.icon.as_deref() == Some(url))
    }
    pub(crate) fn install_listing(&mut self, l: Listing) {
        let go = |c: &mut Core, l: Listing| {
            let source = Source::Store { version: l.version.clone() };
            c.install_extension(&l.id(), l.title.clone(), move |p, library, now| from_store(p, library, &l, source, now));
        };
        if l.fit != Fit::MacOnly {
            return go(self, l);
        }
        let dialog = Dialog::confirm(tr!("%@ is made for macOS", l.title), tr!("Install Anyway"), Verb::Standard)
            .message(tr!("It says that it doesn’t run on Windows. Parts of it, or all of it, won’t work here."))
            .symbol("exclamationmark.triangle", Tone::Neutral);
        self.confirm(dialog, move |c| go(c, l));
    }
    fn look_for_updates(&mut self, now: f64) {
        let mine = self.extensions.installed.values().filter(|i| i.record.source.version().is_some());
        let all: Vec<(String, String, Source)> = mine.map(|i| (i.manifest.owner.clone(), i.manifest.name.clone(), i.record.source.clone())).collect();
        if all.is_empty() {
            return;
        }
        self.background(
            move |p| {
                let mut newer = vec![];
                for (owner, name, source) in all {
                    // One the store has no more can still be used.
                    let Ok(body) = ask(p, store_page::page_of(&owner, &name)) else { continue };
                    newer.extend(Listing::parse_one(&body).filter(|l| l.updates(&source)));
                }
                newer
            },
            move |c, newer| {
                let installed = &c.extensions.installed;
                // Installed anew while we asked: that answer is old.
                let newer = newer.into_iter().filter(|l| installed.get(&l.id()).is_some_and(|i| i.record.installed < now && l.updates(&i.record.source)));
                c.extensions.install.updates = newer.map(|l| (l.id(), l)).collect();
            },
        );
    }
    pub(crate) fn update_extension(&mut self, id: &str) {
        let Some(l) = self.extensions.install.updates.get(id).cloned() else { return };
        let version = l.version.clone();
        let source = match self.extensions.installed.get(id).map(|i| &i.record.source) {
            Some(Source::Raycast { .. }) => Source::Raycast { version },
            _ => Source::Store { version },
        };
        self.install_extension(id, l.title.clone(), move |p, library, now| from_store(p, library, &l, source, now));
    }
    pub(crate) fn update_extensions(&mut self) {
        for id in self.extensions.install.updates.keys().cloned().collect::<Vec<_>>() {
            self.update_extension(&id);
        }
    }

    // ---- Raycast's folder, and any folder

    pub(crate) fn look_at_raycast(&mut self) {
        self.background(
            |p| {
                let home = PathBuf::from(p.home_folder());
                let mut all: BTreeMap<String, Found> = BTreeMap::new();
                for folder in RAYCAST.iter().flat_map(|r| std::fs::read_dir(home.join(r)).into_iter().flatten().flatten()).map(|e| e.path()) {
                    let Ok(manifest) = package::manifest(&folder) else { continue };
                    if all.contains_key(&manifest.id) || !manifest.commands.iter().all(|c| package::built(&folder, &c.name).is_some()) {
                        continue;
                    }
                    let at = std::fs::metadata(folder.join("package.json")).and_then(|m| m.modified()).ok();
                    let at = at.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64().floor());
                    let fit = package::fit(&folder, &manifest);
                    all.insert(manifest.id.clone(), Found { folder, manifest, fit, at });
                }
                let mut all: Vec<Found> = all.into_values().collect();
                all.sort_by_key(|f| f.manifest.title.to_lowercase());
                all
            },
            |c, found| c.extensions.install.raycast = found,
        );
    }
    /// Those of Raycast's that aren't here.
    pub(crate) fn only_in_raycast(&self) -> impl Iterator<Item = &Found> {
        self.extensions.install.raycast.iter().filter(|f| !self.extensions.installed.contains_key(&f.manifest.id))
    }
    pub(crate) fn import_from_raycast(&mut self, id: &str) {
        let Some(f) = self.extensions.install.raycast.iter().find(|f| f.manifest.id == id).cloned() else { return };
        let source = Source::Raycast { version: format!("@{}", f.at) };
        self.install_extension(id, f.manifest.title.clone(), move |_, library, now| {
            made(library, &f.manifest.id, source, now, &|_| {}, |work| {
                let package = work.join("package");
                package::copy(&f.folder, &package).map_err(|e| e.0)?;
                Ok(package)
            })
        });
    }
    pub(crate) fn import_all_from_raycast(&mut self) {
        for id in self.only_in_raycast().map(|f| f.manifest.id.clone()).collect::<Vec<_>>() {
            self.import_from_raycast(&id);
        }
    }
    pub(crate) fn add_extension_folder(&mut self) {
        let how = Choose::folder(tr!("Choose a folder with a built extension."), tr!("Add"));
        self.background(
            move |p| {
                let folder = PathBuf::from(p.choose_file(&how)?);
                Some(package::manifest(&folder).map(|m| (folder, m)).map_err(|e| e.0))
            },
            |c, chosen| match chosen {
                None => {}
                Some(Ok((folder, m))) => c.install_extension(&m.id, m.title.clone(), move |_, library, now| from_folder(library, &folder, Source::Folder, now)),
                Some(Err(e)) => c.notice(tr!("This folder couldn’t be added."), e, "exclamationmark.triangle", Tone::Danger),
            },
        );
    }

    // ---- GitHub

    pub(crate) fn look_for_managers(&mut self) {
        self.extensions.install.managers = None;
        let folders = search_folders(self);
        self.background(
            move |p| PackageManager::ALL.iter().filter_map(|m| Some((*m, p.tool(m.raw(), &folders)?))).collect::<Vec<_>>(),
            |c, found| c.extensions.install.managers = Some(found),
        );
    }
    pub(crate) fn set_search_folders(&mut self, text: &str) {
        self.set_setting(Key::ExtensionSearchPaths, text.trim().into());
        self.forget_node();
        self.look_for_managers();
    }
    /// The one that was chosen, or the quickest there is.
    pub(crate) fn package_manager(&self) -> Option<&(PackageManager, PathBuf)> {
        let chosen = PackageManager::from_raw(self.defaults.str(Key::ExtensionPackageManager));
        self.extensions.install.managers.iter().flatten().find(|(m, _)| chosen.is_none_or(|c| c == *m))
    }
    pub(crate) fn build_extension(&mut self) {
        if self.extensions.install.build.is_some() || !self.extensions_are_on() {
            return;
        }
        let link = self.extensions.install.link.trim().to_owned();
        let Some(from) = Repository::parse(&link) else {
            self.extensions.install.error = Some(tr!("Enter owner/repo, or the link of an extension’s folder on GitHub."));
            return;
        };
        let stop: Stop = Arc::default();
        let found = self.package_manager().cloned();
        let i = &mut self.extensions.install;
        (i.error, i.build) = (None, Some((tr!("Looking for Node.js…"), stop.clone())));
        // Its packages' tools run in Node, whatever installs them.
        self.with_node(true, move |c, node| {
            let is_mine = |c: &Core| c.extensions.install.build.as_ref().is_some_and(|b| Arc::ptr_eq(&b.1, &stop));
            if !is_mine(c) {
                return;
            }
            let own = |node: PathBuf| Some(Manager { kind: PackageManager::Npm, before: vec![npm_of(&node)?], program: node });
            let manager = found.map(|(kind, program)| Manager { kind, program, before: vec![] }).or_else(|| own(node?));
            let Some(manager) = manager else {
                let i = &mut c.extensions.install;
                (i.build, i.error) = (None, Some(tr!("No package manager is installed. Install pnpm, Bun, Yarn or npm first.")));
                return;
            };
            let build = Build { from, link, manager, tools: c.tools_folder(), folders: search_folders(c), stop: stop.clone() };
            let (library, now, app) = (c.extensions.library.clone(), c.now(), c.cx.app.clone());
            let of = stop.clone();
            let ready = {
                let app = app.clone();
                // What runs of an older one goes before its files do, and nothing starts until the new ones are there.
                move |id: &str| {
                    if let Some(app) = app.upgrade() {
                        app.with(|c| {
                            c.stop_extension(id);
                            c.extensions.install.building = Some(id.to_owned());
                        });
                    }
                }
            };
            let step = move |text: String| {
                if let Some(app) = app.upgrade() {
                    app.with(|c| {
                        if let Some(b) = c.extensions.install.build.as_mut().filter(|b| Arc::ptr_eq(&b.1, &of)) {
                            b.0 = text;
                        }
                    });
                }
            };
            c.background(
                move |p| build.run(p, &library, now, &step, &ready),
                move |c, done| {
                    c.extensions.install.building = None;
                    if !c.extensions.install.build.as_ref().is_some_and(|b| Arc::ptr_eq(&b.1, &stop)) {
                        return;
                    }
                    c.extensions.install.build = None;
                    match done {
                        Ok(new) => {
                            let title = new.manifest.title.clone();
                            c.put_extension(new);
                            c.extensions.install.link.clear();
                            c.close_extension_panel();
                            c.hud("success", &tr!("Installed %@", title));
                        }
                        Err(e) => c.extensions.install.error = Some(e),
                    }
                },
            );
        });
    }
    fn cancel_extension_build(&mut self) {
        if let Some((_, stop)) = self.extensions.install.build.take() {
            stop.store(true, Ordering::SeqCst);
        }
    }

    // ---- The rest of the page

    pub(crate) fn clean_up_extensions(&mut self) {
        // What is being made right now is no leftover.
        if !self.extensions.install.working.is_empty() || self.extensions.install.build.is_some() {
            return self.report(&tr!("An extension is being installed. Clean up when it is done."));
        }
        let library = self.extensions.library.clone();
        self.background(
            move |_| {
                let all = library.leftovers();
                let count = all.len();
                let gone = all.iter().filter(|f| std::fs::remove_dir_all(f).is_ok()).count();
                (gone, count - gone, library.leftovers().iter().map(|f| library::size(f)).sum())
            },
            |c, (gone, left, size)| {
                c.extensions.install.leftover = size;
                match left {
                    0 => c.hud("success", &counted!(gone, "Removed %@ folder", "Removed %@ folders")),
                    _ => c.report(&tr!("Some files are in use and couldn’t be removed.")),
                }
            },
        );
    }
    pub(crate) fn set_extension_icon(&mut self, id: &str, tile: Option<Tile>) {
        let Some(i) = self.extensions.installed.get_mut(id) else { return };
        i.record.icon = tile;
        self.keep_record(id);
        self.publish_extensions();
    }
    pub(crate) fn has_extension(&self, owner: &str, name: &str) -> bool {
        self.extensions.installed.contains_key(&id_of(owner, name))
    }
}
