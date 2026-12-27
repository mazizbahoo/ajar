//! The pages of the features.

use super::{Line, Page};
use crate::dialog::{Dialog, Role, Tone};
use crate::files::Status;
use crate::{calculator, Core};
use ajar_core::clipboard;
use ajar_core::emoji::Tone as SkinTone;
use ajar_core::files::{self, IgnoreList};
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::l10n::tr;
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::stores::Visibility;
use ajar_core::launcher::{CommandId, Kind, WindowCommand};
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::snippets::Stored;
use ajar_core::tr;
use ajar_core::window_management::presets::ShortcutPreset;
use ajar_core::window_management::WindowCycle;
use ajar_platform::Choose;
use serde_json::{json, Value};

impl Line {
    /// A line that is one button, named as a search finds it.
    pub(super) fn action(title: &str, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        let mut line = Self::bar(title).button(tr(title), act);
        line.set("name", title);
        line
    }
    /// The switch added last is one of a list: smaller, with a word on what else it does.
    pub(super) fn small(mut self, hint: String) -> Self {
        if let Some(c) = self.controls.last_mut() {
            c.view.insert("small".into(), true.into());
            c.view.insert("hint".into(), hint.into());
        }
        self
    }
    /// Pushes what follows to the far side.
    pub(super) fn gap(mut self) -> Self {
        self.controls.push(super::Control { view: super::object(json!({ "k": "gap" })), act: None });
        self
    }
}

