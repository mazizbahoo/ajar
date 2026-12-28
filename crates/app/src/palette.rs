//! The palette's behaviour: showing, keys, menus, and the view the interface draws.

use ajar_core::l10n;
use ajar_core::tr;
use crate::menu::{ItemView, Menu, MenuItem};
use crate::screens::{screen, Screen};
use crate::view::*;
use crate::{Core, PaletteFrame};
use ajar_core::launcher::CommandId;
use ajar_core::emoji::Zoom;
use ajar_core::palette::*;
use crate::ai::chats::Surface;
use ajar_core::settings::Key;
use ajar_core::widgets::Navigation;
use serde::Deserialize;
use serde_json::{json, Value};

const PANEL: (f64, f64) = (750.0, 475.0);
const COMPACT_HEIGHT: f64 = 56.0;
const WIDGET_ROW: f64 = 64.0;
/// How long a window needs to get the keyboard, or to give it back.
const LAYOUT_WAIT: std::time::Duration = std::time::Duration::from_millis(60);

#[derive(Debug, Clone, PartialEq)]
pub enum OpenMenu {
    Actions,
    App,
    /// What the focused field of the strip offers.
    Argument,
    /// A header control's own menu, by the control's id.
    Header(&'static str),
}

/// The menu under a form's text, opened like a header control's.
pub const PLACEHOLDERS: &str = "placeholders";
const FORM_MENUS: [&str; 7] = [crate::screens::schedule::START_MENU, crate::screens::schedule::DURATION_MENU, crate::screens::chat::ATTACHMENTS, crate::screens::extension::FIELD_MENU, PLACEHOLDERS, crate::screens::quicklinks::ICON_MENU, crate::screens::quicklinks::APP_MENU];

/// What only the palette's own drawing needs, beside `PaletteState`.
#[derive(Default)]
pub struct Ui {
    menu: Option<OpenMenu>,
    /// The strip's field with the caret.
    pub(crate) argument: Option<String>,
    submenus: Vec<usize>,
    menu_selection: usize,
    menu_token: u64,
    bar: CompactBarSelection<CommandId>,
    hidden_at: f64,
    /// Our own note had the keyboard when the palette came.
    pub(crate) over_notes: bool,
    /// The keyboard layout to give back, and the one we put in its place.
    layout: Option<(String, String)>,
    /// The last body sent, so an unchanged list never crosses to the webview again.
    body: Option<Body>,
    body_rev: u64,
    rev: u64,
    detail: serde_json::Value,
    detail_rev: u64,
    sent: Option<PaletteView>,
    frame: Option<PaletteFrame>,
    /// The words the screen was last told about.
    told: Option<(PaletteMode, u64, u64, String)>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct KeyPress {
    pub key: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub repeat: bool,
    /// An input method holds marked text, which owns the arrows, Return and Escape.
    pub composing: bool,
}
impl KeyPress {
    pub fn new(key: &str) -> Self {
        Self { key: key.into(), ..Default::default() }
    }
    fn bare(&self) -> bool {
        !(self.ctrl || self.alt || self.shift)
    }
}

impl Core {
    pub(crate) fn screen(&self) -> &'static dyn Screen {
        screen(self.palette.mode())
    }
    pub fn presentation(&self) -> Presentation {
        Presentation::resolve(
            self.defaults.bool(Key::CompactMode),
            self.palette.mode(),
            self.palette.force_expanded,
            self.palette.query(),
            self.compact_shows_widgets(),
        )
    }
    pub(crate) fn collapsed(&self) -> bool {
        self.presentation() != Presentation::Expanded
    }
    pub(crate) fn selection(&self) -> usize {
        self.palette.clamped_selection(self.screen().rows(self))
    }
    fn bar_commands(&self) -> Vec<CommandId> {
        self.chosen_bar_commands().into_iter().filter(|c| self.offers(*c)).collect()
    }

    // ---- Showing

    pub fn toggle_palette(&mut self, mode: Option<PaletteMode>) {
        let target = mode.unwrap_or_default();
        if self.palette.is_visible() && self.palette.mode() == target {
            self.hide_palette(true);
        } else {
            self.show_palette(target, mode.is_none(), None);
        }
    }

