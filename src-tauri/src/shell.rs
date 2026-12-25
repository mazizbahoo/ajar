//! Joins the core to Windows. The core's lock is never taken on the main thread: windows report to a
//! worker, and the core answers by posting back, so neither can wait for the other.

use crate::windows_::{Hud, Palette};
use crate::{drag, tray};
use ajar_app::view::Look;
use ajar_app::{App, DataDir, Host, PaletteFrame};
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
use tauri::{AppHandle, Manager, State, WebviewWindow, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

type Job = Box<dyn FnOnce(&Arc<App>) + Send>;
const DEFAULT_HOTKEY: &str = "Alt+Space";
/// A palette nobody opened for this long gives its memory back.
const SLEEP_AFTER: Duration = Duration::from_secs(600);

pub struct Shell {
    handle: AppHandle,
    app: OnceLock<Arc<App>>,
    jobs: Sender<Job>,
    channels: Mutex<HashMap<String, Channel<Value>>>,
    waiting_hud: Mutex<Option<Value>>,
    translucent: AtomicBool,
    animated: AtomicBool,
    /// Moves on every show and hide, so a delayed step can tell it is out of date.
    visit: AtomicU64,
}

thread_local! {
    /// The main thread's own: windows and the glass behind them.
    static PALETTE: RefCell<Option<Palette>> = const { RefCell::new(None) };
    static HUD: RefCell<Option<Hud>> = const { RefCell::new(None) };
    static TRAY: RefCell<Option<TrayIcon>> = const { RefCell::new(None) };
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

impl Shell {
    /// Runs on the worker, in order.
    pub fn later(&self, job: impl FnOnce(&Arc<App>) + Send + 'static) {
        let _ = self.jobs.send(Box::new(job));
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
            return hud(&self.0, message);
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
            with_palette(&s.handle, true, |p| p.show(frame, translucent, animated));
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
    fn open_window(&self, name: &str, arg: Option<&str>) {
        let _ = (name, arg);
    }
    fn look_changed(&self, look: &Look, appearance: &Appearance) {
        self.0.translucent.store(look.translucent, Ordering::SeqCst);
        self.0.animated.store(look.animations, Ordering::SeqCst);
        let (translucent, taskbar_dark) = (look.translucent, appearance.taskbar_dark);
        self.0.on_main(move |s| {
            with_palette(&s.handle, false, |p| {
                p.set_translucent(translucent);
                if let Some(frame) = p.frame.clone() {
                    p.resize(frame, translucent);
                }
            });
            TRAY.with(|t| {
                if let Some(t) = &*t.borrow() {
                    tray::follow_taskbar(t, taskbar_dark);
                }
            });
        });
    }
    fn quit(&self) {
        // The worker writes what is unsaved, then the main loop ends.
        let handle = self.0.handle.clone();
        self.0.later(move |app| {
            app.flush();
            handle.exit(0);
        });
    }
}

/// The readout's window exists only around a message, so an idle app keeps no webview for it.
fn hud(shell: &Arc<Shell>, message: Value) {
    if let Some(channel) = shell.channels.lock().unwrap().get("hud") {
        let _ = channel.send(message);
        return;
    }
    // Kept for the window being made, which takes it as soon as it listens.
    let making = shell.waiting_hud.lock().unwrap().replace(message).is_some();
    if !making {
        shell.on_main(|s| {
            let made = Hud::new(&s.handle).map_err(|e| eprintln!("hud: {e}")).ok();
            HUD.with(|h| *h.borrow_mut() = made);
        });
    }
}

fn sleep(s: &Arc<Shell>) {
    s.channels.lock().unwrap().remove("palette");
    if let Some(p) = PALETTE.with(|p| p.borrow_mut().take()) {
        let _ = p.window.destroy();
    }
}

#[tauri::command(async)]
fn call(window: WebviewWindow, shell: State<'_, Arc<Shell>>, command: String, args: Value) -> Result<Value, String> {
    let app = shell.app.get().ok_or(concat!(ajar_core::brand!(), " is still starting."))?;
    app.handle(window.label(), &command, args)
}

#[tauri::command]
fn subscribe(window: WebviewWindow, shell: State<'_, Arc<Shell>>, channel: Channel<Value>) {
    if window.label() == "hud" {
        if let Some(message) = shell.waiting_hud.lock().unwrap().take() {
            let _ = channel.send(message);
        }
    }
    shell.channels.lock().unwrap().insert(window.label().into(), channel);
}

/// The readout tells how large its pill came out, that it is leaving (-1), or that it has gone (0).
#[tauri::command]
fn overlay(window: WebviewWindow, shell: State<'_, Arc<Shell>>, width: f64, height: f64) {
    if window.label() != "hud" {
        return;
    }
    let shell = shell.inner().clone();
    shell.clone().on_main(move |s| {
        let translucent = s.translucent.load(Ordering::SeqCst);
        if width > 0.0 {
            HUD.with(|h| h.borrow_mut().as_mut().map(|h| h.show(width, height, translucent)));
        } else if width < 0.0 {
            HUD.with(|h| h.borrow().as_ref().map(Hud::leave));
        } else {
            s.channels.lock().unwrap().remove("hud");
            if let Some(h) = HUD.with(|h| h.borrow_mut().take()) {
                let _ = h.window.destroy();
            }
        }
    });
}

#[tauri::command]
fn start_drag(window: WebviewWindow, shell: State<'_, Arc<Shell>>) {
    if window.label() != "palette" {
        return;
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
            });
        });
        if let Some(start) = start {
            std::thread::spawn(move || drag::follow(&shell, start));
        }
    });
}

