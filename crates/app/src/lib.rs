//! Ajar's state and behaviour. One `Core` behind one lock; the shells only pass events in and views out.

pub mod ai;
mod backup;
pub mod calculator;
pub mod calendar;
mod camera;
mod chat_window;
pub mod dictation;
pub mod clipboard;
pub mod custom_commands;
pub mod emoji;
pub mod deep_links;
pub mod dialog;
pub mod extensions;
pub mod files;
pub mod flyout;
pub mod hotkeys;
pub mod mcp;
pub mod media;
pub mod menu;
pub mod menu_search;
pub mod onboarding;
pub mod notes;
mod palette;
pub mod pictures;
pub mod preview;
pub mod quick_actions;
pub mod quicklinks;
pub mod screens;
pub mod settings;
mod settings_file;
pub mod snippets;
mod store;
pub mod strip;
mod sync;
pub mod system_actions;
pub mod uninstall;
pub mod updates;
pub mod view;
pub mod window_layouts;
pub mod window_management;
pub mod window_rooms;
pub mod window_switcher;
pub mod widgets;

pub use palette::{KeyPress, OpenMenu, PLACEHOLDERS};
pub use store::DataDir;

use crate::dialog::{Button, Dialog, Role, Tone};
use ajar_core::custom_commands::{store::CommandStore, CustomCommand};
use ajar_core::hotkeys::{HotKeyAction, KeyNames};
use ajar_core::launcher::ranking::LauncherRankingStore;
use ajar_core::launcher::*;
use ajar_core::palette::placement::Point;
use ajar_core::palette::{PaletteMode, PaletteState};
use ajar_core::quick_actions::{Action, BuiltIn};
use ajar_core::quicklinks::Quicklink;
use ajar_core::settings::{Defaults, Key};
use ajar_core::snippets::Stored;
use ajar_core::tr;
use ajar_core::window_management::layouts::{LayoutStore, WindowLayout};
use ajar_core::window_management::rooms::{Room, RoomStore};
use ajar_core::window_management::sizes::{CustomWindowSize, SizeStore};
use ajar_platform::{AppInfo, Appearance, Error, FrontApp, Platform, QuitMode};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

/// The windows' side of the app: what only the shell that owns them can do.
pub trait Host: Send + Sync + 'static {
    fn emit(&self, window: &str, event: &str, payload: Value);
    fn show_palette(&self, frame: PaletteFrame);
    fn hide_palette(&self, restore_focus: bool);
    /// The palette is up and its size changed.
    fn resize_palette(&self, frame: PaletteFrame);
    /// Opens one of the ordinary windows, or brings it to the front.
    fn open_window(&self, window: Window);
    /// The guide's opening. False if there is none here, and the window just opens.
    fn introduce(&self, _: Intro) -> bool {
        false
    }
    fn close_window(&self, name: &str);
    /// Whether the keyboard is in this window.
    fn has_focus(&self, _: &str) -> bool {
        false
    }
    /// The look moved: backdrops and the tray icon follow it.
    fn look_changed(&self, look: &view::Look, appearance: &Appearance);
    /// Shows our icon in the notification area, or takes it away.
    fn show_tray(&self, on: bool);
    /// The same for the icon of the notes.
    fn show_notes_tray(&self, on: bool);
    /// The ring that fills as an AI plan is used, or nothing to take it away.
    fn show_usage_tray(&self, gauge: Option<ai::gauge::Gauge>);
    /// The calendar's own icon, or none.
    fn show_calendar_tray(&self, icon: Option<calendar::icon::TrayIcon>);
    /// The icons of extension commands there, all of them each time.
    fn show_command_trays(&self, items: Vec<extensions::TrayItem>);
    /// Gives the note's window the height of its text, or its own where there is none, but never less than `room`.
    fn fit_notes(&self, height: Option<f64>, room: f64);
    /// Moves it to the top right corner of its display.
    fn corner_notes(&self);
    /// Whether Settings takes every key for itself now, Windows' own of its windows too.
    fn records_keys(&self, _: bool) {}
    /// Hands `what` to the pointer, whose button is down on the palette. Afterwards `Core::drag_ended` hears.
    fn drag(&self, what: Drag);
    /// Windows' own window for sending a file to someone.
    fn share(&self, path: String);
    fn quit(&self);
    /// Quits and starts again.
    fn relaunch(&self);
}

/// A window with a frame of its own: `settings`, `output`, `onboarding`.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub name: &'static str,
    pub title: String,
    /// What it opens on, such as a page of the settings.
    pub arg: Option<String>,
    /// Its first size, and the smallest it can be made.
    pub size: (f64, f64),
    pub is_resizable: bool,
    /// Where it was left: x, y, width and height in the screen's own pixels.
    pub frame: Option<[f64; 4]>,
}

/// The opening of the first run, step by step.
#[derive(Debug, Clone, PartialEq)]
pub enum Intro {
    /// Makes the guide's window and keeps it out of sight.
    Prepare(Window),
    /// Covers its display and lands the logo here, in the guide's own measure.
    Play { x: f64, y: f64 },
    /// Shows the guide under the cover, which opens around the logo.
    Reveal,
    End,
}

