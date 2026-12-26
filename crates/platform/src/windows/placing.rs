//! Reading where windows are and putting them somewhere else.
//!
//! A window's own rectangle includes invisible borders to grab it by. Everything here speaks of what can be seen.

use super::input::{app_name, out_of_reach, press_desktop};
use super::windows_of::{first_of, is_suspended};
use crate::{Error, Place, Result, WindowSeen};
use ajar_core::tr;
use ajar_core::window_management::placement::Screen;
use ajar_core::window_management::Rect;
use std::collections::HashMap;
use std::sync::Mutex;
use windows::core::BOOL;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LEFT, VK_RIGHT};
use windows::Win32::UI::WindowsAndMessaging::*;

/// More than this off means the window has a will of its own.
const TOLERANCE: f64 = 2.0;

fn hwnd(window: isize) -> HWND {
    HWND(window as _)
}
fn rect(r: RECT) -> Rect {
    Rect::new(r.left as f64, r.top as f64, (r.right - r.left) as f64, (r.bottom - r.top) as f64)
}
fn style(window: HWND) -> WINDOW_STYLE {
    WINDOW_STYLE(unsafe { GetWindowLongW(window, GWL_STYLE) } as u32)
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn one(monitor: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        (*(out.0 as *mut Vec<HMONITOR>)).push(monitor);
        true.into()
    }
    let mut all: Vec<HMONITOR> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(one), LPARAM(&mut all as *mut _ as isize)) };
    all.into_iter().filter_map(screen).collect()
}
fn screen(monitor: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        return None;
    }
    let (mut x, mut y) = (96, 96);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    Some(Screen { id: monitor.0 as i64, frame: rect(info.rcMonitor), visible: rect(info.rcWork), scale: x as f64 / 96.0 })
}
fn screen_under(window: HWND) -> Option<Screen> {
    screen(unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) })
}

fn outer(window: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(window, &mut r) }.ok()?;
    Some(rect(r))
}
/// What can be seen of it.
fn frame(window: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    let seen = unsafe { DwmGetWindowAttribute(window, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32) };
    match seen {
        Ok(()) if r.right > r.left => Some(rect(r)),
        _ => outer(window),
    }
}

/// A window someone would move: up, not put away, and not part of the desktop or a passing tool of our own.
fn is_eligible(window: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() || is_suspended(window) {
            return false;
        }
        let mut name = [0u16; 64];
        let length = GetClassNameW(window, &mut name) as usize;
        let class = String::from_utf16_lossy(&name[..length]);
        if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "XamlExplorerHostIslandWindow"].contains(&&*class) {
            return false;
        }
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        // Ours with a frame are windows like any other; the palette and what floats has none.
        process != std::process::id() || GetWindowLongW(window, GWL_STYLE) as u32 & WS_SYSMENU.0 != 0
    }
}
/// The window in front, or its app's next one when that is none to move.
pub fn front() -> Option<isize> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return None;
    }
    let window = unsafe { GetAncestor(window, GA_ROOT) };
    if is_eligible(window) {
        return Some(window.0 as isize);
    }
    first_of(window, is_eligible).map(|w| w.0 as isize)
}

// ---- Fullscreen

/// Windows has no fullscreen for windows in general, so ours takes the frame off and covers the display.
/// What each window was like before stays here, for its way back.
struct Before {
    style: i32,
    placement: WINDOWPLACEMENT,
}
static COVERING: Mutex<Option<HashMap<isize, Before>>> = Mutex::new(None);

