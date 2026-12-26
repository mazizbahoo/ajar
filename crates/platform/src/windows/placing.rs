//! Reading where windows are and putting them somewhere else.
//!
//! A window's own rectangle includes invisible borders to grab it by. Everything here speaks of what can be seen.

use super::input::{app_name, bring_forward, name_or, out_of_reach, press_desktop};
use super::windows_of::{all, first_of, is_elsewhere, is_suspended, AppWindow};
use crate::{Error, OpenWindow, Place, Result, WindowSeen};
use ajar_core::tr;
use ajar_core::window_management::layouts::{Display, LiveDisplay};
use ajar_core::window_management::placement::Screen;
use ajar_core::window_management::Rect;
use std::collections::HashMap;
use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Devices::Display::*;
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
pub fn exists(window: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(window))) }.as_bool()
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
/// The same with what each is called and a name that stays the same.
pub fn displays() -> Vec<LiveDisplay> {
    let known = monitors();
    let mut all = vec![];
    for screen in screens() {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        let _ = unsafe { GetMonitorInfoW(HMONITOR(screen.id as _), &mut info as *mut _ as *mut MONITORINFO) };
        let source = text(&info.szDevice);
        let display = known.get(&source).cloned().unwrap_or_else(|| {
            // Behind a remote connection there is no monitor to ask.
            let number = source.trim_start_matches(|c: char| !c.is_ascii_digit()).to_owned();
            Display { name: tr!("Display %@", number), uuid: source }
        });
        all.push(LiveDisplay { display, screen });
    }
    all
}
fn text(units: &[u16]) -> String {
    String::from_utf16_lossy(units.split(|u| *u == 0).next().unwrap_or_default())
}
/// Every monitor in use by the source that draws on it. Its device path outlives restarts and unplugging.
fn monitors() -> HashMap<String, Display> {
    unsafe {
        let (mut paths, mut modes) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).is_err() {
            return HashMap::new();
        }
        let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, path.as_mut_ptr(), &mut modes, mode.as_mut_ptr(), None).is_err() {
            return HashMap::new();
        }
        path.truncate(paths as usize);
        let mut all = HashMap::new();
        for p in path {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of_val(&source) as u32,
                adapterId: p.sourceInfo.adapterId,
                id: p.sourceInfo.id,
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size: size_of_val(&target) as u32,
                adapterId: p.targetInfo.adapterId,
                id: p.targetInfo.id,
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 || DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
            let (uuid, name) = (text(&target.monitorDevicePath).to_lowercase(), text(&target.monitorFriendlyDeviceName));
            // A mirrored pair is one place to put windows: the first stands for both.
            if !uuid.is_empty() {
                let name = if name.is_empty() { tr!("Built-in Display") } else { name };
                all.entry(text(&source.viewGdiDeviceName)).or_insert(Display { uuid, name });
            }
        }
        all
    }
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

/// Every app's windows but ours, from front to back.
pub fn open_windows() -> Vec<OpenWindow> {
    let own = std::process::id();
    all().into_iter().filter(|w| w.process != own && !w.identities.is_empty()).filter_map(opened).collect()
}
fn opened(w: AppWindow) -> Option<OpenWindow> {
    let window = w.window;
    let is_minimized = unsafe { IsIconic(window) }.as_bool();
    let frame = if is_minimized { normal_frame(window)? } else { frame(window)? };
    // Some apps keep a window of no size for messages only.
    if frame.width < 2.0 || frame.height < 2.0 {
        return None;
    }
    let mut title = [0u16; 512];
    let length = unsafe { GetWindowTextW(window, &mut title) } as usize;
    let (style, covered) = (style(window).0, covers(window));
    let resizes = covered || style & WS_THICKFRAME.0 != 0;
    Some(OpenWindow {
        window: window.0 as isize,
        process: w.process,
        executable: w.identities.iter().find(|i| i.ends_with(".exe")).map(Into::into),
        app_name: name_or(&w.identities),
        identities: w.identities,
        title: String::from_utf16_lossy(&title[..length]),
        frame,
        is_minimized,
        is_fullscreen: !is_minimized && (covered || covers_by_itself(window)),
        can_move: resizes || style & (WS_CAPTION.0 | WS_SYSMENU.0) != 0,
        can_resize: resizes,
        can_minimize: style & WS_MINIMIZEBOX.0 != 0,
        is_elsewhere: is_elsewhere(window),
        blocked: reachable(window.0 as isize).err().map(|e| e.0),
    })
}
fn normal_frame(window: HWND) -> Option<Rect> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(window, &mut p) }.ok()?;
    Some(rect(p.rcNormalPosition))
}
pub fn focus(window: isize) -> Result<()> {
    let w = hwnd(window);
    if !unsafe { IsWindow(Some(w)) }.as_bool() {
        return Err(Error(tr!("That window has gone.")));
    }
    if unsafe { IsIconic(w) }.as_bool() {
        let _ = unsafe { ShowWindowAsync(w, SW_RESTORE) };
    }
    match bring_forward(w, true) {
        true => Ok(()),
        false => Err(Error(tr!("%@ could not be brought forward.", app_name(w)))),
    }
}
/// Without waiting for its app.
pub fn minimize(window: isize) -> Result<()> {
    let w = hwnd(window);
    let _ = unsafe { ShowWindowAsync(w, SW_SHOWMINNOACTIVE) };
    // Windows drops this without a word for one that runs as administrator.
    if out_of_reach(w) { Err(Error(tr!("%@ runs as administrator, so its window can’t be minimized.", app_name(w)))) } else { Ok(()) }
}

