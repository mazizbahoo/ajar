//! One run of one command: the program that runs it, what it shows, and where the user is in it.

use super::Role;
use crate::Core;
use ajar_core::extensions::screen::{Item, Panel, Screen, ScreenKind, ShownSection};
use ajar_core::extensions::source::Given;
use ajar_core::extensions::{CommandRef, Mode};
use ajar_core::palette::PaletteMode;
use ajar_core::tr;
use ajar_platform::process::{Talk, Voice};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// More than anyone scrolls through; a longer list is there to be searched.
const SENT: usize = 2000;
/// How long the last of quickly typed letters waits, for an extension that asked for it.
const THROTTLE: Duration = Duration::from_millis(250);

pub(crate) struct Session {
    pub run: u64,
    pub command: CommandRef,
    pub mode: Mode,
    pub role: Role,
    pub title: String,
    /// None until its program is up, and again once that has ended.
    pub talk: Option<Talk>,
    /// It was started by someone who has seen it run, which lets it run by itself from now on.
    pub is_by_hand: bool,
    pub has_ended: bool,
    /// Left behind by the user on its own request, so what it still has to do gets done.
    pub is_let_go: bool,
    /// Asked to be there when the palette opens again.
    pub is_suspended: bool,
    pub screen: Screen,
    pub has_drawn: bool,
    /// What ended it, and where.
    pub failure: Option<(String, String)>,
    /// For what is said to it before and after `talk` is here.
    pub voice: Option<Voice>,
    /// It asked for the palette to go, so it may still have something to finish.
    pub has_closed: bool,
    /// The field it wants the caret in, and how often it asked.
    focus: (Option<u64>, u64),
    /// What was typed in each of its screens, and the row that was chosen there.
    places: HashMap<u64, (String, Option<u64>)>,
    items: Vec<Arc<Item>>,
    /// How many items each row of the grid takes, by the section's first item.
    grid: Vec<(usize, usize, usize)>,
    pub body: Value,
    /// The row the user went to. None while the first one is only where the highlight landed.
    chosen: Option<u64>,
    /// Where the highlight was when this last looked, and which row the extension was told of.
    at: usize,
    told_item: Option<String>,
    told_selected: Value,
    /// Counts what was typed, so an answer that comes late is known as one.
    typed: u64,
    told_query: String,
    /// How long the list was when more of it was asked for.
    asked_at: Option<usize>,
    /// The form's field whose menu is open.
    pub open_field: Option<u64>,
    /// The actions of an empty list.
    empty: Option<Panel>,
}
impl Session {
    pub fn new(run: u64, command: CommandRef, mode: Mode, role: Role, title: String) -> Self {
        Self {
            run,
            command,
            mode,
            role,
            title,
            talk: None,
            is_by_hand: false,
            has_ended: false,
            is_let_go: false,
            is_suspended: false,
            screen: Screen::default(),
            has_drawn: false,
            failure: None,
            voice: None,
            has_closed: false,
            focus: (None, 0),
            places: HashMap::new(),
            items: vec![],
            grid: vec![],
            body: json!({ "kind": "blank", "loading": true, "screen": 0 }),
            chosen: None,
            at: 0,
            told_item: None,
            told_selected: Value::Null,
            typed: 0,
            told_query: String::new(),
            asked_at: None,
            open_field: None,
            empty: None,
        }
    }
    pub fn say(&self, method: &str, params: Value) {
        if let Some(voice) = &self.voice {
            voice.say(json!({ "method": method, "params": params }).to_string());
        }
    }
    pub fn event(&self, node: u64, prop: &str, args: Value) {
        self.say("event", json!({ "node": node, "prop": prop, "args": args }));
    }
    pub fn rows(&self) -> usize {
        self.items.len()
    }
    pub fn item(&self, i: usize) -> Option<&Arc<Item>> {
        self.items.get(i)
    }
    /// Those of the highlighted row, or of the screen where the row has none.
    pub fn panel(&self, i: usize) -> Option<&Panel> {
        let of_row = self.item(i).and_then(|item| item.actions.as_ref());
        let of_empty = self.empty.as_ref().filter(|_| self.items.is_empty() && self.screen.has_search());
        of_row.or(of_empty).or(self.screen.actions.as_ref())
    }
    fn arrange(&mut self, query: &str) {
        let shown = self.screen.shown(query);
        self.items = shown.iter().flat_map(|s| s.items.iter().cloned()).take(SENT).collect();
        self.grid.clear();
        let mut from = 0;
        for s in &shown {
            let columns = s.shape["columns"].as_u64().unwrap_or(5).clamp(1, 8) as usize;
            self.grid.push((from, s.items.len(), columns));
            from += s.items.len();
        }
        self.body = self.draw(&shown);
    }
    fn draw(&self, shown: &[ShownSection]) -> Value {
        if let Some((message, stack)) = &self.failure {
            return json!({ "kind": "failed", "message": message, "stack": stack, "screen": 0 });
        }
        let told = &self.screen.told;
        let mut left = SENT;
        let sections: Vec<Value> = shown
            .iter()
            .filter_map(|s| {
                let items: Vec<&Value> = s.items.iter().take(left).map(|i| &i.drawn).collect();
                left -= items.len();
                (!items.is_empty()).then(|| json!({ "title": s.title, "subtitle": s.subtitle, "shape": s.shape, "items": items }))
            })
            .collect();
        let mut body = json!({
            "screen": self.screen.id, "kind": told["kind"], "loading": self.screen.is_loading, "title": self.screen.title,
        });
        for name in ["empty", "showsDetail", "detail", "fields", "link", "more", "node"] {
            if !told[name].is_null() {
                body[name] = told[name].clone();
            }
        }
        if let Some(empty) = body["empty"].as_object_mut() {
            empty.remove("actions");
        }
        if self.screen.has_search() {
            body["sections"] = sections.into();
        }
        if self.focus.1 > 0 {
            body["focus"] = json!([self.focus.0, self.focus.1]);
        }
        body
    }
    pub fn focus_field(&mut self, node: Option<u64>) {
        self.focus = (node, self.focus.1 + 1);
        self.body["focus"] = json!([self.focus.0, self.focus.1]);
    }
    /// The row one line further, for a grid whose sections have rows of their own.
    pub fn step(&self, delta: isize, horizontal: bool, from: usize) -> Option<usize> {
        if self.screen.kind != ScreenKind::Grid || self.items.is_empty() {
            return None;
        }
        let last = self.items.len() - 1;
        if horizontal {
            return Some(from.saturating_add_signed(delta).min(last));
        }
        let n = self.grid.iter().position(|(start, count, _)| (*start..start + count).contains(&from))?;
        let (start, count, columns) = self.grid[n];
        let (row, column) = ((from - start) / columns, (from - start) % columns);
        let place = |(start, count, columns): (usize, usize, usize), row: usize| start + (row * columns + column.min(columns - 1)).min(count - 1);
        let next = |mut all: Box<dyn Iterator<Item = &(usize, usize, usize)> + '_>| all.find(|s| s.1 > 0).copied();
        Some(if delta > 0 {
            if (row + 1) * columns < count {
                place(self.grid[n], row + 1)
            } else {
                next(Box::new(self.grid[n + 1..].iter())).map_or(from, |s| place(s, 0))
            }
        } else if row > 0 {
            place(self.grid[n], row - 1)
        } else {
            next(Box::new(self.grid[..n].iter().rev())).map_or(from, |s| place(s, (s.1 - 1) / s.2))
        })
    }
}

