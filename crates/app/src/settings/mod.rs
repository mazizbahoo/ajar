//! The Settings window. Each page is described here as data, a list of groups with lines in them, and drawn by one page
//! that knows nothing of what a line does. What it does is kept beside the line and found again by the line's name.

mod advanced;
mod ai;
pub(crate) mod backup;
mod calendar;
mod dictation;
mod editor;
pub(crate) mod extensions;
mod features;
mod folder_sync;
mod general;
mod launcher;
mod quick_actions;
mod widgets;

use crate::{Core, Window};
use ajar_core::hotkeys::{Capture, Captured, HotKeyAction, HotKeyBinding, ModifierKey, Modifiers};
use ajar_core::l10n::tr;
use ajar_core::launcher::entry::Icon;
use ajar_core::settings::{Key, SettingsTab, SETTINGS_SECTIONS};
use ajar_core::settings_search::{self, History, Target};
use ajar_core::tr;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

pub(crate) type Act = Arc<dyn Fn(&mut Core, &Value) + Send + Sync>;

pub struct Settings {
    /// Its page is there and listens.
    is_open: bool,
    history: History,
    /// What the sidebar searches for.
    query: String,
    /// What the page's own list is narrowed to.
    filter: String,
    /// Counted, so the same result chosen twice lights up twice.
    reveal: Option<(u64, settings_search::Entry)>,
    recording: Option<(HotKeyAction, Capture)>,
    /// What the window was told last: the page, the way there, the recorder and the editor.
    told: [Value; 4],
    pub(crate) editor: Option<editor::Editor>,
    access: Option<advanced::Access>,
    /// What stands in the Hyper Key's way, while that is shown.
    diagnostics: Option<ajar_platform::HyperConflicts>,
    /// Folders in the lists of places that are not there.
    missing: HashSet<String>,
    /// Counts the looks at those, for only the last one's answer to be taken.
    looked: u64,
    /// The keyboard layouts there are, by what Windows calls each.
    layouts: Vec<(String, String)>,
    preset: Option<ajar_core::window_management::presets::ShortcutPreset>,
    ai: ai::Panels,
    calendar: calendar::Panels,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            is_open: false,
            history: History::new(SettingsTab::General),
            query: String::new(),
            filter: String::new(),
            reveal: None,
            recording: None,
            told: Default::default(),
            editor: None,
            access: None,
            diagnostics: None,
            missing: HashSet::new(),
            looked: 0,
            layouts: vec![],
            preset: None,
            ai: ai::Panels::default(),
            calendar: Default::default(),
        }
    }
}

