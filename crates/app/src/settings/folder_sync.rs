//! Settings › Folder Sync.

use super::backup::setup;
use super::{Line, Page};
use crate::calculator::relative_moment;
use crate::dialog::{Dialog, Role, Tone};
use crate::Core;
use ajar_core::launcher::entry::Icon;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::sync::{Category, Exclusion, Group, Status};
use ajar_core::{brand, files, tr};
use serde_json::json;

impl Page<'_> {
    pub(super) fn folder_sync(&mut self) {
        let c = self.c;
        let on = c.defaults.bool(Key::FolderSyncEnabled);
        let folder = c.sync_folder().map(|f| {
            files::native(&files::abbreviate(&f.to_string_lossy().replace('\\', "/"), &c.cx.platform.home_folder().replace('\\', "/")))
        });
        self.untitled("Folder Sync").line(
            Line::new("Sync with a folder")
                .lead(SettingsTab::FolderSync)
                .sub(tr!("Sync content and shortcuts while choosing which features to enable on each PC."))
                .toggle(on, Core::switch_folder_sync),
        );
        self.line(
            Line::item("folder", tr!("Shared folder"))
                .sub(folder.unwrap_or_else(|| tr!("One that OneDrive, Dropbox or a network share keeps on each of your PCs.")))
                .button(tr!("Choose…"), Core::choose_sync_folder),
        );
        self.sync_status();

        let pending: Vec<_> = c.sync.shown.setup.iter().copied().filter(|f| f.needs_review(&c.defaults)).collect();
        if on && !pending.is_empty() {
            let open = c.sync.setup_is_open;
            let (symbol, label) = if open { ("chevron.down", tr!("Hide")) } else { ("chevron.right", tr!("Show")) };
            self.untitled("Setup").line(
                Line::item("setup", tr!("Finish setup on this PC"))
                    .with("strong", true)
                    .glyph(symbol, label, move |c| c.sync.setup_is_open = !open),
            );
            if open {
                self.lines(pending.into_iter().map(|f| setup(c, f)));
            }
        }

        self.group("Content").lines(categories(c, Group::Content));
        if !on {
            self.footer(tr!("Choose what syncs before you turn Folder Sync on."));
        }
        self.group("General Settings").lines(categories(c, Group::General));
        self.group("Always Synced").lines(categories(c, Group::Always));
        self.group("Not Synced").lines(Exclusion::ALL.map(|e| {
            let (symbol, tint) = e.tile();
            Line::item(&format!("{e:?}"), e.title()).icon(Icon::tile(symbol, tint)).sub(e.detail()).with("wrap", true)
        }));
        if on {
            self.computers();
            self.group("Synced Data")
                .line(
                    Line::new("Delete Synced Data")
                        .sub(tr!("Removes everything %@ stored in the folder. Each PC keeps its own data.", brand::NAME))
                        .button(tr!("Delete…"), Core::ask_to_delete_synced_data)
                        .dangerous(),
                )
                .footer(tr!("Synced content isn't encrypted: whoever can open the folder can read it. Passwords and API keys never leave this PC."));
        }
    }

    fn sync_status(&mut self) {
        let sync = &self.c.sync;
        let say = |symbol: &str, text: String| Line::item("status", text).icon(Icon::symbol(symbol)).with("says", "quiet");
        let warn = |symbol: &str, text: String| Line::item("status", text).icon(Icon::symbol(symbol)).with("says", "plain").with("tone", "warning");
        let retry = |line: Line| line.button(tr!("Retry"), Core::refresh_sync);
        let line = match &sync.status {
            Status::Off => match sync.stop_reason {
                Some(reason) => say("exclamationmark.icloud", reason.message()),
                None => return,
            },
            Status::Unavailable => say("icloud.slash", tr!("Choose a shared folder to start syncing.")),
            Status::Syncing { initial } => {
                say("progress.indicator", if *initial { tr!("Setting up Folder Sync…") } else { tr!("Syncing…") })
            }
            Status::UpToDate(_) if !sync.shown.waiting.is_empty() => {
                let names: Vec<String> = sync.shown.waiting.iter().map(|t| t.title()).collect();
                retry(warn("exclamationmark.icloud", tr!("Waiting on this PC: %@", names.join(", "))))
            }
            Status::UpToDate(at) => {
                say("checkmark.icloud.fill", tr!("Up to date · last synced %@", self.moment(*at))).with("tone", "success")
            }
            Status::Offline(problem) => retry(warn("exclamationmark.icloud.fill", problem.message())),
            Status::NeedsUpdate => {
                warn("arrow.down.circle.fill", tr!("Another PC uses a newer %@. Update this one to keep syncing.", brand::NAME))
            }
        };
        self.line(line);
    }
    fn moment(&self, at: f64) -> String {
        relative_moment(&self.c.calc.calendar, at, self.c.now())
    }

    fn computers(&mut self) {
        let c = self.c;
        let this = Line::item("this", "")
            .sub(format!("{} {}", brand::NAME, c.version()))
            .control(json!({ "k": "name", "value": c.sync.shown.this_pc, "label": tr!("This PC's name"), "prompt": tr!("Name") }), |c, v| {
                c.rename_this_pc(v.as_str().unwrap_or_default());
            })
            .status(tr!("This PC"), "none");
        self.group("Computers").line(this);
        for d in &c.sync.shown.devices {
            let (id, name) = (d.id.clone(), d.name.clone());
            self.line(
                Line::item(&d.id, d.name.clone())
                    .sub(tr!("%@ %@ · last synced %@", brand::NAME, d.app_version.clone(), self.moment(d.last_seen)))
                    .button(tr!("Remove…"), move |c| c.ask_to_remove_pc(id.clone(), &name)),
            );
        }
    }
}

