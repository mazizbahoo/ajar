//! Notes: one floating window that edits one note at a time. The window holds what is typed and tells of every
//! change; the file is written here, one job after the other, so no two ever touch the folder at once.

use crate::dialog::{Button, Dialog, Role, Tone};
use crate::{App, Core, Window};
use ajar_core::notes::{self, Document, Failure, Repository, SearchQuery, Summary};
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::{Choose, Platform};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Of this window and not of the settings: which note, whether the bar is open, whether the height follows the note.
const ACTIVE: &str = "notesActive";
const BAR: &str = "notesFormattingBarExpanded";
const FITS: &str = "notesFitsWindow";
const AUTOSAVE: Duration = Duration::from_millis(300);
const SEARCH_PAUSE: Duration = Duration::from_millis(120);
const FOUND: usize = 200;

/// What the window comes up with.
#[derive(Debug, Clone, PartialEq)]
enum Want {
    Editor,
    Search,
    Create(String),
}
#[derive(Debug, Clone, PartialEq)]
enum Job {
    Save,
    /// Reads the folder again and shows the window.
    Open(Want),
    Select(String),
    /// A note already read or made takes the editor, once a late edit of the one before is safe.
    Take(Document, bool),
    Rename(String, String),
    Recycle(String),
    Reload,
}
impl Job {
    /// These go on with a draft that can't be saved, which stays in the editor.
    fn bears_a_draft(&self) -> bool {
        matches!(self, Self::Open(Want::Editor | Want::Search) | Self::Reload)
    }
    fn leaves_the_note(&self) -> bool {
        matches!(self, Self::Open(Want::Create(_)) | Self::Select(_) | Self::Take(..))
    }
}
enum Done {
    Listed,
    Document(Option<Document>),
    Renamed(String),
}
struct Outcome {
    /// Whether the draft it was given is safe now. None without one.
    saved: Option<Result<(), Failure>>,
    done: Option<Result<(Done, Vec<Summary>), Failure>>,
}

#[derive(Default)]
struct Switcher {
    query: String,
    found: Vec<Summary>,
    is_searching: bool,
    selection: Option<String>,
    renaming: Option<String>,
    /// Moves when the search field should take the focus.
    focus: u64,
}

/// The folder, and what the notes themselves know of it once they were opened.
#[derive(Clone, PartialEq)]
pub(crate) struct NotesSource {
    pub folder: PathBuf,
    pub all: Option<Vec<Summary>>,
}

#[derive(Default)]
pub struct Notes {
    folder: PathBuf,
    is_loaded: bool,
    all: Vec<Summary>,
    active: Option<String>,
    source: String,
    /// Moves when the editor has to take over another text.
    epoch: u64,
    /// The window counts its edits; one that arrives late is no news.
    edit: u64,
    revision: u64,
    is_dirty: bool,
    save_failed: bool,
    is_saving_soon: bool,
    /// Counts what was done on the disk, for whoever shares the folder.
    pub(crate) saves: u64,
    jobs: VecDeque<Job>,
    busy: Option<Job>,
    /// Made on the disk, but an edit that couldn't be saved kept the editor.
    made: Option<Document>,
    is_open: bool,
    switcher: Option<Switcher>,
    search: u64,
    caret: u64,
    told: Value,
    told_epoch: Option<u64>,
}
impl Notes {
    fn title(&self) -> String {
        let Some(id) = &self.active else { return tr!("Notes") };
        let title = Path::new(id).file_stem().unwrap_or_default().to_string_lossy();
        // From the draft, so that it follows what is typed.
        let line = notes::is_unnamed(&title).then(|| notes::first_line(&self.source)).flatten();
        line.unwrap_or_else(|| notes::display_name(&title))
    }
}
fn repository<'a>(folder: &Path, p: &'a dyn Platform) -> Repository<'a> {
    Repository::new(folder, |path| p.recycle(&path.to_string_lossy()).map_err(|e| e.0))
}

impl Core {
    pub fn notes_folder(&self) -> PathBuf {
        let Some(chosen) = self.defaults.opt_str(Key::NotesFolder) else { return self.data.join("Notes") };
        match chosen.strip_prefix('~') {
            Some(rest) => PathBuf::from(self.cx.platform.home_folder()).join(rest.trim_start_matches(['/', '\\'])),
            None => chosen.into(),
        }
    }
    fn notes_flag(&self, key: &str, unset: bool) -> bool {
        self.defaults.raw(key).and_then(Value::as_bool).unwrap_or(unset)
    }
    fn renders_notes(&self) -> bool {
        self.defaults.bool(Key::NotesRendersMarkdown)
    }

