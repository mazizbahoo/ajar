//! The palette's state machine: which screen is up, what lies behind it, and what each key means.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

macro_rules! modes {
    ($($id:ident = $raw:literal, $symbol:literal, $placeholder:literal;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
        pub enum PaletteMode { #[default] $(#[serde(rename = $raw)] $id),* }
        impl PaletteMode {
            pub const ALL: &'static [Self] = &[$(Self::$id),*];
            pub fn raw(self) -> &'static str { match self { $(Self::$id => $raw),* } }
            pub fn symbol(self) -> &'static str { match self { $(Self::$id => $symbol),* } }
            pub fn placeholder(self) -> String { crate::l10n::tr(match self { $(Self::$id => $placeholder),* }) }
        }
    };
}

modes! {
    Launcher = "launcher", "magnifyingglass", "Search for apps and commands…";
    Clipboard = "clipboard", "doc.on.doc", "Type to filter entries…";
    Ai = "ai", "sparkles", "Ask anything…";
    AiHistory = "aiHistory", "clock.arrow.circlepath", "Search chats…";
    CalculatorHistory = "calculatorHistory", "plus.forwardslash.minus", "Do math, convert units, or search your past calculations…";
    Emoji = "emoji", "face.smiling", "Search emoji and symbols…";
    FileSearch = "fileSearch", "doc.text.magnifyingglass", "Search files and folders…";
    MenuSearch = "menuSearch", "menubar.rectangle", "Search menu bar items…";
    SwitchWindows = "switchWindows", "macwindow.on.rectangle", "Search open windows…";
    Rooms = "rooms", "door.left.hand.open", "Search rooms, or name a new one…";
    RoomWindows = "roomWindows", "macwindow.badge.plus", "Search windows, or type an app to add…";
    Schedule = "schedule", "calendar", "Search your schedule…";
    EventEditor = "eventEditor", "calendar.badge.plus", "Event editor";
    CustomCommandEditor = "customCommandEditor", "terminal", "Command editor";
    CustomCommands = "customCommands", "terminal", "Search custom commands…";
    MeetingDetails = "meetingDetails", "calendar", "Meeting details";
    FlightDetails = "flightDetails", "airplane", "Flight Tracker";
    Uninstall = "uninstall", "trash", "Filter files and folders by name…";
    Quicklinks = "quicklinks", "link", "Search quicklinks…";
    QuicklinkEditor = "quicklinkEditor", "link", "Quicklink editor";
    Snippets = "snippets", "curlybraces", "Search snippets…";
    SnippetEditor = "snippetEditor", "curlybraces", "Snippet editor";
    Dictionary = "dictionary", "book.closed", "Look up a word…";
    ExtensionCommand = "extensionCommand", "puzzlepiece.extension", "Search…";
}

impl PaletteMode {
    pub fn is_native_editor(self) -> bool {
        matches!(self, Self::SnippetEditor | Self::QuicklinkEditor | Self::EventEditor | Self::CustomCommandEditor)
    }
}

/// A screen to return to, held with enough state that going back looks like never having left.
#[derive(Debug, Clone, PartialEq)]
struct Frame {
    mode: PaletteMode,
    query: String,
    selection: usize,
    launcher_row: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArgumentDraft {
    pub entry_id: String,
    pub values: BTreeMap<String, String>,
    pub launch_context: Option<String>,
}

/// Counters the interface compares to know what happened; each moves on its own occasion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    /// A fresh screen, so its field takes the keyboard.
    pub focus: u64,
    /// A screen opened fresh, so its list lands at the top again.
    pub reset: u64,
    /// The highlight must be scrolled back into view.
    pub follow: u64,
    /// The core rewrote the query, so the field takes it with the caret at the end.
    pub rewrite: u64,
    /// The field takes its whole text, so typing starts over what was kept.
    pub select: u64,
}

#[derive(Debug, Clone, Default)]
pub struct PaletteState {
    mode: PaletteMode,
    back: Vec<Frame>,
    query: String,
    pub query_generation: u64,
    pub launching_entry: Option<String>,
    restored: Option<(usize, Option<String>)>,
    pub selection: usize,
    pub selected_widget: Option<crate::widgets::Widget>,
    /// The filter a screen's header menu holds, by its raw value; empty means all.
    filter: String,
    /// The emoji grid's columns after a zoom, for as long as that screen stays open.
    pub columns: Option<usize>,
    pub grid_columns: Option<usize>,
    visible: bool,
    popped_to_root: bool,
    pub tokens: Tokens,
    pub force_expanded: bool,
    /// Values typed into a row's inline argument fields, keyed by `(entry, name)`.
    pub arguments: BTreeMap<(String, String), String>,
    pub draft: Option<ArgumentDraft>,
    pub pending_argument_entry: Option<String>,
    pub argument_entry: Option<String>,
    pub shows_extension_form: bool,
    pub editing_field: bool,
    pub menu_open: bool,
    pub menu_query: String,
}

impl PaletteState {
    pub fn mode(&self) -> PaletteMode {
        self.mode
    }
    pub fn set_mode(&mut self, mode: PaletteMode) {
        self.restored = None;
        if self.mode != mode {
            self.mode = mode;
            self.clear_draft();
        }
    }
    pub fn query(&self) -> &str {
        &self.query
    }
    pub fn set_query(&mut self, query: impl Into<String>) {
        let query = query.into();
        self.restored = None;
        if self.query != query {
            self.query = query;
            self.query_generation += 1;
            self.clear_draft();
        }
    }
    /// An action rewrote the query, so the field lands with the caret after it.
    pub fn rewrite_query(&mut self, query: impl Into<String>) {
        self.set_query(query);
        self.tokens.rewrite += 1;
    }
    pub fn filter(&self) -> &str {
        &self.filter
    }
    pub fn set_filter(&mut self, filter: impl Into<String>) {
        let filter = filter.into();
        if self.filter != filter {
            self.filter = filter;
            self.restored = None;
        }
    }
    pub fn restored_selection(&self) -> Option<usize> {
        self.restored.as_ref().map(|r| r.0)
    }
    /// The launcher re-sorts after a launch, so its restored row is found by id, not by place.
    pub fn restored_launcher_selection<'a>(&self, mut ids: impl Iterator<Item = &'a str>) -> Option<usize> {
        let (index, row) = self.restored.as_ref()?;
        match row {
            Some(id) => ids.position(|x| x == id),
            None => Some(*index),
        }
    }
    pub fn preserve_selection(&mut self) {
        self.restored = Some((self.selection, None));
    }
    pub fn is_visible(&self) -> bool {
        self.visible
    }
    pub fn is_popped_to_root(&self) -> bool {
        self.popped_to_root
    }
    pub fn note_visible(&mut self, visible: bool) {
        self.visible = visible;
        if visible {
            self.popped_to_root = false;
        } else {
            self.clear_draft();
        }
    }
    pub fn shows_form(&self) -> bool {
        self.mode.is_native_editor() || (self.mode == PaletteMode::ExtensionCommand && self.shows_extension_form)
    }
    pub fn draft_for(&self, entry: &str) -> Option<&ArgumentDraft> {
        self.draft.as_ref().filter(|d| d.entry_id == entry)
    }
    pub fn clear_draft(&mut self) {
        let Some(draft) = self.draft.take() else { return };
        if self.argument_entry.as_ref() == Some(&draft.entry_id) {
            self.argument_entry = None;
            self.pending_argument_entry = None;
        }
    }
    /// Here, or somewhere behind it.
    pub fn holds(&self, mode: PaletteMode) -> bool {
        self.mode == mode || self.back.iter().any(|f| f.mode == mode)
    }
    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }
    pub fn clamped_selection(&self, rows: usize) -> usize {
        self.selection.min(rows.saturating_sub(1))
    }

    /// A summon: the screen is a root with nothing behind it.
    pub fn prepare(&mut self, mode: PaletteMode) {
        self.popped_to_root = !self.visible && mode == PaletteMode::Launcher;
        self.selected_widget = None;
        self.back.clear();
        self.replace(mode);
    }
    pub fn return_to_launcher(&mut self, clear_query: bool) {
        let original = self.back.iter().rev().find(|f| f.mode == PaletteMode::Launcher).map(|f| f.query.clone());
        self.prepare(PaletteMode::Launcher);
        if let Some(q) = original.filter(|q| !clear_query && !q.is_empty()) {
            self.rewrite_query(q);
        }
    }
    /// A disabled screen can also be underneath a second command opened by shortcut.
    pub fn remove_screen(&mut self, mode: PaletteMode) {
        if self.mode == mode {
            self.prepare(PaletteMode::Launcher);
        } else {
            self.back.retain(|f| f.mode != mode);
        }
    }
    /// Swaps the screen in place, leaving whatever it was opened over still behind it.
    pub fn replace(&mut self, mode: PaletteMode) {
        self.open(mode);
        self.tokens.reset += 1;
    }
    pub fn push(&mut self, mode: PaletteMode) {
        if !self.mode.is_native_editor() {
            let launcher_row = if self.mode == PaletteMode::Launcher { self.launching_entry.clone() } else { None };
            self.back.push(self.frame(launcher_row));
        }
        self.replace(mode);
    }
    pub fn pop(&mut self, preserving_selection: bool) -> bool {
        let Some(frame) = self.back.pop() else { return false };
        self.open(frame.mode);
        self.set_query(frame.query);
        self.selection = frame.selection;
        if preserving_selection || frame.mode == PaletteMode::Launcher {
            self.restored = Some((frame.selection, frame.launcher_row));
        }
        // Not `reset`: landing the list again would throw away the selection restored here.
        self.tokens.follow += 1;
        self.tokens.rewrite += 1;
        true
    }
    /// Tab's step deeper into the ring: the screen crossed from is the step back, query and all.
    pub fn push_carrying_query(&mut self, mode: PaletteMode) {
        self.back.push(self.frame(None));
        self.set_mode(mode);
    }
    pub fn reset_navigation(&mut self) {
        self.back.clear();
    }
    /// The search field is one line, so pasted line breaks become spaces.
    pub fn collapse_line_breaks(&mut self) -> bool {
        let is_break = |c: char| matches!(c, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if !self.query.contains(is_break) {
            return false;
        }
        let one_line = self.query.split(is_break).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
        self.set_query(one_line);
        true
    }

    fn frame(&self, launcher_row: Option<String>) -> Frame {
        Frame { mode: self.mode, query: self.query.clone(), selection: self.selection, launcher_row }
    }
    fn open(&mut self, mode: PaletteMode) {
        self.set_mode(mode);
        self.set_query("");
        self.selection = 0;
        self.editing_field = false;
        self.arguments.clear();
        self.draft = None;
        self.pending_argument_entry = None;
        self.argument_entry = None;
        self.filter.clear();
        self.columns = None;
        self.grid_columns = None;
        self.force_expanded = false;
        self.menu_open = false;
        self.menu_query.clear();
        self.tokens.focus += 1;
        self.tokens.rewrite += 1;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeBehavior {
    NavigateBackOrClose,
    CloseAndPopToRoot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeAction {
    ClearMenuQuery,
    CloseMenu,
    LeaveArgumentField,
    CollapsePalette,
    ClearQuery,
    GoBack,
    HidePalette,
}

#[derive(Debug, Clone, Copy)]
pub struct EscapePress<'a> {
    pub menu_open: bool,
    pub menu_query: &'a str,
    pub argument_focused: bool,
    pub query: &'a str,
    pub can_go_back: bool,
    pub behavior: EscapeBehavior,
    pub compact_root_expanded: bool,
}

impl EscapeAction {
    /// One press undoes the innermost step the user can still see.
    pub fn resolve(p: EscapePress) -> Self {
        if p.menu_open {
            return if p.menu_query.is_empty() { Self::CloseMenu } else { Self::ClearMenuQuery };
        }
        if p.argument_focused {
            Self::LeaveArgumentField
        } else if p.compact_root_expanded {
            Self::CollapsePalette
        } else if !p.query.is_empty() {
            Self::ClearQuery
        } else if p.can_go_back && p.behavior == EscapeBehavior::NavigateBackOrClose {
            Self::GoBack
        } else {
            Self::HidePalette
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabAction {
    /// One search narrows both lists, so the text travels.
    CarryQuery(PaletteMode),
    FreshScreen(PaletteMode),
    /// The launcher's text is the question itself.
    Ask,
}

impl TabAction {
    pub fn resolve(mode: PaletteMode, ai: bool, clipboard: bool) -> Self {
        use PaletteMode::{Ai, Clipboard, Launcher};
        match mode {
            Launcher if ai => Self::Ask,
            Launcher if clipboard => Self::CarryQuery(Clipboard),
            Ai if clipboard => Self::FreshScreen(Clipboard),
            _ => Self::CarryQuery(Launcher),
        }
    }
}

/// Whether Ctrl P has a header menu to open on this screen.
pub fn has_header_filter(collapsed: bool, mode: PaletteMode, extension_filter: bool) -> bool {
    use PaletteMode::*;
    !collapsed
        && match mode {
            Clipboard | FileSearch | Emoji | Dictionary | Ai => true,
            ExtensionCommand => extension_filter,
            _ => false,
        }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Presentation {
    CompactBar,
    CompactWidgets,
    Expanded,
}

impl Presentation {
    pub fn resolve(compact: bool, mode: PaletteMode, expanded: bool, query: &str, widgets: bool) -> Self {
        if !compact || mode != PaletteMode::Launcher || expanded {
            return Self::Expanded;
        }
        match (query.trim().is_empty(), query.is_empty(), widgets) {
            (false, ..) => Self::Expanded,
            (true, true, true) => Self::CompactWidgets,
            (true, false, true) => Self::Expanded,
            _ => Self::CompactBar,
        }
    }
}

/// The modifiers as the original reads them. On Windows the roles map to Ctrl, Ctrl+Alt and so on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mods {
    pub command: bool,
    pub shift: bool,
    pub option: bool,
    pub control: bool,
}

/// A chord aimed at the selected row. The palette recognises it; the screen decides what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shortcut {
    CommandDelete,
    Delete,
    DeleteAll,
    CopyFile,
    CopyName,
    CopyPath,
    CopyText,
    CopyCalculation,
    PasteFile,
    QuickLook,
    OpenInApp,
    ShowDetails,
    ToggleFavorite,
    HideFromSearch,
    Quit,
    ForceQuit,
    MinimizeWindow,
    HideApp,
    Restart,
    NewItem,
    Edit,
    Duplicate,
    ShowInFinder,
    /// Only where a menu names them: the original prints these two chords and answers to neither.
    RevealItem,
    ItemInfo,
    Settings,
    ContinueInChat,
    Pin,
    FavoriteSlot(usize),
}

impl Shortcut {
    pub fn resolve(m: Mods, is_delete: bool, key: Option<char>) -> Option<Self> {
        let Mods { command, shift, option, control } = m;
        if is_delete {
            return command.then_some(Self::CommandDelete);
        }
        let key = key?;
        Some(match key {
            'c' if command && shift => Self::CopyFile,
            'c' if command && option => Self::CopyName,
            'c' if command && control => Self::CopyPath,
            'v' if command && shift => Self::PasteFile,
            't' if command && shift => Self::CopyText,
            'y' if command => Self::QuickLook,
            'o' if command && !shift => Self::OpenInApp,
            'i' if command && !shift => Self::ShowDetails,
            'x' if control => if shift { Self::DeleteAll } else { Self::Delete },
            'f' if command => if shift { Self::ToggleFavorite } else { Self::ShowInFinder },
            'h' if command && shift => Self::HideFromSearch,
            'q' if control && shift => if option { Self::ForceQuit } else { Self::Quit },
            'm' if control && shift => Self::MinimizeWindow,
            'h' if control && shift => Self::HideApp,
            'r' if command => Self::Restart,
            'n' if command && !shift => Self::NewItem,
            'e' if command && !shift && !option && !control => Self::Edit,
            'd' if command && !shift => Self::Duplicate,
            ',' if command && option => Self::Settings,
            'j' if command => Self::ContinueInChat,
            _ => return None,
        })
    }

    /// The compact bar shows no selection, so a chord aimed at a row waits for the list.
    pub fn requires_expanded(self) -> bool {
        use Shortcut::*;
        !matches!(
            self,
            CommandDelete | Delete | DeleteAll | Pin | FavoriteSlot(_) | ContinueInChat | NewItem | Settings | CopyCalculation
        )
    }
    pub fn closes_menu(self) -> bool {
        use Shortcut::*;
        !matches!(
            self,
            CommandDelete | PasteFile | Quit | ForceQuit | HideApp | Restart | Pin | FavoriteSlot(_) | ContinueInChat
        )
    }
}

/// Which of the bar's commands the arrows stand on; none is the search field itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompactBarSelection<T>(pub Option<T>);
impl<T> Default for CompactBarSelection<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<T: Copy + PartialEq> CompactBarSelection<T> {
    pub fn step(&mut self, by: isize, commands: &[T]) {
        let at = self.0.and_then(|c| commands.iter().position(|x| *x == c)).map_or(0, |i| i as isize + 1);
        let next = (at + by).clamp(0, commands.len() as isize);
        self.0 = if next == 0 { None } else { Some(commands[next as usize - 1]) };
    }
    pub fn reconcile(&mut self, commands: &[T]) {
        self.0 = self.0.filter(|c| commands.contains(c));
    }
}

/// Where the palette goes. Every screen fact is injected; y grows downward, as Windows has it.
pub mod placement {
    #[derive(Debug, Clone, Copy, PartialEq, Default)]
    pub struct Point {
        pub x: f64,
        pub y: f64,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Default)]
    pub struct Rect {
        pub x: f64,
        pub y: f64,
        pub w: f64,
        pub h: f64,
    }
    impl Rect {
        pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
            Self { x, y, w, h }
        }
        pub fn max_x(&self) -> f64 {
            self.x + self.w
        }
        pub fn max_y(&self) -> f64 {
            self.y + self.h
        }
        pub fn mid_x(&self) -> f64 {
            self.x + self.w / 2.0
        }
        pub fn mid_y(&self) -> f64 {
            self.y + self.h / 2.0
        }
    }

    pub const MAX_SNAP_ENTRY_SPEED: f64 = 600.0;

    /// The untouched placement: centred, top edge a fraction of the way down, growing downward.
    pub fn home(work: Rect, width: f64, top_fraction: f64) -> Point {
        Point { x: work.mid_x() - width / 2.0, y: work.y + work.h * top_fraction }
    }
    /// Kept against its display: right of its left edge, down from its top.
    pub fn offset(at: Point, work: Rect) -> Point {
        Point { x: at.x - work.x, y: at.y - work.y }
    }
    pub fn at_offset(offset: Point, work: Rect) -> Point {
        Point { x: work.x + offset.x, y: work.y + offset.y }
    }
    pub fn expanded_center_y(work: Rect, height: f64) -> f64 {
        work.mid_y() - height / 2.0
    }
    /// None once the display shows too little of the compact bar to grab it back.
    pub fn restored(at: Point, bar: (f64, f64), work: Rect, minimum: f64) -> Option<Point> {
        let w = work.max_x().min(at.x + bar.0) - work.x.max(at.x);
        let h = work.max_y().min(at.y + bar.1) - work.y.max(at.y);
        (w >= minimum && h >= minimum).then_some(at)
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum HeightSnap {
        Home,
        ExpandedCenter,
    }
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct Snap {
        pub at: Point,
        pub centered: bool,
        pub height: Option<HeightSnap>,
    }

    /// Height detents exist only on the invisible vertical centre line.
    pub fn snapped(at: Point, home: Point, expanded_y: f64, within: f64, previous: Option<Snap>, speed: f64) -> Snap {
        let was = previous.is_some_and(|p| p.centered);
        let entry = speed <= MAX_SNAP_ENTRY_SPEED;
        if (at.x - home.x).abs() > within * if was { 2.0 } else { 1.0 } || !(was || entry) {
            return Snap { at, centered: false, height: None };
        }
        let (dh, de) = ((at.y - home.y).abs(), (at.y - expanded_y).abs());
        let candidate = if dh <= within && dh <= de {
            Some(HeightSnap::Home)
        } else if de <= within {
            Some(HeightSnap::ExpandedCenter)
        } else {
            None
        };
        let height = candidate.filter(|_| entry || candidate == previous.and_then(|p| p.height));
        let y = match height {
            Some(HeightSnap::Home) => home.y,
            Some(HeightSnap::ExpandedCenter) => expanded_y,
            None => at.y,
        };
        Snap { at: Point { x: home.x, y }, centered: true, height }
    }

    pub const SNAP_DISTANCE: f64 = 8.0;
    /// Both guides light up when both alignments happen within this much vertical travel.
    const COMBINED_FLASH: f64 = 6.0;

    /// Which guides light up for a moment.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Flash {
        Vertical,
        Horizontal,
        Both,
    }
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct Move {
        pub snap: Snap,
        pub flash: Option<Flash>,
    }

    /// One drag of the panel, from the press that became one to its drop.
    pub struct Drag {
        pub home: Point,
        work: Rect,
        expanded_height: f64,
        snap: Snap,
        vertical_entry: Option<f64>,
        last: Point,
    }
    impl Drag {
        /// Resting on an alignment counts as being there; being near one does not hold a fast drag.
        pub fn begin(at: Point, home: Point, work: Rect, expanded_height: f64, pixel: f64) -> Self {
            let near = snapped(at, home, expanded_center_y(work, expanded_height), SNAP_DISTANCE, None, 0.0);
            let snap = Snap {
                at,
                centered: near.centered && (near.at.x - at.x).abs() <= pixel,
                height: near.height.filter(|_| (near.at.y - at.y).abs() <= pixel),
            };
            Self { home, work, expanded_height, snap, vertical_entry: None, last: at }
        }
        /// The panel came onto another display, which has its own alignments.
        pub fn cross(&mut self, home: Point, work: Rect) {
            (self.home, self.work, self.vertical_entry) = (home, work, None);
            self.snap = Snap { at: self.snap.at, centered: false, height: None };
        }
        pub fn track(&mut self, to: Point, seconds: f64) -> Move {
            let speed = (to.x - self.last.x).hypot(to.y - self.last.y) / seconds.max(0.001);
            self.last = to;
            let center = expanded_center_y(self.work, self.expanded_height);
            let snap = snapped(to, self.home, center, SNAP_DISTANCE, Some(self.snap), speed);
            let on_line = snap.centered && !self.snap.centered;
            let at_home = snap.height == Some(HeightSnap::Home) && self.snap.height != snap.height;
            if on_line {
                self.vertical_entry = Some(to.y);
            }
            self.vertical_entry = self.vertical_entry.filter(|y| snap.centered && (to.y - y).abs() <= COMBINED_FLASH);
            let flash = match (at_home, on_line) {
                (true, _) if self.vertical_entry.take().is_some() => Some(Flash::Both),
                (true, _) => Some(Flash::Horizontal),
                (_, true) => Some(Flash::Vertical),
                _ => None,
            };
            self.snap = snap;
            Move { snap, flash }
        }
    }

    /// The dotted lines around the panel's home. They stand just outside its frame.
    pub mod guides {
        use super::{Point, Rect};
        pub const DASH: f64 = 8.0;
        pub const GAP: f64 = 12.0;
        pub const WIDTH: f64 = 2.0;
        const FADE_AFTER: f64 = 36.0;
        const FADE_OVER: f64 = 180.0;

        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Line {
            /// The strip it fills, across the whole display.
            pub strip: Rect,
            pub vertical: bool,
            pub dash: f64,
            /// Where its first dash starts, before the strip's own start.
            pub start: f64,
        }
        impl Line {
            /// The filled runs along the strip, from its start.
            pub fn dashes(&self) -> impl Iterator<Item = (f64, f64)> {
                let (length, dash, start) = (if self.vertical { self.strip.h } else { self.strip.w }, self.dash, self.start);
                (0..)
                    .map(move |i| start + i as f64 * (dash + GAP))
                    .take_while(move |a| *a < length)
                    .map(move |a| (a.max(0.0), (a + dash).min(length)))
                    .filter(|(a, b)| b > a)
            }
        }

        /// Left, right and top. A gap is centred on every crossing.
        pub fn lines(home: Point, width: f64, display: Rect) -> [Line; 3] {
            let corner = Point { x: home.x - WIDTH, y: home.y - WIDTH / 2.0 };
            let outer = width + 2.0 * WIDTH;
            let line = |strip: Rect, vertical: bool, dash: f64, crossing: f64| {
                let start = (crossing + GAP / 2.0).rem_euclid(dash + GAP) - (dash + GAP);
                Line { strip, vertical, dash, start }
            };
            let upright = |x: f64| line(Rect::new(x - WIDTH / 2.0, display.y, WIDTH, display.h), true, DASH, corner.y - display.y);
            let cycles = (outer / (DASH + GAP)).round().max(1.0);
            let level = Rect::new(display.x, corner.y - WIDTH / 2.0, display.w, WIDTH);
            [upright(corner.x), upright(corner.x + outer), line(level, false, outer / cycles - GAP, corner.x - display.x)]
        }

        /// How clearly the vertical and the horizontal guides show while the panel is at `at`.
        pub fn opacity(at: Point, home: Point) -> (f64, f64) {
            let seen = |d: f64| (1.0 - (d.abs() - FADE_AFTER).max(0.0) / FADE_OVER).max(0.0);
            let (x, y) = (seen(at.x - home.x), seen(at.y - home.y));
            (x, x.min(y))
        }
    }
}

/// How each role is struck on a Windows keyboard, and how the interface spells it.
///
/// ⌘ is Ctrl and ⌥ is Alt. ⌃ keeps Ctrl where nothing else uses the chord, otherwise it moves; every
/// move is listed in `docs/shortcuts.md`.
pub mod windows_keys {
    use super::Shortcut;

    pub struct Chord {
        pub ctrl: bool,
        pub alt: bool,
        pub shift: bool,
        /// Lowercase letter, punctuation, or a DOM key name such as `Delete`.
        pub key: &'static str,
        pub shortcut: Shortcut,
    }
    const fn c(alt: bool, shift: bool, key: &'static str, shortcut: Shortcut) -> Chord {
        Chord { ctrl: true, alt, shift, key, shortcut }
    }
    use Shortcut::*;
    pub const CHORDS: &[Chord] = &[
        c(false, false, "Backspace", CommandDelete),
        c(false, false, "Delete", CommandDelete),
        c(true, false, "x", Delete),
        c(true, true, "x", DeleteAll),
        c(false, true, "c", CopyFile),
        c(true, false, "c", CopyName),
        c(true, true, "c", CopyPath),
        c(false, true, "v", PasteFile),
        c(false, true, "t", CopyText),
        c(false, false, "y", QuickLook),
        c(false, false, "o", OpenInApp),
        c(false, false, "i", ShowDetails),
        c(false, true, "o", RevealItem),
        c(false, true, "i", ItemInfo),
        c(false, true, "f", ToggleFavorite),
        c(false, false, "f", ShowInFinder),
        c(false, true, "h", HideFromSearch),
        c(false, true, "q", Quit),
        c(true, true, "q", ForceQuit),
        c(false, true, "m", MinimizeWindow),
        c(true, false, "h", HideApp),
        c(false, false, "r", Restart),
        c(false, false, "n", NewItem),
        c(false, false, "e", Edit),
        c(false, false, "d", Duplicate),
        c(true, false, ",", Settings),
        c(false, false, "j", ContinueInChat),
        c(false, false, ".", Pin),
    ];

    pub fn resolve(ctrl: bool, alt: bool, shift: bool, key: &str) -> Option<Shortcut> {
        if ctrl && !alt && !shift {
            if let Some(i) = "1234567890".find(key).filter(|_| key.len() == 1) {
                return Some(FavoriteSlot(i));
            }
        }
        let lower = key.to_lowercase();
        CHORDS
            .iter()
            .find(|c| c.ctrl == ctrl && c.alt == alt && c.shift == shift && c.key.to_lowercase() == lower)
            .map(|c| c.shortcut)
    }

    pub fn caps(shortcut: Shortcut) -> Vec<String> {
        if let FavoriteSlot(i) = shortcut {
            return vec!["Ctrl".into(), "1234567890".chars().nth(i).unwrap_or('?').to_string()];
        }
        if shortcut == CopyCalculation {
            return ["Ctrl", "Shift", "↵"].map(String::from).into();
        }
        CHORDS.iter().find(|c| c.shortcut == shortcut).map_or(vec![], |c| {
            let mut out = vec!["Ctrl".to_owned()];
            if c.alt {
                out.push("Alt".into());
            }
            if c.shift {
                out.push("Shift".into());
            }
            out.push(if c.key.len() == 1 { c.key.to_uppercase() } else { "Backspace".into() });
            out
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn no_two_roles_share_a_chord() {
            for (i, a) in CHORDS.iter().enumerate() {
                for b in &CHORDS[i + 1..] {
                    assert!(
                        (a.ctrl, a.alt, a.shift, a.key) != (b.ctrl, b.alt, b.shift, b.key),
                        "{:?} and {:?}",
                        a.shortcut,
                        b.shortcut
                    );
                }
            }
            assert_eq!(resolve(true, false, false, "0"), Some(FavoriteSlot(9)));
            assert_eq!(resolve(true, false, true, "F"), Some(ToggleFavorite));
            assert_eq!(resolve(true, false, false, "x"), None, "Ctrl X stays Cut");
            assert_eq!(resolve(true, false, false, ""), None);
            assert_eq!(caps(ForceQuit), ["Ctrl", "Alt", "Shift", "Q"]);
        }
    }
}