/// What a row carries when it is dragged into another app.
#[derive(Debug, Clone, PartialEq)]
pub enum Drag {
    /// By its address in the Start menu's list. Windows makes a shortcut where it lands.
    App(String),
    File(String),
    /// A browser takes the address, a text field the text.
    Link {
        url: String,
        text: String,
    },
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaletteFrame {
    pub width: f64,
    pub height: f64,
    /// The full panel's height, which placement measures with whatever is showing.
    pub expanded_height: f64,
    pub on_cursor_screen: bool,
    pub presentation: ajar_core::palette::Presentation,
    /// Buttons beside the compact bar.
    pub beads: usize,
    pub scale: f64,
    /// Where it was dropped, by display name.
    pub positions: Value,
    /// The displays where it was dropped in the middle, which is found again for whatever size it has.
    pub centered_on: Value,
}
impl PaletteFrame {
    pub fn is_centered_on(&self, display: &str) -> bool {
        self.centered_on.as_array().is_some_and(|a| a.iter().any(|d| d == display))
    }
    /// Kept against its display: right of its left edge, down from its top.
    pub fn dropped_at(&self, display: &str) -> Option<Point> {
        let p = self.positions.get(display)?;
        Some(Point {
            x: p.get(0)?.as_f64()?,
            y: p.get(1)?.as_f64()?,
        })
    }
}

#[derive(Clone)]
pub struct Ctx {
    pub platform: Arc<dyn Platform>,
    pub host: Arc<dyn Host>,
    app: Weak<App>,
}

pub struct Core {
    pub cx: Ctx,
    /// Where everything is kept.
    data: std::path::PathBuf,
    is_apart: bool,
    pub defaults: Defaults,
    /// How often the start at login was changed here, and how many of the changes Windows has yet to make.
    login_changes: (u32, u32),
    pub ranking: LauncherRankingStore,
    pub index: AppIndex,
    pub palette: PaletteState,
    pub appearance: Appearance,
    pub shortcuts: hotkeys::Shortcuts,
    pub running: HashSet<String>,
    pub calc: calculator::Calculator,
    pub clip: clipboard::Clipboard,
    pub dictionary: screens::dictionary::Dictionary,
    pub emoji: emoji::Emoji,
    pub files: files::Files,
    pub previews: preview::Previews,
    pub snippets: snippets::Snippets,
    pub quicklinks: quicklinks::Quicklinks,
    pub commands: custom_commands::CustomCommands,
    pub windows: window_management::Windows,
    pub rooms: window_rooms::Rooms,
    pub switcher: window_switcher::Switcher,
    pub menus: menu_search::MenuSearch,
    pub uninstall: uninstall::Uninstall,
    settings: settings::Settings,
    onboarding: onboarding::Onboarding,
    notes: notes::Notes,
    widgets: widgets::Widgets,
    links: deep_links::Links,
    pub(crate) extensions: extensions::Extensions,
    mirror: settings_file::Mirror,
    pub(crate) sync: sync::Sync,
    pub(crate) backup: backup::Backup,
    pub ai: ai::state::Ai,
    usage: ai::usage::Usage,
    calendar: calendar::Meetings,
    camera: camera::Camera,
    dictation: dictation::Dictation,
    updates: updates::Updates,
    flyout: flyout::Flyout,
    pub quick: quick_actions::QuickActions,
    pub mcp: mcp::Mcp,
    /// The app behind the palette, where a paste goes.
    pub target: Option<FrontApp>,
    /// The palette lent its focus to that app and takes it back in a moment.
    holding: bool,
    /// Lent to a window of Windows' own: the next loss of focus is not a click away.
    lent: bool,
    /// A microphone is being switched; asking again meanwhile does nothing.
    switching_microphone: bool,
    /// One change of the volume after the other, counted.
    sound: Arc<Mutex<u64>>,
    /// The latest of them that was shown.
    sound_shown: u64,
    dialog: Option<dialog::Dialog>,
    dialog_id: u64,
    ids: u64,
    pub launcher_cache: screens::launcher::Cache,
    pub(crate) ui: palette::Ui,
    scanning: bool,
    /// The scopes changed during a scan.
    scan_again: bool,
    version: String,
}

/// Where the windows were left.
const FRAMES: &str = "windowFrames";
const PREFERENCES: &str = "preferences.json";
const RANKING: &str = "ranking.json";
const CALCULATIONS: &str = "calculator-history.json";
const RATES: &str = "currency-rates.json";
const FREQUENT_EMOJI: &str = "emoji-frequency.json";
const PINNED_EMOJI: &str = "emoji-pinned.json";

pub struct App {
    core: Mutex<Core>,
    data: DataDir,
    saver: store::Saver,
}

impl App {
    pub fn new(
        platform: Arc<dyn Platform>,
        host: Arc<dyn Host>,
        data: DataDir,
        version: &str,
    ) -> Arc<Self> {
        let now = platform.now();
        let mut defaults = Defaults::from_json(&data.read(PREFERENCES));
        let region = platform.region();
        let language = ajar_core::l10n::chosen(defaults.opt_str(Key::Language), &region.languages);
        ajar_core::l10n::set_language(language);
        // The first start settles it: later changes of the computer's language leave ours alone.
        if defaults.opt_str(Key::Language).is_none() {
            defaults.set(Key::Language, language);
        }
        let names = KeyNames { characters: platform.key_characters(), hyper: None };
        let shortcuts = hotkeys::Shortcuts::load(&mut defaults, names);
        let ranking = LauncherRankingStore::from_json(&data.read(RANKING), now);
        let appearance = platform.appearance();
        let calc = calculator::Calculator::new(
            &data.read(RATES),
            &data.read(CALCULATIONS),
            region,
            // Clocks are the region's, words the interface's.
            Some(language).filter(|l| *l != "en").and_then(|l| platform.date_style(l)).unwrap_or_default(),
        );
        let dictation_platform = platform.clone();
        let app = Arc::new_cyclic(|weak| App {
            core: Mutex::new(Core {
                cx: Ctx {
                    platform,
                    host,
                    app: weak.clone(),
                },
                data: data.path().into(),
                is_apart: data.is_apart,
                mirror: settings_file::Mirror::new(&defaults),
                backup: Default::default(),
                extensions: extensions::Extensions::new(data.path()),
                sync: Default::default(),
                ai: ai::state::Ai::new(data.path(), now),
                usage: Default::default(),
                calendar: Default::default(),
                camera: Default::default(),
                dictation: dictation::Dictation::new(data.path().into(), data.cache().into(), dictation_platform),
                updates: updates::Updates::new(&data, version),
                flyout: Default::default(),
                quick: quick_actions::QuickActions::new(data.path()),
                mcp: Default::default(),
                defaults,
                login_changes: (0, 0),
                ranking,
                index: AppIndex::default(),
                palette: PaletteState::default(),
                appearance,
                shortcuts,
                running: HashSet::new(),
                calc,
                clip: clipboard::Clipboard::new(&data),
                dictionary: Default::default(),
                emoji: emoji::Emoji::new(&data.read(FREQUENT_EMOJI), &data.read(PINNED_EMOJI)),
                files: files::Files::new(data.path()),
                previews: Default::default(),
                snippets: Default::default(),
                quicklinks: Default::default(),
                commands: Default::default(),
                windows: Default::default(),
                rooms: window_rooms::Rooms::new(data.path()),
                switcher: Default::default(),
                menus: Default::default(),
                uninstall: Default::default(),
                settings: Default::default(),
                onboarding: Default::default(),
                notes: Default::default(),
                widgets: Default::default(),
                links: Default::default(),
                target: None,
                holding: false,
                lent: false,
                switching_microphone: false,
                sound: Default::default(),
                sound_shown: 0,
                dialog: None,
                dialog_id: 0,
                ids: 0,
                launcher_cache: Default::default(),
                ui: Default::default(),
                scanning: false,
                scan_again: false,
                version: version.into(),
            }),
            saver: store::Saver::start(data.clone()),
            data,
        });
        app.with(|c| {
            c.palette.prepare(PaletteMode::Launcher);
            c.publish_builtin();
            c.index.set(Kind::SystemAction, SystemAction::offered().map(AppEntry::system_action).collect());
            c.apply_clipboard_enabled();
            c.apply_emoji_enabled();
            c.apply_files_policy();
            c.apply_files_enabled();
            c.apply_snippets_enabled();
            c.apply_quicklinks_enabled();
            c.commands.store = CommandStore::load(&mut c.defaults);
            c.apply_custom_commands_enabled();
            c.windows.sizes = SizeStore::load(&mut c.defaults);
            c.windows.layouts = LayoutStore::load(&mut c.defaults);
            if c.extensions_are_on() {
                c.apply_extensions_enabled();
                c.borrow_raycast_links();
            }
            c.load_ai();
            c.load_mcp();
            c.apply_ai_enabled();
            c.load_quick_actions();
            c.apply_mcp();
            c.publish_window_commands();
            c.publish_window_layouts();
            c.rooms.store = RoomStore::load(&mut c.defaults);
            c.publish_rooms();
            c.recover_parked_windows();
            c.background(|p| p.leave_fullscreens(), |_, ()| {});
            c.refresh_apps();
            c.reload_calendars();
            c.load_dictation();
            c.activate_hotkeys();
        });
        app
    }

