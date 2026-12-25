use crate::Appearance;
use windows::core::{w, Result, PCWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::ViewManagement::{AccessibilitySettings, UISettings};

/// `None` when Windows has never written the value.
fn theme_flag(name: PCWSTR) -> Option<bool> {
    let (mut value, mut size) = (0u32, 4u32);
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let out = Some(&mut value as *mut u32 as *mut _);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, out, Some(&mut size)) }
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
    Appearance {
        dark: !theme_flag(w!("AppsUseLightTheme")).unwrap_or(true),
        taskbar_dark: !theme_flag(w!("SystemUsesLightTheme")).unwrap_or(true),
        transparency: transparency.unwrap_or(false),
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
        accessibility.HighContrastChanged(&TypedEventHandler::new(move |_, _| {
            changed();
            Ok(())
        }))?;
        Ok(Self { _settings: settings, _accessibility: accessibility })
    }
}
