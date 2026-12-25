//! Windows' own windows for opening and saving a file.

use super::apps::owned;
use crate::windows::wide;
use crate::Choose;
use windows::core::PCWSTR;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;

pub fn choose(how: &Choose) -> Option<String> {
    let (kind, extension) = (wide(&how.kind), wide(how.extension));
    let pattern = wide(&format!("*.{}", how.extension));
    let kinds = [COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }];
    unsafe {
        let dialog: IFileDialog = if how.save_as.is_some() {
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?
        } else {
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?
        };
        dialog.SetFileTypes(&kinds).ok()?;
        dialog.SetDefaultExtension(PCWSTR(extension.as_ptr())).ok()?;
        if let Some(name) = &how.save_as {
            dialog.SetFileName(PCWSTR(wide(name).as_ptr())).ok()?;
        }
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR).ok()?;
        // Fails when the user turns away.
        dialog.Show(None).ok()?;
        owned(dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?)
    }
}
