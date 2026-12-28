//! The ordinary windows, with a title bar. Each is made when it is opened and gone when it is closed.

use crate::shell::Shell;
use crate::windows_::guarded;
use ajar_app::Window;
use tauri::window::Color;
use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, Theme, WebviewUrl, WebviewWindow};
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_SHIFT, VK_SPACE};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{SC_KEYMENU, WM_SYSCOMMAND};

pub const LABELS: [&str; 4] = ["output", "settings", "onboarding", "chat"];

/// AI Chat has the keyboard.
pub static CHATTING: AtomicBool = AtomicBool::new(false);
/// A recorder in Settings listens.
pub static RECORDING: AtomicBool = AtomicBool::new(false);
static HANDLE: OnceLock<AppHandle> = OnceLock::new();

/// Alt+Space opens a window's own menu, and Alt alone goes looking for one. Where a shortcut is being typed neither may:
/// the menu would swallow the keys, and the first of them is the launcher's usual shortcut. The page never hears of
/// Alt+Space either, so the recorder is told from here.
unsafe extern "system" fn keep_keys(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM, _: usize, always: usize) -> LRESULT {
    if message == WM_SYSCOMMAND && (w.0 & 0xFFF0) as u32 == SC_KEYMENU && (always != 0 || RECORDING.load(Ordering::SeqCst)) {
        if l.0 == VK_SPACE.0 as isize && RECORDING.load(Ordering::SeqCst) {
            tell_space();
        }
        return LRESULT(0);
    }
    unsafe { DefSubclassProc(hwnd, message, w, l) }
}

/// Once for each press, however long it is held.
fn tell_space() {
    static HELD: AtomicBool = AtomicBool::new(false);
    let is_down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } < 0;
    let Some(shell) = HANDLE.get().and_then(|h| h.try_state::<Arc<Shell>>()).filter(|_| !HELD.swap(true, Ordering::SeqCst)) else { return };
    let key = json!({ "key": VK_SPACE.0, "alt": true, "shift": is_down(VK_SHIFT) });
    shell.later(move |app| drop(app.handle("settings", "settings.key", key)));
    std::thread::spawn(move || {
        while is_down(VK_SPACE) {
            std::thread::sleep(Duration::from_millis(15));
        }
        HELD.store(false, Ordering::SeqCst);
    });
}

/// Brings the window to the front, making it first if there is none. Runs on the main thread.
pub fn open(app: &AppHandle, w: Window, dark: bool, animated: bool) -> tauri::Result<()> {
    make(app, w, dark, animated, true)
}
/// `shows` leaves a new one hidden until it is opened again.
pub fn make(app: &AppHandle, w: Window, dark: bool, animated: bool, shows: bool) -> tauri::Result<()> {
    if !LABELS.contains(&w.name) {
        return Ok(());
    }
    if let Some(open) = app.get_webview_window(w.name) {
        let _ = open.unminimize();
        return raise(&open);
    }
    let page = WebviewUrl::App(format!("index.html?view={}", w.name).into());
    // Settings may be made smaller than it opens: down to its sidebar and the narrowest page.
    let smallest = match w.name {
        "settings" => (652.0, 480.0),
        "chat" => (680.0, 440.0),
        _ => w.size,
    };
    let builder = crate::windows_::page_window(app, w.name, page)
        .title(&w.title)
        .inner_size(w.size.0, w.size.1)
        .min_inner_size(smallest.0, smallest.1)
        .resizable(w.is_resizable)
        .maximizable(w.is_resizable)
        .visible(false)
        .center();
    let window = guarded(builder).build()?;
    dress(&window, dark, animated);
    let _ = HANDLE.set(app.clone());
    if let (Ok(hwnd), "settings" | "onboarding") = (window.hwnd(), w.name) {
        let _ = unsafe { SetWindowSubclass(hwnd, Some(keep_keys), 1, (w.name == "onboarding") as usize) };
    }
    if let Some([x, y, width, height]) = w.frame.filter(is_on_a_display) {
        let _ = window.set_position(PhysicalPosition::new(x, y));
        if w.is_resizable {
            let _ = window.set_size(PhysicalSize::new(width, height));
        }
    }
    if w.name == "onboarding" {
        // Where the launcher itself comes up.
        if let (Ok(Some(screen)), Ok(size)) = (window.current_monitor(), window.outer_size()) {
            let (at, all) = (screen.work_area().position, screen.work_area().size);
            let (x, y) = (all.width.saturating_sub(size.width) / 2, (all.height as f64 * 0.18) as u32);
            let y = y.min(all.height.saturating_sub(size.height));
            let _ = window.set_position(PhysicalPosition::new(at.x + x as i32, at.y + y as i32));
        }
    }
    if shows { raise(&window) } else { Ok(()) }
}
pub fn raise(window: &WebviewWindow) -> tauri::Result<()> {
    window.show()?;
    window.set_focus()
}
/// Whether its title bar can still be reached: a display may be gone since.
pub fn is_on_a_display([x, y, width, _]: &[f64; 4]) -> bool {
    let at = POINT { x: (x + width / 2.0) as i32, y: *y as i32 + 16 };
    !unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONULL) }.is_invalid()
}

/// The title bar takes the page's colour, so the two read as one surface.
pub fn dress(window: &WebviewWindow, dark: bool, animated: bool) {
    let ground: u8 = if dark { 18 } else { 252 };
    let _ = window.set_theme(Some(if dark { Theme::Dark } else { Theme::Light }));
    let _ = window.set_background_color(Some(Color(ground, ground, ground, 255)));
    let colour = COLORREF(u32::from_be_bytes([0, ground, ground, ground]));
    if let Ok(hwnd) = window.hwnd() {
        crate::windows_::still(hwnd, !animated);
        // Windows 10 keeps its own.
        let _ = unsafe {
            DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, &colour as *const COLORREF as _, size_of::<COLORREF>() as u32)
        };
    }
}

/// Where it stands, unless it is out of sight or fills the screen.
pub fn frame(window: &WebviewWindow) -> Option<[f64; 4]> {
    if window.is_minimized().ok()? || window.is_maximized().ok()? {
        return None;
    }
    let (at, size) = (window.outer_position().ok()?, window.inner_size().ok()?);
    Some([at.x as f64, at.y as f64, size.width as f64, size.height as f64])
}
