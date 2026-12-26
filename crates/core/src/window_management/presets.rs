//! Other window managers' stock shortcuts, for whoever has them in their fingers.

use crate::hotkeys::{vk, HotKeyBinding, KeyShortcut, Modifiers};
use crate::launcher::WindowCommand as C;
use std::collections::{BTreeMap, BTreeSet};

type Bindings = BTreeMap<C, HotKeyBinding>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutPreset { Rectangle, Spectacle }
impl ShortcutPreset {
    pub const ALL: [Self; 2] = [Self::Rectangle, Self::Spectacle];
    pub fn raw(self) -> &'static str {
        match self {
            Self::Rectangle => "rectangle",
            Self::Spectacle => "spectacle",
        }
    }
    pub fn from_raw(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.raw() == raw)
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle / Magnet",
            Self::Spectacle => "Spectacle",
        }
    }
    /// ⌃⌥ and ⌥⌘ are both Ctrl Alt. Where ⌘ comes on top of ⌃ it is Win, and Spectacle's ⌃⌘ is Alt Win,
    /// for Ctrl Win and an arrow switch desktops.
    pub fn bindings(self) -> Bindings {
        let main = Modifiers::CTRL | Modifiers::ALT;
        let shifted = main | Modifiers::SHIFT;
        let display = main | Modifiers::WIN;
        let corner = Modifiers::ALT | Modifiers::WIN;
        const PLUS: u16 = 0xBB;
        const MINUS: u16 = 0xBD;
        let all: Vec<(C, u16, Modifiers)> = match self {
            Self::Rectangle => vec![
                (C::LeftHalf, vk::LEFT, main),
                (C::RightHalf, vk::RIGHT, main),
                (C::TopHalf, vk::UP, main),
                (C::BottomHalf, vk::DOWN, main),
                (C::TopLeftQuarter, b'U'.into(), main),
                (C::TopRightQuarter, b'I'.into(), main),
                (C::BottomLeftQuarter, b'J'.into(), main),
                (C::BottomRightQuarter, b'K'.into(), main),
                (C::FirstThird, b'D'.into(), main),
                (C::CenterThird, b'F'.into(), main),
                (C::LastThird, b'G'.into(), main),
                (C::FirstTwoThirds, b'E'.into(), main),
                (C::CenterTwoThirds, b'R'.into(), main),
                (C::LastTwoThirds, b'T'.into(), main),
                (C::Maximize, vk::RETURN, main),
                (C::MaximizeHeight, vk::UP, shifted),
                (C::Center, b'C'.into(), main),
                (C::MakeLarger, PLUS, main),
                (C::MakeSmaller, MINUS, main),
                (C::Restore, vk::BACKSPACE, main),
                (C::NextDisplay, vk::RIGHT, display),
                (C::PreviousDisplay, vk::LEFT, display),
            ],
            Self::Spectacle => vec![
                (C::LeftHalf, vk::LEFT, main),
                (C::RightHalf, vk::RIGHT, main),
                (C::TopHalf, vk::UP, main),
                (C::BottomHalf, vk::DOWN, main),
                (C::TopLeftQuarter, vk::LEFT, corner),
                (C::TopRightQuarter, vk::RIGHT, corner),
                (C::BottomLeftQuarter, vk::LEFT, corner | Modifiers::SHIFT),
                (C::BottomRightQuarter, vk::RIGHT, corner | Modifiers::SHIFT),
                (C::Maximize, b'F'.into(), main),
                (C::Center, b'C'.into(), main),
                (C::MakeLarger, vk::RIGHT, shifted),
                (C::MakeSmaller, vk::LEFT, shifted),
                (C::Restore, b'Z'.into(), main),
                (C::NextDisplay, vk::RIGHT, display),
                (C::PreviousDisplay, vk::LEFT, display),
            ],
        };
        all.into_iter().map(|(c, key, m)| (c, HotKeyBinding::Combo(KeyShortcut::new(key, m)))).collect()
    }
    /// The preset in use. Commands outside of it don't count, since applying it never touches them.
    pub fn matching(current: &Bindings) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.bindings().iter().all(|(c, b)| current.get(c) == Some(b)))
    }
}

/// What applying a preset changes, worked out before anything is written.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PresetPlan {
    /// What differs from what the command has now.
    pub assignments: Bindings,
    /// Commands outside the preset that have a key it needs.
    pub displaced: Vec<C>,
    /// Every command that loses a shortcut the user set, in the list's order.
    pub overwritten: Vec<C>,
}
impl PresetPlan {
    pub fn new(preset: ShortcutPreset, current: &Bindings) -> Self {
        let mut assignments = preset.bindings();
        assignments.retain(|c, b| current.get(c) != Some(b));
        let claimed: BTreeSet<_> = assignments.values().collect();
        let all = || C::ALL.iter().copied();
        let displaced: Vec<C> =
            all().filter(|c| !assignments.contains_key(c) && current.get(c).is_some_and(|b| claimed.contains(b))).collect();
        let overwritten = all()
            .filter(|c| assignments.contains_key(c) && current.contains_key(c) || displaced.contains(c))
            .collect();
        Self { assignments, displaced, overwritten }
    }
}