impl Page<'_> {
    /// A feature's switch, and whether the launcher shows it.
    fn feature(&mut self, title: &str, subtitle: String, key: Key, shows: Option<(&str, Key)>) -> bool {
        let c = self.c;
        let on = c.defaults.bool(key);
        let tab = self.tab;
        self.untitled(tab.title()).line(Line::new(title).lead(tab).sub(subtitle).switch(c, key));
        if let Some((title, key)) = shows {
            self.line(Line::new(title).dim(!on).switch(c, key));
        }
        on
    }

    pub(super) fn clipboard(&mut self) {
        let c = self.c;
        let on = self.feature("Enable Clipboard History", tr!("Keep copied items ready to reuse."), Key::ClipboardEnabled, None);
        self.feature_commands("Commands", on, &[]);
        let ages = [
            (1, tr!("1 Day")),
            (7, tr!("1 Week")),
            (30, tr!("1 Month")),
            (90, tr!("3 Months")),
            (180, tr!("6 Months")),
            (365, tr!("1 Year")),
            (-1, tr!("Forever")),
        ];
        let actions = clipboard::DefaultAction::ALL.map(|a| (a.raw().into(), a.title(None)));
        self.group("History")
            .enabled(on)
            .line(Line::new("Keep history for").choice(c, Key::ClipboardRetention, ages.map(|(d, t)| (d.into(), t)).into()))
            .line(
                Line::new("Search text in images and PDFs")
                    .sub(tr!("Recognized on this PC while idle."))
                    .switch(c, Key::ClipboardTextSearchEnabled),
            )
            .line(
                Line::new("Default action")
                    .sub(tr!("↵ does this, and Paste takes its shortcut."))
                    .choice(c, Key::ClipboardDefaultAction, actions.into()),
            );
        self.group("Excluded Applications").enabled(on).footer(tr!("Copies from these apps aren't recorded."));
        self.excluded_apps(Key::ClipboardDisabledApps);
        // In use with the feature off too, so what was kept can still go.
        self.untitled("Excluded Applications").line(
            Line::new("Clear history")
                .sub(tr!("Removes every entry except pinned ones."))
                .button(tr!("Clear…"), |c| {
                    let everywhere = tr!("This also clears your other PCs and can't be undone.");
                    let dialog = Dialog::confirm(tr!("Clear clipboard history?"), tr!("Clear History"), Role::Destructive)
                        .message(if c.syncs_clipboard() { everywhere } else { tr!("This can't be undone.") })
                        .symbol(SettingsTab::Clipboard.symbol(), Tone::Danger);
                    c.confirm(dialog, Core::clear_clips);
                })
                .dangerous(),
        );
    }
    /// The apps something is kept away from, and a way to add another.
    pub(super) fn excluded_apps(&mut self, key: Key) {
        let c = self.c;
        let all = c.defaults.list(key);
        for app in &all {
            let (name, icon) = c.app_named(app).unwrap_or_else(|| (short_name(app), Icon::plain("app.dashed")));
            let gone = app.clone();
            self.line(Line::item(app, name.clone()).icon(icon).remove(tr!("Stop excluding %@", name), move |c| {
                let mut all = c.defaults.list(key);
                all.retain(|a| *a != gone);
                c.set_setting(key, all.into());
            }));
        }
        let mut options = c.app_options();
        options.retain(|o| !all.iter().any(|a| o["value"] == **a));
        let view = json!({ "k": "pick", "title": tr!("Add Application…"), "prompt": tr!("Search apps…"), "options": options });
        self.line(Line::bar("add app").control(view, move |c, v| {
            let mut all = c.defaults.list(key);
            if let Some(app) = v.as_str().filter(|a| !all.iter().any(|b| b == a)) {
                all.push(app.into());
                c.set_setting(key, all.into());
            }
        }));
    }

    pub(super) fn emoji(&mut self) {
        let c = self.c;
        let on = self.feature("Enable Emoji Search", tr!("Find and insert emoji and symbols."), Key::EmojiEnabled, None);
        self.feature_commands("Commands", on, &[]);
        let columns = [6, 7, 8, 9, 10].map(|n| json!({ "value": n, "title": n.to_string(), "label": tr!("%@ columns", n.to_string()) }));
        let tones = SkinTone::ALL.map(|t| json!({ "value": t.raw(), "title": t.title(), "text": t.apply("👋"), "points": 16 }));
        self.group("Appearance")
            .enabled(on)
            .line(Line::new("Column Count").with("stacked", true).control(
                json!({ "k": "columns", "value": c.defaults.get(Key::EmojiGridColumns), "options": columns }),
                |c, v| c.set_setting(Key::EmojiGridColumns, v.clone()),
            ))
            .line(Line::new("Emoji Skin Tone").control(
                json!({ "k": "segments", "value": c.defaults.get(Key::EmojiSkinTone), "options": tones }),
                |c, v| c.set_setting(Key::EmojiSkinTone, v.clone()),
            ));
    }

    pub(super) fn navigation(&mut self) {
        let c = self.c;
        let on = self.feature("Enable navigation", tr!("Switch windows and search menu bar items."), Key::NavigationEnabled, None);
        self.feature_commands("Commands", on, &[CommandId::SearchMenuItems]);
        // The two settings only this command reads stand with it.
        self.group("Search Menu Bar Items").enabled(on);
        self.command_line(CommandId::SearchMenuItems, on);
        self.line(Line::new("Show window menu items").switch(c, Key::MenuSearchShowsAppleMenu))
            .line(Line::new("Excluded Applications").sub(tr!("Their menus are never searched.")));
        self.excluded_apps(Key::MenuSearchDisabledApps);
    }

    pub(super) fn notes(&mut self) {
        let c = self.c;
        let on = self.feature("Enable Notes", tr!("Plain Markdown in a floating editor."), Key::NotesEnabled, None);
        let renders = c.defaults.bool(Key::NotesRendersMarkdown);
        let (folder, home) = (c.notes_folder(), c.cx.platform.home_folder());
        let mut place = Line::new("Notes Folder").sub(files::abbreviate(&folder.to_string_lossy(), &home));
        if !c.defaults.get(Key::NotesFolder).is_null() {
            place = place.button(tr!("Use Default"), |c| c.set_setting(Key::NotesFolder, Value::Null));
        }
        self.group("Options")
            .enabled(on)
            .line(Line::new("Render Markdown").sub(tr!("Formats as you type.")).switch(c, Key::NotesRendersMarkdown))
            .line(Line::new("Show Formatting Bar").off(!renders).switch(c, Key::NotesShowsFormattingBar))
            .line(
                Line::new("Show in System Tray")
                    .sub(tr!("Right-click the icon to create or search notes."))
                    .switch(c, Key::NotesShowsInMenuBar),
            )
            .line(place.button(tr!("Choose…"), Core::choose_notes_folder));
        self.feature_commands("Commands", on, &[]);
    }

    pub(super) fn quicklinks(&mut self) {
        let c = self.c;
        let shows = Some(("Show in launcher", Key::QuicklinksShowInLauncher));
        let on = self.feature("Enable quicklinks", tr!("Open saved links and searches from the launcher."), Key::QuicklinksEnabled, shows);
        self.feature_commands("Commands", on, &[]);
        self.untitled("Quicklinks").enabled(on);
        let all = c.all_quicklinks();
        if !all.is_empty() {
            self.filter_line(tr!("Search quicklinks…"));
        }
        let typed = c.settings.filter.trim().to_lowercase();
        let found: Vec<_> = all.iter().filter(|q| q.name.to_lowercase().contains(&typed) || q.link.to_lowercase().contains(&typed)).collect();
        if all.is_empty() {
            self.line(Line::note(tr!("No quicklinks yet.")));
        } else if found.is_empty() {
            self.line(Line::note(tr!("No quicklink matches “%@”.", c.settings.filter)));
        }
        for q in found {
            let (id, name, entry) = (q.id, &q.name, q.entry_id());
            let mut line = Line::item(&entry, name.clone()).icon(Icon::tile(q.symbol(), self.tab.tint()));
            if q.is_pinned() {
                line = line.mark("pin.fill", tr!("Pinned to the top"), "plain");
            }
            if !q.in_root_search {
                line = line.mark("eye.slash", tr!("Hidden from root search"), "plain");
            }
            self.line(
                line.alias(c, &entry, name)
                    .off(!(q.is_enabled && q.in_root_search))
                    .recorder(c, HotKeyAction::Quicklink(id))
                    .off(!q.is_enabled)
                    .edit(tr!("Edit %@", name), move |c| c.edit_quicklink(c.quicklink(id).cloned()))
                    .delete(tr!("Delete %@", name), move |c| c.delete_quicklink(id, true))
                    .toggle(q.is_enabled, move |c, on| c.enable_quicklink(id, on))
                    .small(tr!("Turning this off also disables its shortcut.")),
            );
        }
        self.line(Line::action("Add Quicklink", |c| c.edit_quicklink(None)));
        self.group("Behaviour")
            .enabled(on)
            .line(Line::new("Open in a new window").sub(tr!("Where the app supports it.")).switch(c, Key::QuicklinkOpensNewWindow))
            .line(
                Line::new("Pass selected text as argument")
                    .sub(tr!("Fills the first argument when a shortcut opens the quicklink."))
                    .switch(c, Key::QuicklinkPassesSelectedText),
            )
            .line(
                Line::new("Confirm before deleting")
                    .sub(tr!("From the launcher's Actions menu."))
                    .switch(c, Key::QuicklinkConfirmsBeforeDelete),
            );
        self.group("Import & Export")
            .enabled(on)
            .line(
                Line::new("Import quicklinks")
                    .sub(tr!("From a JSON file; duplicates are skipped."))
                    .button(tr!("Import…"), Core::import_quicklinks),
            )
            .line(
                Line::new("Export quicklinks")
                    .sub(tr!("To a JSON file."))
                    .button(tr!("Export…"), Core::export_quicklinks)
                    .off(all.is_empty()),
            );
    }

    pub(super) fn snippets(&mut self) {
        let c = self.c;
        let on = c.defaults.bool(Key::SnippetsEnabled);
        let tab = self.tab;
        // Switching it on also agrees to keys being listened to, which is asked first.
        self.untitled("Snippets")
            .line(
                Line::new("Enable snippets")
                    .lead(tab)
                    .sub(tr!("Expand templates from the launcher or by keyword."))
                    .toggle(on, |c, on| if on { c.enable_snippets() } else { c.set_setting(Key::SnippetsEnabled, false.into()) }),
            )
            .line(Line::new("Show in launcher").dim(!on).switch(c, Key::SnippetsShowInLauncher));
        self.untitled("Snippets").enabled(on).line(
            Line::new("Default action").sub(tr!("↵ does this, and Paste takes its shortcut.")).choice(
                c,
                Key::SnippetDefaultAction,
                vec![("paste".into(), tr!("Paste")), ("copy".into(), tr!("Copy to Clipboard"))],
            ),
        );
        self.feature_commands("Commands", on, &[]);
        self.group("Library").enabled(on);
        let mut all: Vec<&Stored> = c.all_snippets().iter().collect();
        all.sort_by(|a, b| ajar_core::text::name_compare(&a.snippet.name, &b.snippet.name));
        if all.is_empty() {
            self.line(Line::note(tr!("No snippets yet.")));
        }
        for s in all {
            let (name, file) = (&s.snippet.name, s.file_name());
            let keyword = s.snippet.keyword.as_deref().map(str::trim).filter(|k| !k.is_empty());
            let (id, record) = (s.id().to_owned(), s.clone());
            self.line(
                Line::item(s.id(), name.clone())
                    .sub(keyword.map_or(file.clone(), |k| format!("{k} · {file}")))
                    .icon(Icon::tile("text.quote", self.tab.tint()))
                    .recorder(c, HotKeyAction::Snippet(s.id().into()))
                    .off(!s.snippet.is_enabled)
                    .edit(tr!("Edit %@", name), move |c| c.edit_snippet(c.snippet(&id).cloned()))
                    .delete(tr!("Delete %@", name), move |c| c.delete_snippet(&record)),
            );
        }
        self.line(Line::new("New Snippet").button(tr!("Add…"), |c| c.edit_snippet(None)));
        let home = c.cx.platform.home_folder();
        let folder = c.snippets_folder().to_string_lossy().into_owned();
        let mut line = Line::new("Snippets Folder").sub(files::abbreviate(&folder, &home));
        if !c.defaults.get(Key::SnippetsFolder).is_null() {
            line = line.button(tr!("Use Default"), |c| c.set_setting(Key::SnippetsFolder, Value::Null));
        }
        self.line(
            line.button(tr!("Choose…"), |c| {
                let how = Choose::folder(tr!("Choose a folder for your snippets."), tr!("Choose"));
                c.background(move |p| p.choose_file(&how), |c, path| {
                    if let Some(path) = path {
                        let kept = files::abbreviate(&path, &c.cx.platform.home_folder());
                        c.set_setting(Key::SnippetsFolder, kept.into());
                    }
                });
            })
            .button(tr!("Open Folder"), move |c| {
                let folder = c.snippets_folder();
                c.act(move |p| {
                    let _ = std::fs::create_dir_all(&folder);
                    p.open(&folder.to_string_lossy())
                });
            }),
        );
        if let Some((title, message)) = c.snippet_notice() {
            self.untitled("Snippet notice").enabled(on).line(
                Line::item("notice", title)
                    .sub(message)
                    .icon(Icon::symbol("exclamationmark.triangle"))
                    .with("tone", "warning")
                    .with("wrap", true)
                    .button(tr!("Retry"), Core::reload_snippets),
            );
        }
    }

    pub(super) fn file_search(&mut self) {
        let c = self.c;
        let on = self.feature(
            "Enable File Search",
            tr!("Indexes your disk for instant results."),
            Key::FileSearchEnabled,
            Some(("Include file results in the launcher", Key::FileSearchShowInLauncher)),
        );
        let (summary, can_rebuild) = match &c.files.status {
            Status::Off => (tr!("Not indexed"), false),
            Status::Building { items } => (tr!("Indexing… %@ items", count(*items)), false),
            Status::Ready { items, built_at } => {
                let ago = calculator::relative_moment(&c.calc.calendar, *built_at, c.now());
                (tr!("%@ items · Built %@", count(*items), ago), true)
            }
            Status::Failed => (tr!("The last build failed"), true),
        };
        self.group("Index")
            .enabled(on)
            .footer(tr!("Built once, then kept current as files change. Indexing uses extra memory only while it runs."))
            .line(Line::new("Indexed Items").sub(summary).button(tr!("Rebuild Index"), Core::rebuild_index).off(!can_rebuild));
        self.feature_commands("Commands", on, &[]);

        let all = c.file_scopes();
        self.group("Search Scopes").enabled(on).footer(tr!(
            "Only these folders and their contents are indexed. Subfolders already included do not need to be added separately."
        ));
        let home = c.cx.platform.home_folder();
        for scope in &all {
            let gone = scope.clone();
            self.place(scope, files::native(scope), Icon::file(files::native(&files::expand(scope, &home))), move |c| {
                let mut all = c.file_scopes();
                all.retain(|s| *s != gone);
                c.set_setting(Key::FileSearchScopes, all.into());
            });
        }
        let mut bar = Line::bar("add").button(tr!("Add…"), |c| {
            let how = Choose::folder(tr!("Choose a folder to index and search."), tr!("Add"));
            c.background(move |p| p.choose_file(&how), |c, path| {
                let Some(path) = path else { return };
                let before = c.file_scopes();
                let mut all = before.clone();
                all.push(path);
                let all = files::normalize_scopes(&all, &c.cx.platform.home_folder());
                if all == before {
                    // It is in there already, perhaps gone until now.
                    c.rebuild_index();
                } else {
                    c.set_setting(Key::FileSearchScopes, all.into());
                }
                c.look_for_places();
            });
        });
        if all != files::DEFAULT_SCOPES {
            bar = bar.button(tr!("Restore Defaults"), |c| c.set_setting(Key::FileSearchScopes, Value::Null));
        }
        self.line(bar).line(
            Line::new("Include hidden files")
                .sub(tr!("Hidden files and folders, and those whose names start with a dot, like ~\\.config."))
                .switch(c, Key::FileSearchIncludesHiddenFiles),
        );

        let patterns = c.ignore_patterns();
        self.group("Ignore Patterns").enabled(on).footer(tr!(
            "Matching folders are skipped while indexing. A name like node_modules or *.tmp matches anywhere; a path like ~\\Videos skips that folder."
        ));
        for pattern in &patterns {
            let gone = pattern.clone();
            let title = if pattern.contains('/') { files::native(pattern) } else { pattern.clone() };
            self.line(Line::item(pattern, title.clone()).with("path", true).remove(tr!("Remove %@", title), move |c| c.stop_ignoring(&gone)));
        }
        let draft = json!({ "k": "draft", "prompt": tr!("node_modules, *.tmp or ~\\Videos"), "label": tr!("Pattern"), "title": tr!("Add") });
        let mut bar = Line::bar("add")
            .control(draft, |c, v| c.ignore(v.as_str().unwrap_or_default()))
            .button(tr!("Add Folder…"), |c| {
                let how = Choose::folder(tr!("Choose a folder to leave out of the index."), tr!("Add"));
                c.background(move |p| p.choose_file(&how), |c, path| {
                    if let Some(path) = path {
                        let home = c.cx.platform.home_folder();
                        c.ignore(&files::abbreviate(&path, &home));
                    }
                });
            });
        if patterns != IgnoreList::patterns(&[], &[]) {
            bar = bar.button(tr!("Restore Defaults"), |c| {
                c.set_setting(Key::FileSearchIgnorePatterns, json!([]));
                c.set_setting(Key::FileSearchRemovedDefaultPatterns, json!([]));
            });
        }
        self.line(bar);
    }

    // ---- Window management

    pub(super) fn window_management(&mut self) {
        let c = self.c;
        let shows = Some(("Show in launcher", Key::WindowManagementShowInLauncher));
        let on = self.feature("Enable window management", tr!("Moves the last window you used."), Key::WindowManagementEnabled, shows);
        let cycle = WindowCycle::from_raw(c.defaults.str(Key::WindowCycle)).unwrap_or(WindowCycle::Off);
        let gap = c.defaults.int(Key::WindowGap);
        self.group("Options")
            .enabled(on)
            .line(Line::new("Cycling").sub(cycle.detail()).choice(c, Key::WindowCycle, WindowCycle::ALL.map(|w| (w.raw().into(), w.title())).into()))
            .line(
                Line::new("Gap between windows")
                    .sub(tr!("Between tiled windows and screen edges."))
                    .text(tr!("%@ pt", gap.to_string()))
                    .control(json!({ "k": "stepper", "value": gap, "min": 0, "max": 40, "step": 2 }), |c, v| {
                        c.set_setting(Key::WindowGap, v.as_i64().unwrap_or(0).clamp(0, 40).into())
                    }),
            )
            .line(
                Line::new("Wrap around displays")
                    .sub(tr!("Moving past the last display returns to the first."))
                    .switch(c, Key::WindowWrapsDisplays),
            )
            .line(
                Line::new("Keep aspect ratio")
                    .sub(tr!("Off keeps a window's size when it moves to another display."))
                    .switch(c, Key::WindowKeepsProportions),
            );
        let chosen = c.settings.preset;
        let mut presets = vec![json!({ "value": Value::Null, "title": tr!("Choose…") })];
        presets.extend(ShortcutPreset::ALL.map(|p| json!({ "value": p.raw(), "title": p.title() })));
        self.line(
            Line::new("Shortcut preset")
                .sub(tr!("Fills in another app's shortcuts. Others stay as they are."))
                .pick(json!(chosen.map(ShortcutPreset::raw)), presets, |c, v| {
                    c.settings.preset = v.as_str().and_then(ShortcutPreset::from_raw)
                })
                .button(tr!("Apply"), |c| c.settings.preset.into_iter().for_each(|p| c.apply_window_preset(p)))
                // What is bound now decides, so one change to a preset in use makes it of use again.
                .off(chosen.is_none() || chosen == c.window_preset()),
        );
        self.window_layouts(on);
        self.window_rooms(on);
        self.feature_commands("Layout and Room Commands", on, &[]);
        self.window_sizes(on);

        let is_listed = c.defaults.bool(Key::WindowManagementShowInLauncher);
        let mut group = None;
        for command in WindowCommand::ALL.iter().copied() {
            if group.replace(command.group()) != Some(command.group()) {
                self.group(command.group().title()).enabled(on);
            }
            let (id, name) = (command.entry_id(), ajar_core::l10n::name(command.name()));
            let line = Line::item(&id, name.clone()).icon(Icon::tile(command.symbol(), self.tab.tint()));
            self.line(self.window_item(line, &id, &name, is_listed, HotKeyAction::WindowCommand(command)).listed(c, &id, &name));
        }
    }
    /// The alias counts only while the launcher shows the item.
    fn window_item(&self, line: Line, id: &str, name: &str, is_listed: bool, action: HotKeyAction) -> Line {
        let c = self.c;
        let is_visible = Visibility::load(&c.defaults).is_item_visible(id);
        line.alias(c, id, name).off(!(is_listed && is_visible)).recorder(c, action)
    }
    fn window_layouts(&mut self, on: bool) {
        /// Up to here a field to search them is only in the way.
        const FEW: usize = 6;
        let c = self.c;
        let is_listed = c.defaults.bool(Key::WindowLayoutsShowInLauncher);
        let all = c.windows.layouts.all();
        self.group("Window Layouts").enabled(on).line(Line::new("Show layouts in launcher").switch(c, Key::WindowLayoutsShowInLauncher));
        let filter = if all.len() > FEW { c.settings.filter.trim().to_lowercase() } else { String::new() };
        if all.len() > FEW {
            self.filter_line(tr!("Search layouts…"));
        }
        let found: Vec<_> = all.iter().filter(|l| l.name.to_lowercase().contains(&filter)).collect();
        if all.is_empty() {
            self.line(Line::note(tr!("Save an arrangement, then restore it with one shortcut.")));
        } else if found.is_empty() {
            self.line(Line::note(tr!("No layout matches “%@”.", c.settings.filter)));
        }
        for l in found {
            let (id, entry, name) = (l.id, l.entry_id(), &l.name);
            let line = Line::item(&entry, name.clone()).sub(l.summary()).icon(Icon::tile(l.symbol(), self.tab.tint()));
            self.line(
                self.window_item(line, &entry, name, is_listed, HotKeyAction::WindowLayout(id))
                    .glyph("play", tr!("Run this layout"), move |c| c.run_window_layout(id))
                    .edit(tr!("Edit %@", name), move |c| c.edit_window_layout(c.windows.layouts.get(id).cloned()))
                    .glyph("plus.square.on.square", tr!("Duplicate"), move |c| c.duplicate_window_layout(id))
                    .delete(tr!("Delete %@", name), move |c| c.delete_window_layout(id))
                    .listed(c, &entry, name),
            );
        }
        self.line(Line::action("New Layout", |c| c.edit_window_layout(None)))
            .line(Line::action("Create Layout from Current Windows", Core::capture_window_layout));
    }
    fn window_rooms(&mut self, on: bool) {
        let c = self.c;
        let is_listed = c.defaults.bool(Key::WindowRoomsShowInLauncher);
        self.group("Rooms").enabled(on).line(Line::new("Show rooms in launcher").switch(c, Key::WindowRoomsShowInLauncher));
        if c.rooms.store.all().is_empty() {
            self.line(Line::note(tr!("Save a project's windows as a room, then walk into it with one shortcut.")));
        }
        for room in c.rooms.store.all() {
            let (id, entry, name) = (room.id, room.entry_id(), &room.name);
            let line = Line::item(&entry, name.clone())
                .sub(format!("{} · {}", room.summary(), c.rooms.layout_of(room).title()))
                .icon(Icon::tile(ajar_core::window_management::rooms::SYMBOL, self.tab.tint()));
            self.line(
                self.window_item(line, &entry, name, is_listed, HotKeyAction::WindowRoom(id))
                    .glyph("play", tr!("Enter this room"), move |c| c.enter_room(id))
                    .glyph("macwindow.badge.plus", tr!("Choose its windows"), move |c| c.edit_room_windows(id))
                    .delete(tr!("Delete %@", name), move |c| c.delete_room(id))
                    .listed(c, &entry, name),
            );
        }
        self.line(Line::action("New Room", |c| c.run_command(CommandId::CreateRoom)));
    }
    fn window_sizes(&mut self, on: bool) {
        let c = self.c;
        let is_listed = c.defaults.bool(Key::WindowManagementShowInLauncher);
        self.group("Custom Sizes").enabled(on);
        for size in c.windows.sizes.all() {
            let (id, entry, name) = (size.id, size.entry_id(), &size.name);
            let line = Line::item(&entry, name.clone()).sub(size.summary()).icon(Icon::tile(crate::window_management::SIZE_SYMBOL, self.tab.tint()));
            self.line(
                self.window_item(line, &entry, name, is_listed, HotKeyAction::CustomWindowSize(id))
                    .edit(tr!("Edit %@", name), move |c| c.edit_window_size(c.windows.sizes.get(id).cloned()))
                    .delete(tr!("Delete %@", name), move |c| c.delete_window_size(id))
                    .listed(c, &entry, name),
            );
        }
        self.line(Line::action("New Custom Size", |c| c.edit_window_size(None)));
    }
}

