//! What Windows lets this app do, and what else on this PC changes keys.

use super::{input, wide};
use crate::HyperConflicts;
use ajar_core::hotkeys::conflicts;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::GetCurrentProcess;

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
fn programs() -> Vec<String> {
    let mut all = vec![];
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut one).is_ok();
        while more {
            let end = one.szExeFile.iter().position(|c| *c == 0).unwrap_or(one.szExeFile.len());
            all.push(String::from_utf16_lossy(&one.szExeFile[..end]));
            more = Process32NextW(list, &mut one).is_ok();
        }
        let _ = CloseHandle(list);
    }
    all
}

#[cfg(test)]
mod tests {
    #[test]
    fn it_sees_the_programs_that_run_and_answers_for_each_device() {
        let me = std::env::current_exe().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        assert!(super::programs().contains(&me));
        println!("microphone {} camera {} administrator {}", super::device("microphone"), super::device("webcam"), super::is_administrator());
        println!("{:?}", super::hyper_conflicts(0x14));
        assert!(super::device("no such device"), "nobody refused it");
    }
}