    /// `restore_any` brings back whatever screen was left, as the main shortcut does.
    pub fn show_palette(&mut self, mode: PaletteMode, restore_any: bool, seed: Option<&str>) {
        let visible = self.palette.is_visible();
        let timeout = self.defaults.int(Key::PopToRootTimeout) as f64;
        let preserved = !visible && !self.palette.is_popped_to_root() && (self.now() - self.ui.hidden_at < timeout || self.extension_waits());
        if !visible && !preserved && !self.palette.is_popped_to_root() {
            self.palette.prepare(PaletteMode::Launcher);
        }
        let restoring = preserved && (restore_any || self.palette.mode() == mode);
        let fresh = self.palette.is_popped_to_root() && self.palette.mode() == mode;
        if seed.is_some() || !(restoring || fresh) {
            self.navigate(mode);
        }
        if let Some(q) = seed {
            self.palette.rewrite_query(q);
        }
        if !visible && self.palette.query().trim().is_empty() {
            self.palette.force_expanded = false;
        }
        if !visible {
            self.target = self.cx.platform.front_app();
            self.ui.over_notes = self.cx.host.has_focus("notes");
            self.windows.target = self.cx.platform.front_window();
        }
        self.palette.note_visible(true);
        if !visible {
            self.borrow_layout();
            self.palette.tokens.focus += 1;
        }
        if preserved && seed.is_none() {
            self.palette.tokens.select += 1;
        }
        let frame = self.frame();
        self.ui.frame = Some(frame.clone());
        // Drawn before it is shown, so no old row flashes past.
        self.sync_palette();
        self.cx.host.show_palette(frame);
        if self.palette.mode() == PaletteMode::Launcher {
            self.refresh_apps();
        }
        if !visible {
            self.background(|p| p.region(), Core::region_is);
        }
    }
    /// The screen under becomes the back step; the launcher is the root and never has one.
    pub fn navigate(&mut self, mode: PaletteMode) {
        if self.palette.is_visible() && self.palette.mode() != mode && mode != PaletteMode::Launcher {
            self.palette.push(mode);
        } else {
            self.palette.prepare(mode);
        }
        self.focus_argument(None);
        self.close_menus();
    }
    /// The layout chosen for the launcher, for as long as it is up.
    fn borrow_layout(&mut self) {
        let Some(wanted) = self.defaults.get(Key::AutoSwitchInputSource).as_str().map(str::to_owned) else { return };
        // The field has to have the keyboard first.
        self.background(
            move |p| (std::thread::sleep(LAYOUT_WAIT), p.switch_input_layout(&wanted, None), wanted),
            |c, (_, had, wanted)| {
                if let Some(had) = had.filter(|_| c.ui.layout.is_none()) {
                    c.ui.layout = Some((had, wanted));
                }
                if !c.palette.is_visible() {
                    c.give_layout_back();
                }
            },
        );
    }
    /// Undoes only our own switch: a layout picked since stands.
    fn give_layout_back(&mut self) {
        if let Some((had, ours)) = self.ui.layout.take() {
            self.background(move |p| (std::thread::sleep(LAYOUT_WAIT), p.switch_input_layout(&had, Some(&ours))), |_, _| {});
        }
    }
    pub fn hide_palette(&mut self, restore_focus: bool) {
        if !self.palette.is_visible() {
            return;
        }
        self.close_menus();
        self.focus_argument(None);
        self.close_quick_look();
        self.lent = false;
        self.ui.bar = Default::default();
        self.palette.note_visible(false);
        self.ui.hidden_at = self.now();
        self.cx.host.hide_palette(restore_focus);
        self.give_layout_back();
        if self.defaults.int(Key::PopToRootTimeout) == 0 && !self.extension_waits() {
            self.palette.prepare(PaletteMode::Launcher);
        }
    }

    pub fn palette_width(&self) -> f64 {
        (PANEL.0 * self.scale()).round()
    }
    fn frame(&self) -> PaletteFrame {
        let s = self.scale();
        let presentation = self.presentation();
        let height = match presentation {
            Presentation::Expanded => PANEL.1,
            Presentation::CompactBar => COMPACT_HEIGHT,
            Presentation::CompactWidgets => COMPACT_HEIGHT + WIDGET_ROW + 16.0,
        };
        PaletteFrame {
            width: self.palette_width(),
            height: (height * s).round(),
            expanded_height: (PANEL.1 * s).round(),
            on_cursor_screen: self.defaults.bool(Key::OpenOnCursorScreen),
            presentation,
            beads: if presentation == Presentation::CompactBar { self.bar_commands().len() } else { 0 },
            scale: s,
            positions: self.defaults.get(Key::PalettePosition).clone(),
            centered_on: self.defaults.get(Key::PaletteExpandedCenterDisplays).clone(),
        }
    }
    pub(crate) fn palette_layout_changed(&mut self) {
        if !self.palette.is_visible() && self.palette.query().is_empty() {
            self.palette.force_expanded = false;
        }
    }

