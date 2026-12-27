//! Quicklinks at work: opening them with their placeholders filled in, and keeping the library.

use crate::dialog::{Button, Dialog, Role, Tone};
use crate::Core;
use ajar_core::deeplink::{has_scheme, Source};
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::{Aliases, AppEntry, Favorites, Icon, IconTint, Kind, Visibility};
use ajar_core::palette::PaletteMode;
use ajar_core::quicklinks::destination::{contains_placeholder, uses_url_encoding, Destination};
use ajar_core::quicklinks::editor::Draft;
use ajar_core::quicklinks::store::QuicklinkStore;
use ajar_core::quicklinks::{archive, Quicklink, QuicklinkError, SYMBOL};
use ajar_core::settings::Key;
use ajar_core::snippets::template::{declared_arguments, expand_text, Context, Encoding, Values};
use ajar_core::{brand, tr};
use ajar_platform::{Choose, Clip, Error};
use std::collections::HashSet;
use uuid::Uuid;

#[derive(Default)]
pub struct Quicklinks {
    /// Opened with the feature.
    store: Option<QuicklinkStore>,
    /// The one asked to skip its app, for as long as its arguments are being filled in.
    forced: Option<Uuid>,
    pub editor: Option<Editor>,
    editors: u64,
}
pub struct Editor {
    pub id: u64,
    pub draft: Draft,
    /// The draft as it was opened, which the form starts from.
    pub first: Draft,
    /// The last placeholder picked, and how many were.
    pub insert: Option<(String, u64)>,
}

/// One go at opening a quicklink.
struct Attempt {
    id: Uuid,
    values: Values,
    /// Leaves out the app it is set to open with.
    forced: bool,
    /// The argument the selected text goes into.
    seeded: Option<String>,
}
enum Failure {
    /// Neither an address nor a path.
    Unresolvable,
    MissingFile(String),
    MissingApp(String),
    Refused(String, Error),
}

impl Quicklinks {
    pub(crate) fn revision(&self) -> u64 {
        self.store.as_ref().map_or(0, |s| s.revision)
    }
}

impl Core {
    // ---- The feature's switch

    pub(crate) fn quicklinks_setting_changed(&mut self, key: Key) {
        match key {
            Key::QuicklinksEnabled => self.apply_quicklinks_enabled(),
            Key::QuicklinksShowInLauncher => self.publish_quicklinks(),
            _ => {}
        }
    }
    pub(crate) fn apply_quicklinks_enabled(&mut self) {
        if self.defaults.bool(Key::QuicklinksEnabled) {
            self.quicklink_store();
        } else {
            self.cancel_quicklink();
            self.palette.remove_screen(PaletteMode::QuicklinkEditor);
            self.palette.remove_screen(PaletteMode::Quicklinks);
            self.quicklinks.store = None;
        }
        self.publish_quicklinks();
    }
    pub fn quicklink_store(&mut self) -> &mut QuicklinkStore {
        let folder = &self.data;
        self.quicklinks.store.get_or_insert_with(|| {
            let mut store = QuicklinkStore::new(folder);
            store.load();
            store
        })
    }
    /// Either switch off keeps them out of the launcher altogether.
    fn publish_quicklinks(&mut self) {
        let listed = self.defaults.bool(Key::QuicklinksEnabled) && self.defaults.bool(Key::QuicklinksShowInLauncher);
        let all = self.quicklinks.store.iter().flat_map(|s| s.enabled());
        let entries = all.filter(|q| listed && q.in_root_search).map(quicklink_entry).collect();
        self.index.set(Kind::Quicklink, entries);
    }
    pub fn quicklink(&self, id: Uuid) -> Option<&Quicklink> {
        self.quicklinks.store.as_ref()?.get(id)
    }
    pub fn quicklink_of(&self, entry: &AppEntry) -> Option<&Quicklink> {
        self.quicklink(Quicklink::id_of(&entry.id)?)
    }
    /// One that is switched on, and only while the feature is.
    fn openable(&self, id: Uuid) -> Option<Quicklink> {
        let on = self.defaults.bool(Key::QuicklinksEnabled);
        self.quicklink(id).filter(|q| on && q.is_enabled).cloned()
    }
    pub fn quicklink_rows(&self) -> Vec<Quicklink> {
        self.quicklinks.store.as_ref().map_or(vec![], |s| s.matching(self.palette.query()))
    }
    /// The whole library, those switched off included.
    pub(crate) fn all_quicklinks(&self) -> &[Quicklink] {
        self.quicklinks.store.as_ref().map_or(&[], QuicklinkStore::all)
    }
    pub(crate) fn quicklink_entry_of(&self, entry: &str) -> Option<AppEntry> {
        self.quicklink(Quicklink::id_of(entry)?).map(quicklink_entry)
    }
    pub fn has_quicklinks(&self) -> bool {
        self.quicklinks.store.as_ref().is_some_and(|s| s.enabled().next().is_some())
    }
    /// Those a typed query can go into.
    pub(crate) fn fallback_quicklinks(&self) -> Vec<&Quicklink> {
        let all = self.quicklinks.store.iter().flat_map(|s| s.enabled());
        all.filter(|q| self.defaults.bool(Key::QuicklinksEnabled) && contains_placeholder(&q.link)).collect()
    }