fn frameless(style: i32) -> i32 {
    style & !(WS_CAPTION.0 | WS_THICKFRAME.0) as i32
}
/// False once its app put the frame back, or the window went and another has its number.
fn covers(window: HWND) -> bool {
    let mut all = COVERING.lock().unwrap();
    if !all.as_ref().is_some_and(|a| a.contains_key(&(window.0 as isize))) {
        return false;
    }
    let still = style(window).0 & WS_THICKFRAME.0 == 0;
    if !still {
        all.as_mut().unwrap().remove(&(window.0 as isize));
    }
    still
}
/// An app's own fullscreen: only it knows the way out.
fn covers_by_itself(window: HWND) -> bool {
    let bare = style(window).0 & (WS_CAPTION.0 | WS_THICKFRAME.0) == 0;
    bare && !covers(window) && frame(window).zip(screen_under(window)).is_some_and(|(f, s)| f.contains(&s.frame))
}
/// False when the window can't be made as large as the display.
pub fn set_fullscreen(window: isize, on: bool) -> Result<bool> {
    let w = reachable(window)?;
    if on == covers(w) {
        return Ok(true);
    }
    unsafe {
        if on {
            if style(w).0 & WS_THICKFRAME.0 == 0 {
                return Ok(false);
            }
            let Some(display) = screen_under(w).map(|s| s.frame) else { return Ok(false) };
            let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
            let _ = GetWindowPlacement(w, &mut placement);
            let style = GetWindowLongW(w, GWL_STYLE);
            COVERING.lock().unwrap().get_or_insert_default().insert(window, Before { style, placement });
            if IsZoomed(w).as_bool() {
                let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            }
            SetWindowLongW(w, GWL_STYLE, frameless(GetWindowLongW(w, GWL_STYLE)));
            let _ = write(w, &display, SWP_FRAMECHANGED);
        } else {
            let Some(before) = COVERING.lock().unwrap().as_mut().and_then(|a| a.remove(&window)) else { return Ok(true) };
            uncover(w, &before);
        }
    }
    Ok(true)
}
unsafe fn uncover(window: HWND, before: &Before) {
    // The state bits belong to what follows, not to the style.
    SetWindowLongW(window, GWL_STYLE, before.style & !(WS_MAXIMIZE.0 | WS_MINIMIZE.0) as i32);
    let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    let _ = SetWindowPlacement(window, &before.placement);
}
/// Before we go: nobody else could give these windows their frames back.
pub fn leave_all() {
    let all = COVERING.lock().unwrap().take().unwrap_or_default();
    for (window, before) in all {
        let window = hwnd(window);
        if unsafe { IsWindow(Some(window)) }.as_bool() && style(window).0 & WS_THICKFRAME.0 == 0 {
            unsafe { uncover(window, &before) };
        }
    }
}

// ---- Placing

fn reachable(window: isize) -> Result<HWND> {
    let w = hwnd(window);
    if out_of_reach(w) {
        return Err(Error(tr!("%@ runs as administrator, so its window can’t be moved.", app_name(w))));
    }
    // Everything below waits for the window's answer.
    if unsafe { IsHungAppWindow(w) }.as_bool() {
        return Err(Error(tr!("%@ is not responding, so its window can’t be moved.", app_name(w))));
    }
    Ok(w)
}
/// None for a window that has gone or was put away.
pub fn look_at(window: isize) -> Result<Option<WindowSeen>> {
    if !unsafe { IsWindow(Some(hwnd(window))) }.as_bool() || !is_eligible(hwnd(window)) {
        return Ok(None);
    }
    let w = reachable(window)?;
    let is_fullscreen = covers(w);
    if covers_by_itself(w) {
        return Err(Error(tr!("%@ is showing something in fullscreen. Leave that first.", app_name(w))));
    }
    let style = style(w).0;
    let can_resize = is_fullscreen || style & WS_THICKFRAME.0 != 0;
    let can_move = can_resize || style & (WS_CAPTION.0 | WS_SYSMENU.0) != 0;
    Ok(frame(w).map(|frame| WindowSeen { frame, is_fullscreen, can_move, can_resize }))
}