/// One control of a line: what the window draws, and what using it does.
struct Control {
    view: Map<String, Value>,
    act: Option<Act>,
}
fn object(view: Value) -> Map<String, Value> {
    match view {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

pub(crate) struct Line {
    /// Tells it from the others of its group, whatever moves around it.
    key: String,
    view: Map<String, Value>,
    controls: Vec<Control>,
}
impl Line {
    /// A setting by its English title, which a search result finds it by.
    pub fn new(title: &str) -> Self {
        let mut line = Self::item(title, tr(title));
        line.set("name", title);
        line
    }
    /// One of many of its kind, by its own name.
    pub fn item(key: &str, title: impl Into<String>) -> Self {
        Self { key: key.into(), view: object(json!({ "title": title.into() })), controls: vec![] }
    }
    /// A sentence where the list would be.
    pub fn note(text: impl Into<String>) -> Self {
        Self::item("note", text).with("kind", "note")
    }
    /// Controls alone, from the left.
    pub fn bar(key: &str) -> Self {
        Self::item(key, "").with("kind", "bar")
    }
    fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.view.insert(key.into(), value.into());
    }
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.set(key, value);
        self
    }
    pub fn sub(self, text: impl Into<String>) -> Self {
        self.with("subtitle", text.into())
    }
    pub fn icon(self, icon: Icon) -> Self {
        self.with("icon", json!(icon))
    }
    /// A feature's own switch: the page's tile, larger, and the title heavier.
    pub fn lead(self, tab: SettingsTab) -> Self {
        self.icon(Icon::tile(tab.symbol(), tab.tint())).with("lead", true)
    }
    pub fn dim(self, dim: bool) -> Self {
        if dim { self.with("off", true) } else { self }
    }
    pub fn control(mut self, view: Value, act: impl Fn(&mut Core, &Value) + Send + Sync + 'static) -> Self {
        self.controls.push(Control { view: object(view), act: Some(Arc::new(act)) });
        self
    }
    /// The control added last cannot be used now.
    pub fn off(mut self, off: bool) -> Self {
        if let Some(c) = self.controls.last_mut().filter(|_| off) {
            c.view.insert("off".into(), true.into());
        }
        self
    }
    pub fn toggle(self, on: bool, act: impl Fn(&mut Core, bool) + Send + Sync + 'static) -> Self {
        self.control(json!({ "k": "toggle", "on": on }), move |c, v| act(c, v.as_bool().unwrap_or(false)))
    }
    pub fn switch(self, c: &Core, key: Key) -> Self {
        self.toggle(c.defaults.bool(key), move |c, on| c.set_setting(key, on.into()))
    }
    pub fn check(self, on: bool, label: String, hint: String, act: impl Fn(&mut Core, bool) + Send + Sync + 'static) -> Self {
        let view = json!({ "k": "check", "on": on, "label": label, "hint": hint });
        self.control(view, move |c, v| act(c, v.as_bool().unwrap_or(false)))
    }
    pub fn pick(self, now: Value, options: Vec<Value>, act: impl Fn(&mut Core, &Value) + Send + Sync + 'static) -> Self {
        self.control(json!({ "k": "pick", "value": now, "options": options }), act)
    }
    /// A setting with a few values, each with its title.
    pub fn choice(self, c: &Core, key: Key, options: Vec<(Value, String)>) -> Self {
        let options = options.into_iter().map(|(value, title)| json!({ "value": value, "title": title })).collect();
        self.pick(c.defaults.get(key).clone(), options, move |c, v| c.set_setting(key, v.clone()))
    }
    pub fn button(self, title: impl Into<String>, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        self.control(json!({ "k": "button", "title": title.into() }), move |c, _| act(c))
    }
    /// The same while it can't be pressed.
    pub fn button_off(self, title: impl Into<String>) -> Self {
        self.control(json!({ "k": "button", "title": title.into(), "off": true }), |_, _| {})
    }
    pub fn dangerous(mut self) -> Self {
        if let Some(c) = self.controls.last_mut() {
            c.view.insert("danger".into(), true.into());
        }
        self
    }
    /// A drawn symbol to click, with its name for whoever hovers or listens.
    pub fn glyph(self, symbol: &str, label: impl Into<String>, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        self.control(json!({ "k": "glyph", "symbol": symbol, "label": label.into() }), move |c, _| act(c))
    }
    pub fn remove(self, label: impl Into<String>, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        self.control(json!({ "k": "remove", "label": label.into() }), move |c, _| act(c))
    }
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.controls.push(Control { view: object(json!({ "k": "text", "text": text.into() })), act: None });
        self
    }
    /// A small mark that says something about the line.
    pub fn mark(mut self, symbol: &str, hint: impl Into<String>, tone: &str) -> Self {
        let view = json!({ "k": "mark", "symbol": symbol, "hint": hint.into(), "tone": tone });
        self.controls.push(Control { view: object(view), act: None });
        self
    }
    /// How something is doing, in a colour.
    pub fn status(mut self, text: impl Into<String>, tone: &str) -> Self {
        self.controls.push(Control { view: object(json!({ "k": "status", "text": text.into(), "tone": tone })), act: None });
        self
    }
    pub fn recorder(mut self, c: &Core, action: HotKeyAction) -> Self {
        let binding = c.shortcuts.keys.get(&action);
        let view = json!({
            "k": "recorder", "action": action.key(),
            "caps": binding.map(|b| b.recorder_caps(&c.shortcuts.names)), "prefix": binding.and_then(HotKeyBinding::recorder_prefix),
            "refused": c.is_hotkey_refused(&action), "link": c.link_of_action(&action).is_some(),
        });
        self.controls.push(Control { view: object(view), act: None });
        self
    }
}

