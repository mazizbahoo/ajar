//! Extensions at work: which are there, their rows in the launcher, and what starts and ends a command.

mod background;
mod calls;
mod install;
mod node;
mod pictures;
pub(crate) mod session;

pub use background::{TrayItem, TrayMenu};
pub(crate) use install::{Install, Panel};
use node::Node;
use session::Session;

use crate::dialog::{Dialog, Role as Verb, Tone};
use crate::strip::{Field, Strip};
use crate::{App, Core};
use ajar_core::extensions::library::{Library, SYMBOL};
use ajar_core::extensions::manifest::PreferenceKind;
use ajar_core::extensions::package;
use ajar_core::extensions::screen::Keys;
use ajar_core::extensions::source::{Given, RAYCAST_SCHEMES};
use ajar_core::extensions::storage::Storage;
use ajar_core::extensions::{CommandRef, Installed, Mode, Preference};
use ajar_core::launcher::{AppEntry, Kind, Visibility};
use ajar_core::palette::PaletteMode;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::{brand, tr};
use ajar_platform::process::{Talk, Voice};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

/// How long a command may go on after it closed the palette.
const LAST_WORDS: Duration = Duration::from_secs(60);
/// A run nobody sees must end by itself; one that doesn't is ended.
const LONGEST_QUIET: Duration = Duration::from_secs(120);
/// The version of `@raycast/api` whose behaviour the host has.
const API_VERSION: &str = "1.104.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// The user started it.
    Front,
    /// By its interval. It shows nothing.
    Quiet,
    /// For a menu of the notification area, which was opened or whose item was chosen.
    Tray,
}
pub(crate) struct ToastAction {
    pub title: String,
    pub keys: Option<Keys>,
    pub callback: u64,
}
pub(crate) struct Toast {
    pub run: u64,
    pub id: u64,
    pub style: String,
    pub title: String,
    pub message: Option<String>,
    pub actions: Vec<ToastAction>,
    /// Tells one showing from the next, for only the last one's time to run out.
    pub showing: u64,
    pub voice: Option<Voice>,
}
pub(crate) struct SignIn {
    pub state: String,
    pub run: u64,
    pub call: u64,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Logged {
    pub command: CommandRef,
    pub level: String,
    pub text: String,
}

pub struct Extensions {
    pub installed: BTreeMap<String, Installed>,
    pub(crate) library: Library,
    storage: Arc<Storage>,
    data: PathBuf,
    node: Node,
    pub(crate) front: Option<Session>,
    quiet: Vec<Session>,
    runs: u64,
    /// Counts what the user started, whether it runs yet or not.
    asked: u64,
    /// By itself or from its icon, and still waiting for Node.
    starting: HashSet<CommandRef>,
    pub(crate) sign_ins: Vec<SignIn>,
    /// On the readout by the taskbar, while its buttons can be pressed.
    toast: Option<Toast>,
    /// Counts what stood there.
    showing: u64,
    pub(crate) install: Install,
    pub(crate) log: VecDeque<Logged>,
    pictures: Arc<pictures::Pictures>,
    trays: Vec<TrayItem>,
    /// When the next run by itself was planned for.
    wake: Option<f64>,
}
impl Extensions {
    pub fn new(data: &Path) -> Self {
        let folder = data.join("extensions");
        Self {
            installed: BTreeMap::new(),
            storage: Arc::new(Storage::new(folder.join("storage.db"))),
            library: Library(folder),
            data: data.into(),
            node: Node::default(),
            front: None,
            quiet: vec![],
            runs: 0,
            asked: 0,
            starting: HashSet::new(),
            sign_ins: vec![],
            toast: None,
            showing: 0,
            install: Install::default(),
            log: VecDeque::new(),
            pictures: Arc::default(),
            trays: vec![],
            wake: None,
        }
    }
    pub fn get(&self, command: &CommandRef) -> Option<(&Installed, &ajar_core::extensions::Command)> {
        let i = self.installed.get(&command.extension)?;
        Some((i, i.manifest.command(&command.command)?))
    }
}

pub(crate) fn secret_name(id: &str, command: &str, preference: &str) -> String {
    format!("extension/{id}/preference/{command}/{preference}")
}
/// Stands in the file for a password, which is kept by Windows.
pub(crate) fn kept_apart() -> Value {
    json!({ "secret": true })
}

impl Core {
    pub(crate) fn extensions_are_on(&self) -> bool {
        self.defaults.bool(Key::ExtensionsEnabled)
    }
    pub(crate) fn extensions_setting_changed(&mut self, key: Key) {
        match key {
            Key::ExtensionsEnabled => {
                self.apply_extensions_enabled();
                self.borrow_raycast_links();
            }
            Key::ExtensionsShowInLauncher => self.publish_extensions(),
            _ => {}
        }
    }
    /// The switch in Settings, which asks first: this runs programs other people wrote.
    pub(crate) fn switch_extensions(&mut self, on: bool) {
        if !on {
            return self.set_setting(Key::ExtensionsEnabled, false.into());
        }
        let dialog = Dialog::confirm(tr!("Turn on extensions?"), tr!("Turn On"), Verb::Standard)
            .message(tr!("Extensions are programs written by other people. They run with your own permissions: they can read your files, use the network and see what they are given. Install only those you trust."))
            .symbol(SYMBOL, Tone::Neutral);
        self.confirm(dialog, |c| {
            c.set_setting(Key::ExtensionsEnabled, true.into());
            c.with_node(true, |_, _| {});
        });
    }
    pub(crate) fn apply_extensions_enabled(&mut self) {
        let on = self.extensions_are_on();
        if !on {
            let all: Vec<Session> = self.extensions.front.take().into_iter().chain(std::mem::take(&mut self.extensions.quiet)).collect();
            all.into_iter().for_each(|s| self.drop_session(s));
            self.extensions.sign_ins.clear();
            self.extensions.installed.clear();
            self.extensions.pictures.forget();
            self.palette.shows_extension_form = false;
            self.palette.remove_screen(PaletteMode::ExtensionCommand);
            self.publish_extensions();
            self.sync_trays();
        } else {
            let library = self.extensions.library.clone();
            self.background(move |_| library.scan(), |c, found| {
                if c.extensions_are_on() {
                    c.extensions.installed = found;
                    c.publish_extensions();
                    c.sync_trays();
                    c.schedule_extensions();
                }
            });
        }
    }
    /// Only the installed app answers links, and only while there is something to answer them with.
    pub(crate) fn borrow_raycast_links(&mut self) {
        let on = self.extensions_are_on();
        if !self.is_apart {
            self.background(move |p| RAYCAST_SCHEMES.map(|s| p.borrow_links(s, brand::NAME, on)), |_, _| {});
        }
    }
    pub(crate) fn publish_extensions(&mut self) {
        let lists = self.extensions_are_on() && self.defaults.bool(Key::ExtensionsShowInLauncher);
        let entries = self.extensions.installed.values().filter(|_| lists).flat_map(|i| i.manifest.commands.iter().map(|c| command_entry(i, &c.name)));
        let entries: Vec<AppEntry> = entries.flatten().collect();
        self.index.set(Kind::ExtensionCommand, entries);
    }
    pub(crate) fn extension_entry(&self, command: &CommandRef) -> Option<AppEntry> {
        command_entry(self.extensions.installed.get(&command.extension)?, &command.command)
    }
    pub(crate) fn extension_command_name(&self, command: &CommandRef) -> String {
        self.extensions.get(command).map_or_else(|| tr!("Extension Command"), |(_, c)| c.title.clone())
    }
    /// What the launcher shows on its row about running by itself.
    pub(crate) fn extension_badge(&self, e: &AppEntry) -> Option<&'static str> {
        let command = CommandRef::from_entry_id(&e.id)?;
        let i = self.extensions.installed.get(&command.extension)?;
        i.interval(&command.command)?;
        let failed = i.record.commands.get(&command.command).is_some_and(|r| r.refresh.error.is_some());
        Some(if failed { "exclamationmark.triangle.fill" } else { "circle.fill" })
    }
    /// The fields the launcher shows for a command that takes arguments.
    pub(crate) fn extension_strip(&self, e: &AppEntry) -> Option<Strip> {
        let (_, c) = self.extensions.get(&CommandRef::from_entry_id(&e.id)?)?;
        let field = |a: &ajar_core::extensions::Argument| Field {
            id: a.name.clone(),
            title: a.placeholder.clone(),
            options: a.options.iter().map(|(title, _)| title.clone()).collect(),
            is_optional: !a.is_required,
            is_secret: a.is_password,
        };
        let fields: Vec<Field> = c.arguments.iter().map(field).collect();
        (!fields.is_empty()).then(|| Strip { entry: e.id.clone(), icon: Some(e.icon.clone()), after_query: true, fields })
    }
    /// From the launcher, with what was typed in its fields.
    pub(crate) fn launch_extension(&mut self, command: &CommandRef) {
        let mut arguments = self.typed_arguments(&command.entry_id());
        if let Some((_, c)) = self.extensions.get(command) {
            for a in c.arguments.iter().filter(|a| !a.options.is_empty()) {
                // One chooses by the title; the extension gets the value.
                let value = arguments.get(&a.name).and_then(|t| a.options.iter().find(|(title, _)| title == t)).map(|(_, v)| v.clone());
                value.map(|v| arguments.insert(a.name.clone(), v));
            }
        }
        self.run_extension(command, Given { arguments, ..Given::default() });
    }
    /// A shortcut or a link. The palette opens on the row when an argument is missing.
    pub(crate) fn run_extension_from_outside(&mut self, command: &CommandRef, given: Given) {
        let missing = self.extensions.get(command).is_some_and(|(_, c)| {
            c.arguments.iter().any(|a| a.is_required && given.arguments.get(&a.name).is_none_or(String::is_empty))
        });
        if !missing {
            return self.run_extension(command, given);
        }
        let name = self.extension_command_name(command);
        self.show_palette(PaletteMode::Launcher, false, Some(&name));
        let entry = command.entry_id();
        self.palette.argument_entry = Some(entry.clone());
        for (field, value) in given.arguments {
            self.palette.arguments.insert((entry.clone(), field), value);
        }
        self.palette.pending_argument_entry = Some(entry);
    }

