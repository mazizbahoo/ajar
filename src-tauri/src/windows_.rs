//! The windows Ajar owns: where they stand and how they come and go. Everything here runs on the main thread.

use crate::backdrop::{Backdrop, Shape};
use ajar_app::PaletteFrame;
use ajar_core::palette::placement::{self, Point, Rect};
use ajar_core::palette::Presentation;
use tauri::{AppHandle, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::PermissionRequestedEventHandler;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Every page of the app is made by this. They share one browser, which keeps its files with the rest of what can be made
/// again; a portable copy keeps them beside itself.
pub fn page_window<'a>(app: &'a AppHandle, label: &str, page: WebviewUrl) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    WebviewWindowBuilder::new(app, label, page).data_directory(crate::shell::data_place().cache().join("Web"))
}

/// Room around the panel for its shadow, which `palette.css` draws. Both sides must agree.
pub const MARGIN: f64 = 48.0;
const TOP_FRACTION: f64 = 0.18;
const MINIMUM_VISIBLE: f64 = 44.0;
/// How long the launcher takes to come and to go, in seconds; `palette.css` says the same.
const ENTER: f64 = 0.11;
pub const LEAVE: f64 = 0.08;
const COMPACT_HEIGHT: f64 = 56.0;

/// A display, in its own logical units.
pub struct Display {
    pub name: String,
    pub scale: f64,
    pub work: Rect,
    pub bounds: Rect,
}
impl Display {
    fn of(monitor: HMONITOR) -> Option<Self> {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let (mut x, mut y) = (96, 96);
        unsafe {
            GetMonitorInfoW(monitor, &mut info.monitorInfo).ok().ok()?;
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        }
        let scale = x as f64 / 96.0;
        let logical = |r: windows::Win32::Foundation::RECT| {
            let l = |v: i32| v as f64 / scale;
            Rect::new(l(r.left), l(r.top), l(r.right - r.left), l(r.bottom - r.top))
        };
        let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
        Some(Self {
            name: String::from_utf16_lossy(&info.szDevice[..end]),
            scale,
            work: logical(info.monitorInfo.rcWork),
            bounds: logical(info.monitorInfo.rcMonitor),
        })
    }
    pub fn under_cursor() -> Option<Self> {
        let mut at = POINT::default();
        unsafe { GetCursorPos(&mut at) }.ok()?;
        Self::at(at)
    }
    pub fn at(at: POINT) -> Option<Self> {
        Self::of(unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST) })
    }
    fn primary() -> Option<Self> {
        Self::of(unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) })
    }
    /// The one the user is working on.
    fn focused() -> Option<Self> {
        Self::of(unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) })
    }
    pub fn home(&self, width: f64) -> Point {
        placement::home(self.work, width, TOP_FRACTION)
    }
}

