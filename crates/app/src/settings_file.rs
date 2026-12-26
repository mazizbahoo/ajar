//! settings.json kept equal to the settings, in both directions, while the user wants it.

use crate::dialog::{Button, Dialog, Role, Tone};
use crate::{store, Core};
use ajar_core::launcher::Kind;
use ajar_core::settings::Key;
use ajar_core::settings_file::{self as file, FileKey, Held, Issue, Stores};
use ajar_core::window_management::layouts::WindowLayout;
use ajar_core::window_management::rooms::Room;
use ajar_core::window_management::sizes::CustomWindowSize;
use ajar_core::{brand, files, tr};
use ajar_platform::DiskChange;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Several settings often change at once.
const SAVE_DELAY: Duration = Duration::from_millis(300);
/// An editor may write a file in several steps.
const SETTLE: Duration = Duration::from_millis(150);

pub(crate) struct Mirror {
    held: Held,
    on: Option<On>,
    /// Counts the times it was switched on, for whatever is still on its way to an earlier one.
    turn: u64,
}
struct On {
    path: PathBuf,
    /// The file's folder, and that of the file a link leads to.
    watch: Option<Box<dyn Send>>,
    /// The bytes last read or written, so our own save is not taken for an edit.
    seen: Option<Vec<u8>>,
    /// What the settings and the file last agreed on. Only something else is saved.
    baseline: String,
    /// The preferences' number when that was last looked at.
    revision: u64,
    saving: bool,
}
impl Mirror {
    pub fn new(d: &ajar_core::settings::Defaults) -> Self {
        Self { held: Held::load(d), on: None, turn: 0 }
    }
}

impl Core {
    /// Where dotfiles live. A copy that keeps to its own folder keeps this there as well.
    pub(crate) fn settings_file_path(&self) -> PathBuf {
        if self.is_apart {
            return self.data.join("settings.json");
        }
        Path::new(&self.cx.platform.home_folder()).join(".config").join(brand::SCHEME).join("settings.json")
    }
    pub(crate) fn settings_file_label(&self) -> String {
        let path = self.settings_file_path().to_string_lossy().replace('\\', "/");
        files::abbreviate(&path, &self.cx.platform.home_folder().replace('\\', "/"))
    }
    #[allow(dead_code)] // The Backup page is next.
    pub(crate) fn reveal_settings_file(&mut self) {
        let path = self.settings_file_path().to_string_lossy().into_owned();
        self.reveal(&path);
    }

    /// The switch. Over a file that is there already it asks which side wins.
    pub fn switch_settings_file(&mut self, on: bool) {
        if !on {
            self.stop_settings_file();
            return self.set_setting(Key::SettingsFileEnabled, false.into());
        }
        if !self.settings_file_path().exists() {
            return self.begin_settings_file(false);
        }
        let buttons = vec![
            Button::new(tr!("Import"), Role::Standard),
            Button::new(tr!("Replace"), Role::Destructive),
            Button::new(tr!("Cancel"), Role::Cancel),
        ];
        let message = tr!(
            "%@ already exists. Import applies its settings here; Replace overwrites it with the current ones.",
            self.settings_file_label()
        );
        let dialog = Dialog::new(tr!("Import the existing settings file?"), buttons)
            .message(message)
            .symbol("square.and.arrow.down", Tone::Neutral);
        self.ask(dialog, |c, i, _| match i {
            0 => c.begin_settings_file(true),
            1 => c.begin_settings_file(false),
            _ => {}
        });
    }
    fn begin_settings_file(&mut self, importing: bool) {
        self.set_setting(Key::SettingsFileEnabled, true.into());
        self.start_settings_file(importing);
    }
    fn start_settings_file(&mut self, importing: bool) {
        self.mirror.turn += 1;
        let path = self.settings_file_path();
        let reads = importing && path.exists();
        self.mirror.on = Some(On { path, watch: None, seen: None, baseline: String::new(), revision: 0, saving: false });
        if reads {
            let issues = match self.read_settings_file() {
                Some(text) => self.apply_settings_file(&text),
                None => vec![Issue::Unreadable],
            };
            self.agree();
            self.tell_issues(&issues);
        } else {
            self.save_settings_file();
        }
        self.follow_settings_file();
    }
    fn stop_settings_file(&mut self) {
        self.flush_settings_file();
        self.mirror.on = None;
    }
    /// After the apps were looked for: the file may name some, so it is first read then.
    pub(crate) fn settings_file_scanned(&mut self) {
        if !self.defaults.bool(Key::SettingsFileEnabled) {
            return;
        }
        if self.mirror.on.is_none() {
            return self.start_settings_file(true);
        }
        let mut issues = self.with_stores(|s, held| s.apply_installed(held));
        issues.extend(self.commit_hotkeys());
        self.tell_issues(&issues);
    }