    fn lock(&self) -> MutexGuard<'_, Core> {
        // A panic mid-change is a bug worth surviving: the state is still the user's.
        self.core.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `f` on the state, then saves and redraws whatever it changed.
    pub fn with<R>(&self, f: impl FnOnce(&mut Core) -> R) -> R {
        let mut c = self.lock();
        let before = c.files();
        let look = c.look();
        let result = f(&mut c);
        c.sync_dictation();
        c.sync_hotkeys();
        c.sync_palette();
        c.sync_settings();
        c.sync_onboarding();
        c.sync_notes();
        c.sync_chat_window();
        c.sync_flyout();
        c.sync_quick_action();
        c.sync_camera();
        c.sync_settings_file();
        c.sync_changes();
        for (now, was) in c.files().into_iter().zip(before) {
            if now != was {
                self.saver.put(now.0, c.file(now.0));
            }
        }
        let now = c.look();
        if now != look {
            c.publish_look();
        }
        result
    }

    /// Only looks: nothing is saved or drawn after it.
    pub(crate) fn with_state<R>(&self, f: impl FnOnce(&Core) -> R) -> R {
        f(&self.lock())
    }

    /// Writes everything still waiting, before the process goes.
    pub fn flush(&self) {
        self.save_last_note();
        self.with(Core::flush_settings_file);
        self.saver.flush();
    }
    pub fn data(&self) -> &DataDir {
        &self.data
    }

    /// One intent from a window. Views travel back as events, never as this call's answer.
    pub fn handle(&self, window: &str, command: &str, args: Value) -> Result<Value, String> {
        self.with(|c| c.handle(window, command, args))
            .map_err(|e| e.0)
    }

    pub fn platform(&self) -> Arc<dyn Platform> {
        self.lock().cx.platform.clone()
    }
    /// The PNG behind an icon key, or behind an entry of the clipboard history.
    pub fn picture(&self, key: &str, pixels: u32) -> Option<Vec<u8>> {
        if let Some(look) = key.strip_prefix("look:") {
            return self.look_picture(look, pixels);
        }
        if let Some(id) = key.strip_prefix("widget-art:") {
            return self.lock().widgets.art(id);
        }
        if let Some(picture) = self.extension_picture(key, pixels) {
            return picture;
        }
        if let Some(at) = key.strip_prefix("chat:") {
            return self.with(|c| c.chat_picture(at, pixels));
        }
        let Some(id) = key.strip_prefix("clip:") else {
            return self.platform().icon(key, pixels);
        };
        let item = self.lock().clip.store.item(id)?;
        match (&item.image_path, item.file_path()) {
            (Some(blob), _) => pictures::small(std::path::Path::new(blob), pixels),
            (_, Some(path)) => self.platform().thumbnail(path, pixels),
            _ => None,
        }
    }
    /// The film or sound a history entry points at. Nothing else on the disk is ever served.
    pub fn media(&self, id: &str) -> Option<String> {
        if let Some(look) = id.strip_prefix("look-") {
            return self.look_media(look);
        }
        let item = self.lock().clip.store.item(id)?;
        item.file_path()
            .filter(|p| ajar_core::clipboard::can_play(p))
            .map(str::to_owned)
    }

