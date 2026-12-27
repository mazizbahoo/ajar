//! Clipboard history at work: capturing, pasting, editing and reading words in pictures.

use crate::dialog::{Accessory, Button, Dialog, Role, Tone};
use crate::{pictures, App, Core, DataDir};
use ajar_core::clipboard::capture::{self, Captured};
use ajar_core::clipboard::sequence::PasteSequence;
use ajar_core::clipboard::store::{ClipboardStore, UpdateError};
use ajar_core::clipboard::*;
use ajar_core::launcher::Icon;
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::{Clip, Error, FileFacts, FrontApp, Platform};
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::Duration;

/// Reading words waits for a pause at least this long.
const IDLE: f64 = 2.0;
const RETRY: f64 = 30.0;

pub struct Clipboard {
    pub store: ClipboardStore,
    watch: Option<Box<dyn Send>>,
    /// The clipboard's change number once the last copy reached the history.
    seen: Arc<AtomicU32>,
    sequence: Option<PasteSequence>,
    /// From the press of Paste Sequentially until its entry is written.
    is_pasting: bool,
    /// The newest entry the open screen last showed.
    newest: Option<String>,
    /// What the disk said about the highlighted entry.
    details: Option<(String, Details)>,
    asked: Option<String>,
    /// The Copy Text that still counts.
    reading: u64,
    indexing: bool,
    /// The search through recognised words that still counts.
    looking: Arc<AtomicU64>,
}
#[derive(Default, Clone, PartialEq)]
pub struct Details {
    pub facts: FileFacts,
    pub dimensions: Option<(u32, u32)>,
}

impl Clipboard {
    pub fn new(data: &DataDir) -> Self {
        Self {
            store: ClipboardStore::new(data.path(), f64::INFINITY),
            watch: None,
            seen: Default::default(),
            sequence: None,
            is_pasting: false,
            newest: None,
            details: None,
            asked: None,
            reading: 0,
            indexing: false,
            looking: Default::default(),
        }
    }
    pub fn details(&self, id: &str) -> Option<&Details> {
        self.details.as_ref().filter(|d| d.0 == id).map(|d| &d.1)
    }
}

/// What came of putting an entry on the clipboard.
enum Written {
    /// It is there, under this change number.
    Done(u32),
    /// The picture or file it stood for has gone.
    Missing,
    Failed(Error),
}
fn write(p: &dyn Platform, item: &ClipItem) -> Written {
    let clip = match item.kind {
        ClipKind::Text => item.text.clone().map(Clip::Text),
        ClipKind::Image => item.image_path.as_ref().and_then(|path| {
            let png = std::fs::read(path).ok()?;
            Some(Clip::Image { dib: pictures::to_dib(&png)?, png })
        }),
        ClipKind::File => item.file_path().filter(|f| p.file_facts(f).exists).map(|f| Clip::File(f.into())),
    };
    match clip.map(|c| p.write_clipboard(&c, true)) {
        None => Written::Missing,
        Some(Ok(change)) => Written::Done(change),
        Some(Err(e)) => Written::Failed(e),
    }
}

/// Runs on the watching thread after each change: reads the copy and hands it to the history.
fn capture(app: &Arc<App>, seen: &AtomicU32) {
    let platform = app.platform();
    let change = platform.clipboard_change();
    let front = platform.front_app();
    let source = app.with(|c| {
        // Our own window in front says nothing; the app behind it is the one that copied.
        let source = front.or_else(|| c.target.clone().filter(|_| c.palette.is_visible()));
        let blocked = source.as_ref().is_some_and(|s| c.is_kept_out(s));
        (c.clip.store.is_open() && !blocked).then_some(source)
    });
    if let Some(source) = source {
        let source = source.map(|s| s.identity);
        let copy = platform.read_clipboard();
        let (temporary, packages) = platform.volatile_folders();
        let captured = copy.and_then(|copy| {
            let has_image = capture::Copied::has_image(&copy);
            let roots = capture::volatile_roots(&temporary, packages.as_deref(), source.as_deref(), has_image);
            let durable = |f: &str| !capture::is_volatile(f, &roots) && platform.file_facts(f).exists;
            capture::read(&copy, &durable)
        });
        match captured {
            Some(Captured::Image(data)) => {
                let app = app.clone();
                let (blob, generation) = app.with(|c| (c.clip.store.new_blob(), c.clip.store.capture_generation()));
                // Encoding a large one takes a while, and the next copy must not wait for it.
                std::thread::spawn(move || {
                    let Some(png) = pictures::to_png(data) else {
                        return;
                    };
                    let folder = blob.parent().unwrap_or(Path::new("")).to_owned();
                    if std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&blob, png)).is_ok() {
                        app.with(|c| {
                            let now = c.now();
                            c.clip.store.add_image(&blob, source.as_deref(), generation, now);
                            c.index_words();
                        });
                    }
                });
            }
            Some(captured) => app.with(|c| {
                let now = c.now();
                match captured {
                    Captured::Files(files) => c.clip.store.add_files(&files, source.as_deref(), now),
                    Captured::Text(text) => c.clip.store.add_text(&text, source.as_deref(), now),
                    Captured::Image(_) => {}
                }
                c.index_words();
            }),
            None => {}
        }
    }
    seen.store(change, Ordering::SeqCst);
}