    // ---- Opening

    pub fn open_quicklink(&mut self, id: Uuid, forced: bool, values: Values) {
        self.attempt(Attempt { id, values, forced, seeded: None });
    }
    /// What the user's own shortcut for a quicklink does. Only here can the selected text fill an argument.
    pub fn open_quicklink_from_hotkey(&mut self, id: Uuid) {
        let Some(q) = self.openable(id) else { return };
        let is_asking = self.palette.is_visible() && self.palette.mode() == PaletteMode::Quicklinks;
        if is_asking && self.quicklink_rows().get(self.palette.selection).is_some_and(|q| q.id == id) {
            return self.hide_palette(true);
        }
        let first = declared_arguments(&q.link).into_iter().next();
        let seeded = first.filter(|a| self.defaults.bool(Key::QuicklinkPassesSelectedText) && a.options.is_empty());
        self.attempt(Attempt { id, values: Values::new(), forced: false, seeded: seeded.map(|a| a.name) });
    }
    /// The typed query goes into the first argument that needs a value.
    pub fn open_quicklink_with(&mut self, id: Uuid, query: &str) {
        let Some(q) = self.quicklink(id) else { return };
        let all = declared_arguments(&q.link);
        let into = all.iter().find(|a| !a.is_optional).or(all.first());
        let values = into.map(|a| (a.name.clone(), query.to_owned())).into_iter().collect();
        self.open_quicklink(id, false, values);
    }