pub fn create(app: &AppHandle, label: &str, view: &str) -> tauri::Result<WebviewWindow> {
    let builder = page_window(app, label, WebviewUrl::App(format!("index.html?view={view}").into()))
        .title(ajar_core::brand::NAME)
        .visible(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .focused(false);
    let window = guarded(builder).build()?;
    // It comes and goes in its own way; what Windows does with other windows would come on top of that.
    if let Ok(hwnd) = window.hwnd() {
        still(hwnd, true);
    }
    let sees = label == "camera";
    window.with_webview(move |view| drop(unsafe { permit(&view.controller(), sees) }))?;
    Ok(window)
}
/// Whether Windows leaves out its own way of opening, closing and minimising this window.
pub fn still(window: HWND, on: bool) {
    let on = windows::core::BOOL(on as i32);
    let _ = unsafe { DwmSetWindowAttribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &on as *const _ as _, size_of_val(&on) as u32) };
}
/// Hides a window for certain. Tauri keeps its own note of what is shown and does nothing for a window that `ShowWindow`
/// brought up without the focus: it would stay, unseen, and Windows would give it the keyboard next.
pub fn put_away(window: &WebviewWindow) {
    let _ = window.hide();
    if let Ok(hwnd) = window.hwnd() {
        let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
    }
}
/// Answers for the person what a page asks of the browser: the camera for its own window, and nothing else.
unsafe fn permit(controller: &ICoreWebView2Controller, sees: bool) -> windows::core::Result<()> {
    let mut token = 0;
    let answer = PermissionRequestedEventHandler::create(Box::new(move |_, asked| {
        let Some(asked) = asked else { return Ok(()) };
        let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
        unsafe {
            asked.PermissionKind(&mut kind)?;
            let is_fine = sees && kind == COREWEBVIEW2_PERMISSION_KIND_CAMERA;
            asked.SetState(if is_fine { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY })
        }
    }));
    unsafe { controller.CoreWebView2()?.add_PermissionRequested(&answer, &mut token) }
}
/// What the keyboard is in.
pub enum Front {
    Window(HWND),
    /// The taskbar, or a panel that Windows opens from it.
    Taskbar,
}
pub fn in_front() -> Front {
    let window = unsafe { GetForegroundWindow() };
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    let is_taskbar = matches!(
        &*String::from_utf16_lossy(&name[..length]),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland" | "ControlCenterWindow"
    );
    if is_taskbar { Front::Taskbar } else { Front::Window(window) }
}
/// The first three are what Tauri asks for itself. The rest keep a hidden page as awake as a shown one: a browser slows
/// down what nobody sees, and the launcher has to be there at once however long it was away.
macro_rules! browser {
    () => {
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion,IntensiveWakeUpThrottling \
         --disable-background-timer-throttling --disable-backgrounding-occluded-windows --disable-renderer-backgrounding"
    };
}
#[cfg(not(feature = "drive"))]
const BROWSER: &str = browser!();
#[cfg(feature = "drive")]
const BROWSER: &str = concat!(browser!(), " --use-fake-device-for-media-stream --remote-debugging-port=9222");
type Builder<'a> = WebviewWindowBuilder<'a, tauri::Wry, AppHandle>;
/// What every window of ours has in common.
pub fn guarded(builder: Builder) -> Builder {
    // Pages load only from the app itself.
    let builder = builder.on_navigation(|url| url.host_str() == Some("tauri.localhost") || url.scheme() == "tauri");
    builder.additional_browser_args(BROWSER)
}

pub struct Palette {
    pub window: WebviewWindow,
    backdrop: Option<Backdrop>,
    /// What had the focus before, to hand it back.
    previous: Option<HWND>,
    /// The same after it left, for a window that opens in its place.
    pub behind: Option<HWND>,
    pub frame: Option<PaletteFrame>,
    pub scale: f64,
    shown: bool,
}
impl Palette {
    pub fn new(app: &AppHandle) -> tauri::Result<Self> {
        let window = create(app, "palette", "palette")?;
        let backdrop = window.hwnd().ok().and_then(|h| Backdrop::new(h).ok());
        Ok(Self { window, backdrop, previous: None, behind: None, frame: None, scale: 1.0, shown: false })
    }
    /// Whether this computer can draw acrylic at all.
    pub fn has_backdrop(&self) -> bool {
        self.backdrop.is_some()
    }