    // ---- In

    fn read_settings_file(&mut self) -> Option<Vec<u8>> {
        let on = self.mirror.on.as_mut()?;
        let text = std::fs::read(&on.path).ok();
        on.seen.clone_from(&text);
        text
    }
    fn reload_settings_file(&mut self) {
        let Some(on) = &self.mirror.on else { return };
        // It is gone for a moment while an editor puts the new one in its place, which is told as well.
        let Ok(text) = std::fs::read(&on.path) else { return };
        if on.seen.as_ref() == Some(&text) {
            return;
        }
        let issues = self.apply_settings_file(&text);
        if let Some(on) = &mut self.mirror.on {
            on.seen = Some(text);
        }
        self.agree();
        self.tell_issues(&issues);
    }
    /// What the file leaves out, or spells wrong, stays as it is.
    fn apply_settings_file(&mut self, text: &[u8]) -> Vec<Issue> {
        let parsed = match file::parse(text) {
            Ok(parsed) => parsed,
            Err(issue) => return vec![issue],
        };
        let mut issues = parsed.issues;
        issues.extend(self.apply_file_values(&parsed.values));
        issues
    }
    fn apply_file_values(&mut self, values: &BTreeMap<FileKey, Value>) -> Vec<Issue> {
        let mut told: Vec<(FileKey, Issue)> = vec![];
        let home = self.cx.platform.home_folder();
        // First the single ones: a chord below may use the Hyper Key they choose.
        for (key, value) in values {
            let Some(setting) = key.rule().setting() else { continue };
            match key.rule().accept(value, &home) {
                None => told.push((*key, Issue::InvalidValue(*key))),
                // Said as the file says it, so a value it only spells out is no change.
                Some(new) if file::plain(value) != file::plain(&key.rule().read(&self.defaults)) => {
                    self.set_setting(setting, new)
                }
                Some(_) => {}
            }
        }
        self.know_hyper();
        let entries = |c: &Core| -> HashSet<String> {
            let sizes = c.windows.sizes.all().iter().map(CustomWindowSize::entry_id);
            let layouts = c.windows.layouts.all().iter().map(WindowLayout::entry_id);
            sizes.chain(layouts).chain(c.rooms.store.all().iter().map(Room::entry_id)).collect()
        };
        let before = entries(self);
        for (key, value) in values.iter().filter(|v| v.0.rule().setting().is_none()) {
            let issues = self.with_stores(|s, held| s.write(*key, value, held));
            told.extend(issues.into_iter().map(|i| (*key, i)));
        }
        let now = entries(self);
        self.forget_entries(before.difference(&now).cloned().collect());
        self.publish_window_commands();
        self.publish_window_layouts();
        self.publish_rooms();
        told.sort_by_key(|t| t.0);
        let mut issues: Vec<Issue> = told.into_iter().map(|t| t.1).collect();
        issues.extend(self.commit_hotkeys());
        issues
    }
    fn commit_hotkeys(&mut self) -> Vec<Issue> {
        let clashes = self.with_stores(|s, held| s.commit(held));
        clashes.iter().map(|c| c.issue(&self.hotkey_name(&c.owner))).collect()
    }
    fn with_stores<R>(&mut self, f: impl FnOnce(&mut Stores, &mut Held) -> R) -> R {
        let found = self.index.entries().iter().filter(|e| matches!(e.kind, Kind::Application | Kind::SystemSettings));
        let installed: BTreeSet<_> = found.filter_map(|e| Some((e.kind, e.bundle_id.clone()?))).collect();
        let mut stores = Stores {
            defaults: &mut self.defaults,
            keys: &mut self.shortcuts.keys,
            names: &self.shortcuts.names,
            sizes: &mut self.windows.sizes,
            layouts: &mut self.windows.layouts,
            rooms: &mut self.rooms.store,
            installed: &installed,
        };
        f(&mut stores, &mut self.mirror.held)
    }
    fn tell_issues(&mut self, issues: &[Issue]) {
        if let Some(text) = Issue::summary(issues) {
            self.report(&text);
        }
    }