impl Core {
    pub(crate) fn front(&self) -> Option<&Session> {
        self.extensions.front.as_ref()
    }
    /// The command on show, in the palette's own mode for one.
    pub(crate) fn shown_extension(&self) -> Option<&Session> {
        self.front().filter(|s| s.mode == Mode::View && !s.is_let_go)
    }
    pub(crate) fn session(&mut self, run: u64) -> Option<&mut Session> {
        self.extensions.front.iter_mut().chain(&mut self.extensions.quiet).find(|s| s.run == run)
    }
    pub(super) fn is_on_show(&self, run: u64) -> bool {
        self.palette.mode() == PaletteMode::ExtensionCommand && self.shown_extension().is_some_and(|s| s.run == run)
    }

    /// Another drawing of one of its screens.
    pub(super) fn extension_drew(&mut self, run: u64, told: Value) {
        let is_shown = self.is_on_show(run);
        let (query, selection) = (self.palette.query().to_owned(), self.palette.selection);
        let Some(s) = self.session(run) else { return };
        if s.is_let_go {
            return;
        }
        if s.mode == Mode::MenuBar {
            s.has_drawn = true;
            s.screen.told(told);
            return self.extension_menu_drew(run);
        }
        s.note_choice(selection);
        let before = s.screen.id;
        s.screen.told(told);
        let is_new = !s.has_drawn || before != s.screen.id;
        s.has_drawn = true;
        s.empty = Panel::read(&s.screen.told["empty"]["actions"]);
        let search = &s.screen.told["search"];
        let seq = search["seq"].as_u64().unwrap_or_default();
        let given = search["text"].as_str().map(str::to_owned);
        let mut now = query.clone();
        if is_new {
            let deeper = !s.places.contains_key(&s.screen.id);
            if before != 0 {
                s.places.insert(before, (query.clone(), s.chosen));
            }
            let kept = s.places.get(&s.screen.id).cloned().unwrap_or_default();
            now = match given {
                Some(text) if deeper => text,
                // Someone typed before there was anything to see.
                None if before == 0 => query.clone(),
                _ => kept.0,
            };
            (s.chosen, s.told_item, s.told_selected) = (kept.1, None, Value::Null);
            s.told_query = if before == 0 { String::new() } else { now.clone() };
        } else if let Some(text) = given.filter(|_| seq >= s.typed) {
            // The extension holds the text itself, and may have changed it.
            now = text;
            s.told_query = now.clone();
        }
        s.arrange(&now);
        let selected = s.screen.told["selected"].clone();
        let asked = (selected != s.told_selected && !selected.is_null())
            .then(|| s.items.iter().position(|i| selected == *i.id || selected.as_u64() == Some(i.key)))
            .flatten();
        s.told_selected = selected;
        let kept = s.chosen.and_then(|k| s.items.iter().position(|i| i.key == k));
        let at = asked.or(kept).unwrap_or(if s.chosen.is_some() { selection.min(s.items.len().saturating_sub(1)) } else { 0 });
        s.at = at;
        s.chosen = if at > 0 { s.items.get(at).map(|i| i.key) } else { None };
        let is_form = s.screen.kind == ScreenKind::Form;
        if !is_shown {
            return;
        }
        self.palette.shows_extension_form = is_form;
        if now != query {
            self.palette.rewrite_query(now);
        }
        if is_new {
            self.close_menus();
            self.palette.tokens.focus += 1;
        }
        if at != selection || is_new {
            self.palette.tokens.follow += 1;
        }
        self.palette.selection = at;
        self.palette.preserve_selection();
        if is_new {
            self.extension_query_changed();
        }
    }