pub(crate) struct Page<'a> {
    c: &'a Core,
    tab: SettingsTab,
    groups: Vec<(Map<String, Value>, Vec<Line>)>,
}
impl Page<'_> {
    /// A group under its title.
    pub fn group(&mut self, title: &str) -> &mut Self {
        self.untitled(title);
        self.set("title", tr(title))
    }
    /// A group that shows no title, known to the search by it all the same.
    pub fn untitled(&mut self, name: &str) -> &mut Self {
        self.groups.push((object(json!({ "name": name })), vec![]));
        self
    }
    fn set(&mut self, key: &str, value: impl Into<Value>) -> &mut Self {
        if let Some(g) = self.groups.last_mut() {
            g.0.insert(key.into(), value.into());
        }
        self
    }
    /// A command's group, under the name its extension gave it.
    pub(super) fn command_group(&mut self, name: &str, title: &str) -> &mut Self {
        self.untitled(&format!("command {name}"));
        self.set("title", title)
    }
    pub fn footer(&mut self, text: impl Into<String>) -> &mut Self {
        self.set("footer", text.into())
    }
    /// Dimmed, and out of use.
    pub fn enabled(&mut self, on: bool) -> &mut Self {
        if on { self } else { self.set("off", true) }
    }
    pub fn line(&mut self, line: Line) -> &mut Self {
        if let Some(g) = self.groups.last_mut() {
            g.1.push(line);
        }
        self
    }
    pub fn lines(&mut self, lines: impl IntoIterator<Item = Line>) -> &mut Self {
        for l in lines {
            self.line(l);
        }
        self
    }
    fn finish(self) -> (Value, HashMap<String, Act>) {
        let mut acts = HashMap::new();
        let mut groups = vec![];
        for (at, (mut group, lines)) in self.groups.into_iter().enumerate() {
            let name = group["name"].as_str().unwrap_or_default().to_owned();
            let lines: Vec<Value> = lines
                .into_iter()
                .map(|mut line| {
                    let id = format!("{name}/{at}/{}", line.key);
                    let controls: Vec<Value> = line
                        .controls
                        .into_iter()
                        .enumerate()
                        .map(|(n, mut control)| {
                            let id = format!("{id}/{n}");
                            control.view.insert("id".into(), id.clone().into());
                            acts.extend(control.act.map(|act| (id, act)));
                            Value::Object(control.view)
                        })
                        .collect();
                    line.view.insert("id".into(), id.into());
                    line.view.insert("controls".into(), controls.into());
                    Value::Object(line.view)
                })
                .collect();
            group.insert("lines".into(), lines.into());
            groups.push(Value::Object(group));
        }
        (json!({ "tab": self.tab.slug(), "groups": groups }), acts)
    }
}

impl Core {
    pub fn open_settings(&mut self, tab: Option<&str>) {
        self.reveal_settings(tab.and_then(SettingsTab::from_slug), None);
    }
    /// Opens Settings at a page, or where it is, and shows one of its lines if one is named.
    pub(crate) fn reveal_settings(&mut self, tab: Option<SettingsTab>, target: Option<settings_search::Entry>) {
        self.hide_palette(false);
        if let Some(tab) = tab.filter(|t| self.has_page(*t)) {
            self.show_page(tab);
            self.light_up(target);
        }
        self.open_window(Window {
            name: "settings",
            title: tr!("Settings"),
            arg: None,
            size: (900.0, 700.0),
            is_resizable: true,
            frame: None,
        });
    }
    pub(crate) fn settings_are_open(&self) -> bool {
        self.settings.is_open
    }
    /// The pages there is something on yet, or anything on at all on this PC.
    pub(crate) fn has_page(&self, tab: SettingsTab) -> bool {
        use SettingsTab::*;
        matches!(
            tab,
            General | FolderSync | Applications | SystemSettings | SystemActions | Commands | Quicklinks | Fallbacks | Clipboard | Snippets
                | FileSearch | WindowManagement | Navigation | Notes | Emoji | Widgets | Ai | QuickActions | Extensions | Calendar | Dictation | Permissions | Backup | About
        )
    }
    /// What the sidebar's search finds, without what a page can't show on this PC.
    fn settings_results(&self) -> Vec<settings_search::Entry> {
        let mut all = settings_search::results(&self.settings.query, |t| self.has_page(t));
        all.retain(|e| match e.title {
            "Auto-switch input source" => self.can_switch_layouts(),
            "Synced Computers" | "Delete Synced Data" => self.defaults.bool(Key::FolderSyncEnabled),
            _ => true,
        });
        all
    }
    /// What is open over the page, unless it is one of the editors.
    fn panel(&self) -> (Value, HashMap<String, Act>) {
        match self.settings.history.current() {
            SettingsTab::Extensions => self.extension_panel(),
            SettingsTab::Ai | SettingsTab::QuickActions => self.ai_panel(),
            SettingsTab::Calendar => self.calendar_panel(),
            _ => (Value::Null, HashMap::new()),
        }
    }
    fn show_page(&mut self, tab: SettingsTab) {
        if self.settings.history.current() != tab {
            self.settings.history.select(tab);
            self.page_changed();
        }
    }
    fn page_changed(&mut self) {
        self.leave_backup();
        self.leave_extension_panel();
        self.leave_ai_panels();
        self.settings.calendar.draft = None;
        self.settings.filter.clear();
        self.settings.reveal = None;
        self.settings.editor = None;
        self.end_city_search();
        self.stop_recording();
        self.look_for_places();
        if self.settings.history.current() == SettingsTab::FolderSync {
            self.refresh_sync();
        }
        if self.settings.history.current() == SettingsTab::Extensions {
            self.look_after_extensions();
        }
        if self.settings.history.current() == SettingsTab::QuickActions {
            self.prepare_quick_actions();
        }
        if self.settings.history.current() == SettingsTab::Dictation {
            self.look_at_dictation();
        }
    }
    fn light_up(&mut self, target: Option<settings_search::Entry>) {
        self.ids += 1;
        self.settings.reveal = target.map(|t| (self.ids, t));
    }

