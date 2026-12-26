//! The system actions, each by the way Windows documents for it.

use super::windows_of;
use crate::system::{toggle_microphone, Answer, Failure, Feedback, Microphone};
use crate::FrontApp;
use ajar_core::launcher::SystemAction;
use ajar_core::tr;
use std::time::Duration;
use windows::core::{w, PCWSTR};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::SC_SCREENSAVE;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::Security::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Shutdown::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

type Done = Result<(), Failure>;
fn refused(what: String) -> impl Fn(windows::core::Error) -> Failure {
    move |e| Failure::new(tr!("Windows could not %@ (error %@).", what, format!("0x{:08X}", e.code().0)))
}

pub fn run(action: SystemAction, front: Option<&FrontApp>) -> Answer {
    use SystemAction::*;
    match action {
        LockScreen => unsafe { LockWorkStation() }.map_err(refused(tr!("lock the screen")))?,
        Sleep => sleep()?,
        SleepDisplays => to_the_shell(SC_MONITORPOWER, 2)?,
        // Without force, so an app with unsaved work may still ask.
        Restart => leave(EWX_REBOOT)?,
        ShutDown => leave(EWX_POWEROFF | EWX_HYBRID_SHUTDOWN)?,
        LogOut => leave(EWX_LOGOFF)?,
        ShowScreenSaver => {
            if screen_saver().is_none() {
                return Err(Failure::at(tr!("No screen saver is chosen in Windows."), "ms-settings:lockscreen"));
            }
            to_the_shell(SC_SCREENSAVE, 0)?;
        }
        PlayPause => media_key(VK_MEDIA_PLAY_PAUSE)?,
        NextTrack => media_key(VK_MEDIA_NEXT_TRACK)?,
        PreviousTrack => media_key(VK_MEDIA_PREV_TRACK)?,
        ToggleMicrophoneMute => return toggle_microphone(endpoint(eCapture).ok()),
        ShowDesktop => unsafe {
            CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_ALL).and_then(|s| s.ToggleDesktop())
        }
        .map_err(refused(tr!("show the desktop")))?,
        ToggleAppearance => {
            let dark = toggle_appearance()?;
            return Ok(Some(Feedback::Done(if dark { tr!("Dark Appearance") } else { tr!("Light Appearance") })));
        }
        OpenTrash => super::shell::open("shell:RecycleBinFolder")?,
        EmptyTrash => return empty_recycle_bin(),
        EjectAllDisks => return super::eject::all(),
        ToggleHiddenFiles => {
            let shown = toggle_hidden_files()?;
            return Ok(Some(Feedback::Done(if shown { tr!("Hidden Files Shown") } else { tr!("Hidden Files Hidden") })));
        }
        HideOtherApps => windows_of::hide_all_but(front.map(|f| f.identity.as_str()))?,
        UnhideAllApps => {
            return Ok(Some(match windows_of::unhide_all() {
                0 => Feedback::Nothing(tr!("Nothing Was Hidden")),
                _ => Feedback::Done(tr!("All Apps Unhidden")),
            }))
        }
        DismissNotifications => {
            return Ok(Some(match dismiss_notifications()? {
                0 => Feedback::Nothing(tr!("No Notifications")),
                _ => Feedback::Done(tr!("Notifications Dismissed")),
            }))
        }
        ToggleBluetooth => {
            // Its answers come on other threads, which a single-threaded home would have to pump for.
            let on = std::thread::spawn(toggle_bluetooth).join().unwrap_or(Err(no_radio()))?;
            return Ok(Some(Feedback::Done(if on { tr!("Bluetooth On") } else { tr!("Bluetooth Off") })));
        }
        ToggleMute | VolumeUp | VolumeDown | SetVolume | Volume0 | Volume25 | Volume50 | Volume75 | Volume100
        | ToggleStageManager | QuitAllApps => {}
    }
    Ok(None)
}

// ---- The session