/// `C:\Program Files\App\app.exe` as people know it.
pub(super) fn short_name(identity: &str) -> String {
    let file = identity.rsplit(['\\', '/']).next().unwrap_or(identity);
    file.strip_suffix(".exe").unwrap_or(file).to_owned()
}
fn count(n: usize) -> String {
    let digits = n.to_string();
    ajar_core::calc::format::grouped(&digits)
}

impl Core {
    pub(crate) fn app_options(&self) -> Vec<Value> {
        let apps = self.index.of(Kind::Application);
        apps.filter_map(|e| Some(json!({ "value": e.bundle_id.as_ref()?, "title": e.name, "icon": e.icon }))).collect()
    }
    pub(crate) fn file_scopes(&self) -> Vec<String> {
        if self.defaults.get(Key::FileSearchScopes).is_array() {
            self.defaults.list(Key::FileSearchScopes)
        } else {
            files::DEFAULT_SCOPES.map(String::from).to_vec()
        }
    }
    pub(crate) fn ignore_patterns(&self) -> Vec<String> {
        IgnoreList::patterns(
            &self.defaults.list(Key::FileSearchIgnorePatterns),
            &self.defaults.list(Key::FileSearchRemovedDefaultPatterns),
        )
    }
    /// One of ours that was removed comes back; any other is the user's own.
    fn ignore(&mut self, typed: &str) {
        let pattern = IgnoreList::typed(typed);
        if pattern.is_empty() || self.ignore_patterns().contains(&pattern) {
            return;
        }
        let is_ours = IgnoreList::patterns(&[], &[]).contains(&pattern);
        let key = if is_ours { Key::FileSearchRemovedDefaultPatterns } else { Key::FileSearchIgnorePatterns };
        let mut all = self.defaults.list(key);
        if is_ours { all.retain(|p| *p != pattern) } else { all.push(pattern) }
        self.set_setting(key, all.into());
    }
    fn stop_ignoring(&mut self, pattern: &str) {
        let is_ours = IgnoreList::patterns(&[], &[]).iter().any(|p| p == pattern);
        let key = if is_ours { Key::FileSearchRemovedDefaultPatterns } else { Key::FileSearchIgnorePatterns };
        let mut all = self.defaults.list(key);
        if is_ours { all.push(pattern.into()) } else { all.retain(|p| p != pattern) }
        self.set_setting(key, all.into());
    }
}
