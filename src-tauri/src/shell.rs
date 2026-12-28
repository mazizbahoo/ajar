//! Joins the core to Windows. The core's lock is never taken on the main thread: windows report to a
//! worker, and the core answers by posting back, so neither can wait for the other.

use crate::windows_::{in_front, Dialog, Front, Hud, Overlay, Palette, Preview};
use crate::notes::NotesWindow;
use crate::{drag, drop, framed, intro, tray};
use ajar_app::ai::gauge::Gauge;
use ajar_app::calendar::icon::TrayIcon as Meeting;
use ajar_app::extensions::TrayItem;
use ajar_app::updates::Origin;
use ajar_core::updates::{public_key, Channel as Line};
use ajar_app::deep_links::link_in;
use ajar_app::view::Look;
use ajar_app::{App, DataDir, Drag, Host, Intro, PaletteFrame, Window};
use ajar_platform::windows::Windows;
use ajar_platform::{Appearance, Platform};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::http::Response;
use tauri::ipc::Channel;
use tauri::tray::TrayIcon;
use tauri::{AppHandle, DragDropEvent, Manager, State, WebviewWindow, WindowEvent};

type Job = Box<dyn FnOnce(&Arc<App>) + Send>;
/// How long a readout's window, or the preview's, waits for the next one.
const KEEP_HUD: Duration = Duration::from_secs(10);
/// A palette nobody opened for this long gives its memory back.
/// The driven app sleeps when it is told to, for some steps take longer than that.
const SLEEP_AFTER: Duration = Duration::from_secs(if cfg!(feature = "drive") { 3600 } else { 120 });
/// Sooner than that a hidden palette gives back what it can rebuild.
const REST_AFTER: Duration = Duration::from_secs(10);

pub struct Shell {
    handle: AppHandle,
    app: OnceLock<Arc<App>>,
    jobs: Sender<Job>,
    channels: Mutex<HashMap<String, Channel<Value>>>,
    /// What windows still being made will want first.
    waiting: Mutex<HashMap<&'static str, Value>>,
    translucent: AtomicBool,
    animated: AtomicBool,
    dark: AtomicBool,
    taskbar_dark: AtomicBool,
    /// Moves on every show and hide, so a delayed step can tell it is out of date.
    visit: AtomicU64,
    /// Moves with every readout, so a window that was about to go stays for the next one.
    readouts: AtomicU64,
    /// The same for the previews of rooms.
    previews: AtomicU64,
    /// And with every height the note's window is to take.
    fits: AtomicU64,
    /// And with every panel an icon opened.
    flyouts: AtomicU64,
    /// And with every step of a Quick Action's panel.
    results: AtomicU64,
    /// And with every word to the camera's window.
    shots: AtomicU64,
    /// And with every phase of a dictation.
    dictations: AtomicU64,
    noting: AtomicBool,
    /// The icon it hangs from, in the screen's own pixels.
    anchor: Mutex<[f64; 4]>,
}

thread_local! {
    /// The main thread's own: windows and the glass behind them.
    static PALETTE: RefCell<Option<Palette>> = const { RefCell::new(None) };
    static HUD: RefCell<Option<Hud>> = const { RefCell::new(None) };
    static PREVIEW: RefCell<Option<Preview>> = const { RefCell::new(None) };
    static DIALOG: RefCell<Option<Dialog>> = const { RefCell::new(None) };
    static QUICK_LOOK: RefCell<Option<Dialog>> = const { RefCell::new(None) };
    static FLYOUT: RefCell<Option<Dialog>> = const { RefCell::new(None) };
    static QUICK_ACTION: RefCell<Option<Dialog>> = const { RefCell::new(None) };
    static CAMERA: RefCell<Option<Dialog>> = const { RefCell::new(None) };
    static DICTATION: RefCell<Option<Dialog>> = const { RefCell::new(None) };
    static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    static NOTES: RefCell<Option<NotesWindow>> = const { RefCell::new(None) };
    /// Of extension commands, by the item's id, with what each shows.
    static COMMAND_TRAYS: RefCell<tray::Commands> = RefCell::default();
    static NOTES_TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
    static CALENDAR_TRAY: RefCell<Option<(TrayIcon, Meeting)>> = const { RefCell::new(None) };
    static USAGE_TRAY: RefCell<Option<(TrayIcon, Gauge)>> = const { RefCell::new(None) };
}

/// Hands the main thread's palette to `f`, waking it first if it slept.
fn with_palette(handle: &AppHandle, wake: bool, f: impl FnOnce(&mut Palette)) {
    let mut taken = PALETTE.with(|p| p.borrow_mut().take());
    if taken.is_none() && wake {
        taken = Palette::new(handle).map_err(|e| eprintln!("palette: {e}")).ok();
    }
    // Out of its cell meanwhile: showing a window re-enters this thread with its events.
    if let Some(mut palette) = taken {
        f(&mut palette);
        PALETTE.with(|p| *p.borrow_mut() = Some(palette));
    }
}