impl Core {
    /// Off means nobody listens, the database closes and nothing new is ever recorded.
    pub(crate) fn apply_clipboard_enabled(&mut self) {
        if !self.defaults.bool(Key::ClipboardEnabled) {
            self.clip.watch = None;
            self.clip.store.set_text_search(false);
            self.palette.remove_screen(PaletteMode::Clipboard);
            self.clip.store.close();
            return;
        }
        if self.clip.watch.is_some() {
            return;
        }
        self.clip.store.max_age = max_age(self.defaults.int(Key::ClipboardRetention));
        self.clip.store.open();
        let (app, seen) = (self.cx.app.clone(), self.clip.seen.clone());
        // What was copied before now was copied without us.
        seen.store(self.cx.platform.clipboard_change(), Ordering::SeqCst);
        self.clip.watch = Some(self.cx.platform.watch_clipboard(Box::new(move || {
            if let Some(app) = Weak::upgrade(&app) {
                capture(&app, &seen);
            }
        })));
        // After the start: the first show must not wait for the disk.
        self.later(Duration::ZERO, |c| {
            let now = c.now();
            c.clip.store.load(now);
            c.apply_clipboard_words();
        });
    }
    pub(crate) fn clipboard_setting_changed(&mut self, key: Key) {
        match key {
            Key::ClipboardEnabled => self.apply_clipboard_enabled(),
            Key::ClipboardRetention => {
                let now = self.now();
                self.clip.store.max_age = max_age(self.defaults.int(key));
                self.clip.store.prune(now);
            }
            Key::ClipboardTextSearchEnabled => self.apply_clipboard_words(),
            _ => {}
        }
    }
    fn is_kept_out(&self, app: &FrontApp) -> bool {
        let list = self.defaults.list(Key::ClipboardDisabledApps);
        let program = app.executable.as_ref().map(|p| p.to_string_lossy().rsplit(['\\', '/']).next().unwrap_or_default().to_owned());
        list.iter().any(|x| x.eq_ignore_ascii_case(&app.identity) || program.as_ref().is_some_and(|p| x.eq_ignore_ascii_case(p)))
    }

    pub fn clip_filter(&self) -> ClipFilter {
        ClipFilter::from_raw(self.palette.filter())
    }
    pub fn clip_rows(&self) -> ajar_core::clipboard::store::Rows {
        self.clip.store.search(self.palette.query(), self.clip_filter())
    }
    fn select_clip(&mut self, id: &str) {
        if self.palette.mode() == PaletteMode::Clipboard {
            let filter = self.clip_filter();
            self.palette.selection = self.clip.store.index_of(id, self.palette.query(), filter).unwrap_or(0);
        }
    }

    // ---- Pasting and copying

    /// Where a paste would go: the app behind the palette, or the one in front without it.
    pub fn paste_target(&self) -> Option<FrontApp> {
        if self.palette.is_visible() {
            self.target.clone()
        } else {
            self.cx.platform.front_app()
        }
    }
    /// The app's own name and icon, where the index knows it.
    pub fn app_named(&self, identity: &str) -> Option<(String, Icon)> {
        let entry = self.index.entries().iter().find(|e| e.bundle_id.as_deref() == Some(identity))?;
        Some((entry.name.clone(), entry.icon.clone()))
    }
    pub fn target_name(&self) -> Option<String> {
        let t = self.paste_target()?;
        Some(self.app_named(&t.identity).map_or(t.name, |a| a.0))
    }
    pub fn target_icon(&self) -> Option<Icon> {
        let t = self.paste_target()?;
        let program = t.executable.map(|e| Icon::file(e.to_string_lossy()));
        self.app_named(&t.identity).map(|a| a.1).or(program)
    }

