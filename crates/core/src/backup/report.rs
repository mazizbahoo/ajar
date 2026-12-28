//! What an import did, what it left out, and what is still to be switched on.

use super::archive::Written;
use super::raycast::Skipped as SkippedShortcuts;
use super::Category;
use crate::hotkeys::HotKeyAction;
use crate::launcher::stores::Visibility;
use crate::launcher::Kind;
use crate::settings::{Defaults, Key, SettingsTab};
use crate::l10n;
use std::collections::BTreeSet;

/// Something that was imported can suggest a switch. It can never turn it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SetupFeature {
    Pane(SettingsTab),
    CustomCommands,
    HyperKey,
}
impl SetupFeature {
    pub fn owner(action: &HotKeyAction) -> Option<Self> {
        Some(Self::Pane(match action {
            HotKeyAction::TogglePalette => return None,
            HotKeyAction::Dictation => SettingsTab::Dictation,
            HotKeyAction::CustomCommand(_) => return Some(Self::CustomCommands),
            HotKeyAction::Command(c) => c.owner().unwrap_or(SettingsTab::Commands),
            HotKeyAction::WindowCommand(_)
            | HotKeyAction::WindowLayout(_)
            | HotKeyAction::WindowRoom(_)
            | HotKeyAction::CustomWindowSize(_) => SettingsTab::WindowManagement,
            HotKeyAction::App(_) => SettingsTab::Applications,
            HotKeyAction::SettingsPane(_) => SettingsTab::SystemSettings,
            HotKeyAction::SystemAction(_) => SettingsTab::SystemActions,
            HotKeyAction::Quicklink(_) => SettingsTab::Quicklinks,
            HotKeyAction::QuickAction(_) => SettingsTab::QuickActions,
            HotKeyAction::Snippet(_) => SettingsTab::Snippets,
            HotKeyAction::ExtensionCommand(_) => SettingsTab::Extensions,
        }))
    }
    pub fn needs_setup(self, d: &Defaults) -> bool {
        use SettingsTab::*;
        let off = |key: Key| !d.bool(key);
        let hidden = |kind: Kind| !Visibility::load(d).is_kind_enabled(kind);
        match self {
            Self::CustomCommands => off(Key::CustomCommandsEnabled),
            Self::HyperKey => d.str(Key::HyperKey) == "none",
            Self::Pane(tab) => match tab {
                Applications => hidden(Kind::Application),
                SystemSettings => hidden(Kind::SystemSettings),
                SystemActions => hidden(Kind::SystemAction),
                Commands => hidden(Kind::Command),
                Notes => off(Key::NotesEnabled),
                Snippets => off(Key::SnippetsEnabled),
                Quicklinks => off(Key::QuicklinksEnabled),
                FileSearch => off(Key::FileSearchEnabled),
                WindowManagement => off(Key::WindowManagementEnabled),
                Clipboard => off(Key::ClipboardEnabled),
                Emoji => off(Key::EmojiEnabled),
                Extensions => off(Key::ExtensionsEnabled),
                Navigation => off(Key::NavigationEnabled),
                Calendar => off(Key::CalendarEnabled),
                Ai => off(Key::AiEnabled),
                QuickActions => off(Key::QuickActionsEnabled),
                Dictation => off(Key::DictationEnabled),
                AppleShortcuts => off(Key::AppleShortcutsEnabled),
                _ => false,
            },
        }
    }
    pub fn needs_review(self, d: &Defaults) -> bool {
        self.needs_setup(d) || self == Self::Pane(SettingsTab::FileSearch) && !d.bool(Key::FileSearchShowInLauncher)
    }
    pub fn title(self) -> String {
        match self {
            Self::Pane(tab) => l10n::tr(tab.title()),
            Self::HyperKey => tr!("Hyper Key"),
            Self::CustomCommands => tr!("Custom Commands"),
        }
    }
    /// The page, and the title of the group on it.
    pub fn destination(self) -> (SettingsTab, Option<&'static str>) {
        match self {
            Self::Pane(tab) => (tab, None),
            Self::HyperKey => (SettingsTab::General, Some("Hyper Key")),
            Self::CustomCommands => (SettingsTab::Commands, Some("Custom Commands")),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    pub settings: usize,
    pub hotkeys: usize,
    pub conflicts: Vec<Left>,
    pub missing_targets: usize,
    pub setup: BTreeSet<SetupFeature>,
    pub favorites: usize,
    pub hidden_items: usize,
    pub aliases: usize,
    pub pinned_emoji: usize,
    pub custom_commands: usize,
    pub quicklinks: usize,
    pub window_layouts: usize,
    pub window_rooms: usize,
    pub custom_window_sizes: usize,
}
impl Applied {
    fn text(&self) -> Option<String> {
        let mut parts = vec![];
        let mut add = |n: usize, text: &dyn Fn(usize) -> String| {
            if n > 0 {
                parts.push(text(n));
            }
        };
        add(self.settings, &|n| counted!(n, "%@ setting", "%@ settings"));
        add(self.hotkeys, &|n| counted!(n, "%@ shortcut", "%@ shortcuts"));
        add(self.favorites, &|n| counted!(n, "%@ favorite", "%@ favorites"));
        add(self.hidden_items, &|n| counted!(n, "%@ hidden item", "%@ hidden items"));
        add(self.aliases, &|n| counted!(n, "%@ alias", "%@ aliases"));
        add(self.pinned_emoji, &|n| counted!(n, "%@ pinned emoji or symbol", "%@ pinned emoji and symbols"));
        add(self.custom_commands, &|n| counted!(n, "%@ custom command", "%@ custom commands"));
        add(self.quicklinks, &|n| counted!(n, "%@ quicklink", "%@ quicklinks"));
        add(self.window_layouts, &|n| counted!(n, "%@ window layout", "%@ window layouts"));
        add(self.window_rooms, &|n| counted!(n, "%@ room", "%@ rooms"));
        add(self.custom_window_sizes, &|n| counted!(n, "%@ custom window size", "%@ custom window sizes"));
        (!parts.is_empty()).then(|| tr!("Applied %@.", listed(&parts)))
    }
}

/// Counts what an import did, part by part. A part that failed is a line in here and doesn't stop the next.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub applied: Applied,
    pub clipboard: usize,
    pub snippets: usize,
    pub duplicate_snippets: usize,
    pub notes: usize,
    pub skipped: SkippedShortcuts,
    pub missing_images: usize,
    pub duplicate_quicklinks: usize,
    pub learning: usize,
    pub problems: Vec<String>,
}
impl Summary {
    pub fn record_clipboard(&mut self, inserted: Option<usize>) {
        match inserted {
            Some(n) => self.clipboard = n,
            None => self.problems.push(tr!("Couldn’t import Clipboard History.")),
        }
    }
}

/// One thing that was left out, and where it can be put right.
#[derive(Debug, Clone, PartialEq)]
pub struct Left {
    pub reason: String,
    pub destination: Option<SetupFeature>,
}
impl Left {
    pub fn new(reason: String) -> Self {
        Self { reason, destination: None }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub message: String,
    pub skipped: Vec<Left>,
    pub setup: BTreeSet<SetupFeature>,
}
impl Report {
    pub fn new(s: &Summary) -> Self {
        let mut parts: Vec<String> = s.applied.text().into_iter().collect();
        let imported: Vec<String> = [
            (s.clipboard, Category::Clipboard.count(s.clipboard)),
            (s.snippets, Category::Snippets.count(s.snippets)),
            (s.notes, Category::Notes.count(s.notes)),
            (s.learning, Some(counted!(s.learning, "%@ learning record", "%@ learning records"))),
        ]
        .into_iter()
        .filter_map(|(n, text)| text.filter(|_| n > 0))
        .collect();
        if !imported.is_empty() {
            parts.push(tr!("Imported %@.", listed(&imported)));
        }

        let a = &s.applied;
        let mut setup = a.setup.clone();
        let mut suggest = |feature: SetupFeature, n: usize| {
            if n > 0 {
                setup.insert(feature);
            }
        };
        suggest(SetupFeature::Pane(SettingsTab::Snippets), s.snippets + s.duplicate_snippets);
        suggest(SetupFeature::Pane(SettingsTab::Notes), s.notes);
        suggest(SetupFeature::Pane(SettingsTab::Clipboard), s.clipboard);
        suggest(SetupFeature::Pane(SettingsTab::Quicklinks), a.quicklinks + s.duplicate_quicklinks);
        suggest(SetupFeature::CustomCommands, a.custom_commands);
        suggest(SetupFeature::Pane(SettingsTab::WindowManagement), a.window_layouts + a.window_rooms + a.custom_window_sizes);
        suggest(SetupFeature::HyperKey, s.skipped.hyper_key as usize);

        let mut skipped: Vec<Left> = s.problems.iter().cloned().map(Left::new).collect();
        if s.skipped.hyper_key {
            let reason = tr!("Choose a supported Hyper Key in General.");
            skipped.push(Left { reason, destination: Some(SetupFeature::HyperKey) });
        }
        if s.skipped.windows > 0 {
            let reason = tr!("Unsupported shortcuts: %@", s.skipped.windows.to_string());
            skipped.push(Left { reason, destination: Some(SetupFeature::Pane(SettingsTab::WindowManagement)) });
        }
        let mut count = |n: usize, text: &dyn Fn(String) -> String| {
            if n > 0 {
                skipped.push(Left::new(text(n.to_string())));
            }
        };
        count(s.skipped.unsupported, &|n| tr!("Unsupported shortcuts: %@", n));
        count(s.skipped.unavailable_apps, &|n| tr!("App shortcuts unavailable on this PC: %@", n));
        count(a.missing_targets, &|n| tr!("Shortcuts with missing targets: %@", n));
        skipped.extend(a.conflicts.iter().cloned());
        let duplicates = s.duplicate_snippets + s.duplicate_quicklinks + s.skipped.duplicates;
        if duplicates > 0 {
            skipped.push(Left::new(tr!("Duplicates: %@", duplicates.to_string())));
        }
        if s.missing_images > 0 {
            let (one, many) = ("%@ image was unavailable and skipped.", "%@ images were unavailable and skipped.");
            let source = if s.missing_images == 1 { one } else { many };
            skipped.push(Left::new(l10n::fill(source, &[&s.missing_images.to_string()])));
        }
        let message = if parts.is_empty() { nothing_imported() } else { parts.join(" ") };
        Self { message, skipped, setup }
    }
    /// By title, and without what has been switched on since.
    pub fn pending(&self, d: &Defaults) -> Vec<SetupFeature> {
        let mut all: Vec<_> = self.setup.iter().copied().filter(|f| f.needs_review(d)).collect();
        all.sort_by_key(|f| f.title());
        all
    }
}
pub fn nothing_imported() -> String {
    tr!("Nothing to import from this file.")
}

pub fn exported(done: &Written) -> String {
    let labels: Vec<String> = done.manifest.counts.keys().map(|c| c.label()).collect();
    let mut text = if labels.is_empty() { tr!("Nothing was selected.") } else { tr!("Saved %@.", listed(&labels)) };
    if done.unavailable > 0 {
        text.push(' ');
        text += &counted!(
            done.unavailable,
            "%@ clipboard item was unavailable and skipped.",
            "%@ clipboard items were unavailable and skipped."
        );
    }
    text
}

/// “a, b, and c”, with the words of the interface's language around them.
fn listed(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [a, b] => tr!("%@ and %@", a, b),
        [first @ .., last] => {
            let first = first.iter().skip(1).fold(first[0].clone(), |all, next| tr!("%@, %@", all, next));
            tr!("%@, and %@", first, last)
        }
    }
}