/// Back out of the taskbar, maximized again if it was, and never in front of what is in use.
pub fn restore(window: isize) -> Result<()> {
    let w = reachable(window)?;
    unsafe {
        if !IsIconic(w).as_bool() {
            return Ok(());
        }
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let _ = GetWindowPlacement(w, &mut p);
        let was_maximized = p.flags.contains(WPF_RESTORETOMAXIMIZED);
        let front = GetForegroundWindow();
        let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
        if was_maximized && !IsZoomed(w).as_bool() {
            // Windows has no way to maximize that leaves the focus alone, so it is handed back.
            let _ = ShowWindow(w, SW_MAXIMIZE);
            let _ = SetForegroundWindow(front);
        }
    }
    Ok(())
}
pub fn stack(windows: &[isize]) -> Result<()> {
    let Some((first, others)) = windows.split_first() else { return Ok(()) };
    let done = focus(*first);
    let mut above = hwnd(*first);
    for other in others {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
        if unsafe { SetWindowPos(hwnd(*other), Some(above), 0, 0, 0, 0, flags) }.is_ok() {
            above = hwnd(*other);
        }
    }
    done
}
pub fn display_in_use(under_pointer: bool) -> Option<i64> {
    let monitor = unsafe {
        let mut at = POINT::default();
        match under_pointer && GetCursorPos(&mut at).is_ok() {
            true => MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST),
            false => MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY),
        }
    };
    (!monitor.is_invalid()).then_some(monitor.0 as i64)
}

// ---- Fullscreen

/// Windows has no fullscreen for windows in general, so ours takes the frame off and covers the display.
/// What a window was like before is kept on the window itself, so it finds its way back even after a crash of ours.
struct Before {
    style: i32,
    placement: WINDOWPLACEMENT,
}
const KEPT: [PCWSTR; 3] = [w!("Uncovered.About"), w!("Uncovered.From"), w!("Uncovered.To")];
impl Before {
    fn of(window: HWND) -> Option<Self> {
        let [about, from, to] = KEPT.map(|name| unsafe { GetPropW(window, name) }.0 as u64);
        // Without the mark there is nothing, for the rest may well be zero.
        if about >> 32 & 1 == 0 {
            return None;
        }
        let point = |v: u64| (v as u32 as i32, (v >> 32) as u32 as i32);
        let ((left, top), (right, bottom)) = (point(from), point(to));
        let placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            flags: WINDOWPLACEMENT_FLAGS((about >> 48) as u32 & 0xFF),
            showCmd: (about >> 40) as u32 & 0xFF,
            // Where a maximized window stands is Windows' own business.
            ptMaxPosition: POINT { x: -1, y: -1 },
            ptMinPosition: POINT { x: -1, y: -1 },
            rcNormalPosition: RECT { left, top, right, bottom },
        };
        Some(Self { style: about as u32 as i32, placement })
    }
    fn keep(&self, window: HWND) -> windows::core::Result<()> {
        let (p, r) = (&self.placement, &self.placement.rcNormalPosition);
        let two = |a: i32, b: i32| a as u32 as u64 | (b as u32 as u64) << 32;
        let about = self.style as u32 as u64 | 1 << 32 | ((p.showCmd & 0xFF) as u64) << 40 | ((p.flags.0 & 0xFF) as u64) << 48;
        for (name, value) in KEPT.into_iter().zip([about, two(r.left, r.top), two(r.right, r.bottom)]) {
            unsafe { SetPropW(window, name, Some(HANDLE(value as _))) }?;
        }
        Ok(())
    }
    fn forget(window: HWND) {
        KEPT.into_iter().for_each(|name| drop(unsafe { RemovePropW(window, name) }));
    }
}