/// Out of its cell while it is used: moving a window re-enters this thread with its events.
fn with_notes(f: impl FnOnce(&mut NotesWindow)) {
    if let Some(mut notes) = NOTES.with(|n| n.borrow_mut().take()) {
        f(&mut notes);
        NOTES.with(|n| *n.borrow_mut() = Some(notes));
    }
}
fn open_notes(s: &Arc<Shell>, w: Window) {
    let mut behind = None;
    with_palette(&s.handle, false, |p| behind = p.window.hwnd().ok().zip(p.behind));
    if s.handle.get_webview_window("notes").is_none() {
        match NotesWindow::new(&s.handle, &w) {
            Ok(made) => NOTES.with(|n| *n.borrow_mut() = Some(made)),
            Err(e) => return eprintln!("notes: {e}"),
        }
    }
    let translucent = s.translucent.load(Ordering::SeqCst);
    with_notes(|n| n.show(behind, translucent));
}
/// While the user pulls at an edge, the height waits.
fn fit_notes(s: &Arc<Shell>, height: Option<f64>, room: f64) {
    let turn = s.fits.fetch_add(1, Ordering::SeqCst) + 1;
    let mut waits = false;
    with_notes(|n| waits = !n.fit(height, room));
    if waits {
        s.after(Duration::from_millis(80), move |s| {
            if s.fits.load(Ordering::SeqCst) == turn {
                fit_notes(s, height, room);
            }
        });
    }
}

impl Shell {
    /// Runs on the worker, in order.
    pub fn later(&self, job: impl FnOnce(&Arc<App>) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
    }
    /// Where the icon is that was just clicked.
    pub fn anchor_flyout(&self, icon: [f64; 4]) {
        *self.anchor.lock().unwrap() = icon;
    }
    pub fn palette_crossed(self: &Arc<Self>, scale: f64) {
        self.on_main(move |s| with_palette(&s.handle, false, |p| p.rescale(scale, s.translucent.load(Ordering::SeqCst))));
    }
    fn on_main(self: &Arc<Self>, f: impl FnOnce(&Arc<Shell>) + Send + 'static) {
        let shell = self.clone();
        let _ = self.handle.run_on_main_thread(move || f(&shell));
    }
    fn after(self: &Arc<Self>, wait: Duration, f: impl FnOnce(&Arc<Shell>) + Send + 'static) {
        let shell = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            shell.on_main(f);
        });
    }
}

/// What the core holds. A separate type, because the core must not keep the shell's app alive.
struct Bridge(Arc<Shell>);