    // ---- Running one

    pub(super) fn start_extension(&mut self, command: &CommandRef, given: Given, role: Role, choice: Option<Value>) {
        if !self.extensions_are_on() {
            return;
        }
        let Some((i, c)) = self.extensions.get(command) else {
            if role == Role::Front {
                self.report(&tr!("This extension is no longer installed."));
            }
            return;
        };
        if self.extensions.install.is_busy(&command.extension) || self.extensions.starting.contains(command) {
            if role == Role::Front && self.extensions.install.is_busy(&command.extension) {
                self.report(&tr!("This extension is being installed. Try again when that is done."));
            }
            return;
        }
        let missing: Vec<String> = i.manifest.missing(c, &i.values).into_iter().map(|p| p.title.clone()).collect();
        if !missing.is_empty() {
            let title = c.title.clone();
            return match role {
                Role::Front => self.ask_for_preferences(command, title, missing),
                _ => self.extension_did_not_start(command, tr!("Set up first: %@", missing.join(", "))),
            };
        }
        let command = command.clone();
        if role == Role::Front {
            self.extensions.asked += 1;
        } else {
            self.extensions.starting.insert(command.clone());
        }
        let was = self.extensions.asked;
        self.with_node(role == Role::Front, move |c, node| {
            if role != Role::Front {
                c.extensions.starting.remove(&command);
            }
            match node {
                // Something else was started while Node was looked for.
                Some(_) if role == Role::Front && c.extensions.asked != was => {}
                Some(node) => c.spawn_extension(node, command, given, role, choice),
                None if role != Role::Front => c.extension_did_not_start(&command, tr!("Node.js is missing.")),
                None => {}
            }
        });
    }
    fn extension_did_not_start(&mut self, command: &CommandRef, why: String) {
        let now = self.now();
        if let Some(i) = self.extensions.installed.get_mut(&command.extension) {
            i.command_record(&command.command).refresh.finished(now, Some(why));
        }
        self.keep_record(&command.extension);
        self.publish_extensions();
        self.schedule_extensions();
    }
    fn ask_for_preferences(&mut self, command: &CommandRef, title: String, missing: Vec<String>) {
        let dialog = Dialog::confirm(tr!("Set up “%@” first", title), tr!("Configure Extension"), Verb::Standard)
            .message(tr!("It needs: %@", missing.join(", ")))
            .symbol("slider.horizontal.3", Tone::Neutral);
        let id = command.extension.clone();
        self.confirm(dialog, move |c| c.configure_extension(&id));
    }
    fn spawn_extension(&mut self, node: PathBuf, command: CommandRef, given: Given, role: Role, choice: Option<Value>) {
        let look = self.look();
        let app_scale = self.scale();
        let develops = self.defaults.bool(Key::ExtensionDeveloperMode);
        let Some((i, c)) = self.extensions.get(&command) else { return };
        let (mode, title) = (c.mode, c.title.clone());
        let record = i.record.commands.get(&command.command).cloned().unwrap_or_default();
        // Every argument is there, empty where nothing was typed: extensions count on it.
        let mut arguments: BTreeMap<String, String> = c.arguments.iter().map(|a| (a.name.clone(), String::new())).collect();
        arguments.extend(given.arguments.clone());
        let (support, cache) = (i.folder.join("support"), i.folder.join("cache"));
        let Some(file) = package::built(&i.package(), &command.command) else {
            return self.report(&tr!("“%@” is damaged. Install its extension again.", title));
        };
        let mut launch = json!({
            "file": file, "mode": mode.raw(), "name": command.command, "extension": i.manifest.name, "title": title,
            "owner": i.manifest.owner, "assets": i.assets(), "support": support, "cache": cache, "version": API_VERSION,
            "dark": look.dark, "large": app_scale > 1.0, "development": develops,
            "type": if role != Role::Front || given.in_background { "background" } else { "userInitiated" },
            "preferences": i.manifest.values(c, &i.values), "arguments": arguments, "stored": record.stored,
        });
        for (name, value) in [("context", given.context), ("fallbackText", given.fallback_text.map(Value::from)), ("draft", record.draft), ("choice", choice)] {
            if let Some(value) = value {
                launch[name] = value;
            }
        }
        let secrets = secrets(i, c);

        self.extensions.runs += 1;
        let run = self.extensions.runs;
        let mut session = Session::new(run, command.clone(), mode, role, title);
        session.is_by_hand = role == Role::Front && !given.in_background;
        if role == Role::Front {
            // One at a time: whatever was there goes.
            if let Some(old) = self.extensions.front.replace(session) {
                self.drop_session(old);
            }
            self.learn_extension_run(&command);
            if mode != Mode::View {
                self.hide_palette(true);
            } else {
                if self.palette.is_visible() && self.palette.mode() == PaletteMode::ExtensionCommand {
                    self.palette.replace(PaletteMode::ExtensionCommand);
                } else {
                    self.show_palette(PaletteMode::ExtensionCommand, false, None);
                }
            }
        } else {
            self.extensions.quiet.push(session);
            self.later(LONGEST_QUIET, move |c| c.extension_ended(run, Some((tr!("It took too long."), String::new()))));
        }
        let heard = Listener { run, extension: command.extension, storage: self.extensions.storage.clone(), app: self.cx.app.clone() };
        let data = self.extensions.data.clone();
        self.background(
            move |p| {
                for folder in [&support, &cache] {
                    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
                }
                for (name, secret) in secrets {
                    launch["preferences"][name] = p.secret(&secret).unwrap_or_default().into();
                }
                let host = host_file(&data).map_err(|e| e.to_string())?;
                let talk = Talk::start(&node, &[host.as_os_str()], &support, move |line, voice| heard.line(line, voice)).map_err(|e| e.to_string())?;
                talk.say(json!({ "method": "start", "params": launch }).to_string());
                Ok(talk)
            },
            move |c, talk: Result<Talk, String>| match talk {
                Ok(talk) => {
                    // It may have come to its end already.
                    if let Some(s) = c.session(run).filter(|s| !s.has_ended) {
                        s.talk = Some(talk);
                    }
                }
                Err(e) => c.extension_ended(run, Some((e, String::new()))),
            },
        );
    }
    /// Running it once by hand is what lets a command run by itself, or a menu stand by the clock.
    fn learn_extension_run(&mut self, command: &CommandRef) {
        let Some(i) = self.extensions.installed.get_mut(&command.extension) else { return };
        let Some(c) = i.manifest.command(&command.command) else { return };
        let (mode, has_interval) = (c.mode, c.interval.is_some());
        if mode == Mode::View || mode == Mode::NoView && !has_interval {
            return;
        }
        let record = i.command_record(&command.command);
        record.refresh.ran_by_hand();
        record.is_in_tray |= mode == Mode::MenuBar;
        self.keep_record(&command.extension);
        self.sync_trays();
    }