    pub fn toggle_palette(&self) {
        self.with(|c| c.toggle_palette(None));
    }
    pub fn show_launcher(&self) {
        self.with(|c| {
            if !c.focus_onboarding() {
                c.show_launcher();
            }
        });
    }
    /// We were started, by Windows itself or by a person.
    pub fn start(&self, in_background: bool) {
        self.with(|c| c.start(in_background));
    }
    pub fn appearance_changed(&self) {
        self.with(|c| {
            c.appearance = c.cx.platform.appearance();
            c.publish_look();
        });
    }
}

impl Core {
    pub(crate) fn show_launcher(&mut self) {
        self.show_palette(PaletteMode::Launcher, true, None);
    }
    pub fn now(&self) -> f64 {
        self.cx.platform.now()
    }
    pub fn version(&self) -> &str {
        &self.version
    }

    /// Everything kept in a file, with a number that moves when it changes.
    fn files(&self) -> [(&'static str, u64); 6] {
        [
            (PREFERENCES, self.defaults.revision),
            (RANKING, self.ranking.revision),
            (CALCULATIONS, self.calc.history.revision),
            (RATES, self.calc.rates.revision),
            (FREQUENT_EMOJI, self.emoji.frequent.revision),
            (PINNED_EMOJI, self.emoji.pinned.revision),
        ]
    }
    fn file(&self, name: &str) -> String {
        match name {
            PREFERENCES => self.defaults.to_json(),
            RANKING => self.ranking.to_json(),
            CALCULATIONS => self.calc.history.to_json(),
            FREQUENT_EMOJI => self.emoji.frequent.to_json(),
            PINNED_EMOJI => self.emoji.pinned.to_json(),
            _ => self.calc.rates.to_json(),
        }
    }
    /// An id no other record on this computer has.
    pub fn new_id(&mut self) -> String {
        self.ids += 1;
        format!("{:x}-{:x}", (self.now() * 1000.0) as u64, self.ids)
    }

    pub fn later(&self, wait: std::time::Duration, then: impl FnOnce(&mut Core) + Send + 'static) {
        self.background(move |_| std::thread::sleep(wait), |c, ()| then(c));
    }
    /// Runs `work` off the lock and hands its answer back under it.
    pub fn background<R: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Platform) -> R + Send + 'static,
        then: impl FnOnce(&mut Core, R) + Send + 'static,
    ) {
        let cx = self.cx.clone();
        std::thread::spawn(move || {
            let result = work(&*cx.platform);
            if let Some(app) = cx.app.upgrade() {
                app.with(|c| then(c, result));
            }
        });
    }
    /// Runs one platform call off the lock, telling the user when it fails.
    pub fn act(&self, work: impl FnOnce(&dyn Platform) -> Result<(), Error> + Send + 'static) {
        self.background(work, |c, r| {
            if let Err(e) = r {
                c.report(&e.0);
            }
        });
    }
    /// One sentence the user must not miss.
    pub fn report(&mut self, message: &str) {
        self.hud("danger", message);
    }
    /// A readout by the taskbar. Tones: `success`, `danger`, `neutral`, or `progress`, which stays.
    pub fn hud(&self, tone: &str, message: &str) {
        self.cx
            .host
            .emit("hud", "hud", json!({ "tone": tone, "message": message }));
    }

    // ---- The index

    fn publish_builtin(&mut self) {
        let commands = CommandId::ALL
            .iter()
            .copied()
            .filter(|c| self.offers(*c) && self.lists(*c))
            .map(AppEntry::command);
        let (commands, quick): (Vec<_>, Vec<_>) = commands.partition(|e| e.kind == Kind::Command);
        self.index.set(Kind::Command, commands);
        self.index.set(Kind::QuickAction, quick.into_iter().chain(self.own_quick_actions()).collect());
    }

    /// Whether a command has something to run: its feature is built and switched on.
    pub fn offers(&self, command: CommandId) -> bool {
        match command {
            CommandId::Settings
            | CommandId::About
            | CommandId::Quit
            | CommandId::ManageWidgets
            | CommandId::ExportSettings
            | CommandId::ImportSettings
            | CommandId::ImportFromRaycast
            | CommandId::CalculatorHistory => true,
            CommandId::ClipboardHistory | CommandId::PasteSequentially => {
                self.defaults.bool(Key::ClipboardEnabled)
            }
            CommandId::SearchEmoji => self.defaults.bool(Key::EmojiEnabled),
            CommandId::SwitchWindows | CommandId::SwitchWindowsBackwards | CommandId::SearchMenuItems => self.defaults.bool(Key::NavigationEnabled),
            CommandId::SearchFiles => self.defaults.bool(Key::FileSearchEnabled),
            CommandId::SearchSnippets | CommandId::CreateSnippet => self.defaults.bool(Key::SnippetsEnabled),
            CommandId::CreateQuicklink
            | CommandId::SearchQuicklinks
            | CommandId::ImportQuicklinks
            | CommandId::ExportQuicklinks => self.defaults.bool(Key::QuicklinksEnabled),
            CommandId::CreateCustomCommand | CommandId::SearchCustomCommands => {
                self.defaults.bool(Key::CustomCommandsEnabled)
            }
            CommandId::CreateWindowLayout | CommandId::CaptureWindowLayout => {
                self.defaults.bool(Key::WindowManagementEnabled)
            }
            CommandId::SwitchRoom | CommandId::CreateRoom | CommandId::SwitchToPreviousRoom | CommandId::TidyCurrentRoom => {
                self.defaults.bool(Key::WindowManagementEnabled)
            }
            CommandId::ShowNotes | CommandId::CreateNote | CommandId::SearchNotes => self.defaults.bool(Key::NotesEnabled),
            CommandId::QuickAI | CommandId::AiChat => self.defaults.bool(Key::AiEnabled),
            CommandId::FixGrammar | CommandId::Rewrite | CommandId::Translate | CommandId::Summarize => self.defaults.bool(Key::QuickActionsEnabled),
            CommandId::JoinNextMeeting | CommandId::MySchedule | CommandId::CreateEvent | CommandId::CopyMeetingLink | CommandId::OpenInCalendar => {
                self.calendar_is_on()
            }
            // Needs no library: it runs what is typed.
            CommandId::RunShellCommand | CommandId::Define | CommandId::OpenCamera => true,
            CommandId::CheckForUpdates => self.updates.updates_itself(),
            _ => false,
        }
    }