impl Host for Bridge {
    fn emit(&self, window: &str, event: &str, payload: Value) {
        let message = json!({ "event": event, "payload": payload });
        if window == "hud" {
            return overlay_window(&self.0, "hud", message);
        }
        if window == "preview" {
            return preview(&self.0, message);
        }
        if window == "dialog" {
            return overlay_window(&self.0, "dialog", message);
        }
        if let Some(label) = ["flyout", "quickaction", "camera", "dictation"].into_iter().find(|l| *l == window && event != "levels") {
            // Kept for good only while the core has something in it.
            let is_there = self.0.channels.lock().unwrap().contains_key(label) || self.0.waiting.lock().unwrap().contains_key(label);
            if is_there || !message["payload"].is_null() {
                overlay_window(&self.0, label, message);
            }
            return;
        }
        if window == "quicklook" {
            // Nothing to close where nothing was opened.
            if message["payload"].is_null() && !self.0.channels.lock().unwrap().contains_key("quicklook") {
                self.0.waiting.lock().unwrap().entry("quicklook").and_modify(|m| *m = message);
                return;
            }
            return overlay_window(&self.0, "quicklook", message);
        }
        let channels = self.0.channels.lock().unwrap();
        for (_, channel) in channels.iter().filter(|(label, _)| window == "*" || *label == window) {
            let _ = channel.send(message.clone());
        }
    }
    fn show_palette(&self, frame: PaletteFrame) {
        self.0.visit.fetch_add(1, Ordering::SeqCst);
        self.0.on_main(move |s| {
            let (translucent, animated) = (s.translucent.load(Ordering::SeqCst), s.animated.load(Ordering::SeqCst));
            with_palette(&s.handle, true, |p| {
                p.rest(false);
                p.show(frame, translucent, animated);
            });
        });
    }
    fn hide_palette(&self, restore_focus: bool) {
        let visit = self.0.visit.fetch_add(1, Ordering::SeqCst) + 1;
        self.0.on_main(move |s| {
            let animated = s.animated.load(Ordering::SeqCst);
            with_palette(&s.handle, false, |p| p.leave(restore_focus, animated));
            let current = move |s: &Arc<Shell>| s.visit.load(Ordering::SeqCst) == visit;
            s.after(Duration::from_millis(if animated { 130 } else { 0 }), move |s| {
                if current(s) {
                    with_palette(&s.handle, false, |p| drop(p.window.hide()));
                }
            });
            s.after(REST_AFTER, move |s| {
                if current(s) {
                    with_palette(&s.handle, false, |p| p.rest(true));
                }
            });
            s.after(SLEEP_AFTER, move |s| {
                if current(s) {
                    sleep(s);
                }
            });
        });
    }
    fn resize_palette(&self, frame: PaletteFrame) {
        self.0.on_main(move |s| {
            let translucent = s.translucent.load(Ordering::SeqCst);
            with_palette(&s.handle, false, |p| p.resize(frame, translucent));
        });
    }
    fn open_window(&self, window: Window) {
        self.0.on_main(move |s| {
            if window.name == "notes" {
                return open_notes(s, window);
            }
            if let Err(e) = framed::open(&s.handle, window, s.dark.load(Ordering::SeqCst)) {
                eprintln!("window: {e}");
            }
        });
    }
    fn introduce(&self, step: Intro) -> bool {
        self.0.on_main(move |s| {
            let done = match step {
                Intro::Prepare(window) => framed::make(&s.handle, window, s.dark.load(Ordering::SeqCst), false),
                Intro::Play { x, y } => intro::play(&s.handle, x, y),
                Intro::Reveal => s.handle.get_webview_window("onboarding").map_or(Ok(()), |w| framed::raise(&w)),
                Intro::End => {
                    intro::end(&s.handle);
                    s.channels.lock().unwrap().remove(intro::LABEL);
                    Ok(())
                }
            };
            if let Err(e) = done {
                eprintln!("opening: {e}");
            }
        });
        true
    }
    fn has_focus(&self, name: &str) -> bool {
        match name {
            "chat" => framed::CHATTING.load(Ordering::SeqCst),
            "notes" => self.0.noting.load(Ordering::SeqCst),
            _ => false,
        }
    }
    fn close_window(&self, name: &str) {
        let name = name.to_owned();
        self.0.on_main(move |s| {
            if let Some(w) = s.handle.get_webview_window(&name) {
                let _ = w.close();
            }
        });
    }
    fn look_changed(&self, look: &Look, appearance: &Appearance) {
        self.0.translucent.store(look.translucent, Ordering::SeqCst);
        self.0.animated.store(look.animations, Ordering::SeqCst);
        let dark = look.dark;
        self.0.dark.store(dark, Ordering::SeqCst);
        let (translucent, taskbar_dark) = (look.translucent, appearance.taskbar_dark);
        self.0.on_main(move |s| {
            with_palette(&s.handle, false, |p| {
                p.set_translucent(translucent);
                if let Some(frame) = p.frame.clone() {
                    p.resize(frame, translucent);
                }
            });
            with_notes(|n| n.set_translucent(translucent));
            for window in framed::LABELS.iter().filter_map(|l| s.handle.get_webview_window(l)) {
                framed::dress(&window, dark);
            }
            TRAY.with(|t| {
                if let Some(t) = &*t.borrow() {
                    tray::follow_taskbar(t, taskbar_dark);
                }
            });
            NOTES_TRAY.with(|t| t.borrow().as_ref().map(|t| t.set_icon(Some(tray::notes_icon(taskbar_dark)))));
            CALENDAR_TRAY.with(|t| t.borrow().as_ref().map(|(t, m)| t.set_icon(Some(tray::calendar_icon(m, taskbar_dark)))));
            USAGE_TRAY.with(|t| t.borrow().as_ref().map(|(t, g)| t.set_icon(Some(tray::usage_icon(g, taskbar_dark)))));
            s.taskbar_dark.store(taskbar_dark, Ordering::SeqCst);
        });
    }
    fn show_tray(&self, on: bool) {
        self.0.on_main(move |_| {
            TRAY.with(|t| t.borrow().as_ref().map(|t| t.set_visible(on)));
        });
    }
    fn show_notes_tray(&self, on: bool) {
        self.0.on_main(move |s| {
            let is_there = NOTES_TRAY.with(|t| t.borrow().is_some());
            if on && !is_there {
                match tray::create_notes(&s.handle, s, s.taskbar_dark.load(Ordering::SeqCst)) {
                    Ok(icon) => NOTES_TRAY.with(|t| *t.borrow_mut() = Some(icon)),
                    Err(e) => eprintln!("notes tray: {e}"),
                }
            } else if !on && is_there {
                s.handle.remove_tray_by_id("notes");
                NOTES_TRAY.with(|t| t.borrow_mut().take());
            }
        });
    }
    fn show_calendar_tray(&self, now: Option<Meeting>) {
        self.0.on_main(move |s| {
            let dark = s.taskbar_dark.load(Ordering::SeqCst);
            let Some(now) = now else {
                s.handle.remove_tray_by_id("calendar");
                return CALENDAR_TRAY.with(|t| drop(t.borrow_mut().take()));
            };
            CALENDAR_TRAY.with(|cell| {
                let mut cell = cell.borrow_mut();
                if let Some((icon, was)) = &mut *cell {
                    let _ = icon.set_icon(Some(tray::calendar_icon(&now, dark)));
                    let _ = icon.set_tooltip(Some(tray::tip(&now.tip)));
                    *was = now;
                } else {
                    match tray::create_calendar(&s.handle, s, &now, dark) {
                        Ok(icon) => *cell = Some((icon, now)),
                        Err(e) => eprintln!("calendar tray: {e}"),
                    }
                }
            });
        });
    }
    fn show_usage_tray(&self, gauge: Option<Gauge>) {
        self.0.on_main(move |s| {
            let dark = s.taskbar_dark.load(Ordering::SeqCst);
            let Some(gauge) = gauge else {
                s.handle.remove_tray_by_id("usage");
                return USAGE_TRAY.with(|t| drop(t.borrow_mut().take()));
            };
            USAGE_TRAY.with(|cell| {
                let mut cell = cell.borrow_mut();
                if let Some((icon, now)) = &mut *cell {
                    let _ = icon.set_icon(Some(tray::usage_icon(&gauge, dark)));
                    let _ = icon.set_tooltip(Some(&gauge.tip));
                    *now = gauge;
                } else {
                    match tray::create_usage(&s.handle, s, &gauge, dark) {
                        Ok(icon) => *cell = Some((icon, gauge)),
                        Err(e) => eprintln!("usage tray: {e}"),
                    }
                }
            });
        });
    }
    fn show_command_trays(&self, items: Vec<TrayItem>) {
        self.0.on_main(move |s| COMMAND_TRAYS.with(|t| tray::sync_commands(&s.handle, s, &mut t.borrow_mut(), &items)));
    }
    fn fit_notes(&self, height: Option<f64>, room: f64) {
        self.0.on_main(move |s| fit_notes(s, height, room));
    }
    fn corner_notes(&self) {
        self.0.on_main(|s| {
            let steps = if s.animated.load(Ordering::SeqCst) { 11 } else { 1 };
            let mut way = vec![];
            with_notes(|n| way = n.way_to_corner(steps));
            for (i, at) in way.into_iter().enumerate() {
                s.after(Duration::from_millis(16 * i as u64), move |_| with_notes(|n| n.stand(at)));
            }
        });
    }
    fn drag(&self, what: Drag) {
        self.0.on_main(move |s| {
            let owner = s.handle.get_webview_window("palette").and_then(|w| w.hwnd().ok());
            // Windows follows the pointer in here until the button is let go.
            let landed = drop::hand_over(owner, &what).unwrap_or(false);
            s.later(move |app| app.with(|c| c.drag_ended(landed)));
        });
    }
    fn share(&self, path: String) {
        // Windows hands the file over on a thread of its own, which the main thread must not wait for.
        let shell = self.0.clone();
        std::thread::spawn(move || {
            let item = crate::share::item(&path);
            shell.on_main(move |s| {
                let owner = s.handle.get_webview_window("palette").and_then(|w| w.hwnd().ok());
                let shown = item.and_then(|i| crate::share::show(owner.unwrap_or_default(), i));
                if shown.is_err() {
                    s.later(|app| app.with(|c| c.report(&ajar_core::tr!("Windows could not open its share window."))));
                }
            });
        });
    }
    fn records_keys(&self, on: bool) {
        framed::RECORDING.store(on, Ordering::SeqCst);
    }
    fn quit(&self) {
        self.leave(false);
    }
    fn relaunch(&self) {
        self.leave(true);
    }
}
impl Bridge {
    /// The worker writes what is unsaved, then the main loop ends.
    fn leave(&self, again: bool) {
        let handle = self.0.handle.clone();
        self.0.later(move |app| {
            for window in framed::LABELS.iter().filter_map(|l| handle.get_webview_window(l)) {
                if let Some(frame) = framed::frame(&window) {
                    app.with(|c| c.window_moved(window.label(), frame));
                }
            }
            let (tx, rx) = channel();
            let _ = handle.run_on_main_thread(move || {
                let mut frame = None;
                with_notes(|n| frame = n.frame());
                let _ = tx.send(frame);
            });
            if let Ok(Some(frame)) = rx.recv_timeout(Duration::from_secs(1)) {
                app.with(|c| c.window_moved("notes", frame));
            }
            app.bring_back_parked_windows();
            app.stop_dictation();
            app.flush();
            app.platform().leave_fullscreens();
            app.let_go_of_keys();
            app.install_staged_update();
            if again {
                // The new one would find this one still there and step back.
                tauri_plugin_single_instance::destroy(&handle);
                // Without the link that may have started this one, which would run once more.
                let quietly = std::env::args().filter(|a| a == "--background");
                let begun = tauri::process::current_binary(&handle.env()).and_then(|p| std::process::Command::new(p).args(quietly).spawn());
                if let Err(e) = begun {
                    eprintln!("relaunch: {e}");
                }
            }
            handle.exit(0);
        });
    }
}