    pub fn show(&mut self, frame: PaletteFrame, translucent: bool, animated: bool) {
        let Ok(hwnd) = self.window.hwnd() else { return };
        if !self.shown {
            let front = unsafe { GetForegroundWindow() };
            self.previous = (front != hwnd && !front.is_invalid()).then_some(front);
            let display = if frame.on_cursor_screen { Display::under_cursor() } else { Display::primary() };
            if let Some(d) = display.or_else(Display::under_cursor) {
                let bar = (frame.width, COMPACT_HEIGHT * frame.scale);
                let kept = frame.dropped_at(&d.name).map(|o| match frame.is_centered_on(&d.name) {
                    true => Point { x: d.home(frame.width).x, y: placement::expanded_center_y(d.work, frame.expanded_height) },
                    false => placement::at_offset(o, d.work),
                });
                let at = kept.and_then(|p| placement::restored(p, bar, d.work, MINIMUM_VISIBLE));
                self.stand(hwnd, at.unwrap_or_else(|| d.home(frame.width)), &frame, d.scale);
            }
            if let Some(b) = self.backdrop.as_mut().filter(|_| translucent) {
                b.look_behind(None);
            }
        }
        self.draw(&frame, translucent);
        self.frame = Some(frame);
        self.shown = true;
        let _ = self.window.show();
        let _ = self.window.set_focus();
        self.fade(translucent as u8 as f32, if animated { ENTER } else { 0.0 });
    }
    fn stand(&mut self, hwnd: HWND, at: Point, frame: &PaletteFrame, scale: f64) {
        self.scale = scale;
        let px = |v: f64| (v * scale).round() as i32;
        let (w, h) = (px(frame.width + 2.0 * MARGIN), px(frame.expanded_height + 2.0 * MARGIN));
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        // Twice: the first move may cross to a display of another scale, which resizes the window.
        for _ in 0..2 {
            let _ = unsafe { SetWindowPos(hwnd, None, px(at.x - MARGIN), px(at.y - MARGIN), w, h, flags) };
        }
    }
    pub fn resize(&mut self, frame: PaletteFrame, translucent: bool) {
        self.draw(&frame, translucent);
        self.frame = Some(frame);
    }
    fn fade(&self, opacity: f32, seconds: f64) {
        if let Some(b) = &self.backdrop {
            let _ = b.fade(opacity, seconds);
        }
    }
    pub fn set_translucent(&mut self, on: bool) {
        if let Some(b) = self.backdrop.as_mut().filter(|_| on && self.shown) {
            b.look_behind(None);
        }
        self.fade((on && self.shown) as u8 as f32, 0.0);
    }

    fn draw(&mut self, frame: &PaletteFrame, translucent: bool) {
        let Some(backdrop) = &mut self.backdrop else { return };
        if !translucent {
            return;
        }
        let (s, scale) = (self.scale as f32, frame.scale as f32);
        let m = MARGIN as f32;
        let shape = |x: f32, y: f32, w: f32, h: f32, r: f32| Shape { x: (m + x) * s, y: (m + y) * s, w: w * s, h: h * s, radius: r * s };
        let (w, h) = (frame.width as f32, frame.height as f32);
        let _ = if frame.presentation == Presentation::CompactBar {
            let diameter = h - 2.0;
            let pitch = diameter + (10.0 * scale).round();
            let count = frame.beads;
            let capsule = w - count as f32 * pitch;
            let mut shapes = vec![shape(0.0, 0.0, capsule, h, h / 2.0)];
            shapes.extend((0..count).map(|i| shape(w - (count - 1 - i) as f32 * pitch - diameter, 1.0, diameter, diameter, diameter / 2.0)));
            backdrop.shapes(&shapes)
        } else {
            backdrop.shapes(&[shape(0.0, 0.0, w, h, (26.0 * scale).round())])
        };
    }

    /// Starts the exit. The caller hides the window once it has faded.
    pub fn leave(&mut self, restore_focus: bool, animated: bool) {
        self.shown = false;
        self.fade(0.0, if animated { LEAVE } else { 0.0 });
        self.behind = self.previous.take();
        let previous = self.behind.filter(|_| restore_focus);
        if let Some(p) = previous {
            unsafe {
                if IsWindow(Some(p)).as_bool() {
                    let _ = SetForegroundWindow(p);
                }
            }
        }
    }
    /// Dragged onto a display of another scale, where Windows gives the window its new size.
    pub fn rescale(&mut self, scale: f64, translucent: bool) {
        self.scale = scale;
        if let Some(frame) = self.frame.clone() {
            self.draw(&frame, translucent);
        }
    }
    pub fn refocus(&self) {
        if self.shown {
            let _ = self.window.set_focus();
        }
    }
    /// The panel's own corner on the screen, in logical units.
    pub fn corner(&self) -> Option<Point> {
        let mut r = windows::Win32::Foundation::RECT::default();
        unsafe { GetWindowRect(self.window.hwnd().ok()?, &mut r) }.ok()?;
        Some(Point { x: r.left as f64 / self.scale + MARGIN, y: r.top as f64 / self.scale + MARGIN })
    }
}

