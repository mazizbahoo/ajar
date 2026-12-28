//! Everything Ajar asks of the operating system. `windows` answers for real, `fake` answers in tests.

pub mod commands;
pub mod disk;
pub mod fake;
pub mod file_index;
pub mod process;
pub mod scopes;
pub mod speech;
pub mod system;
pub mod web;
#[cfg(windows)]
pub mod windows;

use ajar_core::widgets::{Command, Counters, Session, Track, Widget};
use ajar_core::calc::DateStyle;
use ajar_core::clipboard::capture::{Copied, ImageData};
use ajar_core::quick_actions::Selected;
use ajar_core::snippets::keywords;
use ajar_core::custom_commands::shell::Outcome;
pub use ajar_core::launcher::SystemAction;
pub use commands::{Run, Stop};
pub use system::{Failure, Feedback};
use serde::{Deserialize, Serialize};
use ajar_core::uninstall::{self, Registration, Removal};
use ajar_core::window_management::placement::{Anchor, Screen};
use ajar_core::window_management::layouts::LiveDisplay;
use ajar_core::window_management::Rect;
use ajar_core::menu_search::{Item, Node};
use ajar_core::hotkeys::{HyperSetup, HotKeyBinding, KeyShortcut, ModifierKey, Modifiers};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;

/// A failure the user can be told about, in one sentence.
#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

pub fn unavailable<T>(what: &str) -> Result<T> {
    Err(Error(format!("{what} is not available here.")))
}

/// Something the launcher can open: an installed app or a settings page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AppInfo {
    /// Unique and stable: a shortcut path, `appx:<AUMID>` or a settings URI.
    pub id: String,
    pub name: String,
    /// Handed back to `open`.
    pub target: String,
    /// The same product across installs: an AUMID, or the lowercased executable path.
    pub identity: Option<String>,
    /// The executable, where there is one, to tell whether the app is running.
    pub executable: Option<PathBuf>,
    pub version: Option<String>,
    pub folder: Option<String>,
    pub alternate_titles: Vec<String>,
    pub keywords: Vec<String>,
    /// Unix seconds, when the disk knows it.
    pub installed_at: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum QuitMode {
    /// Ask every window to close, as the user would.
    Polite,
    Force,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Appearance {
    pub dark: bool,
    /// The taskbar's own theme, which the tray icon follows.
    pub taskbar_dark: bool,
    pub transparency: bool,
    pub high_contrast: bool,
    pub reduced_motion: bool,
    /// The user's own accent colour, in the shade meant for this theme.
    pub accent: Option<[u8; 3]>,
}

/// How the user's region writes things.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    /// What this person reads, most wanted first, such as `fr-CA`.
    pub languages: Vec<String>,
    pub decimal: String,
    pub grouping: Option<String>,
    /// Digits in the last group, then in each before it where that differs.
    pub primary: usize,
    pub secondary: Option<usize>,
    /// ISO 4217.
    pub currency: Option<String>,
    /// An IANA zone, such as `Europe/Rome`.
    pub zone: String,
    /// 1 is Sunday.
    pub first_weekday: i64,
    /// The days of January a year's first week needs.
    pub first_week_days: i64,
    /// `h:mm tt` or `HH:mm`.
    pub clock: String,
    pub am: String,
    pub pm: String,
    /// As `volume::percentage` numbers the ways to write one.
    pub percent: u8,
    /// Two letters, such as `IT`.
    pub country: String,
}
impl Default for Region {
    fn default() -> Self {
        Self {
            languages: vec!["en-US".into()],
            decimal: ".".into(),
            grouping: Some(",".into()),
            primary: 3,
            secondary: None,
            currency: Some("USD".into()),
            zone: "UTC".into(),
            first_weekday: 1,
            first_week_days: 1,
            clock: "h:mm tt".into(),
            am: "AM".into(),
            pm: "PM".into(),
            percent: 1,
            country: "US".into(),
        }
    }
}