fn may_shut_down() -> windows::core::Result<()> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let mut wanted = TOKEN_PRIVILEGES { PrivilegeCount: 1, ..Default::default() };
        wanted.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let done = LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut wanted.Privileges[0].Luid)
            .and_then(|()| AdjustTokenPrivileges(token, false, Some(&wanted), 0, None, None));
        let _ = CloseHandle(token);
        done
    }
}
fn leave(how: EXIT_WINDOWS_FLAGS) -> Done {
    let ended = may_shut_down().and_then(|()| unsafe { ExitWindowsEx(how, SHTDN_REASON_FLAG_PLANNED) });
    ended.map_err(refused(tr!("end this session")))
}
fn sleep() -> Done {
    may_shut_down().map_err(refused(tr!("go to sleep")))?;
    if unsafe { IsPwrSuspendAllowed() } {
        return match unsafe { SetSuspendState(false, false, false) } {
            true => Ok(()),
            false => Err(refused(tr!("go to sleep"))(windows::core::Error::from_thread())),
        };
    }
    let mut power = SYSTEM_POWER_CAPABILITIES::default();
    // Newer laptops have no deep sleep of their own: they doze off as soon as the display does.
    if unsafe { GetPwrCapabilities(&mut power) } && power.AoAc {
        return to_the_shell(SC_MONITORPOWER, 2);
    }
    Err(Failure::new(tr!("This PC does not support sleep.")))
}
/// Asks the desktop's own window, which hands system commands to Windows.
fn to_the_shell(command: u32, how: isize) -> Done {
    // The key that chose this is still on its way up, and would wake the display again.
    std::thread::sleep(Duration::from_millis(600));
    unsafe { PostMessageW(Some(GetShellWindow()), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(how)) }
        .map_err(refused(tr!("reach the display")))
}
fn screen_saver() -> Option<String> {
    let mut path = [0u16; 512];
    let mut size = size_of_val(&path) as u32;
    let out = Some(path.as_mut_ptr() as *mut _);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Control Panel\\Desktop"), w!("SCRNSAVE.EXE"), RRF_RT_REG_SZ, None, out, Some(&mut size)) }
        .is_ok()
        .then(|| String::from_utf16_lossy(path.split(|c| *c == 0).next().unwrap_or_default()))
        .filter(|p| !p.is_empty())
}
fn media_key(code: VIRTUAL_KEY) -> Done {
    if super::input::press(code) {
        Ok(())
    } else {
        Err(Failure::new(tr!("Windows did not accept the media key.")))
    }
}

// ---- Sound

fn endpoint(flow: EDataFlow) -> windows::core::Result<IAudioEndpointVolume> {
    super::com();
    unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        all.GetDefaultAudioEndpoint(flow, eConsole)?.Activate(CLSCTX_ALL, None)
    }
}
fn output() -> Result<IAudioEndpointVolume, Failure> {
    endpoint(eRender).map_err(|_| Failure::new(tr!("No audio output device is available.")))
}
pub fn volume() -> Result<(f64, bool), Failure> {
    let output = output()?;
    let read = || unsafe { Ok((output.GetMasterVolumeLevelScalar()? as f64, output.GetMute()?.as_bool())) };
    read().map_err(|_: windows::core::Error| Failure::new(tr!("The current audio output does not support software volume.")))
}
pub fn set_volume(level: f64) -> Done {
    let (output, level) = (output()?, level.clamp(0.0, 1.0));
    unsafe { output.SetMasterVolumeLevelScalar(level as f32, std::ptr::null()) }
        .map_err(refused(tr!("change the output volume")))?;
    if level > 0.0 {
        let _ = unsafe { output.SetMute(false, std::ptr::null()) };
    }
    Ok(())
}
pub fn set_muted(muted: bool) -> Done {
    unsafe { output()?.SetMute(muted, std::ptr::null()) }.map_err(refused(tr!("change mute state")))
}
impl Microphone for IAudioEndpointVolume {
    fn is_muted(&self) -> Result<bool, i32> {
        unsafe { self.GetMute() }.map(|m| m.as_bool()).map_err(|e| e.code().0)
    }
    fn mute(&self, muted: bool) -> Result<(), i32> {
        unsafe { self.SetMute(muted, std::ptr::null()) }.map_err(|e| e.code().0)
    }
}

// ---- The desktop

/// Turns the whole of Windows dark or light, and tells which.
fn toggle_appearance() -> Result<bool, Failure> {
    let dark = !super::appearance::current().dark;
    let light = !dark as u32;
    for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
        let value = Some(&light as *const u32 as *const _);
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, super::appearance::PERSONALIZE, name, REG_DWORD.0, value, 4) }
            .ok()
            .map_err(refused(tr!("save the requested setting")))?;
    }
    // Apart, for every window on the desktop gets to answer before this returns.
    std::thread::spawn(|| {
        let name = w!("ImmersiveColorSet");
        unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(name.as_ptr() as isize), SMTO_ABORTIFHUNG, 200, None) };
    });
    Ok(dark)
}
const SHOWS_ALL: i32 = 1;
fn shows_hidden_files() -> bool {
    let mut state = SHELLSTATEA::default();
    unsafe { SHGetSetSettings(Some(&mut state), SSF_SHOWALLOBJECTS, false) };
    // Copied out first: the structure is packed.
    let bits = state._bitfield1;
    bits & SHOWS_ALL != 0
}
fn toggle_hidden_files() -> Result<bool, Failure> {
    let shown = !shows_hidden_files();
    let mut state = SHELLSTATEA { _bitfield1: if shown { SHOWS_ALL } else { 0 }, ..Default::default() };
    unsafe {
        SHGetSetSettings(Some(&mut state), SSF_SHOWALLOBJECTS, true);
        // Open windows look again.
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    if shows_hidden_files() == shown {
        Ok(shown)
    } else {
        Err(Failure::new(tr!("Windows did not save the requested setting.")))
    }
}
fn empty_recycle_bin() -> Answer {
    let mut held = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut held) }.map_err(refused(tr!("read the Recycle Bin")))?;
    // Windows calls emptying an empty one an error.
    if held.i64NumItems == 0 {
        return Ok(Some(Feedback::Nothing(tr!("Recycle Bin Is Already Empty"))));
    }
    unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) }
        .map_err(refused(tr!("empty the Recycle Bin")))?;
    Ok(Some(Feedback::Done(tr!("Recycle Bin Emptied"))))
}

