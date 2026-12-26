//! The dotted lines a drag of the palette can line up with: three thin windows that nothing can click.

use crate::windows_::Display;
use ajar_core::palette::placement::guides::{self, Line, WIDTH};
use ajar_core::palette::placement::{Flash, Point, Rect};
use std::time::Instant;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const FADE: f64 = 0.24;
type Rgba = [f64; 4];
/// Color.dropGuide and Color.dropGuideArmed, for dark and light.
fn colors(dark: bool) -> (Rgba, Rgba) {
    match dark {
        true => ([1.0, 1.0, 1.0, 0.35], [0.0, 145.0 / 255.0, 1.0, 1.0]),
        false => ([0.0, 0.0, 0.0, 0.35], [0.0, 136.0 / 255.0, 1.0, 1.0]),
    }
}
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct Guides {
    windows: [HWND; 3],
    /// The panel, which they stand behind.
    panel: HWND,
    width: f64,
    dark: bool,
    animated: bool,
    display: Rect,
    scale: f64,
    home: Point,
    at: Point,
    shown: Instant,
    /// Since when they light up: the vertical ones, then the horizontal one.
    lit: [Option<Instant>; 2],
}
impl Guides {
    pub fn show(panel: HWND, width: f64, dark: bool, animated: bool, display: &Display, home: Point, at: Point) -> Self {
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let windows = [(); 3].map(|_| {
            unsafe { CreateWindowExW(style, w!("Static"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None) }.unwrap_or_default()
        });
        let guides = Self {
            windows,
            panel,
            width,
            dark,
            animated,
            display: display.bounds,
            scale: display.scale,
            home,
            at,
            shown: Instant::now(),
            lit: [None; 2],
        };
        guides.draw(1.0);
        guides
    }
    pub fn point(&mut self, display: &Display, home: Point, at: Point) {
        (self.display, self.scale, self.home, self.at) = (display.bounds, display.scale, home, at);
    }
    pub fn flash(&mut self, flash: Flash) {
        let now = Some(Instant::now());
        self.lit = [now.filter(|_| flash != Flash::Horizontal), now.filter(|_| flash != Flash::Vertical)];
    }
    /// One step of whatever is moving.
    pub fn tick(&self) {
        self.draw(1.0);
        pump();
    }
    pub fn leave(self) {
        let start = Instant::now();
        while self.animated && start.elapsed().as_secs_f64() < FADE {
            self.draw(1.0 - ease(start.elapsed().as_secs_f64() / FADE));
            pump();
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
    }
    fn eased(&self, seconds: f64) -> f64 {
        if self.animated { ease(seconds / FADE) } else { 1.0 }
    }
    fn draw(&self, strength: f64) {
        let (plain, armed) = colors(self.dark);
        let (vertical, horizontal) = guides::opacity(self.at, self.home);
        let entering = self.eased(self.shown.elapsed().as_secs_f64());
        for (line, window) in guides::lines(self.home, self.width, self.display).iter().zip(self.windows) {
            // Lit for twice the time it takes to change.
            let lit = self.lit[!line.vertical as usize].map_or(0.0, |since| {
                let t = since.elapsed().as_secs_f64();
                if t < FADE * 2.0 { self.eased(t) } else { 1.0 - self.eased(t - FADE * 2.0) }
            });
            let color = std::array::from_fn(|i| plain[i] + (armed[i] - plain[i]) * lit);
            let opacity = if line.vertical { vertical } else { horizontal };
            let _ = paint(window, self.panel, line, self.scale, color, opacity * entering * strength);
        }
    }
}
impl Drop for Guides {
    fn drop(&mut self) {
        for w in self.windows {
            let _ = unsafe { DestroyWindow(w) };
        }
    }
}

/// These windows belong to the thread of the drag, so it answers for them.
fn pump() {
    let mut message = MSG::default();
    unsafe {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    }
}

fn paint(window: HWND, behind: HWND, line: &Line, scale: f64, color: Rgba, opacity: f64) -> windows::core::Result<()> {
    let px = |v: f64| (v * scale).round() as i32;
    let thick = px(WIDTH).max(1);
    let size = if line.vertical { SIZE { cx: thick, cy: px(line.strip.h) } } else { SIZE { cx: px(line.strip.w), cy: thick } };
    let at = POINT { x: px(line.strip.x), y: px(line.strip.y) };
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: -size.cy,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let part = |v: f64| (v * color[3] * 255.0).round() as u32;
    let ink = part(1.0) << 24 | part(color[0]) << 16 | part(color[1]) << 8 | part(color[2]);
    unsafe {
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size.cx * size.cy) as usize);
        for (from, to) in line.dashes() {
            for (along, across) in (px(from)..px(to)).flat_map(|i| (0..thick).map(move |t| (i, t))) {
                let (x, y) = if line.vertical { (across, along) } else { (along, across) };
                if let Some(p) = pixels.get_mut((y * size.cx + x) as usize) {
                    *p = ink;
                }
            }
        }
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bitmap.into());
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity * 255.0).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let done = UpdateLayeredWindow(window, None, Some(&at), Some(&size), Some(dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        done?;
        if !IsWindowVisible(window).as_bool() {
            SetWindowPos(window, Some(behind), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
        }
    }
    Ok(())
}