    pub(crate) fn settings_page(&self, tab: SettingsTab) -> (Value, HashMap<String, Act>) {
        use SettingsTab::*;
        let mut p = Page { c: self, tab, groups: vec![] };
        match tab {
            General => p.general(),
            Applications | SystemSettings | SystemActions => p.launcher_items(),
            Commands => p.commands(),
            Fallbacks => p.fallbacks(),
            Quicklinks => p.quicklinks(),
            Clipboard => p.clipboard(),
            Snippets => p.snippets(),
            FileSearch => p.file_search(),
            WindowManagement => p.window_management(),
            Navigation => p.navigation(),
            Widgets => p.widgets(),
            Notes => p.notes(),
            Emoji => p.emoji(),
            Permissions => p.permissions(),
            Backup => p.backup(),
            FolderSync => p.folder_sync(),
            Extensions => p.extensions(),
            Ai => p.ai(),
            QuickActions => p.quick_actions(),
            Calendar => p.calendar(),
            Dictation => p.dictation(),
            About => p.about(),
            _ => {}
        }
        p.finish()
    }
    /// Lines like those of the pages, for another window.
    pub(crate) fn lines_of(&self, tab: SettingsTab, fill: impl FnOnce(&mut Page)) -> (Value, HashMap<String, Act>) {
        let mut p = Page { c: self, tab, groups: vec![] };
        fill(&mut p);
        p.finish()
    }
    fn settings_way(&self) -> Value {
        let s = &self.settings;
        let tile = |t: SettingsTab| json!({ "slug": t.slug(), "title": tr(t.title()), "symbol": t.symbol(), "tint": t.tint() });
        let found = |e: &settings_search::Entry| {
            json!({ "title": e.title(), "path": e.breadcrumb(), "tab": tile(e.tab), "section": e.section(), "name": e.title })
        };
        let results: Vec<Value> = self.settings_results().iter().map(found).collect();
        let sections = SETTINGS_SECTIONS.iter().filter(|s| s.1.iter().any(|t| self.has_page(*t))).map(|(title, tabs)| {
            json!({ "title": tr(title), "tabs": tabs.iter().filter(|t| self.has_page(**t)).map(|t| tile(*t)).collect::<Vec<_>>() })
        });
        let reveal = s.reveal.as_ref().map(|(id, e)| {
            json!({ "id": id, "section": e.section(), "row": matches!(e.target, Target::Row(_)).then_some(e.title) })
        });
        let tab = s.history.current();
        json!({
            "tab": tab.slug(), "title": tr(tab.title()), "back": s.history.can_go_back(), "forward": s.history.can_go_forward(),
            "query": s.query, "results": results, "sections": sections.collect::<Vec<_>>(), "reveal": reveal,
            "words": {
                "search": tr!("Search"), "results": tr!("Results"), "back": tr!("Back"), "forward": tr!("Forward"),
                "none": tr!("No Results for “%@”", s.query.trim()), "hint": tr!("Check the spelling or try a new search."),
                "record": tr!("Record Hotkey"), "waiting": tr!("Waiting for a shortcut…"), "clear": tr!("Clear shortcut"), "copyLink": tr!("Copy Deeplink"),
                "alias": tr!("Add Alias"), "clearAlias": tr!("Clear alias"), "clearSearch": tr!("Clear search"),
                "refused": tr!("Another app uses this shortcut."),
            },
        })
    }
    /// Sends the window whatever is no longer as it was told.
    pub(crate) fn sync_settings(&mut self) {
        if !self.settings.is_open {
            return;
        }
        let page = self.settings_page(self.settings.history.current()).0;
        let recorder = self.settings.recording.as_ref().filter(|r| !r.1.is_live()).map_or(Value::Null, |(action, capture)| {
            let s = capture.shown(&self.shortcuts.names);
            json!({ "action": action.key(), "caps": s.caps, "prefix": s.prefix, "label": s.label,
                    "example": s.is_example, "conflict": s.is_conflict })
        });
        // The page first, so a line is there before it is pointed out.
        for (n, (event, now)) in [("page", page), ("way", self.settings_way()), ("recorder", recorder), ("editor", self.editor_view())].into_iter().enumerate() {
            if self.settings.told[n] != now {
                self.cx.host.emit("settings", event, now.clone());
                self.settings.told[n] = now;
            }
        }
    }