    // ---- What the commands do

    pub(crate) fn toggle_notes(&mut self) {
        if self.notes.is_open {
            self.close_notes();
        } else {
            self.want_notes(Want::Editor);
        }
    }
    pub(crate) fn search_notes(&mut self) {
        self.want_notes(Want::Search);
    }
    pub(crate) fn create_note(&mut self, text: &str) {
        self.want_notes(Want::Create(text.into()));
    }
    fn want_notes(&mut self, want: Want) {
        if !self.defaults.bool(Key::NotesEnabled) {
            return;
        }
        let job = Job::Open(want);
        // Asked for twice before it was made, it is still one note.
        if self.notes.busy.as_ref() != Some(&job) && !self.notes.jobs.contains(&job) {
            self.note_job(job);
        }
    }
    /// A note by its name, in the editor.
    pub(crate) fn open_note(&mut self, id: &str) {
        if !self.notes.is_open {
            self.note_job(Job::Open(Want::Editor));
        }
        self.note_job(Job::Select(id.into()));
        self.show_notes();
    }
    fn close_notes(&mut self) {
        self.notes.jobs.retain(|j| !matches!(j, Job::Open(Want::Editor | Want::Search)));
        self.cx.host.close_window("notes");
    }
    fn show_notes(&mut self) {
        self.hide_palette(false);
        self.notes.is_open = true;
        let title = self.notes.title();
        self.open_window(Window { name: "notes", title, arg: None, size: (440.0 * self.scale(), notes::HEIGHTS.0 * self.scale()), is_resizable: true, frame: None });
    }

    pub(crate) fn notes_setting_changed(&mut self, key: Key) {
        match key {
            Key::NotesEnabled if !self.defaults.bool(key) => {
                self.close_notes();
                self.close_switcher();
                self.save_note_soon(Duration::ZERO);
            }
            Key::NotesFolder => {
                // The draft goes where it belongs before the other folder is looked at.
                self.save_note_soon(Duration::ZERO);
                self.relocate_notes();
            }
            _ => {}
        }
        if matches!(key, Key::NotesEnabled | Key::NotesShowsInMenuBar) {
            self.publish_tray();
        }
    }
    /// New files in the folder. The open note stays where it is.
    pub(crate) fn notes_were_imported(&mut self) {
        if self.notes.is_loaded {
            self.note_job(Job::Reload);
        }
    }
    /// The open note, while its text is newer than its file.
    pub(crate) fn unsaved_note(&self) -> Option<String> {
        self.notes.active.clone().filter(|_| self.notes.is_dirty)
    }
    /// It made way for another PC's note of that name. If it is open, it stays so.
    pub(crate) fn note_was_renamed(&mut self, old: &str, new: &str) {
        if self.notes.active.as_deref() == Some(old) {
            self.notes.active = Some(new.into());
            self.defaults.set_raw(ACTIVE, json!(new));
        }
        self.notes_were_imported();
    }
    fn relocate_notes(&mut self) {
        let (n, folder) = (&self.notes, self.notes_folder());
        if n.folder == folder || n.is_dirty || n.busy.is_some() || !n.is_loaded {
            return;
        }
        self.take_note(None);
        self.notes.is_loaded = false;
        self.note_job(Job::Reload);
    }
    pub(crate) fn choose_notes_folder(&mut self) {
        let at = self.notes_folder().to_string_lossy().into_owned();
        let how = Choose { at: Some(at), ..Choose::folder(tr!("Choose a folder for your notes."), tr!("Choose")) };
        self.background(
            move |p| (p.choose_file(&how), p.home_folder()),
            |c, (chosen, home)| {
                let Some(path) = chosen else { return };
                let is_own = Path::new(&path) == c.data.join("Notes");
                c.set_setting(Key::NotesFolder, if is_own { Value::Null } else { json!(ajar_core::files::abbreviate(&path, &home)) });
            },
        );
    }

    // ---- The disk, one job at a time

