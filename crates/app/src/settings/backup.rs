//! Settings › Backup.

use super::general::hyper_options;
use super::{Line, Page};
use crate::backup::{file_name, At, Told};
use crate::Core;
use ajar_core::backup::raycast::Choice;
use ajar_core::backup::report::{Report, SetupFeature};
use ajar_core::backup::{Category, Exclusion};
use ajar_core::hotkeys::HyperKey;
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::tint::IconTint;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::settings_search::{Entry, Target};
use ajar_core::{brand, tr};
use serde_json::json;
use std::collections::BTreeSet;

type Tile = (&'static str, IconTint);

impl Page<'_> {
    pub(super) fn backup(&mut self) {
        let c = self.c;
        let b = &c.backup;
        if let Some(report) = &b.report {
            self.import_summary(report);
        }

        let export = Line::new("Export Backup").sub(tr!("The ticked items, as one .%@ file.", brand::SCHEME));
        self.group("Export")
            .line(if b.exporting { export.busy() } else { export.button(tr!("Export…"), Core::export_ticked).off(b.export.is_empty()) })
            .line(categories(&Category::ALL, |t| (b.export.contains(&t), None), |c| &mut c.backup.export))
            .lines(b.exported.as_ref().map(told));

        self.group("Not Included").lines(Exclusion::ALL.map(|e| {
            Line::item(&format!("{e:?}"), e.title()).icon(tile(e.tile())).sub(e.detail()).with("wrap", true)
        }));

        let subtitle = match &b.file {
            None => tr!("A .%@ file exported from %@.", brand::SCHEME, brand::NAME),
            Some(name) if b.preview.is_none() && !b.busy => tr!("%@ — couldn’t be read", name),
            Some(name) => name.clone(),
        };
        self.group("Import").line(Line::new("Backup File").sub(subtitle).button(tr!("Choose…"), Core::choose_backup_file).off(b.busy));
        if let Some(preview) = &b.preview {
            let counts = &preview.bundle.manifest.counts;
            let all: Vec<Category> = counts.keys().copied().collect();
            let import = Line::item("import", tr!("Import"));
            self.line(categories(&all, |t| (b.import.contains(&t), t.count(counts[&t])), |c| &mut c.backup.import))
                .line(if b.busy { import.busy() } else { import.button(tr!("Import"), Core::import_ticked).off(b.import.is_empty()) });
        }
        self.lines(b.imported.as_ref().map(told));

        self.raycast();

        let on = c.defaults.bool(Key::SettingsFileEnabled);
        self.group("Settings File").line(Line::new("Sync settings file").sub(c.settings_file_label()).toggle(on, Core::switch_settings_file));
        if on {
            let how = tr!("Settings changed here are written to the file, and edits to it apply here.");
            self.line(Line::item("file", how).with("says", "quiet").button(tr!("Show in Explorer"), Core::reveal_settings_file));
        }
    }

    fn raycast(&mut self) {
        let c = self.c;
        let r = &c.backup.raycast;
        let subtitle = match &r.file {
            None => tr!("A .rayconfig file from Raycast 2.0 or later."),
            Some((file, true)) => tr!("%@ — Raycast export", file_name(file)),
            Some((file, false)) => tr!("%@ — not a Raycast export", file_name(file)),
        };
        let conflict = if r.is_running {
            Line::item("conflict", tr!("Raycast is running — quit it to avoid hotkey conflicts."))
                .icon(Icon::symbol("exclamationmark.triangle.fill"))
                .with("tone", "warning")
                .button(tr!("Quit Raycast"), Core::quit_raycast)
        } else {
            Line::item("conflict", tr!("Unset matching Raycast shortcuts to avoid conflicts.")).icon(Icon::symbol("info.circle")).with("says", "quiet")
        };
        let import = Line::item("import", tr!("Import"));
        self.group("Import from Raycast")
            .line(Line::new("Raycast Export").sub(subtitle).button(tr!("Choose…"), |c| c.choose_raycast_file(Core::page_raycast)).off(r.importing))
            .line(Line::item("passphrase", tr!("Passphrase")).passphrase(!r.passphrase.is_empty(), Core::page_raycast, Core::import_raycast_here))
            .line(raycast_choices(&r.choices, Core::page_raycast))
            .line(conflict)
            .line(if r.importing { import.busy() } else { import.button(tr!("Import"), Core::import_raycast_here).off(!r.can_import()) })
            .lines(r.told.as_ref().map(told));
    }

    fn import_summary(&mut self, report: &Report) {
        self.group("Import Summary").report(report);
        self.line(Line::bar("done").button(tr!("Done"), |c| c.backup.report = None));
    }
    /// What came of an import, and what is left to do for it.
    pub(crate) fn report(&mut self, report: &Report) {
        self.line(Line::item("message", report.message.clone()).with("says", "plain"));
        let c = self.c;
        let pending = report.pending(&c.defaults);
        if !pending.is_empty() {
            self.line(Line::item("setup", tr!("Finish setup on this PC")).with("strong", true));
            self.lines(pending.into_iter().map(|f| setup(c, f)));
        }
        if !report.skipped.is_empty() {
            self.line(Line::item("skipped", tr!("Skipped")).with("strong", true));
        }
        for (i, left) in report.skipped.iter().enumerate() {
            let line = Line::item(&i.to_string(), left.reason.clone()).icon(Icon::symbol("exclamationmark.triangle")).with("says", "quiet");
            self.line(match left.destination {
                Some(feature) => line.go(feature.title(), move |c| c.show_feature(feature)),
                None => line,
            });
        }
    }
}

