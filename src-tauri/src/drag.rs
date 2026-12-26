//! Moving the palette by hand. The pointer is followed only while its button is down.

use crate::guides::Guides;
use crate::shell::Shell;
use crate::windows_::{Display, MARGIN};
use ajar_core::palette::placement::{self, HeightSnap, Point};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

/// A press that barely moves is a click.
const SLOP: f64 = 3.0;

pub struct Start {
    pub window: isize,
    pub corner: Point,
    pub scale: f64,
    pub width: f64,
    pub expanded_height: f64,
    pub dark: bool,
    pub animated: bool,
}

pub fn follow(shell: &Arc<Shell>, start: Start) {
    let button = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    let pointer = || {
        let mut p = POINT::default();
        let _ = unsafe { GetCursorPos(&mut p) };
        p
    };
    let window = HWND(start.window as _);
    let from = pointer();
    let logical = |p: POINT, scale: f64| Point { x: p.x as f64 / scale, y: p.y as f64 / scale };
    let held = logical(from, start.scale);
    // Where on the panel it was taken hold of.
    let grip = Point { x: held.x - start.corner.x, y: held.y - start.corner.y };
    let Some(mut display) = Display::at(from) else { return };
    let mut drag = placement::Drag::begin(start.corner, display.home(start.width), display.work, start.expanded_height, 1.0 / start.scale);
    let (mut last, mut last_time) = (from, Instant::now());
    let mut guides: Option<Guides> = None;
    let mut dropped = None;
    while unsafe { GetAsyncKeyState(button.0 as i32) } < 0 {
        std::thread::sleep(Duration::from_millis(7));
        let now = pointer();
        if now == last || (guides.is_none() && ((now.x - from.x) as f64).hypot((now.y - from.y) as f64) / start.scale <= SLOP) {
            if let Some(g) = &guides {
                g.tick();
            }
            continue;
        }
        let seconds = last_time.elapsed().as_secs_f64();
        (last, last_time) = (now, Instant::now());
        let Some(under) = Display::at(now) else { continue };
        if under.name != display.name {
            drag.cross(under.home(start.width), under.work);
            shell.palette_crossed(under.scale);
        }
        display = under;
        let at = logical(now, display.scale);
        let next = drag.track(Point { x: at.x - grip.x, y: at.y - grip.y }, seconds);
        let at = next.snap.at;
        let px = |v: f64| ((v - MARGIN) * display.scale).round() as i32;
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
        let _ = unsafe { SetWindowPos(window, None, px(at.x), px(at.y), 0, 0, flags) };
        let shown = guides.get_or_insert_with(|| Guides::show(window, start.width, start.dark, start.animated, &display, drag.home, at));
        shown.point(&display, drag.home, at);
        if let Some(flash) = next.flash {
            shown.flash(flash);
        }
        shown.tick();
        dropped = Some(next.snap);
    }
    if let Some(snap) = dropped {
        let at_home = snap.centered && snap.height == Some(HeightSnap::Home);
        let in_the_middle = snap.centered && snap.height == Some(HeightSnap::ExpandedCenter);
        let offset = placement::offset(snap.at, display.work);
        shell.later(move |app| app.with(|c| c.palette_dropped(&display.name, (!at_home).then_some(offset), in_the_middle)));
    }
    if let Some(g) = guides {
        g.leave();
    }
}