    // ---- Menus

    /// Whether Enter and the menu of actions have something to act on.
    fn can_act(&self) -> bool {
        match self.presentation() {
            Presentation::Expanded => true,
            Presentation::CompactBar => false,
            Presentation::CompactWidgets => self.selected_widget().is_some(),
        }
    }
    pub(crate) fn close_menus(&mut self) {
        self.drop_widget_menu();
        self.ui.menu = None;
        self.ui.submenus.clear();
        self.palette.menu_open = false;
        self.palette.menu_query.clear();
    }
    pub(crate) fn open_menu(&mut self, menu: OpenMenu, light: usize) {
        self.close_menus();
        if menu != OpenMenu::Argument {
            self.focus_argument(None);
        }
        if menu == OpenMenu::Actions {
            self.hold_widget_menu();
        }
        self.ui.menu = Some(menu);
        self.ui.menu_token += 1;
        self.palette.menu_open = true;
        let first = self.menu_content().map_or(0, |(m, _)| m.first_selectable());
        self.ui.menu_selection = if light == 0 { first } else { light };
        if self.menu_content().is_none() {
            self.close_menus();
        }
    }
    fn toggle_menu(&mut self, menu: OpenMenu, light: usize) {
        if self.ui.menu.as_ref() == Some(&menu) {
            self.close_menus();
        } else {
            self.open_menu(menu, light);
        }
    }
    /// The open menu's rows under its query, and the best match's place.
    fn menu_content(&self) -> Option<(Menu, Option<usize>)> {
        let menu = match self.ui.menu.as_ref()? {
            OpenMenu::Actions => self.screen().actions(self, self.selection())?.at(&self.ui.submenus)?,
            OpenMenu::App => self.app_menu(),
            OpenMenu::Argument => self.argument_options()?,
            OpenMenu::Header(id) => self.screen().header_menu(self, id)?.0,
        };
        Some(menu.matching(&self.palette.menu_query))
    }
    fn app_menu(&self) -> Menu {
        let mut items = vec![];
        if self.offers(CommandId::CheckForUpdates) {
            items.push(MenuItem::new(tr!("Check for Updates"), "arrow.down.circle", |c| c.run_command(CommandId::CheckForUpdates)));
        }
        items.push(
            MenuItem::new(l10n::name(CommandId::About.name()), "info.circle", |c| c.run_command(CommandId::About)).section(),
        );
        items.push(MenuItem::new(tr!("Settings"), "gearshape", |c| c.open_settings(None)).caps(&["Ctrl", ","]));
        items.push(
            MenuItem::new(l10n::name(CommandId::Quit.name()), "rectangle.portrait.and.arrow.right", Core::quit)
                .section()
                .destructive(),
        );
        Menu::new(format!("{} v{}", ajar_core::brand::NAME, self.version()), items)
    }
    fn step_menu(&mut self, delta: isize) {
        let Some((menu, _)) = self.menu_content() else {
            return;
        };
        let mut at = self.ui.menu_selection as isize + delta;
        while let Some(item) = usize::try_from(at).ok().and_then(|i| menu.items.get(i)) {
            if item.enabled {
                self.ui.menu_selection = at as usize;
                return;
            }
            at += delta;
        }
    }
    fn enter_submenu(&mut self, i: usize) -> bool {
        // The path addresses unfiltered rows, so the row is found again by its title.
        let Some((menu, _)) = self.menu_content() else {
            return false;
        };
        let Some(item) = menu.items.get(i).filter(|i| i.enabled && i.submenu.is_some()) else {
            return false;
        };
        let whole = self.screen().actions(self, self.selection()).and_then(|m| m.at(&self.ui.submenus));
        let Some(at) = whole.and_then(|m| m.items.iter().position(|x| x.title == item.title)) else {
            return false;
        };
        self.ui.submenus.push(at);
        // For a row with a menu of its own, what it does is hear that this opened.
        (item.action)(self);
        self.palette.menu_query.clear();
        self.ui.menu_token += 1;
        self.ui.menu_selection = self.menu_content().map_or(0, |(m, _)| m.first_selectable());
        true
    }
    fn leave_submenu(&mut self) -> bool {
        let Some(at) = self.ui.submenus.pop() else {
            return false;
        };
        self.palette.menu_query.clear();
        self.ui.menu_token += 1;
        self.ui.menu_selection = at;
        true
    }
    fn run_menu_item(&mut self, i: usize) {
        let Some(item) = self.menu_content().and_then(|(m, _)| m.items.get(i).cloned()).filter(|i| i.enabled) else {
            return;
        };
        if item.submenu.is_some() {
            self.enter_submenu(i);
            return;
        }
        // Closed first, so an action that opens a window finds the palette as it was.
        self.close_menus();
        (item.action)(self);
    }
    fn set_menu_query(&mut self, query: &str) {
        self.palette.menu_query = query.into();
        if let Some((menu, best)) = self.menu_content() {
            self.ui.menu_selection = best.unwrap_or_else(|| menu.first_selectable());
        }
    }
    pub(crate) fn open_actions(&mut self) {
        self.close_menus();
        self.toggle_actions();
    }
    fn toggle_actions(&mut self) {
        let s = self.screen();
        let i = self.selection();
        let acts = s.rows(self) > 0 || s.acts_without_rows(self);
        if self.can_act() && acts && s.has_actions(self, i) {
            self.toggle_menu(OpenMenu::Actions, 0);
        }
    }

