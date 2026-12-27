//! Backups and what comes out of Raycast: gathered from the app, applied to it, and told.

use crate::dialog::{Dialog, Role, Tone};
use crate::Core;
use ajar_core::backup::archive::{self, Bundle, Folder, Learning, Plan, Written};
use ajar_core::backup::raycast::{self, Choice, Here, RaycastError};
use ajar_core::backup::report::{self, Applied, Left, Report, SetupFeature, Summary};
use ajar_core::backup::settings::{Libraries, SettingsBackup};
use ajar_core::backup::{BackupError, Category};
use ajar_core::clipboard::store::ClipboardStore;
use ajar_core::clipboard::ClipItem;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding};
use ajar_core::launcher::stores::{Aliases, Favorites, Visibility};
use ajar_core::launcher::Kind;
use ajar_core::quicklinks::archive::merge;
use ajar_core::quicklinks::QuicklinkError;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::settings_search::{Entry, Target};
use ajar_core::snippets::repository::Repository;
use ajar_core::snippets::{markdown, Snippet};
use ajar_core::{brand, notes, tr};
use ajar_platform::{Choose, Platform};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const EXPORT: &str = "square.and.arrow.up";
const IMPORT: &str = "square.and.arrow.down";
/// How the files of Raycast's programs start.
const RAYCAST: &str = "raycast";

/// What the Backup page and the guide hold until their window goes.
pub(crate) struct Backup {
    pub report: Option<Report>,
    pub export: BTreeSet<Category>,
    pub exporting: bool,
    pub exported: Option<Told>,
    /// The chosen file's name.
    pub file: Option<String>,
    /// None while it is read, or when it couldn't be.
    pub preview: Option<Arc<Preview>>,
    pub import: BTreeSet<Category>,
    /// The file is being read, or brought in.
    pub busy: bool,
    pub imported: Option<Told>,
    pub raycast: Raycast,
    /// Counts what was begun, for whatever comes in late.
    turn: u64,
}
/// How something ended.
pub(crate) type Told = Result<String, String>;

pub(crate) struct Raycast {
    /// The file, and whether it is an export at all.
    pub file: Option<(PathBuf, bool)>,
    /// Never sent back to a window.
    pub passphrase: String,
    pub choices: BTreeSet<Choice>,
    pub importing: bool,
    pub told: Option<Told>,
    pub is_running: bool,
}
impl Default for Raycast {
    fn default() -> Self {
        let choices = Choice::all();
        Self { file: None, passphrase: String::new(), choices, importing: false, told: None, is_running: false }
    }
}
impl Default for Backup {
    fn default() -> Self {
        Self {
            report: None,
            export: Category::ALL.into(),
            exporting: false,
            exported: None,
            file: None,
            preview: None,
            import: BTreeSet::new(),
            busy: false,
            imported: None,
            raycast: Raycast::default(),
            turn: 0,
        }
    }
}
impl Raycast {
    pub fn can_import(&self) -> bool {
        let is_export = self.file.as_ref().is_some_and(|f| f.1);
        is_export && !self.passphrase.is_empty() && !self.choices.is_empty() && !self.importing
    }
}

/// Whose choices are meant.
pub(crate) type At = fn(&mut Core) -> &mut Raycast;

/// An unpacked backup. Thousands of pictures take a while to delete, and whoever lets go of it holds the app up.
pub(crate) struct Unpacked(Option<Bundle>);
impl std::ops::Deref for Unpacked {
    type Target = Bundle;
    fn deref(&self) -> &Bundle {
        self.0.as_ref().expect("only its end empties it")
    }
}
impl Drop for Unpacked {
    fn drop(&mut self) {
        let bundle = self.0.take();
        std::thread::spawn(move || drop(bundle));
    }
}
/// An opened backup, and how much in it could run something.
pub(crate) struct Preview {
    pub bundle: Unpacked,
    commands: usize,
    shortcuts: usize,
}
impl Preview {
    fn open(file: &Path, data: &Path) -> Result<Self, BackupError> {
        let bundle = Unpacked(Some(Bundle::open(file, data)?));
        let has = bundle.categories().contains(&Category::CustomCommands);
        let part = has.then(|| SettingsBackup::read(Category::CustomCommands, &bundle)).flatten().unwrap_or_default();
        let shortcuts = part.hotkeys.and_then(|h| h.custom_commands).map_or(0, |all| all.len());
        Ok(Self { bundle, commands: part.custom_commands.map_or(0, |all| all.len()), shortcuts })
    }
}