/// Readouts and questions get their windows when there is something to show, so an idle app keeps none.
fn overlay_window(shell: &Arc<Shell>, label: &'static str, message: Value) {
    let channels = shell.channels.lock().unwrap();
    if label == "hud" {
        shell.readouts.fetch_add(1, Ordering::SeqCst);
    }
    if label == "flyout" {
        shell.flyouts.fetch_add(1, Ordering::SeqCst);
    }
    if label == "quickaction" {
        shell.results.fetch_add(1, Ordering::SeqCst);
    }
    if label == "camera" {
        shell.shots.fetch_add(1, Ordering::SeqCst);
    }
    if label == "dictation" {
        shell.dictations.fetch_add(1, Ordering::SeqCst);
    }
    if let Some(channel) = channels.get(label) {
        let _ = channel.send(message);
        return;
    }
    // Kept for the window being made, which takes it as soon as it listens.
    let making = shell.waiting.lock().unwrap().insert(label, message).is_some();
    if !making {
        shell.on_main(move |s| match label {
            "hud" => {
                let made = Hud::new(&s.handle).map_err(|e| not_made(s, label, e)).ok();
                HUD.with(|h| *h.borrow_mut() = made);
            }
            "preview" => {
                let made = Preview::new(&s.handle).map_err(|e| not_made(s, label, e)).ok();
                PREVIEW.with(|p| *p.borrow_mut() = made);
            }
            _ => {
                let made = Dialog::new(&s.handle, label).map_err(|e| not_made(s, label, e)).ok();
                cell(label).with(|d| *d.borrow_mut() = made);
            }
        });
    }
}
/// The core doesn't know where the palette is, so that is added on the way. Everything takes that same way,
/// or a farewell could overtake what it ends.
fn preview(shell: &Arc<Shell>, mut message: Value) {
    shell.previews.fetch_add(1, Ordering::SeqCst);
    shell.on_main(move |s| {
        let leaves = !message["payload"]["leaves"].is_null();
        with_palette(&s.handle, false, |p| {
            if let Some((at, f)) = p.corner().zip(p.frame.clone()).filter(|_| !leaves) {
                let px = |v: f64| v * p.scale;
                message["payload"]["avoid"] = json!([[px(at.x), px(at.y)], [px(f.width), px(f.height)]]);
            }
        });
        let shell = s.clone();
        s.later(move |_| {
            let is_there = shell.channels.lock().unwrap().contains_key("preview") || shell.waiting.lock().unwrap().contains_key("preview");
            if !leaves || is_there {
                overlay_window(&shell, "preview", message);
            }
        });
    });
}
/// Without this the next message would wait for a window that never comes.
fn not_made(s: &Arc<Shell>, label: &str, e: tauri::Error) {
    eprintln!("{label}: {e}");
    s.waiting.lock().unwrap().remove(label);
}
/// Out of its cell while it is used: showing a window re-enters this thread with its events.
fn with_dialog(label: &str, f: impl FnOnce(&mut Dialog)) {
    if let Some(mut dialog) = cell(label).with(|d| d.borrow_mut().take()) {
        f(&mut dialog);
        cell(label).with(|d| *d.borrow_mut() = Some(dialog));
    }
}
fn cell(label: &str) -> &'static std::thread::LocalKey<RefCell<Option<Dialog>>> {
    match label {
        "quicklook" => &QUICK_LOOK,
        "flyout" => &FLYOUT,
        "quickaction" => &QUICK_ACTION,
        "camera" => &CAMERA,
        "dictation" => &DICTATION,
        _ => &DIALOG,
    }
}