    // ---- What is remembered

    pub(crate) fn keep_record(&self, id: &str) {
        let Some(i) = self.extensions.installed.get(id) else { return };
        self.keep_extension_file(id, "record.json", serde_json::to_string(&i.record).unwrap_or_default());
    }
    fn keep_extension_file(&self, id: &str, name: &str, text: String) {
        if let Some(app) = self.cx.app.upgrade() {
            app.saver.put(&format!("extensions/{id}/{name}"), text);
        }
    }
    /// An answer to one of its preferences. None goes back to what the extension came with.
    pub(crate) fn set_extension_preference(&mut self, id: &str, command: &str, p: &Preference, value: Option<Value>) {
        let Some(i) = self.extensions.installed.get_mut(id) else { return };
        let mut value = value.filter(|v| !v.is_null() && *v != "");
        if p.kind == PreferenceKind::Password {
            let name = secret_name(id, command, &p.name);
            let secret = value.as_ref().and_then(Value::as_str).map(str::to_owned);
            if value.is_some() {
                value = Some(kept_apart());
                i.record.secrets.insert(name.clone());
            }
            self.act(move |p| p.set_secret(&name, secret.as_deref()));
        }
        let Some(i) = self.extensions.installed.get_mut(id) else { return };
        i.values.set(command, &p.name, value);
        self.keep_extension_file(id, "preferences.json", self.extensions.installed[id].values.to_json());
        self.keep_record(id);
    }
    pub(crate) fn note_extension_log(&mut self, command: &CommandRef, level: &str, text: &str) {
        if !self.defaults.bool(Key::ExtensionDeveloperMode) {
            return;
        }
        let log = &mut self.extensions.log;
        log.push_back(Logged { command: command.clone(), level: level.into(), text: text.into() });
        let over = log.len().saturating_sub(500);
        log.drain(..over);
    }