/// What an overlay page says about itself.
#[derive(serde::Deserialize, Clone, Copy)]
#[serde(default, rename_all = "camelCase")]
pub struct Overlay {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub raised: bool,
    pub interactive: bool,
    /// How long its exit takes.
    pub seconds: f64,
}
impl Default for Overlay {
    fn default() -> Self {
        Self { width: 0.0, height: 0.0, radius: 0.0, raised: false, interactive: false, seconds: 0.0 }
    }
}

/// One question, or one file in Quick Look, centred where the pointer is. The page measures itself first, then this fits around it.
pub struct Dialog {
    pub window: WebviewWindow,
    backdrop: Option<Backdrop>,
    pub shown: bool,
}
impl Dialog {
    pub fn new(app: &AppHandle, label: &str) -> tauri::Result<Self> {
        let window = create(app, label, label)?;
        let hwnd = window.hwnd()?;
        let backdrop = Backdrop::new(hwnd).ok();
        // Wide enough for any dialog to find its own height in.
        let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, 900, 900, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE) };
        Ok(Self { window, backdrop, shown: false })
    }
    pub fn show(&mut self, o: Overlay, translucent: bool, animated: bool) {
        let Some(d) = Display::under_cursor() else { return };
        // An exactly centred dialog reads low, so it stands a little above the middle.
        let at = Point { x: d.work.mid_x() - o.width / 2.0, y: d.work.y + (d.work.h - o.height) / 2.0 - d.work.h * 0.08 };
        self.stand(o, (!self.shown).then_some(at), &d, translucent, animated);
    }
    /// Shows it low on the display one works on. Clicks go through it and it never takes the focus.
    pub fn float(&mut self, o: Overlay, translucent: bool, animated: bool) {
        let Some(d) = Display::focused() else { return };
        let _ = self.window.set_ignore_cursor_events(true);
        let at = Point { x: d.work.mid_x() - o.width / 2.0, y: d.work.max_y() - d.work.h * 0.1 - o.height / 2.0 };
        let was_shown = std::mem::replace(&mut self.shown, true);
        self.stand(o, Some(at), &d, translucent, animated && !was_shown);
        if let Ok(hwnd) = self.window.hwnd() {
            let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        }
    }
    /// Its upper left corner goes to `at`, or stays.
    fn stand(&mut self, o: Overlay, at: Option<Point>, d: &Display, translucent: bool, animated: bool) {
        let Ok(hwnd) = self.window.hwnd() else { return };
        let px = |v: f64| (v * d.scale).round() as i32;
        let (w, h) = (o.width + 2.0 * MARGIN, o.height + 2.0 * MARGIN);
        if let Some(at) = at {
            let (x, y) = (at.x - MARGIN, at.y - MARGIN);
            for _ in 0..2 {
                let _ = unsafe { SetWindowPos(hwnd, None, px(x), px(y), px(w), px(h), SWP_NOZORDER | SWP_NOACTIVATE) };
            }
        } else {
            let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, px(w), px(h), SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE) };
        }
        if let (Some(b), true) = (&mut self.backdrop, translucent) {
            let s = |v: f64| (v * d.scale) as f32;
            let _ = b.shapes(&[Shape { x: s(MARGIN), y: s(MARGIN), w: s(o.width), h: s(o.height), radius: s(o.radius) }]);
            if !self.shown {
                b.look_behind(None);
            }
            let _ = b.fade(1.0, if animated && !self.shown { 0.12 } else { 0.0 });
        }
        if !self.shown {
            self.shown = true;
            let _ = self.window.show();
            let _ = self.window.set_focus();
        }
    }
    /// Shows it beside the pointer, and keeps it whole on its display where it grows, or where it was dragged to.
    pub fn point(&mut self, o: Overlay, translucent: bool, animated: bool) {
        let mut at = POINT::default();
        let found = if self.shown { self.corner(&mut at) } else { unsafe { GetCursorPos(&mut at) }.is_ok() };
        let Some(d) = Display::at(at).filter(|_| found) else { return };
        let beside = if self.shown { MARGIN } else { BESIDE_POINTER };
        let (x, y) = (f64::from(at.x) / d.scale + beside, f64::from(at.y) / d.scale + beside);
        let (left, top) = (d.work.x + GAP, d.work.y + GAP);
        let (right, bottom) = (d.work.max_x() - GAP - o.width, d.work.max_y() - GAP - o.height);
        let to = Point { x: x.min(right).max(left), y: y.min(bottom).max(top) };
        let stays = self.shown && (to.x - x).abs() < 0.5 && (to.y - y).abs() < 0.5;
        self.stand(o, (!stays).then_some(to), &d, translucent, animated);
    }
    /// The window's own, in the screen's pixels.
    fn corner(&self, at: &mut POINT) -> bool {
        let mut r = windows::Win32::Foundation::RECT::default();
        let read = self.window.hwnd().is_ok_and(|h| unsafe { GetWindowRect(h, &mut r) }.is_ok());
        (at.x, at.y) = (r.left, r.top);
        read
    }
    /// Shows it at an icon in the notification area instead: on the side of it that has room, and wholly on its display.
    pub fn hang(&mut self, o: Overlay, icon: [f64; 4], translucent: bool, animated: bool) {
        let middle = POINT { x: (icon[0] + icon[2] / 2.0) as i32, y: (icon[1] + icon[3] / 2.0) as i32 };
        let Some(d) = Display::at(middle) else { return };
        let (icon_mid, top) = (f64::from(middle.x) / d.scale, f64::from(middle.y) / d.scale);
        let (left, right) = (d.work.x + GAP, d.work.max_x() - GAP - o.width);
        let x = (icon_mid - o.width / 2.0).clamp(left, right.max(left));
        // The taskbar is outside the work area, wherever it stands; the overflow panel is not.
        let above = top > d.work.mid_y();
        let edge = if above { icon[1] / d.scale } else { (icon[1] + icon[3]) / d.scale };
        let y = if above { edge.min(d.work.max_y()) - GAP - o.height } else { edge.max(d.work.y) + GAP };
        self.stand(o, Some(Point { x, y }), &d, translucent, animated);
    }
    pub fn hide(&mut self) {
        self.shown = false;
        if let Some(b) = &self.backdrop {
            let _ = b.fade(0.0, 0.0);
        }
        put_away(&self.window);
        if let Ok(hwnd) = self.window.hwnd() {
            let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, 900, 900, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE) };
        }
    }
}

