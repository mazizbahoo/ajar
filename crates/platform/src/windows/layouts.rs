//! The keyboard layouts and input methods the user added under Time & language.

use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SLOCALIZEDDISPLAYNAME};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::*;

const ALL: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts";

/// Each by the number Windows knows it by, with its language and its own name.
pub fn all() -> Vec<(String, String)> {
    let mut found = vec![HKL::default(); unsafe { GetKeyboardLayoutList(None) }.max(0) as usize];
    let count = unsafe { GetKeyboardLayoutList(Some(&mut found)) }.max(0) as usize;
    found.truncate(count);
    found.into_iter().map(|l| (id(l), title(l))).collect()
}
fn id(layout: HKL) -> String {
    format!("{:08x}", layout.0 as usize as u32)
}
fn title(layout: HKL) -> String {
    let all = layout.0 as usize as u32;
    let (language, device) = (all & 0xffff, all >> 16);
    // An input method is listed by the whole number, a variant by an id of its own, the rest by a language.
    let key = match device >> 12 {
        0xe => Some(format!("{all:08x}")),
        0xf => variant(device & 0xfff),
        _ => Some(format!("{device:08x}")),
    };
    let name = key.and_then(|k| text(&k, "Layout Text"));
    match (language_name(language), name) {
        (Some(language), Some(name)) => format!("{language} – {name}"),
        (language, name) => language.or(name).unwrap_or_else(|| id(layout)),
    }
}
fn language_name(language: u32) -> Option<String> {
    let mut locale = [0u16; 85];
    (unsafe { LCIDToLocaleName(language, Some(&mut locale), 0) } > 0).then_some(())?;
    let mut name = [0u16; 128];
    let length = unsafe { GetLocaleInfoEx(windows::core::PCWSTR(locale.as_ptr()), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut name)) };
    (length > 1).then(|| String::from_utf16_lossy(&name[..length as usize - 1]))
}
fn text(key: &str, value: &str) -> Option<String> {
    let (key, value) = (HSTRING::from(format!(r"{ALL}\{key}")), HSTRING::from(value));
    let mut buffer = [0u16; 128];
    let mut size = size_of_val(&buffer) as u32;
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, &key, &value, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr() as _), Some(&mut size)) };
    let length = (size as usize / 2).saturating_sub(1);
    (read == ERROR_SUCCESS && length > 0).then(|| String::from_utf16_lossy(&buffer[..length]))
}
/// The key whose `Layout Id` this is.
fn variant(wanted: u32) -> Option<String> {
    let mut key = HKEY::default();
    (unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &HSTRING::from(ALL), None, KEY_READ, &mut key) } == ERROR_SUCCESS).then_some(())?;
    let mut found = None;
    for i in 0.. {
        let mut name = [0u16; 16];
        let mut length = name.len() as u32;
        let next = unsafe { RegEnumKeyExW(key, i, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, None, None) };
        if next != ERROR_SUCCESS {
            break;
        }
        let name = String::from_utf16_lossy(&name[..length as usize]);
        if text(&name, "Layout Id").and_then(|t| u32::from_str_radix(&t, 16).ok()) == Some(wanted) {
            found = Some(name);
            break;
        }
    }
    let _ = unsafe { RegCloseKey(key) };
    found
}

/// Whatever holds the keyboard, and its layout.
fn focused() -> Option<(HWND, String)> {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(0, &mut info) }.ok()?;
    let window = if info.hwndFocus.is_invalid() { info.hwndActive } else { info.hwndFocus };
    let thread = unsafe { GetWindowThreadProcessId(window, None) };
    (thread != 0).then(|| (window, id(unsafe { GetKeyboardLayout(thread) })))
}
/// Asks the window with the keyboard to take `to`. Answers with the layout it had, or none when nothing was asked.
pub fn switch(to: &str, only_from: Option<&str>) -> Option<String> {
    let (window, now) = focused()?;
    if now == to || only_from.is_some_and(|from| from != now) || !all().iter().any(|(l, _)| l == to) {
        return None;
    }
    // As Windows makes it: the upper half of a layout's number may be one with its sign.
    let layout = u32::from_str_radix(to, 16).ok()? as i32 as isize;
    unsafe { PostMessageW(Some(window), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(layout)) }.ok()?;
    Some(now)
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_layout_has_a_name() {
        let all = super::all();
        assert!(!all.is_empty() && all.iter().all(|(id, title)| id.len() == 8 && title.contains(" – ")), "{all:?}");
    }
}
