//! What is selected in File Explorer, and which app opens a file.

use crate::windows::wide;
use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IServiceProvider, CLSCTX_ALL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;

/// The paths selected in this window of Explorer. None when it isn't one.
pub fn selection(window: isize) -> Option<Vec<String>> {
    super::com();
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        for i in 0..windows.Count().ok()? {
            let Ok(one) = windows.Item(&VARIANT::from(i)) else { continue };
            let Ok(browser) = one.cast::<IWebBrowser2>() else { continue };
            if browser.HWND().ok().is_none_or(|h| h.0 != window) {
                continue;
            }
            let shell: IShellBrowser = one.cast::<IServiceProvider>().ok()?.QueryService(&SID_STopLevelBrowser).ok()?;
            // Several tabs share the window; the one that is hidden is not the one meant.
            let view: IFolderView2 = shell.QueryActiveShellView().ok()?.cast().ok()?;
            let is_shown = shell.QueryActiveShellView().ok()?.GetWindow().is_ok_and(is_visible);
            if !is_shown {
                continue;
            }
            let Ok(items) = view.GetSelection(false) else { return Some(vec![]) };
            let count = items.GetCount().unwrap_or(0);
            return Some((0..count).filter_map(|i| path(&items.GetItemAt(i).ok()?)).collect());
        }
        None
    }
}
fn is_visible(window: HWND) -> bool {
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(window) }.as_bool()
}
unsafe fn path(item: &IShellItem) -> Option<String> {
    let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let text = name.to_string().ok();
    CoTaskMemFree(Some(name.0 as _));
    text
}

/// The program that opens files like this one: its file, and what it is called.
pub fn opener(path: &str) -> Option<(String, String)> {
    let kind = std::path::Path::new(path).extension().map(|e| wide(&format!(".{}", e.to_string_lossy())))?;
    let ask = |what: ASSOCSTR| unsafe {
        let mut text = vec![0u16; 1024];
        let mut n = text.len() as u32;
        let found = AssocQueryStringW(ASSOCF_NONE, what, PCWSTR(kind.as_ptr()), w!("open"), Some(PWSTR(text.as_mut_ptr())), &mut n);
        found.is_ok().then(|| String::from_utf16_lossy(&text[..(n as usize).saturating_sub(1)]))
    };
    Some((ask(ASSOCSTR_EXECUTABLE)?, ask(ASSOCSTR_FRIENDLYAPPNAME).unwrap_or_default()))
}