    pub(crate) fn settings_intent(&mut self, command: &str, args: &Value) -> Option<Value> {
        let text = |key: &str| args[key].as_str().unwrap_or_default().to_owned();
        match command {
            "ready" => {
                self.settings.is_open = true;
                self.settings.told = Default::default();
                self.look_for_places();
                if self.settings.history.current() == SettingsTab::FolderSync {
                    self.refresh_sync();
                }
                if self.settings.history.current() == SettingsTab::Extensions {
                    self.look_after_extensions();
                }
                if self.settings.history.current() == SettingsTab::QuickActions {
                    self.prepare_quick_actions();
                }
                if self.settings.history.current() == SettingsTab::Dictation {
                    self.look_at_dictation();
                }
            }
            "closed" => {
                self.leave_extension_panel();
                self.leave_ai_panels();
                self.stop_recording();
                self.end_city_search();
                self.leave_backup();
                self.backup.report = None;
                self.widgets.undo = None;
                let history = History::new(self.settings.history.current());
                let recording = self.settings.recording.take();
                self.settings = Settings { recording, history, looked: self.settings.looked + 1, ..Settings::default() };
            }
            // Someone may have been in another window to add a folder or remove one.
            "focused" => {
                self.look_for_places();
                self.look_for_displays();
                if self.settings.history.current() == SettingsTab::Extensions && self.extensions_are_on() {
                    self.look_at_raycast();
                }
                if self.settings.history.current() == SettingsTab::Dictation {
                    self.look_at_dictation();
                }
            }
            "blurred" => self.stop_recording(),
            "select" => self.show_page(SettingsTab::from_slug(args["tab"].as_str()?).filter(|t| self.has_page(*t))?),
            "back" | "forward" => {
                let h = &mut self.settings.history;
                if command == "back" { h.go_back() } else { h.go_forward() }
                self.page_changed();
            }
            "search" => self.settings.query = text("text"),
            "filter" => self.settings.filter = text("text"),
            "result" => {
                let all = self.settings_results();
                let entry = *all.get(args["index"].as_u64()? as usize)?;
                self.show_page(entry.tab);
                self.light_up(Some(entry).filter(|e| e.target != Target::Page));
            }
            "act" => {
                // The page may have changed since the click; what is gone does nothing.
                let id = args["id"].as_str()?;
                let act = self.panel().1.remove(id);
                let act = act.or_else(|| self.settings_page(self.settings.history.current()).1.remove(id));
                if let Some(act) = act {
                    act(self, &args["value"]);
                }
            }
            "edit" => return self.edit(args),
            "apps" => return Some(self.app_options().into()),
            "record" => match args["action"].as_str() {
                Some(action) => self.start_recording(HotKeyAction::from_key(action)?),
                None => self.stop_recording(),
            },
            "copyLink" => {
                let link = self.link_of_action(&HotKeyAction::from_key(args["action"].as_str()?)?)?;
                self.copy_link(link);
            }
            "clearHotkey" => {
                self.stop_recording();
                self.set_hotkey(HotKeyAction::from_key(args["action"].as_str()?)?, None);
            }
            "key" => {
                let mut held = Modifiers::NONE;
                for (name, m) in [("ctrl", Modifiers::CTRL), ("alt", Modifiers::ALT), ("shift", Modifiers::SHIFT), ("win", Modifiers::WIN)] {
                    if args[name] == true {
                        held = held | m;
                    }
                }
                let key = args["key"].as_u64()? as u16;
                self.recorded(&|c, _| c.key(key, held));
            }
            "held" => {
                let held = serde_json::from_value::<Vec<ModifierKey>>(args["keys"].clone()).ok()?;
                self.recorded(&|c, now| c.modifiers(held.iter().copied().collect(), now));
            }
            _ => return None,
        }
        Some(Value::Null)
    }