    pub(crate) fn notes_source(&self) -> NotesSource {
        NotesSource { folder: self.notes_folder(), all: self.notes.is_loaded.then(|| self.notes.all.clone()) }
    }
    fn note_job(&mut self, job: Job) {
        self.notes.jobs.push_back(job);
        self.next_note_job();
    }
    fn next_note_job(&mut self) {
        if self.notes.busy.is_some() {
            return;
        }
        let Some(job) = self.notes.jobs.pop_front() else { return };
        if !self.notes.is_loaded {
            self.notes.folder = self.notes_folder();
        }
        let n = &mut self.notes;
        // The one made before is there already.
        let job = match job {
            Job::Open(Want::Create(text)) => match n.made.take() {
                Some(made) if made.source == text => Job::Take(made, true),
                _ => Job::Open(Want::Create(text)),
            },
            job => job,
        };
        let draft = n.active.clone().filter(|_| n.is_dirty && !(n.save_failed && job.bears_a_draft())).map(|id| (id, n.source.clone()));
        let keeps = n.is_dirty;
        let wanted = n.active.clone().or(self.defaults.raw(ACTIVE).and_then(Value::as_str).map(str::to_owned));
        let n = &mut self.notes;
        let (folder, revision, epoch) = (n.folder.clone(), n.revision, n.epoch);
        n.busy = Some(job.clone());
        self.background(
            move |p| {
                let files = repository(&folder, p);
                let saved = draft.map(|(id, source)| files.save(&id, &source));
                if matches!(saved, Some(Err(_))) && !job.bears_a_draft() {
                    return Outcome { saved, done: None };
                }
                Outcome { saved, done: Some(work(&files, &job, wanted.as_deref(), keeps)) }
            },
            move |c, outcome| c.note_job_done(outcome, revision, epoch),
        );
    }
    fn note_job_done(&mut self, outcome: Outcome, revision: u64, epoch: u64) {
        let Some(job) = self.notes.busy.take() else { return };
        self.notes.saves += 1;
        let is_late = self.notes.revision != revision && self.notes.epoch == epoch;
        match outcome.saved {
            Some(Ok(())) => (self.notes.is_dirty, self.notes.save_failed) = (is_late, false),
            Some(Err(e)) => {
                self.notes.save_failed = true;
                if let Job::Take(document, true) = &job {
                    self.notes.made = Some(document.clone());
                }
                self.tell_note_failure(tr!("Couldn't Save Note"), &e, Some(|c| {
                    c.notes.save_failed = false;
                    c.save_note_soon(Duration::ZERO);
                }));
            }
            None => {}
        }
        match outcome.done {
            Some(Ok((done, all))) => {
                self.notes.all = all;
                match done {
                    // An edit came in while it was read: that goes to its file first.
                    Done::Document(Some(d)) if job.leaves_the_note() && self.notes.is_dirty => {
                        let is_new = matches!(job, Job::Open(Want::Create(_)) | Job::Take(_, true));
                        self.notes.jobs.push_front(Job::Take(d, is_new));
                    }
                    done => self.note_job_landed(job, done),
                }
            }
            Some(Err(e)) => self.note_job_failed(job, &e),
            None => {}
        }
        if self.notes.is_dirty && !self.notes.save_failed {
            self.save_note_soon(AUTOSAVE);
        }
        self.keep_switcher_in_step();
        self.relocate_notes();
        self.next_note_job();
    }
    fn note_job_landed(&mut self, job: Job, done: Done) {
        match done {
            Done::Listed => {}
            Done::Renamed(id) => {
                let Job::Rename(old, _) = &job else { return };
                if self.notes.active.as_ref() == Some(old) {
                    self.notes.active = Some(id.clone());
                    self.defaults.set_raw(ACTIVE, json!(id));
                }
                let n = &mut self.notes;
                if let Some(s) = &mut n.switcher {
                    if let (Some(found), Some(now)) = (s.found.iter_mut().find(|f| f.id == *old), n.all.iter().find(|a| a.id == id)) {
                        *found = now.clone();
                    }
                    s.selection = Some(id);
                }
            }
            Done::Document(d) => {
                let n = &self.notes;
                // The same text keeps the editor with its caret and its history. A draft always does.
                let is_same = n.is_loaded && d.as_ref().map(|d| &d.id) == n.active.as_ref() && d.as_ref().map_or("", |d| &d.source) == n.source;
                let is_mine = job.leaves_the_note() || matches!(job, Job::Recycle(_)) || !n.is_dirty;
                if !is_same && is_mine {
                    self.take_note(d);
                }
                self.notes.is_loaded = true;
            }
        }
        match job {
            Job::Open(want) => {
                if !self.defaults.bool(Key::NotesEnabled) {
                    return;
                }
                self.show_notes();
                if want == Want::Search { self.open_switcher() } else { self.close_switcher() }
            }
            Job::Take(_, _) | Job::Select(_) => {
                self.close_switcher();
                self.show_notes();
            }
            Job::Recycle(_) if self.notes.all.is_empty() => self.close_switcher(),
            _ => {}
        }
    }
    fn note_job_failed(&mut self, job: Job, e: &Failure) {
        let is_reading = matches!(job, Job::Open(Want::Editor | Want::Search) | Job::Select(_) | Job::Reload | Job::Save);
        if !is_reading {
            return self.tell_note_failure(tr!("Couldn't Update Note"), e, None);
        }
        // Once there is something to show, a folder that can't be read doesn't take it away.
        if let (true, Job::Open(want)) = (self.notes.is_loaded, &job) {
            self.show_notes();
            if *want == Want::Search {
                self.open_switcher();
            }
        }
        self.tell_note_failure(tr!("Couldn't Open Note"), e, Some(|c| {
            let again = if c.notes.is_open { Job::Reload } else { Job::Open(Want::Editor) };
            c.note_job(again);
        }));
    }
    fn tell_note_failure(&mut self, title: String, e: &Failure, retry: Option<fn(&mut Core)>) {
        if self.dialog().is_some() {
            return self.report(&format!("{title}: {e}"));
        }
        let mut actions = vec![Button::new(tr!("OK"), Role::Cancel)];
        actions.extend(retry.map(|_| Button::new(tr!("Retry"), Role::Standard)));
        let mut dialog = Dialog::new(title, actions).message(e.to_string()).symbol("text.page", Tone::Danger);
        (dialog.cancel_index, dialog.default_index) = (0, retry.is_some() as usize);
        self.ask(dialog, move |c, i, _| {
            if let Some(retry) = retry.filter(|_| i == 1) {
                retry(c);
            }
        });
    }
    fn take_note(&mut self, document: Option<Document>) {
        let (id, source) = document.map_or((None, String::new()), |d| (Some(d.id), d.source));
        self.defaults.set_raw(ACTIVE, json!(id));
        let n = &mut self.notes;
        (n.active, n.source, n.is_dirty, n.save_failed, n.caret) = (id, source, false, false, 0);
        n.epoch += 1;
    }