    // ---- In the launcher's menu

    pub(crate) fn extension_menu_items(&self, e: &AppEntry) -> Vec<crate::menu::MenuItem> {
        use crate::menu::MenuItem;
        let Some(command) = CommandRef::from_entry_id(&e.id) else { return vec![] };
        let Some((i, c)) = self.extensions.get(&command) else { return vec![] };
        let mut items = vec![];
        if c.interval.is_some() {
            let on = i.interval(&c.name).is_some();
            let of = command.clone();
            let (title, symbol) = match on {
                true => (tr!("Disable Background Refresh"), "pause.circle"),
                false => (tr!("Enable Background Refresh"), "arrow.triangle.2.circlepath"),
            };
            items.push(MenuItem::new(title, symbol, move |c| c.set_extension_refresh(&of, !on)).section());
            let of = command.clone();
            items.push(MenuItem::new(tr!("Refresh Now"), "arrow.clockwise", move |c| c.refresh_extension(&of)));
        }
        let id = command.extension.clone();
        items.push(MenuItem::new(tr!("Configure Extension"), "slider.horizontal.3", move |c| c.configure_extension(&id)).section());
        let id = command.extension.clone();
        items.push(MenuItem::new(tr!("Uninstall Extension"), "trash", move |c| c.ask_to_uninstall_extension(&id)).destructive());
        items
    }
    pub fn configure_extension(&mut self, id: &str) {
        self.open_settings(Some(SettingsTab::Extensions.slug()));
        self.show_extension_panel(Panel::One(id.into()));
    }