    fn attempt(&mut self, mut a: Attempt) {
        let Some(q) = self.openable(a.id) else { return };
        a.forced |= self.quicklinks.forced == Some(a.id);
        let mut context = self.template_context();
        let before = self.fill_link(&q, &context, &a.values);
        // Nothing is read out of another app for a link that has to ask first anyway.
        if a.seeded.is_none() && !before.missing.is_empty() {
            return self.ask_in_header(&q, a);
        }
        let target = if before.reads_selection || a.seeded.is_some() {
            let target = self.paste_target();
            // Copying the selection presses keys, which would land in our own search field.
            self.hide_palette(false);
            target
        } else {
            None
        };
        self.background(
            move |p| {
                crate::snippets::complete_context(p, &mut context, target, true);
                context
            },
            move |c, context| {
                // It may have changed meanwhile, or gone.
                let Some(q) = c.openable(a.id) else { return };
                let mut a = a;
                let selected = context.selection.trim();
                if let Some(name) = a.seeded.take().filter(|_| !selected.is_empty()) {
                    a.values.insert(name, selected.into());
                }
                let out = c.fill_link(&q, &context, &a.values);
                if !out.missing.is_empty() {
                    return c.ask_in_header(&q, a);
                }
                c.quicklinks.forced = None;
                // It fails, rather than searching the web for nothing.
                if out.reads_selection && context.selection.is_empty() {
                    return c.report(&tr!("Couldn’t get the selected text"));
                }
                c.go_to(q, out.text, a.forced);
            },
        );
    }
    fn fill_link(&self, q: &Quicklink, context: &Context, values: &Values) -> ajar_core::snippets::template::Expanded {
        let encoded = uses_url_encoding(&q.link, &self.cx.platform.home_folder());
        expand_text(&q.link, context, values, if encoded { Encoding::Percent } else { Encoding::None })
    }
    /// Search Quicklinks is where arguments are asked for, whatever set the quicklink off.
    fn ask_in_header(&mut self, q: &Quicklink, a: Attempt) {
        self.quicklinks.forced = a.forced.then_some(q.id);
        self.show_palette(PaletteMode::Quicklinks, false, None);
        // After it is shown, which clears everything a screen starts with.
        let mut at = self.quicklink_rows().iter().position(|x| x.id == q.id);
        if at.is_none() {
            self.palette.rewrite_query("");
            at = self.quicklink_rows().iter().position(|x| x.id == q.id);
        }
        self.palette.selection = at.unwrap_or(0);
        self.palette.tokens.follow += 1;
        for (name, value) in a.values {
            self.palette.arguments.insert((q.entry_id(), name), value);
        }
        self.palette.pending_argument_entry = Some(q.entry_id());
    }
    fn go_to(&mut self, q: Quicklink, link: String, forced: bool) {
        self.hide_palette(false);
        // Ours stays in here: it was chosen here, so it never asks.
        if has_scheme(&link, brand::SCHEME) {
            return self.open_link(&link, Source::Own);
        }
        let app = q.open_with.clone().filter(|_| !forced);
        let new_window = self.defaults.bool(Key::QuicklinkOpensNewWindow);
        let target = link.clone();
        self.background(
            move |p| {
                let Some(place) = Destination::detect(&target, &p.home_folder()) else { return Err(Failure::Unresolvable) };
                if let Destination::Path(path) = &place {
                    // Named here, for Windows would only say that something was not found.
                    if !p.file_facts(path).exists {
                        return Err(Failure::MissingFile(path.clone()));
                    }
                }
                if let Some(gone) = app.as_ref().filter(|a| !p.is_installed(a)) {
                    return Err(Failure::MissingApp(gone.clone()));
                }
                let new_window = new_window && matches!(place, Destination::Web(_));
                p.open_with(place.text(), app.as_deref(), new_window).map_err(|e| Failure::Refused(place.text().into(), e))
            },
            move |c, opened| {
                if let Err(failure) = opened {
                    c.quicklink_failed(q, link, failure);
                }
            },
        );
    }
    fn quicklink_failed(&mut self, q: Quicklink, link: String, failure: Failure) {
        let title = tr!("Couldn’t Open %@", q.name);
        let symbol = q.icon.clone().unwrap_or(SYMBOL.into());
        let message = match failure {
            Failure::Unresolvable => tr!("“%@” isn't a URL, file path, or deeplink.", link),
            Failure::MissingFile(path) => tr!("Nothing exists at %@ any more.", path),
            Failure::Refused(target, e) => tr!("Windows could not open %@.\n\n%@", target, e.0),
            Failure::MissingApp(app) => {
                let name = self.app_named(&app).map_or_else(|| app_file_name(&app), |a| a.0);
                // The one failure with another way to go.
                let dialog = Dialog::confirm(title, tr!("Open with Default"), Role::Standard)
                    .message(tr!("%@ isn’t installed any more.", name))
                    .symbol(&symbol, Tone::Danger);
                return self.confirm(dialog, move |c| c.go_to(q, link, true));
            }
        };
        self.notice(title, message, &symbol, Tone::Danger);
    }
    pub(crate) fn notice(&mut self, title: String, message: String, symbol: &str, tone: Tone) {
        self.ask(Dialog::notice(title, message, symbol, tone), |_, _, _| {});
    }

