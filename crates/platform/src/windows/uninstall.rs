//! What is installed, what may go, and the uninstallers apps bring along.

use ajar_core::tr;
use crate::windows::wide;
use crate::{Error, Result};
use ajar_core::uninstall::{is_inside, split_command, Facts, Folders, Registration};
use std::collections::HashMap;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::{GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::ApplicationModel::PackageSignatureKind;
use windows::Management::Deployment::PackageManager;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;

use windows::Win32::System::Threading::{GetProcessId, GetProcessTimes, OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn known(id: &GUID) -> Option<String> {
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
    super::apps::owned(path)
}
pub fn folders(home: String) -> Folders {
    let all = |ids: &[&GUID]| ids.iter().filter_map(|id| known(id)).collect::<Vec<_>>();
    let mut shortcuts = all(&[
        &FOLDERID_Desktop, &FOLDERID_PublicDesktop, &FOLDERID_Startup, &FOLDERID_CommonStartup, &FOLDERID_Programs, &FOLDERID_CommonPrograms,
    ]);
    let pinned = |roaming: String| PathBuf::from(roaming).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    shortcuts.extend(known(&FOLDERID_RoamingAppData).map(pinned).map(|p| p.to_string_lossy().into_owned()));
    Folders {
        home,
        data: all(&[&FOLDERID_RoamingAppData, &FOLDERID_LocalAppData, &FOLDERID_LocalAppDataLow, &FOLDERID_ProgramData]),
        shortcuts,
        programs: all(&[&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86, &FOLDERID_UserProgramFiles]),
        windows: known(&FOLDERID_Windows).unwrap_or_default(),
    }
}

// ---- The registry

/// `FILE_READ_ONLY_VOLUME`.
const READ_ONLY_VOLUME: u32 = 0x0008_0000;
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
/// For this computer in both widths, and for this user.
const HIVES: [(&str, HKEY, REG_SAM_FLAGS); 3] = [
    ("machine", HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
    ("machine32", HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
    ("user", HKEY_CURRENT_USER, KEY_WOW64_64KEY),
];
struct Opened(HKEY);
impl Drop for Opened {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}
fn open(root: HKEY, path: &str, view: REG_SAM_FLAGS) -> Option<Opened> {
    let (path, mut key) = (wide(path), HKEY::default());
    unsafe { RegOpenKeyExW(root, PCWSTR(path.as_ptr()), None, KEY_READ | view, &mut key) }.ok().ok()?;
    Some(Opened(key))
}
fn text(key: &Opened, name: &str) -> Option<String> {
    let name = wide(name);
    let read = |out: Option<*mut _>, size: &mut u32| unsafe {
        RegGetValueW(key.0, None, PCWSTR(name.as_ptr()), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, out, Some(size))
    };
    let mut size = 0;
    read(None, &mut size).ok().ok()?;
    let mut value = vec![0u16; size as usize / 2 + 1];
    read(Some(value.as_mut_ptr().cast()), &mut size).ok().ok()?;
    let end = value.iter().position(|c| *c == 0).unwrap_or(value.len());
    Some(String::from_utf16_lossy(&value[..end])).filter(|v| !v.is_empty())
}
fn number(key: &Opened, name: &str) -> u32 {
    let name = wide(name);
    let (mut value, mut size) = (0u32, 4u32);
    let out = &mut value as *mut u32 as *mut _;
    let read = unsafe { RegGetValueW(key.0, None, PCWSTR(name.as_ptr()), RRF_RT_REG_DWORD, None, Some(out), Some(&mut size)) };
    if read.is_ok() { value } else { 0 }
}
pub fn registrations() -> Vec<Registration> {
    let mut all = vec![];
    for (hive, root, view) in HIVES {
        let Some(list) = open(root, UNINSTALL, view) else { continue };
        for i in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            let found = unsafe { RegEnumKeyExW(list.0, i, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, None, None) };
            if found != ERROR_SUCCESS {
                break;
            }
            let name = String::from_utf16_lossy(&name[..length as usize]);
            if let Some(r) = open(list.0, &name, view).and_then(|key| describe(&key, format!("{hive}\\{name}"))) {
                all.push(r);
            }
        }
    }
    all
}
/// Settings leaves out updates and the parts of larger products, and so do we.
fn describe(key: &Opened, id: String) -> Option<Registration> {
    let name = text(key, "DisplayName").filter(|n| !n.trim().is_empty())?;
    if number(key, "SystemComponent") == 1 || text(key, "ParentKeyName").is_some() {
        return None;
    }
    Some(Registration {
        key: id,
        name,
        publisher: text(key, "Publisher"),
        folder: text(key, "InstallLocation"),
        icon: text(key, "DisplayIcon"),
        uninstall: text(key, "UninstallString"),
        quiet_uninstall: text(key, "QuietUninstallString"),
        is_msi: number(key, "WindowsInstaller") == 1,
        is_locked: number(key, "NoRemove") == 1,
    })
}
/// Our own entry names the version that now lies in `folder`. A portable copy has none.
pub fn renew_version(folder: &std::path::Path, version: &str) {
    let ours = |r: &Registration| r.folder.as_deref().is_some_and(|f| std::path::Path::new(f.trim_matches('"')) == folder);
    for (hive, name) in registrations().into_iter().filter(ours).filter_map(|r| r.key.split_once('\\').map(|(h, n)| (h.to_owned(), n.to_owned()))) {
        if hive == "user" {
            let _ = super::links::write(&format!("{UNINSTALL}\\{name}"), windows::core::h!("DisplayVersion"), version);
        }
    }
}
fn is_registered(app: &Registration) -> bool {
    let Some((hive, name)) = app.key.split_once('\\') else { return false };
    let at = HIVES.iter().find(|h| h.0 == hive);
    at.is_some_and(|(_, root, view)| open(*root, &format!("{UNINSTALL}\\{name}"), *view).is_some())
}

// ---- What may go

pub fn facts(path: &str) -> Facts {
    let Ok(found) = std::fs::symlink_metadata(path) else { return Facts::default() };
    let name = wide(path);
    let mut drive = [0u16; 261];
    let mut flags = 0;
    let is_read_only_drive = unsafe {
        GetVolumePathNameW(PCWSTR(name.as_ptr()), &mut drive).is_ok()
            && GetVolumeInformationW(PCWSTR(drive.as_ptr()), None, None, None, Some(&mut flags), None).is_ok()
            && flags & READ_ONLY_VOLUME != 0
    };
    let windows = known(&FOLDERID_Windows).unwrap_or_default();
    Facts {
        exists: true,
        is_link: found.is_symlink(),
        is_directory: found.is_dir(),
        is_system: is_inside(path, &windows),
        is_read_only_drive,
        may_delete: may_delete(&name),
        bytes: found.file_size(),
    }
}
/// Asks Windows for just the right to take it away, without using it.
fn may_delete(name: &[u16]) -> bool {
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    // The link itself, and folders too.
    let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT;
    match unsafe { CreateFileW(PCWSTR(name.as_ptr()), DELETE.0, share, None, OPEN_EXISTING, flags, None) } {
        Ok(file) => {
            let _ = unsafe { CloseHandle(file) };
            true
        }
        // Open right now, which says nothing about later.
        Err(e) => e.code() == HRESULT::from_win32(ERROR_SHARING_VIOLATION.0),
    }
}

// ---- The app's own way out

/// Longer than anyone looks at an uninstaller.
const PATIENCE: Duration = Duration::from_secs(30 * 60);

/// For the last files to go once the entry has.
const AFTERWARDS: Duration = Duration::from_secs(10);

/// Runs the uninstaller and waits for it and for all that it starts: many copy themselves elsewhere and end.
pub fn run(app: &Registration) -> Result<bool> {
    let failed = || Error(tr!("The uninstaller of %@ could not be started.", app.name));
    let command = app.command().ok_or_else(failed)?;
    let (program, rest) = split_command(&command, &|p| std::path::Path::new(p).is_file()).ok_or_else(failed)?;
    let (file, arguments) = (wide(program), wide(rest));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(arguments.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        ShellExecuteExW(&mut info).map_err(|e| match e.code() {
            c if c == HRESULT::from_win32(ERROR_CANCELLED.0) => Error(format!("{} was not removed because permission was declined.", app.name)),
            _ => failed(),
        })?;
        let start = Instant::now();
        if !info.hProcess.is_invalid() {
            let first = GetProcessId(info.hProcess);
            let mut family = HashMap::from([(first, started(first))]);
            let mut gone = None;
            while start.elapsed() < PATIENCE {
                // It may have opened a page to say goodbye, and that browser stays.
                if !is_registered(app) && gone.get_or_insert_with(Instant::now).elapsed() > AFTERWARDS {
                    break;
                }
                let is_over = WaitForSingleObject(info.hProcess, 100) == WAIT_OBJECT_0;
                // A child keeps its parent's number after the parent has gone, so it is found either way.
                if !grow(&mut family) && is_over {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = CloseHandle(info.hProcess);
        }
    }
    // Some take their entry away with their last breath.
    for _ in 0..20 {
        if !is_registered(app) {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(false)
}
/// Adds every process the family started, and tells whether any of them still runs.
fn grow(family: &mut HashMap<u32, u64>) -> bool {
    let mut all = vec![];
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut one).is_ok();
        while more {
            all.push((one.th32ProcessID, one.th32ParentProcessID));
            more = Process32NextW(list, &mut one).is_ok();
        }
        let _ = CloseHandle(list);
    }
    let mut grew = true;
    while std::mem::take(&mut grew) {
        for (id, parent) in &all {
            let Some(since) = family.get(parent).copied().filter(|_| !family.contains_key(id)) else { continue };
            // Numbers are used again, and nobody is older than their parent.
            let at = started(*id);
            if at == 0 || at >= since {
                family.insert(*id, at);
                grew = true;
            }
        }
    }
    all.iter().any(|(id, _)| family.contains_key(id))
}
/// When a process began, or 0 when Windows won't tell.
fn started(id: u32) -> u64 {
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) else { return 0 };
        let read = GetProcessTimes(process, created, exited, kernel, user);
        let _ = CloseHandle(process);
        if read.is_err() {
            return 0;
        }
    }
    (times[0].dwHighDateTime as u64) << 32 | times[0].dwLowDateTime as u64
}

// ---- The Store

/// `Family_hash!App`, in small letters as our identities are.
pub fn package(identity: &str) -> Option<Registration> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let family = HSTRING::from(identity.split('!').next()?);
    let found = PackageManager::new().ok()?.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &family).ok()?;
    let package = found.into_iter().next()?;
    Some(Registration {
        key: package.Id().ok()?.FullName().ok()?.to_string(),
        name: package.DisplayName().map(|n| n.to_string()).unwrap_or_default(),
        folder: package.InstalledPath().ok().map(|p| p.to_string()),
        is_locked: package.SignatureKind().is_ok_and(|k| k == PackageSignatureKind::System),
        ..Default::default()
    })
}
pub fn remove_package(app: &Registration) -> Result<bool> {
    let failed = |why: String| Error(format!("{} {why}", tr!("Windows could not remove %@.", app.name)).trim_end().into());
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let result = PackageManager::new()
        .and_then(|m| m.RemovePackageAsync(&HSTRING::from(&app.key)))
        .and_then(|work| work.join())
        .map_err(|e| failed(e.message()))?;
    match result.ExtendedErrorCode() {
        Ok(code) if code.is_err() => Err(failed(result.ErrorText().unwrap_or_default().to_string())),
        _ => Ok(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// An app that registered itself with a script for an uninstaller, which another process ends.
    #[test]
    fn an_app_is_found_removed_and_its_leftovers_told_apart() {
        crate::windows::com();
        let folder = tempfile::tempdir().unwrap();
        let name = format!("Ajar Test {}", std::process::id());
        let key = format!("HKCU\\{UNINSTALL}\\{name}");
        let script = folder.path().join("away.cmd");
        std::fs::write(&script, format!("@start /b cmd /c \"ping -n 3 127.0.0.1 >nul & reg delete \"{key}\" /f\"\r\n")).unwrap();
        let set = |value: &str, data: &str| {
            assert!(Command::new("reg").args(["add", &key, "/v", value, "/d", data, "/f"]).status().unwrap().success());
        };
        set("DisplayName", &name);
        set("UninstallString", &format!("cmd.exe /c \"{}\"", script.display()));
        set("InstallLocation", &format!("\"{}\"", folder.path().display()));
        set("DisplayVersion", "0.1.0");
        renew_version(folder.path(), "0.2.0");
        let version = Command::new("reg").args(["query", &key, "/v", "DisplayVersion"]).output().unwrap().stdout;
        assert!(String::from_utf8_lossy(&version).contains("0.2.0"));
        let found = registrations().into_iter().find(|r| r.name == name).expect("it is not listed");
        assert!(is_registered(&found) && !found.is_locked && found.publisher.is_none());
        assert_eq!(run(&found), Ok(true), "the uninstaller's own child has to be waited for");
        assert!(!is_registered(&found));

        let facts_of = |p: &str| facts(p);
        let own = facts_of(&script.to_string_lossy());
        assert!(own.exists && own.may_delete && !own.is_system && own.bytes > 0);
        assert!(facts_of(r"C:\Windows\explorer.exe").is_system);
        assert!(!facts_of(r"C:\nowhere\at all").exists);
    }
    #[test]
    fn windows_knows_its_folders_and_its_own_packages() {
        let all = folders("C:\\Users\\x".into());
        assert!(all.data.len() >= 3 && all.programs.len() >= 2 && !all.windows.is_empty(), "{all:?}");
        assert_eq!(package("nobody.knows_8wekyb3d8bbwe!app"), None);
    }
}