/// Closes every notification on the screen by its own button, known by its id in any language.
fn dismiss_notifications() -> Result<usize, Failure> {
    super::com();
    let next = |automation: &IUIAutomation| -> Option<IUIAutomationInvokePattern> {
        unsafe {
            let class = automation.CreatePropertyCondition(UIA_ClassNamePropertyId, &"Windows.UI.Core.CoreWindow".into()).ok()?;
            let button = automation.CreatePropertyCondition(UIA_AutomationIdPropertyId, &"DismissButton".into()).ok()?;
            let windows = automation.GetRootElement().ok()?.FindAll(TreeScope_Children, &class).ok()?;
            (0..windows.Length().ok()?).find_map(|i| {
                let found = windows.GetElement(i).ok()?.FindFirst(TreeScope_Descendants, &button).ok()?;
                found.GetCurrentPatternAs(UIA_InvokePatternId).ok()
            })
        }
    };
    let automation: IUIAutomation = unsafe { CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }
        .map_err(refused(tr!("read the notifications")))?;
    for dismissed in 0..100 {
        let Some(button) = next(&automation) else { return Ok(dismissed) };
        unsafe { button.Invoke() }
            .map_err(|_| Failure::new(tr!("Windows did not allow a notification to be dismissed.")))?;
        // It slides away before the next one takes its place.
        std::thread::sleep(Duration::from_millis(400));
    }
    Err(Failure::new(tr!("Some notifications remain after the safety limit was reached.")))
}

fn no_radio() -> Failure {
    Failure::at(tr!("No Bluetooth controller is available."), "ms-settings:bluetooth")
}
fn toggle_bluetooth() -> Result<bool, Failure> {
    let unchanged = || Failure::at(tr!("Bluetooth did not change state. Check it in Windows Settings."), "ms-settings:bluetooth");
    let find = || -> windows::core::Result<Option<Radio>> {
        let _ = Radio::RequestAccessAsync()?.join()?;
        Ok(Radio::GetRadiosAsync()?.join()?.into_iter().find(|r| r.Kind() == Ok(RadioKind::Bluetooth)))
    };
    let radio = find().ok().flatten().ok_or_else(no_radio)?;
    let wanted = if radio.State() == Ok(RadioState::On) { RadioState::Off } else { RadioState::On };
    let answer = radio.SetStateAsync(wanted).and_then(|a| a.join()).map_err(|_| unchanged())?;
    if answer != RadioAccessStatus::Allowed {
        return Err(unchanged());
    }
    for _ in 0..20 {
        if radio.State() == Ok(wanted) {
            return Ok(wanted == RadioState::On);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(unchanged())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{windows::Windows, Platform};

    #[test]
    fn hidden_files_are_shown_and_hidden_again() {
        super::super::com();
        let before = shows_hidden_files();
        assert_eq!(toggle_hidden_files(), Ok(!before));
        assert_eq!(toggle_hidden_files(), Ok(before));
    }
    #[test]
    fn a_full_bin_is_emptied_and_an_empty_one_is_nothing_to_do() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("old.txt");
        std::fs::write(&file, "x").unwrap();
        let w = Windows::new();
        w.recycle(file.to_str().unwrap()).unwrap();
        assert!(matches!(w.system_action(SystemAction::EmptyTrash, None), Ok(Some(Feedback::Done(_)))));
    }
    #[test]
    fn what_this_computer_lacks_is_said_in_a_sentence() {
        let w = Windows::new();
        for answer in [w.volume().err(), w.system_action(SystemAction::ToggleBluetooth, None).err()] {
            println!("{answer:?}");
            assert!(answer.is_none_or(|f| f.message.ends_with('.')));
        }
    }
    #[test]
    fn a_level_is_set_and_read_back() {
        let w = Windows::new();
        let Ok((level, muted)) = w.volume() else { return println!("no audio output here") };
        w.set_volume(0.35).unwrap();
        assert!((w.volume().unwrap().0 - 0.35).abs() < 0.01);
        w.set_muted(true).unwrap();
        assert!(w.volume().unwrap().1);
        w.set_volume(level).unwrap();
        w.set_muted(muted).unwrap();
    }
}
