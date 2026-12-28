//! Snippets at work: the folder's contents, typed keywords, and putting a snippet's text where the caret is.

use crate::calculator::instant;
use crate::dialog::{Accessory, Button, Dialog, Field, Role, Tone};
use crate::{App, Core};
use ajar_core::clipboard::ClipKind;
use ajar_core::hotkeys::HotKeyAction;
use ajar_core::launcher::{AppEntry, Icon, IconTint, Kind};
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::snippets::arguments::Form;
use ajar_core::snippets::editor::Draft;
use ajar_core::snippets::keywords::{Input, Keyword, Matcher};
use ajar_core::snippets::repository::{Library, Repository};
use ajar_core::snippets::template::{self, Context, Expanded, Missing, Values};
use ajar_core::snippets::*;
use ajar_core::tr;
use ajar_platform::{Clip, FrontApp, Heard, Insertion, Platform};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const SYMBOL: &str = "curlybraces";
/// How far back `{clipboard offset=N}` reaches.
const CLIPBOARD_DEPTH: usize = 20;
/// Changes come in bursts, so the folder is read once they are over.
const SETTLE: Duration = Duration::from_millis(150);
const RETRY: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Snippets {
    /// Why the folder could not be read.
    failure: Option<String>,
    pub library: Library,
    pub is_loaded: bool,
    /// Moves with every change of the library, so an older reading of the folder never replaces a newer state.
    pub(crate) revision: u64,
    watch: Option<Box<dyn Send>>,
    /// The folder being followed; another one starts afresh.
    folder: Option<PathBuf>,
    reading: bool,
    listener: Option<Box<dyn Send>>,
    typed: Arc<Typed>,
    /// One text at a time goes into other apps.
    pub(crate) turn: Arc<Mutex<()>>,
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

/// What the thread that hears the keys needs, without the app's own lock.
#[derive(Default)]
struct Typed {
    matcher: Mutex<Matcher>,
    /// Moves with everything the user does, which cancels an expansion on its way.
    activity: AtomicU64,
    /// A form is up, so typing is an answer to it.
    asking: AtomicBool,
}

/// An expansion that began with a typed keyword.
#[derive(Clone)]
struct Trigger {
    keyword: String,
    activity: u64,
}

fn hears(app: &Arc<App>, typed: &Typed, heard: Heard) {
    if typed.asking.load(Ordering::SeqCst) {
        return;
    }
    let input = match heard {
        Heard::Click => Input::Reset,
        // Our own form gives the focus back this way too, so it says nothing about the user.
        Heard::Window => return typed.matcher.lock().unwrap().reset(),
        Heard::Key(key) => key.input(),
    };
    if input == Input::Ignored {
        return;
    }
    let activity = typed.activity.fetch_add(1, Ordering::SeqCst) + 1;
    let platform = app.platform();
    let found = typed.matcher.lock().unwrap().process(input, platform.now());
    // Asked anew here: a page can move the focus into a password field without a key or a click.
    let Some(found) = found.filter(|_| !platform.is_secret_field()) else { return };
    let Some(target) = platform.front_app() else { return };
    app.with(|c| {
        let keyword = c.snippets.library.snippets.iter().find(|s| s.id() == found.id).and_then(|s| s.snippet.keyword.clone());
        if let Some(keyword) = keyword {
            c.expand(&found.id, target, Some(Trigger { keyword: keyword.trim().into(), activity }));
        }
    });
}

impl Core {
    // ---- The feature's switch

    /// Switching it on also agrees to keys being listened to, so it asks first.
    pub fn enable_snippets(&mut self) {
        if self.defaults.bool(Key::SnippetsEnabled) {
            return;
        }
        let dialog = Dialog::confirm(tr!("Enable snippets?"), tr!("Continue"), Role::Standard)
            .message(tr!("Allow keyword expansion in other apps. Keystrokes stay on this PC."))
            .symbol(SYMBOL, Tone::Neutral);
        self.confirm(dialog, |c| c.set_setting(Key::SnippetsEnabled, true.into()));
    }
    pub(crate) fn snippets_setting_changed(&mut self, key: Key) {
        match key {
            Key::SnippetsEnabled | Key::SnippetsFolder => self.apply_snippets_enabled(),
            Key::SnippetsShowInLauncher => self.publish_snippets(),
            _ => {}
        }
    }
    pub fn snippets_folder(&self) -> PathBuf {
        match self.defaults.get(Key::SnippetsFolder).as_str() {
            Some(chosen) if chosen.starts_with("~/") || chosen.starts_with("~\\") => {
                PathBuf::from(self.cx.platform.home_folder()).join(&chosen[2..])
            }
            Some(chosen) if PathBuf::from(chosen).is_absolute() => chosen.into(),
            _ => self.data.join("Snippets"),
        }
    }
    fn repository(&self) -> Repository {
        Repository::new(&self.snippets_folder())
    }

    /// Off means no key is heard, the folder is not followed and nothing is kept.
    pub(crate) fn apply_snippets_enabled(&mut self) {
        if !self.defaults.bool(Key::SnippetsEnabled) {
            self.snippets.typed.activity.fetch_add(1, Ordering::SeqCst);
            self.snippets.listener = None;
            self.cancel_snippet();
            self.palette.remove_screen(PaletteMode::SnippetEditor);
            self.palette.remove_screen(PaletteMode::Snippets);
            self.forget_snippets();
            self.publish_snippets();
            return;
        }
        let folder = self.snippets_folder();
        if self.snippets.folder.as_ref() != Some(&folder) {
            self.forget_snippets();
            self.snippets.folder = Some(folder);
            self.read_snippets();
        }
        if self.snippets.listener.is_none() {
            let (app, typed) = (self.cx.app.clone(), self.snippets.typed.clone());
            self.snippets.listener = Some(self.cx.platform.watch_keys(Arc::new(move |heard| {
                if let Some(app) = app.upgrade() {
                    hears(&app, &typed, heard);
                }
            })));
        }
    }
    fn forget_snippets(&mut self) {
        let s = &mut self.snippets;
        (s.watch, s.folder, s.is_loaded) = (None, None, false);
        s.library = Library::default();
        s.revision += 1;
    }

    // ---- The folder

    /// Reads the whole folder, then follows it. A folder that went away is made anew.
    fn read_snippets(&mut self) {
        if std::mem::replace(&mut self.snippets.reading, true) {
            return;
        }
        let (repository, revision) = (self.repository(), self.snippets.revision);
        self.background(
            move |_| (repository.load(), repository.folder),
            move |c, (loaded, folder)| {
                c.snippets.reading = false;
                if c.snippets.folder.as_ref() != Some(&folder) {
                    if c.snippets.folder.is_some() {
                        c.read_snippets();
                    }
                    return;
                }
                if c.snippets.revision != revision {
                    return c.read_snippets();
                }
                match loaded {
                    Ok(library) => {
                        c.snippets.is_loaded = true;
                        c.snippets.failure = None;
                        c.follow_snippets(folder);
                        c.library_is(library);
                    }
                    // A drive that is not there yet, perhaps.
                    Err(e) => {
                        c.snippets.is_loaded = true;
                        c.snippets.failure = Some(e.to_string());
                        c.snippets.watch = None;
                        c.later(RETRY, |c| {
                            if c.snippets.folder.is_some() {
                                c.read_snippets();
                            }
                        });
                    }
                }
            },
        );
    }
    pub(crate) fn all_snippets(&self) -> &[Stored] {
        &self.snippets.library.snippets
    }
    pub(crate) fn reload_snippets(&mut self) {
        if self.snippets.folder.is_some() {
            self.snippets.revision += 1;
            self.read_snippets();
        }
    }
    /// What is wrong with the library: its title, and what to look at.
    pub(crate) fn snippet_notice(&self) -> Option<(String, String)> {
        if let Some(failure) = &self.snippets.failure {
            return Some((tr!("Couldn’t load the snippet library"), failure.clone()));
        }
        let issues = &self.snippets.library.issues;
        let first = issues.first()?;
        let file = first.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let title = ajar_core::counted!(issues.len(), "%@ snippet file couldn’t be loaded", "%@ snippet files couldn’t be loaded");
        let message = match issues.len() - 1 {
            0 => format!("{file}: {}", first.message),
            more => tr!("%@: %@ Plus %@ more.", file, first.message, more.to_string()),
        };
        Some((title, message))
    }
    fn follow_snippets(&mut self, folder: PathBuf) {
        if self.snippets.watch.is_some() {
            return;
        }
        let app = self.cx.app.clone();
        let root = folder.to_string_lossy().replace('\\', "/");
        let pending = Arc::new(AtomicBool::new(false));
        self.snippets.watch = Some(self.cx.platform.watch_folders(
            &[root],
            Arc::new(move |changes| {
                let gone = changes.contains(&ajar_platform::DiskChange::RootGone);
                if pending.swap(true, Ordering::SeqCst) && !gone {
                    return;
                }
                let Some(app) = app.upgrade() else { return };
                let pending = pending.clone();
                app.with(|c| {
                    if gone {
                        c.snippets.watch = None;
                    }
                    c.later(SETTLE, move |c| {
                        pending.store(false, Ordering::SeqCst);
                        if c.snippets.folder.is_some() {
                            // Whatever is being read now may have missed this change.
                            c.snippets.revision += 1;
                            c.read_snippets();
                        }
                    });
                });
            }),
        ));
        // What changed between the reading and now.
        self.snippets.revision += 1;
        self.read_snippets();
    }
    fn library_is(&mut self, library: Library) {
        // A file deleted or renamed elsewhere has no row left to clear its shortcut.
        let kept = library.ids();
        let gone = |a: &HotKeyAction| matches!(a, HotKeyAction::Snippet(id) if !kept.contains(std::path::Path::new(id)));
        self.shortcuts.keys.remove_where(&mut self.defaults, gone);
        if self.snippets.library == library {
            return;
        }
        let light = self.highlighted_snippet();
        self.snippets.library = library;
        self.snippets.revision += 1;
        self.publish_snippets();
        self.light_snippet(light.as_deref());
    }
    /// After a change of our own, which the folder's own news only repeats.
    fn library_changed(&mut self, change: impl FnOnce(&mut Vec<Stored>)) {
        let mut library = self.snippets.library.clone();
        change(&mut library.snippets);
        library.sort();
        self.library_is(library);
    }
    /// Hands the snippets to the launcher and the keyboard.
    fn publish_snippets(&mut self) {
        let on = self.defaults.bool(Key::SnippetsEnabled);
        let all = &self.snippets.library.snippets;
        let entry = |s: &Stored| {
            let mut e = AppEntry::new(s.entry_id(), s.snippet.name.clone(), Kind::Snippet, Icon::tile(SYMBOL, IconTint::Brown));
            e.target = s.id().into();
            e.alternate_titles = s.snippet.keyword.clone().into_iter().collect();
            e
        };
        let listed = on && self.defaults.bool(Key::SnippetsShowInLauncher);
        let entries = all.iter().filter(|s| listed && s.snippet.is_enabled).map(entry).collect();
        self.index.set(Kind::Snippet, entries);
        self.snippets.typed.matcher.lock().unwrap().update(if on { Keyword::all(all) } else { vec![] });
    }
    pub fn snippet_rows(&self) -> Vec<Stored> {
        browser_rows(&self.snippets.library.snippets, self.palette.query())
    }
    pub fn snippet(&self, id: &str) -> Option<&Stored> {
        self.snippets.library.snippets.iter().find(|s| s.id() == id)
    }
    fn highlighted_snippet(&self) -> Option<String> {
        if self.palette.mode() != PaletteMode::Snippets {
            return None;
        }
        self.snippet_rows().get(self.palette.selection).map(|s| s.id().to_owned())
    }
    fn light_snippet(&mut self, id: Option<&str>) {
        if self.palette.mode() == PaletteMode::Snippets {
            let at = self.snippet_rows().iter().position(|s| Some(s.id()) == id);
            self.palette.selection = at.unwrap_or(self.palette.selection);
        }
    }

    // ---- Writing them

    pub fn edit_snippet(&mut self, record: Option<Stored>) {
        self.open_snippet(Draft::new(record));
    }
    fn open_snippet(&mut self, draft: Draft) {
        if !self.defaults.bool(Key::SnippetsEnabled) {
            return;
        }
        self.snippets.editors += 1;
        self.snippets.editor = Some(Editor { id: self.snippets.editors, first: draft.clone(), draft, insert: None });
        self.show_palette(PaletteMode::SnippetEditor, false, None);
    }
    /// Starts from the text selected in the app behind, which is only read, never copied.
    pub fn create_snippet_from_selection(&mut self) {
        let Some(target) = self.paste_target() else {
            return self.edit_snippet(None);
        };
        self.background(move |p| p.selected_text(&target, false), |c, text| c.create_snippet("", &text.unwrap_or_default(), ""));
    }
    /// Filled in already; nothing is written until it is saved.
    pub fn create_snippet(&mut self, name: &str, text: &str, keyword: &str) {
        self.open_snippet(Draft { name: name.into(), text: text.into(), keyword: keyword.into(), ..Draft::new(None) });
    }
    pub fn save_snippet(&mut self) {
        let Some(editor) = self.snippets.editor.as_mut().filter(|e| e.draft.can_save()) else { return };
        (editor.draft.is_saving, editor.draft.error) = (true, None);
        let (id, snippet, record) = (editor.id, editor.draft.snippet(), editor.draft.record.clone());
        let repository = self.repository();
        self.background(
            move |_| match &record {
                Some(r) => repository.save(&snippet, &r.path, r.revision).map(|s| (s, tr!("Snippet saved"))),
                None => repository.create(&snippet).map(|s| (s, tr!("Snippet created"))),
            },
            move |c, saved| {
                let editor = c.snippets.editor.as_mut().filter(|e| e.id == id);
                match saved {
                    Ok((stored, told)) => {
                        let is_open = editor.is_some();
                        c.keep_snippet(stored);
                        if is_open {
                            c.cancel_snippet();
                            c.hud("success", &told);
                        }
                    }
                    Err(e) => {
                        if let Some(editor) = editor {
                            (editor.draft.is_saving, editor.draft.error) = (false, Some(e.to_string()));
                        }
                    }
                }
            },
        );
    }
    fn keep_snippet(&mut self, stored: Stored) {
        self.library_changed(|all| {
            all.retain(|s| s.path != stored.path);
            all.push(stored);
        });
    }
    /// Leaves the editor for the screen under it.
    pub(crate) fn cancel_snippet(&mut self) {
        if self.palette.mode() == PaletteMode::SnippetEditor && !self.palette.pop(true) {
            self.hide_palette(true);
            self.palette.prepare(PaletteMode::Launcher);
        }
        self.snippets.editor = None;
    }
    pub fn toggle_snippet_pin(&mut self, record: &Stored) {
        let mut snippet = record.snippet.clone();
        snippet.is_pinned = !snippet.is_pinned;
        let (repository, path, revision) = (self.repository(), record.path.clone(), record.revision);
        self.background(
            move |_| repository.save(&snippet, &path, revision),
            |c, saved| match saved {
                Ok(stored) => {
                    let id = stored.id().to_owned();
                    c.keep_snippet(stored);
                    c.light_snippet(Some(&id));
                }
                Err(e) => {
                    c.ask(Dialog::notice(tr!("Couldn’t Save the Change"), e.to_string(), "pin", Tone::Danger), |_, _, _| {})
                }
            },
        );
    }
    pub fn delete_snippet(&mut self, record: &Stored) {
        let name = record.snippet.name.clone();
        let dialog = Dialog::confirm(tr!("Delete “%@”?", name), tr!("Delete"), Role::Destructive)
            .message(tr!("This removes %@ from your snippets folder.", record.file_name()))
            .symbol("doc.text", Tone::Danger);
        let (repository, id) = (self.repository(), record.id().to_owned());
        self.confirm(dialog, move |c| {
            // Its state by now: it may have been saved again while the question stood.
            let Some(record) = c.snippet(&id).cloned() else { return };
            c.background(
                move |_| (repository.delete(&record.path, record.revision), record.path),
                move |c, (deleted, path)| match deleted {
                    Ok(()) => c.library_changed(|all| all.retain(|s| s.path != path)),
                    Err(e) => {
                        let title = tr!("Couldn’t Delete “%@”", name);
                        c.ask(Dialog::notice(title, e.to_string(), "doc.text", Tone::Danger), |_, _, _| {});
                    }
                },
            );
        });
    }
    /// What a link brings, written only once the user agrees.
    pub fn import_snippets(&mut self, incoming: Vec<Snippet>) {
        if !self.defaults.bool(Key::SnippetsEnabled) || incoming.is_empty() {
            return;
        }
        let names: Vec<&str> = incoming.iter().map(|s| s.name.as_str()).collect();
        let title = tr!("Add %@ snippets from a link?", incoming.len().to_string());
        let dialog = Dialog::confirm(title, tr!("Add"), Role::Standard).message(names.join(", ")).symbol(SYMBOL, Tone::Neutral);
        let repository = self.repository();
        self.confirm(dialog, move |c| {
            c.background(
                move |_| repository.import(&incoming),
                |c, made| match made {
                    Ok(made) if made.is_empty() => c.hud("neutral", &tr!("Nothing to Import")),
                    Ok(made) => {
                        let told = tr!("Imported %@ snippets.", made.len().to_string());
                        c.library_changed(|all| all.extend(made));
                        c.hud("success", &told);
                    }
                    Err(e) => c.ask(Dialog::notice(tr!("Import Failed"), e.to_string(), SYMBOL, Tone::Danger), |_, _, _| {}),
                },
            );
        });
    }

    // ---- Expanding them

    pub fn run_snippet(&mut self, action: DefaultAction, id: &str) {
        match action {
            DefaultAction::Paste => self.expand_from_palette(id),
            DefaultAction::Copy => self.copy_snippet(id),
        }
    }
    pub fn expand_from_palette(&mut self, id: &str) {
        // Read before the palette goes, for it knows what it covered.
        let target = self.paste_target();
        self.hide_palette(true);
        match target {
            Some(target) => self.expand(id, target, None),
            None => self.hud("neutral", &tr!("Click into a text field first")),
        }
    }
    /// What the user's own shortcut for a snippet does.
    pub fn expand_from_hotkey(&mut self, id: &str) {
        let usable = self.defaults.bool(Key::SnippetsEnabled) && self.snippet(id).is_some_and(|s| s.snippet.is_enabled);
        if usable {
            self.expand_from_palette(id);
        }
    }
    /// Unmarked, so it enters the clipboard history like any other copy.
    pub fn copy_snippet(&mut self, id: &str) {
        let target = self.paste_target();
        self.hide_palette(true);
        self.fill(id, target, false, |c, record, out| {
            let told = record.snippet.shows_confirmation.then(|| tr!("Copied %@", record.snippet.name));
            c.background(
                move |p| p.write_clipboard(&Clip::Text(out.text), false),
                move |c, done| match (done, told) {
                    (Err(e), _) => c.report(&e.0),
                    (Ok(_), Some(told)) => c.hud("success", &told),
                    _ => {}
                },
            );
        });
    }
    fn expand(&mut self, id: &str, target: FrontApp, trigger: Option<Trigger>) {
        let into = target.clone();
        // A typed keyword leaves nothing selected, so only a snippet asked for by hand presses Ctrl C.
        self.fill(id, Some(target), trigger.is_none(), move |c, record, out| {
            c.insert_snippet(record, out, into, trigger);
        });
    }
    /// Works the snippet's text out: reads what it needs, then asks for what is missing.
    fn fill(
        &mut self,
        id: &str,
        target: Option<FrontApp>,
        may_copy: bool,
        then: impl FnOnce(&mut Core, Stored, Expanded) + Send + 'static,
    ) {
        let Some(record) = self.snippet(id).cloned() else { return };
        let mut context = self.template_context();
        let all = self.snippets.library.snippets.clone();
        let reads_selection = template::expand(&record, &all, &context, &Values::new()).reads_selection;
        let turn = self.snippets.turn.clone();
        self.background(
            move |p| {
                // Whatever is still being pasted holds the clipboard and the selection.
                let _turn = turn.lock();
                complete_context(p, &mut context, target.filter(|_| reads_selection), may_copy);
                context
            },
            move |c, context| {
                let out = template::expand(&record, &all, &context, &Values::new());
                if out.missing.is_empty() {
                    return then(c, record, out);
                }
                let title = record.snippet.name.clone();
                c.ask_for_arguments(&title, SYMBOL, tr!("Expand"), out.missing, move |c, values| {
                    let Some(values) = values else { return };
                    then(c, record.clone(), template::expand(&record, &all, &context, &values));
                });
            },
        );
    }
    /// What placeholders read, as far as it needs no other app.
    pub(crate) fn template_context(&self) -> Context {
        let mut copies: Vec<_> = self.clip.store.items().iter().filter(|i| i.kind == ClipKind::Text).cloned().collect();
        copies.sort_by(|a, b| b.created_at.total_cmp(&a.created_at));
        let platform = self.cx.platform.clone();
        Context {
            clipboard: copies.iter().take(CLIPBOARD_DEPTH).filter_map(|i| i.text.clone()).collect(),
            selection: String::new(),
            now: instant(self.now()),
            calendar: self.calc.calendar.clone(),
            style: Arc::new(move |locale| platform.date_style(locale)),
            uuid: Arc::new(|| uuid::Uuid::new_v4().to_string().to_uppercase()),
        }
    }
    /// Asks for a template's arguments. None means the user changed their mind.
    pub(crate) fn ask_for_arguments(
        &mut self,
        title: &str,
        symbol: &str,
        verb: String,
        missing: Vec<Missing>,
        then: impl FnOnce(&mut Core, Option<Values>) + Send + 'static,
    ) {
        if self.dialog().is_some() {
            // Refused right away, and the form that stands keeps the keywords quiet.
            return then(self, None);
        }
        let form = Form::new(missing);
        let first = |m: &Missing| m.options.first().cloned().unwrap_or_default();
        let field = |m: &Missing| Field { name: m.name.clone(), value: first(m), options: m.options.clone() };
        let fields = form.arguments.iter().map(field).collect();
        let actions = vec![Button::new(verb, Role::Standard), Button::new(tr!("Cancel"), Role::Cancel)];
        let dialog = Dialog::new(title, actions).symbol(symbol, Tone::Neutral).accessory(Accessory::Fields {
            fields,
            focus: 0,
            named: form.shows_names(),
        });
        let asking = self.snippets.typed.clone();
        asking.asking.store(true, Ordering::SeqCst);
        asking.matcher.lock().unwrap().reset();
        self.ask(dialog, move |c, i, accessory| {
            asking.asking.store(false, Ordering::SeqCst);
            let values = match accessory {
                Some(Accessory::Fields { fields, .. }) if i == 0 => Some(fields.into_iter().map(|f| (f.name, f.value)).collect()),
                _ => None,
            };
            then(c, values);
        });
    }
    fn insert_snippet(&mut self, record: Stored, out: Expanded, into: FrontApp, trigger: Option<Trigger>) {
        let what = Insertion {
            text: out.text,
            cursor_from_end: out.cursor_from_end.unwrap_or(0),
            keyword: trigger.as_ref().map(|t| t.keyword.clone()),
        };
        let told = record.snippet.shows_confirmation.then(|| tr!("Inserted %@", record.snippet.name));
        let (typed, turn) = (self.snippets.typed.clone(), self.snippets.turn.clone());
        self.background(
            move |p| {
                let _turn = turn.lock();
                let allowed = || trigger.as_ref().is_none_or(|t| typed.activity.load(Ordering::SeqCst) == t.activity);
                p.insert_text(&into, &what, &allowed)
            },
            move |c, done| match (done, told) {
                (Err(e), _) => c.report(&e.0),
                (Ok(true), Some(told)) => c.hud("success", &told),
                _ => {}
            },
        );
    }
}

/// The live clipboard leads, for the history may lag behind; the selection comes from the app.
pub(crate) fn complete_context(p: &dyn Platform, context: &mut Context, target: Option<FrontApp>, may_copy: bool) {
    if let Some(live) = p.clipboard_text().filter(|t| context.clipboard.first() != Some(t)) {
        context.clipboard.insert(0, live);
    }
    if let Some(style) = p.date_style("") {
        context.calendar.style = Arc::new(style);
    }
    if let Some(target) = target {
        context.selection = p.selected_text(&target, may_copy).unwrap_or_default();
    }
}