    /// The text moved: it is searched for here or by the extension, whichever the extension wants.
    pub(crate) fn extension_query_changed(&mut self) {
        let query = self.palette.query().to_owned();
        let Some(s) = self.extensions.front.as_mut().filter(|s| s.has_drawn && !s.has_ended) else { return };
        if query == s.told_query {
            return;
        }
        s.told_query = query.clone();
        (s.chosen, s.at) = (None, 0);
        if s.screen.filters() {
            s.arrange(&query);
        }
        let search = &s.screen.told["search"];
        if search["listens"] != true {
            return;
        }
        s.typed += 1;
        let (run, typed) = (s.run, s.typed);
        if search["throttle"] == true {
            return self.later(THROTTLE, move |c| {
                if c.session(run).is_some_and(|s| s.typed == typed) {
                    c.tell_query(run);
                }
            });
        }
        self.tell_query(run);
    }
    fn tell_query(&mut self, run: u64) {
        let Some(s) = self.session(run) else { return };
        if let Some(node) = s.screen.key {
            s.say("event", json!({ "node": node, "prop": "onSearchTextChange", "args": [s.told_query], "seq": s.typed }));
        }
    }

    /// After everything else has settled: whether the command is still where the user is, and which row they are on.
    pub(crate) fn sync_extension(&mut self) {
        if self.shown_extension().is_some() && !self.palette.holds(PaletteMode::ExtensionCommand) {
            self.leave_extension();
        }
        if self.palette.mode() != PaletteMode::ExtensionCommand {
            return;
        }
        let (at, is_visible) = (self.palette.selection, self.palette.is_visible());
        let Some(s) = self.extensions.front.as_mut().filter(|s| s.mode == Mode::View && s.has_drawn) else { return };
        s.note_choice(at);
        let hears = s.screen.told["hearsSelection"] == true && is_visible;
        let id = s.items.get(at).map(|i| i.id.clone());
        if hears && s.told_item != id {
            if let Some(node) = s.screen.key {
                s.event(node, "onSelectionChange", json!([id]));
            }
            s.told_item = id;
        }
        // The next page is asked for a little before the end is reached.
        if s.screen.told["more"] == true && !s.screen.is_loading && at + 10 >= s.items.len() {
            if let Some(node) = s.screen.key.filter(|_| s.asked_at != Some(s.items.len())) {
                s.asked_at = Some(s.items.len());
                s.event(node, "onLoadMore", json!([]));
            }
        }
    }
    /// The command is over for the user. What it was asked to finish goes on for a while, out of sight.
    pub(super) fn leave_extension(&mut self) {
        self.palette.shows_extension_form = false;
        let Some(mut s) = self.extensions.front.take() else { return };
        if !s.is_suspended || s.has_ended {
            self.extensions.sign_ins.retain(|i| i.run != s.run);
        }
        let run = s.run;
        if s.has_closed && !s.has_ended {
            s.is_let_go = true;
            self.extensions.quiet.push(s);
            self.later(super::LAST_WORDS, move |c| {
                let Some(at) = c.extensions.quiet.iter().position(|s| s.run == run) else { return };
                let s = c.extensions.quiet.remove(at);
                let (was_at_work, name) = (c.is_at_work(run), c.extension_command_name(&s.command));
                c.drop_session(s);
                if was_at_work {
                    c.report(&tr!("“%@” failed: %@", name, tr!("It took too long.")));
                }
            });
        } else {
            self.settle_toast(run, None);
        }
    }
    /// Whether hiding the palette must leave the command where it is.
    pub(crate) fn extension_waits(&self) -> bool {
        self.shown_extension().is_some_and(|s| s.is_suspended || self.extensions.sign_ins.iter().any(|i| i.run == s.run))
    }

