//! The page of the extensions, and the panels over it: one extension's settings, its icon, and the ways to get more.

use super::{Act, Line, Page};
use crate::extensions::{kept_apart, Panel};
use crate::Core;
use ajar_core::extensions::compat::Fit;
use ajar_core::extensions::library::{Tile, SYMBOL};
use ajar_core::extensions::manifest::PreferenceKind;
use ajar_core::extensions::source::{PackageManager, Source};
use ajar_core::extensions::store_page::Listing;
use ajar_core::extensions::{CommandRef, Installed, Mode, Preference};
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::tint::IconTint;
use ajar_core::launcher::Kind;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::text::file_size;
use ajar_core::{counted, tr};
use ajar_platform::Choose;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

/// What was changed in one extension's panel and is not saved yet.
#[derive(Default)]
pub(crate) struct Draft {
    /// By the command, which is empty for the extension's own, and the preference's name.
    values: BTreeMap<(String, String), Option<Value>>,
    trays: BTreeMap<String, bool>,
    refreshes: BTreeMap<String, bool>,
}

/// The tiles' colours by name.
const TINTS: [(&str, IconTint); 13] = {
    use IconTint::*;
    [
        ("Gray", Gray), ("Graphite", Graphite), ("Blue", Blue), ("Cyan", Cyan), ("Mint", Mint), ("Green", Green), ("Yellow", Yellow),
        ("Orange", Orange), ("Red", Red), ("Pink", Pink), ("Purple", Purple), ("Indigo", Indigo), ("Brown", Brown),
    ]
};

impl Line {
    /// Words typed into the line, said with every key.
    fn field(self, value: &str, prompt: String, label: &str, is_secret: bool, act: impl Fn(&mut Core, &str) + Send + Sync + 'static) -> Self {
        let view = json!({ "k": "field", "value": value, "prompt": prompt, "label": label, "secret": is_secret });
        self.control(view, move |c, v| act(c, v.as_str().unwrap_or_default()))
    }
    /// Says what an extension that was written for a Mac will do here.
    fn fit(self, fit: Fit) -> Self {
        match fit {
            Fit::MacOnly => self.mark("exclamationmark.triangle.fill", tr!("Made for macOS. It won’t work here."), "warning"),
            Fit::UsesMac => self.mark("exclamationmark.triangle", tr!("Parts of it use macOS and won’t work here."), "warning"),
            _ => self,
        }
    }
}