/// Why a request came back with nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetError {
    /// The computer has no connection at all.
    Offline,
    TimedOut,
    Failed,
    /// Nobody answers at that address.
    Unreachable,
    /// It broke off in the middle.
    Lost,
    /// The server answered with this instead of 200.
    Status(u16),
}

/// Seconds on a clock that is never set back.
pub(crate) fn clock() -> f64 {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed().as_secs_f64()
}

/// A request to a service that is told who asks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fetch {
    pub url: String,
    pub agent: String,
    pub if_modified_since: Option<String>,
    pub timeout: std::time::Duration,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reply {
    /// 200 to 399. Any other is a `NetError`.
    pub status: u16,
    pub body: Vec<u8>,
    pub expires: Option<String>,
    pub last_modified: Option<String>,
}

/// The app whose window has the focus, when that is not one of our own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrontApp {
    /// The window's handle.
    pub window: isize,
    /// As `AppInfo::identity` spells it.
    pub identity: String,
    pub executable: Option<PathBuf>,
    /// What to call it when the app index doesn't know it.
    pub name: String,
}

/// A window as it is right now, without the invisible borders around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowSeen {
    pub frame: Rect,
    pub is_fullscreen: bool,
    pub can_move: bool,
    pub can_resize: bool,
}
/// One of an app's windows, whether it can be seen or was put away.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OpenWindow {
    pub window: isize,
    pub process: u32,
    /// Every name its app goes by, spelled as `AppInfo::identity`, the most telling first.
    pub identities: Vec<String>,
    pub executable: Option<PathBuf>,
    /// What to call the app when the index doesn't know it.
    pub app_name: String,
    pub title: String,
    /// Where it comes back to, for one that is minimized.
    pub frame: Rect,
    pub is_minimized: bool,
    pub is_fullscreen: bool,
    pub can_move: bool,
    pub can_resize: bool,
    pub can_minimize: bool,
    /// On another virtual desktop.
    pub is_elsewhere: bool,
    /// Why it can't be moved, in one sentence: it runs as administrator, or hangs.
    pub blocked: Option<String>,
}
impl OpenWindow {
    pub fn is_of(&self, app: &str) -> bool {
        self.identities.iter().any(|i| i == app)
    }
}
/// Where a window is to go.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub frame: Rect,
    /// The side it keeps to when it won't become that small.
    pub anchor: Anchor,
    /// What it must not reach out of then.
    pub canvas: Option<Rect>,
    /// Otherwise it only moves.
    pub resizes: bool,
    /// The frame is all a display has to give.
    pub whole: bool,
}

/// What another app copied, in every form that matters.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Copy {
    pub files: Vec<String>,
    pub text: Option<String>,
    /// Read only when there is no text to prefer; `has_image` tells whether one was offered.
    pub image: Option<ImageData>,
    pub has_image: bool,
    pub rtf: Option<Vec<u8>>,
    pub html: Option<String>,
}
impl Copied for Copy {
    fn files(&self) -> Vec<String> {
        self.files.clone()
    }
    fn text(&self) -> Option<String> {
        self.text.clone()
    }
    fn image(&self) -> Option<ImageData> {
        self.image.clone()
    }
    fn has_image(&self) -> bool {
        self.has_image || self.image.is_some()
    }
    fn rtf(&self) -> Option<Vec<u8>> {
        self.rtf.clone()
    }
    fn html(&self) -> Option<String> {
        self.html.clone()
    }
}

/// What we put on the clipboard.
#[derive(Debug, Clone, PartialEq)]
pub enum Clip {
    Text(String),
    /// The same picture twice, for apps that read only one of the two.
    Image {
        png: Vec<u8>,
        dib: Vec<u8>,
    },
    /// The file itself, and its path for a text field.
    File(String),
    /// Formatted, with the plain words for what doesn't read that.
    Html {
        html: String,
        text: String,
    },
}

/// The form in which Windows' clipboard holds HTML: where the parts start stands before them, in bytes.
pub fn html_format(html: &str) -> String {
    let (before, after) = ("<html><body>\r\n<!--StartFragment-->", "<!--EndFragment-->\r\n</body></html>");
    let head = |a: usize, b: usize, c: usize, d: usize| {
        format!("Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n")
    };
    let start = head(0, 0, 0, 0).len();
    let (from, to) = (start + before.len(), start + before.len() + html.len());
    format!("{}{before}{html}{after}", head(start, to + after.len(), from, to))
}