    // ---- Recording a shortcut

    fn start_recording(&mut self, action: HotKeyAction) {
        self.settings.recording = Some((action, Capture::new(false)));
        self.pause_hotkeys(true);
    }
    /// The guide's: it goes on after each shortcut until it is stopped.
    pub(crate) fn listen_for(&mut self, action: HotKeyAction) {
        if self.listening().is_none() {
            self.settings.recording = Some((action, Capture::new(true)));
            self.pause_hotkeys(true);
        }
    }
    pub(crate) fn listening(&self) -> Option<&Capture> {
        self.settings.recording.as_ref().map(|r| &r.1).filter(|c| c.is_live())
    }
    pub(crate) fn stop_listening(&mut self) {
        if self.listening().is_some() {
            self.settings.recording = None;
            self.pause_hotkeys(false);
        }
    }
    fn stop_recording(&mut self) {
        if self.settings.recording.take_if(|r| !r.1.is_live()).is_some() {
            self.pause_hotkeys(false);
        }
    }
    /// Lets the recorder hear something, and does what comes of it.
    fn recorded(&mut self, hear: &dyn Fn(&mut Capture, f64) -> Captured) {
        let now = self.now();
        let Some((action, capture)) = self.settings.recording.as_mut() else { return };
        capture.tries = self.shortcuts.keys.get(action);
        let (action, heard) = (action.clone(), hear(capture, now));
        match heard {
            Captured::Nothing => {}
            Captured::Cancelled => self.stop_recording(),
            Captured::Cleared => {
                self.stop_recording();
                self.set_hotkey(action, None);
            }
            // Pressed once more, it is a try.
            Captured::Binding(binding) if self.listening().is_some() && self.shortcuts.keys.get(&action) == Some(binding) => {
                self.confirm_shortcut();
            }
            Captured::Binding(binding) => match self.hotkey_owner(binding, &action) {
                Some(owner) => {
                    if let Some((_, capture)) = self.settings.recording.as_mut() {
                        capture.refuse(binding, owner, now);
                    }
                }
                None => {
                    self.stop_recording();
                    self.set_hotkey(action, Some(binding));
                    if self.listening().is_some() {
                        self.look_for_owner();
                    }
                }
            },
        }
        if let Some(due) = self.settings.recording.as_ref().and_then(|r| r.1.deadline()) {
            self.later(Duration::from_secs_f64((due - now).max(0.0)), move |c| {
                // A later key set a later time, and comes with a wait of its own.
                if c.settings.recording.as_ref().is_some_and(|r| r.1.deadline() == Some(due)) {
                    c.recorded(&|capture, now| capture.tick(now.max(due)));
                }
            });
        }
    }

    // ---- Places that may be gone

    fn look_for_places(&mut self) {
        if self.settings.history.current() == SettingsTab::General {
            self.read_login();
            if self.settings.diagnostics.is_some() {
                self.look_for_conflicts();
            }
            return self.background(|p| p.input_layouts(), |c, all| c.settings.layouts = all);
        }
        if self.settings.history.current() == SettingsTab::Backup {
            return self.look_for_raycast();
        }
        if self.settings.history.current() == SettingsTab::Permissions {
            return self.look_at_access();
        }
        if self.settings.history.current() == SettingsTab::Ai {
            return self.prepare_models();
        }
        if self.settings.history.current() == SettingsTab::Calendar {
            self.reload_calendars();
            return self.background(|p| p.browsers(), |c, all| c.settings.calendar.browsers = all);
        }
        self.settings.looked += 1;
        let turn = self.settings.looked;
        let home = self.cx.platform.home_folder();
        let places: Vec<(String, String)> = match self.settings.history.current() {
            SettingsTab::Applications => {
                let all = self.search_scopes().into_iter();
                all.filter(|s| *s != ajar_core::launcher::scopes::START_MENU)
                    .map(|s| (ajar_core::launcher::scopes::expand(&s, &home), s))
                    .collect()
            }
            SettingsTab::FileSearch => {
                self.file_scopes().into_iter().map(|s| (ajar_core::files::expand(&s, &home), s)).collect()
            }
            _ => return,
        };
        self.background(
            move |_| places.into_iter().filter(|p| !std::path::Path::new(&p.0).exists()).map(|p| p.1).collect(),
            move |c, missing| {
                // A slow drive may answer an older question after a newer one.
                if c.settings.looked == turn {
                    c.settings.missing = missing;
                }
            },
        );
    }
}