impl Page<'_> {
    pub(super) fn extensions(&mut self) {
        let c = self.c;
        let on = c.extensions_are_on();
        let tab = SettingsTab::Extensions;
        self.untitled(tab.title())
            .line(
                Line::new("Enable Extensions")
                    .lead(tab)
                    .sub(tr!("Run extension commands from the launcher."))
                    .toggle(on, Core::switch_extensions),
            )
            .line(Line::new("Show in launcher").dim(!on).switch(c, Key::ExtensionsShowInLauncher));
        let i = &c.extensions.install;
        if on {
            let waiting = c.only_in_raycast().count();
            let raycast = match waiting {
                0 if i.raycast.is_empty() => tr!("Copies the extensions Raycast has on this PC."),
                0 => tr!("Everything Raycast has is here."),
                n => counted!(n, "Raycast has %@ extension that isn’t here.", "Raycast has %@ extensions that aren’t here."),
            };
            self.group("Install")
                .line(
                    Line::new("Search extensions")
                        .sub(tr!("Finds them in the Raycast Store, ready to run."))
                        .button(tr!("Search…"), |c| c.show_extension_panel(Panel::Store)),
                )
                .line(
                    Line::new("Install from GitHub")
                        .sub(tr!("Builds one from its source on this PC."))
                        .button(tr!("Install…"), |c| c.show_extension_panel(Panel::GitHub)),
                )
                .line(Line::new("Import from Raycast").sub(raycast).button(tr!("Import…"), |c| c.show_extension_panel(Panel::Raycast)))
                .line(
                    Line::new("Add from folder")
                        .sub(tr!("Copies an extension that is already built."))
                        .button(tr!("Choose…"), Core::add_extension_folder),
                )
                .footer(tr!("Extensions run with your own permissions: they can read your files and use the network."));

            self.group("Installed");
            if !i.updates.is_empty() {
                let text = counted!(i.updates.len(), "%@ update", "%@ updates");
                self.line(Line::item("updates", text).button(tr!("Update All"), Core::update_extensions).off(!i.working.is_empty()));
            }
            let mut all: Vec<&Installed> = c.extensions.installed.values().collect();
            all.sort_by_key(|e| e.manifest.title.to_lowercase());
            for e in &all {
                self.line(installed_line(c, e));
            }
            if all.is_empty() {
                self.line(Line::note(tr!("Nothing here yet.")));
            } else {
                let lines: Vec<Line> = all.iter().flat_map(|e| e.refs()).filter_map(|r| Some(self.item_line(&c.extension_entry(&r)?, true))).collect();
                self.group("Commands").lines(lines);
            }
        } else {
            for title in ["Installed", "Commands"] {
                self.group(title).enabled(false).line(Line::note(tr!("Turn on extensions to see yours.")));
            }
        }
        // Works with the feature off too, for that is when someone clears up.
        self.group("Storage").line(
            Line::new("Leftover files")
                .sub(tr!("What an interrupted install left behind. Normally nothing."))
                .text(file_size(i.leftover))
                .button(tr!("Clean Up…"), Core::clean_up_extensions)
                .off(i.leftover == 0),
        );
        self.group("Developer Mode").enabled(on).line(
            Line::new("Show what commands print")
                .sub(tr!("Extensions also learn that they run in development."))
                .switch(c, Key::ExtensionDeveloperMode),
        );
        if on && c.defaults.bool(Key::ExtensionDeveloperMode) {
            self.group("Live Logs");
            if c.extensions.log.is_empty() {
                self.line(Line::note(tr!("Run a command to see its logs.")));
            }
            for (n, l) in c.extensions.log.iter().enumerate().skip(c.extensions.log.len().saturating_sub(40)) {
                let line = Line::item(&n.to_string(), l.text.clone()).sub(format!("{} · {}", l.command.path(), l.level)).with("wrap", true);
                self.line(if l.level == "error" { line.with("tone", "danger") } else { line });
            }
        }
    }
}
fn installed_line(c: &Core, e: &Installed) -> Line {
    let i = &c.extensions.install;
    let id = e.id().to_owned();
    let from = match &e.record.source {
        Source::Store { .. } => tr!("Raycast Store"),
        Source::Raycast { .. } => tr!("Imported from Raycast"),
        Source::GitHub { .. } => "GitHub".into(),
        Source::Folder => tr!("Added from a folder"),
    };
    let title = e.manifest.title.clone();
    let words = [e.manifest.author.clone(), from].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ");
    let mut line = Line::item(&id, title.clone()).icon(e.icon("")).sub(words).fit(e.record.fit.unwrap_or(Fit::Untold));
    if i.working.contains(&id) {
        line = line.busy();
    } else if i.updates.contains_key(&id) {
        let of = id.clone();
        line = line.button(tr!("Update"), move |c| c.update_extension(&of));
    }
    let of = id.clone();
    line.glyph("gearshape", tr!("Edit %@", title), move |c| c.show_extension_panel(Panel::One(of.clone())))
        .delete(tr!("Uninstall %@", title), move |c| c.ask_to_uninstall_extension(&id))
}

/// What the interface needs for a panel: its head, its groups and its buttons, with what each does.
struct Shown {
    view: Value,
    acts: HashMap<String, Act>,
}

impl Core {
    pub(super) fn extension_panel(&self) -> (Value, HashMap<String, Act>) {
        let i = &self.extensions.install;
        let Some(panel) = i.panel.as_ref().filter(|_| self.settings.history.current() == SettingsTab::Extensions) else {
            return (Value::Null, HashMap::new());
        };
        let shown = match panel {
            Panel::One(id) => self.extensions.installed.get(id).map(|e| self.one_panel(e)),
            Panel::Icon(id) => self.extensions.installed.get(id).map(|e| self.icon_panel(e)),
            Panel::Store => Some(self.store_panel()),
            Panel::GitHub => Some(self.github_panel()),
            Panel::Raycast => Some(self.raycast_panel()),
        };
        let Some(Shown { mut view, acts }) = shown else { return (Value::Null, HashMap::new()) };
        view["kind"] = "panel".into();
        view["id"] = i.shown.into();
        view["error"] = json!(i.error);
        let has_draft = matches!(panel, Panel::One(_));
        view["words"] = json!({ "cancel": if has_draft { tr!("Cancel") } else { tr!("Done") }, "save": tr!("Save") });
        view["saves"] = has_draft.into();
        (view, acts)
    }
    fn shown(&self, head: Value, fill: impl FnOnce(&mut Page)) -> Shown {
        let (page, acts) = self.lines_of(SettingsTab::Extensions, fill);
        let mut view = head;
        view["groups"] = page["groups"].clone();
        Shown { view, acts }
    }

