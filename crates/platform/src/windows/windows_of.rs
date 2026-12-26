//! Which apps show a window, and closing them.

use crate::{Error, QuitMode, Result};
use ajar_core::tr;
use std::collections::{HashMap, HashSet};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct AppWindow {
    pub window: HWND,
    pub process: u32,
    pub identities: Vec<String>,
}

/// Top-level windows a person would call an app's: visible, on some desktop, and not a tool palette. From front to back.
pub fn all() -> Vec<AppWindow> {
    unsafe extern "system" fn collect(window: HWND, out: LPARAM) -> BOOL {
        let out = &mut *(out.0 as *mut Vec<HWND>);
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        let tool = style & WS_EX_TOOLWINDOW.0 != 0 && style & WS_EX_APPWINDOW.0 == 0;
        if IsWindowVisible(window).as_bool() && !tool && GetWindow(window, GW_OWNER).is_err() {
            out.push(window);
        }
        true.into()
    }
    let mut windows: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut windows as *mut _ as isize)) };
    let mut known: HashMap<u32, Vec<String>> = HashMap::new();
    windows
        .into_iter()
        .filter(|w| !is_suspended(*w))
        .map(|window| {
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
            let identities = known.entry(process).or_insert_with(|| process_identities(process)).clone();
            let identities = owner(window, identities);
            AppWindow { window, process, identities }
        })
        .collect()
}

/// A Store app's frame belongs to a shared host; the window itself knows whose it is.
fn owner(window: HWND, process: Vec<String>) -> Vec<String> {
    if process.iter().any(|i| i.ends_with("\\applicationframehost.exe")) {
        window_identity(window).into_iter().collect()
    } else {
        process
    }
}
/// The process behind a window and every name its app goes by, the most telling first.
pub fn identities_of(window: HWND) -> (u32, Vec<String>) {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    (process, owner(window, process_identities(process)))
}

/// A window the app itself hid is no sign of it running; one on another virtual desktop is.
pub fn is_suspended(window: HWND) -> bool {
    const BY_APP: u32 = 1;
    cloaked(window) & BY_APP != 0
}
/// Windows itself hides those of the other virtual desktops.
pub fn is_elsewhere(window: HWND) -> bool {
    const BY_SHELL: u32 = 2;
    cloaked(window) & BY_SHELL != 0
}
fn cloaked(window: HWND) -> u32 {
    let mut cloaked = 0u32;
    let _ = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4) };
    cloaked
}

fn process_identities(process: u32) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
            return out;
        };
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        if GetApplicationUserModelId(handle, &mut length, Some(PWSTR(buffer.as_mut_ptr()))).is_ok() && length > 1 {
            out.push(String::from_utf16_lossy(&buffer[..length as usize - 1]).to_lowercase());
        }
        let mut length = buffer.len() as u32;
        if QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length).is_ok() {
            out.push(String::from_utf16_lossy(&buffer[..length as usize]).to_lowercase());
        }
        let _ = CloseHandle(handle);
    }
    out
}

fn window_identity(window: HWND) -> Option<String> {
    super::com();
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        let id = store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string();
        (!id.is_empty()).then(|| id.to_lowercase())
    }
}

pub fn running() -> HashSet<String> {
    all().into_iter().flat_map(|w| w.identities).collect()
}

/// Whether any process is this app, with a window or without.
pub fn is_alive(identity: &str) -> bool {
    let mut ids = vec![0u32; 4096];
    let mut size = 0;
    let read = unsafe { EnumProcesses(ids.as_mut_ptr(), (ids.len() * 4) as u32, &mut size) };
    ids.truncate(if read.is_ok() { size as usize / 4 } else { 0 });
    ids.into_iter().any(|id| process_identities(id).iter().any(|i| i == identity))
}