/// Gives it an outer rectangle.
fn write(window: HWND, to: &Rect, more: SET_WINDOW_POS_FLAGS) -> windows::core::Result<()> {
    let flags = SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | more;
    unsafe { SetWindowPos(window, None, to.x as i32, to.y as i32, to.width as i32, to.height as i32, flags) }
}
/// Puts what can be seen of it at `target`.
fn put(window: HWND, target: &Rect) -> windows::core::Result<Rect> {
    let t = target.rounded();
    // The borders change with the display's scale, so what they were is asked again once it is there.
    for _ in 0..2 {
        let (Some(all), Some(seen)) = (outer(window), frame(window)) else { break };
        let borders = [seen.x - all.x, seen.y - all.y, all.right() - seen.right(), all.bottom() - seen.bottom()];
        let to = Rect::new(t.x - borders[0], t.y - borders[1], t.width + borders[0] + borders[2], t.height + borders[1] + borders[3]);
        write(window, &to, SET_WINDOW_POS_FLAGS(0))?;
        if frame(window).is_some_and(|f| near(&f, &t)) {
            break;
        }
    }
    Ok(frame(window).unwrap_or(t))
}
fn near(a: &Rect, b: &Rect) -> bool {
    let off = |a: f64, b: f64| (a - b).abs() > 0.5;
    !(off(a.x, b.x) || off(a.y, b.y) || off(a.width, b.width) || off(a.height, b.height))
}
pub fn place(window: isize, to: &Place) -> Result<Rect> {
    let w = reachable(window)?;
    let failed = |_| Error(tr!("%@ would not let its window be moved.", app_name(w)));
    let was = frame(w).ok_or_else(|| Error(tr!("That window has gone.")))?;
    let zoomed = unsafe { IsZoomed(w) }.as_bool();
    let kept = |slot: Rect| to.canvas.map_or(slot, |c| slot.clamped(&c));
    if zoomed {
        if to.whole && near(&was, &to.frame) {
            return Ok(was);
        }
        // A maximized window has to come down first, or Windows would still think it is up.
        let _ = unsafe { ShowWindow(w, SW_SHOWNOACTIVATE) };
    }
    if !to.resizes {
        let now = frame(w).unwrap_or(was);
        return put(w, &kept(to.anchor.place(now.width, now.height, &to.frame))).map_err(failed);
    }
    let mut now = match put(w, &to.frame) {
        Ok(now) => now,
        Err(e) => {
            let _ = put(w, &was);
            return Err(failed(e));
        }
    };
    if to.whole && style(w).contains(WS_MAXIMIZEBOX) {
        // Truly maximized, so that its corners, its button and dragging it down all work as they should.
        let _ = unsafe { ShowWindow(w, SW_MAXIMIZE) };
        return Ok(frame(w).unwrap_or(now));
    }
    // It has a least size: placed once more where the command wanted its edge, and then left in peace.
    if now.width > to.frame.width + TOLERANCE || now.height > to.frame.height + TOLERANCE {
        now = put(w, &kept(to.anchor.place(now.width, now.height, &to.frame))).unwrap_or(now);
    }
    Ok(now)
}