    fn save_note_soon(&mut self, wait: Duration) {
        if self.notes.is_saving_soon && !wait.is_zero() {
            return;
        }
        if wait.is_zero() {
            if self.notes.is_dirty && !self.notes.save_failed {
                self.note_job(Job::Save);
            }
            return;
        }
        self.notes.is_saving_soon = true;
        let revision = self.notes.revision;
        self.later(wait, move |c| {
            c.notes.is_saving_soon = false;
            // Still typing: one more pause.
            c.save_note_soon(if c.notes.revision == revision { Duration::ZERO } else { AUTOSAVE });
        });
    }
    // ---- The switcher

    fn open_switcher(&mut self) {
        let n = &mut self.notes;
        if !n.is_loaded {
            return;
        }
        let selection = n.active.clone().or(n.all.first().map(|s| s.id.clone()));
        n.switcher.get_or_insert_with(|| Switcher { selection, ..Switcher::default() }).focus += 1;
    }
    fn close_switcher(&mut self) {
        self.notes.switcher = None;
        self.notes.search += 1;
    }
    fn visible_notes(&self) -> &[Summary] {
        match &self.notes.switcher {
            Some(s) if !s.query.trim().is_empty() => &s.found,
            _ => &self.notes.all,
        }
    }
    fn keep_switcher_in_step(&mut self) {
        let ids: Vec<String> = self.visible_notes().iter().map(|s| s.id.clone()).collect();
        let Some(s) = &mut self.notes.switcher else { return };
        if s.selection.as_ref().is_none_or(|id| !ids.contains(id)) {
            s.selection = ids.into_iter().next();
        }
    }
    fn search_in_notes(&mut self, query: &str) {
        self.notes.search += 1;
        let (search, typed) = (self.notes.search, SearchQuery::new(query));
        let Some(s) = &mut self.notes.switcher else { return };
        s.query = query.into();
        s.found.clear();
        s.is_searching = !typed.is_empty();
        if typed.is_empty() {
            return self.keep_switcher_in_step();
        }
        self.later(SEARCH_PAUSE, move |c| {
            if c.notes.search != search {
                return;
            }
            let (folder, all) = (c.notes.folder.clone(), c.notes.all.clone());
            c.background(
                move |p| notes::search(&repository(&folder, p), &typed, &all, FOUND),
                move |c, found| {
                    if c.notes.search != search {
                        return;
                    }
                    if let Some(s) = &mut c.notes.switcher {
                        (s.found, s.is_searching) = (found, false);
                    }
                    c.keep_switcher_in_step();
                },
            );
        });
    }
    fn step_in_notes(&mut self, down: bool) {
        let ids: Vec<String> = self.visible_notes().iter().map(|s| s.id.clone()).collect();
        let Some(s) = self.notes.switcher.as_mut().filter(|_| !ids.is_empty()) else { return };
        let to = match s.selection.as_ref().and_then(|id| ids.iter().position(|i| i == id)) {
            Some(at) => (at + if down { 1 } else { ids.len() - 1 }) % ids.len(),
            None => if down { 0 } else { ids.len() - 1 },
        };
        s.selection = Some(ids[to].clone());
    }
    fn ask_to_recycle_note(&mut self, id: String) {
        let Some(note) = self.notes.all.iter().find(|s| s.id == id) else { return };
        let dialog = Dialog::confirm(tr!("Move “%@” to Recycle Bin?", note.display_title()), tr!("Move to Recycle Bin"), Role::Destructive)
            .message(tr!("You can put it back from the Recycle Bin."));
        self.confirm(dialog, move |c| {
            let rows: Vec<String> = c.visible_notes().iter().map(|s| s.id.clone()).collect();
            let next = notes::nearest_after_removing(&id, &rows, c.notes.active.clone());
            if let Some(s) = &mut c.notes.switcher {
                s.selection = next;
                s.found.retain(|n| n.id != id);
            }
            c.note_job(Job::Recycle(id));
        });
    }