/// `icon://localhost/<pixels>/<key>`: only what the shell calls an icon ever comes back.
fn icon(platform: &dyn Platform, path: &str) -> Response<Vec<u8>> {
    let path = percent_decode(path.trim_start_matches('/'));
    let found = path.split_once('/').and_then(|(pixels, key)| platform.icon(key, pixels.parse().ok()?));
    let response = Response::builder().header("Access-Control-Allow-Origin", "http://tauri.localhost");
    match found {
        Some(png) => response.header("Content-Type", "image/png").header("Cache-Control", "max-age=3600").body(png),
        None => response.status(404).body(vec![]),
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
fn data_dir() -> std::path::PathBuf {
    if let Some(dir) = std::env::var_os("AJAR_DATA") {
        return dir.into();
    }
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf()));
    if let Some(dir) = beside.filter(|d| d.join("portable").exists()) {
        return dir.join("data");
    }
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(ajar_core::brand::NAME)
}

pub fn run() {
    let platform = Arc::new(Windows::new());
    let icons = platform.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|handle, _args, _cwd| {
            if let Some(shell) = handle.try_state::<Arc<Shell>>() {
                shell.later(|app| app.show_launcher());
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|handle, _, event| {
                    if event.state() == ShortcutState::Pressed {
                        handle.state::<Arc<Shell>>().later(|app| app.toggle_palette());
                    }
                })
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol("icon", move |_, request, responder| {
            let platform = icons.clone();
            tauri::async_runtime::spawn_blocking(move || responder.respond(icon(&*platform, request.uri().path())));
        })
        .invoke_handler(tauri::generate_handler![call, subscribe, start_drag, overlay])
        .on_window_event(|window, event| {
            // Clicking anywhere else dismisses the palette.
            if let (WindowEvent::Focused(false), "palette") = (event, window.label()) {
                window.state::<Arc<Shell>>().later(|app| drop(app.handle("palette", "palette.blur", Value::Null)));
            }
        })
        .setup(move |tauri| {
            let (jobs, queue) = channel::<Job>();
            let shell = Arc::new(Shell {
                handle: tauri.handle().clone(),
                app: OnceLock::new(),
                jobs,
                channels: Default::default(),
                waiting_hud: Default::default(),
                translucent: AtomicBool::new(false),
                animated: AtomicBool::new(true),
                visit: AtomicU64::new(0),
            });
            tauri.manage(shell.clone());
            let version = tauri.package_info().version.to_string();
            let app = App::new(platform.clone(), Arc::new(Bridge(shell.clone())), DataDir::new(data_dir()), &version);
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
            let taken = tauri.global_shortcut().register(DEFAULT_HOTKEY).is_err();
            std::thread::spawn(move || queue.into_iter().for_each(|job| job(&app)));
            shell.later(move |app| {
                app.appearance_changed();
                if taken {
                    app.with(|c| c.report(&format!("Another app uses {DEFAULT_HOTKEY}, so choose a different shortcut in Settings.")));
                }
                if !std::env::args().any(|a| a == "--background") {
                    app.show_launcher();
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("start Ajar")
        .run(|_, event| {
            // Closing a window never ends the app; only Quit does.
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = event {
                api.prevent_exit();
            }
        });
}