    // ---- Out

    fn render_settings_file(&mut self) -> String {
        file::render(&self.with_stores(|s, held| s.read_all(held)))
    }
    fn agree(&mut self) {
        let baseline = self.render_settings_file();
        let revision = self.defaults.revision;
        if let Some(on) = &mut self.mirror.on {
            (on.baseline, on.revision) = (baseline, revision);
        }
    }
    /// After every change: something the file holds may be part of it.
    pub(crate) fn sync_settings_file(&mut self) {
        let turn = self.mirror.turn;
        let Some(on) = self.mirror.on.as_mut().filter(|on| !on.saving && on.revision != self.defaults.revision) else { return };
        on.saving = true;
        self.later(SAVE_DELAY, move |c| {
            if c.mirror.turn == turn && c.mirror.on.as_ref().is_some_and(|on| on.saving) {
                c.save_settings_file();
            }
        });
    }
    /// A save that can't wait any longer, before the app goes or the switch is off.
    pub(crate) fn flush_settings_file(&mut self) {
        if self.mirror.on.as_ref().is_some_and(|on| on.saving || on.revision != self.defaults.revision) {
            self.save_settings_file();
        }
    }
    fn save_settings_file(&mut self) {
        let text = self.render_settings_file();
        let revision = self.defaults.revision;
        let Some(on) = &mut self.mirror.on else { return };
        (on.saving, on.revision) = (false, revision);
        if text == on.baseline {
            return;
        }
        // Into what a link leads to, so one into a dotfiles repository stays a link.
        let target = std::fs::canonicalize(&on.path).unwrap_or_else(|_| on.path.clone());
        if store::replace(&target, text.as_bytes()).is_err() {
            return self.tell_issues(&[Issue::Unwritable]);
        }
        on.seen = Some(text.clone().into_bytes());
        on.baseline = text;
        // The folder may be a new one.
        if on.watch.is_none() {
            self.follow_settings_file();
        }
    }
    fn follow_settings_file(&mut self) {
        let turn = self.mirror.turn;
        let Some(on) = self.mirror.on.as_mut().filter(|on| on.watch.is_none()) else { return };
        let target = std::fs::canonicalize(&on.path).ok();
        let folders = [Some(on.path.clone()), target].into_iter().flatten().filter_map(|p| Some(p.parent()?.to_path_buf()));
        let mut roots: Vec<String> = vec![];
        for folder in folders.filter(|f| f.is_dir()) {
            let folder = folder.to_string_lossy().replace('\\', "/");
            let folder = folder.trim_start_matches("//?/").to_owned();
            if !roots.contains(&folder) {
                roots.push(folder);
            }
        }
        if roots.is_empty() {
            return;
        }
        let app = self.cx.app.clone();
        let pending = Arc::new(AtomicBool::new(false));
        on.watch = Some(self.cx.platform.watch_folders(
            &roots,
            Arc::new(move |changes| {
                let gone = changes.contains(&DiskChange::RootGone);
                if pending.swap(true, Ordering::SeqCst) && !gone {
                    return;
                }
                let Some(app) = app.upgrade() else { return };
                let pending = pending.clone();
                app.with(|c| {
                    c.later(SETTLE, move |c| {
                        pending.store(false, Ordering::SeqCst);
                        if c.mirror.turn != turn {
                            return;
                        }
                        if gone {
                            c.mirror.on.as_mut().map(|on| on.watch.take());
                            c.follow_settings_file();
                        }
                        c.reload_settings_file();
                    });
                });
            }),
        ));
    }
}
