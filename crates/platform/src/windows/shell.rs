use crate::windows::wide;
use crate::{Error, Result};
use windows::core::{HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// The last part of a path or shell name, which is what a person would recognise.
fn short(target: &str) -> &str {
    target.rsplit(['\\', '/']).next().unwrap_or(target)
}

pub fn open(target: &str) -> Result<()> {
    let (file, folder) = (wide(target), wide(std::path::Path::new(target).parent().and_then(|p| p.to_str()).unwrap_or("")));
    let on_disk = target.as_bytes().get(1) == Some(&b':');
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Windows must not raise its own dialogs: Ajar says what went wrong.
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR::null(),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: if on_disk { PCWSTR(folder.as_ptr()) } else { PCWSTR::null() },
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| {
        let name = short(target);
        Error(match e.code() {
            c if c == HRESULT::from_win32(ERROR_CANCELLED.0) => format!("{name} was not opened because permission was declined."),
            c if c == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) || c == HRESULT::from_win32(ERROR_PATH_NOT_FOUND.0) => {
                format!("{name} is no longer there.")
            }
            c if c == HRESULT::from_win32(ERROR_NO_ASSOCIATION.0) => format!("No app is set to open {name}."),
            _ => format!("{name} could not be opened."),
        })
    })
}

pub fn reveal(path: &str) -> Result<()> {
    // An app's place is where its program lives; a Store app has only its place in the Apps folder.
    let program = path.starts_with("shell:AppsFolder\\").then(|| super::apps::program(path)).flatten();
    let path = program.as_deref().unwrap_or(path);
    let gone = || Error(format!("{} is no longer there.", short(path)));
    let name = wide(path);
    unsafe {
        let mut item = std::ptr::null_mut();
        SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut item, 0, None).map_err(|_| gone())?;
        let shown = SHOpenFolderAndSelectItems(item, None, 0);
        ILFree(Some(item));
        shown.map_err(|_| Error("File Explorer could not be opened.".into()))
    }
}

/// Another app may hold the clipboard for a moment, so it is worth asking again.
fn with_clipboard<T>(f: impl FnOnce() -> Option<T>) -> Option<T> {
    for _ in 0..20 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            let out = f();
            let _ = unsafe { CloseClipboard() };
            return out;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    None
}

pub fn copy_text(text: &str) -> Result<()> {
    let data = wide(text);
    with_clipboard(|| unsafe {
        EmptyClipboard().ok()?;
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2).ok()?;
        let to = GlobalLock(memory) as *mut u16;
        if to.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
        let _ = GlobalUnlock(memory);
        // The clipboard owns the memory once it accepts it.
        if SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))).is_err() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        Some(())
    })
    .ok_or_else(|| Error("The clipboard is in use by another app.".into()))
}

#[cfg(test)]
pub fn read_text() -> Option<String> {
    with_clipboard(|| unsafe {
        let memory = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0);
        let text = PCWSTR(GlobalLock(memory) as *const u16).to_string().ok();
        let _ = GlobalUnlock(memory);
        text
    })
}