    /// Enter runs the chosen default and the other chords follow it. False when `chord` has none.
    pub fn activate_clip(&mut self, item: &ClipItem, chord: Chord) -> bool {
        let usual = DefaultAction::from_raw(self.defaults.str(Key::ClipboardDefaultAction));
        let Some(action) = usual.action(chord, item) else {
            return false;
        };
        self.run_clip(action, item);
        true
    }
    pub fn run_clip(&mut self, action: DefaultAction, item: &ClipItem) {
        match action {
            DefaultAction::Copy => {
                self.hide_palette(true);
                self.put_clip(item.clone(), item.clone(), None);
            }
            DefaultAction::Paste => {
                let target = self.paste_target();
                self.hide_palette(true);
                self.put_clip(item.clone(), item.clone(), target);
            }
            // Its text alone, so a file arrives as its path and the receiver's own style applies.
            DefaultAction::PastePlainText => {
                let Some(text) = item.plain_text() else {
                    return;
                };
                let plain = ClipItem::text(text, item.created_at, None);
                let target = self.paste_target();
                self.hide_palette(true);
                self.put_clip(plain, item.clone(), target);
            }
        }
    }
    /// Writes `what`, pastes it where there is a target, and moves `item` to the front.
    fn put_clip(&mut self, what: ClipItem, item: ClipItem, target: Option<FrontApp>) {
        self.background(
            move |p| {
                let written = write(p, &what);
                let pasted = match (&written, &target) {
                    (Written::Done(change), Some(t)) => p.paste(t, *change),
                    _ => Ok(()),
                };
                (written, pasted)
            },
            move |c, (written, pasted)| match written {
                Written::Done(_) => {
                    let now = c.now();
                    c.clip.store.promote(&item, now);
                    c.select_clip(&item.id);
                    if let Err(e) = pasted {
                        c.report(&e.0);
                    }
                }
                Written::Missing => c.clip_is_gone(&item),
                Written::Failed(e) => c.report(&e.0),
            },
        );
    }
    /// The palette stays, so several entries go over without summoning it again.
    pub fn paste_clip_keeping_open(&mut self, item: &ClipItem) {
        let (item, copy) = (item.clone(), item.clone());
        self.paste_in_place(
            move |p| write(p, &copy),
            move |c| c.clip_is_gone(&item),
        );
    }
    /// Text of the app's own making, which the history leaves alone. Without a target it is only copied.
    pub fn put_text(&mut self, text: String, target: Option<FrontApp>) {
        self.act(move |p| {
            let change = p.write_clipboard(&Clip::Text(text), true)?;
            target.map_or(Ok(()), |t| p.paste(&t, change))
        });
    }
    pub fn put_text_keeping_open(&mut self, text: String) {
        let write = move |p: &dyn Platform| p.write_clipboard(&Clip::Text(text), true).map_or_else(Written::Failed, Written::Done);
        self.paste_in_place(write, |_| {});
    }
    pub(crate) fn paste_clip_in_place(&mut self, write: impl FnOnce(&dyn Platform) -> Result<u32, Error> + Send + 'static, then: impl FnOnce(&mut Core) + Send + 'static) {
        self.paste_in_place(move |p| write(p).map_or_else(Written::Failed, Written::Done), |_| {});
        then(self);
    }
    fn paste_in_place(
        &mut self,
        write: impl FnOnce(&dyn Platform) -> Written + Send + 'static,
        gone: impl FnOnce(&mut Core) + Send + 'static,
    ) {
        let target = self.paste_target();
        // The palette gives the focus away for a moment, which must not close it.
        self.holding = true;
        self.background(
            move |p| {
                let written = write(p);
                let pasted = match (&written, &target) {
                    (Written::Done(change), Some(t)) => {
                        let pasted = p.paste(t, *change);
                        // The keys must reach the app before the focus comes back.
                        std::thread::sleep(Duration::from_millis(60));
                        pasted
                    }
                    _ => Ok(()),
                };
                (written, pasted)
            },
            |c, (written, pasted)| {
                c.holding = false;
                c.refocus_palette();
                match (written, pasted) {
                    (Written::Missing, _) => gone(c),
                    (Written::Failed(e), _) | (_, Err(e)) => c.report(&e.0),
                    _ => {}
                }
            },
        );
    }
    /// A palette that just closes explains nothing.
    fn clip_is_gone(&mut self, item: &ClipItem) {
        match item.kind {
            ClipKind::Text => {}
            ClipKind::Image => self.report(&tr!("That image is no longer available.")),
            ClipKind::File => self.report(&tr!("That file has moved or been deleted.")),
        }
    }

