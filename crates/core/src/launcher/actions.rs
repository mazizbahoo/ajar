//! The two fixed action catalogs, with the original's ids, symbols and tints.

use crate::launcher::tint::IconTint;

macro_rules! catalog {
    ($(#[$doc:meta])* $ty:ident, $prefix:literal; $($id:ident = $raw:literal, $name:literal, $symbol:literal;)*) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum $ty { $($id),* }
        impl $ty {
            pub const ALL: &'static [$ty] = &[$(Self::$id),*];
            pub const PREFIX: &'static str = $prefix;
            pub fn raw(self) -> &'static str { match self { $(Self::$id => $raw),* } }
            pub fn from_raw(raw: &str) -> Option<Self> { match raw { $($raw => Some(Self::$id),)* _ => None } }
            pub fn name(self) -> &'static str { match self { $(Self::$id => $name),* } }
            pub fn symbol(self) -> &'static str { match self { $(Self::$id => $symbol),* } }
            /// Stable identity for the entry, and with it every persisted key it owns.
            pub fn entry_id(self) -> String { format!("{}{}", $prefix, self.raw()) }
            pub fn from_entry_id(id: &str) -> Option<Self> { id.strip_prefix($prefix).and_then(Self::from_raw) }
        }
    };
}

catalog! {
    /// A machine-level action.
    SystemAction, "system-action:";
    LockScreen = "lock-screen", "Lock Screen", "lock.fill";
    Sleep = "sleep", "Sleep", "moon.zzz.fill";
    SleepDisplays = "sleep-displays", "Sleep Displays", "display";
    Restart = "restart", "Restart", "arrow.clockwise";
    ShutDown = "shut-down", "Shut Down", "power";
    LogOut = "log-out", "Log Out", "rectangle.portrait.and.arrow.right.fill";
    ShowScreenSaver = "show-screen-saver", "Show Screen Saver", "rectangle.inset.filled";
    PlayPause = "play-pause", "Play / Pause", "playpause.fill";
    NextTrack = "next-track", "Next Track", "forward.end.fill";
    PreviousTrack = "previous-track", "Previous Track", "backward.end.fill";
    ToggleMute = "toggle-mute", "Toggle Mute", "speaker.slash.fill";
    ToggleMicrophoneMute = "toggle-microphone-mute", "Toggle Microphone Mute", "mic.slash.fill";
    VolumeUp = "volume-up", "Turn Volume Up", "speaker.plus.fill";
    VolumeDown = "volume-down", "Turn Volume Down", "speaker.minus.fill";
    SetVolume = "set-volume", "Set Volume…", "speaker.wave.2.fill";
    Volume0 = "volume-0", "Set Volume to 0%", "speaker.fill";
    Volume25 = "volume-25", "Set Volume to 25%", "speaker.wave.1.fill";
    Volume50 = "volume-50", "Set Volume to 50%", "speaker.wave.2.fill";
    Volume75 = "volume-75", "Set Volume to 75%", "speaker.wave.3.fill";
    Volume100 = "volume-100", "Set Volume to 100%", "speaker.wave.3.fill";
    ShowDesktop = "show-desktop", "Show Desktop", "macwindow.on.rectangle";
    ToggleAppearance = "toggle-system-appearance", "Toggle System Appearance", "circle.lefthalf.filled";
    ToggleStageManager = "toggle-stage-manager", "Toggle Stage Manager", "squares.leading.rectangle.fill";
    OpenTrash = "open-trash", "Open Recycle Bin", "trash.fill";
    EmptyTrash = "empty-trash", "Empty Recycle Bin", "trash.slash.fill";
    EjectAllDisks = "eject-all-disks", "Eject All Disks", "eject.fill";
    ToggleHiddenFiles = "toggle-hidden-files", "Toggle Hidden Files", "eye.slash.fill";
    HideOtherApps = "hide-all-apps-except-frontmost", "Hide All Apps Except Frontmost", "eye.slash.circle.fill";
    UnhideAllApps = "unhide-all-hidden-apps", "Unhide All Hidden Apps", "eye.circle.fill";
    QuitAllApps = "quit-all-apps", "Quit All Applications", "xmark.circle.fill";
    DismissNotifications = "dismiss-notifications", "Dismiss Notifications", "bell.slash.fill";
    ToggleBluetooth = "toggle-bluetooth", "Toggle Bluetooth", "bluetooth";
}

/// Whether an action asks first, and with which words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirmation {
    None,
    Required { title: String, message: String },
    /// Quit All alone counts its targets before asking, so its words are made then.
    Computed,
}

