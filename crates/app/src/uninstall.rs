//! Uninstall Application: an app and what it leaves behind, looked at first and then taken away.
//!
//! The app goes by its own uninstaller where it has one, as Windows expects. Files only ever go to the Recycle Bin:
//! nothing here deletes, and that is what makes it tolerable to find some of them by name.

use crate::dialog::{Dialog, Role, Tone};
use crate::Core;
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::{AppEntry, Kind};
use ajar_core::palette::PaletteMode;
use ajar_core::text::file_size;
use ajar_core::{counted, tr};
use ajar_core::uninstall::{self as rules, *};
use ajar_platform::{Platform, QuitMode};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SYMBOL: &str = "trash";
/// Generous: an editor's own folder runs to some 90,000 entries.
const MOST_ENTRIES: usize = 250_000;
/// Long enough for any app to go, short enough not to act behind the user's back.
const EXIT_GRACE: Duration = Duration::from_secs(5);

#[derive(Default, Debug, Clone, PartialEq)]
pub enum State {
    #[default]
    Idle,
    Scanning,
    Ready(Plan),
    Failed(String),
}
#[derive(Default)]
pub struct Uninstall {
    pub state: State,
    pub is_moving: bool,
    /// Kept for the question and for what is cleared afterwards.
    pub app: Option<AppEntry>,
    removal: Option<Removal>,
    /// It ran without a window when the files were looked for.
    is_alive: bool,
    /// Set as the screen is left, which ends whatever is still being counted.
    stop: Arc<AtomicBool>,
}
impl Uninstall {
    pub fn plan(&self) -> Option<&Plan> {
        if let State::Ready(plan) = &self.state { Some(plan) } else { None }
    }
    pub fn can_confirm(&self) -> bool {
        !self.is_moving && self.plan().is_some_and(|p| !p.checked().is_empty())
    }
    fn plan_mut(&mut self) -> Option<&mut Plan> {
        if let State::Ready(plan) = &mut self.state { Some(plan) } else { None }
    }
}

impl Core {
    pub fn begin_uninstall(&mut self, app: &AppEntry) {
        let Some(identity) = app.bundle_id.clone().filter(|_| app.kind == Kind::Application) else { return };
        // What keeps a name or an id that several share from being taken for this app's.
        let others: Vec<&AppEntry> =
            self.index.entries().iter().filter(|e| e.kind == Kind::Application && e.bundle_id.as_ref() != Some(&identity)).collect();
        let search = Search {
            name: app.name.clone(),
            id: product_id(app),
            identity,
            others: Others {
                names: others.iter().map(|e| e.name.clone()).collect(),
                ids: others.iter().filter_map(|e| product_id(e)).collect(),
                publishers: vec![],
            },
        };
        self.cancel_uninstall();
        self.uninstall = Uninstall { state: State::Scanning, app: Some(app.clone()), ..Default::default() };
        let stop = self.uninstall.stop.clone();
        self.background(
            move |p| search.run(p),
            move |c, found| {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                match found {
                    Ok((plan, removal, is_alive)) => {
                        c.uninstall.is_alive = is_alive;
                        c.uninstall.state = State::Ready(plan);
                        c.uninstall.removal = Some(removal);
                        c.measure_next();
                    }
                    Err(why) => c.uninstall.state = State::Failed(why),
                }
            },
        );
        self.navigate(PaletteMode::Uninstall);
    }
    fn cancel_uninstall(&mut self) {
        self.uninstall.stop.store(true, Ordering::SeqCst);
        self.uninstall = Uninstall::default();
    }
    pub(crate) fn sync_uninstall(&mut self) {
        if self.palette.mode() != PaletteMode::Uninstall && self.uninstall.state != State::Idle {
            self.cancel_uninstall();
        }
    }
    /// The rows are there already; each folder's size arrives on its own.
    fn measure_next(&mut self) {
        let next = self.uninstall.plan().and_then(|p| p.candidates.iter().find(|c| c.size.is_none()));
        let Some(path) = next.map(|c| c.path.clone()) else { return };
        let (stop, of) = (self.uninstall.stop.clone(), path.clone());
        let counted = stop.clone();
        self.background(
            move |_| measure(Path::new(&of), &counted),
            move |c, size| {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(plan) = c.uninstall.plan_mut() {
                    plan.set_size(&path, size);
                }
                c.measure_next();
            },
        );
    }
    pub fn toggle_uninstall(&mut self, path: &str) {
        if let Some(plan) = self.uninstall.plan_mut() {
            plan.toggle(path);
        }
    }