    // ---- One extension

    fn one_panel(&self, e: &Installed) -> Shown {
        let id = e.id().to_owned();
        let draft = &self.extensions.install.draft;
        let head = json!({ "icon": e.icon(""), "title": e.manifest.title, "subtitle": e.manifest.description, "uninstall": tr!("Uninstall") });
        self.shown(head, |p| {
            p.group("Launcher icon").line({
                let of = id.clone();
                let line = Line::item("icon", tr!("Launcher icon")).icon(e.icon("")).sub(tr!("Stands beside each of its commands.")).button(tr!("Change…"), move |c| {
                    c.show_extension_panel(Panel::Icon(of.clone()))
                });
                let of = id.clone();
                match e.record.icon {
                    Some(_) => line.button(tr!("Use Original Icon"), move |c| c.set_extension_icon(&of, None)),
                    None => line,
                }
            });
            p.group("About").line(Line::item("author", tr!("Author")).text(e.manifest.author.clone()));
            if let Some(fit) = e.record.fit.filter(|f| matches!(f, Fit::MacOnly | Fit::UsesMac)) {
                p.line(Line::note(if fit == Fit::MacOnly { tr!("Made for macOS. It won’t work here.") } else { tr!("Parts of it use macOS and won’t work here.") }));
            }
            if !e.manifest.preferences.is_empty() {
                p.group("Preferences");
                p.lines(e.manifest.preferences.iter().map(|x| self.preference_line(e, "", x)));
            }
            for command in &e.manifest.commands {
                let mut lines: Vec<Line> = command.preferences.iter().map(|x| self.preference_line(e, &command.name, x)).collect();
                let record = e.record.commands.get(&command.name).cloned().unwrap_or_default();
                let mut stands = true;
                if command.mode == Mode::MenuBar {
                    stands = draft.trays.get(&command.name).copied().unwrap_or(record.is_in_tray);
                    let name = command.name.clone();
                    lines.push(Line::item("tray", tr!("Show %@ in the notification area", command.title)).toggle(stands, move |c, on| {
                        c.extensions.install.draft.trays.insert(name.clone(), on);
                    }));
                }
                if command.interval.is_some() && command.mode != Mode::View {
                    let on = match command.mode {
                        Mode::MenuBar => record.refresh.is_on != Some(false),
                        _ => record.refresh.is_on(),
                    };
                    let on = draft.refreshes.get(&command.name).copied().unwrap_or(on);
                    let name = command.name.clone();
                    let when = record.refresh.last.map(|t| tr!("Last refreshed %@", self.time_of(t)));
                    let mut line = Line::item("refresh", tr!("Refresh %@ in the background", command.title)).dim(!stands).toggle(on, move |c, on| {
                        c.extensions.install.draft.refreshes.insert(name.clone(), on);
                    });
                    if let Some(when) = when {
                        line = line.sub(when);
                    }
                    lines.push(line);
                    if let Some(error) = record.refresh.error {
                        lines.push(Line::item("error", tr!("The last run failed.")).sub(error).with("wrap", true).with("tone", "danger"));
                    }
                }
                if !lines.is_empty() {
                    p.command_group(&command.name, &command.title);
                    p.lines(lines);
                }
            }
        })
    }
    pub(crate) fn time_of(&self, t: f64) -> String {
        let age = (self.now() - t).max(0.0) as u64;
        match age {
            0..60 => tr!("just now"),
            60..3600 => counted!(age / 60, "%@ minute ago", "%@ minutes ago"),
            3600..86400 => counted!(age / 3600, "%@ hour ago", "%@ hours ago"),
            _ => counted!(age / 86400, "%@ day ago", "%@ days ago"),
        }
    }
    /// What the panel shows for a preference: the change, or what was saved, or what the extension came with.
    fn drafted(&self, e: &Installed, command: &str, p: &Preference) -> Option<Value> {
        let key = (command.to_owned(), p.name.clone());
        match self.extensions.install.draft.values.get(&key) {
            Some(value) => value.clone(),
            None => e.values.own(command, &p.name).cloned(),
        }
    }
    fn preference_line(&self, e: &Installed, command: &str, p: &Preference) -> Line {
        let own = self.drafted(e, command, p);
        let now = own.clone().or_else(|| p.default.clone());
        let key = (command.to_owned(), p.name.clone());
        let set = move |c: &mut Core, value: Option<Value>| drop(c.extensions.install.draft.values.insert(key.clone(), value));
        let title = if p.title.is_empty() { p.label.clone() } else { p.title.clone() };
        let mut line = Line::item(&p.name, title.clone()).with("wrap", true);
        if !p.description.is_empty() {
            line = line.sub(p.description.clone());
        }
        let default = p.default.as_ref().and_then(Value::as_str).unwrap_or_default();
        let prompt = [default, &p.placeholder].into_iter().find(|t| !t.is_empty()).map(str::to_owned);
        let prompt = prompt.unwrap_or_else(|| if p.is_required { tr!("Required") } else { String::new() });
        let text = |v: &Option<Value>| v.as_ref().and_then(Value::as_str).unwrap_or_default().to_owned();
        match p.kind {
            PreferenceKind::Check => {
                if !p.label.is_empty() && p.label != title && p.description.is_empty() {
                    line = line.sub(p.label.clone());
                }
                line.toggle(now == Some(json!(true)), move |c, on| set(c, Some(on.into())))
            }
            PreferenceKind::Text => line.field(&text(&own), prompt, &title, false, move |c, t| set(c, Some(t.into()))),
            PreferenceKind::Password => {
                // Saved ones never come back out; the field only says that there is one.
                let (value, prompt) = match &own {
                    Some(v) if *v == kept_apart() => (String::new(), "••••••••".into()),
                    _ => (text(&own), prompt),
                };
                line.field(&value, prompt, &title, true, move |c, t| set(c, Some(t.into())))
            }
            PreferenceKind::Dropdown => {
                let mut options: Vec<Value> = p.options.iter().map(|(title, value)| json!({ "value": value, "title": title })).collect();
                if p.default.is_none() {
                    options.insert(0, json!({ "value": "", "title": if p.is_required { tr!("Required") } else { tr!("None") } }));
                }
                line.pick(now.unwrap_or_else(|| "".into()), options, move |c, v| set(c, Some(v.clone())))
            }
            PreferenceKind::App => {
                let name = own.as_ref().and_then(|v| v["name"].as_str()).unwrap_or_default().to_owned();
                if !name.is_empty() {
                    line = line.text(name.clone());
                }
                let set2 = set.clone();
                let view = json!({ "k": "pick", "title": tr!("Choose App…"), "prompt": tr!("Search apps…"), "options": self.app_options() });
                line = line.control(view, move |c, v| {
                    let of = v.as_str().unwrap_or_default();
                    let entry = c.index.of(Kind::Application).find(|e| e.bundle_id.as_deref() == Some(of)).cloned();
                    if let Some(e) = entry {
                        set2(c, Some(json!({ "name": e.name, "localizedName": e.name, "path": e.target, "windowsAppId": of })));
                    }
                });
                if name.is_empty() { line } else { line.remove(tr!("Remove %@", name), move |c| set(c, None)) }
            }
            PreferenceKind::File | PreferenceKind::Folder => {
                let path = text(&now);
                let is_folder = p.kind == PreferenceKind::Folder;
                if !path.is_empty() {
                    let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
                    line = line.text(name);
                }
                let button = if is_folder { tr!("Choose Folder…") } else { tr!("Choose File…") };
                let set2 = set.clone();
                line = line.button(button, move |c| {
                    let how = if is_folder { Choose::folder(String::new(), String::new()) } else { Choose::any() };
                    let (set, shown) = (set2.clone(), c.extensions.install.shown);
                    c.background(move |p| p.choose_file(&how), move |c, chosen| {
                        if let Some(path) = chosen.filter(|_| c.extensions.install.shown == shown) {
                            set(c, Some(path.into()));
                        }
                    });
                });
                if text(&own).is_empty() { line } else { line.remove(tr!("Remove %@", path), move |c| set(c, None)) }
            }
        }
    }
    fn save_extension_panel(&mut self) {
        let Some(Panel::One(id)) = self.extensions.install.panel.clone() else { return };
        let draft = std::mem::take(&mut self.extensions.install.draft);
        let Some(e) = self.extensions.installed.get(&id).cloned() else { return self.close_extension_panel() };
        for ((command, name), value) in draft.values {
            let all = match e.manifest.command(&command) {
                Some(c) => &c.preferences,
                None => &e.manifest.preferences,
            };
            if let Some(p) = all.iter().find(|p| p.name == name) {
                self.set_extension_preference(&id, &command, p, value);
            }
        }
        for (command, on) in draft.trays {
            self.show_extension_in_tray(&CommandRef::new(&*id, command), on);
        }
        for (command, on) in draft.refreshes {
            self.set_extension_refresh(&CommandRef::new(&*id, command), on);
        }
        self.close_extension_panel();
    }
    /// The panel's own buttons and keys.
    pub(super) fn edit_extension_panel(&mut self, what: &str) -> Option<Value> {
        self.extensions.install.panel.as_ref()?;
        match what {
            "cancel" => self.close_extension_panel(),
            "save" => self.save_extension_panel(),
            "uninstall" => {
                if let Some(Panel::One(id)) = self.extensions.install.panel.clone() {
                    self.ask_to_uninstall_extension(&id);
                }
            }
            _ => return None,
        }
        Some(Value::Null)
    }

