//! The pages that list what the launcher finds, and the lines every other page shares with them.

use super::{Line, Page};
use crate::Core;
use ajar_core::custom_commands::CustomCommand;
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::scopes::{self, START_MENU};
use ajar_core::launcher::stores::{Aliases, BuiltinFallback, Fallback, Visibility};
use ajar_core::launcher::index::Context;
use ajar_core::launcher::{AppEntry, CommandId, Kind};
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::tr;
use ajar_platform::Choose;
use serde_json::json;

impl Line {
    /// The words an entry is also found by.
    pub(super) fn alias(self, c: &Core, key: &str, name: &str) -> Self {
        let value = Aliases::get(&c.defaults, key).unwrap_or_default();
        let key = key.to_owned();
        self.control(json!({ "k": "alias", "value": value, "label": tr!("Alias for %@", name) }), move |c, v| {
            Aliases::set(&mut c.defaults, &key, v.as_str().unwrap_or_default());
        })
    }
    /// Whether the launcher lists it. Its shortcut works either way.
    pub(super) fn listed(self, c: &Core, key: &str, name: &str) -> Self {
        let on = Visibility::load(&c.defaults).is_item_visible(key);
        let key = key.to_owned();
        self.check(on, tr!("Show %@ in launcher", name), tr!("Show in search"), move |c, on| {
            Visibility::set_item_visible(&mut c.defaults, &key, on);
        })
    }
    pub(super) fn edit(self, label: String, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        self.glyph("pencil", label, act)
    }
    pub(super) fn delete(self, label: String, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        self.glyph("trash", label, act).dangerous()
    }
}

