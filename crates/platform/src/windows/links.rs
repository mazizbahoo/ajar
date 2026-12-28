//! Our own links: the user's list of who opens which scheme.

use crate::{Error, Result};
use windows::core::{h, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

fn read(key: &str) -> Option<String> {
    read_in(HKEY_CURRENT_USER, key)
}
fn read_in(root: HKEY, key: &str) -> Option<String> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let done = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            None,
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr() as _),
            Some(&mut size),
        )
    };
    (done == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1).min(1023)]))
}
pub(super) fn write(key: &str, name: &HSTRING, text: &str) -> Result<()> {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let name = if name.is_empty() { PCWSTR::null() } else { PCWSTR(name.as_ptr()) };
    let done = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            name,
            REG_SZ.0,
            Some(text.as_ptr() as _),
            size_of_val(&text[..]) as u32,
        )
    };
    if done == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(Error(done.to_hresult().message()))
    }
}
fn ours() -> Result<String> {
    let exe = std::env::current_exe().map_err(|e| Error(e.to_string()))?;
    Ok(format!("\"{}\" \"%1\"", exe.to_string_lossy()))
}
/// A scheme that belongs to another program is only ours while that one isn't here.
pub fn borrow(scheme: &str, name: &str, on: bool) -> Result<()> {
    let root = format!(r"Software\Classes\{scheme}");
    let is_ours = |command: &String| ours().is_ok_and(|o| command.eq_ignore_ascii_case(&o));
    match read(&format!(r"{root}\shell\open\command")) {
        Some(command) if !is_ours(&command) => Ok(()),
        None if on => match has_owner(scheme) {
            true => Ok(()),
            false => register(scheme, name),
        },
        Some(_) if !on => {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&root)) };
            Ok(())
        }
        _ => Ok(()),
    }
}
/// Also one that was installed for everyone, or from the Store.
pub fn has_owner(scheme: &str) -> bool {
    let key = HSTRING::from(scheme);
    unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &key, h!("URL Protocol"), RRF_RT_ANY, None, None, None) == ERROR_SUCCESS }
}
/// A command line's program, spelled as `AppInfo::identity` does.
fn program_of(command: &str) -> String {
    let command = command.trim();
    let program = match command.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default(),
        None => command,
    };
    program.to_lowercase()
}
/// Every program that is registered as a browser, for this user or for everyone, one per program and by name.
pub fn browsers() -> Vec<(String, String)> {
    const LIST: &str = r"Software\Clients\StartMenuInternet";
    let mut all: Vec<(String, String)> = vec![];
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let mut list = HKEY::default();
        if unsafe { RegOpenKeyExW(root, &HSTRING::from(LIST), None, KEY_READ, &mut list) } != ERROR_SUCCESS {
            continue;
        }
        for at in 0.. {
            let mut name = [0u16; 256];
            let mut n = name.len() as u32;
            if unsafe { RegEnumKeyExW(list, at, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None) } != ERROR_SUCCESS {
                break;
            }
            let key = format!(r"{LIST}\{}", String::from_utf16_lossy(&name[..n as usize]));
            let Some(program) = read_in(root, &format!(r"{key}\shell\open\command")).map(|c| program_of(&c)) else { continue };
            // Internet Explorer is still listed where it can no longer be opened.
            if program.ends_with("\\iexplore.exe") || all.iter().any(|b| b.0 == program) || !std::path::Path::new(&program).exists() {
                continue;
            }
            let title = read_in(root, &key).filter(|t| !t.is_empty() && !t.starts_with('@'));
            let file = || std::path::Path::new(&program).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let title = title.unwrap_or_else(file);
            all.push((program, title));
        }
        let _ = unsafe { RegCloseKey(list) };
    }
    all.sort_by_key(|b| b.1.to_lowercase());
    all
}
/// Writes only when something moved, such as a portable copy in a new folder.
pub fn register(scheme: &str, name: &str) -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| Error(e.to_string()))?;
    let exe = exe.to_string_lossy();
    let root = format!(r"Software\Classes\{scheme}");
    let (open, command) = (format!(r"{root}\shell\open\command"), ours()?);
    if read(&open).is_some_and(|now| now.eq_ignore_ascii_case(&command)) {
        return Ok(());
    }
    write(&root, h!(""), &format!("URL:{name}"))?;
    write(&root, h!("URL Protocol"), "")?;
    write(&format!(r"{root}\DefaultIcon"), h!(""), &format!("\"{exe}\",0"))?;
    write(&open, h!(""), &command)?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browsers_are_told_apart_by_their_programs() {
        assert_eq!(program_of(r#""C:\Program Files\Mozilla Firefox\firefox.exe" -osint"#), r"c:\program files\mozilla firefox\firefox.exe");
        assert_eq!(program_of(r"C:\Edge\msedge.exe"), r"c:\edge\msedge.exe");
        let all = browsers();
        assert!(all.iter().all(|b| b.0.ends_with(".exe") && !b.1.is_empty()), "{all:?}");
        assert!(has_owner("https") || has_owner("http"));
        assert!(!has_owner("ajar-nobody-opens-this"));
    }
    #[test]
    fn windows_learns_who_opens_our_links() {
        let scheme = "ajar-test-links";
        register(scheme, "Test").unwrap();
        let root = format!(r"Software\Classes\{scheme}");
        assert_eq!(read(&root).as_deref(), Some("URL:Test"));
        assert!(read(&format!(r"{root}\shell\open\command")).unwrap().ends_with("\" \"%1\""));
        register(scheme, "Test").unwrap();
        borrow(scheme, "Test", false).unwrap();
        assert_eq!(read(&root), None);
        // Another program's is left alone, whichever way it is asked.
        write(&format!(r"{root}\shell\open\command"), h!(""), "other.exe").unwrap();
        for on in [true, false] {
            borrow(scheme, "Test", on).unwrap();
            assert_eq!(read(&format!(r"{root}\shell\open\command")).as_deref(), Some("other.exe"));
        }
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(&root)) }.ok().unwrap();
    }
}