/// What the disk says about a path.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FileFacts {
    pub exists: bool,
    pub is_directory: bool,
    pub size: Option<u64>,
    /// As Explorer's Type column puts it.
    pub type_name: Option<String>,
    /// Unix seconds.
    pub created: Option<f64>,
    pub modified: Option<f64>,
}
impl FileFacts {
    /// What the file system alone knows.
    pub fn read(path: &str) -> Self {
        let Ok(meta) = std::fs::metadata(path) else {
            return Self::default();
        };
        let seconds = |t: std::io::Result<std::time::SystemTime>| {
            Some(t.ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64())
        };
        Self {
            exists: true,
            is_directory: meta.is_dir(),
            size: meta.is_file().then(|| meta.len()),
            type_name: None,
            created: seconds(meta.created()),
            modified: seconds(meta.modified()),
        }
    }
}

/// Something moved in a watched folder. Paths are spelled as in `ajar_core::files`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiskChange {
    /// The folder's own entries changed, or anything at all below it where `recursive`.
    Folder { path: String, recursive: bool },
    /// The watched folder itself went away.
    RootGone,
}

/// What happens in other apps while someone listens for typed keywords.
#[derive(Debug, Clone)]
pub enum Heard {
    Key(keywords::Key),
    /// The caret may stand somewhere else now.
    Click,
    /// Another window came to the front.
    Window,
}

/// What the keyboard does that a global shortcut could be bound to.
#[derive(Debug, Clone, PartialEq)]
pub enum HotKeyEvent {
    /// By the name it is held under.
    Pressed(String),
    /// Every modifier now down, told only while a tap is listened for.
    Modifiers(BTreeSet<ModifierKey>),
    /// Another key, or a click.
    OtherInput,
    /// Return or Escape, which end a dictation and so never break off the key that is held for it.
    EndKey,
}
pub type HotKeyWatcher = std::sync::Arc<dyn Fn(HotKeyEvent) + Send + Sync>;
/// The shortcuts we hold, until it is dropped.
pub trait HotKeyCenter: Send {
    /// Holds exactly these. Answers with the names of those another program has.
    fn hold(&self, all: &BTreeMap<String, KeyShortcut>) -> BTreeSet<String>;
    /// Whether no other program has it.
    fn is_free(&self, shortcut: KeyShortcut) -> bool;
    /// Listens for these modifiers pressed alone.
    fn listen(&self, taps: BTreeSet<HotKeyBinding>);
    /// Turns one key into the Hyper Key, or none. False when Windows doesn't let us.
    fn hyper(&self, setup: Option<HyperSetup>) -> bool;
}

/// Text to put where the caret stands in another app.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Insertion {
    pub text: String,
    /// How many characters from its end the caret goes back.
    pub cursor_from_end: usize,
    /// The keyword that was typed, which it takes the place of. Without one it was asked for by hand.
    pub keyword: Option<String>,
}

/// What Windows' own file window is opened for.
#[derive(Debug, Clone, PartialEq)]
pub struct Choose {
    /// The name offered for a new file. None picks one that is there.
    pub save_as: Option<String>,
    pub kind: String,
    /// Without its dot.
    pub extension: &'static str,
    /// Picks a folder instead: what the window says and its button.
    pub folder: Option<(String, String)>,
    /// The folder it opens at.
    pub at: Option<String>,
}
impl Choose {
    pub fn json() -> Self {
        Self { save_as: None, kind: "JSON".into(), extension: "json", folder: None, at: None }
    }
    /// Whatever file there is.
    pub fn any() -> Self {
        Self { extension: "", ..Self::json() }
    }
    /// With no words, Windows uses its own.
    pub fn folder(message: String, button: String) -> Self {
        Self { folder: Some((message, button)), ..Self::json() }
    }
}