    /// The one way in for Enter and the menu, so neither goes without the question.
    pub fn perform_uninstall(&mut self) {
        if !self.uninstall.can_confirm() {
            return;
        }
        let (Some(app), Some(plan), Some(removal)) = (self.uninstall.app.clone(), self.uninstall.plan(), self.uninstall.removal.clone())
        else {
            return;
        };
        let items = plan.checked();
        let is_running = self.is_running(&app) || self.uninstall.is_alive && removal == Removal::Recycle;
        // What the app removes itself doesn't come back from the Recycle Bin, and that has to be said.
        let goes_itself = removal != Removal::Recycle && items.iter().any(|i| i.evidence == Evidence::App);
        let files: Vec<Candidate> = items.iter().filter(|i| !goes_itself || i.evidence != Evidence::App).cloned().collect();
        let mut said = vec![];
        if goes_itself {
            said.push(match &removal {
                Removal::Uninstaller(r) if !r.is_called(&app.name) => {
                    tr!("“%@” is part of “%@”, and its uninstaller will remove all of that for good.", app.name, r.name)
                }
                Removal::Package(_) => tr!("Windows will remove the app for good."),
                _ => tr!("Its own uninstaller will remove the app for good."),
            });
        }
        if !files.is_empty() {
            let size = file_size(total(&files));
            said.push(counted!(
                files.len(),
                "%@ item (%@) will be moved to the Recycle Bin, where you can put it back.",
                "%@ items (%@) will be moved to the Recycle Bin, where you can put them back.",
                size
            ));
        }
        if is_running {
            said.push(tr!("%@ will quit first.", app.name));
        }
        let verb = if goes_itself { tr!("Uninstall") } else { tr!("Move to Recycle Bin") };
        let dialog = Dialog::confirm(tr!("Uninstall “%@”?", app.name), verb, Role::Destructive).message(said.join(" ")).symbol(SYMBOL, Tone::Danger);
        self.confirm(dialog, move |c| {
            c.uninstall.is_moving = true;
            let work = Work { identity: app.bundle_id.clone().unwrap_or_default(), name: app.name.clone(), removal: goes_itself.then_some(removal), files };
            // Another app may be on the screen by the time this one is gone.
            let run = c.uninstall.stop.clone();
            c.background(
                move |p| work.run(p),
                move |c, report| {
                    if Arc::ptr_eq(&run, &c.uninstall.stop) {
                        c.uninstall.is_moving = false;
                    }
                    c.uninstalled(&app, report)
                },
            );
        });
    }
    fn uninstalled(&mut self, app: &AppEntry, report: Report) {
        if let Some(why) = report.stopped {
            return self.ask(Dialog::notice(tr!("Nothing Was Moved"), why, SYMBOL, Tone::Danger), |_, _, _| {});
        }
        if report.app_is_gone {
            if let Some(id) = &app.bundle_id {
                self.set_hotkey(HotKeyAction::App(id.clone()), None);
            }
            self.forget_entries(HashSet::from([app.preference_key().to_owned()]));
            self.refresh_apps();
        }
        // Whoever has gone elsewhere meanwhile stays there.
        let is_shown = self.palette.mode() == PaletteMode::Uninstall && self.uninstall.app.as_ref().is_some_and(|a| a.id == app.id);
        if is_shown && !self.palette.pop(false) {
            self.palette.prepare(PaletteMode::Launcher);
        }
        if report.failed.is_empty() {
            let size = file_size(report.freed);
            let moved = counted!(report.moved, "Moved %@ item to the Recycle Bin", "Moved %@ items to the Recycle Bin");
            return match (report.removed_itself, report.moved) {
                (true, 0) => self.hud("success", &tr!("Uninstalled %@", app.name)),
                (true, _) => self.hud("success", &format!("{} · {moved}", tr!("Uninstalled %@", app.name))),
                (false, 0) => {}
                _ => self.hud("success", &format!("{moved} · {size}")),
            };
        }
        let some = report.moved > 0 || report.removed_itself;
        let title = if some { tr!("Some Items Weren’t Moved") } else { tr!("Nothing Was Moved") };
        let mut told: Vec<String> = report.failed.iter().take(5).map(|(name, why)| format!("{name} — {why}")).collect();
        if report.failed.len() > 5 {
            told.push(tr!("and %@ more.", (report.failed.len() - 5).to_string()));
        }
        self.ask(Dialog::notice(title, told.join("\n"), SYMBOL, Tone::Danger), |_, _, _| {});
    }