/// By the shortcut Windows has for it: no interface it documents switches desktops.
pub fn switch_desktop(next: bool) -> Result<()> {
    match press_desktop(if next { VK_RIGHT } else { VK_LEFT }) {
        true => Ok(()),
        false => Err(Error(tr!("Windows did not let the desktop be switched."))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ajar_core::window_management::placement::{Align, Anchor};
    use std::sync::mpsc::channel;
    use windows::core::w;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;

    /// A plain window on a thread that answers for it, at least 300 by 200 pixels large.
    fn with_window(extra: WINDOW_STYLE, test: impl FnOnce(isize)) {
        unsafe extern "system" fn proc(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
            if m == WM_GETMINMAXINFO {
                (*(b.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 300, y: 200 };
                return LRESULT(0);
            }
            DefWindowProcW(w, m, a, b)
        }
        let (tell, told) = channel();
        let thread = std::thread::spawn(move || unsafe {
            let instance = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: w!("PlacingTest"), ..Default::default() };
            RegisterClassW(&class);
            let style = WS_CAPTION | WS_SYSMENU | WS_VISIBLE | extra;
            let window = CreateWindowExW(Default::default(), w!("PlacingTest"), w!("Placing"), style, 100, 100, 500, 400, None, None, Some(instance), None);
            tell.send((window.unwrap().0 as isize, GetCurrentThreadId())).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
        });
        let (window, id) = told.recv().unwrap();
        test(window);
        let _ = unsafe { PostThreadMessageW(id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        thread.join().unwrap();
    }
    fn place_at(frame: Rect) -> Place {
        Place { frame, anchor: Anchor::new(Align::Max, Align::Max), canvas: None, resizes: true, whole: false }
    }

    #[test]
    fn displays_are_read_with_their_work_area() {
        let all = screens();
        assert!(!all.is_empty());
        for s in all {
            assert!(s.frame.contains(&s.visible) && s.visible.area() > 0.0 && s.scale >= 1.0, "{s:?}");
        }
    }
    #[test]
    fn what_is_seen_of_a_window_lands_on_the_pixel() {
        with_window(WS_THICKFRAME | WS_MAXIMIZEBOX, |w| {
            let seen = look_at(w).unwrap().unwrap();
            assert!(seen.can_move && seen.can_resize && !seen.is_fullscreen);
            let to = Rect::new(60.0, 40.0, 480.0, 320.0);
            assert_eq!(place(w, &place_at(to)).unwrap(), to);
            assert_eq!(look_at(w).unwrap().unwrap().frame, to);
            // Too small for it: it keeps its size and the corner that was meant.
            let small = place(w, &place_at(Rect::new(400.0, 300.0, 100.0, 100.0))).unwrap();
            assert!(small.width > 200.0 && (small.right() - 500.0).abs() < 1.0 && (small.bottom() - 400.0).abs() < 1.0, "{small:?}");
        });
    }
    #[test]
    fn a_whole_display_means_maximized() {
        with_window(WS_THICKFRAME | WS_MAXIMIZEBOX, |w| {
            let area = screen_under(hwnd(w)).unwrap().visible;
            let now = place(w, &Place { whole: true, ..place_at(area) }).unwrap();
            assert!(unsafe { IsZoomed(hwnd(w)) }.as_bool());
            assert!((now.width - area.width).abs() <= TOLERANCE && (now.height - area.height).abs() <= TOLERANCE, "{now:?} {area:?}");
            let to = Rect::new(60.0, 40.0, 480.0, 320.0);
            assert_eq!(place(w, &place_at(to)).unwrap(), to);
            assert!(!unsafe { IsZoomed(hwnd(w)) }.as_bool());
        });
    }
    #[test]
    fn fullscreen_covers_the_display_and_goes_back() {
        with_window(WS_THICKFRAME | WS_MAXIMIZEBOX, |w| {
            let before = (look_at(w).unwrap().unwrap().frame, style(hwnd(w)));
            assert!(set_fullscreen(w, true).unwrap());
            let seen = look_at(w).unwrap().unwrap();
            assert!(seen.is_fullscreen);
            assert_eq!(seen.frame, screen_under(hwnd(w)).unwrap().frame);
            assert!(set_fullscreen(w, false).unwrap());
            assert_eq!((look_at(w).unwrap().unwrap().frame, style(hwnd(w))), before);
        });
    }
    #[test]
    fn a_window_of_one_size_only_moves() {
        with_window(WINDOW_STYLE(0), |w| {
            let seen = look_at(w).unwrap().unwrap();
            assert!(seen.can_move && !seen.can_resize);
            assert!(!set_fullscreen(w, true).unwrap());
            let now = place(w, &Place { resizes: false, ..place_at(Rect::new(0.0, 0.0, 800.0, 600.0)) }).unwrap();
            assert_eq!((now.width, now.height, now.right(), now.bottom()), (seen.frame.width, seen.frame.height, 800.0, 600.0));
        });
    }
}
