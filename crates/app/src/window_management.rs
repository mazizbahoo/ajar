//! Moving and sizing the window the user is in.

use crate::dialog::{Dialog, Role, Tone};
use crate::window_layouts::LayoutEdit;
use crate::Core;
use ajar_core::hotkeys::{HotKeyAction, HotKeyBinding};
use ajar_core::launcher::{AppEntry, Icon, IconTint, Kind, WindowCommand};
use ajar_core::settings::Key;
use ajar_core::{counted, tr};
use ajar_core::window_management::layouts::LayoutStore;
use ajar_core::window_management::memory::{Decision, Seen, WindowActionMemory};
use ajar_core::window_management::placement::{self, Input, Placement, Screen};
use ajar_core::window_management::presets::{PresetPlan, ShortcutPreset};
use ajar_core::window_management::sizes::{CustomWindowSize, SizeError, SizeStore};
use ajar_core::window_management::{Rect, WindowCycle};
use ajar_platform::{Error, Place, Platform, WindowSeen};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

type Memory = WindowActionMemory<isize>;

#[derive(Default)]
pub struct Windows {
    pub sizes: SizeStore,
    pub layouts: LayoutStore,
    /// What the layout editor opens on, until it has.
    pub layout_edit: Option<LayoutEdit>,
    /// Counts the runs, so a new one ends the last.
    pub(crate) layout_run: Arc<AtomicU64>,
    /// The window behind the palette, noted as it came up.
    pub target: Option<isize>,
    /// Held through a whole command, so two quick presses never mix.
    memory: Arc<Mutex<Memory>>,
}

pub(crate) const SIZE_SYMBOL: &str = "macwindow.and.cursorarrow";
fn size_entry(s: &CustomWindowSize) -> AppEntry {
    AppEntry::new(s.entry_id(), s.name.clone(), Kind::WindowCommand, Icon::tile(SIZE_SYMBOL, IconTint::Mint))
}

/// How the user wants windows moved.
#[derive(Debug, Clone, Copy)]
struct Manner {
    /// In points.
    gap: f64,
    cycle: WindowCycle,
    wraps: bool,
    keeps_proportions: bool,
}

impl Core {
    pub(crate) fn publish_window_commands(&mut self) {
        let listed =
            self.defaults.bool(Key::WindowManagementEnabled) && self.defaults.bool(Key::WindowManagementShowInLauncher);
        let mut entries = vec![];
        if listed {
            entries.extend(WindowCommand::ALL.iter().copied().map(AppEntry::window_command));
            entries.extend(self.windows.sizes.all().iter().map(size_entry));
        }
        self.index.set(Kind::WindowCommand, entries);
    }

    /// The one way from a row or a shortcut to a window.
    pub fn run_window_command(&mut self, command: WindowCommand) {
        if !self.defaults.bool(Key::WindowManagementEnabled) {
            return;
        }
        if matches!(command, WindowCommand::NextSpace | WindowCommand::PreviousSpace) {
            // Giving the focus back would pull its window's desktop forward again.
            self.hide_palette(false);
            return self.act(move |p| p.switch_desktop(command == WindowCommand::NextSpace));
        }
        self.move_window(Job::Command(command));
    }
    pub fn run_window_size(&mut self, id: Uuid) {
        if !self.defaults.bool(Key::WindowManagementEnabled) {
            return;
        }
        if let Some(size) = self.windows.sizes.get(id).cloned() {
            self.move_window(Job::Size(Box::new(size)));
        }
    }
    fn move_window(&mut self, job: Job) {
        // Read before the palette goes and hands the focus back.
        let behind = self.palette.is_visible().then_some(self.windows.target);
        self.hide_palette(true);
        let d = &self.defaults;
        let manner = Manner {
            gap: d.int(Key::WindowGap) as f64,
            cycle: WindowCycle::from_raw(d.str(Key::WindowCycle)).unwrap_or_default(),
            wraps: d.bool(Key::WindowWrapsDisplays),
            keeps_proportions: d.bool(Key::WindowKeepsProportions),
        };
        let memory = self.windows.memory.clone();
        self.act(move |platform| {
            let mut memory = memory.lock().unwrap_or_else(|e| e.into_inner());
            let Some(window) = behind.unwrap_or_else(|| platform.front_window()) else { return Ok(()) };
            Mover { platform, memory: &mut memory, window, manner }.run(&job)
        });
    }

    // ---- Shortcut presets

