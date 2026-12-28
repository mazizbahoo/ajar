//! Windows' own windows for opening and saving a file.

use super::apps::owned;
use crate::windows::wide;
use crate::{Choose, ChooseFiles};
use windows::core::PCWSTR;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub fn choose(how: &Choose) -> Option<String> {
    if let Some((message, button)) = &how.folder {
        return choose_folder(message, button, how.at.as_deref());
    }
    let (kind, extension) = (wide(&how.kind), wide(how.extension));
    let pattern = wide(&format!("*.{}", how.extension));
    let kinds = [COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }];
    unsafe {
        let dialog: IFileDialog = if how.save_as.is_some() {
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?
        } else {
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?
        };
        if !how.extension.is_empty() {
            dialog.SetFileTypes(&kinds).ok()?;
            dialog.SetDefaultExtension(PCWSTR(extension.as_ptr())).ok()?;
        }
        if let Some(name) = &how.save_as {
            dialog.SetFileName(PCWSTR(wide(name).as_ptr())).ok()?;
        }
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR).ok()?;
        // Fails when the user turns away.
        dialog.Show(ours_in_front()).ok()?;
        owned(dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?)
    }
}
pub fn choose_files(how: &ChooseFiles) -> Option<Vec<String>> {
    let kinds = how.extensions.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
    let (title, button, pattern) = (wide(&how.title), wide(&how.button), wide(&kinds));
    let kinds = [COMDLG_FILTERSPEC { pszName: PCWSTR(button.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }];
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetFileTypes(&kinds).ok()?;
        dialog.SetTitle(PCWSTR(title.as_ptr())).ok()?;
        dialog.SetOkButtonLabel(PCWSTR(button.as_ptr())).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR).ok()?;
        dialog.Show(ours_in_front()).ok()?;
        let chosen = dialog.GetResults().ok()?;
        let files = (0..chosen.GetCount().ok()?).filter_map(|i| owned(chosen.GetItemAt(i).ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?));
        Some(files.collect())
    }
}
/// Our own window, if one is in front: it stays above everything, this one included unless it belongs to it.
fn ours_in_front() -> Option<HWND> {
    let (window, mut owner) = (unsafe { GetForegroundWindow() }, 0);
    unsafe { GetWindowThreadProcessId(window, Some(&mut owner)) };
    (owner == std::process::id()).then_some(window)
}

fn choose_folder(message: &str, button: &str, at: Option<&str>) -> Option<String> {
    unsafe {
        let dialog: IFileDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetOptions(dialog.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR).ok()?;
        if !message.is_empty() {
            dialog.SetTitle(PCWSTR(wide(message).as_ptr())).ok()?;
            dialog.SetOkButtonLabel(PCWSTR(wide(button).as_ptr())).ok()?;
        }
        if let Some(at) = at.map(wide) {
            // One that has gone just opens where it would have.
            if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(at.as_ptr()), None) {
                let _ = dialog.SetFolder(&folder);
            }
        }
        dialog.Show(ours_in_front()).ok()?;
        owned(dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?)
    }
}
