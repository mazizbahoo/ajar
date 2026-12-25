//! Settings pages, by the `ms-settings:` addresses Microsoft documents, and the Control Panel's own.

use crate::AppInfo;

/// Address, name, and other words people look it up by.
const PAGES: &[(&str, &str, &str)] = &[
    ("ms-settings:", "Settings", "preferences"),
    ("ms-settings:about", "About", "specs version pc name"),
    ("ms-settings:accessibility", "Accessibility", "ease of access"),
    ("ms-settings:activation", "Activation", "license product key"),
    ("ms-settings:airplanemode", "Airplane mode", "wireless"),
    ("ms-settings:appsfeatures", "Installed apps", "uninstall programs features"),
    ("ms-settings:autoplay", "AutoPlay", "usb"),
    ("ms-settings:backup", "Windows Backup", "restore onedrive"),
    ("ms-settings:batterysaver", "Power & battery", "sleep energy"),
    ("ms-settings:bluetooth", "Bluetooth & devices", "pair headphones"),
    ("ms-settings:clipboard", "Clipboard", "history copy"),
    ("ms-settings:colors", "Colors", "accent dark mode light transparency"),
    ("ms-settings:connecteddevices", "Devices", "printers"),
    ("ms-settings:crossdevice", "Mobile devices", "phone link"),
    ("ms-settings:dateandtime", "Date & time", "clock timezone"),
    ("ms-settings:defaultapps", "Default apps", "browser file types"),
    ("ms-settings:delivery-optimization", "Delivery Optimization", "updates bandwidth"),
    ("ms-settings:developers", "For developers", "developer mode"),
    ("ms-settings:display", "Display", "resolution scale monitor brightness"),
    ("ms-settings:display-advanced", "Advanced display", "refresh rate"),
    ("ms-settings:display-advancedgraphics", "Graphics", "gpu"),
    ("ms-settings:easeofaccess-audio", "Accessibility audio", "mono"),
    ("ms-settings:easeofaccess-colorfilter", "Color filters", "color blind"),
    ("ms-settings:easeofaccess-display", "Text size", "font bigger"),
    ("ms-settings:easeofaccess-highcontrast", "Contrast themes", "high contrast"),
    ("ms-settings:easeofaccess-keyboard", "Accessibility keyboard", "sticky keys"),
    ("ms-settings:easeofaccess-magnifier", "Magnifier", "zoom"),
    ("ms-settings:easeofaccess-mousepointer", "Mouse pointer and touch", "cursor size"),
    ("ms-settings:easeofaccess-narrator", "Narrator", "screen reader"),
    ("ms-settings:easeofaccess-visualeffects", "Visual effects", "animation transparency scrollbars"),
    ("ms-settings:emailandaccounts", "Email & accounts", "mail"),
    ("ms-settings:family-group", "Family", "children"),
    ("ms-settings:fonts", "Fonts", "typeface"),
    ("ms-settings:gaming-gamebar", "Game Bar", "xbox"),
    ("ms-settings:gaming-gamemode", "Game Mode", "performance"),
    ("ms-settings:keyboard", "Keyboard layout", "input language"),
    ("ms-settings:lockscreen", "Lock screen", "wallpaper"),
    ("ms-settings:mousetouchpad", "Mouse", "scroll pointer speed"),
    ("ms-settings:devices-touchpad", "Touchpad", "gestures trackpad"),
    ("ms-settings:multitasking", "Multitasking", "snap desktops alt tab"),
    ("ms-settings:network-ethernet", "Ethernet", "ip address dns"),
    ("ms-settings:network-mobilehotspot", "Mobile hotspot", "share internet"),
    ("ms-settings:network-proxy", "Proxy", "network"),
    ("ms-settings:network-status", "Network & internet", "connection"),
    ("ms-settings:network-vpn", "VPN", "private network"),
    ("ms-settings:network-wifi", "Wi-Fi", "wireless wlan"),
    ("ms-settings:nightlight", "Night light", "blue light warm"),
    ("ms-settings:notifications", "Notifications", "do not disturb"),
    ("ms-settings:optionalfeatures", "Optional features", "add feature"),
    ("ms-settings:otherusers", "Other users", "add account"),
    ("ms-settings:pen", "Pen & Windows Ink", "stylus"),
    ("ms-settings:personalization", "Personalization", "theme appearance"),
    ("ms-settings:personalization-background", "Background", "wallpaper desktop"),
    ("ms-settings:personalization-start", "Start", "start menu"),
    ("ms-settings:printers", "Printers & scanners", "print"),
    ("ms-settings:privacy", "Privacy & security", "permissions"),
    ("ms-settings:privacy-location", "Location", "privacy"),
    ("ms-settings:privacy-microphone", "Microphone privacy", "permission"),
    ("ms-settings:privacy-webcam", "Camera privacy", "permission webcam"),
    ("ms-settings:project", "Projecting to this PC", "cast"),
    ("ms-settings:quiethours", "Focus", "do not disturb assist"),
    ("ms-settings:recovery", "Recovery", "reset pc"),
    ("ms-settings:regionformatting", "Region", "country format"),
    ("ms-settings:regionlanguage", "Language & region", "display language"),
    ("ms-settings:remotedesktop", "Remote Desktop", "rdp"),
    ("ms-settings:signinoptions", "Sign-in options", "password pin windows hello fingerprint"),
    ("ms-settings:sound", "Sound", "audio speakers volume output input"),
    ("ms-settings:apps-volume", "Volume mixer", "audio per app"),
    ("ms-settings:startupapps", "Startup apps", "login items autostart"),
    ("ms-settings:storagesense", "Storage", "disk space cleanup"),
    ("ms-settings:taskbar", "Taskbar", "tray icons"),
    ("ms-settings:themes", "Themes", "appearance"),
    ("ms-settings:troubleshoot", "Troubleshoot", "fix problems"),
    ("ms-settings:typing", "Typing", "autocorrect spelling"),
    ("ms-settings:usb", "USB", "connection"),
    ("ms-settings:windowsupdate", "Windows Update", "check for updates"),
    ("ms-settings:workplace", "Access work or school", "company domain"),
    ("ms-settings:yourinfo", "Your info", "account picture"),
    ("windowsdefender:", "Windows Security", "defender antivirus firewall"),
    ("control.exe", "Control Panel", "classic settings"),
    ("appwiz.cpl", "Programs and Features", "uninstall control panel"),
    ("devmgmt.msc", "Device Manager", "drivers hardware"),
    ("diskmgmt.msc", "Disk Management", "partition volume"),
    ("firewall.cpl", "Windows Defender Firewall", "control panel"),
    ("main.cpl", "Mouse Properties", "control panel pointer"),
    ("mmsys.cpl", "Sound Control Panel", "recording playback devices"),
    ("ncpa.cpl", "Network Connections", "adapters control panel"),
    ("powercfg.cpl", "Power Options", "power plan control panel"),
    ("services.msc", "Services", "background"),
    ("sysdm.cpl", "System Properties", "environment variables control panel"),
    ("timedate.cpl", "Date and Time", "control panel clock"),
];

pub fn pages() -> Vec<AppInfo> {
    PAGES
        .iter()
        .map(|(address, name, words)| AppInfo {
            id: format!("settings:{address}"),
            name: (*name).into(),
            target: (*address).into(),
            keywords: words.split(' ').map(Into::into).collect(),
            ..Default::default()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_page_is_its_own() {
        let ids: std::collections::HashSet<_> = super::PAGES.iter().map(|p| p.0).collect();
        assert_eq!(ids.len(), super::PAGES.len());
    }
}