    // ---- The library

    /// Runs a change, then hands the launcher the list. The highlight stays on its row.
    pub(crate) fn change_quicklinks<R>(&mut self, change: impl FnOnce(&mut QuicklinkStore) -> R) -> R {
        let light = self.quicklink_rows().get(self.palette.selection).map(|q| q.id);
        let done = change(self.quicklink_store());
        self.publish_quicklinks();
        if self.palette.mode() == PaletteMode::Quicklinks {
            let at = self.quicklink_rows().iter().position(|q| Some(q.id) == light);
            self.palette.selection = at.unwrap_or(self.palette.selection);
        }
        done
    }
    /// People wrote these, so a change that didn't happen is said.
    fn told_quicklink(&mut self, done: Result<(), QuicklinkError>) {
        if let Err(e) = done {
            self.notice(tr!("Couldn’t Save the Change"), e.to_string(), SYMBOL, Tone::Danger);
        }
    }
    pub fn toggle_quicklink_pin(&mut self, id: Uuid) {
        let now = self.now();
        let done = self.change_quicklinks(|s| s.toggle_pinned(id, now));
        self.told_quicklink(done);
    }
    pub fn show_quicklink_in_root(&mut self, id: Uuid, on: bool) {
        let done = self.change_quicklinks(|s| s.set_in_root_search(id, on));
        self.told_quicklink(done);
    }
    pub fn enable_quicklink(&mut self, id: Uuid, on: bool) {
        let done = self.change_quicklinks(|s| s.set_enabled(id, on));
        self.told_quicklink(done);
    }
    pub fn duplicate_quicklink(&mut self, id: Uuid) {
        let now = self.now();
        let done = self.change_quicklinks(|s| s.duplicate(id, now));
        self.told_quicklink(done.map(drop));
    }
    pub fn copy_quicklink(&mut self, id: Uuid) {
        let Some(q) = self.openable(id) else { return };
        self.hide_palette(false);
        self.background(
            move |p| p.write_clipboard(&Clip::Text(q.link), false),
            |c, done| match done {
                Ok(_) => c.hud("success", &tr!("Link copied")),
                Err(_) => c.report(&tr!("Couldn’t copy link")),
            },
        );
    }
    /// False for one that names no file or folder.
    pub fn reveal_quicklink(&mut self, id: Uuid) -> bool {
        let home = self.cx.platform.home_folder();
        let path = self.quicklink(id).and_then(|q| q.plain_path(&home));
        path.map(|p| self.reveal(&p)).is_some()
    }
    /// Settings always asks; the launcher lets the user switch that off.
    pub fn delete_quicklink(&mut self, id: Uuid, always_ask: bool) {
        let Some(q) = self.quicklink(id).cloned() else { return };
        if !always_ask && !self.defaults.bool(Key::QuicklinkConfirmsBeforeDelete) {
            return self.remove_quicklink(&q);
        }
        let dialog = Dialog::confirm(tr!("Delete “%@”?", q.name), tr!("Delete"), Role::Destructive)
            .message(tr!("Its shortcut, favorite slot and learned ranking go with it."))
            .symbol(q.icon.as_deref().unwrap_or(SYMBOL), Tone::Danger);
        self.confirm(dialog, move |c| c.remove_quicklink(&q));
    }
    fn remove_quicklink(&mut self, q: &Quicklink) {
        match self.change_quicklinks(|s| s.remove(q.id)) {
            // Only now that it is gone, or a failed delete would leave it without them.
            Ok(()) => self.forget_entries([q.entry_id()].into()),
            Err(e) => {
                let symbol = q.icon.as_deref().unwrap_or(SYMBOL);
                self.notice(tr!("Couldn’t Delete “%@”", q.name), e.to_string(), symbol, Tone::Danger)
            }
        }
    }
    /// The whole library at once, as a backup brings it.
    pub fn replace_quicklinks(&mut self, incoming: &[Quicklink]) -> usize {
        let before: HashSet<String> = self.quicklink_store().all().iter().map(Quicklink::entry_id).collect();
        let count = self.change_quicklinks(|s| s.replace(incoming));
        let now: HashSet<String> = self.quicklink_store().all().iter().map(Quicklink::entry_id).collect();
        self.forget_entries(before.difference(&now).cloned().collect());
        count
    }
    /// Everything kept about rows that are gone for good.
    pub(crate) fn forget_entries(&mut self, ids: HashSet<String>) {
        Favorites::remove(&mut self.defaults, &ids);
        for id in &ids {
            if let Some(action) = HotKeyAction::from_entry_id(id) {
                self.set_hotkey(action, None);
            }
            self.ranking.reset(id);
            if !Visibility::load(&self.defaults).is_item_visible(id) {
                Visibility::set_item_visible(&mut self.defaults, id, true);
            }
            if Aliases::get(&self.defaults, id).is_some() {
                Aliases::set(&mut self.defaults, id, "");
            }
        }
    }

