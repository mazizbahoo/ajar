use ajar_core::tr;
use crate::windows::wide;
use crate::{Error, FileFacts, Result};
use windows::core::{w, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::GetLongPathNameW;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_LOCAL_SERVER};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// The last part of a path or shell name, which is what a person would recognise.
fn short(target: &str) -> &str {
    target.rsplit(['\\', '/']).next().unwrap_or(target)
}

pub fn open(target: &str) -> Result<()> {
    start(target, None)
}
fn start(target: &str, arguments: Option<&str>) -> Result<()> {
    let arguments = arguments.map(wide);
    let (file, folder) = (wide(target), wide(std::path::Path::new(target).parent().and_then(|p| p.to_str()).unwrap_or("")));
    let on_disk = target.as_bytes().get(1) == Some(&b':');
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Windows must not raise its own dialogs: we say what went wrong.
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR::null(),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: arguments.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr())),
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
                tr!("No app is set to open %@.", name)
            }
            _ => format!("{name} could not be opened."),
        })
    })
}

/// `C:\\path\\app.exe`, as against a Store app's `Family_hash!App`.
fn is_program(app: &str) -> bool {
    app.contains('\\')
}
/// One argument, whatever is in it: nothing after it may be read as another.
fn quoted(argument: &str) -> String {
    let safe = argument.replace('"', "%22");
    // A backslash before the closing quote would take the quote with it.
    let tail = safe.len() - safe.trim_end_matches('\\').len();
    format!("\"{safe}{}\"", "\\".repeat(tail))
}
/// The program that opens web pages.
fn browser() -> Option<String> {
    let mut path = [0u16; 1024];
    let mut n = path.len() as u32;
    unsafe {
        let found = AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!("https"), w!("open"), Some(PWSTR(path.as_mut_ptr())), &mut n);
        found.ok().ok()?;
    }
    let path = String::from_utf16_lossy(path.split(|c| *c == 0).next()?);
    // A browser from the Store answers with a launcher of the system's, which knows nothing of windows.
    (is_program(&path) && !path.to_lowercase().ends_with("\\launchwinapp.exe")).then_some(path)
}
pub fn open_with(target: &str, app: Option<&str>, new_window: bool) -> Result<()> {
    let default = if app.is_none() && new_window { browser() } else { None };
    match app.or(default.as_deref()) {
        None => open(target),
        Some(program) if is_program(program) => {
            let window = if new_window { "--new-window " } else { "" };
            start(program, Some(&format!("{window}{}", quoted(target))))
        }
        Some(app) => open_in_store_app(target, app),
    }
}
fn open_in_store_app(target: &str, app: &str) -> Result<()> {
    let (app, name) = (wide(app), wide(target));
    let opened = unsafe {
        let activate = || -> windows::core::Result<u32> {
            let manager: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None)?;
            let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
            if target.contains("://") {
                manager.ActivateForProtocol(PCWSTR(app.as_ptr()), &items)
            } else {
                manager.ActivateForFile(PCWSTR(app.as_ptr()), &items, w!("open"))
            }
        };
        activate()
    };
    opened.map(drop).map_err(|_| Error(tr!("The app does not open %@.", short(target))))
}
pub fn is_installed(app: &str) -> bool {
    if is_program(app) {
        return std::path::Path::new(app).is_file();
    }
    let name = wide(&format!("shell:AppsFolder\\{app}"));
    unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(name.as_ptr()), None) }.is_ok()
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
        shown.map_err(|_| Error(tr!("File Explorer could not be opened.")))
    }
}

pub fn properties(path: &str) -> Result<()> {
    let name = wide(path);
    unsafe { SHObjectProperties(None, SHOP_FILEPATH, PCWSTR(name.as_ptr()), None) }
        .ok()
        .map_err(|_| Error(tr!("The properties of %@ could not be shown.", short(path))))
}

pub fn facts(path: &str) -> FileFacts {
    let facts = FileFacts::read(path);
    if !facts.exists {
        return facts;
    }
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
        type_name: (named != 0 && end > 0).then(|| String::from_utf16_lossy(&info.szTypeName[..end])),
        ..facts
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_argument_stays_one_argument() {
        assert_eq!(quoted("https://a.b/?q=x y"), "\"https://a.b/?q=x y\"");
        assert_eq!(quoted("https://a.b/\" --evil"), "\"https://a.b/%22 --evil\"");
        assert_eq!(quoted("C:\\"), "\"C:\\\\\"");
    }
    #[test]
    fn installed_apps_are_known_from_gone_ones() {
        crate::windows::com();
        assert!(is_installed("c:\\windows\\explorer.exe"));
        assert!(!is_installed("c:\\windows\\not-there.exe"));
        assert!(!is_installed("Nobody.Nothing_0000000000000!App"));
    }
    #[test]
    fn a_program_gets_the_target_as_its_argument() {
        crate::windows::com();
        let folder = tempfile::tempdir().unwrap();
        let (from, to) = (folder.path().join("a file.txt"), folder.path().join("done.txt"));
        std::fs::write(&from, "x").unwrap();
        // A script that writes its first argument down stands in for an app.
        let app = folder.path().join("app.cmd");
        std::fs::write(&app, format!("@echo %~1> \"{}\"\r\n", to.display())).unwrap();
        open_with(from.to_str().unwrap(), app.to_str(), false).unwrap();
        for _ in 0..100 {
            if std::fs::read_to_string(&to).is_ok_and(|t| !t.is_empty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(std::fs::read_to_string(&to).unwrap().trim(), from.to_str().unwrap());
    }
}