/// A readout above the taskbar: a sentence on a pill, or the volume on a box. It never takes the focus.
pub struct Hud {
    pub window: WebviewWindow,
    backdrop: Option<Backdrop>,
}
/// Room for the largest readout at the largest interface size.
const HUD: (f64, f64) = (504.0, 132.0);
/// Between an icon in the notification area and what it opens.
const GAP: f64 = 8.0;
/// From the pointer to what it opens, both ways.
const BESIDE_POINTER: f64 = 12.0;
const EDGE_OFFSET: f64 = 48.0;
const RAISED: f64 = 0.12;
impl Hud {
    pub fn new(app: &AppHandle) -> tauri::Result<Self> {
        let window = create(app, "hud", "hud")?;
        window.set_ignore_cursor_events(true)?;
        let hwnd = window.hwnd()?;
        let backdrop = Backdrop::new(hwnd).ok();
        let hud = Self { window, backdrop };
        hud.stand(hwnd, false);
        Ok(hud)
    }
    fn stand(&self, hwnd: HWND, raised: bool) -> f64 {
        // The volume shows where the pointer is, a sentence where the user works.
        let Some(d) = (if raised { Display::under_cursor() } else { Display::focused() }) else { return 1.0 };
        let px = |v: f64| (v * d.scale).round() as i32;
        let bottom = d.work.max_y() - if raised { d.work.h * RAISED } else { EDGE_OFFSET };
        let (x, y) = (d.work.mid_x() - HUD.0 / 2.0 - MARGIN, bottom - HUD.1 - MARGIN);
        let (w, h) = (HUD.0 + 2.0 * MARGIN, HUD.1 + 2.0 * MARGIN);
        for _ in 0..2 {
            let _ = unsafe { SetWindowPos(hwnd, None, px(x), px(y), px(w), px(h), SWP_NOZORDER | SWP_NOACTIVATE) };
        }
        d.scale
    }
    /// The readout stands centred on the bottom edge of its window, inside the margin.
    pub fn show(&mut self, o: Overlay, translucent: bool, animated: bool) {
        let Ok(hwnd) = self.window.hwnd() else { return };
        let scale = self.stand(hwnd, o.raised);
        let s = |v: f64| (v * scale) as f32;
        let (x, y) = (MARGIN + (HUD.0 - o.width) / 2.0, MARGIN + HUD.1 - o.height);
        if let (Some(b), true) = (&mut self.backdrop, translucent) {
            let _ = b.shapes(&[Shape { x: s(x), y: s(y), w: s(o.width), h: s(o.height), radius: s(o.radius) }]);
            if !self.window.is_visible().unwrap_or(false) {
                b.look_behind(None);
            }
            let _ = b.fade(1.0, if animated { 0.12 } else { 0.0 });
        }
        // A readout with a button takes clicks, but only where the readout itself is.
        let _ = self.window.set_ignore_cursor_events(!o.interactive);
        unsafe {
            let p = |v: f64| (v * scale).round() as i32;
            let region = o.interactive.then(|| CreateRectRgn(p(x), p(y), p(x + o.width), p(y + o.height)));
            SetWindowRgn(hwnd, region, true);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
    pub fn leave(&self, animated: bool) {
        if let Some(b) = &self.backdrop {
            let _ = b.fade(0.0, if animated { 0.12 } else { 0.0 });
        }
    }
}

/// Cards for the windows of a room to be, over the desktop of every display and under the palette.
/// Clicks go through it and it never takes the focus.
pub struct Preview {
    pub window: WebviewWindow,
    backdrop: Option<Backdrop>,
}
impl Preview {
    pub fn new(app: &AppHandle) -> tauri::Result<Self> {
        let window = create(app, "preview", "preview")?;
        window.set_ignore_cursor_events(true)?;
        let backdrop = Backdrop::new(window.hwnd()?).ok();
        let preview = Self { window, backdrop };
        preview.cover();
        Ok(preview)
    }
    /// One window for all displays, so that a card can glide from one to another.
    fn cover(&self) -> [i32; 4] {
        let of = |m| unsafe { GetSystemMetrics(m) };
        let all = [of(SM_XVIRTUALSCREEN), of(SM_YVIRTUALSCREEN), of(SM_CXVIRTUALSCREEN), of(SM_CYVIRTUALSCREEN)];
        if let Ok(hwnd) = self.window.hwnd() {
            for _ in 0..2 {
                let _ = unsafe { SetWindowPos(hwnd, None, all[0], all[1], all[2], all[3], SWP_NOZORDER | SWP_NOACTIVATE) };
            }
        }
        all
    }
    pub fn show(&mut self, under: Option<HWND>, translucent: bool, animated: bool) {
        let Ok(hwnd) = self.window.hwnd() else { return };
        if self.window.is_visible().unwrap_or(false) {
            return self.fade(translucent as u8 as f32, 0.0);
        }
        let all = self.cover();
        if let Some(b) = self.backdrop.as_mut().filter(|_| translucent) {
            b.look_behind(under);
            let _ = b.shapes(&[Shape { x: 0.0, y: 0.0, w: all[2] as f32, h: all[3] as f32, radius: 0.0 }]);
        }
        unsafe {
            let _ = SetWindowPos(hwnd, Some(under.unwrap_or(HWND_TOPMOST)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
        self.fade(translucent as u8 as f32, if animated { 0.2 } else { 0.0 });
    }
    pub fn fade(&self, opacity: f32, seconds: f64) {
        if let Some(b) = &self.backdrop {
            let _ = b.fade(opacity, seconds);
        }
    }
}
