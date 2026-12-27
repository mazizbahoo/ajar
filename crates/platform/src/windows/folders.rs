//! Follows folders and everything under them. Each root has a thread that sleeps until Windows wakes it.

use crate::windows::wide;
use crate::DiskChange;
use ajar_core::files::{join, parent};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::PCWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::*;

/// Changes come in bursts, so they are gathered this long before anyone hears.
const GATHER: Duration = Duration::from_millis(500);
/// The most Windows keeps for a folder on another computer.
const BUFFER: usize = 64 * 1024;

type Changed = Arc<dyn Fn(Vec<DiskChange>) + Send + Sync>;

/// A kernel object, closed when nobody needs it any more.
struct Owned(HANDLE);
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}
impl Drop for Owned {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct Watch {
    stop: Option<Arc<Owned>>,
}
impl Watch {
    pub fn start(roots: &[String], changed: Changed) -> Self {
        let Ok(stop) = (unsafe { CreateEventW(None, true, false, None) }) else {
            return Self { stop: None };
        };
        let stop = Arc::new(Owned(stop));
        for root in roots {
            let (root, stop, changed) = (root.clone(), stop.clone(), changed.clone());
            std::thread::spawn(move || follow(&root, &stop, &*changed));
        }
        Self { stop: Some(stop) }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // Not waited for: whoever drops this may hold a lock the callback wants.
        if let Some(stop) = &self.stop {
            let _ = unsafe { SetEvent(stop.0) };
        }
    }
}

/// The volume and the number the folder has on it, which another folder of the same name doesn't share.
pub fn id(path: &std::path::Path) -> Option<String> {
    let name = wide(&path.to_string_lossy());
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let how = FILE_FLAG_BACKUP_SEMANTICS;
    let folder = unsafe { CreateFileW(PCWSTR(name.as_ptr()), FILE_READ_ATTRIBUTES.0, share, None, OPEN_EXISTING, how, None) };
    let folder = Owned(folder.ok()?);
    let mut facts = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(folder.0, &mut facts) }.ok()?;
    if facts.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0 == 0 {
        return None;
    }
    Some(format!("{:x}:{:x}:{:x}", facts.dwVolumeSerialNumber, facts.nFileIndexHigh, facts.nFileIndexLow))
}
/// As the user spelled it, where the environment only has it in capitals.
pub fn computer_name() -> String {
    use windows::core::PWSTR;
    use windows::Win32::System::SystemInformation::{ComputerNamePhysicalDnsHostname, GetComputerNameExW};
    let mut text = [0u16; 256];
    let mut length = text.len() as u32;
    match unsafe { GetComputerNameExW(ComputerNamePhysicalDnsHostname, Some(PWSTR(text.as_mut_ptr())), &mut length) } {
        Ok(()) => String::from_utf16_lossy(&text[..length as usize]),
        Err(_) => std::env::var("COMPUTERNAME").unwrap_or_default(),
    }
}

/// A root that can't be followed says nothing; the next index still has it.
fn follow(root: &str, stop: &Owned, changed: &dyn Fn(Vec<DiskChange>)) -> Option<()> {
    let name = wide(&ajar_core::files::native(root));
    let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
    let how = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED;
    let folder = unsafe { CreateFileW(PCWSTR(name.as_ptr()), FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, how, None) };
    let folder = Owned(folder.ok()?);
    let ready = Owned(unsafe { CreateEventW(None, true, false, None) }.ok()?);
    let wanted = FILE_NOTIFY_CHANGE_FILE_NAME
        | FILE_NOTIFY_CHANGE_DIR_NAME
        | FILE_NOTIFY_CHANGE_ATTRIBUTES
        | FILE_NOTIFY_CHANGE_LAST_WRITE;
    // Aligned as the records in it need.
    let mut buffer = vec![0u32; BUFFER / 4];
    let mut folders: BTreeMap<String, bool> = BTreeMap::new();
    let mut due: Option<Instant> = None;
    let tell = |folders: &mut BTreeMap<String, bool>| {
        let all = std::mem::take(folders);
        changed(all.into_iter().map(|(path, recursive)| DiskChange::Folder { path, recursive }).collect());
    };
    loop {
        let mut state = OVERLAPPED { hEvent: ready.0, ..Default::default() };
        let asked =
            unsafe { ReadDirectoryChangesW(folder.0, buffer.as_mut_ptr().cast(), BUFFER as u32, true, wanted, None, Some(&mut state), None) };
        if asked.is_err() {
            changed(vec![DiskChange::RootGone]);
            return None;
        }
        let mut bytes = 0;
        loop {
            let wait = due.map_or(INFINITE, |d| d.saturating_duration_since(Instant::now()).as_millis() as u32);
            let woke = unsafe { WaitForMultipleObjects(&[stop.0, ready.0], false, wait) };
            if woke == WAIT_TIMEOUT {
                due = None;
                tell(&mut folders);
            } else if woke.0 == WAIT_OBJECT_0.0 + 1 {
                break;
            } else {
                // Windows writes into the buffer until it has let go of it.
                unsafe {
                    let _ = CancelIoEx(folder.0, Some(&state));
                    let _ = GetOverlappedResult(folder.0, &state, &mut bytes, true);
                }
                return None;
            }
        }
        match unsafe { GetOverlappedResult(folder.0, &state, &mut bytes, false) } {
            Ok(()) if bytes > 0 => read(root, &buffer, &mut folders),
            Ok(()) => drop(folders.insert(root.into(), true)),
            // More happened than the buffer holds.
            Err(e) if e.code() == ERROR_NOTIFY_ENUM_DIR.to_hresult() => drop(folders.insert(root.into(), true)),
            Err(_) => {
                changed(vec![DiskChange::RootGone]);
                return None;
            }
        }
        // Where something is written all the time, the wait above never runs out.
        if due.is_some_and(|d| d <= Instant::now()) {
            tell(&mut folders);
            due = None;
        } else {
            due = due.or_else(|| Some(Instant::now() + GATHER));
        }
    }
}

/// The folder each record happened in, taken from the names of what changed.
fn read(root: &str, buffer: &[u32], folders: &mut BTreeMap<String, bool>) {
    let mut at = 0;
    loop {
        let record = unsafe { &*(buffer.as_ptr().cast::<u8>().add(at) as *const FILE_NOTIFY_INFORMATION) };
        let length = record.FileNameLength as usize / 2;
        let name = unsafe { std::slice::from_raw_parts(record.FileName.as_ptr(), length) };
        let path = join(root, &String::from_utf16_lossy(name).replace('\\', "/"));
        folders.entry(parent(&path).into()).or_insert(false);
        if record.NextEntryOffset == 0 {
            return;
        }
        at += record.NextEntryOffset as usize;
    }
}