    /// Whether the launcher shows it; a shortcut still runs one it doesn't.
    fn lists(&self, command: CommandId) -> bool {
        match command {
            CommandId::SearchSnippets | CommandId::CreateSnippet => self.defaults.bool(Key::SnippetsShowInLauncher),
            CommandId::CreateQuicklink
            | CommandId::SearchQuicklinks
            | CommandId::ImportQuicklinks
            | CommandId::ExportQuicklinks => self.defaults.bool(Key::QuicklinksShowInLauncher),
            CommandId::CreateCustomCommand | CommandId::SearchCustomCommands => {
                self.defaults.bool(Key::CustomCommandsShowInLauncher)
            }
            CommandId::CreateWindowLayout | CommandId::CaptureWindowLayout => {
                self.defaults.bool(Key::WindowLayoutsShowInLauncher)
            }
            CommandId::SwitchRoom | CommandId::CreateRoom | CommandId::SwitchToPreviousRoom | CommandId::TidyCurrentRoom => {
                self.defaults.bool(Key::WindowRoomsShowInLauncher)
            }
            _ => true,
        }
    }

    pub fn refresh_apps(&mut self) {
        if std::mem::replace(&mut self.scanning, true) {
            // The scan under way may have missed what this one was asked for.
            self.scan_again = true;
            return;
        }
        self.scan_again = false;
        let scopes = self.search_scopes();
        self.background(
            move |p| (p.apps(&scopes), p.settings_pages(), p.running()),
            |c, (apps, pages, running)| {
                c.scanning = false;
                c.running = running;
                c.index.set(Kind::Application, app_entries(apps));
                c.index.set(
                    Kind::SystemSettings,
                    pages.into_iter().map(settings_entry).collect(),
                );
                c.forget_removed_apps();
                c.settings_file_scanned();
                c.sync_scanned();
                if c.scan_again {
                    c.refresh_apps();
                }
            },
        );
    }

    pub fn search_scopes(&self) -> Vec<String> {
        if self.defaults.get(Key::SearchScopes).is_array() {
            self.defaults.list(Key::SearchScopes)
        } else {
            scopes::defaults()
        }
    }

    pub fn is_running(&self, e: &AppEntry) -> bool {
        e.bundle_id
            .as_ref()
            .is_some_and(|id| self.running.contains(id))
    }
    pub fn hotkey_caps(&self, e: &AppEntry) -> Option<Vec<String>> {
        HotKeyAction::from_entry(e).and_then(|a| self.shortcuts.caps(&a))
    }
    pub fn caps_of(&self, entry_id: &str) -> Option<Vec<String>> {
        HotKeyAction::from_entry_id(entry_id).and_then(|a| self.shortcuts.caps(&a))
    }
    pub fn fallbacks(&self, query: &str) -> Vec<(Fallback, AppEntry)> {
        if query.trim().is_empty() {
            return vec![];
        }
        let off = Fallback::disabled(&self.defaults);
        let on = self.offered_fallbacks().into_iter().filter(|f| !off.contains(&f.id()));
        on.filter_map(|f| self.fallback_entry(&f).map(|e| (f, e))).collect()
    }

    // ---- Doing things

