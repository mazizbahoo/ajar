//! One screen per palette mode. A screen holds no state: it reads and changes `Core`.

pub mod calculator_history;
pub mod chat;
pub mod clipboard;
pub mod custom_commands;
pub mod dictionary;
pub mod emoji;
pub mod extension;
pub mod files;
pub mod launcher;
pub mod menus;
pub mod quicklinks;
pub mod rooms;
pub mod schedule;
pub mod snippets;
pub mod switcher;
mod uninstall;

use crate::menu::Menu;
use crate::strip::Strip;
use crate::view::{Body, HeaderButton};
use crate::Core;
use ajar_core::calc::CalcResult;
use ajar_core::palette::{PaletteMode, Shortcut};

pub trait Screen: Sync {
    fn rows(&self, c: &Core) -> usize;
    fn body(&self, c: &Core) -> Body;
    /// What stands beside the list, drawn by the component its `kind` names.
    fn detail(&self, _: &Core, _: usize) -> Option<serde_json::Value> {
        None
    }
    /// What a row hands over when it is dragged out.
    fn drag(&self, _: &Core, _: usize) -> Option<crate::Drag> {
        None
    }
    /// The footer pill's title; none hides it.
    fn primary(&self, c: &Core, i: usize) -> Option<String>;
    fn primary_enabled(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn primary_destructive(&self, _: &Core, _: usize) -> bool {
        false
    }
    /// The fields the row wants filled before it runs.
    fn strip(&self, _: &Core, _: usize) -> Option<Strip> {
        None
    }
    fn has_actions(&self, c: &Core, i: usize) -> bool {
        self.primary(c, i).is_some()
    }
    fn hides_field(&self, _: &Core) -> bool {
        false
    }
    /// The footer still acts with no rows: a form's action belongs to the screen.
    fn acts_without_rows(&self, _: &Core) -> bool {
        false
    }
    fn landing(&self, _: &Core) -> usize {
        0
    }
    fn placeholder(&self, c: &Core) -> String {
        c.palette.mode().placeholder()
    }
    fn actions(&self, _: &Core, _: usize) -> Option<Menu> {
        None
    }
    fn activate(&self, c: &mut Core, i: usize);
    /// Ctrl ↵. False leaves the key unhandled.
    fn secondary(&self, _: &mut Core, _: usize) -> bool {
        false
    }
    /// Ctrl Alt ↵.
    fn tertiary(&self, _: &mut Core, _: usize) -> bool {
        false
    }
    /// Alt ↵.
    fn paste_keeping_open(&self, _: &mut Core, _: usize) -> bool {
        false
    }
    fn perform(&self, _: &mut Core, _: Shortcut, _: usize) -> bool {
        false
    }
    /// Where an arrow lands, or none to leave it to the palette's own default.
    fn step(&self, _: &Core, _delta: isize, _horizontal: bool, _from: usize) -> Option<usize> {
        None
    }
    /// Ctrl Alt ↑ and ↓. Some means the screen keeps those keys, and whether something moved.
    fn reorder(&self, _: &mut Core, _delta: isize, _: usize) -> Option<bool> {
        None
    }
    /// Tab. False leaves it to the palette, which goes to its next screen.
    fn tab(&self, _: &mut Core, _backwards: bool, _: usize) -> bool {
        false
    }
    /// The restored highlight's place, for a list that may have reordered meanwhile.
    fn restored(&self, c: &Core) -> Option<usize> {
        c.palette.restored_selection()
    }
    /// The text or the filter moved, or the screen just opened.
    fn query_changed(&self, _: &mut Core) {}
    /// Whether one click on a row only selects it.
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        false
    }
    fn double_click(&self, c: &mut Core, i: usize) {
        c.activate(i);
    }
    /// Takes the step back itself. False leaves it to the palette.
    fn leave(&self, _: &mut Core) -> bool {
        false
    }
    /// Something was typed or chosen in the screen's own form.
    fn form(&self, _: &mut Core, _field: &str, _value: &serde_json::Value) {}
    /// The calculator card on show, which may be waiting for exchange rates.
    fn live_answer(&self, _: &Core) -> Option<CalcResult> {
        None
    }
    /// The header's pop-up buttons, the first of which Ctrl P opens.
    fn header_buttons(&self, _: &Core) -> Vec<HeaderButton> {
        vec![]
    }
    /// A header control was pressed, or Ctrl P: the menu to hang from it, and the row to light.
    fn header_menu(&self, _: &Core, _id: &str) -> Option<(Menu, usize)> {
        None
    }
}

/// Stands in for a mode whose feature is not built yet; no command leads to one.
struct Missing;
impl Screen for Missing {
    fn rows(&self, _: &Core) -> usize {
        0
    }
    fn body(&self, _: &Core) -> Body {
        Body::List {
            sections: vec![],
            empty: "".into(),
        }
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        None
    }
    fn activate(&self, _: &mut Core, _: usize) {}
}

pub fn screen(mode: PaletteMode) -> &'static dyn Screen {
    match mode {
        PaletteMode::Launcher => &launcher::Launcher,
        PaletteMode::Clipboard => &clipboard::Clipboard,
        PaletteMode::Emoji => &emoji::EmojiGrid,
        PaletteMode::Dictionary => &dictionary::Page,
        PaletteMode::FileSearch => &files::Files,
        PaletteMode::CalculatorHistory => &calculator_history::CalculatorHistory,
        PaletteMode::Snippets => &snippets::Browser,
        PaletteMode::MenuSearch => &menus::Menus,
        PaletteMode::Uninstall => &uninstall::Uninstall,
        PaletteMode::SwitchWindows => &switcher::Windows,
        PaletteMode::Rooms => &rooms::Browser,
        PaletteMode::RoomWindows => &rooms::Picker,
        PaletteMode::Quicklinks => &quicklinks::Browser,
        PaletteMode::CustomCommands => &custom_commands::Browser,
        PaletteMode::CustomCommandEditor => &custom_commands::Editor,
        PaletteMode::QuicklinkEditor => &quicklinks::Editor,
        PaletteMode::SnippetEditor => &snippets::Editor,
        PaletteMode::ExtensionCommand => &extension::Command,
        PaletteMode::Ai => &chat::QuickAi,
        PaletteMode::AiHistory => &chat::History,
        PaletteMode::Schedule => &schedule::Schedule,
        PaletteMode::MeetingDetails => &schedule::Meeting,
        PaletteMode::EventEditor => &schedule::Editor,
        #[allow(unreachable_patterns)]
        _ => &Missing,
    }
}
