//! A made-up computer: fixed apps, recorded calls. Tests and the browser preview run on it.

use ajar_core::widgets::{Command, Counters, CpuTicks, Link, Memory, Session, Track, Widget};
use ajar_core::custom_commands::shell::{Launch, Outcome, Termination};
use ajar_core::window_management::layouts::Display;
use crate::*;
use std::sync::{Arc, Mutex};

/// One answer of a server: its status, its headers and its pieces.
#[derive(Clone, Default)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub pieces: Vec<String>,
    /// Says no more after that, and doesn't end.
    pub hangs: bool,
}
impl Answer {
    pub fn new(status: u16, pieces: &[&str]) -> Self {
        Self { status, pieces: pieces.iter().map(|p| p.to_string()).collect(), ..Self::default() }
    }
}
/// Sound that tests make and words they put into its place.
#[derive(Default)]
pub struct Speech {
    /// Id and name of each, and whether it is a Bluetooth one.
    pub microphones: Mutex<Vec<(String, String, bool)>>,
    listener: Mutex<Option<crate::speech::Listener>>,
    /// Each output's level by its id; the first is the default.
    pub outputs: Mutex<Vec<(String, f32)>>,
    /// Every level that was set, in order.
    pub levels: Mutex<Vec<(String, f32)>>,
    /// What each recording comes to; with none left it fails.
    pub words: Mutex<Vec<String>>,
    /// What was asked: the samples there were, the model and the language.
    pub asked: Mutex<Vec<(usize, ajar_core::dictation::Model, Option<String>)>>,
    /// Transcribing goes on until this is off again.
    pub waits: std::sync::atomic::AtomicBool,
    /// The shortcut's key is still down.
    pub is_held: std::sync::atomic::AtomicBool,
    pub around: Mutex<Option<(String, String)>>,
    /// The next change of a volume fails.
    pub refuses_level: std::sync::atomic::AtomicBool,
}
impl Speech {
    pub fn is_recording(&self) -> bool {
        self.listener.lock().unwrap().is_some()
    }
    pub fn say(&self, samples: &[f32]) {
        if let Some(heard) = self.listener.lock().unwrap().as_mut() {
            heard(samples);
        }
    }
}
struct Recording(Arc<Speech>, bool);
impl crate::speech::Microphone for Recording {
    fn is_bluetooth(&self) -> bool {
        self.1
    }
}
impl Drop for Recording {
    fn drop(&mut self) {
        *self.0.listener.lock().unwrap() = None;
    }
}
struct Output(Arc<Speech>, String);
impl crate::speech::SoundOutput for Output {
    fn id(&self) -> String {
        self.1.clone()
    }
    fn level(&self) -> Result<f32> {
        self.0.outputs.lock().unwrap().iter().find(|o| o.0 == self.1).map(|o| o.1).ok_or(Error("gone".into()))
    }
    fn set_level(&self, level: f32) -> Result<()> {
        if self.0.refuses_level.swap(false, std::sync::atomic::Ordering::SeqCst) {
            return Err(Error("refused".into()));
        }
        self.0.outputs.lock().unwrap().iter_mut().find(|o| o.0 == self.1).ok_or(Error("gone".into()))?.1 = level;
        self.0.levels.lock().unwrap().push((self.1.clone(), level));
        Ok(())
    }
}
struct Listens(Arc<Speech>, std::sync::atomic::AtomicBool);
impl crate::speech::Transcriber for Listens {
    fn transcribe(&self, samples: &[f32], request: &ajar_core::dictation::wire::Request) -> std::result::Result<String, ajar_core::dictation::Failure> {
        use std::sync::atomic::Ordering::SeqCst;
        self.0.asked.lock().unwrap().push((samples.len(), request.model, request.language.clone()));
        while self.0.waits.load(SeqCst) && !self.1.load(SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let mut words = self.0.words.lock().unwrap();
        if self.1.load(SeqCst) || words.is_empty() { Err(ajar_core::dictation::Failure::Unavailable) } else { Ok(words.remove(0)) }
    }
    fn end(&self) {
        self.1.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}
#[derive(Default)]
pub struct Fake {
    /// Every side effect in order, such as `open notepad`.
    pub calls: Mutex<Vec<String>>,
    pub apps: Mutex<Vec<AppInfo>>,
    pub running: Mutex<HashSet<String>>,
    pub appearance: Mutex<Appearance>,
    pub clock: Mutex<Option<f64>>,
    pub region: Mutex<Region>,
    /// What each address answers; any other one is offline.
    pub pages: Mutex<std::collections::HashMap<String, Vec<u8>>>,
    /// Answers with their headers; a page in `pages` answers without any.
    pub replies: Mutex<std::collections::HashMap<String, Reply>>,
    pub playing: Mutex<Option<Session>>,
    pub cover: Mutex<Option<Vec<u8>>>,
    /// What the window in front has on its menu bar.
    pub menus: Mutex<Vec<Node>>,
    /// The modifiers someone is holding down.
    pub held: Mutex<Modifiers>,
    pub front: Mutex<Option<FrontApp>>,
    pub board: Mutex<Board>,
    watchers: Watchers,
    /// Paths that exist, with what is known of them.
    pub files: Mutex<std::collections::HashMap<String, FileFacts>>,
    /// Words a picture holds, by path; any other path can't be read.
    pub words: Mutex<std::collections::HashMap<String, String>>,
    pub idle: Mutex<f64>,
    pub at_login: Mutex<bool>,
    pub refused_devices: Mutex<Vec<String>>,
    pub speech: Arc<Speech>,
    pub conflicts: Mutex<crate::HyperConflicts>,
    /// The files of what runs.
    pub programs: Mutex<Vec<String>>,
    pub login_is_locked: std::sync::atomic::AtomicBool,
    /// The keyboard layout in use.
    pub layout: Mutex<String>,
    /// The user's own folder. Tests point it at a real one.
    pub home: Mutex<String>,
    pub computer: Mutex<String>,
    disk: DiskWatchers,
    keys: KeyWatchers,
    pub keyboard: Arc<Mutex<Keyboard>>,
    /// What is selected in the app in front, and whether only a copy can tell.
    pub selection: Mutex<(String, bool)>,
    /// What reading it for a Quick Action comes to instead.
    pub refuses: Mutex<Option<Selected>>,
    pub secret_field: Mutex<bool>,
    /// Makes the next paste fail with this.
    pub paste_fails: Mutex<Option<String>>,
    /// Makes the next copy fail.
    pub copy_fails: Mutex<bool>,
    /// What the user picks in the file window.
    pub chosen: Mutex<Option<String>>,
    /// How the next commands end; with none left they succeed.
    pub outcomes: Mutex<Vec<Outcome>>,
    /// What a shown command prints, piece by piece.
    pub prints: Mutex<Vec<String>>,
    /// The output's level and whether it is muted; None has no output at all.
    pub sound: Mutex<Option<(f64, bool)>>,
    /// What the next system action answers instead of its usual word.
    pub answer: Mutex<Option<system::Answer>>,
    pub desk: Mutex<Desk>,
    /// Shown commands go on until they are stopped.
    pub endless: Mutex<bool>,
    pub installed: Mutex<Vec<Registration>>,
    /// Apps from the Store, by identity.
    pub packages: Mutex<BTreeMap<String, Registration>>,
    /// Only an administrator may move these.
    pub guarded: Mutex<BTreeSet<String>>,
    /// Uninstallers are closed before they did anything.
    pub refuses_removal: Mutex<bool>,
    /// Apps that stay open however often they are asked to quit.
    pub stubborn: Mutex<HashSet<String>>,
    /// Apps that run without a window.
    pub background: Mutex<HashSet<String>>,
    pub secrets: Mutex<BTreeMap<String, String>>,
    /// What was asked of servers, in order.
    pub asked: Mutex<Vec<crate::web::Ask>>,
    /// What each address answers next; its last answer stays.
    pub answers: Mutex<BTreeMap<String, Vec<Answer>>>,
    /// What an address without an answer of its own says, instead of being out of reach.
    pub any_answer: Mutex<Option<Answer>>,
    /// Where these tools are, or that they are nowhere. Any other is looked for on this computer.
    pub tools: Mutex<BTreeMap<String, Option<PathBuf>>>,
    /// What is selected in File Explorer, when that is in front.
    pub selected: Mutex<Option<Vec<String>>>,
    /// Links that some app opens.
    pub schemes: Mutex<BTreeSet<String>>,
    /// What opens calendar files: its program and its name.
    pub calendar_app: Mutex<Option<(String, String)>>,
}
/// The made-up desktop. Window 1 is in front, on the first of two displays.
pub struct Desk {
    pub screens: Vec<Screen>,
    pub windows: BTreeMap<isize, WindowSeen>,
    pub front: Option<isize>,
    /// No window gets smaller than this.
    pub least: (f64, f64),
    /// Runs as administrator.
    pub locked: BTreeSet<isize>,
    /// Whose windows they are, what they are called and which are minimized. Front to back.
    pub open: Vec<OpenWindow>,
    /// The window an app shows once it is started.
    pub starts: BTreeMap<String, isize>,
    /// The display with the pointer.
    pub pointer_on: Option<i64>,
}
impl Desk {
    /// Puts an app's window behind the others.
    pub fn add(&mut self, window: isize, app: &str, title: &str, frame: Rect) {
        self.windows.insert(window, WindowSeen { frame, is_fullscreen: false, can_move: true, can_resize: true });
        self.open.push(OpenWindow {
            window,
            process: window as u32,
            identities: vec![app.into()],
            app_name: app.into(),
            title: title.into(),
            ..Default::default()
        });
    }
    fn started(&mut self, app: &str) {
        if let Some(window) = self.starts.remove(app) {
            self.add(window, app, "", Rect::new(50.0, 50.0, 640.0, 480.0));
        }
    }
}
impl Default for Desk {
    fn default() -> Self {
        let screen = |id, frame: Rect| Screen { id, frame, visible: Rect { height: frame.height - 40.0, ..frame }, scale: 1.0 };
        let window = WindowSeen { frame: Rect::new(100.0, 100.0, 800.0, 600.0), is_fullscreen: false, can_move: true, can_resize: true };
        Self {
            screens: vec![screen(1, Rect::new(0.0, 0.0, 1600.0, 1000.0)), screen(2, Rect::new(1600.0, 0.0, 1200.0, 840.0))],
            windows: [(1, window)].into(),
            front: Some(1),
            least: (0.0, 0.0),
            locked: BTreeSet::new(),
            open: vec![],
            starts: BTreeMap::new(),
            pointer_on: Some(1),
        }
    }
}
/// The shortcuts someone holds, and those another program has.
#[derive(Default)]
pub struct Keyboard {
    pub held: BTreeMap<String, KeyShortcut>,
    pub taps: BTreeSet<HotKeyBinding>,
    pub taken: BTreeSet<KeyShortcut>,
    pub hyper: Option<HyperSetup>,
    pub refuses_hyper: bool,
    heard: Option<HotKeyWatcher>,
}
struct Center(Arc<Mutex<Keyboard>>);
impl HotKeyCenter for Center {
    fn hold(&self, all: &BTreeMap<String, KeyShortcut>) -> BTreeSet<String> {
        let mut k = self.0.lock().unwrap();
        let (refused, held) = all.clone().into_iter().partition(|(_, s)| k.taken.contains(s));
        k.held = held;
        let refused: BTreeMap<String, KeyShortcut> = refused;
        refused.into_keys().collect()
    }
    fn is_free(&self, shortcut: KeyShortcut) -> bool {
        !self.0.lock().unwrap().taken.contains(&shortcut)
    }
    fn listen(&self, taps: BTreeSet<HotKeyBinding>) {
        self.0.lock().unwrap().taps = taps;
    }
    fn hyper(&self, setup: Option<HyperSetup>) -> bool {
        let mut k = self.0.lock().unwrap();
        k.hyper = setup.filter(|_| !k.refuses_hyper);
        k.hyper == setup
    }
}

impl Fake {
    /// Presses a global shortcut. False when nobody holds it.
    pub fn presses(&self, shortcut: KeyShortcut) -> bool {
        let id = self.keyboard.lock().unwrap().held.iter().find(|h| *h.1 == shortcut).map(|h| h.0.clone());
        id.map(|id| self.key_event(HotKeyEvent::Pressed(id))).is_some()
    }
    pub fn key_event(&self, event: HotKeyEvent) {
        let heard = self.keyboard.lock().unwrap().heard.clone();
        if let Some(heard) = heard {
            heard(event);
        }
    }
    fn outcome(&self) -> Outcome {
        let mut all = self.outcomes.lock().unwrap();
        if all.is_empty() { Outcome::new(Termination::Exited(0)) } else { all.remove(0) }
    }
    fn started(&self, run: &Run) -> std::result::Result<(), Outcome> {
        let failed = |e| Outcome::new(Termination::LaunchFailed(e));
        let folder = commands::folder(run.folder.as_deref(), &self.home_folder()).map_err(failed)?;
        let profile = matches!(run.launch, Launch::PowerShell { loads_profile: true, .. });
        let (text, values) = match &run.launch {
            Launch::PowerShell { text, values, .. } => (text.clone(), values),
            Launch::Program { program, arguments, values, .. } => (format!("{program} {}", arguments.join(" ")), values),
        };
        self.log(format!("run {text} {values:?} in {folder}{}", if profile { " with the profile" } else { "" }));
        Ok(())
    }
}

/// The made-up clipboard.
#[derive(Default)]
pub struct Board {
    pub change: u32,
    pub copy: Copy,
    /// Our own mark, or its app's mark that it is secret.
    pub hidden: bool,
}
type Watchers = Arc<Mutex<Vec<(u64, Arc<Mutex<Box<dyn Fn() + Send>>>)>>>;
struct Watching(u64, Watchers);
impl Drop for Watching {
    fn drop(&mut self) {
        self.1.lock().unwrap().retain(|w| w.0 != self.0);
    }
}

type DiskWatcher = Arc<dyn Fn(Vec<DiskChange>) + Send + Sync>;
type DiskWatchers = Arc<Mutex<Vec<(u64, Vec<String>, DiskWatcher)>>>;
struct WatchingDisk(u64, DiskWatchers);
impl Drop for WatchingDisk {
    fn drop(&mut self) {
        self.1.lock().unwrap().retain(|w| w.0 != self.0);
    }
}

type KeyWatcher = Arc<dyn Fn(Heard) + Send + Sync>;
type KeyWatchers = Arc<Mutex<Option<KeyWatcher>>>;
struct WatchingKeys(KeyWatchers);
impl Drop for WatchingKeys {
    fn drop(&mut self) {
        *self.0.lock().unwrap() = None;
    }
}

impl Fake {
    pub fn hears_keys(&self) -> bool {
        self.keys.lock().unwrap().is_some()
    }
    pub fn hears(&self, what: Heard) {
        let watcher = self.keys.lock().unwrap().clone();
        if let Some(w) = watcher {
            w(what);
        }
    }
    /// Someone types this into the app in front.
    pub fn types(&self, text: &str) {
        for c in text.chars() {
            self.hears(Heard::Key(keywords::Key { text: Some(c.into()), is_down: true, ..Default::default() }));
        }
    }
    /// The roots someone follows right now.
    pub fn watched(&self) -> Vec<String> {
        self.disk.lock().unwrap().iter().flat_map(|w| w.1.clone()).collect()
    }
    pub fn disk_changed(&self, changes: Vec<DiskChange>) {
        let watchers: Vec<_> = self.disk.lock().unwrap().iter().map(|w| w.2.clone()).collect();
        watchers.iter().for_each(|w| w(changes.clone()));
    }
    pub fn sample() -> Self {
        let apps = [
            ("Windows Terminal", "console shell cmd powershell"),
            ("Microsoft Edge", "browser web"),
            ("Visual Studio Code", "editor"),
            ("Calculator", ""),
            ("Calendar", ""),
            ("Notepad", "text editor"),
            ("Paint", "draw image"),
            ("Photos", "pictures"),
            ("Snipping Tool", "screenshot"),
            ("Spotify", "music"),
            ("Task Manager", "processes"),
            ("File Explorer", "files folders"),
        ];
        let apps = apps
            .iter()
            .map(|(name, keywords)| AppInfo {
                id: format!("C:\\ProgramData\\Start Menu\\{name}.lnk"),
                name: name.to_string(),
                target: format!("C:\\ProgramData\\Start Menu\\{name}.lnk"),
                identity: Some(name.to_lowercase()),
                keywords: keywords.split_whitespace().map(str::to_owned).collect(),
                installed_at: Some(1.0),
                ..Default::default()
            })
            .collect();
        let speech = Speech::default();
        speech.microphones.lock().unwrap().push(("built-in".into(), "Microphone Array".into(), false));
        Self {
            speech: Arc::new(speech),
            apps: Mutex::new(apps),
            running: Mutex::new(["microsoft edge", "visual studio code"].map(String::from).into()),
            appearance: Mutex::new(Appearance { dark: true, taskbar_dark: true, transparency: true, accent: Some([76, 194, 255]), ..Default::default() }),
            home: Mutex::new("/nowhere".into()),
            computer: Mutex::new("Study PC".into()),
            sound: Mutex::new(Some((0.5, false))),
            ..Default::default()
        }
    }
    /// Another app copies something.
    pub fn copies(&self, copy: Copy, secret: bool) {
        let mut b = self.board.lock().unwrap();
        *b = Board { change: b.change + 1, copy, hidden: secret };
        drop(b);
        // Called with nothing held: they go on to read this same board.
        let watchers: Vec<_> = self.watchers.lock().unwrap().iter().map(|w| w.1.clone()).collect();
        watchers.iter().for_each(|w| w.lock().unwrap()());
    }
    pub fn copies_text(&self, text: &str) {
        self.copies(Copy { text: Some(text.into()), ..Default::default() }, false);
    }
    pub fn clipboard_now(&self) -> String {
        self.board.lock().unwrap().copy.text.clone().unwrap_or_default()
    }
    pub fn log(&self, call: impl Into<String>) {
        self.calls.lock().unwrap().push(call.into());
    }
    pub fn take_calls(&self) -> Vec<String> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

impl Platform for Fake {
    fn apps(&self, scopes: &[String]) -> Vec<AppInfo> {
        let describe = |p: &std::path::Path| {
            let id = p.to_str()?.to_owned();
            Some(AppInfo { target: id.clone(), name: p.file_stem()?.to_str()?.into(), identity: Some(id.to_lowercase()), id, ..Default::default() })
        };
        crate::scopes::gather(scopes, &self.home_folder(), || self.apps.lock().unwrap().clone(), &|_| None, describe)
    }
    fn settings_pages(&self) -> Vec<AppInfo> {
        [("Display", "display"), ("Sound", "sound"), ("Bluetooth & devices", "bluetooth"), ("Personalization", "personalization")]
            .iter()
            .map(|(name, page)| AppInfo {
                id: format!("ms-settings:{page}"),
                name: name.to_string(),
                target: format!("ms-settings:{page}"),
                ..Default::default()
            })
            .collect()
    }
    fn running(&self) -> HashSet<String> {
        self.running.lock().unwrap().clone()
    }
    fn is_alive(&self, identity: &str) -> bool {
        self.running().contains(identity) || self.background.lock().unwrap().contains(identity)
    }
    fn window_exists(&self, window: isize) -> bool {
        self.open_windows().iter().any(|w| w.window == window)
    }
    fn icon(&self, _: &str, _: u32) -> Option<Vec<u8>> {
        None
    }
    fn open(&self, target: &str) -> Result<()> {
        self.log(format!("open {target}"));
        let apps = self.apps.lock().unwrap();
        if let Some(app) = apps.iter().find(|a| a.target == target).and_then(|a| a.identity.as_ref()) {
            self.desk.lock().unwrap().started(app);
        }
        Ok(())
    }
    fn open_with(&self, target: &str, app: Option<&str>, new_window: bool) -> Result<()> {
        if let Some(app) = app {
            self.desk.lock().unwrap().started(app);
        }
        let app = app.map(|a| format!(" with {a}")).unwrap_or_default();
        self.log(format!("open {target}{app}{}", if new_window { " in a new window" } else { "" }));
        Ok(())
    }
    fn is_installed(&self, app: &str) -> bool {
        self.apps.lock().unwrap().iter().any(|a| a.identity.as_deref() == Some(app))
    }
    fn choose_file(&self, how: &Choose) -> Option<String> {
        let what = if how.folder.is_some() { "a folder" } else { "a file" };
        self.log(format!("choose {}", how.save_as.as_deref().unwrap_or(what)));
        self.chosen.lock().unwrap().clone()
    }
    /// Several are told apart by their lines.
    fn choose_files(&self, _: &ChooseFiles) -> Vec<String> {
        self.log("choose files");
        self.chosen.lock().unwrap().iter().flat_map(|c| c.lines()).map(str::to_owned).collect()
    }
    fn run_command(&self, run: &Run) -> Outcome {
        self.started(run).map_or_else(|e| e, |()| self.outcome())
    }
    fn stream_command(&self, run: &Run, stop: &Stop, printed: &mut dyn FnMut(String)) -> Outcome {
        if let Err(e) = self.started(run) {
            return e;
        }
        self.prints.lock().unwrap().clone().into_iter().for_each(printed);
        while *self.endless.lock().unwrap() && !stop.is_set() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if stop.is_set() { Outcome::new(Termination::Stopped) } else { self.outcome() }
    }
    fn reveal(&self, path: &str) -> Result<()> {
        self.log(format!("reveal {path}"));
        Ok(())
    }
    fn show_app(&self, identity: &str, target: &str) -> Result<()> {
        if !self.running.lock().unwrap().contains(identity) {
            return self.open(target);
        }
        self.log(format!("show {identity}"));
        Ok(())
    }
    fn hide_app(&self, identity: &str) -> Result<()> {
        self.log(format!("hide {identity}"));
        Ok(())
    }
    fn quit(&self, identity: &str, mode: QuitMode) -> Result<()> {
        // Told last, for whoever waits for the word goes on from there.
        if !self.stubborn.lock().unwrap().contains(identity) {
            self.running.lock().unwrap().remove(identity);
        }
        self.log(format!("quit {identity} {mode:?}"));
        Ok(())
    }
    fn system_action(&self, action: SystemAction, front: Option<&FrontApp>) -> system::Answer {
        let front = front.map(|f| format!(" from {}", f.name)).unwrap_or_default();
        self.log(format!("do {}{front}", action.raw()));
        self.answer.lock().unwrap().take().unwrap_or(Ok(match action {
            SystemAction::ToggleMicrophoneMute => Some(Feedback::Microphone { muted: true }),
            SystemAction::EmptyTrash => Some(Feedback::Done("Recycle Bin Emptied".into())),
            SystemAction::EjectAllDisks => Some(Feedback::Nothing("No Disks to Eject".into())),
            _ => None,
        }))
    }
    fn volume(&self) -> std::result::Result<(f64, bool), Failure> {
        self.sound.lock().unwrap().ok_or_else(|| Failure::new("No audio output device is available."))
    }
    fn set_volume(&self, level: f64) -> std::result::Result<(), Failure> {
        let (_, muted) = self.volume()?;
        self.log(format!("volume {level:.2}"));
        *self.sound.lock().unwrap() = Some((level, muted && level == 0.0));
        Ok(())
    }
    fn set_muted(&self, muted: bool) -> std::result::Result<(), Failure> {
        let (level, _) = self.volume()?;
        self.log(format!("muted {muted}"));
        *self.sound.lock().unwrap() = Some((level, muted));
        Ok(())
    }
    fn quit_all_targets(&self) -> Vec<String> {
        let mut all: Vec<_> = self.running.lock().unwrap().iter().cloned().collect();
        all.sort();
        all
    }
    fn front_app(&self) -> Option<FrontApp> {
        self.front.lock().unwrap().clone()
    }
    fn displays(&self) -> Vec<LiveDisplay> {
        let screens = self.desk.lock().unwrap().screens.clone();
        let named = |screen: Screen| LiveDisplay { display: Display { uuid: format!("UUID-{}", screen.id), name: format!("Display {}", screen.id) }, screen };
        screens.into_iter().map(named).collect()
    }
    fn open_windows(&self) -> Vec<OpenWindow> {
        let d = self.desk.lock().unwrap();
        let locked = |w: &isize| d.locked.contains(w).then(|| "Paint runs as administrator, so its window can’t be moved.".to_owned());
        let now = |w: &OpenWindow| {
            let seen = d.windows.get(&w.window)?;
            Some(OpenWindow {
                frame: seen.frame,
                is_fullscreen: seen.is_fullscreen,
                can_move: seen.can_move,
                can_resize: seen.can_resize,
                can_minimize: true,
                blocked: locked(&w.window),
                ..w.clone()
            })
        };
        d.open.iter().filter_map(now).collect()
    }
    fn focus_window(&self, window: isize) -> Result<()> {
        self.log(format!("focus {window}"));
        let mut d = self.desk.lock().unwrap();
        d.front = Some(window);
        if let Some(at) = d.open.iter().position(|w| w.window == window) {
            let w = d.open.remove(at);
            d.open.insert(0, OpenWindow { is_minimized: false, ..w });
        }
        Ok(())
    }
    fn menus(&self, window: isize) -> Result<Vec<Node>> {
        self.log(format!("read menus of {window}"));
        if self.desk.lock().unwrap().locked.contains(&window) {
            return Err(Error("It runs as administrator, so its menus can’t be used.".into()));
        }
        Ok(self.menus.lock().unwrap().clone())
    }
    fn press_menu_item(&self, window: isize, item: &Item) -> Result<bool> {
        self.log(format!("press {} in {window}", item.display_path()));
        let roots = self.menus.lock().unwrap().clone();
        Ok(ajar_core::menu_search::collect(&roots, || false).contains(item))
    }
    fn held_modifiers(&self) -> Modifiers {
        *self.held.lock().unwrap()
    }
    fn minimize_window(&self, window: isize) -> Result<()> {
        self.log(format!("minimize {window}"));
        let mut d = self.desk.lock().unwrap();
        d.open.iter_mut().filter(|w| w.window == window).for_each(|w| w.is_minimized = true);
        Ok(())
    }
    fn restore_window(&self, window: isize) -> Result<()> {
        self.log(format!("restore {window}"));
        let mut d = self.desk.lock().unwrap();
        d.open.iter_mut().filter(|w| w.window == window).for_each(|w| w.is_minimized = false);
        Ok(())
    }
    fn stack_windows(&self, windows: &[isize]) -> Result<()> {
        self.log(format!("stack {windows:?}"));
        let mut d = self.desk.lock().unwrap();
        d.front = windows.first().copied();
        d.open.sort_by_key(|w| windows.iter().position(|s| *s == w.window).unwrap_or(windows.len()));
        Ok(())
    }
    fn display_in_use(&self, under_pointer: bool) -> Option<i64> {
        let d = self.desk.lock().unwrap();
        if under_pointer { d.pointer_on } else { d.screens.first().map(|s| s.id) }
    }
    fn front_window(&self) -> Option<isize> {
        self.desk.lock().unwrap().front
    }
    fn look_at_window(&self, window: isize) -> Result<Option<WindowSeen>> {
        let d = self.desk.lock().unwrap();
        match d.locked.contains(&window) {
            true => Err(Error("Paint runs as administrator, so its window can’t be moved.".into())),
            false => Ok(d.windows.get(&window).copied()),
        }
    }
    fn place_window(&self, window: isize, to: &Place) -> Result<Rect> {
        let mut d = self.desk.lock().unwrap();
        let least = d.least;
        d.open.iter_mut().filter(|w| w.window == window).for_each(|w| w.is_minimized = false);
        let w = d.windows.get_mut(&window).ok_or(Error("That window has gone.".into()))?;
        let size = if to.resizes { (to.frame.width.max(least.0), to.frame.height.max(least.1)) } else { (w.frame.width, w.frame.height) };
        w.frame = to.anchor.place(size.0, size.1, &to.frame);
        if let Some(canvas) = to.canvas {
            w.frame = w.frame.clamped(&canvas);
        }
        let f = w.frame;
        self.log(format!("place {window} at {} {} {} {}{}", f.x, f.y, f.width, f.height, if to.whole { " whole" } else { "" }));
        Ok(f)
    }
    fn set_fullscreen(&self, window: isize, on: bool) -> Result<bool> {
        let mut d = self.desk.lock().unwrap();
        let Some(w) = d.windows.get_mut(&window).filter(|w| w.can_resize) else { return Ok(false) };
        w.is_fullscreen = on;
        self.log(format!("fullscreen {window} {on}"));
        Ok(true)
    }
    fn switch_desktop(&self, next: bool) -> Result<()> {
        self.log(format!("desktop {}", if next { "next" } else { "previous" }));
        Ok(())
    }
    fn watch_clipboard(&self, changed: Box<dyn Fn() + Send>) -> Box<dyn Send> {
        let id = self.watchers.lock().unwrap().last().map_or(1, |w| w.0 + 1);
        self.watchers.lock().unwrap().push((id, Arc::new(Mutex::new(changed))));
        Box::new(Watching(id, self.watchers.clone()))
    }
    fn clipboard_change(&self) -> u32 {
        self.board.lock().unwrap().change
    }
    fn read_clipboard(&self) -> Option<Copy> {
        let b = self.board.lock().unwrap();
        (!b.hidden).then(|| b.copy.clone())
    }
    fn write_clipboard(&self, clip: &Clip, marked: bool) -> Result<u32> {
        if std::mem::take(&mut *self.copy_fails.lock().unwrap()) {
            return Err(Error("The clipboard is busy.".into()));
        }
        let mark = if marked { "write" } else { "copy" };
        let copy = match clip {
            Clip::Text(t) => {
                self.log(format!("{mark} {t}"));
                Copy { text: Some(t.clone()), ..Default::default() }
            }
            Clip::Image { png, .. } => {
                self.log(format!("{mark} an image of {} bytes", png.len()));
                Copy { image: Some(ImageData::Png(png.clone())), ..Default::default() }
            }
            Clip::Html { html, text } => {
                self.log(format!("{mark} html {html}"));
                Copy { text: Some(text.clone()), html: Some(html.clone()), ..Default::default() }
            }
            Clip::File(f) => {
                self.log(format!("{mark} the file {f}"));
                Copy { files: vec![f.clone()], ..Default::default() }
            }
        };
        self.copies(copy, marked);
        Ok(self.clipboard_change())
    }
    fn paste(&self, into: &FrontApp, change: u32) -> Result<()> {
        if let Some(e) = self.paste_fails.lock().unwrap().take() {
            return Err(Error(e));
        }
        if change != self.clipboard_change() {
            return Err(Error("The clipboard changed.".into()));
        }
        self.log(format!("paste into {}", into.name));
        Ok(())
    }
    fn clipboard_text(&self) -> Option<String> {
        self.board.lock().unwrap().copy.text.clone()
    }
    fn watch_keys(&self, heard: KeyWatcher) -> Box<dyn Send> {
        *self.keys.lock().unwrap() = Some(heard);
        Box::new(WatchingKeys(self.keys.clone()))
    }
    fn hotkeys(&self, heard: HotKeyWatcher) -> Box<dyn HotKeyCenter> {
        self.keyboard.lock().unwrap().heard = Some(heard);
        Box::new(Center(self.keyboard.clone()))
    }
    fn key_characters(&self) -> BTreeMap<u16, String> {
        let letters = (0x30..=0x39u8).chain(0x41..=0x5A).map(|k| (k as u16, char::from(k).to_ascii_lowercase()));
        let others = [(0xBA, ';'), (0xBB, '='), (0xBC, ','), (0xBD, '-'), (0xBE, '.'), (0xBF, '/')];
        letters.chain(others).map(|(k, c)| (k, c.into())).collect()
    }
    fn is_secret_field(&self) -> bool {
        *self.secret_field.lock().unwrap()
    }
    fn selected_text(&self, _: &FrontApp, may_copy: bool) -> Option<String> {
        let (text, needs_copy) = self.selection.lock().unwrap().clone();
        if needs_copy && may_copy {
            self.log("copy the selection");
        }
        (!needs_copy || may_copy).then_some(text)
    }
    fn read_selection(&self, _: &FrontApp) -> Selected {
        if let Some(refused) = self.refuses.lock().unwrap().clone() {
            return refused;
        }
        match self.selection.lock().unwrap().clone() {
            (_, true) => Selected::Unreadable,
            (text, _) if text.is_empty() => Selected::Empty,
            (text, _) => Selected::Text(text),
        }
    }
    fn copy_selection(&self, app: &FrontApp) -> Option<String> {
        self.selected_text(app, true).filter(|t| !t.is_empty())
    }
    fn insert_text(&self, into: &FrontApp, what: &Insertion, allowed: &dyn Fn() -> bool) -> Result<bool> {
        if let Some(e) = self.paste_fails.lock().unwrap().take() {
            return Err(Error(e));
        }
        if !allowed() {
            return Ok(false);
        }
        let caret = if what.cursor_from_end > 0 { format!(" back {}", what.cursor_from_end) } else { String::new() };
        let keyword = what.keyword.as_ref().map(|k| format!(" for {k}")).unwrap_or_default();
        self.log(format!("insert {:?}{caret}{keyword} into {}", what.text, into.name));
        Ok(true)
    }
    fn date_style(&self, locale: &str) -> Option<DateStyle> {
        locale.is_empty().then(DateStyle::default)
    }
    fn file_facts(&self, path: &str) -> FileFacts {
        if let Some(f) = self.files.lock().unwrap().get(path) {
            return f.clone();
        }
        FileFacts::read(path)
    }
    fn home_folder(&self) -> String {
        self.home.lock().unwrap().clone()
    }
    fn computer_name(&self) -> String {
        self.computer.lock().unwrap().clone()
    }
    fn folder_id(&self, path: &std::path::Path) -> Option<String> {
        let facts = std::fs::metadata(path).ok().filter(|m| m.is_dir())?;
        #[cfg(unix)]
        let id = std::os::unix::fs::MetadataExt::ino(&facts);
        #[cfg(not(unix))]
        let id = facts.created().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        Some(id.to_string())
    }
    fn watch_folders(&self, roots: &[String], changed: DiskWatcher) -> Box<dyn Send> {
        let mut all = self.disk.lock().unwrap();
        let id = all.last().map_or(1, |w| w.0 + 1);
        all.push((id, roots.to_vec(), changed));
        Box::new(WatchingDisk(id, self.disk.clone()))
    }
    fn recycle(&self, path: &str) -> Result<()> {
        self.log(format!("recycle {path}"));
        let gone = if std::path::Path::new(path).is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
        gone.map_err(|_| Error("It is no longer there.".into()))
    }
    fn app_folders(&self) -> uninstall::Folders {
        let home = self.home_folder();
        let at = |parts: &[&str]| parts.iter().fold(std::path::PathBuf::from(&home), |all, p| all.join(p)).to_string_lossy().into_owned();
        uninstall::Folders {
            data: vec![at(&["AppData", "Roaming"]), at(&["AppData", "Local"])],
            shortcuts: vec![at(&["Desktop"]), at(&["Start Menu"])],
            programs: vec![at(&["Program Files"])],
            windows: at(&["Windows"]),
            home,
        }
    }
    fn registrations(&self) -> Vec<Registration> {
        self.installed.lock().unwrap().clone()
    }
    fn package(&self, identity: &str) -> Option<Registration> {
        self.packages.lock().unwrap().get(identity).cloned()
    }
    fn removal_facts(&self, path: &str) -> uninstall::Facts {
        let Ok(found) = std::fs::symlink_metadata(path) else { return Default::default() };
        uninstall::Facts {
            exists: true,
            is_link: found.is_symlink(),
            is_directory: found.is_dir(),
            is_system: uninstall::is_inside(path, &self.app_folders().windows),
            is_read_only_drive: false,
            may_delete: !self.guarded.lock().unwrap().contains(path),
            bytes: found.len(),
        }
    }
    /// A made-up shortcut is a text file that says where it leads.
    fn link_target(&self, path: &str) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
    fn remove_app(&self, how: &Removal) -> Result<bool> {
        let (Removal::Uninstaller(app) | Removal::Package(app)) = how else { return Ok(true) };
        self.log(format!("remove {} with {}", app.name, app.command().unwrap_or("Windows".into())));
        if *self.refuses_removal.lock().unwrap() {
            return Ok(false);
        }
        if let Some(folder) = &app.folder {
            let _ = std::fs::remove_dir_all(folder);
            self.apps.lock().unwrap().retain(|a| !a.identity.as_ref().is_some_and(|i| uninstall::is_inside(i, folder)));
        }
        self.installed.lock().unwrap().retain(|r| r.key != app.key);
        Ok(true)
    }
    fn show_properties(&self, path: &str) -> Result<()> {
        self.log(format!("properties {path}"));
        Ok(())
    }
    fn pdf_pages(&self, _: &str) -> Option<Vec<(f64, f64)>> {
        None
    }
    fn pdf_page(&self, _: &str, _: u32, _: u32) -> Option<Vec<u8>> {
        None
    }
    fn thumbnail(&self, path: &str, _: u32) -> Option<Vec<u8>> {
        path.ends_with(".png").then(|| std::fs::read(path).ok()).flatten()
    }
    fn volatile_folders(&self) -> (Vec<String>, Option<String>) {
        (vec!["C:\\Temp\\".into()], Some("C:\\Packages".into()))
    }
    fn recognize_text(&self, path: &str, _: bool) -> Result<String> {
        self.log(format!("read {path}"));
        self.words.lock().unwrap().get(path).cloned().ok_or_else(|| Error("unreadable".into()))
    }
    fn idle_seconds(&self) -> f64 {
        *self.idle.lock().unwrap()
    }
    fn appearance(&self) -> Appearance {
        self.appearance.lock().unwrap().clone()
    }
    fn installed_update(&self, folder: &std::path::Path, version: &str) {
        self.log(format!("installed update {} {version}", folder.display()));
    }
    fn is_administrator(&self) -> bool {
        false
    }
    fn allows_device(&self, name: &str) -> bool {
        !self.refused_devices.lock().unwrap().iter().any(|d| d == name)
    }
    fn hyper_conflicts(&self, _: u16) -> crate::HyperConflicts {
        self.log("look for conflicts");
        self.conflicts.lock().unwrap().clone()
    }
    fn programs(&self) -> Vec<String> {
        self.programs.lock().unwrap().clone()
    }
    fn end_program(&self, start: &str) -> Result<()> {
        self.log(format!("end {start}"));
        self.programs.lock().unwrap().retain(|p| !p.to_lowercase().starts_with(start));
        Ok(())
    }
    fn starts_at_login(&self) -> bool {
        *self.at_login.lock().unwrap()
    }
    fn register_links(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
    fn handles_links(&self, scheme: &str) -> bool {
        self.schemes.lock().unwrap().contains(scheme)
    }
    fn browsers(&self) -> Vec<(String, String)> {
        [("c:\\firefox\\firefox.exe", "Firefox"), ("c:\\edge\\msedge.exe", "Microsoft Edge")].map(|(i, n)| (i.into(), n.into())).into()
    }
    fn borrow_links(&self, scheme: &str, _: &str, on: bool) -> Result<()> {
        self.log(format!("borrow {scheme} {on}"));
        Ok(())
    }
    fn fetch_file(&self, url: &str, _: u64, _: &std::sync::atomic::AtomicBool) -> std::result::Result<Vec<u8>, NetError> {
        self.log(format!("fetch file {url}"));
        self.pages.lock().unwrap().get(url).cloned().ok_or(NetError::Offline)
    }
    fn save_file(
        &self,
        url: &str,
        to: &std::path::Path,
        most: u64,
        stop: &std::sync::atomic::AtomicBool,
        came: &mut dyn FnMut(u64),
    ) -> std::result::Result<(), NetError> {
        let all = self.fetch_file(url, most, stop)?;
        let half = all.len() / 2;
        came(half as u64);
        while self.speech.waits.load(std::sync::atomic::Ordering::SeqCst) {
            if stop.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(NetError::Failed);
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        came(all.len() as u64);
        std::fs::write(to, all).map_err(|_| NetError::Failed)
    }
    fn wait_for_release(&self, _: KeyShortcut, given_up: &dyn Fn() -> bool) {
        while self.speech.is_held.load(std::sync::atomic::Ordering::SeqCst) && !given_up() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    fn microphones(&self) -> Vec<(String, String)> {
        self.speech.microphones.lock().unwrap().iter().map(|m| (m.0.clone(), m.1.clone())).collect()
    }
    fn listen(&self, microphone: Option<&str>, heard: crate::speech::Listener) -> Result<Box<dyn crate::speech::Microphone>> {
        let all = self.speech.microphones.lock().unwrap().clone();
        let found = all.iter().find(|m| microphone.is_none_or(|id| id == m.0)).ok_or(Error("No microphone is available.".into()))?;
        self.log(format!("listen to {}", found.1));
        *self.speech.listener.lock().unwrap() = Some(heard);
        Ok(Box::new(Recording(self.speech.clone(), found.2)))
    }
    fn sound_output(&self, id: Option<&str>) -> Option<Box<dyn crate::speech::SoundOutput>> {
        let all = self.speech.outputs.lock().unwrap();
        let found = all.iter().find(|o| id.is_none_or(|id| id == o.0))?;
        Some(Box::new(Output(self.speech.clone(), found.0.clone())))
    }
    fn play(&self, wave: &'static [u8]) {
        self.log(format!("play {}", wave.len()));
    }
    fn transcriber(&self) -> Result<Arc<dyn crate::speech::Transcriber>> {
        self.log("start listening program".to_owned());
        Ok(Arc::new(Listens(self.speech.clone(), Default::default())))
    }
    fn text_around_caret(&self, _: &FrontApp) -> Option<(String, String)> {
        self.speech.around.lock().unwrap().clone()
    }
    fn ask(&self, ask: &crate::web::Ask, stop: &Stop, heard: &mut dyn FnMut(&crate::web::Head, &[u8]) -> bool) -> std::result::Result<crate::web::Head, NetError> {
        self.asked.lock().unwrap().push(ask.clone());
        // A stand-in that a test started really runs.
        if ask.url.starts_with("http://127.0.0.1:") && !self.answers.lock().unwrap().contains_key(&ask.url) {
            return crate::web::ask(&crate::web::local_agent(), ask, stop, heard);
        }
        let answer = {
            let mut all = self.answers.lock().unwrap();
            // An address with words after it answers only what holds them.
            let said = String::from_utf8_lossy(&ask.body);
            let own = all.keys().find(|k| k.split_once(' ').is_some_and(|(url, words)| url == ask.url && said.contains(words))).cloned();
            match all.get_mut(&own.unwrap_or(ask.url.clone())) {
                Some(left) if left.len() > 1 => left.remove(0),
                Some(left) => left.first().cloned().ok_or(NetError::Unreachable)?,
                None => self.any_answer.lock().unwrap().clone().ok_or(NetError::Unreachable)?,
            }
        };
        let head = crate::web::Head { status: answer.status, headers: answer.headers };
        let mut is_wanted = heard(&head, &[]);
        for piece in &answer.pieces {
            is_wanted = is_wanted && !stop.is_set() && heard(&head, piece.as_bytes());
        }
        while answer.hangs && is_wanted && !stop.is_set() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        if stop.is_set() { Err(NetError::Failed) } else { Ok(head) }
    }
    fn secret(&self, name: &str) -> Option<String> {
        self.secrets.lock().unwrap().get(name).cloned()
    }
    fn set_secret(&self, name: &str, secret: Option<&str>) -> Result<()> {
        let mut all = self.secrets.lock().unwrap();
        match secret {
            Some(s) => drop(all.insert(name.into(), s.into())),
            None => drop(all.remove(name)),
        }
        Ok(())
    }
    fn tool(&self, name: &str, folders: &[String]) -> Option<PathBuf> {
        match self.tools.lock().unwrap().get(name) {
            Some(known) => known.clone(),
            None => process::find(name, folders),
        }
    }
    fn selected_files(&self, _: &FrontApp) -> Option<Vec<String>> {
        self.selected.lock().unwrap().clone()
    }
    fn opener(&self, path: &str) -> Option<(String, String)> {
        if path.ends_with(".ics") {
            return self.calendar_app.lock().unwrap().clone();
        }
        path.ends_with(".txt").then(|| ("C:\\Windows\\notepad.exe".into(), "Notepad".into()))
    }
    fn set_starts_at_login(&self, on: bool) -> Result<()> {
        if self.login_is_locked.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(Error("Access is denied.".into()));
        }
        *self.at_login.lock().unwrap() = on;
        Ok(())
    }
    fn input_layouts(&self) -> Vec<(String, String)> {
        [("04090409", "English (United States) – US"), ("04070407", "German (Germany) – German")].map(|(i, t)| (i.into(), t.into())).into()
    }
    fn switch_input_layout(&self, to: &str, only_from: Option<&str>) -> Option<String> {
        let mut now = self.layout.lock().unwrap();
        if *now == to || only_from.is_some_and(|from| from != *now) {
            return None;
        }
        self.log(format!("layout {to}"));
        Some(std::mem::replace(&mut now, to.into()))
    }
    fn region(&self) -> Region {
        self.region.lock().unwrap().clone()
    }
    fn download(&self, url: &str, _: std::time::Duration) -> std::result::Result<Vec<u8>, NetError> {
        self.log(format!("download {url}"));
        self.pages.lock().unwrap().get(url).cloned().ok_or(NetError::Offline)
    }
    fn fetch(&self, f: &Fetch) -> std::result::Result<Reply, NetError> {
        self.log(format!("fetch {}{}", f.url, f.if_modified_since.as_ref().map(|s| format!(" since {s}")).unwrap_or_default()));
        if let Some(reply) = self.replies.lock().unwrap().get(&f.url) {
            return Ok(reply.clone());
        }
        let page = self.pages.lock().unwrap().get(&f.url).cloned();
        page.map(|body| Reply { status: 200, body, ..Default::default() }).ok_or(NetError::Offline)
    }
    fn counters(&self, of: &BTreeSet<Widget>) -> Counters {
        self.log(format!("counters {}", of.iter().map(Widget::raw).collect::<Vec<_>>().join(" ")));
        let time = crate::clock();
        // Something for the graphs to draw.
        let (tick, wave) = ((time * 1000.0) as u32, (time / 3.0).sin() * 0.3 + 0.4);
        Counters {
            time,
            cpu: of.contains(&Widget::Cpu).then(|| CpuTicks { user: tick / 4, system: tick / 8, idle: tick / 8 * 5 }),
            memory: of.contains(&Widget::Memory).then(|| Memory { used: (wave * 16e9) as u64, total: 16 << 30 }),
            links: of.contains(&Widget::Network).then(|| {
                let link = Link { received: (time * 900_000.0) as u64, sent: (time * 120_000.0) as u64 };
                [(1, link)].into()
            }),
        }
    }
    fn media_session(&self) -> Option<Session> {
        self.log("media session");
        self.playing.lock().unwrap().clone()
    }
    fn media_artwork(&self) -> Option<Vec<u8>> {
        self.log("media artwork");
        self.cover.lock().unwrap().clone()
    }
    fn control_media(&self, track: &Track, command: Command) -> Result<()> {
        self.log(format!("media {command:?} {}", track.title));
        if let Some(s) = self.playing.lock().unwrap().as_mut().filter(|_| command == Command::Toggle) {
            s.playing = !s.playing;
        }
        Ok(())
    }
    fn now(&self) -> f64 {
        self.clock.lock().unwrap().unwrap_or_else(|| {
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
        })
    }
}