    // ---- Moving

    /// The text, the filter or the screen moved: the highlight lands again.
    fn land(&mut self, restoring: bool) {
        let s = self.screen();
        let rows = s.rows(self);
        let restored = if restoring { s.restored(self) } else { None };
        self.palette.selection = restored.map_or_else(|| s.landing(self), |r| r.min(rows.saturating_sub(1)));
        if restored.is_none() {
            self.palette.tokens.reset += 1;
        }
    }
    pub(crate) fn sync_palette(&mut self) {
        let state = |c: &Self| {
            let p = &c.palette;
            Some((p.mode(), p.query_generation, p.tokens.reset, p.filter().to_owned()))
        };
        if self.ui.told != state(self) {
            self.palette.collapse_line_breaks();
            self.screen().query_changed(self);
            self.land(true);
            self.ui.told = state(self);
        }
        self.sync_arguments();
        self.sync_clipboard();
        self.sync_preview();
        self.sync_rooms();
        self.sync_switcher();
        self.sync_menus();
        self.sync_uninstall();
        self.sync_calendar();
        self.sync_widgets();
        self.sync_extension();
        self.sync_quick_chat();
        let card = if self.palette.is_visible() { self.screen().live_answer(self) } else { None };
        self.sync_rates(card.as_ref());
        self.publish_palette(false);
        if self.palette.is_visible() {
            let frame = self.frame();
            if self.ui.frame.as_ref() != Some(&frame) {
                self.ui.frame = Some(frame.clone());
                self.cx.host.resize_palette(frame);
            }
        }
    }
    fn step(&mut self, delta: isize, horizontal: bool) -> bool {
        let (s, from) = (self.screen(), self.selection());
        let next = match s.step(self, delta, horizontal, from) {
            Some(n) => n,
            None if horizontal => return false,
            None => from.saturating_add_signed(delta).min(s.rows(self).saturating_sub(1)),
        };
        self.palette.selection = next;
        self.palette.tokens.follow += 1;
        true
    }
    pub fn go_back(&mut self) {
        if !self.screen().leave(self) && !self.palette.pop(false) {
            self.hide_palette(true);
        }
    }
    fn cycle_mode(&mut self) {
        let ai = self.defaults.bool(Key::AiEnabled) && self.offers(CommandId::QuickAI);
        let clipboard = self.defaults.bool(Key::ClipboardEnabled) && self.offers(CommandId::ClipboardHistory);
        match TabAction::resolve(self.palette.mode(), ai, clipboard) {
            TabAction::CarryQuery(PaletteMode::Launcher) => {
                self.palette.set_mode(PaletteMode::Launcher);
                self.palette.reset_navigation();
            }
            TabAction::CarryQuery(mode) => self.palette.push_carrying_query(mode),
            TabAction::FreshScreen(mode) => self.palette.push(mode),
            TabAction::Ask => {
                let query = self.palette.query().to_owned();
                self.ask_quick_ai(&query);
            }
        }
    }
    fn escape(&mut self) {
        let expanded_root =
            self.defaults.bool(Key::CompactMode) && self.palette.mode() == PaletteMode::Launcher && !self.collapsed();
        let behavior = match self.defaults.str(Key::EscapeKeyBehavior) {
            "closeAndPopToRoot" => EscapeBehavior::CloseAndPopToRoot,
            _ => EscapeBehavior::NavigateBackOrClose,
        };
        let action = EscapeAction::resolve(EscapePress {
            menu_open: self.ui.menu.is_some(),
            menu_query: &self.palette.menu_query,
            argument_focused: self.palette.editing_field,
            query: self.palette.query(),
            can_go_back: self.palette.can_go_back(),
            behavior,
            compact_root_expanded: expanded_root,
        });
        match action {
            EscapeAction::ClearMenuQuery => self.set_menu_query(""),
            EscapeAction::CloseMenu => {
                if !self.leave_submenu() {
                    self.close_menus();
                }
            }
            EscapeAction::LeaveArgumentField => {
                self.focus_argument(None);
            }
            EscapeAction::ClearQuery => self.palette.rewrite_query(""),
            EscapeAction::GoBack => self.go_back(),
            EscapeAction::CollapsePalette => {
                self.palette.rewrite_query("");
                self.palette.force_expanded = false;
                self.ui.bar = Default::default();
            }
            EscapeAction::HidePalette => {
                self.hide_palette(true);
                if behavior == EscapeBehavior::CloseAndPopToRoot {
                    self.palette.prepare(PaletteMode::Launcher);
                }
            }
        }
    }