    /// Stays on the screen: a whole search is a high price for one path.
    pub fn copy_uninstall_path(&mut self, path: &str) {
        let path = path.to_owned();
        self.act(move |p| p.copy_text(&path));
        self.hud("success", &tr!("Copied path"));
    }
    pub fn reveal_uninstall_item(&mut self, path: &str) {
        self.hide_palette(false);
        let path = path.to_owned();
        self.act(move |p| p.reveal(&path));
    }
    pub fn show_uninstall_info(&mut self, path: &str) {
        self.hide_palette(false);
        let path = path.to_owned();
        self.act(move |p| p.show_properties(&path));
    }
}

/// `com.example.app`, for an app that gave itself such an id. A path or a Store name says nothing of the sort.
fn product_id(e: &AppEntry) -> Option<String> {
    let id = e.id.strip_prefix("shell:AppsFolder\\")?;
    let is_plain = !id.contains(['\\', '/', '!', '{', ' ']) && id.split('.').count() >= 2 && !id.to_lowercase().ends_with(".exe");
    is_plain.then(|| id.to_owned())
}

// ---- The search

struct Search {
    name: String,
    identity: String,
    id: Option<String>,
    others: Others,
}
fn children(folder: &str) -> impl Iterator<Item = (String, String)> {
    // A folder that is a link leads to something else, however well its name fits.
    let is_own = std::fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir() && !m.is_symlink());
    let all = is_own.then(|| std::fs::read_dir(folder).ok()).flatten().into_iter().flatten().flatten();
    all.filter_map(|e| Some((e.file_name().into_string().ok()?, e.path().into_os_string().into_string().ok()?)))
}
/// As the disk spells it: an identity is all in small letters.
fn on_disk(path: &str) -> String {
    let real = std::fs::canonicalize(path).ok().and_then(|p| p.into_os_string().into_string().ok());
    real.map_or_else(
        || path.into(),
        |p| match p.strip_prefix(r"\\?\UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => p.strip_prefix(r"\\?\").unwrap_or(&p).to_owned(),
        },
    )
}
/// `C:\PROGRA~1\App`, as older installers still write it, spelled out like every other path.
fn spelled_out(path: &str) -> String {
    if path.contains('~') { on_disk(path) } else { path.into() }
}
/// An entry to compare with. What it runs is taken from the entry as it was.
fn with_long_paths(r: &Registration) -> Registration {
    let command = |c: &String| {
        let folder = parent(program_of(c));
        c.replacen(folder, &spelled_out(folder), 1)
    };
    Registration {
        folder: r.folder.as_ref().map(|f| spelled_out(f.trim_matches('"'))),
        icon: r.icon.as_ref().map(command),
        uninstall: r.uninstall.as_ref().map(command),
        ..r.clone()
    }
}
impl Search {
    fn run(mut self, p: &dyn Platform) -> Result<(Plan, Removal, bool), String> {
        let is_alive = p.is_alive(&self.identity);
        let mut folders = p.app_folders();
        if self.identity.contains('!') && !self.identity.contains(['\\', '/']) {
            return self.package(p, &folders).map(|(plan, removal)| (plan, removal, is_alive));
        }
        let executable = on_disk(&self.identity);
        let long = |all: &mut Vec<String>| all.iter_mut().for_each(|f| *f = spelled_out(f));
        [&mut folders.data, &mut folders.shortcuts, &mut folders.programs].into_iter().for_each(long);
        (folders.home, folders.windows) = (spelled_out(&folders.home), spelled_out(&folders.windows));
        let as_written = p.registrations();
        let registered: Vec<Registration> = as_written.iter().map(with_long_paths).collect();
        let own = registration_of(&registered, &self.name, &executable, &folders);
        let path = app_path(&executable, own, &self.name, &folders);
        let rest = registered.iter().filter(|r| own.is_none_or(|o| o.key != r.key && o.name != r.name));
        for r in rest {
            self.others.publishers.extend(r.publisher.clone());
        }
        let target = Target {
            path: path.clone(),
            executable: Some(executable),
            id: self.id.clone(),
            name: self.name.clone(),
            publisher: own.and_then(|r| r.publisher.clone()),
        };
        let us = std::env::current_exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let us = Own { id: ajar_core::brand::APP_ID.into(), executable: us };
        let identity = Identity::make(&target, &self.others, &us).ok_or_else(|| tr!("%@ can’t uninstall this app.", ajar_core::brand::NAME))?;
        let removal = match own.and_then(|o| as_written.iter().find(|r| r.key == o.key)) {
            Some(r) if r.command().is_some() => Removal::Uninstaller(r.clone()),
            _ => Removal::Recycle,
        };
        let mut all = vec![];
        if let Some(mut app) = row(p, &path, Evidence::App, &folders) {
            app.name = self.name.clone();
            if let Removal::Uninstaller(r) = &removal {
                // Its uninstaller asks for the rights it needs, so only Windows itself can be in the way.
                let is_free = app.protection != Protection::SystemProtected && !r.is_locked;
                app.protection = if is_free { Protection::Removable } else { Protection::SystemProtected };
            }
            all.push(app);
        }
        let mut leftovers = leftovers(p, &identity, &folders, &path);
        if removal != Removal::Recycle {
            // The uninstaller takes away what only an administrator may.
            leftovers.retain(|c| c.evidence != Evidence::Shortcut || !c.is_locked());
        }
        all.extend(leftovers);
        Ok((Plan::new(all), removal, is_alive))
    }
    /// Windows keeps an app from the Store and all its data in places of their own, and removes them together.
    fn package(&self, p: &dyn Platform, folders: &Folders) -> Result<(Plan, Removal), String> {
        let app = p.package(&self.identity).ok_or_else(|| tr!("%@ is no longer installed.", self.name))?;
        let path = app.folder.clone().unwrap_or_default();
        let row = Candidate {
            name: self.name.clone(),
            location: abbreviate(parent(&path), &folders.home),
            evidence: Evidence::App,
            size: None,
            protection: if app.is_locked { Protection::SystemProtected } else { Protection::Removable },
            path,
        };
        Ok((Plan::new(vec![row]), Removal::Package(app)))
    }
}
fn row(p: &dyn Platform, path: &str, evidence: Evidence, folders: &Folders) -> Option<Candidate> {
    let facts = p.removal_facts(path);
    let protection = Protection::of(&facts);
    // A link goes as the link, so it never costs more than its own bytes.
    let is_counted = facts.is_directory && !facts.is_link;
    (protection != Protection::Missing).then(|| Candidate {
        path: path.into(),
        name: rules::last(path).into(),
        location: abbreviate(parent(path), &folders.home),
        evidence,
        size: (!is_counted).then_some(Size { bytes: facts.bytes, is_lower_bound: false }),
        protection,
    })
}
/// In the order of their paths.
fn leftovers(p: &dyn Platform, identity: &Identity, folders: &Folders, app: &str) -> Vec<Candidate> {
    let mut found: Vec<Candidate> = vec![];
    let mut add = |path: &str, root: &str, evidence: Evidence| {
        if is_acceptable(path, root, &folders.home, app) && !found.iter().any(|c| same_path(&c.path, path)) {
            found.extend(row(p, path, evidence, folders));
        }
    };
    for root in &folders.data {
        for (name, path) in children(root) {
            if let Some(evidence) = evidence(&name, identity) {
                add(&path, root, evidence);
            } else if is_vendor_folder(&name, identity) {
                for (_, inside) in children(&path).filter(|c| matches_in_vendor_folder(&c.0, identity)) {
                    add(&inside, &path, Evidence::Name);
                }
            }
        }
    }
    let is_shortcut = |name: &str| name.to_lowercase().ends_with(".lnk");
    let mut is_ours = |name: &str, path: &str, root: &str| {
        if is_shortcut(name) && p.link_target(path).is_some_and(|to| leads_into(&to, identity) || leads_into(&on_disk(&to), identity)) {
            add(path, root, Evidence::Shortcut);
        }
    };
    for root in &folders.shortcuts {
        for (name, path) in children(root) {
            is_ours(&name, &path, root);
            // The Start menu keeps the shortcuts of larger apps in folders.
            if !is_shortcut(&name) && Path::new(&path).is_dir() {
                children(&path).for_each(|(name, inside)| is_ours(&name, &inside, &path));
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}
/// Bytes as Explorer counts them. What can't be read is left out, and links are not followed.
fn measure(path: &Path, stop: &AtomicBool) -> Size {
    let (mut size, mut entries, mut folders) = (Size::default(), 0, vec![path.to_owned()]);
    while let Some(folder) = folders.pop() {
        for e in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            entries += 1;
            if entries > MOST_ENTRIES || stop.load(Ordering::Relaxed) {
                size.is_lower_bound = true;
                return size;
            }
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                folders.push(e.path());
            } else {
                size.bytes += e.metadata().map_or(0, |m| m.len());
            }
        }
    }
    size
}

// ---- The removal

struct Work {
    identity: String,
    name: String,
    /// How the app goes, unless it goes like any file or stays.
    removal: Option<Removal>,
    files: Vec<Candidate>,
}
#[derive(Default)]
struct Report {
    /// Nothing was touched, and why.
    stopped: Option<String>,
    app_is_gone: bool,
    removed_itself: bool,
    moved: usize,
    freed: u64,
    failed: Vec<(String, String)>,
}
impl Work {
    fn run(self, p: &dyn Platform) -> Report {
        let stopped = |why: String| Report { stopped: Some(why), ..Default::default() };
        // An app that is still on its way out writes its files anew behind our back.
        // An uninstaller of its own knows how to end what runs without a window; nobody else does.
        if !quit(p, &self.identity, self.removal.is_some()) {
            return stopped(tr!("%@ didn’t quit. Quit it, then try again.", self.name));
        }
        let mut report = Report::default();
        if let Some(how) = &self.removal {
            match p.remove_app(how) {
                Ok(true) => (report.removed_itself, report.app_is_gone) = (true, true),
                Ok(false) => return stopped(tr!("%@ is still installed. Its uninstaller didn’t finish.", self.name)),
                Err(e) => return stopped(e.0),
            }
        }
        // The app goes last, so whatever fails can be tried again from its row.
        let (app, rest): (Vec<_>, Vec<_>) = self.files.iter().partition(|f| f.evidence == Evidence::App);
        for item in rest.into_iter().chain(app) {
            // The uninstaller may have cleaned up after itself.
            if report.removed_itself && !p.removal_facts(&item.path).exists {
                continue;
            }
            match p.recycle(&item.path) {
                Ok(()) => {
                    report.moved += 1;
                    report.freed += item.size.map_or(0, |s| s.bytes);
                    report.app_is_gone |= item.evidence == Evidence::App;
                }
                Err(e) => report.failed.push((item.name.clone(), e.0)),
            }
        }
        report
    }
}
/// Its windows are asked to close. An app may go on without one, by the clock for instance, and still hold its files.
fn quit(p: &dyn Platform, identity: &str, windows_only: bool) -> bool {
    let is_up = || p.running().contains(identity) || !windows_only && p.is_alive(identity);
    if !is_up() {
        return true;
    }
    if p.running().contains(identity) && p.quit(identity, QuitMode::Polite).is_err() {
        return false;
    }
    let start = Instant::now();
    while is_up() {
        if start.elapsed() > EXIT_GRACE {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}