    // ---- Its icon

    fn icon_panel(&self, e: &Installed) -> Shown {
        let now = e.record.icon.clone().unwrap_or_else(|| Tile { symbol: SYMBOL.into(), tint: IconTint::Purple });
        let id = e.id().to_owned();
        let head = json!({ "icon": Icon::tile(&now.symbol, now.tint), "title": tr!("Choose an Icon"), "subtitle": e.manifest.title });
        self.shown(head, |p| {
            let tints: Vec<Value> = TINTS.iter().map(|(name, tint)| json!({ "value": tint, "title": ajar_core::l10n::tr(name) })).collect();
            let (of, tile) = (id.clone(), now.clone());
            p.group("Color").line(Line::bar("tint").control(json!({ "k": "tints", "value": now.tint, "options": tints }), move |c, v| {
                if let Ok(tint) = serde_json::from_value(v.clone()) {
                    c.set_extension_icon(&of, Some(Tile { tint, ..tile.clone() }));
                }
            }));
            let (of, tint) = (id.clone(), now.tint);
            let view = json!({ "k": "symbols", "value": now.symbol, "prompt": tr!("Search symbols…"), "none": tr!("No Results") });
            p.group("Symbol").line(Line::bar("symbol").control(view, move |c, v| {
                let symbol = v.as_str().unwrap_or_default();
                if !symbol.is_empty() && symbol.len() < 80 {
                    c.set_extension_icon(&of, Some(Tile { symbol: symbol.into(), tint }));
                }
            }));
        })
    }