    pub fn key(&mut self, k: KeyPress) {
        let menu = self.ui.menu.is_some();
        if k.composing && !menu {
            return;
        }
        let collapsed = self.collapsed();
        match k.key.as_str() {
            "ArrowDown" | "ArrowUp" => {
                let delta = if k.key == "ArrowDown" { 1 } else { -1 };
                if k.ctrl && k.alt && !collapsed {
                    match self.screen().reorder(self, delta, self.selection()) {
                        Some(true) if self.palette.mode() == PaletteMode::Launcher => self.close_menus(),
                        Some(_) => {}
                        None => drop(self.step(delta, false)),
                    }
                } else if menu {
                    self.step_menu(delta);
                } else if let Some(card) = self.selected_widget().filter(|_| k.ctrl && k.shift && !k.alt) {
                    self.turn_widget(&card, delta);
                } else if collapsed {
                    if delta > 0 && self.ui.bar.0.is_some() {
                        self.run_bar_command();
                    } else if delta > 0 {
                        self.palette.force_expanded = true;
                        self.palette.selection = self.screen().landing(self);
                    } else {
                        self.enter_widgets(&k);
                    }
                } else if delta < 0 && self.selection() == 1 && !(k.bare() && !k.repeat) && !self.widget_slots().is_empty() {
                    // A held key stops at the first result: the row is entered by a press of its own.
                } else {
                    // The fields belong to the row being left.
                    self.focus_argument(None);
                    self.step(delta, false);
                }
            }
            "ArrowLeft" | "ArrowRight" => {
                let delta = if k.key == "ArrowRight" { 1 } else { -1 };
                if menu {
                    if !k.repeat && delta < 0 {
                        self.leave_submenu();
                    } else if !k.repeat {
                        self.enter_submenu(self.ui.menu_selection);
                    }
                } else if self.presentation() == Presentation::CompactBar && k.bare() && self.palette.query().is_empty() {
                    let commands = self.bar_commands();
                    self.ui.bar.step(delta, &commands);
                } else if let Some(card) = self.selected_widget().filter(|_| k.bare()) {
                    self.palette.selected_widget = self.widget_layout().adjacent(&card, delta).cloned();
                    self.palette.tokens.follow += 1;
                } else if !collapsed && k.bare() && !self.step_argument(delta < 0) {
                    self.step(delta, true);
                }
            }
            "Enter" => self.enter(&k, menu),
            // The original's ⌘Esc. Ctrl+Esc opens the Start menu, which no app may take.
            "Escape" if k.shift => {
                self.close_menus();
                self.palette.prepare(PaletteMode::Launcher);
                self.palette.force_expanded = false;
                self.palette.tokens.focus += 1;
            }
            "Escape" => self.escape(),
            "Tab" if !menu => {
                let (s, i) = (self.screen(), self.selection());
                if !self.step_argument(k.shift) && !s.tab(self, k.shift, i) {
                    self.cycle_mode();
                }
            }
            " " if !menu => {
                if let Some(field) = self.focused_choice().and(self.ui.argument.clone()) {
                    self.open_argument_options(&field);
                }
            }
            // It never closes: with nowhere to go back to it does nothing.
            "Backspace" if k.bare() && !menu => {
                let quiet = self.palette.query().is_empty() && !self.palette.editing_field;
                // A staged file goes first, one at a time.
                if quiet && self.palette.mode() == PaletteMode::Ai && self.remove_last_attachment(Surface::Quick) {
                } else if quiet && self.palette.mode() == PaletteMode::ExtensionCommand {
                    self.go_back();
                } else if quiet && !self.palette.pop(false) && self.palette.mode() != PaletteMode::Launcher {
                    self.palette.prepare(PaletteMode::Launcher);
                }
            }
            "w" | "W" if k.ctrl && !k.alt => self.hide_palette(true),
            "k" | "K" if k.ctrl && !k.alt && !k.shift => self.toggle_actions(),
            "," if k.ctrl && !k.alt => self.open_settings(None),
            "p" | "P" if k.ctrl && !k.alt && !k.shift => {
                if !collapsed {
                    if let Some(first) = self.header_buttons().first() {
                        self.press_header(first.id);
                    }
                }
            }
            "0" | "=" | "+" | "-" if k.ctrl && !k.alt && self.palette.mode() == PaletteMode::Emoji && !collapsed => {
                self.zoom_emoji(match k.key.as_str() {
                    "0" => Zoom::ActualSize,
                    "-" => Zoom::Out,
                    _ => Zoom::In,
                });
            }
            "=" | "+" | "-" if k.ctrl && !k.alt && !menu && self.resize_widget(if k.key == "-" { -1 } else { 1 }) => {}
            _ if !menu && self.extension_chord(&k) => {}
            key => {
                let Some(shortcut) = windows_keys::resolve(k.ctrl, k.alt, k.shift, key) else {
                    return;
                };
                if menu && shortcut == Shortcut::CommandDelete || shortcut.requires_expanded() && collapsed {
                    return;
                }
                self.shortcut(shortcut);
            }
        }
    }
    /// ↑ from the search field of the compact bar.
    fn enter_widgets(&mut self, k: &KeyPress) {
        let slots = self.widget_layout().visible().to_vec();
        if !Navigation::can_enter(self.palette.query(), !slots.is_empty(), k.bare(), k.repeat, self.ui.bar.0.is_some()) {
            return;
        }
        if self.presentation() == Presentation::CompactWidgets {
            let first = slots.first().map(|s| s.kind.clone());
            self.palette.selected_widget = self.palette.selected_widget.take().or(first);
        } else {
            self.palette.selected_widget = None;
            self.palette.force_expanded = true;
        }
        self.palette.selection = 0;
        self.palette.tokens.follow += 1;
    }
    pub fn shortcut(&mut self, shortcut: Shortcut) -> bool {
        let done = self.screen().perform(self, shortcut, self.selection());
        if done && shortcut.closes_menu() {
            self.close_menus();
        }
        done
    }
    fn enter(&mut self, k: &KeyPress, menu: bool) {
        if menu && !k.ctrl && !k.alt {
            return self.run_menu_item(self.ui.menu_selection);
        }
        match self.presentation() {
            Presentation::CompactBar if !k.ctrl && !k.alt => return self.run_bar_command(),
            Presentation::CompactBar => return,
            _ if !self.can_act() => return,
            _ => {}
        }
        let (s, i) = (self.screen(), self.selection());
        if k.ctrl {
            if s.hides_field(self) && s.acts_without_rows(self) {
                self.activate(i);
            } else if k.alt {
                s.tertiary(self, i);
            } else if !(k.shift && s.perform(self, Shortcut::CopyCalculation, i)) {
                s.secondary(self, i);
            }
        } else if k.alt {
            s.paste_keeping_open(self, i);
        } else if self.focused_choice() == Some(true) {
            let field = self.ui.argument.clone().unwrap_or_default();
            self.open_argument_options(&field);
        } else {
            self.activate_selection();
        }
    }
    fn activate_selection(&mut self) {
        if !self.asks_for_argument() {
            self.activate(self.selection());
        }
    }
    pub(crate) fn activate(&mut self, i: usize) {
        let s = self.screen();
        if (i < s.rows(self) || s.acts_without_rows(self)) && s.primary_enabled(self, i) {
            s.activate(self, i);
        }
    }
    fn run_bar_command(&mut self) {
        if let Some(command) = self.ui.bar.0.filter(|c| self.bar_commands().contains(c)) {
            self.run_command(command);
        }
    }
    fn header_buttons(&self) -> Vec<HeaderButton> {
        self.screen().header_buttons(self)
    }
    pub(crate) fn header_is_open(&self, id: &str) -> bool {
        matches!(self.ui.menu, Some(OpenMenu::Header(open)) if open == id)
    }
    /// A window of Windows' own is about to take the keyboard, which must not close the palette under it.
    pub(crate) fn lend_focus(&mut self) {
        self.lent = true;
    }
    pub(crate) fn take_focus_back(&mut self) {
        self.lent = false;
        self.refocus_palette();
    }
    /// A webview made anew starts its form from what was typed into the last one.
    fn restart_forms(&mut self) {
        if let Some(e) = &mut self.snippets.editor {
            e.first = e.draft.clone();
        }
        if let Some(e) = &mut self.quicklinks.editor {
            e.first = e.draft.clone();
        }
        if let Some(e) = &mut self.commands.editor {
            e.first = e.draft.clone();
        }
    }
    /// Takes the keyboard back after it was lent to another app.
    pub(crate) fn refocus_palette(&mut self) {
        if self.palette.is_visible() {
            self.cx.host.show_palette(self.frame());
            self.palette.tokens.focus += 1;
        }
    }
    pub(crate) fn open_header(&mut self, id: &'static str) {
        self.press_header(id);
    }
    fn press_header(&mut self, id: &'static str) {
        if let Some((_, light)) = self.screen().header_menu(self, id) {
            self.toggle_menu(OpenMenu::Header(id), light);
        }
    }