/// What the disk gets, all of it off the lock.
struct Arriving {
    clips: Option<Vec<ClipItem>>,
    bundle: Option<Arc<Preview>>,
    snippets: Vec<Snippet>,
    notes: Vec<(String, String)>,
}
struct Arrived {
    clips: Option<Option<usize>>,
    snippets: Result<usize, String>,
    notes: usize,
}

fn choose_backup() -> Choose {
    Choose { kind: tr!("%@ Backup", brand::NAME), extension: brand::SCHEME, ..Choose::any() }
}
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl Core {
    // ---- Out

    fn choose_export(&self) -> Choose {
        let day = ajar_core::date_format::format(&self.calc.calendar, crate::calculator::instant(self.now()), "yyyy-MM-dd");
        Choose { save_as: Some(format!("{}-{day}.{}", brand::NAME, brand::SCHEME)), ..choose_backup() }
    }
    fn backup_plan(&mut self, categories: &BTreeSet<Category>) -> Result<Plan, BackupError> {
        let mut plan = Plan { version: self.version().to_owned(), ..Plan::default() };
        if categories.iter().any(|c| Category::SLICES.contains(c)) {
            let home = self.cx.platform.home_folder();
            let all = Libraries {
                commands: self.commands.store.all(),
                sizes: self.windows.sizes.all(),
                layouts: self.windows.layouts.all(),
                rooms: self.rooms.store.all(),
                pinned_emoji: &self.emoji.pinned.glyphs,
            };
            let mut backup = SettingsBackup::gather(&self.defaults, &self.shortcuts.keys, &all, &home);
            if categories.contains(&Category::Quicklinks) {
                backup.gather_quicklinks(self.quicklink_store())?;
            }
            for category in Category::SLICES.into_iter().filter(|c| categories.contains(c)) {
                if let Some(slice) = backup.slice(category) {
                    plan.files.insert(category, (slice.encoded(), slice.content_count()));
                }
            }
        }
        let folder = |path: PathBuf, chosen: Key| Folder { path, may_be_missing: self.defaults.opt_str(chosen).is_none() };
        plan.clipboard = categories.contains(&Category::Clipboard).then(|| self.clip.store.path().to_owned());
        plan.snippets = categories.contains(&Category::Snippets).then(|| folder(self.snippets_folder(), Key::SnippetsFolder));
        plan.notes = categories.contains(&Category::Notes).then(|| folder(self.notes_folder(), Key::NotesFolder));
        if categories.contains(&Category::Learning) {
            let (ranking, emoji, answers) = (&self.ranking, &self.emoji.frequent, &self.calc.history);
            plan.learning = vec![
                (Learning::Ranking, ranking.to_json()),
                (Learning::Emoji, emoji.to_json()),
                (Learning::Calculator, answers.to_json()),
            ];
            plan.learned = ranking.visits.len() + emoji.records.len() + answers.entries().len();
        }
        Ok(plan)
    }
    /// Asks where to, then writes. `then` hears nothing when the user turned away.
    fn save_backup(
        &mut self,
        categories: BTreeSet<Category>,
        started: impl FnOnce(&mut Core) + Send + 'static,
        then: impl FnOnce(&mut Core, Result<Written, BackupError>) + Send + 'static,
    ) {
        let (choose, now) = (self.choose_export(), self.now());
        self.background(
            move |p| p.choose_file(&choose),
            move |c, to| {
                let Some(to) = to else { return };
                started(c);
                match c.backup_plan(&categories) {
                    Err(e) => then(c, Err(e)),
                    Ok(plan) => c.background(move |_| archive::write(&plan, Path::new(&to), now), then),
                }
            },
        );
    }
    /// The command: everything.
    pub fn export_backup(&mut self) {
        self.hide_palette(false);
        self.save_backup(
            Category::ALL.into(),
            |_| {},
            |c, done| match done {
                Ok(done) => c.notice(tr!("Backup Exported"), report::exported(&done), EXPORT, Tone::Success),
                Err(e) => c.notice(tr!("Export Failed"), e.to_string(), EXPORT, Tone::Danger),
            },
        );
    }
    /// The page's button: what is ticked.
    pub(crate) fn export_ticked(&mut self) {
        if self.backup.exporting || self.backup.export.is_empty() {
            return;
        }
        let start = |c: &mut Core| (c.backup.exporting, c.backup.exported) = (true, None);
        self.save_backup(self.backup.export.clone(), start, |c, done| {
            let told = done.map(|d| report::exported(&d)).map_err(|e| e.to_string());
            (c.backup.exporting, c.backup.exported) = (false, Some(told));
        });
    }

    // ---- In

    /// The command. It opens Settings only when there is something left to do or to say.
    pub fn import_backup(&mut self) {
        self.hide_palette(false);
        let data = self.data.clone();
        self.background(
            move |p| p.choose_file(&choose_backup()).map(|file| Preview::open(Path::new(&file), &data)),
            |c, opened| {
                let preview = match opened {
                    None => return,
                    Some(Err(e)) => return c.notice(tr!("Import Failed"), e.to_string(), IMPORT, Tone::Danger),
                    Some(Ok(preview)) => Arc::new(preview),
                };
                let categories = preview.bundle.categories();
                c.trust_commands(
                    &preview.clone(),
                    |_| {},
                    move |c| {
                        c.apply_backup(categories, preview, |c, report| {
                            if report.skipped.is_empty() && report.pending(&c.defaults).is_empty() {
                                return c.notice(tr!("Backup Imported"), report.message, IMPORT, Tone::Success);
                            }
                            c.backup.report = Some(report);
                            c.show_import_report();
                        });
                    },
                );
            },
        );
    }
    fn trust_commands(
        &mut self,
        preview: &Preview,
        refused: impl FnOnce(&mut Core) + Send + 'static,
        go: impl FnOnce(&mut Core) + Send + 'static,
    ) {
        if preview.commands == 0 && preview.shortcuts == 0 {
            return go(self);
        }
        // A red symbol for a real warning, and an ordinary button: importing destroys nothing.
        let dialog = Dialog::confirm(tr!("Import executable commands?"), tr!("Import"), Role::Standard)
            .message(tr!(
                "This backup contains %@ custom commands and %@ global shortcuts. Custom commands can run arbitrary shell code. Only import files you trust.",
                preview.commands.to_string(),
                preview.shortcuts.to_string()
            ))
            .symbol(IMPORT, Tone::Danger);
        self.ask(dialog, |c, i, _| if i == 0 { go(c) } else { refused(c) });
    }
    fn show_import_report(&mut self) {
        const TITLE: &str = "Import Summary";
        let summary = Entry { tab: SettingsTab::Backup, target: Target::Section(TITLE), title: TITLE, keywords: &[] };
        self.reveal_settings(Some(SettingsTab::Backup), Some(summary));
    }

    /// The page's Choose…
    pub(crate) fn choose_backup_file(&mut self) {
        let data = self.data.clone();
        self.background(
            |p| p.choose_file(&choose_backup()),
            move |c, file| {
                let Some(file) = file.map(PathBuf::from) else { return };
                let b = &mut c.backup;
                b.turn += 1;
                (b.file, b.preview, b.imported, b.busy) = (Some(file_name(&file)), None, None, true);
                let turn = b.turn;
                c.background(
                    move |_| Preview::open(&file, &data),
                    move |c, opened| {
                        let b = &mut c.backup;
                        if b.turn != turn {
                            return;
                        }
                        b.busy = false;
                        match opened {
                            Err(e) => b.imported = Some(Err(e.to_string())),
                            Ok(preview) => {
                                b.import = preview.bundle.categories();
                                b.preview = Some(Arc::new(preview));
                            }
                        }
                    },
                );
            },
        );
    }
    /// The page's Import: what is ticked, of what the file has.
    pub(crate) fn import_ticked(&mut self) {
        let b = &mut self.backup;
        let categories = b.import.clone();
        let Some(preview) = b.preview.clone().filter(|_| !b.busy && !categories.is_empty()) else { return };
        (b.busy, b.imported) = (true, None);
        let turn = b.turn;
        let done = move |c: &mut Core| {
            if c.backup.turn == turn {
                (c.backup.preview, c.backup.file, c.backup.busy) = (None, None, false);
            }
        };
        let go = {
            let (preview, categories) = (preview.clone(), categories.clone());
            move |c: &mut Core| {
                c.apply_backup(categories, preview, move |c, report| {
                    done(c);
                    c.import_is_done(report);
                })
            }
        };
        if categories.contains(&Category::CustomCommands) {
            self.trust_commands(&preview, done, go);
        } else {
            go(self);
        }
    }
    /// Shows the summary at the top, unless Settings has been closed since.
    fn import_is_done(&mut self, report: Report) {
        self.backup.report = Some(report);
        if self.settings_are_open() {
            self.show_import_report();
        }
    }

    fn apply_backup(
        &mut self,
        categories: BTreeSet<Category>,
        preview: Arc<Preview>,
        then: impl FnOnce(&mut Core, Report) + Send + 'static,
    ) {
        let read = move || {
            let slices = Category::SLICES.into_iter().filter(|c| categories.contains(c));
            let slices: Vec<_> = slices.filter_map(|c| SettingsBackup::read(c, &preview.bundle)).collect();
            let documents = |category| if categories.contains(&category) { preview.bundle.documents(category) } else { vec![] };
            let title = |name: &str| Path::new(name).file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let arriving = Arriving {
                clips: None,
                bundle: categories.contains(&Category::Clipboard).then(|| preview.clone()),
                snippets: documents(Category::Snippets)
                    .iter()
                    .filter_map(|(name, text)| markdown::parse(text, Path::new(name)).ok())
                    .collect(),
                notes: documents(Category::Notes).into_iter().map(|(name, source)| (title(&name), source)).collect(),
            };
            let learned = categories.contains(&Category::Learning).then_some(preview);
            (slices, arriving, learned)
        };
        self.background(
            move |_| read(),
            move |c, (slices, arriving, learned)| {
                let mut summary = Summary::default();
                for slice in slices {
                    c.apply_settings_backup(slice, &mut summary.applied);
                }
                c.bring_in(arriving, summary, move |c, mut summary| {
                    if let Some(preview) = learned {
                        summary.learning = c.apply_learning(&preview.bundle);
                    }
                    then(c, Report::new(&summary));
                });
            },
        );
    }
    /// The parts that merge: the clipboard, snippets and notes. One that fails doesn't stop the next.
    fn bring_in(&mut self, what: Arriving, mut summary: Summary, then: impl FnOnce(&mut Core, Summary) + Send + 'static) {
        let (database, images) = (self.clip.store.path().to_owned(), self.clip.store.images_dir().to_owned());
        let (snippets, notes_folder) = (self.snippets_folder(), self.notes_folder());
        let wanted = what.snippets.len();
        self.background(
            move |p| Arrived {
                clips: import_clips(&database, &images, what.clips, what.bundle.as_deref()),
                snippets: if what.snippets.is_empty() {
                    Ok(0)
                } else {
                    Repository::new(&snippets).import(&what.snippets).map(|made| made.len()).map_err(|e| e.to_string())
                },
                notes: import_notes(p, &notes_folder, &what.notes),
            },
            move |c, arrived| {
                if let Some(count) = arrived.clips {
                    summary.record_clipboard(count);
                    if count.is_some_and(|n| n > 0) {
                        c.clipboard_was_imported();
                    }
                }
                match arrived.snippets {
                    Ok(made) => {
                        (summary.snippets, summary.duplicate_snippets) = (made, wanted - made);
                        if made > 0 {
                            c.reload_snippets();
                        }
                    }
                    Err(e) => summary.problems.push(tr!("Couldn’t import snippets: %@", e)),
                }
                summary.notes = arrived.notes;
                if arrived.notes > 0 {
                    c.notes_were_imported();
                }
                then(c, summary);
            },
        );
    }
    /// It replaces what was learned, unlike the rest: two rankings make no sense together.
    fn apply_learning(&mut self, bundle: &Bundle) -> usize {
        fn read<T: serde::de::DeserializeOwned>(bundle: &Bundle, part: Learning) -> Option<T> {
            serde_json::from_str(&bundle.learning(part)?).ok()
        }
        let mut count = 0;
        if let Some(visits) = read(bundle, Learning::Ranking) {
            let now = self.now();
            self.ranking.replace(visits, now);
            count += self.ranking.visits.len();
        }
        if let Some(records) = read(bundle, Learning::Emoji) {
            self.emoji.frequent.replace(records);
            count += self.emoji.frequent.records.len();
        }
        if let Some(entries) = read(bundle, Learning::Calculator) {
            self.calc.history.replace(entries);
            count += self.calc.history.entries().len();
        }
        count
    }

    // ---- Settings and shortcuts

    fn apply_settings_backup(&mut self, backup: SettingsBackup, done: &mut Applied) {
        let home = self.cx.platform.home_folder();
        for (key, value) in backup.settings(&home) {
            done.settings += 1;
            if key == Key::HyperKey && value != "none" {
                done.setup.insert(SetupFeature::HyperKey);
            }
            if *self.defaults.get(key) != value {
                self.set_setting(key, value);
            }
        }
        // The libraries before the shortcuts, so that each has something to belong to.
        if let Some(all) = &backup.custom_commands {
            done.custom_commands += self.replace_custom_commands(all);
        }
        if let Some(all) = &backup.quicklinks {
            done.quicklinks += self.replace_quicklinks(all);
        }
        if let Some(all) = &backup.window_layouts {
            done.window_layouts += self.replace_window_layouts(all);
        }
        if let Some(all) = &backup.window_rooms {
            done.window_rooms += self.replace_rooms(all);
        }
        if let Some(all) = &backup.custom_window_sizes {
            done.custom_window_sizes += self.replace_window_sizes(all);
        }
        if let Some(hotkeys) = &backup.hotkeys {
            self.know_hyper();
            for (action, binding) in hotkeys.wanted() {
                match action.filter(|a| self.has_target(a)) {
                    Some(action) => self.apply_hotkey(action, binding, done),
                    None => done.missing_targets += 1,
                }
            }
        }
        if let Some(keys) = backup.favorite_apps {
            done.favorites += keys.len();
            Favorites::replace(&mut self.defaults, keys);
        }
        if backup.hidden_launcher_items.is_some() || backup.hidden_launcher_kinds.is_some() {
            let now = Visibility::load(&self.defaults);
            let next = Visibility {
                hidden_items: backup.hidden_launcher_items.map_or(now.hidden_items, |all| all.into_iter().collect()),
                disabled_kinds: backup.hidden_launcher_kinds.map_or(now.disabled_kinds, |all| all.into_iter().collect()),
            };
            next.save(&mut self.defaults);
            done.hidden_items += next.hidden_items.len();
        }
        if let Some(aliases) = backup.launcher_aliases {
            Aliases::replace(&mut self.defaults, aliases);
            // Counted afterwards, without those that were empty.
            done.aliases += Aliases::all(&self.defaults).len();
        }
        if let Some(glyphs) = backup.pinned_emoji {
            self.emoji.pinned.replace(glyphs);
            done.pinned_emoji += self.emoji.pinned.glyphs.len();
        }
    }
    fn has_target(&mut self, action: &HotKeyAction) -> bool {
        match action {
            HotKeyAction::CustomCommand(id) => self.custom_command(*id).is_some(),
            HotKeyAction::Quicklink(id) => self.quicklink_store().get(*id).is_some(),
            HotKeyAction::WindowLayout(id) => self.windows.layouts.get(*id).is_some(),
            HotKeyAction::WindowRoom(id) => self.rooms.store.get(*id).is_some(),
            HotKeyAction::CustomWindowSize(id) => self.windows.sizes.get(*id).is_some(),
            _ => true,
        }
    }
    fn apply_hotkey(&mut self, action: HotKeyAction, binding: HotKeyBinding, done: &mut Applied) {
        if let Some(owner) = self.hotkey_owner(binding, &action).filter(|_| self.shortcuts.keys.get(&action) != Some(binding)) {
            let reason = tr!("%@ uses a shortcut already assigned to %@.", self.hotkey_name(&action), owner);
            return done.conflicts.push(Left { reason, destination: SetupFeature::owner(&action) });
        }
        done.setup.extend(SetupFeature::owner(&action));
        self.set_hotkey(action, Some(binding));
        done.hotkeys += 1;
    }

    // ---- Raycast: on the page, and in the guide, which each keep what was chosen there

    pub(crate) fn page_raycast(&mut self) -> &mut Raycast {
        &mut self.backup.raycast
    }
    pub(crate) fn choose_raycast_file(&mut self, at: At) {
        self.background(
            |p| p.choose_file(&Choose::any()),
            move |c, file| {
                if let Some(file) = file {
                    c.take_raycast_file(at, file.into());
                }
            },
        );
    }
    pub(crate) fn take_raycast_file(&mut self, at: At, file: PathBuf) {
        self.background(
            move |_| (is_raycast_export(&file), file),
            move |c, (is_export, file)| {
                let r = at(c);
                if r.importing {
                    return;
                }
                if r.file.as_ref().is_some_and(|f| f.0 != file) {
                    r.passphrase.clear();
                }
                (r.file, r.told) = (Some((file, is_export)), None);
            },
        );
    }
    /// Says nothing back: what it holds is watched by whoever shows it.
    pub(crate) fn import_raycast(&mut self, at: At, then: impl FnOnce(&mut Core, Report) + Send + 'static) {
        let r = at(self);
        let Some((file, _)) = r.file.clone().filter(|_| r.can_import()) else { return };
        (r.importing, r.told) = (true, None);
        let (passphrase, choices) = (r.passphrase.clone(), r.choices.clone());
        let apps = self.index.entries().iter().filter(|e| e.kind == Kind::Application);
        let apps: Vec<_> =
            apps.filter_map(|e| Some((e.name.to_lowercase(), e.target.to_lowercase(), e.bundle_id.clone()?))).collect();
        let now = self.now();
        let read = move || {
            let raw = std::fs::read(&file).map_err(|_| RaycastError::Corrupt)?;
            let content = raycast::decrypt(&raw, &passphrase)?;
            let here = Here { now, file_exists: &|p| Path::new(p).is_file(), app_at: &|p| app_at(&apps, p) };
            Ok(raycast::map(&content, &here)?.selecting(&choices))
        };
        self.background(
            move |_| read(),
            move |c, read: Result<raycast::Import, RaycastError>| {
                let import = match read {
                    Ok(import) => import,
                    Err(e) => {
                        let r = at(c);
                        (r.importing, r.told) = (false, Some(Err(e.to_string())));
                        return;
                    }
                };
                let mut summary =
                    Summary { skipped: import.skipped, missing_images: import.missing_images, ..Summary::default() };
                let wanted = import.quicklinks.len();
                if wanted > 0 {
                    if c.quicklink_store().is_available() {
                        let made = c.add_quicklinks(&import.quicklinks);
                        // Those still missing now are what the library had, unless it refused to be written.
                        let refused = merge(&import.quicklinks, c.quicklink_store().all(), now).additions.len();
                        (summary.applied.quicklinks, summary.duplicate_quicklinks) = (made, wanted - made - refused);
                        if made > 0 && !c.defaults.bool(Key::QuicklinksEnabled) {
                            c.set_setting(Key::QuicklinksEnabled, true.into());
                        }
                    }
                    if summary.applied.quicklinks + summary.duplicate_quicklinks < wanted {
                        summary
                            .problems
                            .push(tr!("Couldn’t import quicklinks: %@", QuicklinkError::StorageUnavailable.to_string()));
                    }
                }
                c.apply_settings_backup(import.backup, &mut summary.applied);
                let clips = Some(import.clipboard).filter(|all| !all.is_empty());
                let arriving = Arriving { clips, bundle: None, snippets: import.snippets, notes: vec![] };
                c.bring_in(arriving, summary, move |c, summary| {
                    let r = at(c);
                    r.importing = false;
                    r.passphrase.clear();
                    then(c, Report::new(&summary));
                });
            },
        );
    }
    pub(crate) fn import_raycast_here(&mut self) {
        self.import_raycast(Core::page_raycast, |c, report| c.import_is_done(report));
    }
    /// Its hotkeys and ours can't both have a chord.
    pub(crate) fn quit_raycast(&mut self) {
        self.background(
            |p| p.end_program(RAYCAST),
            |c, done| {
                if let Err(e) = done {
                    c.report(&e.0);
                }
                c.look_for_raycast();
            },
        );
    }
    pub(crate) fn look_for_raycast(&mut self) {
        self.background(
            |p| p.programs().iter().any(|name| name.to_lowercase().starts_with(RAYCAST)),
            |c, is_running| c.backup.raycast.is_running = is_running,
        );
    }

    /// The page is left or its window closed. What is under way goes on, and what it says is kept.
    pub(crate) fn leave_backup(&mut self) {
        let b = std::mem::take(&mut self.backup);
        let raycast = Raycast { importing: b.raycast.importing, ..Raycast::default() };
        self.backup = Backup { report: b.report, exporting: b.exporting, raycast, turn: b.turn + 1, ..Backup::default() };
    }
}