    // ---- The window

    pub(crate) fn notes_intent(&mut self, command: &str, args: &Value) -> Option<Value> {
        let id = || args["id"].as_str().map(str::to_owned);
        match command {
            "ready" => {
                self.notes.told = Value::Null;
                self.notes.told_epoch = None;
                self.notes.edit = 0;
            }
            // Only the text the editor was given last may be changed, and the latest change wins.
            "edit" => {
                let (epoch, edit, n) = (args["epoch"].as_u64()?, args["edit"].as_u64()?, &mut self.notes);
                if epoch == n.epoch && edit > n.edit && n.active.is_some() {
                    n.edit = edit;
                    n.source = args["source"].as_str()?.into();
                    n.revision += 1;
                    (n.is_dirty, n.save_failed) = (true, false);
                    self.save_note_soon(AUTOSAVE);
                }
            }
            "answer" => self.note_answers(args)?,
            "caret" => {
                if args["epoch"].as_u64()? == self.notes.epoch {
                    self.notes.caret = args["at"].as_u64()?;
                }
            }
            "create" => self.create_note(""),
            "browse" => self.search_notes(),
            "folder" => {
                let folder = self.notes_folder();
                match &self.notes.active {
                    Some(id) => self.reveal(&folder.join(id).to_string_lossy()),
                    None => self.act(move |p| p.open(&folder.to_string_lossy())),
                }
            }
            "open" => {
                let url = args["url"].as_str()?.to_owned();
                let scheme = url.split(':').next().unwrap_or_default().to_ascii_lowercase();
                if matches!(&*scheme, "http" | "https" | "mailto") {
                    self.act(move |p| p.open(&url));
                }
            }
            "hide" => self.close_notes(),
            "bar" => {
                let on = !self.notes_flag(BAR, false);
                self.defaults.set_raw(BAR, on.into());
            }
            "fit" => self.defaults.set_raw(FITS, true.into()),
            // The height its text takes, which the window follows while it may.
            "height" => {
                let height = args["height"].as_f64()?;
                let fits = self.notes_flag(FITS, true);
                self.cx.host.fit_notes(fits.then_some(height), args["room"].as_f64()?);
            }
            "corner" => self.cx.host.corner_notes(),
            "closed" => {
                self.notes.is_open = false;
                self.close_switcher();
                self.save_note_soon(Duration::ZERO);
            }
            "query" => self.search_in_notes(args["text"].as_str()?),
            "step" => self.step_in_notes(args["down"].as_bool()?),
            "select" => {
                let id = id().or(self.notes.switcher.as_ref()?.selection.clone())?;
                if self.notes.active.as_ref() == Some(&id) {
                    self.close_switcher();
                } else {
                    self.note_job(Job::Select(id));
                }
            }
            "rename" => {
                let id = id()?;
                self.notes.switcher.as_mut()?.renaming = Some(id);
            }
            "renamed" => {
                let s = self.notes.switcher.as_mut()?;
                s.focus += 1;
                if let (Some(id), Some(title)) = (s.renaming.take(), args["title"].as_str()) {
                    self.note_job(Job::Rename(id, title.into()));
                }
            }
            "copyLink" => self.copy_link_to_note(&id()?),
            "recycle" => {
                let id = id().or(self.notes.switcher.as_ref()?.selection.clone())?;
                self.ask_to_recycle_note(id);
            }
            "dismiss" => self.close_switcher(),
            _ => return None,
        }
        Some(Value::Null)
    }
    /// The user gave the window a height, which it keeps from now on.
    pub fn notes_resized(&mut self) {
        self.defaults.set_raw(FITS, false.into());
    }
    pub(crate) fn sync_notes(&mut self) {
        if !self.notes.is_open {
            return;
        }
        let renders = self.renders_notes();
        let n = &self.notes;
        let switcher = n.switcher.as_ref().map(|s| {
            let rows = self.visible_notes().iter().map(|r| {
                json!({ "id": r.id, "title": r.display_title(), "name": r.title })
            });
            json!({ "query": s.query, "rows": rows.collect::<Vec<_>>(), "searching": s.is_searching, "selection": s.selection,
                    "renaming": s.renaming, "focus": s.focus })
        });
        let view = json!({
            "title": n.title(), "note": n.active.is_some(), "renders": renders, "bar": renders && self.defaults.bool(Key::NotesShowsFormattingBar),
            "expanded": self.notes_flag(BAR, false), "fits": self.notes_flag(FITS, true), "switcher": switcher,
        });
        let note = json!({ "id": n.active, "source": n.source, "epoch": n.epoch, "caret": n.caret });
        if n.told_epoch != Some(n.epoch) {
            self.cx.host.emit("notes", "note", note);
            self.notes.edit = 0;
            self.notes.told_epoch = Some(self.notes.epoch);
        }
        if self.notes.told != view {
            self.cx.host.emit("notes", "notes", view.clone());
            self.notes.told = view;
        }
    }
}

