//! Switch Windows: any open window by its title or its app, and stepping through them with the shortcut held.

use crate::dialog::{Dialog, Tone};
use crate::window_layouts::app_of;
use crate::Core;
use ajar_core::hotkeys::Modifiers;
use ajar_core::launcher::Kind;
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_core::window_switcher::{self as switcher, Entry};
use ajar_platform::{Platform, QuitMode};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// How often a list in view looks for windows that have closed.
const LOOK: Duration = Duration::from_millis(500);
/// How often it is asked whether the shortcut has been let go.
const HELD: Duration = Duration::from_millis(10);

#[derive(Default)]
pub struct Switcher {
    /// As they were when the list was opened. Gone as soon as it closes.
    entries: Option<Vec<Entry>>,
    /// Counts the times it was opened, so what an earlier one started ends.
    opened: u64,
    is_open: bool,
    is_armed: bool,
}
impl Switcher {
    pub fn is_read(&self) -> bool {
        self.entries.is_some()
    }
    pub fn has_windows(&self) -> bool {
        self.entries.as_ref().is_some_and(|e| !e.is_empty())
    }
}

fn sweep(p: &dyn Platform, names: &HashMap<String, String>) -> Vec<Entry> {
    let mut ranks: HashMap<String, usize> = HashMap::new();
    let mut entries = vec![];
    for w in p.open_windows() {
        let app = app_of(&w, |i| names.contains_key(i));
        // Its owner says so where a window has a frame, so all of these are proper windows.
        if !switcher::is_switchable(w.can_move || w.is_fullscreen, w.is_minimized, w.can_minimize) {
            continue;
        }
        if !w.is_minimized && !w.is_elsewhere {
            let next = ranks.len();
            ranks.entry(app.clone()).or_insert(next);
        }
        entries.push(Entry {
            handle: entries.len(),
            window: w.window,
            app_name: names.get(&app).cloned().unwrap_or(w.app_name),
            app,
            title: w.title,
            is_minimized: w.is_minimized,
            app_rank: None,
        });
    }
    for e in &mut entries {
        e.app_rank = ranks.get(&e.app).copied();
    }
    switcher::sort(&mut entries);
    entries
}

impl Core {
    /// Pressed again while the list is open, it steps through it.
    pub fn switch_windows(&mut self, backwards: bool) {
        if !self.defaults.bool(Key::NavigationEnabled) {
            return;
        }
        if !self.is_switcher_open() {
            return self.toggle_palette(Some(PaletteMode::SwitchWindows));
        }
        let count = self.switch_rows().len();
        if count > 0 {
            let step = if backwards { count - 1 } else { 1 };
            self.palette.selection = (self.palette.clamped_selection(count) + step) % count;
            self.palette.tokens.follow += 1;
            self.switch_on_release();
        }
    }
    fn is_switcher_open(&self) -> bool {
        self.palette.is_visible() && self.palette.mode() == PaletteMode::SwitchWindows
    }
    pub fn switch_rows(&self) -> Vec<&Entry> {
        switcher::rank(self.switcher.entries.as_deref().unwrap_or_default(), self.palette.query().trim())
    }
    /// A shortcut pressed once still searches. Only one that is held and pressed again switches when it is let go.
    fn switch_on_release(&mut self) {
        if std::mem::replace(&mut self.switcher.is_armed, true) {
            return;
        }
        let opened = self.switcher.opened;
        self.background(
            |p| {
                let held = p.held_modifiers();
                while held.iter().any(|m| p.held_modifiers().has(m.into())) {
                    std::thread::sleep(HELD);
                }
                held != Modifiers::NONE
            },
            move |c, was_held| {
                if c.switcher.opened != opened {
                    return;
                }
                c.switcher.is_armed = false;
                if was_held && c.is_switcher_open() {
                    c.switch_to(c.selection());
                }
            },
        );
    }
    /// Reads the windows anew each time the list opens, and lets go of them when it closes.
    pub(crate) fn sync_switcher(&mut self) {
        let is_open = self.is_switcher_open();
        if is_open == self.switcher.is_open {
            return;
        }
        let opened = self.switcher.opened + 1;
        self.switcher = Switcher { is_open, opened, ..Default::default() };
        if is_open {
            let names = self.app_names();
            self.background(
                move |p| sweep(p, &names),
                move |c, entries| {
                    if c.switcher.opened == opened {
                        c.switcher.entries = Some(entries);
                        c.watch_for_closed(opened);
                    }
                },
            );
        }
    }
    fn app_names(&self) -> HashMap<String, String> {
        let apps = self.index.entries().iter().filter(|e| e.kind == Kind::Application);
        apps.filter_map(|e| Some((e.bundle_id.clone()?, e.name.clone()))).collect()
    }
    /// An app that quits takes its rows with it. One that asks about unsaved work keeps them until it goes.
    fn watch_for_closed(&self, opened: u64) {
        self.background(
            |p| {
                std::thread::sleep(LOOK);
                p.open_windows().iter().map(|w| w.window).collect::<HashSet<_>>()
            },
            move |c, there| {
                if c.switcher.opened != opened {
                    return;
                }
                if let Some(entries) = &mut c.switcher.entries {
                    entries.retain(|e| there.contains(&e.window));
                }
                c.watch_for_closed(opened);
            },
        );
    }

    fn switch_entry(&self, i: usize) -> Option<Entry> {
        self.switch_rows().get(i).map(|e| (*e).clone())
    }
    pub fn switch_to(&mut self, i: usize) {
        let Some(e) = self.switch_entry(i) else { return };
        // The chosen window takes the focus itself.
        self.hide_palette(false);
        self.background(
            move |p| {
                let is_there = p.open_windows().iter().any(|w| w.window == e.window);
                is_there.then(|| p.focus_window(e.window)).ok_or(e)
            },
            |c, done| match done {
                Ok(Ok(())) => {}
                Ok(Err(refused)) => c.report(&refused.0),
                Err(gone) => {
                    let message = tr!("It closed before the switch landed. Search again and retry.");
                    let title = tr!("Couldn’t Switch to “%@”", gone.display_title());
                    c.ask(Dialog::notice(title, message, "macwindow.on.rectangle", Tone::Danger), |_, _, _| {});
                }
            },
        );
    }
    /// The row joins the minimized ones right away: Windows may still be busy moving the window.
    pub fn minimize_switched(&mut self, i: usize) {
        let Some(e) = self.switch_entry(i).filter(|e| !e.is_minimized) else { return };
        let opened = self.switcher.opened;
        self.background(
            move |p| p.minimize_window(e.window),
            move |c, done| match done {
                Ok(()) if c.switcher.opened == opened => {
                    let entries = c.switcher.entries.get_or_insert_default();
                    entries.iter_mut().filter(|o| o.window == e.window).for_each(|o| o.is_minimized = true);
                    switcher::sort(entries);
                }
                Ok(()) => {}
                Err(refused) => c.report(&refused.0),
            },
        );
    }
    pub fn hide_switched(&mut self, i: usize) {
        let Some(e) = self.switch_entry(i) else { return };
        // Going back to what was in front would bring it up again if it is the one to hide.
        self.hide_palette(false);
        self.act(move |p| p.hide_app(&e.app));
    }
    pub fn quit_switched(&mut self, i: usize) {
        if let Some(e) = self.switch_entry(i) {
            self.act(move |p| p.quit(&e.app, QuitMode::Polite));
        }
    }
}
