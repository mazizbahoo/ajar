//! What Windows lets this app do, and what else on this PC changes keys.

use ajar_core::tr;
use super::{input, wide};
use crate::{Error, HyperConflicts, Result};
use ajar_core::hotkeys::conflicts;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, FILETIME};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RestartManager::*;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

pub fn is_administrator() -> bool {
    input::is_elevated(unsafe { GetCurrentProcess() })
}

fn read(root: HKEY, key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (key, name) = (wide(key), wide(name));
    let mut out = vec![0u8; 4096];
    let mut size = out.len() as u32;
    let read = unsafe { RegGetValueW(root, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), kind, None, Some(out.as_mut_ptr() as _), Some(&mut size)) };
    out.truncate(size as usize);
    (read == ERROR_SUCCESS).then_some(out)
}
/// Whether desktop apps may use the microphone or the camera: refused for the PC, for the user, or for desktop apps.
pub fn device(name: &str) -> bool {
    let store = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{name}");
    let refused = |root, key: &str| {
        let value = read(root, key, "Value", RRF_RT_REG_SZ).unwrap_or_default();
        let text: Vec<u16> = value.chunks_exact(2).map(|w| u16::from_le_bytes([w[0], w[1]])).take_while(|c| *c != 0).collect();
        String::from_utf16_lossy(&text).eq_ignore_ascii_case("deny")
    };
    let desktop = format!(r"{store}\NonPackaged");
    ![(HKEY_LOCAL_MACHINE, &store), (HKEY_CURRENT_USER, &store), (HKEY_CURRENT_USER, &desktop)].iter().any(|(r, k)| refused(*r, k))
}

pub fn hyper_conflicts(vk: u16) -> HyperConflicts {
    let programs = programs();
    let mut remapped_by = vec![];
    let map = read(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Keyboard Layout", "Scancode Map", RRF_RT_REG_BINARY);
    if map.is_some_and(|m| conflicts::is_in_scancode_map(&m, vk)) {
        remapped_by.push("Scancode Map".into());
    }
    let settings = std::env::var_os("LOCALAPPDATA").map(|d| {
        std::path::PathBuf::from(d).join(r"Microsoft\PowerToys\Keyboard Manager\default.json")
    });
    let settings = settings.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let apps = conflicts::remappers(programs.iter().map(String::as_str));
    // Its list outlives it, and means nothing while it does not run.
    let runs = apps.iter().any(|a| a.starts_with("PowerToys"));
    if runs && conflicts::is_in_keyboard_manager(settings.trim_start_matches('\u{feff}'), vk) {
        remapped_by.push("PowerToys Keyboard Manager".into());
    }
    HyperConflicts { apps: apps.into_iter().map(String::from).collect(), remapped_by }
}
pub fn programs() -> Vec<String> {
    processes().into_iter().map(|p| p.1).collect()
}
pub fn end(start: &str) -> Result<()> {
    let ids: Vec<u32> = processes().into_iter().filter(|p| p.1.to_lowercase().starts_with(start)).map(|p| p.0).collect();
    let running: Vec<_> = ids.into_iter().filter_map(process).collect();
    if running.is_empty() {
        return Ok(());
    }
    let mut session = 0;
    let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
    unsafe {
        let started = RmStartSession(&mut session, None, PWSTR(key.as_mut_ptr()));
        let mut done = started;
        if done == ERROR_SUCCESS {
            done = RmRegisterResources(session, None, Some(&running), None);
            if done == ERROR_SUCCESS {
                done = RmShutdown(session, 0, None);
            }
            let _ = RmEndSession(session);
        }
        if done == ERROR_SUCCESS { Ok(()) } else { Err(Error(tr!("The app could not be closed."))) }
    }
}
/// A process as Windows tells it from a later one with the same number.
fn process(id: u32) -> Option<RM_UNIQUE_PROCESS> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let mut times = [FILETIME::default(); 4];
        let [start, exit, kernel, user] = &mut times;
        let read = GetProcessTimes(handle, start, exit, kernel, user);
        let _ = CloseHandle(handle);
        read.ok().map(|()| RM_UNIQUE_PROCESS { dwProcessId: id, ProcessStartTime: times[0] })
    }
}
fn processes() -> Vec<(u32, String)> {
    let mut all = vec![];
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut one).is_ok();
        while more {
            let end = one.szExeFile.iter().position(|c| *c == 0).unwrap_or(one.szExeFile.len());
            all.push((one.th32ProcessID, String::from_utf16_lossy(&one.szExeFile[..end])));
            more = Process32NextW(list, &mut one).is_ok();
        }
        let _ = CloseHandle(list);
    }
    all
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_program_is_ended_the_way_windows_does_it() {
        // One with a window, as those are that this is for: one without needs a console to be told. It is this
        // test program under another name, showing the window below.
        let folder = tempfile::tempdir().unwrap();
        let copy = folder.path().join("ajar-ends-this.exe");
        std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
        let mut child = std::process::Command::new(&copy)
            .args(["windows::access::tests::a_window_until_it_is_ended", "--exact", "--ignored"])
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert!(super::programs().iter().any(|p| p == "ajar-ends-this.exe"));
        super::end("ajar-ends-this").unwrap();
        let begun = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(begun.elapsed().as_secs() < 40, "it still runs");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        super::end("ajar-ends-this").unwrap();
    }
    #[test]
    #[ignore = "the other program of the test above"]
    fn a_window_until_it_is_ended() {
        use ::windows::core::w;
        use ::windows::Win32::Foundation::*;
        use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use ::windows::Win32::UI::WindowsAndMessaging::*;
        unsafe extern "system" fn proc(window: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
            if message == WM_CLOSE || message == WM_ENDSESSION && a.0 != 0 {
                std::process::exit(0);
            }
            unsafe { DefWindowProcW(window, message, a, b) }
        }
        unsafe {
            let instance = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: w!("EndsTest"), ..Default::default() };
            RegisterClassW(&class);
            let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("EndsTest"), w!("Ends"), style, 0, 0, 200, 100, None, None, Some(instance), None).unwrap();
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).0 > 0 {
                DispatchMessageW(&message);
            }
        }
    }
    #[test]
    fn it_sees_the_programs_that_run_and_answers_for_each_device() {
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert!(super::programs().contains(&me));
        println!("microphone {} camera {} administrator {}", super::device("microphone"), super::device("webcam"), super::is_administrator());
        println!("{:?}", super::hyper_conflicts(0x14));
        assert!(super::device("no such device"), "nobody refused it");
    }
}