    fn window_shortcuts(&self) -> BTreeMap<WindowCommand, HotKeyBinding> {
        let all = self.shortcuts.keys.all();
        all.filter_map(|(a, b)| if let HotKeyAction::WindowCommand(c) = a { Some((*c, b)) } else { None }).collect()
    }
    /// Read from the shortcuts themselves, so any change that breaks the match ends it.
    pub fn window_preset(&self) -> Option<ShortcutPreset> {
        ShortcutPreset::matching(&self.window_shortcuts())
    }
    /// Fills a preset in, asking first only when that replaces shortcuts the user set.
    pub fn apply_window_preset(&mut self, preset: ShortcutPreset) {
        self.apply_preset(preset, &BTreeSet::new());
    }
    fn apply_preset(&mut self, preset: ShortcutPreset, agreed: &BTreeSet<WindowCommand>) {
        let current = self.window_shortcuts();
        let plan = PresetPlan::new(preset, &current);
        if plan.assignments.is_empty() {
            return self.hud("success", &tr!("%@ shortcuts already set", preset.title()));
        }
        // Asked again when a shortcut was set while the question stood.
        if !plan.overwritten.iter().all(|c| agreed.contains(c)) {
            let names: Vec<String> = plan.overwritten.iter().map(|c| ajar_core::l10n::tr(c.name())).collect();
            let message = match names.as_slice() {
                [one] => tr!("%@ will use the %@ keys instead of the ones you set.", one, preset.title()),
                [a, b] => {
                    tr!("%@ will use the %@ keys instead of the ones you set.", tr!("%@ and %@", a, b), preset.title())
                }
                [a, b, c] => {
                    tr!("%@ will use the %@ keys instead of the ones you set.", tr!("%@, %@, and %@", a, b, c), preset.title())
                }
                many => tr!(
                    "%@ and %@ more will use the %@ keys instead of the ones you set.",
                    many[..3].join(", "),
                    (many.len() - 3).to_string(),
                    preset.title()
                ),
            };
            let dialog = Dialog::confirm(counted!(names.len(), "Replace %@ shortcut?", "Replace %@ shortcuts?"), tr!("Replace"), Role::Destructive)
                .message(message)
                .symbol("keyboard", Tone::Danger);
            let agreed = plan.overwritten.into_iter().collect();
            return self.confirm(dialog, move |c| c.apply_preset(preset, &agreed));
        }
        // Cleared before any is set, so a key on its way from one command to another is not in its own way.
        for c in plan.displaced.iter().chain(plan.assignments.keys()) {
            self.set_hotkey(HotKeyAction::WindowCommand(*c), None);
        }
        self.sync_hotkeys();
        let mut skipped = vec![];
        for (c, binding) in plan.assignments {
            let action = HotKeyAction::WindowCommand(c);
            match self.hotkey_owner(binding, &action) {
                Some(_) => skipped.push(c),
                None => self.set_hotkey(action, Some(binding)),
            }
        }
        // What it had comes back when that is still free, so a clash never costs a shortcut that worked.
        for c in &skipped {
            let action = HotKeyAction::WindowCommand(*c);
            if let Some(was) = current.get(c).filter(|b| self.hotkey_owner(**b, &action).is_none()) {
                self.set_hotkey(action, Some(*was));
            }
        }
        match skipped.len() {
            0 => self.hud("success", &tr!("Applied %@ shortcuts", preset.title())),
            n => self.hud("danger", &tr!("Applied %@ shortcuts — %@ skipped, keys in use", preset.title(), n.to_string())),
        }
    }

    // ---- Sizes of the user's own

    /// Adds or updates. One deleted while its editor was open comes back rather than vanish.
    pub fn save_window_size(&mut self, draft: &CustomWindowSize) -> Result<CustomWindowSize, SizeError> {
        let saved = self.windows.sizes.save(&mut self.defaults, draft)?;
        self.publish_window_commands();
        Ok(saved)
    }
    /// Opens the editor in Settings. None starts a new one.
    pub fn edit_window_size(&mut self, size: Option<CustomWindowSize>) {
        let _ = size;
        self.open_settings(Some("window-management"));
    }
    pub fn delete_window_size(&mut self, id: Uuid) {
        let Some(size) = self.windows.sizes.get(id) else { return };
        let dialog = Dialog::confirm(tr!("Delete “%@”?", size.name), tr!("Delete"), Role::Destructive)
            .message(tr!("Its shortcut and launcher references go with it."))
            .symbol(SIZE_SYMBOL, Tone::Danger);
        self.confirm(dialog, move |c| {
            if let Some(size) = c.windows.sizes.remove(&mut c.defaults, id) {
                c.forget_entries([size.entry_id()].into());
                c.publish_window_commands();
            }
        });
    }
    /// All of them at once, as a backup brings them.
    pub fn replace_window_sizes(&mut self, incoming: &[CustomWindowSize]) -> usize {
        let ids = |c: &Core| c.windows.sizes.all().iter().map(CustomWindowSize::entry_id).collect::<HashSet<_>>();
        let before = ids(self);
        let count = self.windows.sizes.replace(&mut self.defaults, incoming);
        let now = ids(self);
        self.forget_entries(before.difference(&now).cloned().collect());
        self.publish_window_commands();
        count
    }
}

