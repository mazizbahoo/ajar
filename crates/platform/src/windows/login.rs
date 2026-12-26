//! Starting with Windows: the user's own `Run` list, and the switch for it under Settings › Apps › Startup.

use crate::{Error, Result};
use ajar_core::brand;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::*;

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

fn command() -> String {
    let exe = std::env::current_exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    format!("\"{exe}\" --background")
}
/// Whether this very program starts with Windows, and nobody switched it off in Settings or the Task Manager.
pub fn is_on() -> bool {
    let name = HSTRING::from(brand::NAME);
    let mut written = [0u16; 1024];
    let mut size = size_of_val(&written) as u32;
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, &name, RRF_RT_REG_SZ, None, Some(written.as_mut_ptr() as _), Some(&mut size)) };
    let written = String::from_utf16_lossy(&written[..(size as usize / 2).saturating_sub(1).min(1023)]);
    if read != ERROR_SUCCESS || !written.eq_ignore_ascii_case(&command()) {
        return false;
    }
    // Twelve bytes, the first of them odd while it is switched off. Nothing there means on.
    let mut state = [0u8; 12];
    let mut size = state.len() as u32;
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, APPROVED, &name, RRF_RT_REG_BINARY, None, Some(state.as_mut_ptr() as _), Some(&mut size)) };
    read != ERROR_SUCCESS || state[0] & 1 == 0
}
pub fn set(on: bool) -> Result<()> {
    let name = HSTRING::from(brand::NAME);
    let done = if on {
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, &name) };
        let text: Vec<u16> = command().encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, &name, REG_SZ.0, Some(text.as_ptr() as _), size_of_val(&text[..]) as u32) }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name) }
    };
    if done == ERROR_SUCCESS || !on && done == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(Error(done.to_hresult().message())) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_starts_with_windows_until_told_not_to() {
        assert!(!super::is_on());
        super::set(true).unwrap();
        assert!(super::is_on());
        super::set(false).unwrap();
        super::set(false).unwrap();
        assert!(!super::is_on());
    }
}
