//! Reads the file's keys out of the stores and writes them back.

use super::launcher::{from_json, to_json, Record};
use super::{windows, Decoded, FileKey, Issue, Rule};
use crate::hotkeys::{HotKeyAction, HotKeyBinding, HotKeySpelling, HotKeys, KeyNames};
use crate::launcher::stores::{Aliases, Visibility};
use crate::launcher::{CommandId, Kind, SystemAction, WindowCommand};
use crate::settings::{Defaults, SettingsTab};
use crate::window_management::layouts::LayoutStore;
use crate::window_management::rooms::RoomStore;
use crate::window_management::sizes::SizeStore;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use uuid::Uuid;

/// Everything the file mirrors.
pub struct Stores<'a> {
    pub defaults: &'a mut Defaults,
    pub keys: &'a mut HotKeys,
    pub names: &'a KeyNames,
    pub sizes: &'a mut SizeStore,
    pub layouts: &'a mut LayoutStore,
    pub rooms: &'a mut RoomStore,
    /// The apps and pages of Windows' settings the last scan found.
    pub installed: &'a BTreeSet<(Kind, String)>,
}

/// Waiting records outlive the app, so writing the file again never drops another computer's apps.
const WAITING: &str = "launcherWaitingRecords";

#[derive(Debug, Default)]
struct Bundle {
    /// Named by the file and there when it was read.
    applied: BTreeSet<String>,
    /// Named by the file, for something that isn't installed here.
    waiting: BTreeMap<String, Record>,
}
/// A shortcut the file moves. It is set once all keys were read, so a chord on its way never meets itself.
#[derive(Debug)]
struct Change {
    key: FileKey,
    action: HotKeyAction,
    binding: HotKeyBinding,
    previous: Option<HotKeyBinding>,
    label: String,
    text: String,
}
/// What is remembered from one reading of the file to the next.
#[derive(Debug, Default)]
pub struct Held {
    apps: Bundle,
    panes: Bundle,
    changes: Vec<Change>,
}
impl Held {
    pub fn load(d: &Defaults) -> Self {
        let read = |key: FileKey| Bundle {
            waiting: d.raw(WAITING).and_then(|v| serde_json::from_value(v.get(key.path())?.clone()).ok()).unwrap_or_default(),
            ..Bundle::default()
        };
        Self { apps: read(FileKey::Applications), panes: read(FileKey::SystemSettings), changes: vec![] }
    }
    fn of(&self, kind: Kind) -> &Bundle {
        if kind == Kind::Application { &self.apps } else { &self.panes }
    }
    fn of_mut(&mut self, kind: Kind) -> &mut Bundle {
        if kind == Kind::Application { &mut self.apps } else { &mut self.panes }
    }
    fn save(&self, d: &mut Defaults) {
        let all = [(FileKey::Applications, &self.apps), (FileKey::SystemSettings, &self.panes)];
        let all: BTreeMap<&str, _> = all.into_iter().filter(|b| !b.1.waiting.is_empty()).map(|(k, b)| (k.path(), &b.waiting)).collect();
        d.set_raw(WAITING, if all.is_empty() { Value::Null } else { json!(all) });
    }
}

struct Item {
    name: String,
    preference: String,
    action: Option<HotKeyAction>,
}
/// What a record is, so a message about one is a whole sentence.
#[derive(Clone, Copy)]
enum Noun { App, Pane, SystemAction, Command }
impl Noun {
    fn label(self, name: &str) -> String {
        match self {
            Self::App => tr!("app “%@”", name),
            Self::Pane => tr!("settings pane “%@”", name),
            Self::SystemAction => tr!("system action “%@”", name),
            Self::Command => tr!("command “%@”", name),
        }
    }
    fn unknown(self, name: &str) -> String {
        match self {
            Self::App => tr!("no app in this section is called “%@”", name),
            Self::Pane => tr!("no settings pane in this section is called “%@”", name),
            Self::SystemAction => tr!("no system action in this section is called “%@”", name),
            Self::Command => tr!("no command in this section is called “%@”", name),
        }
    }
}