    // ---- What the user does in it

    pub(crate) fn run_extension_action(&mut self, node: u64) {
        if let Some(s) = self.front() {
            s.event(node, "run", json!([]));
        }
    }
    /// A chord of one of the actions. The palette's own keys were asked first.
    pub(crate) fn extension_chord(&mut self, k: &crate::KeyPress) -> bool {
        if self.palette.mode() != PaletteMode::ExtensionCommand || !(k.ctrl || k.alt || k.key.len() > 1 && k.key.starts_with('F')) {
            return false;
        }
        let pressed = ajar_core::extensions::screen::Keys::pressed(k.ctrl, k.alt, k.shift, &k.key);
        let at = self.selection();
        let Some(s) = self.shown_extension() else { return false };
        if let Some(node) = s.panel(at).and_then(|p| p.with_keys(&pressed)).map(|a| a.key) {
            s.event(node, "run", json!([]));
        } else {
            return self.press_extension_toast(Some(&pressed));
        }
        self.close_menus();
        true
    }
    /// The step back inside the command. False when it is on its first screen.
    pub(crate) fn extension_goes_back(&mut self) -> bool {
        let Some(s) = self.shown_extension().filter(|s| s.screen.depth > 0 && !s.has_ended) else { return false };
        s.say("back", json!({}));
        true
    }
    /// `seq` is the interface's own count: a value that comes back with it knows of this change.
    pub(crate) fn change_extension_field(&mut self, node: u64, value: &Value, seq: Option<u64>) {
        let Some(s) = self.extensions.front.as_mut() else { return };
        let mut change = json!({ "node": node, "value": value });
        if let Some(seq) = seq {
            change["seq"] = seq.into();
        }
        s.say("change", change);
    }
    pub fn run_extension(&mut self, command: &CommandRef, given: Given) {
        self.start_extension(command, given, Role::Front, None);
    }
    pub(super) fn extension_ended(&mut self, run: u64, failure: Option<(String, String)>) {
        let now = self.now();
        let Some(s) = self.session(run).filter(|s| !s.has_ended) else { return };
        s.has_ended = true;
        let talk = s.talk.take();
        let (command, role, mode, let_go) = (s.command.clone(), s.role, s.mode, s.is_let_go);
        if let Some(f) = &failure {
            s.failure = Some(f.clone());
            s.screen = Screen::default();
            s.arrange("");
        }
        let error = failure.map(|f| f.0);
        self.settle_toast(run, talk);
        self.extensions.sign_ins.retain(|i| i.run != run);
        if mode != Mode::View {
            if let Some(i) = self.extensions.installed.get_mut(&command.extension) {
                i.command_record(&command.command).refresh.finished(now, error.clone());
            }
            self.keep_record(&command.extension);
            self.publish_extensions();
            self.schedule_extensions();
            if self.front().is_some_and(|s| s.run == run && s.mode != Mode::View) {
                self.extensions.front = None;
            }
        }
        self.extensions.quiet.retain(|s| s.run != run);
        let Some(error) = error else { return };
        self.note_extension_log(&command, "error", &error);
        if role != Role::Front || let_go {
            return;
        }
        match mode {
            Mode::View => {
                self.palette.shows_extension_form = false;
                if self.palette.mode() == PaletteMode::ExtensionCommand && !self.palette.query().is_empty() {
                    self.palette.rewrite_query("");
                }
            }
            _ => {
                let name = self.extension_command_name(&command);
                self.report(&tr!("“%@” failed: %@", name, error));
            }
        }
    }
}
impl Session {
    /// The highlight went to another row by the user's hand, for everything else puts `at` there first.
    fn note_choice(&mut self, selection: usize) {
        if selection != self.at {
            self.at = selection;
            self.chosen = self.items.get(selection).map(|i| i.key);
        }
    }
}