    // ---- More of them

    fn store_panel(&self) -> Shown {
        let i = &self.extensions.install;
        let head = json!({ "symbol": "magnifyingglass", "title": tr!("Search Extensions"), "subtitle": tr!("From the Raycast Store, already built."), "busy": i.is_searching });
        self.shown(head, |p| {
            p.untitled("Store search").line(Line::bar("query").field(&i.query, tr!("Search the Raycast Store…"), &tr!("Search"), false, |c, t| c.search_store(t.into(), false)));
            p.untitled("Store");
            match &i.results {
                None => drop(p.line(Line::note(tr!("Searching…")))),
                Some(Err(e)) => {
                    let e = e.clone();
                    p.line(Line::note(e).with("tone", "danger"));
                    p.line(Line::bar("again").button(tr!("Try Again"), |c| {
                        let query = c.extensions.install.query.clone();
                        c.search_store(query, true);
                    }));
                }
                Some(Ok(all)) if all.is_empty() => drop(p.line(Line::note(tr!("No Results")))),
                Some(Ok(all)) => drop(p.lines(all.iter().map(|l| self.listing_line(l)))),
            }
            p.footer(tr!("Extensions run with your own permissions: they can read your files and use the network. Install only those you trust."));
        })
    }
    fn listing_line(&self, l: &Listing) -> Line {
        let i = &self.extensions.install;
        let icon = l.icon.as_ref().map_or_else(|| Icon::plain(SYMBOL), |url| Icon::Picture { key: format!("ext-store:{url}"), symbol: SYMBOL.into() });
        let words = [l.author.clone(), counted!(l.downloads, "%@ install", "%@ installs")].join(" · ");
        let line = Line::item(&l.id(), l.title.clone()).icon(icon).with("beside", words).sub(l.description.clone()).fit(l.fit);
        if i.working.contains(&l.id()) {
            return line.busy();
        }
        if self.has_extension(&l.owner, &l.name) {
            return match i.updates.contains_key(&l.id()) {
                true => {
                    let id = l.id();
                    line.button(tr!("Update"), move |c| c.update_extension(&id))
                }
                false => line.text(tr!("Installed")),
            };
        }
        let l = l.clone();
        line.button(tr!("Install"), move |c| c.install_listing(l.clone()))
    }
    fn raycast_panel(&self) -> Shown {
        let i = &self.extensions.install;
        let head = json!({ "symbol": "square.and.arrow.down", "title": tr!("Import from Raycast"), "subtitle": tr!("Copies them as they are. Raycast keeps its own.") });
        self.shown(head, |p| {
            p.untitled("Raycast");
            if i.raycast.is_empty() {
                p.line(Line::note(tr!("No Raycast extensions were found on this PC.")));
            }
            if self.only_in_raycast().count() > 1 {
                p.line(Line::item("all", counted!(self.only_in_raycast().count(), "%@ extension", "%@ extensions")).button(tr!("Import All"), Core::import_all_from_raycast));
            }
            for f in &i.raycast {
                let id = f.manifest.id.clone();
                let line = Line::item(&id, f.manifest.title.clone()).icon(Icon::plain(SYMBOL)).sub(f.manifest.author.clone()).fit(f.fit);
                p.line(match () {
                    _ if i.working.contains(&id) => line.busy(),
                    _ if self.extensions.installed.contains_key(&id) => line.text(tr!("Installed")),
                    _ => line.button(tr!("Import"), move |c| c.import_from_raycast(&id)),
                });
            }
            p.footer(tr!("Extensions run with your own permissions: they can read your files and use the network."));
        })
    }
    fn github_panel(&self) -> Shown {
        let i = &self.extensions.install;
        let head = json!({
            "symbol": "arrow.down.circle", "title": tr!("Install from GitHub"), "busy": i.build.is_some(),
            "subtitle": tr!("Downloads one extension’s folder, builds it on this PC and keeps only the build."),
        });
        self.shown(head, |p| {
            let is_building = i.build.is_some();
            p.untitled("GitHub").line(
                Line::item("link", tr!("Repository"))
                    .sub(tr!("owner/repo, or the link of the extension’s folder"))
                    .with("wrap", true)
                    .field(&i.link, "raycast/extensions/tree/main/extensions/…".into(), &tr!("Repository"), false, |c, t| c.extensions.install.link = t.into())
                    .off(is_building),
            );
            let mut options = vec![json!({ "value": "automatic", "title": tr!("Automatic") })];
            options.extend(PackageManager::ALL.map(|m| json!({ "value": m.raw(), "title": m.raw() })));
            let found = match (&i.managers, self.package_manager()) {
                (None, _) => tr!("Looking…"),
                (_, Some((m, path))) => tr!("Found %@ at %@.", m.raw(), path.to_string_lossy()),
                _ => match self.defaults.str(Key::ExtensionPackageManager) {
                    "automatic" => tr!("None is installed. npm comes with Node.js."),
                    m => tr!("%@ isn’t installed.", m),
                },
            };
            let now = self.defaults.get(Key::ExtensionPackageManager).clone();
            p.line(Line::item("manager", tr!("Package manager")).sub(found).with("wrap", true).pick(now, options, |c, v| c.set_setting(Key::ExtensionPackageManager, v.clone())).off(is_building));
            p.line(
                Line::item("paths", tr!("Custom search paths"))
                    .sub(tr!("Folders to look in first, separated by semicolons."))
                    .field(self.defaults.str(Key::ExtensionSearchPaths), r"~\tools;D:\bin".into(), &tr!("Custom search paths"), false, Core::set_search_folders)
                    .off(is_building),
            );
            p.footer(tr!("Packages are installed without running their install scripts. The extension itself runs with your own permissions."));
            match &i.build {
                Some((step, _)) => drop(p.untitled("Build").line(Line::item("step", step.clone()).busy().button(tr!("Stop"), Core::close_extension_panel))),
                None => drop(p.untitled("Build").line(Line::bar("build").button(tr!("Install"), Core::build_extension))),
            }
        })
    }
}