fn sleep(s: &Arc<Shell>) {
    s.channels.lock().unwrap().remove("palette");
    if let Some(p) = PALETTE.with(|p| p.borrow_mut().take()) {
        let _ = p.window.destroy();
    }
    for label in ["dialog", "quicklook"] {
        // A question someone is still reading stays; the next sleep takes its window.
        if cell(label).with(|d| d.borrow().as_ref().is_some_and(|d| d.shown)) {
            continue;
        }
        s.channels.lock().unwrap().remove(label);
        if let Some(d) = cell(label).with(|d| d.borrow_mut().take()) {
            let _ = d.window.destroy();
        }
    }
}

#[tauri::command(async)]
fn call(window: WebviewWindow, shell: State<'_, Arc<Shell>>, command: String, args: Value) -> Result<Value, String> {
    // Two minutes are too long to wait for in a test.
    #[cfg(feature = "drive")]
    if command == "drive.sleep" {
        shell.inner().on_main(sleep);
        return Ok(Value::Null);
    }
    #[cfg(feature = "drive")]
    if command == "drive.dictate" {
        if let Some(app) = shell.app.get() {
            app.with(|c| c.perform(ajar_core::hotkeys::HotKeyAction::Dictation));
        }
        return Ok(Value::Null);
    }
    let app = shell.app.get().ok_or(concat!(ajar_core::brand!(), " is still starting."))?;
    app.handle(window.label(), &command, args)
}

#[tauri::command]
fn subscribe(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    // Held throughout, so nothing falls between what waited and what comes next.
    let mut channels = shell.channels.lock().unwrap();
    if let Some(message) = shell.waiting.lock().unwrap().remove(window.label()) {
        let _ = channel.send(message);
    }
    channels.insert(window.label().into(), channel);
}