fn categories(c: &Core, group: Group) -> Vec<Line> {
    Category::ALL.into_iter().filter(|t| t.group() == group && t.is_ready()).map(|t| category(c, t)).collect()
}
fn category(c: &Core, t: Category) -> Line {
    let (symbol, tint) = t.tile();
    let line = Line::item(&t.raw(), t.title()).icon(Icon::tile(symbol, tint));
    if !t.is_optional() {
        return match t.detail() {
            Some(detail) => line.sub(detail).with("wrap", true),
            None => line,
        };
    }
    let on = c.includes(t);
    let sync = &c.sync;
    let mut line = line.with("leads", true).check(on, t.title(), String::new(), move |c, on| c.set_synced(t, on));
    if let Some(count) = sync.shown.counts.get(&t).filter(|_| on && c.defaults.bool(Key::FolderSyncEnabled)) {
        line = line.text(tr!("%@ on this PC · %@ in the folder", count.local.to_string(), count.shared.to_string()));
        // While it runs they differ as a matter of course.
        let is_settled = matches!(sync.status, Status::UpToDate(_));
        if is_settled && count.local != count.shared && !sync.shown.waiting.contains(&t) {
            line = line.mark("exclamationmark.triangle.fill", tr!("Some items haven't synced yet."), "warning");
        }
    }
    if on && sync.shown.waiting.contains(&t) {
        line = line.status(tr!("Waiting on this PC"), "warning");
    }
    match t.detail() {
        Some(detail) => line.mark("info.circle", detail, "quiet"),
        None => line,
    }
}

impl Core {
    pub(crate) fn switch_folder_sync(&mut self, on: bool) {
        let symbol = SettingsTab::FolderSync.symbol();
        if on && self.sync_folder().is_none() {
            return self.choose_sync_folder_then(|c| c.switch_folder_sync(true));
        }
        let dialog = if on {
            Dialog::confirm(tr!("Turn on Folder Sync?"), tr!("Turn On"), Role::Standard)
                .message(tr!("Selected items will sync, but feature switches and permissions stay on each PC."))
        } else {
            Dialog::confirm(tr!("Turn off Folder Sync?"), tr!("Turn Off"), Role::Destructive)
                .message(tr!("This PC stops syncing. Its data, and the copy in the folder, stay as they are."))
        };
        self.confirm(dialog.symbol(symbol, Tone::Neutral), move |c| c.set_folder_sync(on));
    }
    fn ask_to_delete_synced_data(&mut self) {
        let dialog = Dialog::confirm(tr!("Delete synced data?"), tr!("Delete"), Role::Destructive)
            .message(tr!("This deletes %@'s data and PCs from the folder and turns off sync. Data on each PC stays.", brand::NAME))
            .symbol(SettingsTab::FolderSync.symbol(), Tone::Danger);
        self.confirm(dialog, Core::delete_synced_data);
    }
    fn ask_to_remove_pc(&mut self, id: String, name: &str) {
        let dialog = Dialog::confirm(tr!("Remove %@?", name), tr!("Remove"), Role::Destructive)
            .message(tr!("That PC stops using Folder Sync until it's turned on there again. Its own data stays."))
            .symbol(SettingsTab::FolderSync.symbol(), Tone::Danger);
        self.confirm(dialog, move |c| c.remove_pc(id));
    }
}