    // ---- The editor

    pub fn edit_quicklink(&mut self, q: Option<Quicklink>) {
        self.open_quicklink_editor(Draft::new(q));
    }
    /// Filled in already; nothing is written until it is saved.
    pub fn create_quicklink(&mut self, name: &str, link: &str, open_with: Option<String>) {
        self.open_quicklink_editor(Draft { name: name.into(), link: link.into(), open_with, ..Draft::new(None) });
    }
    fn open_quicklink_editor(&mut self, draft: Draft) {
        if !self.defaults.bool(Key::QuicklinksEnabled) {
            return;
        }
        self.quicklinks.editors += 1;
        let first = draft.clone();
        self.quicklinks.editor = Some(Editor { id: self.quicklinks.editors, first, draft, insert: None });
        self.show_palette(PaletteMode::QuicklinkEditor, false, None);
    }
    pub fn save_quicklink(&mut self) {
        let now = self.now();
        let on = self.defaults.bool(Key::QuicklinksEnabled);
        let Some(draft) = self.quicklinks.editor.as_ref().map(|e| e.draft.clone()).filter(|d| on && d.can_save()) else { return };
        let mut value = draft.quicklink(now);
        let saved = if draft.original.is_none() {
            self.change_quicklinks(|s| s.add(&value)).map(|_| tr!("Quicklink created")).map_err(|e| e.to_string())
        } else if let Some(current) = self.quicklink(value.id) {
            value.is_enabled = current.is_enabled;
            self.change_quicklinks(|s| s.update(&value)).map(|_| tr!("Quicklink saved")).map_err(|e| e.to_string())
        } else {
            Err(tr!("This quicklink was deleted. Copy your changes before closing."))
        };
        match saved {
            Ok(told) => {
                self.cancel_quicklink();
                self.hud("success", &told);
            }
            Err(e) => {
                if let Some(editor) = &mut self.quicklinks.editor {
                    editor.draft.error = Some(e);
                }
            }
        }
    }
    /// Leaves the editor for the screen under it.
    pub(crate) fn cancel_quicklink(&mut self) {
        if self.palette.mode() == PaletteMode::QuicklinkEditor && !self.palette.pop(true) {
            self.hide_palette(true);
            self.palette.prepare(PaletteMode::Launcher);
        }
        self.quicklinks.editor = None;
    }

    // ---- Files

