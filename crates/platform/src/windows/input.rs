//! Who has the focus, and pressing keys there.

use super::windows_of::identities_of;
use crate::{Error, FrontApp, Result};
use ajar_core::hotkeys::ModifierKey;
use ajar_core::tr;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// On every key we press ourselves, so our own keyboard watching can pass over it.
pub const TAG: usize = 0x414A_4152;
/// Covers the gap between a window coming to the front and it accepting a key.
const ACTIVATION: Duration = Duration::from_millis(80);
/// Shorter: the window never lost the focus.
const IN_PLACE: Duration = Duration::from_millis(50);

pub fn front() -> Option<FrontApp> {
    let window = unsafe { GetForegroundWindow() };
    if window.is_invalid() {
        return None;
    }
    let (process, identities) = identities_of(window);
    if process == std::process::id() {
        return None;
    }
    let identity = identities.first()?.clone();
    let executable = identities.iter().find(|i| i.ends_with(".exe")).map(std::path::PathBuf::from);
    let name = name_of(&identities);
    Some(FrontApp { window: window.0 as isize, identity, executable, name })
}
/// What to call the app behind a window.
pub fn app_name(window: HWND) -> String {
    name_or(&identities_of(window).1)
}
pub fn name_or(identities: &[String]) -> String {
    match name_of(identities) {
        name if name.is_empty() => tr!("That app"),
        name => name,
    }
}
fn name_of(identities: &[String]) -> String {
    let identity = identities.first().cloned().unwrap_or_default();
    let executable = identities.iter().find(|i| i.ends_with(".exe")).map(std::path::PathBuf::from);
    let name = executable
        .as_deref()
        .and_then(Path::file_stem)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| identity.split('_').next().unwrap_or_default().rsplit('.').next().unwrap_or_default().into());
    let mut letters = name.chars();
    letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or(name)
}

/// A process Windows won't even describe is one we can't reach either.
pub fn is_elevated(process: HANDLE) -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(process, TOKEN_QUERY, &mut token).is_err() {
            return true;
        }
        let (mut out, mut n) = (TOKEN_ELEVATION::default(), 0);
        let size = size_of::<TOKEN_ELEVATION>() as u32;
        let asked = GetTokenInformation(token, TokenElevation, Some(&mut out as *mut _ as *mut _), size, &mut n);
        let _ = CloseHandle(token);
        asked.is_err() || out.TokenIsElevated != 0
    }
}
/// Whether the window runs as administrator while we don't: Windows then drops our keys without a word.
pub fn out_of_reach(window: HWND) -> bool {
    unsafe {
        if is_elevated(GetCurrentProcess()) {
            return false;
        }
        let mut id = 0;
        GetWindowThreadProcessId(window, Some(&mut id));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else {
            return true;
        };
        let out = is_elevated(process);
        let _ = CloseHandle(process);
        out
    }
}

