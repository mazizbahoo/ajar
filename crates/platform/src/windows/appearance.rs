use crate::Appearance;
use windows::core::{w, Result, PCWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::ViewManagement::{AccessibilitySettings, UIColorType, UISettings};

pub const PERSONALIZE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");

/// `None` when Windows has never written the value.
fn theme_flag(name: PCWSTR) -> Option<bool> {
    let (mut value, mut size) = (0u32, 4u32);
    let out = Some(&mut value as *mut u32 as *mut _);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PERSONALIZE, name, RRF_RT_REG_DWORD, None, out, Some(&mut size)) }
        .is_ok()
        .then_some(value != 0)
}

pub fn current() -> Appearance {
    let settings = UISettings::new();
    let transparency = settings.as_ref().ok().and_then(|s| s.AdvancedEffectsEnabled().ok());
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let mut animates = windows::core::BOOL(1);
    let none = SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETHIGHCONTRAST, contrast.cbSize, Some(&mut contrast as *mut _ as *mut _), none);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut animates as *mut _ as *mut _), none);
    }
    let dark = !theme_flag(w!("AppsUseLightTheme")).unwrap_or(true);
    // The shades Windows' own controls take.
    let shade = if dark { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 };
    let accent = settings.as_ref().ok().and_then(|s| s.GetColorValue(shade).ok());
    Appearance {
        dark,
        accent: accent.map(|c| [c.R, c.G, c.B]),
        taskbar_dark: !theme_flag(w!("SystemUsesLightTheme")).unwrap_or(true),
        // Windows also turns effects off by itself, in battery saver for one, but is late to say the switch moved.
        transparency: transparency.unwrap_or(false) && theme_flag(w!("EnableTransparency")).unwrap_or(true),
        high_contrast: contrast.dwFlags.contains(HCF_HIGHCONTRASTON),
        reduced_motion: !animates.as_bool(),
    }
}

/// Holds the subscriptions: dropping it ends them.
pub struct Watch {
    _settings: UISettings,
    _accessibility: AccessibilitySettings,
}
impl Watch {
    pub fn start(changed: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        let changed = std::sync::Arc::new(changed);
        let settings = UISettings::new()?;
        let accessibility = AccessibilitySettings::new()?;
        let f = changed.clone();
        settings.AdvancedEffectsEnabledChanged(&TypedEventHandler::new(move |_, _| {
            f();
            Ok(())
        }))?;
        let f = changed.clone();
        settings.ColorValuesChanged(&TypedEventHandler::new(move |_, _| {
            f();
            Ok(())
        }))?;
        // The theme and the transparency switch. The thread sleeps in the wait and lives as long as the app.
        let f = changed.clone();
        std::thread::spawn(move || unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PERSONALIZE, None, KEY_NOTIFY, &mut key).is_err() {
                return;
            }
            while RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false).is_ok() {
                f();
            }
        });
        accessibility.HighContrastChanged(&TypedEventHandler::new(move |_, _| {
            changed();
            Ok(())
        }))?;
        Ok(Self { _settings: settings, _accessibility: accessibility })
    }
}