fn frameless(style: i32) -> i32 {
    style & !(WS_CAPTION.0 | WS_THICKFRAME.0) as i32
}
/// False once its app put the frame back, or the window went and another has its number.
fn covers(window: HWND) -> bool {
    if Before::of(window).is_none() {
        return false;
    }
    let still = style(window).0 & WS_THICKFRAME.0 == 0;
    if !still {
        Before::forget(window);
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
            if (Before { style, placement }).keep(w).is_err() {
                Before::forget(w);
                return Ok(false);
            }
            if IsZoomed(w).as_bool() {
                let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            }
            SetWindowLongW(w, GWL_STYLE, frameless(GetWindowLongW(w, GWL_STYLE)));
            let _ = write(w, &display, SWP_FRAMECHANGED);
        } else {
            let Some(before) = Before::of(w) else { return Ok(true) };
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
    Before::forget(window);
}
/// Before we go, and as we start in case we once went without a word: nobody else could give them their frames back.
pub fn leave_all() {
    for window in all().into_iter().map(|w| w.window).filter(|w| covers(*w)) {
        if let Some(before) = Before::of(window) {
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
    if unsafe { IsIconic(w) }.as_bool() {
        let _ = unsafe { ShowWindow(w, SW_SHOWNOACTIVATE) };
    }
    // Only now: a minimized window says it is far off every display.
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
        let mut now = frame(w).unwrap_or(was);
        // On a display of another scale it may take a size of its own accord, and is lined up again by that.
        for _ in 0..3 {
            let target = kept(to.anchor.place(now.width, now.height, &to.frame)).rounded();
            if (now.x - target.x).abs() <= 0.5 && (now.y - target.y).abs() <= 0.5 {
                break;
            }
            let Some(all) = outer(w) else { break };
            let at = Rect::new(target.x - (now.x - all.x), target.y - (now.y - all.y), 0.0, 0.0);
            write(w, &at, SWP_NOSIZE).map_err(failed)?;
            now = frame(w).unwrap_or(target);
        }
        return Ok(now);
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
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;

    /// A plain window on a thread that answers for it, at least 300 by 200 pixels large.
    fn with_window(extra: WINDOW_STYLE, test: impl FnOnce(isize)) {
        with_window_of(w!("PlacingTest"), extra, test)
    }
    fn with_window_of(class_name: PCWSTR, extra: WINDOW_STYLE, test: impl FnOnce(isize)) {
        let name = class_name.as_ptr() as usize;
        unsafe extern "system" fn proc(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
            if m == WM_GETMINMAXINFO {
                (*(b.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 300, y: 200 };
                return LRESULT(0);
            }
            DefWindowProcW(w, m, a, b)
        }
        let (tell, told) = channel();
        let thread = std::thread::spawn(move || unsafe {
            let name = PCWSTR(name as *const u16);
            let instance = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: name, ..Default::default() };
            RegisterClassW(&class);
            let style = WS_CAPTION | WS_SYSMENU | WS_VISIBLE | extra;
            let window = CreateWindowExW(Default::default(), name, w!("Placing"), style, 100, 100, 500, 400, None, None, Some(instance), None);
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
    fn displays_are_told_apart_by_a_name_that_stays() {
        let (all, again) = (displays(), displays());
        assert_eq!(all.len(), screens().len());
        assert!(all.iter().all(|d| !d.display.uuid.is_empty() && !d.display.name.is_empty()), "{all:?}");
        assert_eq!(all, again);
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
    fn a_window_is_listed_put_away_and_brought_forward() {
        with_window(WS_THICKFRAME | WS_MINIMIZEBOX, |w| {
            let now = || all().into_iter().find(|a| a.window.0 as isize == w).and_then(opened).expect("not listed");
            let up = now();
            assert_eq!((&*up.title, up.is_minimized, up.can_move, up.can_minimize, up.is_elsewhere), ("Placing", false, true, true, false));
            assert_eq!((up.frame, up.blocked), (frame(hwnd(w)).unwrap(), None));
            minimize(w).unwrap();
            let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while !now().is_minimized && std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let down = now();
            assert!(down.is_minimized && down.frame.width >= 400.0, "{down:?}");
            focus(w).unwrap();
            let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while (now().is_minimized || front() != Some(w)) && std::time::Instant::now() < end {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            assert!(!now().is_minimized && front() == Some(w), "{:?} in front of {w}, {:?}", front(), now());
        });
    }
    #[test]
    fn a_maximized_window_comes_out_of_the_taskbar_maximized() {
        with_window(WS_THICKFRAME | WS_MAXIMIZEBOX | WS_MINIMIZEBOX, |w| {
            let h = hwnd(w);
            let settled = |f: &dyn Fn() -> bool| {
                let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
                while !f() && std::time::Instant::now() < end {
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                f()
            };
            for maximized in [false, true] {
                if maximized {
                    let _ = unsafe { ShowWindow(h, SW_MAXIMIZE) };
                }
                minimize(w).unwrap();
                assert!(settled(&|| unsafe { IsIconic(h) }.as_bool()));
                restore(w).unwrap();
                assert!(settled(&|| unsafe { !IsIconic(h).as_bool() && IsZoomed(h).as_bool() == maximized }), "{maximized}");
            }
        });
    }
    #[test]
    fn windows_stand_behind_the_first_in_the_order_given() {
        with_window(WS_THICKFRAME, |a| {
            with_window_of(w!("PlacingTestB"), WS_THICKFRAME, |b| {
                let order = || {
                    let all: Vec<isize> = all().iter().map(|w| w.window.0 as isize).filter(|w| *w == a || *w == b).collect();
                    all
                };
                for wanted in [[a, b], [b, a]] {
                    let _ = stack(&wanted);
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    assert_eq!(order(), wanted);
                }
                assert!(display_in_use(true).is_some_and(|d| screens().iter().any(|s| s.id == d)));
            });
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