    // ---- Taking one away

    pub(crate) fn ask_to_uninstall_extension(&mut self, id: &str) {
        let Some(i) = self.extensions.installed.get(id) else { return };
        let dialog = Dialog::confirm(tr!("Uninstall %@?", i.manifest.title), tr!("Uninstall"), Verb::Destructive)
            .message(tr!("The extension, its data, its settings and its shortcuts are deleted."))
            .symbol("trash", Tone::Danger);
        let id = id.to_owned();
        self.confirm(dialog, move |c| c.uninstall_extension(&id));
    }
    pub(crate) fn uninstall_extension(&mut self, id: &str) {
        if self.extensions.install.is_busy(id) {
            return self.report(&tr!("This extension is being installed. Try again when that is done."));
        }
        self.stop_extension(id);
        let Some(i) = self.extensions.installed.remove(id) else { return };
        self.forget_entries(i.refs().map(|r| r.entry_id()).collect());
        self.extensions.pictures.forget();
        self.publish_extensions();
        self.sync_trays();
        if self.extensions.install.panel == Some(Panel::One(id.into())) {
            (self.extensions.install.panel, self.extensions.install.draft) = (None, Default::default());
        }
        let (library, storage, now) = (self.extensions.library.clone(), self.extensions.storage.clone(), self.now());
        if let Some(app) = self.cx.app.upgrade() {
            app.saver.forget(&format!("extensions/{id}/"));
        }
        let (id, title) = (id.to_owned(), i.manifest.title.clone());
        self.background(
            move |p| {
                for name in &i.record.secrets {
                    let _ = p.set_secret(name, None);
                }
                let _ = storage.clear(&id);
                library.remove(&id, now)
            },
            move |c, done| match done {
                Ok(()) => c.hud("success", &tr!("Uninstalled %@", title)),
                Err(_) => c.report(&tr!("%@ couldn’t be uninstalled.", title)),
            },
        );
    }
    /// Ends all it runs, before its files change.
    pub(crate) fn stop_extension(&mut self, id: &str) {
        let (of, others) = std::mem::take(&mut self.extensions.quiet).into_iter().partition(|s| s.command.extension == id);
        self.extensions.quiet = others;
        Vec::into_iter(of).for_each(|s| self.drop_session(s));
        if let Some(s) = self.extensions.front.take_if(|s| s.command.extension == id) {
            self.drop_session(s);
            self.palette.shows_extension_form = false;
            self.palette.remove_screen(PaletteMode::ExtensionCommand);
        }
    }
    pub(crate) fn allows_extension(&self, command: &CommandRef, visible: &Visibility) -> bool {
        self.extensions_are_on() && visible.is_kind_enabled(Kind::ExtensionCommand) && self.extensions.get(command).is_some()
    }
}