pub(crate) fn is_raycast_export(file: &Path) -> bool {
    use std::io::Read;
    let mut start = vec![];
    std::fs::File::open(file).is_ok_and(|f| f.take(16).read_to_end(&mut start).is_ok()) && raycast::is_export(&start)
}
/// By its place, or by the name a Mac has it under.
fn app_at(apps: &[(String, String, String)], path: &str) -> Option<String> {
    let path = path.to_lowercase();
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.strip_suffix(".app").or_else(|| name.strip_suffix(".exe")).unwrap_or(name);
    let by_place = apps.iter().find(|a| a.1 == path || a.2.to_lowercase() == path);
    by_place.or_else(|| apps.iter().find(|a| a.0 == name)).map(|a| a.2.clone())
}

/// None when there was nothing to bring, and none inside that when it failed.
fn import_clips(database: &Path, images: &Path, clips: Option<Vec<ClipItem>>, backup: Option<&Preview>) -> Option<Option<usize>> {
    if clips.is_none() && backup.is_none() {
        return None;
    }
    if !database.exists() {
        // The history was never on here.
        let mut store = ClipboardStore::new(database.parent().unwrap_or(Path::new("")), f64::INFINITY);
        store.open();
        store.close();
    }
    // Raycast's pictures stay where they are; a backup's move in.
    Some(match backup {
        Some(backup) => ClipboardStore::import(database, Some(images), backup.bundle.clip_items()),
        None => ClipboardStore::import(database, None, clips.unwrap_or_default()),
    })
}
fn import_notes(p: &dyn Platform, folder: &Path, notes: &[(String, String)]) -> usize {
    if notes.is_empty() {
        return 0;
    }
    notes::Repository::new(folder, |path| p.recycle(&path.to_string_lossy()).map_err(|e| e.0)).import(notes).unwrap_or(0)
}