/// Asks for files that are there, any number of them.
#[derive(Debug, Clone, PartialEq)]
pub struct ChooseFiles {
    pub title: String,
    pub button: String,
    /// Without their dots.
    pub extensions: Vec<&'static str>,
}

/// What else may take the Hyper Key first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HyperConflicts {
    /// Programs that run and are known to remap keys.
    pub apps: Vec<String>,
    /// What turns this very key into another one.
    pub remapped_by: Vec<String>,
}

pub trait Platform: Send + Sync + 'static {
    /// The apps the user's search scopes hold, see `ajar_core::launcher::scopes`.
    fn apps(&self, scopes: &[String]) -> Vec<AppInfo>;
    fn settings_pages(&self) -> Vec<AppInfo>;
    /// Identities, as `AppInfo::identity` spells them, of apps that show a window.
    fn running(&self) -> HashSet<String>;
    /// Whether the app runs at all, with a window or without.
    fn is_alive(&self, identity: &str) -> bool;
    /// Any window, also one that no list of an app's windows would hold.
    fn window_exists(&self, window: isize) -> bool;
    /// A PNG for an `Icon::File` key.
    fn icon(&self, key: &str, pixels: u32) -> Option<Vec<u8>>;
    fn open(&self, target: &str) -> Result<()>;
    /// Opens an address or a path, in `app` as `AppInfo::identity` spells it, or in whatever Windows gives it to.
    /// `new_window` asks a browser for a window of its own.
    fn open_with(&self, target: &str, app: Option<&str>, new_window: bool) -> Result<()>;
    fn is_installed(&self, app: &str) -> bool;
    /// Blocks until the user has chosen. None when they turned away.
    fn choose_file(&self, how: &Choose) -> Option<String>;
    /// Empty when they turned away.
    fn choose_files(&self, how: &ChooseFiles) -> Vec<String>;
    /// Shows the file selected in its folder.
    fn reveal(&self, path: &str) -> Result<()>;
    /// Brings a running app forward, or starts it.
    fn show_app(&self, identity: &str, target: &str) -> Result<()>;
    /// Puts its windows away.
    fn hide_app(&self, identity: &str) -> Result<()>;
    fn quit(&self, identity: &str, mode: QuitMode) -> Result<()>;
    /// Copies text the way any app would, so it enters the clipboard history too.
    fn copy_text(&self, text: &str) -> Result<()> {
        self.write_clipboard(&Clip::Text(text.into()), false)
            .map(drop)
    }
    /// Runs a command to its end, out of sight.
    fn run_command(&self, run: &Run) -> Outcome;
    /// Runs one on a console of its own and hands on what it prints as it prints it, until it ends or is stopped.
    fn stream_command(&self, run: &Run, stop: &Stop, printed: &mut dyn FnMut(String)) -> Outcome;
    /// Does it, all but the volume actions and quitting every app. `front` is the app the user is in.
    fn system_action(&self, action: SystemAction, front: Option<&FrontApp>) -> system::Answer;
    /// The level of what is being listened to, and whether it is muted.
    fn volume(&self) -> std::result::Result<(f64, bool), Failure>;
    /// A level above nothing also unmutes.
    fn set_volume(&self, level: f64) -> std::result::Result<(), Failure>;
    fn set_muted(&self, muted: bool) -> std::result::Result<(), Failure>;
    /// Every app with a window, as `running` spells them, but File Explorer and ourselves.
    fn quit_all_targets(&self) -> Vec<String>;
    fn front_app(&self) -> Option<FrontApp>;
    fn displays(&self) -> Vec<LiveDisplay>;
    fn screens(&self) -> Vec<Screen> {
        self.displays().into_iter().map(|d| d.screen).collect()
    }
    /// Every app's windows but our own, from front to back.
    fn open_windows(&self) -> Vec<OpenWindow>;
    /// Gives it the focus, out of the taskbar and on its own desktop if it has to.
    fn focus_window(&self, window: isize) -> Result<()>;
    /// Its own menu first, then what stands on its menu bar. No menu is opened for it.
    fn menus(&self, window: isize) -> Result<Vec<Node>>;
    /// Brings the window forward and presses the item. False when its menu has changed.
    fn press_menu_item(&self, window: isize, item: &Item) -> Result<bool>;
    /// The modifiers that are down right now.
    fn held_modifiers(&self) -> Modifiers;
    fn minimize_window(&self, window: isize) -> Result<()>;
    /// Out of the taskbar to where it was, without giving it the focus.
    fn restore_window(&self, window: isize) -> Result<()>;
    /// Focuses the first and lines the others up right behind it.
    fn stack_windows(&self, windows: &[isize]) -> Result<()>;
    /// The display the pointer is on, or else the one with the window in use, by `Screen::id`.
    fn display_in_use(&self, under_pointer: bool) -> Option<i64>;
    /// The window the user is in, ours included, but never the palette.
    fn front_window(&self) -> Option<isize>;
    /// None when it has gone. Fails when it can be seen but not touched.
    fn look_at_window(&self, window: isize) -> Result<Option<WindowSeen>>;
    /// Answers where it ended up.
    fn place_window(&self, window: isize, to: &Place) -> Result<Rect>;
    /// False for a window that can't have it.
    fn set_fullscreen(&self, window: isize, on: bool) -> Result<bool>;
    /// Gives every window we made fullscreen its frame back, before we go.
    fn leave_fullscreens(&self) {}
    fn switch_desktop(&self, next: bool) -> Result<()>;
    /// Calls back after every change of the clipboard until the answer is dropped.
    fn watch_clipboard(&self, changed: Box<dyn Fn() + Send>) -> Box<dyn Send>;
    /// Moves whenever anything writes to the clipboard.
    fn clipboard_change(&self) -> u32;
    /// None for our own marked copies, and for any copy its app marked as secret.
    fn read_clipboard(&self) -> Option<Copy>;
    /// `marked` keeps it out of our own history. Answers the clipboard's new change number.
    fn write_clipboard(&self, clip: &Clip, marked: bool) -> Result<u32>;
    /// Gives `into` the focus and presses Ctrl V there, provided the clipboard is still at `change`.
    fn paste(&self, into: &FrontApp, change: u32) -> Result<()>;
    /// The text on the clipboard, whoever put it there.
    fn clipboard_text(&self) -> Option<String>;
    /// Calls back with every key pressed in other apps, off the thread that types, until the answer is dropped.
    fn watch_keys(&self, heard: std::sync::Arc<dyn Fn(Heard) + Send + Sync>) -> Box<dyn Send>;
    fn hotkeys(&self, heard: HotKeyWatcher) -> Box<dyn HotKeyCenter>;
    /// Returns once this shortcut's key is let go, or nobody waits for it any more.
    fn wait_for_release(&self, shortcut: KeyShortcut, given_up: &dyn Fn() -> bool);
    /// The microphones there are, each by its id and its name.
    fn microphones(&self) -> Vec<(String, String)>;
    /// Records from this one, or from the default, until the answer is dropped.
    fn listen(&self, microphone: Option<&str>, heard: speech::Listener) -> Result<Box<dyn speech::Microphone>>;
    /// The output with this id, or the default one.
    fn sound_output(&self, id: Option<&str>) -> Option<Box<dyn speech::SoundOutput>>;
    /// Plays a WAV file while we go on.
    fn play(&self, wave: &'static [u8]);
    /// Starts the program that turns speech into text.
    fn transcriber(&self) -> Result<std::sync::Arc<dyn speech::Transcriber>>;
    /// Some of the text before and after the caret, where the app tells.
    fn text_around_caret(&self, app: &FrontApp) -> Option<(String, String)>;
    /// Each key's own character in the keyboard layout in use.
    fn key_characters(&self) -> BTreeMap<u16, String>;
    /// Whether the focus is in a password field.
    fn is_secret_field(&self) -> bool;
    /// What is selected in the app. `may_copy` presses Ctrl C there when it can't be read, and puts the clipboard back.
    fn selected_text(&self, app: &FrontApp, may_copy: bool) -> Option<String>;
    /// The same, telling why there is none. It never presses a key.
    fn read_selection(&self, app: &FrontApp) -> Selected;
    /// The way that is left when it can't be read: presses Ctrl C there, and puts the clipboard back.
    fn copy_selection(&self, app: &FrontApp) -> Option<String>;
    /// Types or pastes at the caret, stopping as soon as `allowed` says no. False when it did nothing or stopped.
    fn insert_text(&self, into: &FrontApp, what: &Insertion, allowed: &dyn Fn() -> bool) -> Result<bool>;
    /// How a place such as `fr-FR` writes dates, or the user's own region for an empty name.
    fn date_style(&self, locale: &str) -> Option<DateStyle>;
    fn file_facts(&self, path: &str) -> FileFacts;
    /// The user's own folder.
    fn home_folder(&self) -> String;
    /// What this computer is called.
    fn computer_name(&self) -> String;
    /// Tells a folder from another one that takes its place later. None if there is none.
    fn folder_id(&self, path: &std::path::Path) -> Option<String>;
    /// Lists every folder `request` names into the file `out`, telling how many it has seen so far.
    fn build_index(
        &self,
        request: &ajar_core::files::Request,
        out: &std::path::Path,
        progress: &(dyn Fn(usize) + Sync),
        cancelled: &std::sync::atomic::AtomicBool,
    ) -> file_index::Outcome {
        file_index::build_here(request, out, progress, cancelled)
    }
    /// Calls back with what changes in or under `roots`, a batch at a time, until the answer is dropped.
    fn watch_folders(
        &self,
        roots: &[String],
        changed: std::sync::Arc<dyn Fn(Vec<DiskChange>) + Send + Sync>,
    ) -> Box<dyn Send>;
    /// Moves to the Recycle Bin, and fails rather than delete for good.
    fn recycle(&self, path: &str) -> Result<()>;
    /// Where Windows keeps apps and what they leave behind.
    fn app_folders(&self) -> uninstall::Folders;
    /// What Installed apps in Settings lists, without the apps from the Store.
    fn registrations(&self) -> Vec<Registration>;
    /// An app from the Store, by its identity.
    fn package(&self, identity: &str) -> Option<Registration>;
    /// Whether it is there and whether this user may take it away. A link is judged as the link.
    fn removal_facts(&self, path: &str) -> uninstall::Facts;
    /// Where a shortcut leads.
    fn link_target(&self, path: &str) -> Option<String>;
    /// Runs the app's own uninstaller, or has Windows remove a package, and waits for the end.
    /// False when the app is still registered then.
    fn remove_app(&self, how: &Removal) -> Result<bool>;
    /// The window with a file's properties.
    fn show_properties(&self, path: &str) -> Result<()>;
    /// The width and height of every page, in points.
    fn pdf_pages(&self, path: &str) -> Option<Vec<(f64, f64)>>;
    /// One page as a PNG, `pixels` wide.
    fn pdf_page(&self, path: &str, page: u32, pixels: u32) -> Option<Vec<u8>>;
    /// A picture of what is in the file, never a mere icon.
    fn thumbnail(&self, path: &str, pixels: u32) -> Option<Vec<u8>>;
    /// Folders anything may clean at any time, and the folder Store apps keep their data under.
    fn volatile_folders(&self) -> (Vec<String>, Option<String>);
    /// The words in a picture or a PDF, empty when there are none.
    fn recognize_text(&self, path: &str, is_pdf: bool) -> Result<String>;
    /// Seconds since the last key or mouse movement.
    fn idle_seconds(&self) -> f64;
    fn appearance(&self) -> Appearance;
    fn region(&self) -> Region;
    /// Whether we run as administrator, without which such apps are out of reach.
    fn is_administrator(&self) -> bool;
    /// We replaced our own files in this folder: whoever lists installed apps should name the new version.
    fn installed_update(&self, _folder: &std::path::Path, _version: &str) {}
    /// Whether Windows lets desktop apps use it: `microphone` or `webcam`.
    fn allows_device(&self, name: &str) -> bool;
    /// For the key by its virtual code.
    fn hyper_conflicts(&self, vk: u16) -> HyperConflicts;
    /// The files of all that runs.
    fn programs(&self) -> Vec<String>;
    /// Asks what runs from a file that starts so to end, as Windows does before it shuts down.
    fn end_program(&self, start: &str) -> Result<()>;
    /// Whether we start with Windows. The user can change that outside the app too.
    fn starts_at_login(&self) -> bool;
    fn set_starts_at_login(&self, on: bool) -> Result<()>;
    /// Has Windows hand us links that start with `scheme`.
    fn register_links(&self, scheme: &str, name: &str) -> Result<()>;
    /// The keyboard layouts the user added: what to call each here, and its name.
    fn input_layouts(&self) -> Vec<(String, String)>;
    /// Gives whatever holds the keyboard another layout, if it has `only_from` now. Answers with the one it had,
    /// or none when nothing changed.
    fn switch_input_layout(&self, to: &str, only_from: Option<&str>) -> Option<String>;
    /// Reads one small public page over HTTPS.
    fn download(
        &self,
        url: &str,
        timeout: std::time::Duration,
    ) -> std::result::Result<Vec<u8>, NetError>;
    fn fetch(&self, request: &Fetch) -> std::result::Result<Reply, NetError>;
    /// Reads one large file, but no more than `most` bytes, and gives up once `stop` is set.
    fn fetch_file(&self, url: &str, most: u64, stop: &std::sync::atomic::AtomicBool) -> std::result::Result<Vec<u8>, NetError>;
    /// The same into a file, telling how much is there.
    fn save_file(
        &self,
        url: &str,
        to: &std::path::Path,
        most: u64,
        stop: &std::sync::atomic::AtomicBool,
        came: &mut dyn FnMut(u64),
    ) -> std::result::Result<(), NetError>;
    /// Asks a server and hands on its answer as it comes, as `web::ask` tells. Only a server on this PC may be asked
    /// without TLS.
    fn ask(&self, ask: &web::Ask, stop: &commands::Stop, heard: &mut dyn FnMut(&web::Head, &[u8]) -> bool) -> std::result::Result<web::Head, NetError>;
    /// A password or a sign-in that Windows keeps for us.
    fn secret(&self, name: &str) -> Option<String>;
    fn set_secret(&self, name: &str, secret: Option<&str>) -> Result<()>;
    /// The program with this name, as `process::find` looks for it.
    fn tool(&self, name: &str, folders: &[String]) -> Option<PathBuf> {
        process::find(name, folders)
    }
    /// The paths selected in the app, when it is File Explorer.
    fn selected_files(&self, app: &FrontApp) -> Option<Vec<String>>;
    /// The program that opens this file, and what it is called.
    fn opener(&self, path: &str) -> Option<(String, String)>;
    /// Whether some app opens links that start with `scheme`.
    fn handles_links(&self, scheme: &str) -> bool;
    /// The browsers there are, each as `AppInfo::identity` spells it and by its name.
    fn browsers(&self) -> Vec<(String, String)>;
    /// Takes links that start with `scheme`, but only while no other program does, or gives them back.
    fn borrow_links(&self, scheme: &str, name: &str, on: bool) -> Result<()>;
    /// Reads only the counters of these widgets.
    fn counters(&self, of: &BTreeSet<Widget>) -> Counters;
    /// What Windows' own media controls show, if anything.
    fn media_session(&self) -> Option<Session>;
    /// The cover of what plays, as the picture file the player gave.
    fn media_artwork(&self) -> Option<Vec<u8>>;
    /// Does nothing when something else plays by now.
    fn control_media(&self, track: &Track, command: Command) -> Result<()>;
    /// Unix seconds.
    fn now(&self) -> f64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn copied_html_says_where_it_starts_and_ends() {
        let made = super::html_format("<b>é</b>");
        let at = |name: &str| made.split_once(name).unwrap().1[..10].parse::<usize>().unwrap();
        assert_eq!(&made[at("StartFragment:")..at("EndFragment:")], "<b>é</b>");
        assert!(made[at("StartHTML:")..].starts_with("<html>") && at("EndHTML:") == made.len());
    }
}