/// Keyboards mark these. Without the mark Windows takes the right Ctrl for the left one, and an arrow for the keypad's.
fn is_extended(code: VIRTUAL_KEY) -> bool {
    let block = VK_PRIOR.0..=VK_DOWN.0;
    block.contains(&code.0) || matches!(code, VK_RCONTROL | VK_RMENU | VK_LWIN | VK_RWIN | VK_INSERT | VK_DELETE)
}
fn key(code: VIRTUAL_KEY, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if is_extended(code) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: code,
                wScan: unsafe { MapVirtualKeyW(code.0 as u32, MAPVK_VK_TO_VSC) } as u16,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: TAG,
            },
        },
    }
}
fn send(keys: &[INPUT]) -> bool {
    unsafe { SendInput(keys, size_of::<INPUT>() as i32) as usize == keys.len() }
}
pub fn press(code: VIRTUAL_KEY) -> bool {
    send(&[key(code, false), key(code, true)])
}
/// A key that means nothing: pressed between Alt or Win and its release, it keeps their menus shut.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
pub fn press_nothing() {
    press(NOTHING);
}
/// Lets go of Alt or Win without opening its menu. False when Windows took no keys from us.
pub fn let_go_unseen(modifier: ModifierKey) -> bool {
    send(&[key(NOTHING, false), key(NOTHING, true), key(VIRTUAL_KEY(modifier.vk()), true)])
}
/// Presses and lets go of modifiers for the Hyper Key. Win and Alt open nothing when they come up again.
pub fn hold_chord(presses: &[ModifierKey], releases: &[ModifierKey]) -> bool {
    let mut keys: Vec<INPUT> = presses.iter().map(|k| key(VIRTUAL_KEY(k.vk()), false)).collect();
    keys.extend([key(NOTHING, false), key(NOTHING, true)]);
    keys.extend(releases.iter().map(|k| key(VIRTUAL_KEY(k.vk()), true)));
    send(&keys)
}
pub fn is_caps_lock_on() -> bool {
    unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 }
}
/// Untagged, as if by hand.
#[cfg(test)]
pub fn press_all(codes: &[VIRTUAL_KEY]) {
    let downs = codes.iter().map(|k| (*k, false));
    by_hand(&downs.chain(codes.iter().rev().map(|k| (*k, true))).collect::<Vec<_>>());
}
/// Each key and whether it goes up.
#[cfg(test)]
pub fn by_hand(events: &[(VIRTUAL_KEY, bool)]) {
    let by_hand = |mut i: INPUT| {
        i.Anonymous.ki.dwExtraInfo = 0;
        i
    };
    assert!(send(&events.iter().map(|(k, up)| by_hand(key(*k, *up))).collect::<Vec<_>>()));
}
/// Types characters no matter which keys the layout has.
pub fn write(units: &[u16]) -> bool {
    let one = |unit: u16, up: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: unit, dwFlags: KEYEVENTF_UNICODE | up, time: 0, dwExtraInfo: TAG },
        },
    };
    let keys: Vec<INPUT> = units.iter().flat_map(|u| [one(*u, KEYBD_EVENT_FLAGS(0)), one(*u, KEYEVENTF_KEYUP)]).collect();
    send(&keys)
}
fn held() -> Vec<VIRTUAL_KEY> {
    [VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN, VK_LCONTROL, VK_RCONTROL]
        .into_iter()
        .filter(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
        .collect()
}
pub fn held_modifiers() -> ajar_core::hotkeys::Modifiers {
    let keys = held().into_iter().filter_map(|k| ajar_core::hotkeys::ModifierKey::from_vk(k.0));
    keys.fold(ajar_core::hotkeys::Modifiers::NONE, |all, k| all | k.modifier().into())
}
/// Lets go of `held` for the app in front, without the menu that Alt or Win let go on its own would open.
fn releases(held: &[VIRTUAL_KEY]) -> Vec<INPUT> {
    const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
    let mut keys = vec![];
    if held.iter().any(|k| matches!(*k, VK_LMENU | VK_RMENU | VK_LWIN | VK_RWIN)) {
        keys.extend([key(NOTHING, false), key(NOTHING, true)]);
    }
    keys.extend(held.iter().map(|k| key(*k, true)));
    keys
}
/// The keys of the shortcut that led here, let go of while we type. They stay so: the user lets go of them soon,
/// and pressing them again then would leave them down for good.
pub fn let_go() {
    let held = held();
    if !held.is_empty() {
        send(&releases(&held));
    }
}

/// Presses Ctrl and `code`, whatever the user still holds down from the shortcut that led here.
pub fn press_with_ctrl(code: VIRTUAL_KEY) -> bool {
    let held = held();
    let mut keys = releases(&held);
    keys.extend([key(VK_CONTROL, false), key(code, false), key(code, true), key(VK_CONTROL, true)]);
    // Put back in the same breath, so a shortcut pressed again with its keys still held keeps working.
    keys.extend(held.iter().map(|k| key(*k, false)));
    send(&keys)
}

/// Ctrl, Win and an arrow: the shortcut that switches desktops.
pub fn press_desktop(arrow: VIRTUAL_KEY) -> bool {
    let held = held();
    let mut keys = releases(&held);
    let chord = [VK_LCONTROL, VK_LWIN, arrow];
    keys.extend(chord.iter().map(|k| key(*k, false)));
    keys.extend(chord.iter().rev().map(|k| key(*k, true)));
    keys.extend(held.iter().map(|k| key(*k, false)));
    send(&keys)
}

/// Waits for the window to be in front. Without `may_take` the focus is only taken back from ourselves.
pub fn bring_forward(window: HWND, may_take: bool) -> bool {
    let start = Instant::now();
    loop {
        let front = unsafe { GetForegroundWindow() };
        if front == window {
            break;
        }
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(front, Some(&mut process)) };
        if start.elapsed() > Duration::from_millis(800) || !(may_take || process == std::process::id() || front.is_invalid()) {
            return false;
        }
        let _ = unsafe { SetForegroundWindow(window) };
        std::thread::sleep(Duration::from_millis(10));
    }
    if start.elapsed() > Duration::from_millis(5) {
        std::thread::sleep(ACTIVATION);
    }
    true
}

pub fn paste(into: &FrontApp, change: u32) -> Result<()> {
    let window = HWND(into.window as _);
    let failed = || Error(tr!("Couldn’t paste. The item is on the clipboard."));
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        return Err(failed());
    }
    if out_of_reach(window) {
        return Err(Error(tr!("%@ runs as administrator, so only the clipboard could be filled.", into.name)));
    }
    let in_front = || unsafe { GetForegroundWindow() } == window;
    let mut wait = IN_PLACE;
    if !in_front() {
        wait = ACTIVATION;
        let start = Instant::now();
        while !in_front() {
            if start.elapsed() > Duration::from_millis(800) {
                return Err(failed());
            }
            let _ = unsafe { SetForegroundWindow(window) };
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    std::thread::sleep(wait);
    if super::clipboard::change() != change || !in_front() || !press_with_ctrl(VK_V) {
        return Err(failed());
    }
    Ok(())
}

pub fn idle_seconds() -> f64 {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut info);
        GetTickCount().wrapping_sub(info.dwTime) as f64 / 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_right_keys_are_marked_as_a_keyboard_marks_them() {
        let is_marked = |code| unsafe { key(code, true).Anonymous.ki.dwFlags }.contains(KEYEVENTF_EXTENDEDKEY);
        assert!([VK_RCONTROL, VK_RMENU, VK_LWIN, VK_LEFT, VK_HOME, VK_DELETE].into_iter().all(is_marked));
        assert!(![VK_LCONTROL, VK_LMENU, VK_RSHIFT, VK_V, VK_RETURN, VK_SPACE].into_iter().any(is_marked));
    }
}