impl Page<'_> {
    /// A whole category's switch, which stays in use while its list is dimmed.
    fn category(&mut self, kind: Kind, title: &str) {
        let on = Visibility::load(&self.c.defaults).is_kind_enabled(kind);
        let (tab, name) = (self.tab, self.tab.title());
        self.untitled(name).line(
            Line::new(title)
                .lead(tab)
                .sub(tr!("Disables the feature and its associated shortcuts."))
                .toggle(on, move |c, on| Visibility::set_kind_enabled(&mut c.defaults, kind, on)),
        );
    }
    pub(super) fn filter_line(&mut self, prompt: String) {
        let filter = self.c.settings.filter.clone();
        self.line(Line::item("filter", "").with("kind", "filter").with("prompt", prompt).with("value", filter));
    }
    /// One item of the launcher. Every page with such lines has them the same.
    pub(super) fn item_line(&self, e: &AppEntry, is_on: bool) -> Line {
        let (c, key) = (self.c, e.preference_key());
        let is_listed = Visibility::load(&c.defaults).is_item_visible(key);
        let name = if e.id.starts_with("command:") { e.name.clone() } else { e.name.clone() };
        let mut line = Line::item(&e.id, name.clone()).icon(e.icon.clone()).alias(c, key, &name).off(!is_listed);
        if let Some(action) = HotKeyAction::from_entry(e).filter(|a| !matches!(a, HotKeyAction::Command(id) if !id.accepts_hotkey())) {
            if matches!(e.kind, Kind::Command | Kind::QuickAction) && c.shortcuts.keys.get(&action).is_some() {
                if !is_on {
                    line = line.sub(tr!("Shortcut saved while this feature is off."));
                } else if !is_listed {
                    line = line.sub(tr!("Hidden from search · Shortcut still works"));
                }
            }
            line = line.recorder(c, action);
        }
        line.listed(c, key, &name)
    }
    /// Everything of one kind, hidden or not, except what a feature's own page lists.
    fn items(&mut self, kind: Kind, prompt: String) {
        let c = self.c;
        let on = Visibility::load(&c.defaults).is_kind_enabled(kind);
        self.group(self.tab.title()).enabled(on);
        self.filter_line(prompt);
        let mut all: Vec<&AppEntry> = c.index.of(kind).filter(|e| e.settings_owner.is_none()).collect();
        // Only which ones: in the order of their scores the line being edited would move away.
        if !c.settings.filter.trim().is_empty() {
            let found = c.index.matching(
                &c.settings.filter,
                &Context { defaults: &c.defaults, ranking: &c.ranking, now: c.now(), has_hot_key: &|e| c.hotkey_caps(e).is_some() },
            );
            all.retain(|e| found.contains(e.id.as_str()));
        }
        if all.is_empty() {
            let filter = &c.settings.filter;
            self.line(Line::note(if filter.is_empty() { tr!("Nothing here yet.") } else { tr!("No matches for “%@”.", filter) }).with("middle", true));
        }
        let lines: Vec<Line> = all.into_iter().map(|e| self.item_line(e, on)).collect();
        self.lines(lines);
    }
    pub(super) fn launcher_items(&mut self) {
        match self.tab {
            SettingsTab::Applications => {
                self.category(Kind::Application, "Enable Applications");
                self.search_scopes();
                self.items(Kind::Application, tr!("Search applications…"));
            }
            SettingsTab::SystemSettings => {
                self.category(Kind::SystemSettings, "Enable System Settings");
                self.items(Kind::SystemSettings, tr!("Search System Settings…"));
            }
            _ => {
                self.category(Kind::SystemAction, "Enable System Actions");
                self.items(Kind::SystemAction, tr!("Search system actions…"));
            }
        }
    }
    /// The commands a feature brings, in a group of their own.
    pub(super) fn feature_commands(&mut self, title: &str, on: bool, except: &[CommandId]) {
        self.group(title).enabled(on);
        self.command_lines(on, except);
    }
    pub(super) fn command_lines(&mut self, on: bool, except: &[CommandId]) {
        let mine = CommandId::ALL.iter().copied().filter(|id| id.owner() == Some(self.tab) && !except.contains(id));
        let lines: Vec<Line> = mine.map(|id| self.item_line(&AppEntry::command(id), on)).collect();
        self.lines(lines);
    }
    pub(super) fn command_line(&mut self, id: CommandId, on: bool) {
        let line = self.item_line(&AppEntry::command(id), on);
        self.line(line);
    }

    // ---- Places

    fn search_scopes(&mut self) {
        let c = self.c;
        let all = c.search_scopes();
        self.group("Search Scopes");
        for scope in &all {
            let title = if scope == START_MENU { tr!("Start menu") } else { scope.clone() };
            let icon = if scope == START_MENU {
                Icon::symbol("square.grid.2x2")
            } else {
                Icon::file(scopes::expand(scope, &c.cx.platform.home_folder()))
            };
            let gone = scope.clone();
            self.place(scope, title, icon, move |c| {
                let mut all = c.search_scopes();
                all.retain(|s| *s != gone);
                c.set_setting(Key::SearchScopes, all.into());
            });
        }
        let mut bar = Line::bar("add").button(tr!("Add…"), |c| {
            let how = Choose::folder(tr!("Choose a folder to include in the launcher."), tr!("Add"));
            c.background(move |p| p.choose_file(&how), |c, path| {
                let mut all = c.search_scopes();
                all.extend(path);
                let all = scopes::normalize(&all, &c.cx.platform.home_folder());
                c.set_setting(Key::SearchScopes, all.into());
                c.look_for_places();
            });
        });
        if all != scopes::defaults() {
            bar = bar.button(tr!("Restore Defaults"), |c| c.set_setting(Key::SearchScopes, scopes::defaults().into()));
        }
        self.line(bar);
    }
    /// A folder in a list of them, with a warning when it is no longer there.
    pub(super) fn place(&mut self, scope: &str, title: String, icon: Icon, remove: impl Fn(&mut Core) + Send + Sync + 'static) {
        let mut line = Line::item(scope, title.clone()).icon(icon).with("path", true);
        if self.c.settings.missing.contains(scope) {
            line = line.with("faint", true).mark("exclamationmark.triangle.fill", tr!("This location no longer exists."), "warning");
        }
        self.line(line.remove(tr!("Remove %@", title), remove));
    }

    // ---- Commands

    pub(super) fn commands(&mut self) {
        let c = self.c;
        self.category(Kind::Command, "Enable Commands");
        self.items(Kind::Command, tr!("Search commands…"));
        let on = c.defaults.bool(Key::CustomCommandsEnabled);
        self.group("Custom Commands")
            .line(
                Line::new("Enable custom commands")
                    .sub(tr!("Run as you in PowerShell, or the interpreter a #! line names. Use full program paths."))
                    .switch(c, Key::CustomCommandsEnabled),
            )
            .line(Line::new("Show in launcher").dim(!on).switch(c, Key::CustomCommandsShowInLauncher));
        self.untitled("Custom Commands").enabled(on).footer(tr!("Import reads a folder of Raycast script commands."));
        self.command_lines(on, &[]);
        let mut all: Vec<&CustomCommand> = c.commands.store.all().iter().collect();
        all.sort_by(|a, b| ajar_core::text::name_compare(&a.name, &b.name));
        if all.is_empty() {
            self.line(Line::note(tr!("No custom commands yet.")));
        }
        for command in all {
            let (id, name) = (command.id, &command.name);
            let is_listed = command.is_enabled && command.in_root_search && c.defaults.bool(Key::CustomCommandsShowInLauncher);
            let mut line = Line::item(&command.entry_id(), name.clone()).icon(Icon::tile(command.symbol(), self.tab.tint()));
            if !command.in_root_search {
                line = line.mark("eye.slash", tr!("Hidden from root search"), "plain");
            }
            self.line(
                line.alias(c, &command.entry_id(), name)
                    .off(!is_listed)
                    .recorder(c, HotKeyAction::CustomCommand(id))
                    .off(!command.is_enabled)
                    .edit(tr!("Edit %@", name), move |c| c.edit_custom_command(c.custom_command(id).cloned()))
                    .delete(tr!("Delete %@", name), move |c| c.delete_custom_command(id))
                    .toggle(command.is_enabled, move |c, on| c.enable_custom_command(id, on))
                    .small(tr!("Turning this off also disables its shortcut.")),
            );
        }
        self.line(Line::action("Add Custom Command", |c| c.edit_custom_command(None)))
            .line(Line::action("Import Raycast Scripts", Core::import_scripts));
    }

    // ---- Fallbacks

    pub(super) fn fallbacks(&mut self) {
        let c = self.c;
        let all = c.offered_fallbacks();
        let off = Fallback::disabled(&c.defaults);
        self.group("Fallbacks").footer(tr!("Shown below every search as “Use … with”. Includes quicklinks with an {argument}."));
        if all.is_empty() {
            self.line(Line::note(tr!("Nothing to offer — their features are off.")).with("middle", true));
        }
        for (i, f) in all.iter().enumerate() {
            let Some(entry) = c.fallback_entry(f) else { continue };
            let name = if matches!(f, Fallback::Builtin(_)) { entry.name.clone() } else { entry.name.clone() };
            let id = f.id();
            let swap = |to: isize| {
                let id = f.id();
                move |c: &mut Core| {
                    // All of them are kept, not only the two that change places.
                    let mut order: Vec<String> = c.offered_fallbacks().iter().map(Fallback::id).collect();
                    let Some(at) = order.iter().position(|o| *o == id) else { return };
                    if let Some(to) = at.checked_add_signed(to).filter(|to| *to < order.len()) {
                        order.swap(at, to);
                        Fallback::set_order(&mut c.defaults, order);
                    }
                }
            };
            self.line(
                Line::item(&id, name.clone())
                    .sub(entry.kind.label())
                    .icon(entry.icon.clone())
                    .control(json!({ "k": "button", "symbol": "chevron.up", "label": tr!("Move %@ up", name) }), {
                        let go = swap(-1);
                        move |c, _| go(c)
                    })
                    .off(i == 0)
                    .control(json!({ "k": "button", "symbol": "chevron.down", "label": tr!("Move %@ down", name) }), {
                        let go = swap(1);
                        move |c, _| go(c)
                    })
                    .off(i + 1 == all.len())
                    .check(!off.contains(&id), tr!("Offer %@ as a fallback", name), String::new(), move |c, on| {
                        Fallback::set_enabled(&mut c.defaults, &id, on)
                    }),
            );
        }
    }
}

impl Core {
    /// Every destination there is right now, switched on or not, in the user's order.
    pub(crate) fn offered_fallbacks(&self) -> Vec<Fallback> {
        let shown = Visibility::load(&self.defaults);
        // The commands page is Define's only switch, so hiding the command there hides this too.
        let is_shown = |f: &BuiltinFallback| *f != BuiltinFallback::Define || shown.is_visible(&AppEntry::command(f.command()));
        let available: Vec<Fallback> = BuiltinFallback::ALL
            .into_iter()
            .filter(|f| self.offers(f.command()) && is_shown(f))
            .map(Fallback::Builtin)
            .chain(self.fallback_quicklinks().into_iter().map(|q| Fallback::Quicklink(q.id.to_string())))
            .collect();
        Fallback::ordered(&available, &Fallback::stored_order(&self.defaults))
    }
    pub(crate) fn fallback_entry(&self, f: &Fallback) -> Option<AppEntry> {
        match f {
            Fallback::Builtin(b) => Some(AppEntry::command(b.command())),
            Fallback::Quicklink(_) => self.quicklink_entry_of(&f.id()),
        }
    }
}