impl Stores<'_> {
    fn spelling(&self) -> HotKeySpelling {
        HotKeySpelling::new(self.names)
    }
    fn shortcut(&self, action: &HotKeyAction, spelling: &HotKeySpelling) -> Option<String> {
        self.keys.get(action).map(|b| spelling.text(b))
    }
    fn alias(&self, key: &str) -> Option<&str> {
        Aliases::get(self.defaults, key)
    }

    // ---- Out

    pub fn read_all(&self, held: &Held) -> BTreeMap<FileKey, Value> {
        FileKey::ALL.iter().map(|k| (*k, self.read(*k, held))).collect()
    }
    pub fn read(&self, key: FileKey, held: &Held) -> Value {
        let spelling = self.spelling();
        let records = |all: &[(Uuid, String, HotKeyAction)], one: &dyn Fn(usize, Option<&str>, Option<&str>) -> Value| {
            let each = all.iter().enumerate();
            each.map(|(i, (_, entry, action))| one(i, self.shortcut(action, &spelling).as_deref(), self.alias(entry))).collect()
        };
        match key.rule() {
            Rule::Shortcut(_) => key.rule().action().and_then(|a| self.shortcut(&a, &spelling)).into(),
            Rule::Category(kind) => Visibility::load(self.defaults).is_kind_enabled(kind).into(),
            Rule::Apps => self.read_bundles(Kind::Application, held),
            Rule::Panes => self.read_bundles(Kind::SystemSettings, held),
            Rule::SystemActions => to_json(self.customized(&system_actions(), &spelling)),
            Rule::Commands(owner) => to_json(self.customized(&commands(owner), &spelling)),
            Rule::WindowShortcuts => {
                let one = |c: &WindowCommand| Some((*c, self.shortcut(&HotKeyAction::WindowCommand(*c), &spelling)?));
                windows::command_shortcuts_json(&WindowCommand::ALL.iter().filter_map(one).collect())
            }
            Rule::WindowAliases => {
                let one = |c: &WindowCommand| Some((*c, self.alias(&c.entry_id())?.to_owned()));
                windows::command_aliases_json(&WindowCommand::ALL.iter().filter_map(one).collect())
            }
            Rule::WindowSizes => records(&self.size_ids(), &|i, s, a| windows::size_json(&self.sizes.all()[i], s, a)),
            Rule::WindowLayouts => records(&self.layout_ids(), &|i, s, a| windows::layout_json(&self.layouts.all()[i], s, a)),
            Rule::WindowRooms => records(&self.room_ids(), &|i, s, a| windows::room_json(&self.rooms.all()[i], s, a)),
            rule => rule.read(self.defaults),
        }
    }
    fn size_ids(&self) -> Vec<(Uuid, String, HotKeyAction)> {
        self.sizes.all().iter().map(|s| (s.id, s.entry_id(), HotKeyAction::CustomWindowSize(s.id))).collect()
    }
    fn layout_ids(&self) -> Vec<(Uuid, String, HotKeyAction)> {
        self.layouts.all().iter().map(|l| (l.id, l.entry_id(), HotKeyAction::WindowLayout(l.id))).collect()
    }
    fn room_ids(&self) -> Vec<(Uuid, String, HotKeyAction)> {
        self.rooms.all().iter().map(|r| (r.id, r.entry_id(), HotKeyAction::WindowRoom(r.id))).collect()
    }
    fn record(&self, item: &Item, visible: &Visibility, spelling: &HotKeySpelling) -> Record {
        Record {
            shortcut: item.action.as_ref().and_then(|a| self.shortcut(a, spelling)),
            alias: self.alias(&item.preference).map(str::to_owned),
            show_in_launcher: visible.is_item_visible(&item.preference),
        }
    }
    /// The ones with something set.
    fn customized(&self, items: &[Item], spelling: &HotKeySpelling) -> Vec<(String, Record)> {
        let visible = Visibility::load(self.defaults);
        let all = items.iter().map(|i| (i.name.clone(), self.record(i, &visible, spelling)));
        all.filter(|(_, r)| !r.is_empty()).collect()
    }
    /// What Settings lists, and a bound app that isn't in its list, which keeps its shortcut.
    fn known(&self, kind: Kind) -> BTreeSet<String> {
        let bound = self.keys.all().filter_map(|(a, _)| match a {
            HotKeyAction::App(id) if kind == Kind::Application => Some(id.clone()),
            HotKeyAction::SettingsPane(id) if kind == Kind::SystemSettings => Some(id.clone()),
            _ => None,
        });
        bound.chain(self.installed.iter().filter(|i| i.0 == kind).map(|i| i.1.clone())).collect()
    }
    fn read_bundles(&self, kind: Kind, held: &Held) -> Value {
        let bundle = held.of(kind);
        let known = self.known(kind);
        let items: Vec<Item> = known.union(&bundle.applied).map(|id| bundle_item(id, kind)).collect();
        // The live one wins over one that waits, and the names come out sorted.
        let mut all = bundle.waiting.clone();
        all.extend(self.customized(&items, &self.spelling()));
        to_json(all)
    }

    // ---- In

    /// Everything but the single settings, which go through the app: `Rule::accept`.
    pub fn write(&mut self, key: FileKey, value: &Value, held: &mut Held) -> Vec<Issue> {
        let refused = vec![Issue::InvalidValue(key)];
        match key.rule() {
            Rule::Shortcut(_) => {
                let (Some(action), true) = (key.rule().action(), value.is_null() || value.is_string()) else { return refused };
                let text = value.as_str().map(str::to_owned);
                let name = if key == FileKey::DictationShortcut { tr!("Dictation") } else { tr!("App Launcher") };
                self.bind(key, vec![(action, text, name)], held)
            }
            Rule::Category(kind) => {
                let Some(on) = value.as_bool() else { return refused };
                Visibility::set_kind_enabled(self.defaults, kind, on);
                vec![]
            }
            Rule::Apps => self.write_bundles(key, Kind::Application, value, held).unwrap_or(refused),
            Rule::Panes => self.write_bundles(key, Kind::SystemSettings, value, held).unwrap_or(refused),
            Rule::SystemActions => self.write_items(key, &system_actions(), Noun::SystemAction, value, held).unwrap_or(refused),
            Rule::Commands(owner) => self.write_items(key, &commands(owner), Noun::Command, value, held).unwrap_or(refused),
            Rule::WindowShortcuts => {
                let Some((texts, problems)) = windows::command_shortcuts(value) else { return refused };
                let wanted = texts.into_iter().map(|(c, t)| (HotKeyAction::WindowCommand(c), t, format!("“{}”", c.raw()))).collect();
                let mut issues = entries(key, problems);
                issues.extend(self.bind(key, wanted, held));
                issues
            }
            Rule::WindowAliases => {
                let Some((texts, problems)) = windows::command_aliases(value) else { return refused };
                for (command, alias) in texts {
                    Aliases::set(self.defaults, &command.entry_id(), &alias.unwrap_or_default());
                }
                entries(key, problems)
            }
            Rule::WindowSizes => {
                let Some(read) = windows::sizes(value) else { return refused };
                let before = self.size_ids();
                let kept = self.sizes.replace(self.defaults, &read.records);
                let skipped = |n: usize| tr!("%@ custom sizes were skipped: a name is empty or used twice", n.to_string());
                let names = self.sizes.all().iter().map(|s| tr!("custom size “%@”", s.name)).collect();
                self.follow(key, read, kept, &skipped, before, (self.size_ids(), names), held)
            }
            Rule::WindowLayouts => {
                let Some(read) = windows::layouts(value) else { return refused };
                let before = self.layout_ids();
                let kept = self.layouts.replace(self.defaults, &read.records);
                let skipped = |n: usize| tr!("%@ layouts were skipped: a name is empty or used twice, or it has no apps", n.to_string());
                let names = self.layouts.all().iter().map(|l| tr!("layout “%@”", l.name)).collect();
                self.follow(key, read, kept, &skipped, before, (self.layout_ids(), names), held)
            }
            Rule::WindowRooms => {
                let Some(read) = windows::rooms(value) else { return refused };
                let learned: HashMap<Uuid, _> = self.rooms.all().iter().map(|r| (r.id, r.clone())).collect();
                let rooms: Vec<_> = read
                    .records
                    .iter()
                    .map(|r| learned.get(&r.id).map_or_else(|| r.clone(), |was| r.clone().keeping_runtime(was)))
                    .collect();
                let before = self.room_ids();
                let kept = self.rooms.replace(self.defaults, &rooms);
                let skipped = |n: usize| tr!("%@ rooms were skipped: a name is empty or used twice, or it has no windows", n.to_string());
                let names = self.rooms.all().iter().map(|r| tr!("room “%@”", r.name)).collect();
                self.follow(key, read, kept, &skipped, before, (self.room_ids(), names), held)
            }
            _ => refused,
        }
    }
    /// One that is gone takes its shortcut and alias along; the others take what the file sets.
    #[allow(clippy::too_many_arguments)]
    fn follow<T>(
        &mut self,
        key: FileKey,
        read: Decoded<T>,
        kept: usize,
        skipped: &dyn Fn(usize) -> String,
        before: Vec<(Uuid, String, HotKeyAction)>,
        (now, names): (Vec<(Uuid, String, HotKeyAction)>, Vec<String>),
        held: &mut Held,
    ) -> Vec<Issue> {
        let mut issues = entries(key, read.problems);
        if read.records.len() > kept {
            issues.push(Issue::InvalidEntry(key, skipped(read.records.len() - kept)));
        }
        for (id, entry, action) in before {
            if !now.iter().any(|n| n.0 == id) {
                self.keys.set(self.defaults, action, None);
                Aliases::set(self.defaults, &entry, "");
            }
        }
        let mut wanted = vec![];
        for ((id, entry, action), name) in now.into_iter().zip(names) {
            if let Some(alias) = read.aliases.get(&id) {
                Aliases::set(self.defaults, &entry, alias.as_deref().unwrap_or_default());
            }
            if let Some(text) = read.shortcuts.get(&id) {
                wanted.push((action, text.clone(), name));
            }
        }
        issues.extend(self.bind(key, wanted, held));
        issues
    }
    fn write_items(&mut self, key: FileKey, items: &[Item], noun: Noun, value: &Value, held: &mut Held) -> Option<Vec<Issue>> {
        let (spelling, visible) = (self.spelling(), Visibility::load(self.defaults));
        let named = |name: &str| items.iter().find(|i| i.name == name);
        let (records, problems) =
            from_json(value, |name| named(name).map(|i| self.record(i, &visible, &spelling)).unwrap_or_default())?;
        let mut issues = entries(key, problems);
        let unknown = records.keys().filter(|name| named(name).is_none());
        issues.extend(unknown.map(|name| Issue::InvalidEntry(key, noun.unknown(name))));
        issues.extend(self.apply(key, &records, items, noun, held));
        Some(issues)
    }
    fn write_bundles(&mut self, key: FileKey, kind: Kind, value: &Value, held: &mut Held) -> Option<Vec<Issue>> {
        let (spelling, visible) = (self.spelling(), Visibility::load(self.defaults));
        let was = held.of(kind);
        let current = |name: &str| was.waiting.get(name).cloned().unwrap_or_else(|| self.record(&bundle_item(name, kind), &visible, &spelling));
        let (records, problems) = from_json(value, current)?;
        let known: BTreeSet<String> = self.known(kind).union(&was.applied).cloned().collect();
        let (present, waiting): (BTreeMap<_, _>, BTreeMap<_, _>) = records.into_iter().partition(|(name, _)| known.contains(name));
        *held.of_mut(kind) = Bundle { applied: present.keys().cloned().collect(), waiting };
        held.save(self.defaults);
        let items: Vec<Item> = known.iter().map(|id| bundle_item(id, kind)).collect();
        // One with something set that the file leaves out is cleared as well.
        let live = self.customized(&items, &spelling).into_iter().map(|r| r.0).chain(present.keys().cloned());
        let items: Vec<Item> = live.collect::<BTreeSet<_>>().iter().map(|id| bundle_item(id, kind)).collect();
        let mut issues = entries(key, problems);
        issues.extend(self.apply(key, &present, &items, noun_of(kind), held));
        Some(issues)
    }
    /// After a scan: what waited for an app that is there now.
    pub fn apply_installed(&mut self, held: &mut Held) -> Vec<Issue> {
        let mut issues = vec![];
        for (key, kind) in [(FileKey::Applications, Kind::Application), (FileKey::SystemSettings, Kind::SystemSettings)] {
            if held.of(kind).waiting.is_empty() {
                continue;
            }
            let known = self.known(kind);
            let bundle = held.of_mut(kind);
            let (ready, waiting) = std::mem::take(&mut bundle.waiting).into_iter().partition::<BTreeMap<_, _>, _>(|r| known.contains(&r.0));
            bundle.waiting = waiting;
            if ready.is_empty() {
                continue;
            }
            bundle.applied.extend(ready.keys().cloned());
            held.save(self.defaults);
            let items: Vec<Item> = ready.keys().map(|id| bundle_item(id, kind)).collect();
            issues.extend(self.apply(key, &ready, &items, noun_of(kind), held));
        }
        issues
    }
    /// An item without a record gets the empty one, so a line taken out of the file clears its row.
    fn apply(&mut self, key: FileKey, records: &BTreeMap<String, Record>, items: &[Item], noun: Noun, held: &mut Held) -> Vec<Issue> {
        let (mut issues, mut wanted) = (vec![], vec![]);
        for item in items {
            let record = records.get(&item.name).cloned().unwrap_or_default();
            Aliases::set(self.defaults, &item.preference, record.alias.as_deref().unwrap_or_default());
            Visibility::set_item_visible(self.defaults, &item.preference, record.show_in_launcher);
            let label = noun.label(&item.name);
            match &item.action {
                Some(action) => wanted.push((action.clone(), record.shortcut, label)),
                None if record.shortcut.is_some() => issues.push(Issue::InvalidEntry(key, tr!("%@ can't have a shortcut", label))),
                None => {}
            }
        }
        issues.extend(self.bind(key, wanted, held));
        issues
    }

    // ---- Shortcuts

    /// Clears what changes now; `commit` sets it.
    fn bind(&mut self, key: FileKey, wanted: Vec<(HotKeyAction, Option<String>, String)>, held: &mut Held) -> Vec<Issue> {
        let spelling = self.spelling();
        let mut issues = vec![];
        for (action, text, label) in wanted {
            let previous = self.keys.get(&action);
            let binding = match &text {
                None => None,
                Some(text) => match spelling.binding(text) {
                    Some(binding) => Some(binding),
                    None => {
                        issues.push(Issue::InvalidEntry(key, tr!("%@: “%@” isn't a shortcut %@ can bind", label, text, crate::brand::NAME)));
                        continue;
                    }
                },
            };
            if binding == previous {
                continue;
            }
            if previous.is_some() {
                self.keys.set(self.defaults, action.clone(), None);
            }
            if let (Some(binding), Some(text)) = (binding, text) {
                held.changes.push(Change { key, action, binding, previous, label, text });
            }
        }
        issues
    }
    /// One another action has is told, and the old shortcut comes back.
    pub fn commit(&mut self, held: &mut Held) -> Vec<Clash> {
        let mut clashes = vec![];
        for change in std::mem::take(&mut held.changes) {
            let Some(owner) = self.keys.owner(change.binding, &change.action).cloned() else {
                self.keys.set(self.defaults, change.action, Some(change.binding));
                continue;
            };
            let back = change.previous.filter(|b| self.keys.owner(*b, &change.action).is_none());
            if back.is_some() {
                self.keys.set(self.defaults, change.action, back);
            }
            clashes.push(Clash { key: change.key, label: change.label, text: change.text, owner });
        }
        clashes
    }
}