    // ---- Intents and view

    pub(crate) fn palette_intent(&mut self, command: &str, args: Value) -> Option<Value> {
        let index = || args["i"].as_u64().map(|i| i as usize);
        match command {
            // A new webview has nothing yet.
            "ready" => {
                self.restart_forms();
                self.ai.quick_told.forget();
                self.ai.history_told.forget();
                self.sync_quick_chat();
                self.forget_widgets_told();
                self.sync_widgets();
                self.publish_palette(true)
            }
            "query" => {
                self.palette.set_query(args["text"].as_str()?);
                self.ui.bar = Default::default();
            }
            "pasteFiles" => self.paste_files_from_launcher(),
            "menuQuery" => self.set_menu_query(args["text"].as_str()?),
            "key" => self.key(serde_json::from_value(args).ok()?),
            "activate" => {
                let i = index()?;
                self.palette.selection = i;
                if args["twice"] == true {
                    self.screen().double_click(self, i);
                } else if !self.screen().click_selects(self, i) {
                    self.activate(i);
                }
            }
            // The box alone toggles, and leaves the highlight where it is.
            "check" => {
                self.screen().secondary(self, index()?);
            }
            "refreshRates" => {
                if let Some(r) = self.screen().live_answer(self) {
                    self.refresh_rates(&r.rate_feeds, true);
                }
            }
            "actionsAt" => {
                self.close_menus();
                self.palette.selection = index()?;
                self.toggle_actions();
            }
            "drag" => {
                let i = index()?;
                self.palette.selection = i;
                if let Some(drag) = self.screen().drag(self, i) {
                    self.start_drag(drag);
                }
            }
            "widget" => self.widget_intent(&args)?,
            "widgetsSeen" => self.widgets_seen(args["on"].as_bool()?),
            "primary" => self.activate_selection(),
            "actions" => self.toggle_actions(),
            "appMenu" => self.toggle_menu(OpenMenu::App, 0),
            "header" => {
                let id = args["id"].as_str()?.to_owned();
                let id = self.header_buttons().iter().map(|b| b.id).chain(FORM_MENUS).find(|b| *b == id)?;
                self.press_header(id);
            }
            "form" => self.screen().form(self, args["field"].as_str()?, &args["value"]),
            "menuHover" => {
                let i = index()?;
                if self.menu_content()?.0.items.get(i)?.enabled {
                    self.ui.menu_selection = i;
                }
            }
            "menuRun" => self.run_menu_item(index()?),
            "menuBack" => drop(self.leave_submenu()),
            "menuClose" => self.close_menus(),
            "configure" => self.open_settings(Some("fallbacks")),
            "back" => self.go_back(),
            "bar" => {
                let command = CommandId::from_raw(args["id"].as_str()?)?;
                if self.bar_commands().contains(&command) {
                    self.run_command(command);
                }
            }
            "expand" => self.palette.force_expanded = true,
            "tab" => self.cycle_mode(),
            "update" => self.act_on_update(),
            "updateLater" => self.dismiss_update(),
            "argument" => {
                let field = args["field"].as_str()?;
                match args["value"].as_str() {
                    Some(text) => self.type_argument(field, text),
                    None if args["options"] == true => self.open_argument_options(field),
                    None => self.focus_argument(Some(field.into())),
                }
            }
            // The search field was clicked.
            "searchFocus" => self.focus_argument(None),
            // The user clicked elsewhere, so the focus is already where they want it.
            "blur" => {
                if std::mem::take(&mut self.lent) {
                    return Some(Value::Null);
                }
                if self.previews.quick.is_some() {
                    self.focus_moved();
                } else if self.dialog().is_none() && !self.holding {
                    self.hide_palette(false);
                }
            }
            _ => return None,
        }
        Some(Value::Null)
    }

