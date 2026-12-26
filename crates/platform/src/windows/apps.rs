//! The Start menu's own list: Store apps and classic ones alike live in the shell's Apps folder.

use crate::AppInfo;
use std::path::{Path, PathBuf};
use windows::core::{w, Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;

/// Takes a string the shell allocated.
pub fn owned(s: PWSTR) -> Option<String> {
    if s.is_null() {
        return None;
    }
    let text = unsafe { s.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(s.0 as _)) };
    text.filter(|t| !t.is_empty())
}
fn text(item: &IShellItem2, key: &PROPERTYKEY) -> Option<String> {
    unsafe { item.GetString(key) }.ok().and_then(owned)
}

/// The file an Apps folder entry starts, for a classic app.
pub fn program(target: &str) -> Option<String> {
    let name = crate::windows::wide(target);
    let item: IShellItem2 = unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }.ok()?;
    text(&item, &PKEY_Link_TargetParsingPath)
}

/// Links in the Start menu that are not apps: manuals, web pages and uninstallers.
fn is_app(name: &str, id: &str, target: Option<&Path>) -> bool {
    let lower = name.to_lowercase();
    if lower.starts_with("uninstall ") || lower.ends_with(" uninstall") || lower == "uninstall" {
        return false;
    }
    if id.starts_with("http://") || id.starts_with("https://") {
        return false;
    }
    let extension = target.and_then(|t| t.extension()).map(|e| e.to_string_lossy().to_lowercase());
    !matches!(
        extension.as_deref(),
        Some("txt" | "chm" | "html" | "htm" | "url" | "pdf" | "rtf" | "md" | "hlp" | "ini" | "xml" | "doc" | "docx")
    )
}

pub fn installed() -> Vec<AppInfo> {
    let mut out = Vec::new();
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else {
            return out;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return out };
        loop {
            let mut next = [None];
            let mut fetched = 0;
            if items.Next(&mut next, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            if let Some(app) = next[0].take().and_then(|i| describe(&i)) {
                out.push(app);
            }
        }
    }
    out
}

fn created(path: &Path) -> Option<f64> {
    let at = std::fs::metadata(path).ok()?.created().ok()?;
    at.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs_f64())
}
fn on_disk(path: &Path) -> Option<IShellItem2> {
    let name = crate::windows::wide(path.to_str()?);
    unsafe { SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None) }.ok()
}
pub fn version(path: &Path) -> Option<String> {
    let name = crate::windows::wide(path.to_str()?);
    let name = PCWSTR(name.as_ptr());
    unsafe {
        let mut data = vec![0u8; GetFileVersionInfoSizeW(name, None) as usize];
        GetFileVersionInfoW(name, None, data.len() as u32, data.as_mut_ptr().cast()).ok()?;
        let (mut at, mut length) = (std::ptr::null_mut(), 0);
        VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut at, &mut length).ok().ok()?;
        let v = (length as usize >= size_of::<VS_FIXEDFILEINFO>()).then(|| at.cast::<VS_FIXEDFILEINFO>().read_unaligned())?;
        let halves = [v.dwFileVersionMS >> 16, v.dwFileVersionMS & 0xFFFF, v.dwFileVersionLS >> 16, v.dwFileVersionLS & 0xFFFF];
        Some(halves.map(|n| n.to_string()).join("."))
    }
}
/// A program or shortcut in one of the user's own folders.
pub fn describe_file(path: &Path) -> Option<AppInfo> {
    let item = on_disk(path)?;
    let is_link = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
    let program = match is_link {
        true => text(&item, &PKEY_Link_TargetParsingPath).map(PathBuf::from),
        false => Some(path.to_owned()),
    };
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let id = path.to_string_lossy().into_owned();
    if !is_app(&name, &id, program.as_deref()) {
        return None;
    }
    // What the program calls itself finds it too, whatever its file is called.
    let own = program.as_deref().and_then(on_disk).and_then(|i| text(&i, &PKEY_FileDescription));
    Some(AppInfo {
        target: id.clone(),
        identity: Some(program.as_deref().unwrap_or(path).to_string_lossy().to_lowercase()),
        version: program.as_deref().and_then(version),
        folder: path.parent().map(|p| p.to_string_lossy().into_owned()),
        keywords: own.filter(|o| !o.eq_ignore_ascii_case(&name)).into_iter().collect(),
        installed_at: created(path),
        alternate_titles: vec![],
        executable: program,
        name,
        id,
    })
}

unsafe fn describe(item: &IShellItem) -> Option<AppInfo> {
    let name = owned(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)?;
    let id = owned(item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok()?)?;
    let item: IShellItem2 = item.cast().ok()?;
    let link = text(&item, &PKEY_Link_TargetParsingPath).map(PathBuf::from);
    if !is_app(&name, &id, link.as_deref()) {
        return None;
    }
    let executable = link.filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")));
    // `Family_hash!App` names a packaged app; anything else is a classic one, known by its executable.
    let packaged = id.contains('!') && !id.contains('\\');
    let identity = if packaged { id.clone() } else { executable.as_ref()?.to_string_lossy().into_owned() };
    let installed_at = executable.as_deref().and_then(created);
    let stem = executable.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned());
    let folder = executable.as_ref().and_then(|p| p.parent()).map(|p| p.to_string_lossy().into_owned());
    let target = format!("shell:AppsFolder\\{id}");
    Some(AppInfo {
        id: target.clone(),
        target,
        identity: Some(identity.to_lowercase()),
        // People type `code` or `winword`, whatever the shortcut is called.
        alternate_titles: stem.filter(|s| !s.eq_ignore_ascii_case(&name)).into_iter().collect(),
        name,
        executable,
        version: None,
        folder,
        keywords: vec![],
        installed_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leaves_out_what_is_not_an_app() {
        assert!(is_app("Paint", "x", Some(Path::new("C:\\a\\mspaint.exe"))));
        assert!(is_app("Notepad", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", None));
        assert!(!is_app("Uninstall Foo", "x", Some(Path::new("C:\\a\\u.exe"))));
        assert!(!is_app("Foo Manual", "x", Some(Path::new("C:\\a\\m.pdf"))));
        assert!(!is_app("Foo on the web", "https://foo", None));
    }
    #[test]
    fn a_program_of_ones_own_is_known_by_its_file_and_by_its_words() {
        crate::windows::com();
        let app = describe_file(Path::new("C:\\Windows\\System32\\notepad.exe")).unwrap();
        assert_eq!((app.name.as_str(), app.identity.as_deref()), ("notepad", Some("c:\\windows\\system32\\notepad.exe")));
        // To a program without a manifest, as this test is, Windows calls itself 6.2. The build is the same in both.
        let build = app.version.as_ref().and_then(|v| v.split('.').nth(2)?.parse::<u32>().ok());
        assert!(build.is_some_and(|b| b >= 10_240), "{:?}", app.version);
    }
}