    /// Each press pastes the next older entry into the app in front, and never moves it to the front.
    pub fn paste_sequentially(&mut self) {
        // Dropped and not queued, so a held shortcut can't paste a burst.
        if self.clip.is_pasting || self.clip.sequence.as_ref().is_some_and(|s| s.is_settling(self.now())) {
            return;
        }
        let Some(target) = self.paste_target() else {
            return;
        };
        self.clip.is_pasting = true;
        let seen = self.clip.seen.clone();
        self.background(
            move |p| {
                // A copy made just before the press must reach the history first, or the walk starts one late.
                for _ in 0..30 {
                    if seen.load(Ordering::SeqCst) == p.clipboard_change() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                p.clipboard_change()
            },
            move |c, change| {
                let now = c.now();
                let sequence = c.clip.sequence.take().filter(|s| s.continues(change, now));
                let sequence = sequence.unwrap_or_else(|| PasteSequence::new(c.clip.store.items(), change, now));
                c.paste_next(sequence, target);
            },
        );
    }
    fn paste_next(&mut self, mut sequence: PasteSequence, target: FrontApp) {
        let Some(item) = sequence.next(self.clip.store.items()) else {
            // Kept at its end: only a new copy or a long pause starts another walk.
            (self.clip.sequence, self.clip.is_pasting) = (Some(sequence), false);
            return self.hud("neutral", &tr!("Nothing left to paste"));
        };
        self.hide_palette(true);
        self.background(
            move |p| (write(p, &item), sequence, target),
            |c, (written, mut sequence, target)| match written {
                Written::Done(change) => {
                    sequence.record_paste(change, c.now());
                    (c.clip.sequence, c.clip.is_pasting) = (Some(sequence), false);
                    c.background(
                        move |p| (p.paste(&target, change), change == p.clipboard_change()),
                        move |c, (pasted, untouched)| {
                            if let (Err(e), true) = (pasted, untouched) {
                                if let Some(s) = &mut c.clip.sequence {
                                    s.retry_last(change);
                                }
                                c.report(&e.0);
                            }
                        },
                    );
                }
                // Gone from the disk: the press moves on to the next.
                Written::Missing => c.paste_next(sequence, target),
                Written::Failed(e) => {
                    sequence.step_back();
                    (c.clip.sequence, c.clip.is_pasting) = (Some(sequence), false);
                    c.report(&e.0)
                }
            },
        );
    }

    // ---- The entry's other actions

    /// The entry's file, once it is known to be there. A vanished one is reported instead.
    fn with_clip_file(&mut self, item: &ClipItem, act: impl FnOnce(&dyn Platform, &str) -> Result<(), Error> + Send + 'static) {
        let Some(path) = item.path().map(str::to_owned) else {
            return;
        };
        let item = item.clone();
        self.background(
            move |p| p.file_facts(&path).exists.then(|| act(p, &path)),
            move |c, done| match done {
                None => c.clip_is_gone(&item),
                Some(done) => {
                    c.hide_palette(false);
                    if let Err(e) = done {
                        c.report(&e.0);
                    }
                }
            },
        );
    }
    pub fn reveal_clip(&mut self, item: &ClipItem) {
        self.with_clip_file(item, |p, path| p.reveal(path));
    }
    pub fn open_clip(&mut self, item: &ClipItem) {
        self.with_clip_file(item, |p, path| p.open(path));
    }
    pub fn quick_look_clip(&mut self, item: &ClipItem) {
        // A copied picture's file is named by its id, which says nothing to anyone.
        let title = (item.kind == ClipKind::Image).then(|| tr!("Image"));
        if let Some(path) = item.path() {
            self.toggle_quick_look(path, title);
        }
    }
    /// Unmarked, so the path enters the history like any other copy.
    pub fn copy_clip_path(&mut self, item: &ClipItem) {
        if let Some(path) = item.file_path().map(str::to_owned) {
            self.copy(&path);
            self.hud("success", &tr!("Copied path"));
        }
    }
    pub fn delete_clip(&mut self, item: &ClipItem) {
        // It may be the very thing on show.
        self.close_quick_look();
        self.clip.store.remove(item);
    }
    pub fn delete_all_clips(&mut self) {
        let message = if self.syncs_clipboard() {
            tr!("Are you sure you want to delete all clipboard history entries on every PC? Pinned entries are kept.")
        } else {
            tr!("Are you sure you want to delete all clipboard history entries? Pinned entries are kept.")
        };
        let dialog = Dialog::confirm(tr!("Delete All Entries"), tr!("Delete All"), Role::Destructive)
            .message(message)
            .symbol(PaletteMode::Clipboard.symbol(), Tone::Danger);
        self.confirm(dialog, Core::clear_clips);
    }
    /// Works with the feature off too, so what was kept before can still go.
    pub fn clear_clips(&mut self) {
        self.close_quick_look();
        self.clip.store.open();
        self.clip.store.clear();
        if !self.defaults.bool(Key::ClipboardEnabled) {
            self.clip.store.close();
        }
    }
    /// The highlight follows the row to its new place.
    pub fn toggle_clip_pin(&mut self, item: &ClipItem) {
        let now = self.now();
        self.clip.store.toggle_pinned(item, now);
        self.clip.newest = self.clip.store.items().first().map(|i| i.id.clone());
        self.select_clip(&item.id);
        self.palette.tokens.follow += 1;
    }

    pub fn edit_clip(&mut self, item: &ClipItem) {
        if item.kind != ClipKind::Text {
            return;
        }
        let text = item.text.clone().unwrap_or_default();
        let actions = vec![Button::new(tr!("Save"), Role::Standard), Button::new(tr!("Cancel"), Role::Cancel)];
        let dialog = Dialog::new(tr!("Edit Entry"), actions).message(tr!("Ctrl ↵ saves.")).accessory(Accessory::Text { text });
        let item = item.clone();
        self.ask(dialog, move |c, i, accessory| {
            if let (0, Some(Accessory::Text { text })) = (i, accessory) {
                c.save_clip(&item, &text);
            }
        });
    }
    fn save_clip(&mut self, item: &ClipItem, text: &str) {
        if text.is_empty() {
            return;
        }
        let edited = match self.clip.store.update_text(text, item) {
            Ok(Some(edited)) => edited,
            // Deleted meanwhile, so what was written becomes a copy of its own.
            Ok(None) => {
                let text = text.to_owned();
                return self.act(move |p| p.copy_text(&text));
            }
            Err(UpdateError::TooLong) => {
                let limit = self.number_format().localized("32,000");
                return self.report(&tr!("Too long to save. Keep it under %@ characters.", limit));
            }
            Err(UpdateError::WriteFailed) => return self.report(&tr!("Couldn’t save the clipboard entry")),
        };
        let now = self.now();
        self.clip.store.promote(&edited, now);
        let copied = edited.clone();
        self.act(move |p| match write(p, &copied) {
            Written::Failed(e) => Err(e),
            _ => Ok(()),
        });
        if self.palette.mode() != PaletteMode::Clipboard {
            return;
        }
        if !self.clip_filter().matches(&edited) {
            self.palette.set_filter("");
        }
        if self.clip.store.index_of(&edited.id, self.palette.query(), self.clip_filter()).is_none() {
            self.palette.rewrite_query("");
        }
        self.select_clip(&edited.id);
        self.palette.preserve_selection();
        self.palette.tokens.follow += 1;
    }

    /// Reads the words in a picture and copies them, unless something else was copied meanwhile.
    pub fn copy_clip_words(&mut self, item: &ClipItem) {
        let Some(path) = item.path().map(str::to_owned) else {
            return;
        };
        self.hide_palette(true);
        self.hud("progress", &tr!("Reading text…"));
        self.clip.reading += 1;
        let (turn, item) = (self.clip.reading, item.clone());
        let is_pdf = is_pdf(&item);
        self.background(
            move |p| {
                let change = p.clipboard_change();
                let words = p.file_facts(&path).exists.then(|| p.recognize_text(&path, is_pdf));
                (words, change == p.clipboard_change())
            },
            move |c, (words, untouched)| {
                if c.clip.reading != turn {
                    return;
                }
                match words {
                    None => c.clip_is_gone(&item),
                    Some(Err(_)) => c.report(&tr!("Couldn’t read the text")),
                    Some(Ok(words)) if words.trim().is_empty() => c.hud("neutral", &tr!("No text found")),
                    Some(Ok(_)) if !untouched => c.hud("neutral", &tr!("Clipboard changed, text not copied")),
                    Some(Ok(words)) => {
                        c.background(
                            move |p| p.copy_text(&words),
                            |c, done| match done {
                                Ok(()) => c.hud("success", &tr!("Copied text")),
                                Err(e) => c.report(&e.0),
                            },
                        );
                    }
                }
            },
        );
    }

    // ---- What the open screen needs kept up

    /// Follows the newest copy, and asks the disk about the highlighted entry and the words in pictures.
    pub(crate) fn sync_clipboard(&mut self) {
        let shown = self.palette.is_visible() && self.palette.mode() == PaletteMode::Clipboard;
        self.clip.store.set_text_search_active(shown);
        if !shown {
            (self.clip.newest, self.clip.details, self.clip.asked) = (None, None, None);
            return;
        }
        let newest = self.clip.store.items().first().map(|i| i.id.clone());
        let before = std::mem::replace(&mut self.clip.newest, newest.clone());
        // Nothing before is the screen opening, not a row that moved.
        if before.is_some() && before != newest {
            if let (true, Some(id)) = (self.palette.query().trim().is_empty(), newest) {
                self.select_clip(&id);
            }
            self.palette.tokens.follow += 1;
        }
        let rows = self.clip_rows();
        if let Some(query) = self.clip.store.take_text_query() {
            let (token, looking) = (query.token, self.clip.looking.clone());
            looking.store(token, Ordering::SeqCst);
            self.background(
                move |_| query.run(move || looking.load(Ordering::SeqCst) == token),
                move |c, found| {
                    let rows = c.clip_rows();
                    let selected = rows.get(c.palette.selection).map(|i| i.id.clone());
                    if c.clip.store.wants(token) && c.clip.store.finish_text_query(token, found) {
                        if let Some(at) = selected.and_then(|id| c.clip_rows().iter().position(|i| i.id == id)) {
                            c.palette.selection = at;
                        }
                    }
                },
            );
        }
        let Some(item) = rows.get(self.palette.clamped_selection(rows.len())).filter(|i| i.kind != ClipKind::Text) else {
            return;
        };
        if self.clip.details(&item.id).is_some() || self.clip.asked.as_ref() == Some(&item.id) {
            return;
        }
        self.clip.asked = Some(item.id.clone());
        let item = item.clone();
        self.background(
            move |p| {
                let path = item.path().unwrap_or_default();
                let dimensions = if item.kind == ClipKind::Image { pictures::dimensions(Path::new(path)) } else { None };
                (item.id.clone(), Details { facts: p.file_facts(path), dimensions })
            },
            |c, (id, details)| {
                if c.clip.asked.as_ref() == Some(&id) {
                    c.clip.asked = None;
                    c.clip.details = Some((id, details));
                }
            },
        );
    }

    /// An import wrote to the database beside the open store.
    pub(crate) fn clipboard_was_imported(&mut self) {
        if self.clip.store.is_open() {
            let now = self.now();
            self.clip.store.load(now);
            self.index_words();
        }
    }
    fn apply_clipboard_words(&mut self) {
        let on = self.defaults.bool(Key::ClipboardEnabled) && self.defaults.bool(Key::ClipboardTextSearchEnabled);
        if self.clip.store.set_text_search(on) {
            self.index_words();
        }
    }
    /// Reads the words in stored pictures one by one, only while nobody is at the keyboard.
    fn index_words(&mut self) {
        if self.clip.indexing || !self.clip.store.text_search_enabled() {
            return;
        }
        self.clip.indexing = true;
        let (app, platform) = (self.cx.app.clone(), self.cx.platform.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(250));
            let Some(app) = app.upgrade() else { return };
            let next = app.with(|c| {
                let next = c.clip.store.next_extraction(c.now()).map(|i| (i, c.clip.store.extraction_generation()));
                if next.is_none() {
                    c.clip.indexing = false;
                    if let Some(at) = c.clip.store.next_retry() {
                        c.later(Duration::from_secs_f64((at - c.now()).clamp(0.5, 3600.0)), Core::index_words);
                    }
                }
                next
            });
            let Some((item, generation)) = next else {
                return;
            };
            if platform.idle_seconds() < IDLE {
                drop(app);
                std::thread::sleep(Duration::from_secs_f64(IDLE));
                continue;
            }
            let words = platform.recognize_text(item.path().unwrap_or_default(), is_pdf(&item));
            app.with(|c| match words {
                Ok(words) => drop(c.clip.store.set_extracted_text(&words, &item.id, generation)),
                Err(_) => {
                    let retry = c.now() + RETRY;
                    c.clip.store.extraction_failed(&item.id, generation, retry);
                }
            });
        });
    }
}

fn is_pdf(item: &ClipItem) -> bool {
    item.file_path().is_some_and(|p| FileKind::of(p, false) == FileKind::Pdf)
}