    fn publish_palette(&mut self, whole: bool) {
        let s = self.screen();
        let rows = s.rows(self);
        let i = self.palette.clamped_selection(rows);
        self.palette.selection = i;
        let presentation = self.presentation();
        let collapsed = presentation != Presentation::Expanded;
        let body = s.body(self);
        let changed = self.ui.body.as_ref() != Some(&body);
        if changed {
            self.ui.body_rev += 1;
            self.ui.body = Some(body);
        }
        let detail = s.detail(self, i).filter(|_| self.palette.is_visible()).unwrap_or_default();
        let detail_changed = self.ui.detail != detail;
        if detail_changed {
            self.ui.detail_rev += 1;
            self.ui.detail = detail;
        }
        let acts = rows > 0 || s.acts_without_rows(self);
        let menu = self.menu_content().map(|(menu, _)| {
            let actions = !matches!(self.ui.menu, Some(OpenMenu::Header(_) | OpenMenu::Argument));
            MenuView {
                anchor: match self.ui.menu {
                    Some(OpenMenu::App) => "app",
                    Some(OpenMenu::Header(id)) => id,
                    Some(OpenMenu::Argument) => "argument",
                    _ => "actions",
                },
                header: menu.header.clone(),
                items: menu.items.iter().map(ItemView::from).collect(),
                selection: self.ui.menu_selection.min(menu.items.len().saturating_sub(1)),
                placeholder: if actions { tr!("Search for actions…") } else { tr!("Search…") },
                query: self.palette.menu_query.clone(),
                depth: self.ui.submenus.len(),
                token: self.ui.menu_token,
            }
        });
        let bar = self.bar_commands();
        let hint = !collapsed
            && TabAction::resolve(
                self.palette.mode(),
                self.defaults.bool(Key::AiEnabled) && self.offers(CommandId::QuickAI),
                false,
            ) == TabAction::Ask;
        let strip = self.strip_view();
        let mut view = PaletteView {
            rev: self.ui.rev,
            mode: self.palette.mode(),
            symbol: self.palette.mode().symbol(),
            placeholder: s.placeholder(self),
            query: self.palette.query().into(),
            tokens: self.palette.tokens,
            visible: self.palette.is_visible(),
            presentation,
            selection: i,
            rows,
            can_go_back: self.palette.can_go_back(),
            back_help: if self.palette.can_go_back() {
                tr!("Esc to go back or Shift Esc to go to root search")
            } else {
                tr!("Esc to close or Shift Esc to go to root search")
            },
            click_selects: s.click_selects(self, i),
            dimmed: self.dialog().is_some(),
            hides_field: !collapsed && s.hides_field(self),
            quick_ai_hint: hint && strip.is_none(),
            strip,
            header: if collapsed { vec![] } else { self.header_buttons() },
            primary: s.primary(self, i).filter(|_| acts && !collapsed).map(|title| Primary {
                title,
                caps: if s.hides_field(self) && s.acts_without_rows(self) {
                    vec!["Ctrl".into(), "↵".into()]
                } else {
                    vec!["↵".into()]
                },
                enabled: s.primary_enabled(self, i),
                destructive: s.primary_destructive(self, i),
            }),
            actions: !collapsed && acts && s.has_actions(self, i),
            menu,
            bar_selection: self.ui.bar.0.and_then(|c| bar.iter().position(|b| *b == c)),
            bar: bar
                .iter()
                .map(|c| BarCommand { id: c.raw().into(), title: l10n::name(c.name()), symbol: c.symbol().into() })
                .collect(),
            update: self.updates.pill(),
            widget: self.selected_widget().map(|w| w.raw()),
            draggable: self.defaults.bool(Key::PaletteDraggable),
            body_rev: self.ui.body_rev,
            body: None,
            detail_rev: self.ui.detail_rev,
            detail: None,
        };
        if !whole && self.ui.sent.as_ref() == Some(&view) {
            return;
        }
        self.ui.rev += 1;
        view.rev = self.ui.rev;
        self.ui.sent = Some(view.clone());
        if whole || changed {
            view.body = self.ui.body.clone();
        }
        if whole || detail_changed {
            view.detail = Some(self.ui.detail.clone());
        }
        self.cx.host.emit("palette", "palette", json!(view));
    }
}
