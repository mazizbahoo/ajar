use crate::windows::wide;
use crate::{Error, FileFacts, Result};
use windows::core::{HRESULT, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::GetLongPathNameW;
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
        // Windows must not raise its own dialogs: we say what went wrong.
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
            c if c == HRESULT::from_win32(ERROR_CANCELLED.0) => {
                format!("{name} was not opened because permission was declined.")
            }
            c if c == HRESULT::from_win32(ERROR_FILE_NOT_FOUND.0) || c == HRESULT::from_win32(ERROR_PATH_NOT_FOUND.0) => {
                format!("{name} is no longer there.")
            }
            c if c == HRESULT::from_win32(ERROR_NO_ASSOCIATION.0) => {
                format!("No app is set to open {name}.")
            }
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

pub fn facts(path: &str) -> FileFacts {
    let Ok(meta) = std::fs::metadata(path) else {
        return FileFacts::default();
    };
    let name = wide(path);
    let mut info = SHFILEINFOW::default();
    let named = unsafe {
        SHGetFileInfoW(
            PCWSTR(name.as_ptr()),
            Default::default(),
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_TYPENAME,
        )
    };
    let end = info.szTypeName.iter().position(|c| *c == 0).unwrap_or(0);
    FileFacts {
        exists: true,
        is_directory: meta.is_dir(),
        size: meta.is_file().then(|| meta.len()),
        type_name: (named != 0 && end > 0).then(|| String::from_utf16_lossy(&info.szTypeName[..end])),
    }
}

/// The long spelling of a folder, ending in a separator: `RUNNER~1` would match nothing.
fn folder(path: std::path::PathBuf) -> Option<String> {
    let name = wide(path.to_str()?);
    let mut long = [0u16; 1024];
    let n = unsafe { GetLongPathNameW(PCWSTR(name.as_ptr()), Some(&mut long)) } as usize;
    let long = if n > 0 && n < long.len() { String::from_utf16_lossy(&long[..n]) } else { path.to_str()?.into() };
    Some(format!("{}\\", long.trim_end_matches('\\')))
}
pub fn volatile_folders() -> (Vec<String>, Option<String>) {
    let local = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    let system = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Temp"));
    let roots = [
        Some(std::env::temp_dir()),
        system,
        local.as_ref().map(|l| l.join("Temp")),
        local.as_ref().map(|l| l.join("Microsoft\\Windows\\INetCache")),
    ];
    (roots.into_iter().flatten().filter_map(folder).collect(), local.and_then(|l| folder(l.join("Packages"))))
}