/// An overlay tells how large it came out, that it is leaving, or that it has gone.
#[tauri::command]
fn overlay(window: WebviewWindow, shell: State<'_, Arc<Shell>>, size: Overlay) {
    let shell = shell.inner().clone();
    let label = window.label().to_owned();
    let is_dialog = label == "dialog" || label == "quicklook";
    if !is_dialog && !matches!(label.as_str(), "hud" | "preview" | "flyout" | "quickaction" | "camera" | "dictation") {
        return;
    }
    shell.clone().on_main(move |s| {
        let (translucent, animated) = (s.translucent.load(Ordering::SeqCst), s.animated.load(Ordering::SeqCst));
        if is_dialog {
            with_dialog(&label, |d| if size.width > 0.0 { d.show(size, translucent, animated) } else { d.hide() });
            if size.width <= 0.0 {
                // The palette under it goes on where it was.
                with_palette(&s.handle, false, |p| p.refocus());
            }
        } else if label == "flyout" {
            let anchor = *s.anchor.lock().unwrap();
            with_dialog(&label, |d| if size.width > 0.0 { d.hang(size, anchor, translucent, animated) } else { d.hide() });
            if size.width <= 0.0 {
                forget_later(s, "flyout", |s| &s.flyouts, || FLYOUT.with(|f| f.borrow_mut().take()).map(|f| f.window));
            }
        } else if label == "quickaction" {
            with_dialog(&label, |d| if size.width > 0.0 { d.point(size, translucent, animated) } else { d.hide() });
            if size.width <= 0.0 {
                forget_later(s, "quickaction", |s| &s.results, || QUICK_ACTION.with(|q| q.borrow_mut().take()).map(|q| q.window));
            }
        } else if label == "camera" {
            with_dialog(&label, |d| if size.width > 0.0 { d.show(size, translucent, animated) } else { d.hide() });
            if size.width <= 0.0 {
                forget_later(s, "camera", |s| &s.shots, || CAMERA.with(|c| c.borrow_mut().take()).map(|c| c.window));
            } else {
                let _ = window.set_focus();
            }
        } else if label == "dictation" {
            with_dialog(&label, |d| if size.width > 0.0 { d.float(size, translucent, animated) } else { d.hide() });
            if size.width <= 0.0 {
                forget_later(s, "dictation", |s| &s.dictations, || DICTATION.with(|d| d.borrow_mut().take()).map(|d| d.window));
            }
        } else if label == "preview" {
            preview_says(s, size, translucent, animated);
        } else if size.width > 0.0 {
            HUD.with(|h| h.borrow_mut().as_mut().map(|h| h.show(size, translucent)));
        } else if size.width < 0.0 {
            HUD.with(|h| h.borrow().as_ref().map(Hud::leave));
        } else {
            HUD.with(|h| h.borrow().as_ref().map(|h| h.window.hide()));
            forget_later(s, "hud", |s| &s.readouts, || HUD.with(|h| h.borrow_mut().take()).map(|h| h.window));
        }
    });
}
fn preview_says(s: &Arc<Shell>, size: Overlay, translucent: bool, animated: bool) {
    // Out of its cell while it is used, as the others are.
    let Some(mut p) = PREVIEW.with(|p| p.borrow_mut().take()) else { return };
    if size.width > 0.0 {
        let mut under = None;
        with_palette(&s.handle, false, |p| under = p.window.hwnd().ok());
        p.show(under, translucent, animated);
    } else if size.width < 0.0 {
        p.fade(0.0, size.seconds);
    } else {
        let _ = p.window.hide();
        forget_later(s, "preview", |s| &s.previews, || PREVIEW.with(|p| p.borrow_mut().take()).map(|p| p.window));
    }
    PREVIEW.with(|cell| *cell.borrow_mut() = Some(p));
}
/// A click away closes the camera, but not one on the taskbar or what opens from it: changing the volume or the
/// framing there keeps the picture. No event tells when that is over, so it looks again until it is.
fn leave_camera(shell: &Arc<Shell>) {
    shell.after(Duration::from_millis(60), |s| {
        let ours = CAMERA.with(|c| c.borrow().as_ref().and_then(|d| d.window.hwnd().ok()));
        match in_front() {
            Front::Window(front) if Some(front) == ours => {}
            Front::Taskbar if ours.is_some() => leave_camera(s),
            _ => s.later(|app| drop(app.handle("camera", "camera.close", Value::Null))),
        }
    });
}
/// Closes a window that nothing was sent to for a while.
fn forget_later(s: &Arc<Shell>, label: &'static str, count: fn(&Shell) -> &AtomicU64, take: fn() -> Option<WebviewWindow>) {
    let seen = count(s).load(Ordering::SeqCst);
    s.after(KEEP_HUD, move |s| {
        let mut channels = s.channels.lock().unwrap();
        if count(s).load(Ordering::SeqCst) != seen {
            return;
        }
        channels.remove(label);
        drop(channels);
        if let Some(window) = take() {
            let _ = window.destroy();
        }
    });
}

#[tauri::command]
fn start_drag(window: WebviewWindow, shell: State<'_, Arc<Shell>>) {
    match window.label() {
        "palette" => {}
        "notes" | "quickaction" | "camera" => return drop(window.start_dragging()),
        _ => return,
    }
    let shell = shell.inner().clone();
    shell.clone().on_main(move |s| {
        let mut start = None;
        with_palette(&s.handle, false, |p| {
            start = p.window.hwnd().ok().zip(p.corner()).zip(p.frame.clone()).map(|((h, corner), f)| drag::Start {
                window: h.0 as isize,
                corner,
                scale: p.scale,
                width: f.width,
                expanded_height: f.expanded_height,
                dark: s.dark.load(Ordering::SeqCst),
                animated: s.animated.load(Ordering::SeqCst),
            });
        });
        if let Some(start) = start {
            std::thread::spawn(move || drag::follow(&shell, start));
        }
    });
}