/// A shortcut the file asks for and something else has.
#[derive(Debug)]
pub struct Clash {
    key: FileKey,
    label: String,
    text: String,
    pub owner: HotKeyAction,
}
impl Clash {
    pub fn issue(&self, owner: &str) -> Issue {
        Issue::InvalidEntry(self.key, tr!("%@: “%@” already runs %@", self.label, self.text, owner))
    }
}

fn entries(key: FileKey, problems: Vec<String>) -> Vec<Issue> {
    problems.into_iter().map(|p| Issue::InvalidEntry(key, p)).collect()
}
fn noun_of(kind: Kind) -> Noun {
    if kind == Kind::Application { Noun::App } else { Noun::Pane }
}
fn bundle_item(id: &str, kind: Kind) -> Item {
    let action = if kind == Kind::Application { HotKeyAction::App(id.into()) } else { HotKeyAction::SettingsPane(id.into()) };
    Item { name: id.into(), preference: id.into(), action: Some(action) }
}
fn system_actions() -> Vec<Item> {
    let one = |a: SystemAction| Item { name: a.raw().into(), preference: a.entry_id(), action: Some(HotKeyAction::SystemAction(a)) };
    SystemAction::offered().map(one).collect()
}
/// The built-in commands one page lists; none is the Commands page's own.
fn commands(owner: Option<SettingsTab>) -> Vec<Item> {
    let mine = CommandId::ALL.iter().copied().filter(|c| c.owner() == owner && !c.is_query_driven());
    mine.map(|c| Item {
        name: c.raw().split_once(':').map_or("", |p| p.1).into(),
        preference: c.raw().into(),
        action: HotKeyAction::command(c),
    })
    .collect()
}
