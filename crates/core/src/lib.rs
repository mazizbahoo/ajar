//! Pure logic for Ajar. No OS calls: the clock, the locale and every path are injected.
//!
//! Ported from Tinycast (AGPL-3.0). See NOTICE.md.

#[macro_use]
pub mod l10n;

pub mod ai;
pub mod backup;
pub mod brand;
pub mod blur;
pub mod calc;
pub mod calendar;
pub mod clipboard;
pub mod color;
pub mod custom_commands;
pub mod date_format;
pub mod deeplink;
pub mod dictation;
pub mod dictionary;
pub mod emoji;
pub mod extensions;
pub mod files;
pub mod grid;
pub mod hotkeys;
pub mod launcher;
pub mod mcp;
pub mod menu_search;
pub mod notes;
pub mod palette;
pub mod quick_actions;
pub mod quicklinks;
pub mod settings;
pub mod settings_file;
pub mod settings_search;
pub mod snippets;
pub mod sync;
pub mod text;
pub mod volume;
pub mod widgets;
pub mod uninstall;
pub mod updates;
pub mod window_management;
pub mod window_switcher;