/// `icon://localhost/<pixels>/<key>`: only an icon or a picture of the clipboard history ever comes back.
fn icon(app: Option<&Arc<App>>, path: &str) -> Response<Vec<u8>> {
    let path = percent_decode(path.trim_start_matches('/'));
    let found = path.split_once('/').and_then(|(pixels, key)| app?.picture(key, pixels.parse().ok()?));
    let response = Response::builder().header("Access-Control-Allow-Origin", "http://tauri.localhost");
    match found {
        Some(picture) => response
            .header("Content-Type", ajar_app::pictures::mime(&picture))
            // A picture made of code can load and run nothing.
            .header("Content-Security-Policy", "default-src 'none'; style-src 'unsafe-inline'; sandbox")
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "max-age=3600")
            .body(picture),
        None => response.status(404).body(vec![]),
    }
    .expect("a plain response")
}

/// `media://localhost/<entry>`: the film or sound that entry of the clipboard history points at.
fn media(app: Option<&Arc<App>>, path: &str, range: Option<&str>) -> Response<Vec<u8>> {
    let id = percent_decode(path.trim_start_matches('/'));
    match app.and_then(|a| ajar_app::media::read(&a.media(&id)?, range)) {
        Some(part) => {
            let answer = Response::builder().status(part.status);
            part.headers().into_iter().fold(answer, |a, (name, value)| a.header(name, value)).body(part.bytes)
        }
        None => Response::builder().status(404).body(vec![]),
    }
    .expect("a plain response")
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| bytes.get(i + 1..i + 3)).flatten();
        match hex.and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) {
            Some(b) => {
                out.push(b);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Beside the program when it is the portable copy, else in the user's own app data.
fn data_dir() -> DataDir {
    let program = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let origin = program.map(|folder| Origin {
        // Both are set by the release workflow; any other build stays as it is.
        channel: Line::named(option_env!("AJAR_CHANNEL")),
        key: public_key(option_env!("AJAR_UPDATE_KEY")),
        folder,
        arch,
    });
    match origin {
        Some(origin) => data_place().released(origin),
        None => data_place(),
    }
}
pub fn data_place() -> DataDir {
    if let Some(dir) = std::env::var_os("AJAR_DATA") {
        return DataDir::apart(dir);
    }
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    if let Some(dir) = beside.filter(|d| d.join("portable").exists()) {
        return DataDir::apart(dir.join("data"));
    }
    let ours = |variable, name| std::path::PathBuf::from(std::env::var_os(variable).unwrap_or_default()).join(name);
    // Below `%LOCALAPPDATA%` the name belongs to the installed program, and the id to what it can make again.
    DataDir::new(ours("APPDATA", ajar_core::brand::NAME)).with_cache(ours("LOCALAPPDATA", ajar_core::brand::APP_ID))
}

pub fn run() {
    let platform = Arc::new(Windows::with_helper(std::env::current_exe().ok()));
    tauri::Builder::default()
        // It would listen for raw input whenever one of our windows has the focus, and a program that does is
        // told of no key by its own keyboard hook: the Hyper Key would go down there and never come up.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .plugin(tauri_plugin_single_instance::init(|handle, args, _cwd| {
            if let Some(shell) = handle.try_state::<Arc<Shell>>() {
                shell.later(move |app| match link_in(&args) {
                    Some(link) => app.open_link(link),
                    None => app.show_launcher(),
                });
            }
        }))
        .register_asynchronous_uri_scheme_protocol("icon", |context, request, responder| {
            let shell = context.app_handle().try_state::<Arc<Shell>>().map(|s| s.inner().clone());
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(icon(shell.as_ref().and_then(|s| s.app.get()), request.uri().path()));
            });
        })
        .register_asynchronous_uri_scheme_protocol("media", |context, request, responder| {
            let shell = context.app_handle().try_state::<Arc<Shell>>().map(|s| s.inner().clone());
            tauri::async_runtime::spawn_blocking(move || {
                let range = request.headers().get("Range").and_then(|r| r.to_str().ok());
                responder.respond(media(shell.as_ref().and_then(|s| s.app.get()), request.uri().path(), range));
            });
        })
        .invoke_handler(tauri::generate_handler![call, subscribe, start_drag, overlay])
        .on_window_event(|window, event| {
            let shell = window.state::<Arc<Shell>>();
            if framed::LABELS.contains(&window.label()) {
                let label = window.label().to_owned();
                match event {
                    WindowEvent::CloseRequested { .. } => {
                        let frame = window.app_handle().get_webview_window(&label).and_then(|w| framed::frame(&w));
                        if let Some(frame) = frame {
                            shell.later(move |app| app.with(|c| c.window_moved(&label, frame)));
                        }
                    }
                    WindowEvent::DragDrop(drag) if label == "onboarding" => {
                        let (files, is_dropped) = match drag {
                            DragDropEvent::Enter { paths, .. } => (paths.clone(), false),
                            DragDropEvent::Drop { paths, .. } => (paths.clone(), true),
                            DragDropEvent::Leave => (vec![], false),
                            _ => return,
                        };
                        let files = files.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                        shell.later(move |app| app.with(|c| c.guide_files(files, is_dropped)));
                    }
                    WindowEvent::DragDrop(drag) if label == "chat" => {
                        let is_over = match drag {
                            DragDropEvent::Enter { paths, .. } => !paths.is_empty(),
                            DragDropEvent::Over { .. } => return,
                            _ => false,
                        };
                        Bridge(shell.inner().clone()).emit("chat", "dragging", json!(is_over));
                        if let DragDropEvent::Drop { paths, .. } = drag {
                            let files: Vec<_> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                            shell.later(move |app| drop(app.handle("chat", "chat.drop", json!({ "files": files }))));
                        }
                    }
                    WindowEvent::Focused(is_on) if label == "chat" => framed::CHATTING.store(*is_on, Ordering::SeqCst),
                    WindowEvent::Destroyed => {
                        if label == "chat" {
                            framed::CHATTING.store(false, Ordering::SeqCst);
                        }
                        shell.channels.lock().unwrap().remove(&label);
                        if label != "output" {
                            shell.later(move |app| drop(app.handle(&label, &format!("{label}.closed"), Value::Null)));
                        }
                    }
                    _ => {}
                }
                return;
            }
            if window.label() == "notes" {
                match event {
                    WindowEvent::CloseRequested { .. } => with_notes(|n| {
                        if let Some(frame) = n.frame() {
                            shell.later(move |app| app.with(|c| c.window_moved("notes", frame)));
                        }
                        n.hand_back();
                    }),
                    WindowEvent::Resized(size) => {
                        let mut is_theirs = false;
                        with_notes(|n| is_theirs = n.resized(size.height));
                        if is_theirs {
                            shell.later(|app| app.with(|c| c.notes_resized()));
                        }
                    }
                    WindowEvent::Focused(is_on) => shell.noting.store(*is_on, Ordering::SeqCst),
                    WindowEvent::ScaleFactorChanged { new_inner_size, .. } => with_notes(|n| n.rescaled(new_inner_size.height)),
                    WindowEvent::Destroyed => {
                        NOTES.with(|n| n.borrow_mut().take());
                        shell.noting.store(false, Ordering::SeqCst);
                        shell.channels.lock().unwrap().remove("notes");
                        shell.later(|app| drop(app.handle("notes", "notes.closed", Value::Null)));
                    }
                    _ => {}
                }
                return;
            }
            // Clicking anywhere else dismisses the palette.
            if let WindowEvent::Focused(false) = event {
                match window.label() {
                    "palette" => {
                        shell.later(|app| drop(app.handle("palette", "palette.blur", Value::Null)))
                    }
                    "quicklook" => {
                        shell.later(|app| drop(app.handle("quicklook", "quicklook.blur", Value::Null)))
                    }
                    "dialog" => shell.later(|app| app.with(|c| c.dismiss_dialog())),
                    "quickaction" => shell.later(|app| drop(app.handle("quickaction", "quickaction.close", Value::Null))),
                    "camera" => leave_camera(&shell),
                    "flyout" => shell.later(|app| drop(app.handle("flyout", "flyout.close", Value::Null))),
                    _ => {}
                }
            }
        })
        .setup(move |tauri| {
            let (jobs, queue) = channel::<Job>();
            let shell = Arc::new(Shell {
                handle: tauri.handle().clone(),
                app: OnceLock::new(),
                jobs,
                channels: Default::default(),
                waiting: Default::default(),
                translucent: AtomicBool::new(false),
                animated: AtomicBool::new(true),
                dark: AtomicBool::new(true),
                taskbar_dark: AtomicBool::new(true),
                visit: AtomicU64::new(0),
                readouts: AtomicU64::new(0),
                previews: AtomicU64::new(0),
                fits: AtomicU64::new(0),
                flyouts: AtomicU64::new(0),
                results: AtomicU64::new(0),
                shots: AtomicU64::new(0),
                dictations: AtomicU64::new(0),
                noting: AtomicBool::new(false),
                anchor: Mutex::new([0.0; 4]),
            });
            tauri.manage(shell.clone());
            let version = tauri.package_info().version.to_string();
            let app = App::new(platform.clone(), Arc::new(Bridge(shell.clone())), data_dir(), &version);
            let _ = shell.app.set(app.clone());
            let watched = shell.clone();
            platform.watch_appearance(move || watched.later(|app| app.appearance_changed()));

            let appearance = platform.appearance();
            let icon = tray::create(tauri.handle(), &shell, appearance.taskbar_dark)?;
            TRAY.with(|t| *t.borrow_mut() = Some(icon));
            // Made now and kept hidden, so the first summon is as quick as the rest.
            with_palette(tauri.handle(), true, |p| {
                if !p.has_backdrop() {
                    eprintln!("acrylic: refused");
                }
            });
            std::thread::spawn(move || queue.into_iter().for_each(|job| job(&app)));
            shell.later(move |app| {
                app.appearance_changed();
                app.with(|c| c.publish_tray());
                let args: Vec<String> = std::env::args().collect();
                let link = link_in(&args);
                link.into_iter().for_each(|l| app.open_link(l));
                app.start(link.is_some() || args.iter().any(|a| a == "--background"));
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("start Ajar")
        .run(|handle, event| {
            // Signing out and shutting down end here without a word from anybody. After Quit there is nothing left to do.
            if let tauri::RunEvent::Exit = event {
                if let Some(app) = handle.try_state::<Arc<Shell>>().and_then(|s| s.app.get().cloned()) {
                    app.flush();
                    app.install_staged_update();
                }
            }
            // Closing a window never ends the app; only Quit does.
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = event {
                api.prevent_exit();
            }
        });
}