    pub fn export_quicklinks(&mut self) {
        self.hide_palette(false);
        let all = self.quicklink_store().all().to_vec();
        if all.is_empty() {
            return self.notice(tr!("Nothing to Export"), tr!("You haven’t created any quicklinks yet."), SYMBOL, Tone::Neutral);
        }
        let day = ajar_core::date_format::format(&self.calc.calendar, crate::calculator::instant(self.now()), "yyyy-MM-dd");
        let choose = Choose { save_as: Some(format!("{}-Quicklinks-{day}.json", brand::NAME)), ..Choose::json() };
        let count = all.len().to_string();
        self.background(
            move |p| p.choose_file(&choose).map(|path| std::fs::write(path, archive::encode(&all))),
            move |c, written| match written {
                None => {}
                Some(Ok(())) => c.hud("success", &tr!("Exported %@ Quicklinks", count)),
                Some(Err(e)) => c.notice(tr!("Export Failed"), e.to_string(), SYMBOL, Tone::Danger),
            },
        );
    }
    pub fn import_quicklinks(&mut self) {
        self.hide_palette(false);
        self.background(
            |p| {
                let read = |path| std::fs::read_to_string(path).map_err(|e| e.to_string());
                p.choose_file(&Choose::json()).map(|p| read(p).and_then(|t| archive::decode(&t).map_err(|e| e.to_string())))
            },
            |c, read| {
                let incoming = match read {
                    None => return,
                    Some(Err(e)) => return c.notice(tr!("Import Failed"), e, SYMBOL, Tone::Danger),
                    Some(Ok(incoming)) => incoming,
                };
                let added = c.add_quicklinks(&incoming);
                if added == 0 {
                    let message = tr!("Every quicklink in this file is already in your library.");
                    return c.notice(tr!("Nothing to Import"), message, SYMBOL, Tone::Neutral);
                }
                let skipped = incoming.len() - added;
                let message = if skipped == 0 {
                    tr!("Imported %@ quicklinks.", added.to_string())
                } else {
                    tr!("Imported %@ quicklinks. Skipped %@ already in your library.", added.to_string(), skipped.to_string())
                };
                c.notice(tr!("Quicklinks Imported"), message, SYMBOL, Tone::Success);
            },
        );
    }
    /// One rule for every import: what is here already stays, the rest is added. Says how many were.
    pub fn add_quicklinks(&mut self, incoming: &[Quicklink]) -> usize {
        let now = self.now();
        self.change_quicklinks(|s| {
            let merged = archive::merge(incoming, s.all(), now);
            s.append(&merged.additions).len()
        })
    }
    /// What a link brings, added only once the user agrees.
    pub fn offer_quicklinks(&mut self, incoming: Vec<Quicklink>) {
        if !self.defaults.bool(Key::QuicklinksEnabled) || incoming.is_empty() {
            return;
        }
        let line = |q: &Quicklink| if q.name.is_empty() { q.link.clone() } else { format!("{} — {}", q.name, q.link) };
        let lines: Vec<String> = incoming.iter().map(line).collect();
        let title = tr!("Add %@ quicklinks from a link?", incoming.len().to_string());
        let actions = vec![Button::new(tr!("Add"), Role::Standard), Button::new(tr!("Cancel"), Role::Cancel)];
        let dialog = Dialog::new(title, actions).message(lines.join("\n")).symbol(SYMBOL, Tone::Neutral);
        self.confirm(dialog, move |c| match c.add_quicklinks(&incoming) {
            0 => c.hud("neutral", &tr!("Nothing to Import")),
            n => c.hud("success", &tr!("Imported %@ quicklinks.", n.to_string())),
        });
    }
}

pub(crate) fn quicklink_entry(q: &Quicklink) -> AppEntry {
    let mut e = AppEntry::new(q.entry_id(), q.name.clone(), Kind::Quicklink, Icon::tile(q.symbol(), IconTint::Blue));
    e.target = q.link.clone();
    e
}
/// `c:\\apps\\notes.exe` as `notes`, for an app the index no longer knows.
fn app_file_name(identity: &str) -> String {
    let file = identity.rsplit(['\\', '/']).next().unwrap_or(identity);
    file.strip_suffix(".exe").unwrap_or(file).into()
}