impl App {
    /// The last words before the app goes, once whatever is being written is through.
    pub(crate) fn save_last_note(&self) {
        for _ in 0..200 {
            if self.with_state(|c| c.notes.busy.is_none()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let left = self.with(|c| {
            let n = &mut c.notes;
            n.jobs.clear();
            let draft = n.active.clone().filter(|_| n.is_dirty)?;
            n.is_dirty = false;
            Some((n.folder.clone(), draft, n.source.clone(), c.cx.platform.clone()))
        });
        if let Some((folder, id, source, platform)) = left {
            if let Err(e) = repository(&folder, &*platform).save(&id, &source) {
                eprintln!("notes: {e}");
            }
        }
    }
}

/// `keeps`: the editor holds a draft, so its note is not read again.
fn work(files: &Repository, job: &Job, wanted: Option<&str>, keeps: bool) -> Result<(Done, Vec<Summary>), Failure> {
    let done = match job {
        Job::Save => Done::Listed,
        Job::Open(Want::Editor | Want::Search) | Job::Reload => {
            if keeps {
                Done::Listed
            } else {
                let (all, document) = files.open(wanted)?;
                return Ok((Done::Document(document), all));
            }
        }
        Job::Open(Want::Create(text)) => Done::Document(Some(files.create("Untitled", text)?)),
        Job::Select(id) => Done::Document(Some(files.load(id)?)),
        Job::Take(document, _) => Done::Document(Some(document.clone())),
        Job::Rename(id, title) => Done::Renamed(files.rename(id, title)?),
        Job::Recycle(id) => {
            files.recycle(id)?;
            let all = files.list()?;
            // The latest of the others follows the note that was open.
            if wanted != Some(id) {
                return Ok((Done::Listed, all));
            }
            let next = all.first().map(|s| files.load(&s.id)).transpose()?;
            return Ok((Done::Document(next), all));
        }
    };
    Ok((done, files.list()?))
}
