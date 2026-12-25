//! The built-in commands, with the original's ids, symbols, tints and owning panes.

use crate::launcher::tint::IconTint;
use crate::settings::SettingsTab;

macro_rules! commands {
    ($($id:ident = $raw:literal, $name:expr, $symbol:literal, $tint:ident, $owner:expr;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum CommandId { $($id),* }

        impl CommandId {
            pub const ALL: &'static [CommandId] = &[$(Self::$id),*];
            pub fn raw(self) -> &'static str { match self { $(Self::$id => $raw),* } }
            pub fn from_raw(raw: &str) -> Option<Self> { match raw { $($raw => Some(Self::$id),)* _ => None } }
            /// The English name; surfaces translate it.
            pub fn name(self) -> &'static str { match self { $(Self::$id => $name),* } }
            pub fn symbol(self) -> &'static str { match self { $(Self::$id => $symbol),* } }
            pub fn tint(self) -> IconTint { match self { $(Self::$id => IconTint::$tint),* } }
            /// The pane that lists this command's controls; `None` leaves it to Settings › Commands.
            pub fn owner(self) -> Option<SettingsTab> { match self { $(Self::$id => $owner),* } }
        }
    };
}

commands! {
    QuickAI = "command:ai-chat", "Quick AI", "sparkles", Purple, Some(SettingsTab::Ai);
    AiChat = "command:ai-chat-window", "AI Chat", "bubble.left.and.bubble.right.fill", Purple, Some(SettingsTab::Ai);
    FixGrammar = "command:fix-grammar", "Fix Grammar", "textformat", Indigo, Some(SettingsTab::QuickActions);
    Rewrite = "command:rewrite", "Rewrite", "wand.and.sparkles", Indigo, Some(SettingsTab::QuickActions);
    Translate = "command:translate", "Translate", "translate", Indigo, Some(SettingsTab::QuickActions);
    Summarize = "command:summarize", "Summarize", "text.line.3.summary", Indigo, Some(SettingsTab::QuickActions);
    CalculatorHistory = "command:calculator-history", "Calculator History", "plus.forwardslash.minus", Green, None;
    ClipboardHistory = "command:clipboard-history", "Clipboard History", "list.clipboard.fill", Indigo, Some(SettingsTab::Clipboard);
    PasteSequentially = "command:paste-sequentially", "Paste Sequentially", "arrow.right.doc.on.clipboard", Indigo, Some(SettingsTab::Clipboard);
    SearchEmoji = "command:search-emoji", "Search Emoji & Symbols", "face.smiling.inverse", Orange, Some(SettingsTab::Emoji);
    SearchFiles = "command:search-files", "Search Files", "doc.text.magnifyingglass", Blue, Some(SettingsTab::FileSearch);
    SearchMenuItems = "command:search-menu-items", "Search Menu Bar Items", "menubar.rectangle", Graphite, Some(SettingsTab::Navigation);
    SwitchWindows = "command:switch-windows", "Switch Windows", "macwindow.on.rectangle", Graphite, Some(SettingsTab::Navigation);
    SwitchWindowsBackwards = "command:switch-windows-backwards", "Switch Windows Backwards", "macwindow.on.rectangle", Graphite, Some(SettingsTab::Navigation);
    OpenCamera = "command:open-camera", "Open Camera", "camera.fill", Gray, None;
    OpenInBrowser = "command:open-in-browser", "Open in Browser", "globe", Blue, None;
    RunShellCommand = "command:run-shell-command", "Run Shell Command", "terminal.fill", Graphite, None;
    CreateCustomCommand = "command:create-custom-command", "Create Custom Command", "terminal.fill", Graphite, Some(SettingsTab::Commands);
    SearchCustomCommands = "command:search-custom-commands", "Search Custom Commands", "terminal.fill", Graphite, Some(SettingsTab::Commands);
    Define = "command:define", "Define Word", "book.closed.fill", Brown, None;
    JoinNextMeeting = "command:join-next-meeting", "Join Next Meeting", "video.fill", Red, Some(SettingsTab::Calendar);
    MySchedule = "command:my-schedule", "My Schedule", "calendar", Red, Some(SettingsTab::Calendar);
    CreateEvent = "command:create-event", "Create Event", "calendar.badge.plus", Red, Some(SettingsTab::Calendar);
    CopyMeetingLink = "command:copy-meeting-link", "Copy Meeting Link", "link", Red, Some(SettingsTab::Calendar);
    OpenInCalendar = "command:open-in-calendar", "Open in Calendar", "calendar.badge.clock", Red, Some(SettingsTab::Calendar);
    ShowNotes = "command:show-notes", "Show Notes", "text.page.fill", Yellow, Some(SettingsTab::Notes);
    CreateNote = "command:create-note", "Create Note", "note.text.badge.plus", Yellow, Some(SettingsTab::Notes);
    SearchNotes = "command:search-notes", "Search Notes", "text.magnifyingglass", Yellow, Some(SettingsTab::Notes);
    CreateWindowLayout = "command:create-window-layout", "Create Window Layout", "plus.rectangle.on.rectangle.fill", Mint, Some(SettingsTab::WindowManagement);
    CaptureWindowLayout = "command:capture-window-layout", "Create Layout from Current Windows", "macwindow.badge.plus", Mint, Some(SettingsTab::WindowManagement);
    SwitchRoom = "command:switch-room", "Switch Room", "door.left.hand.open", Mint, Some(SettingsTab::WindowManagement);
    CreateRoom = "command:create-room", "Create Room", "rectangle.stack.fill.badge.plus", Mint, Some(SettingsTab::WindowManagement);
    SwitchToPreviousRoom = "command:switch-to-previous-room", "Switch to Previous Room", "arrowshape.turn.up.backward.fill", Mint, Some(SettingsTab::WindowManagement);
    TidyCurrentRoom = "command:tidy-current-room", "Tidy Current Room", "rectangle.grid.2x2.fill", Mint, Some(SettingsTab::WindowManagement);
    CreateQuicklink = "command:create-quicklink", "Create Quicklink", "link.badge.plus", Blue, Some(SettingsTab::Quicklinks);
    SearchQuicklinks = "command:search-quicklinks", "Search Quicklinks", "link", Blue, Some(SettingsTab::Quicklinks);
    ImportQuicklinks = "command:import-quicklinks", "Import Quicklinks", "square.and.arrow.down.fill", Blue, Some(SettingsTab::Quicklinks);
    ExportQuicklinks = "command:export-quicklinks", "Export Quicklinks", "square.and.arrow.up.fill", Blue, Some(SettingsTab::Quicklinks);
    SearchSnippets = "command:search-snippets", "Search Snippets", "curlybraces", Brown, Some(SettingsTab::Snippets);
    CreateSnippet = "command:create-snippet", "Create Snippet", "plus.rectangle.on.rectangle.fill", Brown, Some(SettingsTab::Snippets);
    ExportSettings = "command:export-settings", "Export Backup", "square.and.arrow.up.fill", Cyan, None;
    ImportSettings = "command:import-settings", "Import Backup", "square.and.arrow.down.fill", Cyan, None;
    ImportFromRaycast = "command:import-from-raycast", "Import from Raycast", "arrow.down.doc.fill", Cyan, None;
    CheckForUpdates = "command:check-for-updates", "Check for Updates", "arrow.down.circle.fill", Green, None;
    ManageWidgets = "command:manage-widgets", "Manage Widgets", "rectangle.3.group.fill", Indigo, None;
    Settings = "command:settings", concat!(crate::brand!(), " Settings"), "gearshape.fill", Gray, None;
    About = "command:about", concat!("About ", crate::brand!()), "info.circle.fill", Gray, None;
    Support = "command:support", concat!("Support ", crate::brand!()), "heart.fill", Pink, None;
    Quit = "command:quit", concat!("Quit ", crate::brand!()), "power", Red, None;
}