enum Job {
    Command(WindowCommand),
    Size(Box<CustomWindowSize>),
}
impl Job {
    fn command(&self) -> Option<WindowCommand> {
        match self {
            Job::Command(c) => Some(*c),
            Job::Size(_) => None,
        }
    }
}

struct Mover<'a> {
    platform: &'a dyn Platform,
    memory: &'a mut Memory,
    window: isize,
    manner: Manner,
}
impl Mover<'_> {
    fn run(&mut self, job: &Job) -> Result<(), Error> {
        let Some(seen) = self.platform.look_at_window(self.window)? else { return Ok(()) };
        let command = job.command();
        if command == Some(WindowCommand::ToggleFullscreen) {
            if self.platform.set_fullscreen(self.window, !seen.is_fullscreen)? {
                // The cycle is over, but the way back is still where the window was at first.
                self.memory.forget_cycle(&self.window, !seen.is_fullscreen);
            }
            return Ok(());
        }
        let screens = self.platform.screens();
        let Some(host) = placement::screen_of(&seen.frame, &screens) else { return Ok(()) };
        let here = Seen { frame: seen.frame, screen: host.id, is_fullscreen: seen.is_fullscreen };
        let now = self.platform.now();
        let length = command.map_or(1, |c| placement::cycle_length(c, &screens, self.manner.cycle));
        let mut decision = self.memory.decide(&self.window, command, here, length, now);
        let restoring = command == Some(WindowCommand::Restore);
        // Whatever led here, Restore after leaving fullscreen goes back into it.
        if seen.is_fullscreen && !restoring {
            decision.restores_fullscreen = true;
        }
        if restoring && decision.can_restore && decision.restores_fullscreen {
            if !seen.is_fullscreen && self.platform.set_fullscreen(self.window, true)? {
                self.memory.commit(self.window, command, None, decision, Seen { is_fullscreen: true, ..here }, now);
            }
            return Ok(());
        }
        if !seen.is_fullscreen {
            return self.apply(job, seen, &screens, decision, now, false);
        }
        // Worked out first, so a command that leads nowhere never takes the window out of fullscreen.
        if self.resolve(job, seen.frame, &screens, &decision).is_none() {
            return Ok(());
        }
        self.platform.set_fullscreen(self.window, false)?;
        let again = matches!(command, Some(WindowCommand::NextDisplay | WindowCommand::PreviousDisplay));
        let done = match self.platform.look_at_window(self.window)? {
            Some(settled) => self.apply(job, settled, &self.platform.screens(), decision, now, again),
            None => Ok(()),
        };
        if again {
            self.platform.set_fullscreen(self.window, true)?;
        }
        done
    }
    fn resolve(&self, job: &Job, window: Rect, screens: &[Screen], d: &Decision) -> Option<Placement> {
        let command = match job {
            Job::Size(size) => return size.placement(&window, screens, self.manner.gap),
            Job::Command(c) => *c,
        };
        placement::placement(&Input {
            gap: self.manner.gap,
            step: d.step as i64,
            cycle: self.manner.cycle,
            origin_screen: Some(d.origin_screen),
            restore: d.can_restore.then_some(d.restore),
            last_tile: d.last_tile,
            wraps_displays: self.manner.wraps,
            keeps_proportions: self.manner.keeps_proportions,
            ..Input::new(command, window, screens)
        })
    }
    fn apply(
        &mut self, job: &Job, seen: WindowSeen, screens: &[Screen], decision: Decision, now: f64, ends_fullscreen: bool,
    ) -> Result<(), Error> {
        let Some(target) = self.resolve(job, seen.frame, screens, &decision) else { return Ok(()) };
        if !seen.can_move {
            return Err(Error(tr!("That window can’t be moved.")));
        }
        let destination = screens.iter().find(|s| s.id == target.screen);
        let landed = self.platform.place_window(self.window, &Place {
            frame: target.frame,
            anchor: target.anchor,
            canvas: destination.map(|s| placement::canvas(&s.visible, placement::gap_on(self.manner.gap, s))),
            resizes: target.resizes && seen.can_resize,
            whole: destination.is_some_and(|s| target.frame.rounded() == s.visible.rounded()),
        })?;
        let screen = placement::screen_of(&landed, screens).map_or(target.screen, |s| s.id);
        let landed = Seen { frame: landed, screen, is_fullscreen: ends_fullscreen };
        self.memory.commit(self.window, job.command(), target.tile, decision, landed, now);
        Ok(())
    }
}