/// The names of the passwords this command reads, with where each is kept.
fn secrets(i: &Installed, c: &ajar_core::extensions::Command) -> Vec<(String, String)> {
    let of = |scope: &str, all: &[Preference]| -> Vec<(String, String)> {
        let kept = all.iter().filter(|p| i.values.own(scope, &p.name) == Some(&kept_apart()));
        kept.map(|p| (p.name.clone(), secret_name(i.id(), scope, &p.name))).collect()
    };
    [of("", &i.manifest.preferences), of(&c.name, &c.preferences)].concat()
}
fn command_entry(i: &Installed, name: &str) -> Option<AppEntry> {
    let (c, record) = i.command(name)?;
    let mut e = AppEntry::new(CommandRef::new(i.id(), name).entry_id(), &*c.title, Kind::ExtensionCommand, i.icon(name));
    e.settings_owner = Some(SettingsTab::Extensions);
    e.subtitle = record.refresh.subtitle.or_else(|| c.subtitle.clone()).or_else(|| Some(i.manifest.title.clone()));
    e.keywords = c.keywords.iter().cloned().chain([i.manifest.title.clone(), i.manifest.name.clone()]).collect();
    e.installed_at = Some(i.record.installed).filter(|t| *t > 0.0);
    e.build_search_profile();
    Some(e)
}
/// The host as a file Node can read, written once for each version of it.
fn host_file(data: &Path) -> std::io::Result<PathBuf> {
    let made = ajar_extension::HOST;
    let to = data.join("extensions").join("host.cjs");
    if std::fs::read(&to).ok().as_deref() != Some(made.as_bytes()) {
        crate::store::replace(&to, made.as_bytes())?;
    }
    Ok(to)
}

/// Hears a command's program, on a thread of its own.
struct Listener {
    run: u64,
    extension: String,
    storage: Arc<Storage>,
    app: Weak<App>,
}
impl Listener {
    fn line(&self, line: Option<String>, voice: &Voice) {
        let run = self.run;
        let Some(app) = self.app.upgrade() else { return };
        let Some(line) = line else {
            return app.with(|c| c.extension_ended(run, Some((tr!("The command ended unexpectedly."), String::new()))));
        };
        let Ok(mut said) = serde_json::from_str::<Map<String, Value>>(&line) else { return };
        let method = said.get("method").and_then(Value::as_str).unwrap_or_default().to_owned();
        let params = said.remove("params").unwrap_or_default();
        let id = said.get("id").and_then(Value::as_u64);
        // What it stored is read here, for nothing else has to wait then.
        if let (Some(id), Some(what)) = (id, method.strip_prefix("storage.")) {
            let answer = self.stored(what, &params);
            return voice.say(calls::reply(id, answer));
        }
        app.with(|c| {
            if let Some(s) = c.session(run) {
                s.voice.get_or_insert_with(|| voice.clone());
            }
            match id {
                Some(id) => c.extension_asked(run, id, &method, params),
                None => c.extension_said(run, &method, params),
            }
        });
    }
    fn stored(&self, what: &str, params: &Value) -> Result<Value, String> {
        let (of, key) = (&self.extension, params["key"].as_str().unwrap_or_default());
        Ok(match what {
            "all" => Value::Object(self.storage.all(of)?),
            "get" => self.storage.get(of, key)?.unwrap_or_default(),
            "set" => json!(self.storage.set(of, key, &params["value"])?),
            "remove" => json!(self.storage.remove(of, key)?),
            "clear" => json!(self.storage.clear(of)?),
            _ => return Err(format!("{what}?")),
        })
    }
}