impl SystemAction {
    /// Every one Windows has something for: it knows no Stage Manager.
    pub fn offered() -> impl Iterator<Item = Self> {
        Self::ALL.iter().copied().filter(|a| *a != Self::ToggleStageManager)
    }
    pub fn confirmation(self) -> Confirmation {
        let unsaved = || tr!("Applications with unsaved changes may ask you to save.");
        let (title, message) = match self {
            Self::Restart => (tr!("Restart your PC?"), unsaved()),
            Self::ShutDown => (tr!("Shut down your PC?"), unsaved()),
            Self::LogOut => (tr!("Log out now?"), unsaved()),
            Self::EmptyTrash => (tr!("Empty Recycle Bin?"), tr!("The items in the Recycle Bin will be permanently deleted.")),
            Self::QuitAllApps => return Confirmation::Computed,
            _ => return Confirmation::None,
        };
        Confirmation::Required { title, message }
    }
    /// Level and mute actions answer with the level, for Windows shows its own only for real media keys.
    pub fn shows_volume(self) -> bool {
        self.preset().is_some() || matches!(self, Self::SetVolume | Self::VolumeUp | Self::VolumeDown | Self::ToggleMute)
    }
    /// The level a preset sets.
    pub fn preset(self) -> Option<f64> {
        Some(match self {
            Self::Volume0 => 0.0,
            Self::Volume25 => 0.25,
            Self::Volume50 => 0.5,
            Self::Volume75 => 0.75,
            Self::Volume100 => 1.0,
            _ => return None,
        })
    }
    pub fn tint(self) -> IconTint {
        match self {
            Self::LockScreen | Self::ToggleAppearance => IconTint::Graphite,
            Self::Sleep | Self::SleepDisplays => IconTint::Indigo,
            Self::Restart => IconTint::Orange,
            Self::ShutDown | Self::ToggleMute | Self::ToggleMicrophoneMute | Self::VolumeUp | Self::VolumeDown | Self::SetVolume | Self::Volume0 | Self::Volume25 | Self::Volume50 | Self::Volume75 | Self::Volume100 | Self::EmptyTrash | Self::QuitAllApps | Self::DismissNotifications => IconTint::Red,
            Self::LogOut | Self::OpenTrash | Self::EjectAllDisks => IconTint::Gray,
            Self::ShowScreenSaver => IconTint::Cyan,
            Self::PlayPause | Self::NextTrack | Self::PreviousTrack => IconTint::Pink,
            Self::ShowDesktop | Self::ToggleStageManager | Self::ToggleHiddenFiles | Self::HideOtherApps | Self::UnhideAllApps | Self::ToggleBluetooth => IconTint::Blue,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WindowGroup { Halves, Quarters, Fourths, Thirds, Sizing, Moving, Fullscreen, Spaces }
impl WindowGroup {
    pub fn title(self) -> &'static str {
        ["Halves", "Quarters", "Fourths", "Thirds", "Sizing", "Moving", "Fullscreen", "Desktops"][self as usize]
    }
}

catalog! {
    /// A command that moves or sizes the frontmost window.
    WindowCommand, "window-command:";
    LeftHalf = "left-half", "Left Half", "rectangle.lefthalf.filled";
    RightHalf = "right-half", "Right Half", "rectangle.righthalf.filled";
    TopHalf = "top-half", "Top Half", "rectangle.tophalf.filled";
    BottomHalf = "bottom-half", "Bottom Half", "rectangle.bottomhalf.filled";
    TopLeftQuarter = "top-left-quarter", "Top Left Quarter", "rectangle.inset.topleading.filled";
    TopRightQuarter = "top-right-quarter", "Top Right Quarter", "rectangle.inset.toptrailing.filled";
    BottomLeftQuarter = "bottom-left-quarter", "Bottom Left Quarter", "rectangle.inset.bottomleading.filled";
    BottomRightQuarter = "bottom-right-quarter", "Bottom Right Quarter", "rectangle.inset.bottomtrailing.filled";
    FirstThreeFourths = "first-three-fourths", "First Three Fourths", "rectangle.lefthalf.inset.filled";
    LastThreeFourths = "last-three-fourths", "Last Three Fourths", "rectangle.righthalf.inset.filled";
    FirstThird = "first-third", "First Third", "rectangle.leadingthird.inset.filled";
    CenterThird = "center-third", "Center Third", "rectangle.center.inset.filled";
    LastThird = "last-third", "Last Third", "rectangle.trailingthird.inset.filled";
    FirstTwoThirds = "first-two-thirds", "First Two Thirds", "rectangle.leadingthird.inset.filled";
    LastTwoThirds = "last-two-thirds", "Last Two Thirds", "rectangle.trailingthird.inset.filled";
    Maximize = "maximize", "Maximize", "arrow.up.left.and.arrow.down.right";
    AlmostMaximize = "almost-maximize", "Almost Maximize", "rectangle.inset.filled";
    ReasonableSize = "reasonable-size", "Reasonable Size", "macwindow";
    MaximizeHeight = "maximize-height", "Maximize Height", "arrow.up.and.down";
    MaximizeWidth = "maximize-width", "Maximize Width", "arrow.left.and.right";
    Center = "center", "Center", "rectangle.center.inset.filled";
    CenterHalf = "center-half", "Center Half", "rectangle.split.3x1";
    CenterTwoThirds = "center-two-thirds", "Center Two Thirds", "rectangle.split.3x1.fill";
    MakeLarger = "make-larger", "Make Larger", "plus.magnifyingglass";
    MakeSmaller = "make-smaller", "Make Smaller", "minus.magnifyingglass";
    Restore = "restore", "Restore Window", "arrow.uturn.backward";
    MoveLeft = "move-left", "Move Left", "arrow.left";
    MoveRight = "move-right", "Move Right", "arrow.right";
    MoveUp = "move-up", "Move Up", "arrow.up";
    MoveDown = "move-down", "Move Down", "arrow.down";
    MoveToLeftEdge = "move-to-left-edge", "Move to Left Edge", "arrow.left.to.line";
    MoveToRightEdge = "move-to-right-edge", "Move to Right Edge", "arrow.right.to.line";
    MoveToTopEdge = "move-to-top-edge", "Move to Top Edge", "arrow.up.to.line";
    MoveToBottomEdge = "move-to-bottom-edge", "Move to Bottom Edge", "arrow.down.to.line";
    NextDisplay = "next-display", "Move to Next Display", "rectangle.on.rectangle.angled";
    PreviousDisplay = "previous-display", "Move to Previous Display", "rectangle.on.rectangle.angled";
    ToggleFullscreen = "toggle-fullscreen", "Toggle Fullscreen", "arrow.up.left.and.arrow.down.right.square";
    PreviousSpace = "previous-space", "Switch to Previous Desktop", "chevron.backward.2";
    NextSpace = "next-space", "Switch to Next Desktop", "chevron.forward.2";
}

impl WindowCommand {
    pub fn group(self) -> WindowGroup {
        match self {
            Self::LeftHalf | Self::RightHalf | Self::TopHalf | Self::BottomHalf => WindowGroup::Halves,
            Self::TopLeftQuarter | Self::TopRightQuarter | Self::BottomLeftQuarter | Self::BottomRightQuarter => WindowGroup::Quarters,
            Self::FirstThreeFourths | Self::LastThreeFourths => WindowGroup::Fourths,
            Self::FirstThird | Self::CenterThird | Self::LastThird | Self::FirstTwoThirds | Self::LastTwoThirds => WindowGroup::Thirds,
            Self::Maximize | Self::AlmostMaximize | Self::ReasonableSize | Self::MaximizeHeight | Self::MaximizeWidth | Self::Center | Self::CenterHalf | Self::CenterTwoThirds | Self::MakeLarger | Self::MakeSmaller | Self::Restore => WindowGroup::Sizing,
            Self::MoveLeft | Self::MoveRight | Self::MoveUp | Self::MoveDown | Self::MoveToLeftEdge | Self::MoveToRightEdge | Self::MoveToTopEdge | Self::MoveToBottomEdge | Self::NextDisplay | Self::PreviousDisplay => WindowGroup::Moving,
            Self::ToggleFullscreen => WindowGroup::Fullscreen,
            Self::PreviousSpace | Self::NextSpace => WindowGroup::Spaces,
        }
    }
}
