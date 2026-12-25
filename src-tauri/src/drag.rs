//! Moving the palette by hand. The pointer is followed only while its button is down.

use crate::shell::Shell;
use crate::windows_::{Display, MARGIN};
use ajar_core::palette::placement::{self, Point, Snap};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

const SNAP: f64 = 8.0;
/// A press that barely moves is a click.
const SLOP: f64 = 3.0;

pub struct Start {
    pub window: isize,
    pub corner: Point,
    pub scale: f64,
    pub width: f64,
    pub expanded_height: f64,
}

pub fn follow(shell: &Shell, start: Start) {
    let button = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    let pointer = || {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        p
    };
    let from = pointer();
    let (mut last, mut last_time) = (from, Instant::now());
    let mut snap: Option<Snap> = None;
    let mut moved = false;
    while unsafe { GetAsyncKeyState(button.0 as i32) } < 0 {
        std::thread::sleep(Duration::from_millis(7));
        let now = pointer();
        if now == last {
            continue;
        }
        let travel = |a: POINT, b: POINT| ((a.x - b.x) as f64).hypot((a.y - b.y) as f64) / start.scale;
        if !moved && travel(now, from) <= SLOP {
            continue;
        }
        moved = true;
        let speed = travel(now, last) / last_time.elapsed().as_secs_f64().max(0.001);
        (last, last_time) = (now, Instant::now());
        let Some(display) = Display::at(now) else { continue };
        let free = Point {
            x: start.corner.x + (now.x - from.x) as f64 / start.scale,
            y: start.corner.y + (now.y - from.y) as f64 / start.scale,
        };
        let center = placement::expanded_center_y(display.work, start.expanded_height);
        let next = placement::snapped(free, display.home(start.width), center, SNAP, snap, speed);
        snap = Some(next);
        let px = |v: f64| ((v - MARGIN) * start.scale).round() as i32;
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let _ = unsafe { SetWindowPos(HWND(start.window as _), None, px(next.at.x), px(next.at.y), 0, 0, flags) };
    }
    let (Some(snap), Some(display)) = (snap, Display::at(last)) else { return };
    let at_home = snap.centered && snap.height == Some(placement::HeightSnap::Home);
    let offset = placement::offset(snap.at, display.work);
    shell.later(move |app| app.with(|c| c.palette_dropped(&display.name, (!at_home).then_some(offset))));
}