fn tile((symbol, tint): Tile) -> Icon {
    Icon::tile(symbol, tint)
}
fn told(told: &Told) -> Line {
    let (text, symbol, tone) = match told {
        Ok(text) => (text, "checkmark.circle.fill", "success"),
        Err(text) => (text, "exclamationmark.triangle.fill", "warning"),
    };
    Line::item("told", text.clone()).icon(Icon::symbol(symbol)).with("tone", tone).with("says", "plain")
}
/// Tick boxes in two columns, with a word below that ticks all or none.
fn categories(
    all: &[Category],
    state: impl Fn(Category) -> (bool, Option<String>),
    set: fn(&mut Core) -> &mut BTreeSet<Category>,
) -> Line {
    let mut line = Line::item("categories", "").with("kind", "grid");
    let mut none = true;
    for t in all.iter().copied() {
        let (on, beside) = state(t);
        none &= !on;
        line = line.tick(on, tile(t.tile()), t.label(), beside, move |c, on| {
            if on { set(c).insert(t) } else { set(c).remove(&t) };
        });
    }
    let all = all.to_vec();
    line.go(if none { tr!("Select All") } else { tr!("Deselect All") }, move |c| {
        *set(c) = if none { all.iter().copied().collect() } else { Default::default() };
    })
}
pub(crate) fn raycast_choices(chosen: &BTreeSet<Choice>, at: At) -> Line {
    let mut line = Line::item("choices", "").with("kind", "grid");
    for t in Choice::ALL {
        line = line.tick(chosen.contains(&t), tile(t.tile()), t.label(), None, move |c, on| {
            let all = &mut at(c).choices;
            if on { all.insert(t) } else { all.remove(&t) };
        });
    }
    let all = *chosen == Choice::all();
    line.go(if all { tr!("Deselect All") } else { tr!("Select All") }, move |c| {
        at(c).choices = if all { Default::default() } else { Choice::all() };
    })
}
/// What an import brought something for and is off. Only the user switches it on.
pub(crate) fn setup(c: &Core, feature: SetupFeature) -> Line {
    use SetupFeature::Pane;
    let line = Line::item(&format!("{feature:?}"), feature.title());
    let on = |line: Line, key: Key| line.button(tr!("Turn On"), move |c| c.set_setting(key, true.into()));
    match feature {
        SetupFeature::HyperKey => {
            let key = HyperKey::from_raw(c.defaults.str(Key::HyperKey));
            line.pick(key.map_or("none", HyperKey::raw).into(), hyper_options(), |c, v| c.choose_hyper_key(v))
        }
        Pane(SettingsTab::Snippets) => {
            line.sub(tr!("Review keystroke access before using snippet keywords.")).button(tr!("Set Up…"), Core::enable_snippets)
        }
        Pane(SettingsTab::Notes) => on(line, Key::NotesEnabled),
        Pane(SettingsTab::WindowManagement) => on(line, Key::WindowManagementEnabled),
        Pane(SettingsTab::FileSearch) if feature.needs_setup(&c.defaults) => {
            on(line.sub(tr!("Indexes your disk for instant results.")), Key::FileSearchEnabled)
        }
        Pane(SettingsTab::FileSearch) => {
            on(Line::item("results", tr!("Include file results in the launcher")), Key::FileSearchShowInLauncher)
        }
        _ => line.button(tr!("Set Up…"), move |c| c.show_feature(feature)),
    }
}

impl Core {
    pub(crate) fn show_feature(&mut self, feature: SetupFeature) {
        let (tab, group) = feature.destination();
        let target = group.map(|title| Entry { tab, target: Target::Section(title), title, keywords: &[] });
        self.reveal_settings(Some(tab), target);
    }
}
impl Line {
    pub(super) fn busy(mut self) -> Self {
        self.controls.push(super::Control { view: super::object(json!({ "k": "busy" })), act: None });
        self
    }
    fn tick(self, on: bool, icon: Icon, title: String, beside: Option<String>, act: impl Fn(&mut Core, bool) + Send + Sync + 'static) -> Self {
        let view = json!({ "k": "tick", "on": on, "icon": icon, "title": title, "beside": beside });
        self.control(view, move |c, v| act(c, v.as_bool().unwrap_or(false)))
    }
    /// Words to click.
    fn go(self, text: String, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        self.control(json!({ "k": "go", "text": text }), move |c, _| act(c))
    }
    /// The window is only told whether there is one.
    pub(crate) fn passphrase(self, is_set: bool, at: At, enter: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        let view = json!({
            "k": "secret", "set": is_set, "label": tr!("Passphrase"), "prompt": tr!("Export password"),
            "show": tr!("Show password"), "hide": tr!("Hide password"),
        });
        self.control(view, move |c, v| match v.as_str() {
            Some(text) => at(c).passphrase = text.into(),
            None => enter(c),
        })
    }
}
