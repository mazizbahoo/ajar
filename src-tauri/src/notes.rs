//! The window of the notes. It floats over everything and stays while the user works elsewhere, so Windows rounds it
//! and draws its shadow: a margin for a shadow of our own would swallow the clicks beside it.

use crate::backdrop::{Backdrop, Shape};
use crate::framed::is_on_a_display;
use crate::windows_::{guarded, still, Display};
use ajar_app::Window;
use ajar_core::notes::{fitted, top_right, HEIGHTS};
use tauri::{AppHandle, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

/// What Windows 11 gives a window's corners.
const RADIUS: f64 = 8.0;
const CORNER_INSET: f64 = 40.0;

pub struct NotesWindow {
    window: WebviewWindow,
    backdrop: Option<Backdrop>,
    translucent: bool,
    /// What had the focus before, to hand it back.
    previous: Option<HWND>,
    /// The interface size.
    size: f64,
    /// Its height while something it shows makes it taller, in logical units.
    own: Option<f64>,
    /// The height we gave it. Any other is the user's.
    given: u32,
}
impl NotesWindow {
    pub fn new(app: &AppHandle, w: &Window) -> tauri::Result<Self> {
        let page = WebviewUrl::App("index.html?view=notes".into());
        let builder = crate::windows_::page_window(app, "notes", page)
            .title(&w.title)
            .inner_size(w.size.0, w.size.1)
            .min_inner_size(w.size.0, w.size.1)
            .visible(false)
            .decorations(false)
            .transparent(true)
            .shadow(true)
            .maximizable(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .center();
        let window = guarded(builder).build()?;
        let hwnd = window.hwnd()?;
        let corners = DWMWCP_ROUND;
        // Windows 10 has none, and the window is square there.
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corners as *const _ as _, size_of_val(&corners) as u32) };
        if let Some([x, y, width, height]) = w.frame.filter(is_on_a_display) {
            window.set_position(PhysicalPosition::new(x, y))?;
            let scale = window.scale_factor()?;
            window.set_size(PhysicalSize::new(width.max(w.size.0 * scale), height.max(w.size.1 * scale)))?;
        }
        let given = window.inner_size()?.height;
        let backdrop = Backdrop::new(hwnd).ok();
        Ok(Self { window, backdrop, translucent: false, previous: None, size: w.size.1 / HEIGHTS.0, own: None, given })
    }
    /// `behind`: the palette, and what it stood over.
    pub fn show(&mut self, behind: Option<(HWND, HWND)>, translucent: bool, animated: bool) {
        let front = unsafe { GetForegroundWindow() };
        if self.window.hwnd().is_ok_and(|own| own != front) {
            self.previous = match behind {
                Some((palette, before)) if palette == front || front.is_invalid() => Some(before),
                _ => (!front.is_invalid()).then_some(front),
            };
        }
        self.set_translucent(translucent, animated);
        let _ = self.window.show();
        let _ = self.window.set_focus();
    }
    pub fn set_translucent(&mut self, on: bool, animated: bool) {
        self.translucent = on;
        if let Ok(hwnd) = self.window.hwnd() {
            still(hwnd, !animated);
        }
        self.look_behind();
        self.draw();
        if let Some(b) = &self.backdrop {
            let _ = b.fade(on as u8 as f32, 0.0);
        }
    }
    pub fn look_behind(&mut self) {
        if let Some(b) = self.backdrop.as_mut().filter(|_| self.translucent) {
            b.look_behind(None);
        }
    }
    fn draw(&mut self) {
        let (Ok(size), Ok(scale)) = (self.window.inner_size(), self.window.scale_factor()) else { return };
        if let (Some(b), true) = (&mut self.backdrop, self.translucent) {
            let _ = b.shapes(&[Shape { x: 0.0, y: 0.0, w: size.width as f32, h: size.height as f32, radius: (RADIUS * scale) as f32 }]);
        }
    }
    /// Before it goes, so that Windows still lets us choose who is next.
    pub fn hand_back(&mut self) {
        let is_front = self.window.hwnd().is_ok_and(|own| own == unsafe { GetForegroundWindow() });
        if let Some(previous) = self.previous.take().filter(|p| is_front && unsafe { IsWindow(Some(*p)) }.as_bool()) {
            let _ = unsafe { SetForegroundWindow(previous) };
        }
    }
    /// Its place without what it was given for a while.
    pub fn frame(&self) -> Option<[f64; 4]> {
        let (at, size) = (self.window.outer_position().ok()?, self.window.inner_size().ok()?);
        let height = self.own.map_or(size.height as f64, |own| own * self.window.scale_factor().unwrap_or(1.0));
        Some([at.x as f64, at.y as f64, size.width as f64, height])
    }

    /// Takes `height`, or its own again without one, and no less than `room`. False while a mouse button is down on it.
    pub fn fit(&mut self, height: Option<f64>, room: f64) -> bool {
        let (Ok(hwnd), Ok(inner), Ok(scale)) = (self.window.hwnd(), self.window.inner_size(), self.window.scale_factor()) else { return true };
        let is_front = unsafe { GetForegroundWindow() } == hwnd;
        if is_front && unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0 {
            return false;
        }
        let now = inner.height as f64 / scale;
        let base = match height {
            Some(height) => {
                self.own = None;
                height
            }
            None => self.own.unwrap_or(now),
        };
        if height.is_none() {
            // Kept until there is nothing more that needs the room.
            self.own = (room > base).then_some(base);
        }
        let mut r = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut r) }.is_err() {
            return true;
        }
        let Some(display) = Display::at(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }) else { return true };
        let range = (HEIGHTS.0 * self.size, HEIGHTS.1 * self.size);
        let wanted = base.max(room);
        // A height the user chose may be more than a note would ever ask for.
        let range = if height.is_none() { (range.0, wanted.max(range.1)) } else { range };
        let (top, height) = fitted(r.top as f64 / scale, wanted, range, display.work.y, display.work.h);
        let px = |v: f64| (v * scale).round() as i32;
        let given = px(height);
        if given == inner.height as i32 {
            return true;
        }
        self.given = given as u32;
        let frame = (r.bottom - r.top) - inner.height as i32;
        let _ = unsafe { SetWindowPos(hwnd, None, r.left, px(top), r.right - r.left, given + frame, SWP_NOZORDER | SWP_NOACTIVATE) };
        // Its events came while it was out of reach.
        self.draw();
        true
    }
    /// Whether the user gave it that height.
    pub fn resized(&mut self, height: u32) -> bool {
        self.draw();
        // A minimised window has none.
        let is_theirs = height > 0 && height.abs_diff(self.given) > 1;
        if is_theirs {
            (self.given, self.own) = (height, None);
        }
        is_theirs
    }
    pub fn rescaled(&mut self, height: u32) {
        self.given = height;
    }

    pub fn way_to_corner(&self, steps: u32) -> Vec<(i32, i32)> {
        let mut r = RECT::default();
        let Ok(hwnd) = self.window.hwnd() else { return vec![] };
        if unsafe { GetWindowRect(hwnd, &mut r) }.is_err() {
            return vec![];
        }
        let Some(d) = Display::at(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }) else { return vec![] };
        let logical = |v: i32| v as f64 / d.scale;
        let size = (logical(r.right - r.left), logical(r.bottom - r.top));
        let to = top_right(size, [d.work.x, d.work.y, d.work.w, d.work.h], CORNER_INSET);
        let step = |i: u32| {
            let eased = 1.0 - (1.0 - i as f64 / steps as f64).powi(3);
            let between = |from: i32, to: f64| (from as f64 + (to * d.scale - from as f64) * eased).round() as i32;
            (between(r.left, to.0), between(r.top, to.1))
        };
        (1..=steps).map(step).collect()
    }
    pub fn stand(&self, (x, y): (i32, i32)) {
        if let Ok(hwnd) = self.window.hwnd() {
            let _ = unsafe { SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE) };
        }
    }
}