    pub fn launch(&mut self, e: &AppEntry) {
        self.learn(e);
        self.palette.launching_entry = Some(e.id.clone());
        if e.id == CommandId::OpenInBrowser.raw() {
            self.hide_palette(false);
            let target = e.target.clone();
            self.act(move |p| p.open_with(&target, None, false));
        } else if let Some(command) = CommandId::from_raw(&e.id) {
            self.run_command(command);
        } else if let Some(action) = SystemAction::from_entry_id(&e.id) {
            self.run_system_action(action);
        } else if let Some(command) = WindowCommand::from_entry_id(&e.id) {
            self.run_window_command(command);
        } else if let Some(id) = CustomWindowSize::id_of(&e.id) {
            self.run_window_size(id);
        } else if let Some(id) = WindowLayout::id_of(&e.id) {
            self.run_window_layout(id);
        } else if let Some(id) = Room::id_of(&e.id) {
            self.enter_room(id);
        } else if let Some(id) = Stored::from_entry_id(&e.id) {
            self.expand_from_palette(id);
        } else if let Some(id) = Quicklink::id_of(&e.id) {
            // Before the palette goes: one that has to ask first stays up.
            self.open_quicklink(id, false, self.typed_arguments(&e.id));
        } else if e.kind == Kind::Meeting {
            if let Some(meeting) = self.meeting_of_entry(&e.id).cloned() {
                self.join(&meeting, false);
            }
        } else if let Some(id) = ajar_core::quick_actions::Custom::id_of(&e.id) {
            self.run_own_action(id);
        } else if let Some(id) = CustomCommand::id_of(&e.id) {
            self.run_custom_command(id, self.typed_arguments(&e.id));
        } else if let Some(command) = ajar_core::extensions::CommandRef::from_entry_id(&e.id) {
            self.launch_extension(&command);
        } else if matches!(e.kind, Kind::Application | Kind::SystemSettings) {
            // The opened app takes the focus itself.
            self.hide_palette(false);
            let target = e.target.clone();
            let identity = e.bundle_id.clone().filter(|_| e.kind == Kind::Application);
            self.act(move |p| match identity {
                Some(identity) => p.show_app(&identity, &target),
                None => p.open(&target),
            });
        }
        self.palette.launching_entry = None;
    }
    /// Remembered before the launch, so the next search already knows; a category word teaches nothing.
    fn learn(&mut self, e: &AppEntry) {
        if e.is_query_driven() || e.kind == Kind::Meeting {
            return;
        }
        let query = self.palette.query().to_owned();
        let named = Kind::matching(&ajar_core::launcher::order::CategoryQuery::new(&query)).contains(&e.kind);
        let now = self.now();
        self.ranking
            .visit(e.preference_key(), (!named).then_some(query.as_str()), now);
    }
    pub fn run_command(&mut self, command: CommandId) {
        match command {
            CommandId::Settings => self.open_settings(None),
            CommandId::About => self.open_settings(Some("about")),
            CommandId::CheckForUpdates => self.check_for_updates(),
            CommandId::Quit => self.quit(),
            CommandId::ManageWidgets => self.open_settings(Some("widgets")),
            CommandId::CalculatorHistory => {
                self.toggle_palette(Some(PaletteMode::CalculatorHistory))
            }
            CommandId::ClipboardHistory => self.toggle_palette(Some(PaletteMode::Clipboard)),
            CommandId::PasteSequentially => self.paste_sequentially(),
            CommandId::SearchEmoji => self.toggle_palette(Some(PaletteMode::Emoji)),
            CommandId::SearchFiles => self.toggle_palette(Some(PaletteMode::FileSearch)),
            CommandId::SearchSnippets => self.toggle_palette(Some(PaletteMode::Snippets)),
            CommandId::Define => self.toggle_palette(Some(PaletteMode::Dictionary)),
            CommandId::CreateSnippet => self.create_snippet_from_selection(),
            CommandId::ShowNotes => self.toggle_notes(),
            CommandId::CreateNote => self.create_note(""),
            CommandId::SearchNotes => self.search_notes(),
            CommandId::SearchQuicklinks => self.toggle_palette(Some(PaletteMode::Quicklinks)),
            CommandId::CreateQuicklink => self.edit_quicklink(None),
            CommandId::ImportQuicklinks => self.import_quicklinks(),
            CommandId::ExportQuicklinks => self.export_quicklinks(),
            CommandId::ExportSettings => self.export_backup(),
            CommandId::ImportSettings => self.import_backup(),
            CommandId::ImportFromRaycast => self.open_settings(Some("backup")),
            CommandId::SearchCustomCommands => self.toggle_palette(Some(PaletteMode::CustomCommands)),
            CommandId::CreateCustomCommand => self.edit_custom_command(None),
            CommandId::CreateWindowLayout => self.edit_window_layout(None),
            CommandId::CaptureWindowLayout => self.capture_window_layout(),
            CommandId::SwitchRoom => self.show_rooms(),
            CommandId::SearchMenuItems => self.search_menus(),
            CommandId::SwitchWindows => self.switch_windows(false),
            CommandId::SwitchWindowsBackwards => self.switch_windows(true),
            CommandId::CreateRoom => self.create_room(""),
            CommandId::SwitchToPreviousRoom => self.enter_previous_room(),
            CommandId::TidyCurrentRoom => self.tidy_current_room(),
            CommandId::QuickAI => self.toggle_quick_ai(),
            CommandId::OpenCamera => self.open_camera(),
            CommandId::AiChat => self.toggle_chat_window(),
            _ if calendar::COMMANDS.contains(&command) => self.run_calendar_command(command),
            _ => {
                if let Some(action) = BuiltIn::of_command(command) {
                    self.run_quick_action(Action::BuiltIn(action));
                }
            }
        }
    }
    pub(crate) fn start_drag(&mut self, what: Drag) {
        let path = match &what {
            Drag::File(path) => path.clone(),
            _ => {
                self.holding = true;
                return self.cx.host.drag(what);
            }
        };
        // A file that has gone is reported instead of handed over.
        self.background(
            move |p| p.file_facts(&path).exists,
            |c, there| {
                if there {
                    c.holding = true;
                    c.cx.host.drag(what);
                } else {
                    c.report(&tr!("That file has moved or been deleted."))
                }
            },
        );
    }
    pub fn drag_ended(&mut self, landed: bool) {
        self.holding = false;
        if landed {
            self.hide_palette(false);
        }
    }
    pub fn run_fallback(&mut self, fallback: &Fallback) {
        let query = self.palette.query().to_owned();
        match fallback {
            Fallback::Builtin(b) if b.command() == CommandId::SearchFiles => {
                self.show_palette(PaletteMode::FileSearch, false, Some(&query))
            }
            Fallback::Builtin(b) if b.command() == CommandId::Define => self.show_palette(PaletteMode::Dictionary, false, Some(&query)),
            Fallback::Builtin(b) if b.command() == CommandId::QuickAI => self.ask_quick_ai(&query),
            Fallback::Builtin(b) if b.command() == CommandId::RunShellCommand => self.run_shell_line(&query),
            Fallback::Builtin(b) => self.run_command(b.command()),
            Fallback::Quicklink(id) => {
                if let Ok(id) = id.parse() {
                    self.open_quicklink_with(id, &query);
                }
            }
        }
    }
    /// Opens a window where it was left.
    pub(crate) fn open_window(&mut self, window: Window) {
        let kept = self.defaults.raw(FRAMES).and_then(|all| serde_json::from_value(all[window.name].clone()).ok());
        self.cx.host.open_window(Window { frame: kept, ..window });
    }
    /// A window was moved, or made larger.
    pub fn window_moved(&mut self, name: &str, frame: [f64; 4]) {
        let mut all = self.defaults.raw(FRAMES).cloned().unwrap_or(json!({}));
        all[name] = json!(frame);
        self.defaults.set_raw(FRAMES, all);
    }
    pub fn reveal(&mut self, path: &str) {
        self.hide_palette(false);
        let path = path.to_owned();
        self.act(move |p| p.reveal(&path));
    }
    pub fn copy(&mut self, text: &str) {
        self.hide_palette(true);
        let text = text.to_owned();
        self.act(move |p| p.copy_text(&text));
    }
    pub fn quit_app(&mut self, e: &AppEntry, mode: QuitMode, reopen: bool) {
        let Some(identity) = e.bundle_id.clone() else {
            return;
        };
        // Nothing is left to go back to when the app in front is the one that goes.
        let was_in_front = self.paste_target().is_some_and(|f| f.identity == identity);
        self.hide_palette(!reopen && !was_in_front);
        let target = e.target.clone();
        self.act(move |p| {
            p.quit(&identity, mode)?;
            if reopen {
                for _ in 0..50 {
                    if !p.running().contains(&identity) {
                        return p.open(&target);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                // It refused, or is asking what to do with unsaved work: it stays, and nothing starts.
            }
            Ok(())
        });
    }

    // ---- The look

    pub fn look(&self) -> view::Look {
        let a = &self.appearance;
        let translucent = !a.high_contrast
            && match self.defaults.str(Key::Background) {
                "solid" => false,
                // Windows refuses acrylic while transparency is off, so the interface shows solid too.
                _ => a.transparency,
            };
        view::Look {
            dark: match self.defaults.str(Key::Appearance) {
                "light" => false,
                "dark" => true,
                _ => a.dark,
            },
            translucent,
            high_contrast: a.high_contrast,
            accent: a.accent.map(|[r, g, b]| format!("rgb({r} {g} {b})")),
            animations: self.defaults.bool(Key::AnimationsEnabled) && !a.reduced_motion,
            scale: self.scale(),
            language: ajar_core::l10n::language().into(),
        }
    }
    pub(crate) fn chosen_language(&self) -> &'static str {
        ajar_core::l10n::chosen(self.defaults.opt_str(Key::Language), &[])
    }
    /// What is on the screen keeps its language until the app starts again.
    fn offer_relaunch(&mut self) {
        let is_pending = |c: &Core| c.chosen_language() != ajar_core::l10n::language();
        if !is_pending(self) {
            return;
        }
        let name = ajar_core::brand::NAME;
        let buttons = vec![Button::new(tr!("Relaunch"), Role::Standard), Button::new(tr!("Later"), Role::Cancel)];
        let dialog = Dialog::new(tr!("Relaunch %@?", name), buttons)
            .message(tr!("The new language applies after %@ relaunches.", name))
            .symbol("globe", Tone::Neutral);
        self.confirm(dialog, move |c| {
            if is_pending(c) {
                c.cx.host.relaunch();
            }
        });
    }
    pub fn scale(&self) -> f64 {
        match self.defaults.str(Key::InterfaceSize) {
            "large" => 1.1,
            "larger" => 1.2,
            _ => 1.0,
        }
    }
    pub fn publish_tray(&self) {
        self.cx.host.show_tray(self.defaults.bool(Key::ShowInMenuBar));
        self.cx.host.show_notes_tray(self.defaults.bool(Key::NotesEnabled) && self.defaults.bool(Key::NotesShowsInMenuBar));
    }
    /// Windows decides whether we start with it, and its own settings can change that behind our back.
    pub(crate) fn read_login(&self) {
        let (then, _) = self.login_changes;
        self.background(|p| p.starts_at_login(), move |c, on| {
            // Whoever changed it meanwhile reads it again.
            if c.login_changes == (then, 0) && c.defaults.bool(Key::LaunchAtLogin) != on {
                c.defaults.set(Key::LaunchAtLogin, on);
            }
        });
    }
    pub fn publish_look(&self) {
        let look = self.look();
        self.cx.host.look_changed(&look, &self.appearance);
        self.cx.host.emit("*", "look", json!(look));
    }

    // ---- Intents

    fn handle(&mut self, window: &str, command: &str, args: Value) -> Result<Value, Error> {
        let bad = || Error(format!("Unknown request {command}."));
        if let Some(rest) = command.strip_prefix("palette.") {
            return self.palette_intent(rest, args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("dialog.") {
            return self.dialog_intent(rest, args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("quicklook.") {
            return self.quick_look_intent(rest).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("settings.").filter(|r| !matches!(*r, "get" | "set")) {
            return self.settings_intent(rest, &args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("onboarding.") {
            return self.onboarding_intent(rest, &args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("notes.") {
            return self.notes_intent(rest, &args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("chat.") {
            return self.chat_intent(window, rest, &args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("flyout.") {
            return self.flyout_intent(rest, &args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("quickaction.") {
            return self.quick_action_intent(rest, &args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("camera.") {
            return self.camera_intent(rest, &args).ok_or_else(bad);
        }
        if let Some(rest) = command.strip_prefix("output.") {
            return self.output_intent(rest).ok_or_else(bad);
        }
        Ok(match command {
            "fileIndex" => self.files.status.view(),
            "fileIndex.rebuild" => {
                self.rebuild_index();
                Value::Null
            }
            "look" => json!(self.look()),
            "hud.cancel" => {
                self.cancel_quick_action();
                Value::Null
            }
            "hud.action" => {
                self.press_extension_toast(None);
                Value::Null
            }
            "hotkeys.get" => self.hotkeys_view(),
            "hotkeys.set" => self.change_hotkey(&args).ok_or_else(bad)?,
            "snippets.enable" => {
                self.enable_snippets();
                Value::Null
            }
            "settings.set" => {
                let key = args["key"]
                    .as_str()
                    .and_then(Key::from_raw)
                    .ok_or_else(bad)?;
                self.set_setting(key, args["value"].clone());
                Value::Null
            }
            "settings.get" => {
                let all: serde_json::Map<_, _> = Key::ALL
                    .iter()
                    .map(|k| (k.raw().to_owned(), self.defaults.get(*k).clone()))
                    .collect();
                json!({ "values": all, "version": self.version, "transparency": self.appearance.transparency,
                        "highContrast": self.appearance.high_contrast, "window": window })
            }
            _ => return Err(bad()),
        })
    }

    /// The palette was dropped at `at` on a display, or back on its home, which forgets the place.
    pub fn palette_dropped(&mut self, display: &str, at: Option<Point>, centered: bool) {
        let mut middle = self.defaults.get(Key::PaletteExpandedCenterDisplays).as_array().cloned().unwrap_or_default();
        middle.retain(|d| d != display);
        if centered && at.is_some() {
            middle.push(display.into());
        }
        self.defaults.set(Key::PaletteExpandedCenterDisplays, Value::Array(middle));
        let mut all = self
            .defaults
            .get(Key::PalettePosition)
            .as_object()
            .cloned()
            .unwrap_or_default();
        match at {
            Some(p) => all.insert(display.into(), json!([p.x, p.y])),
            None => all.remove(display),
        };
        self.defaults.set(Key::PalettePosition, Value::Object(all));
    }

    /// Another interface size leaves the middle of the palette where it was dropped.
    fn keep_palette_centers(&mut self, shift: f64) {
        let Some(mut all) = self.defaults.get(Key::PalettePosition).as_object().cloned().filter(|a| shift != 0.0 && !a.is_empty()) else { return };
        for x in all.values_mut().filter_map(|p| p.get_mut(0)) {
            *x = json!(x.as_f64().unwrap_or_default() + shift);
        }
        self.defaults.set(Key::PalettePosition, Value::Object(all));
    }

    pub fn set_setting(&mut self, key: Key, value: Value) {
        let width = self.palette_width();
        self.defaults.set(key, value);
        self.keep_palette_centers((width - self.palette_width()) / 2.0);
        self.publish_builtin();
        self.hyper_setting_changed(key);
        self.clipboard_setting_changed(key);
        self.files_setting_changed(key);
        self.snippets_setting_changed(key);
        self.quicklinks_setting_changed(key);
        self.custom_commands_setting_changed(key);
        self.notes_setting_changed(key);
        self.sync_setting_changed(key);
        self.extensions_setting_changed(key);
        self.ai_setting_changed(key);
        self.quick_actions_setting_changed(key);
        self.calendar_setting_changed(key);
        self.dictation_setting_changed(key);
        self.update_setting_changed(key);
        if matches!(key, Key::WindowManagementEnabled | Key::WindowManagementShowInLauncher) {
            self.publish_window_commands();
        }
        if matches!(key, Key::WindowManagementEnabled | Key::WindowLayoutsShowInLauncher) {
            self.publish_window_layouts();
        }
        if matches!(key, Key::WindowManagementEnabled | Key::WindowRoomsShowInLauncher) {
            self.rooms_setting_changed();
        }
        if key == Key::NavigationEnabled && !self.defaults.bool(key) && matches!(self.palette.mode(), PaletteMode::SwitchWindows | PaletteMode::MenuSearch) {
            self.palette.prepare(PaletteMode::Launcher);
        }
        if key == Key::Language {
            self.offer_relaunch();
        }
        if key == Key::ShowInMenuBar {
            self.publish_tray();
        }
        if key == Key::LaunchAtLogin {
            let on = self.defaults.bool(key);
            self.login_changes = (self.login_changes.0 + 1, self.login_changes.1 + 1);
            self.background(move |p| p.set_starts_at_login(on), |c, done| {
                c.login_changes.1 -= 1;
                if let Err(e) = done {
                    c.report(&e.0);
                }
                c.read_login();
            });
        }
        if key == Key::SearchScopes {
            self.scan_again = true;
            self.refresh_apps();
        }
        if key == Key::EmojiEnabled {
            self.apply_emoji_enabled();
        }
        self.palette_layout_changed();
    }
}

/// Discovered apps as launcher rows. Same-named installs say what tells them apart; the newest leads.
fn app_entries(apps: Vec<AppInfo>) -> Vec<AppEntry> {
    // The versions of all that share a name.
    let mut by_name: BTreeMap<String, Vec<Option<String>>> = BTreeMap::new();
    for a in &apps {
        by_name.entry(ajar_core::text::fold(&a.name)).or_default().push(a.version.clone());
    }
    let mut out: Vec<AppEntry> = apps
        .into_iter()
        .map(|a| {
            let twins = &by_name[&ajar_core::text::fold(&a.name)];
            let mut e = AppEntry::new(a.id.clone(), a.name, Kind::Application, Icon::file(a.id));
            if twins.len() > 1 {
                // The version alone will do where it differs.
                let told = a.version.is_some() && twins.iter().filter(|v| **v == a.version).count() == 1;
                let parts: Vec<String> = [a.version, a.folder.filter(|_| !told)].into_iter().flatten().collect();
                e.subtitle = Some(parts.join(" · ")).filter(|s| !s.is_empty());
            }
            e.target = a.target;
            e.bundle_id = a.identity;
            e.alternate_titles = a.alternate_titles;
            e.keywords = a.keywords;
            e.installed_at = a.installed_at;
            e
        })
        .collect();
    out.sort_by(|a, b| {
        ajar_core::text::name_compare(&a.name, &b.name).then_with(|| a.id.cmp(&b.id))
    });
    out
}

fn settings_entry(a: AppInfo) -> AppEntry {
    let mut e = AppEntry::new(
        a.id,
        a.name,
        Kind::SystemSettings,
        Icon::tile("gearshape", IconTint::Gray),
    );
    e.bundle_id = Some(a.target.clone());
    e.target = a.target;
    e.alternate_titles = a.alternate_titles;
    e.keywords = a.keywords;
    e
}