/// The apps "every app" means: all with a window but File Explorer, as the original spares Finder, and ourselves.
fn foreign() -> impl Iterator<Item = AppWindow> {
    let own = std::process::id();
    all().into_iter().filter(move |w| w.process != own && !w.identities.is_empty() && !w.identities.iter().any(|i| i.ends_with("\\explorer.exe")))
}
pub fn others() -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for w in foreign() {
        if !out.contains(&w.identities[0]) {
            out.push(w.identities[0].clone());
        }
    }
    out
}
fn of(identity: &str) -> impl Iterator<Item = AppWindow> + '_ {
    all().into_iter().filter(move |w| w.identities.iter().any(|i| i == identity))
}
/// The app's next window that will do, seen from one that will not. From front to back.
pub fn first_of(window: HWND, will_do: impl Fn(HWND) -> bool) -> Option<HWND> {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    all().into_iter().filter(|w| w.process == process).map(|w| w.window).find(|w| will_do(*w))
}
/// Brings the app's last used window forward, out of the taskbar if it has to. False when it has none.
pub fn show(identity: &str) -> bool {
    let mine: Vec<HWND> = of(identity).map(|w| w.window).collect();
    let minimized = |w: &HWND| unsafe { IsIconic(*w) }.as_bool();
    // From front to back, as Windows lists them.
    let Some(window) = mine.iter().find(|w| !minimized(w)).or(mine.first()) else { return false };
    if minimized(window) {
        let _ = unsafe { ShowWindowAsync(*window, SW_RESTORE) };
    }
    super::input::bring_forward(*window, true)
}
pub fn hide(identity: &str) -> Result<()> {
    minimize(of(identity))
}
/// Windows hides apps by minimizing them.
pub fn hide_all_but(kept: Option<&str>) -> Result<()> {
    let own = std::process::id();
    minimize(all().into_iter().filter(|w| w.process != own && !w.identities.iter().any(|i| Some(i.as_str()) == kept)))
}
fn minimize(windows: impl Iterator<Item = AppWindow>) -> Result<()> {
    let mut refused = false;
    for w in windows.filter(|w| !unsafe { IsIconic(w.window) }.as_bool()) {
        refused |= !unsafe { ShowWindowAsync(w.window, SW_SHOWMINNOACTIVE) }.as_bool();
    }
    match refused {
        true => Err(Error(tr!("Some apps run as administrator and could not be hidden."))),
        false => Ok(()),
    }
}
/// An app counts as hidden when none of its windows can be seen. Tells how many came back.
pub fn unhide_all() -> usize {
    let mut apps: HashMap<String, Vec<HWND>> = HashMap::new();
    for w in all().into_iter().filter(|w| !w.identities.is_empty()) {
        apps.entry(w.identities[0].clone()).or_default().push(w.window);
    }
    apps.retain(|_, all| all.iter().all(|w| unsafe { IsIconic(*w) }.as_bool()));
    for window in apps.values().flatten() {
        let _ = unsafe { ShowWindowAsync(*window, SW_SHOWNOACTIVATE) };
    }
    apps.len()
}

pub fn quit(identity: &str, mode: QuitMode) -> Result<()> {
    let mine: Vec<_> = of(identity).collect();
    if mine.is_empty() {
        return Err(Error("The app is not running.".into()));
    }
    let refused = |e: windows::core::Error| {
        Error(if e.code() == HRESULT_FROM_WIN32(ERROR_ACCESS_DENIED) {
            concat!("That app runs as administrator, so ", ajar_core::brand!(), " can't close it.").into()
        } else {
            "The app could not be closed.".into()
        })
    };
    match mode {
        QuitMode::Polite => {
            for w in &mine {
                unsafe { PostMessageW(Some(w.window), WM_CLOSE, WPARAM(0), LPARAM(0)) }.map_err(refused)?;
            }
        }
        QuitMode::Force => {
            // Each process once, however many windows it shows. A shared host is never ended for one app.
            let processes: HashSet<u32> = mine.iter().map(|w| w.process).collect();
            for p in processes {
                if process_identities(p).iter().any(|i| i.ends_with("\\applicationframehost.exe")) {
                    continue;
                }
                unsafe {
                    let handle = OpenProcess(PROCESS_TERMINATE, false, p).map_err(refused)?;
                    let ended = TerminateProcess(handle, 1);
                    let _ = CloseHandle(handle);
                    ended.map_err(refused)?;
                }
            }
        }
    }
    Ok(())
}

#[allow(non_snake_case)]
fn HRESULT_FROM_WIN32(e: WIN32_ERROR) -> windows::core::HRESULT {
    windows::core::HRESULT::from_win32(e.0)
}
