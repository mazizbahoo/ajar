//! Arranging every window of a saved layout at once, and saving the arrangement there is.

use crate::dialog::{Dialog, Role, Tone};
use crate::Core;
use ajar_core::launcher::{AppEntry, Icon, IconTint, Kind};
use ajar_core::quicklinks::destination::Destination;
use ajar_core::settings::Key;
use ajar_core::window_management::layouts::{
    skipped_summary, Entry, Found, LayoutError, Plan, Skip, Source, Step, WindowLayout, SYMBOL,
};
use ajar_core::window_management::placement;
use ajar_core::{counted, tr};
use ajar_platform::{OpenWindow, Place, Platform};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Long enough for a cold app to draw, short enough that a stuck one can't hold the run.
const LAUNCH: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(200);

/// A layout on its way to the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutEdit {
    pub layout: Option<WindowLayout>,
    /// Taken from the windows there are, and not saved yet.
    pub is_capture: bool,
}

fn layout_entry(l: &WindowLayout) -> AppEntry {
    let mut e = AppEntry::new(l.entry_id(), l.name.clone(), Kind::WindowLayout, Icon::tile(l.symbol(), IconTint::Mint));
    e.subtitle = Some(l.summary());
    e
}

impl Core {
    pub(crate) fn publish_window_layouts(&mut self) {
        let listed =
            self.defaults.bool(Key::WindowManagementEnabled) && self.defaults.bool(Key::WindowLayoutsShowInLauncher);
        let entries = if listed { self.windows.layouts.all().iter().map(layout_entry).collect() } else { vec![] };
        self.index.set(Kind::WindowLayout, entries);
    }

    pub fn run_window_layout(&mut self, id: Uuid) {
        if !self.defaults.bool(Key::WindowManagementEnabled) {
            return;
        }
        let Some(layout) = self.windows.layouts.get(id).cloned() else { return };
        // An app this opens comes forward by itself; giving the focus back would race it.
        self.hide_palette(false);
        let gap = self.defaults.int(Key::WindowGap) as f64;
        let apps = self.index.entries().iter().filter(|e| e.kind == Kind::Application);
        let targets = apps.filter_map(|e| Some((e.bundle_id.clone()?, e.target.clone()))).collect();
        // One at a time: the next run ends this one.
        let run = Run::new(&self.windows.layout_run);
        let l = layout.clone();
        self.background(
            move |platform| Runner { platform, run, targets, claimed: HashMap::new(), done: Outcome::default() }.run(&l, gap),
            move |c, outcome| c.report_layout(&layout, &outcome),
        );
    }
    /// Windows in their places say enough, so a clean run is silent.
    fn report_layout(&mut self, layout: &WindowLayout, o: &Outcome) {
        let mut parts: Vec<String> = skipped_summary(&o.skipped).into_iter().collect();
        if !o.never_appeared.is_empty() {
            parts.push(counted!(o.never_appeared.len(), "%@ app didn't open", "%@ apps didn't open"));
        }
        if o.failed > 0 {
            parts.push(counted!(o.failed, "%@ app couldn't open", "%@ apps couldn't open"));
        }
        parts.extend(o.blocked.clone());
        if parts.is_empty() {
            return;
        }
        let detail = parts.join(" · ");
        if o.placed > 0 {
            return self.hud("neutral", &format!("{} — {detail}", layout.name));
        }
        let dialog = Dialog::notice(tr!("Couldn't Run “%@”", layout.name), detail, layout.symbol(), Tone::Danger);
        self.ask(dialog, |_, _, _| {});
    }

    // ---- The library

    pub fn add_window_layout(&mut self, draft: &WindowLayout) -> Result<WindowLayout, LayoutError> {
        let added = self.windows.layouts.add(&mut self.defaults, draft)?;
        self.publish_window_layouts();
        Ok(added)
    }
    pub fn update_window_layout(&mut self, draft: &WindowLayout) -> Result<(), LayoutError> {
        self.windows.layouts.update(&mut self.defaults, draft)?;
        self.publish_window_layouts();
        Ok(())
    }
    pub fn duplicate_window_layout(&mut self, id: Uuid) {
        if let Err(e) = self.windows.layouts.duplicate(&mut self.defaults, id) {
            let dialog = Dialog::notice(tr!("Couldn't Save the Layout"), e.message(), SYMBOL, Tone::Danger);
            self.ask(dialog, |_, _, _| {});
        }
        self.publish_window_layouts();
    }
    pub fn delete_window_layout(&mut self, id: Uuid) {
        let Some(layout) = self.windows.layouts.get(id) else { return };
        let dialog = Dialog::confirm(tr!("Delete “%@”?", layout.name), tr!("Delete"), Role::Destructive)
            .message(tr!("Its shortcut and launcher references go with it."))
            .symbol(layout.symbol(), Tone::Danger);
        self.confirm(dialog, move |c| {
            if let Some(gone) = c.windows.layouts.remove(&mut c.defaults, id) {
                c.forget_entries([gone.entry_id()].into());
                c.publish_window_layouts();
            }
        });
    }
    /// All of them at once, as a backup brings them.
    pub fn replace_window_layouts(&mut self, incoming: &[WindowLayout]) -> usize {
        let ids = |c: &Core| c.windows.layouts.all().iter().map(WindowLayout::entry_id).collect::<HashSet<_>>();
        let before = ids(self);
        let count = self.windows.layouts.replace(&mut self.defaults, incoming);
        let now = ids(self);
        self.forget_entries(before.difference(&now).cloned().collect());
        self.publish_window_layouts();
        count
    }

    // ---- Editing

    /// Opens the editor in Settings. None starts a new one.
    pub fn edit_window_layout(&mut self, layout: Option<WindowLayout>) {
        self.open_layout_editor(LayoutEdit { layout, is_capture: false });
    }
    fn open_layout_editor(&mut self, edit: LayoutEdit) {
        self.windows.layout_edit = Some(edit);
        self.open_settings(Some("window-management"));
    }
    /// What there is on the desktop, for the editor and never saved by itself: it wants to be seen and named first.
    pub fn capture_window_layout(&mut self) {
        // The palette is no window to remember, but the one behind it is.
        let front = if self.palette.is_visible() { self.windows.target } else { None };
        let known = self.known_apps();
        self.background(
            move |p| {
                let front = front.or_else(|| p.front_window());
                capture(p, front, &known)
            },
            |c, (entries, frontmost)| {
                if entries.is_empty() {
                    return c.hud("neutral", &tr!("No windows to capture"));
                }
                let name = c.windows.layouts.free_name(&tr!("Captured Layout"));
                let layout = WindowLayout { uses_preferred_gap: false, frontmost, ..WindowLayout::new(&name, entries) };
                c.open_layout_editor(LayoutEdit { layout: Some(layout), is_capture: true });
            },
        );
    }
    /// What the launcher lists, by what identifies each.
    pub(crate) fn known_apps(&self) -> HashSet<String> {
        let apps = self.index.entries().iter().filter(|e| e.kind == Kind::Application);
        apps.filter_map(|e| e.bundle_id.clone()).collect()
    }
    pub(crate) fn window_layout_name(&self, id: Uuid) -> String {
        self.windows.layouts.get(id).map_or_else(|| tr!("Window Layout"), |l| l.name.clone())
    }
}

/// The name the launcher knows a window's app by, or else its most telling one.
pub(crate) fn app_of(w: &OpenWindow, is_known: impl Fn(&String) -> bool) -> String {
    let mut names = w.identities.iter();
    names.find(|i| is_known(i)).or(w.identities.first()).cloned().unwrap_or_default()
}
/// One a layout can name: up, here, and not covering the display.
fn is_eligible(w: &OpenWindow) -> bool {
    !w.is_minimized && !w.is_fullscreen && !w.is_elsewhere
}
fn capture(p: &dyn Platform, front: Option<isize>, known: &HashSet<String>) -> (Vec<Entry>, Option<Uuid>) {
    let displays = p.displays();
    let screens: Vec<_> = displays.iter().map(|d| d.screen).collect();
    let mut frontmost = None;
    let mut entries = vec![];
    for w in p.open_windows().iter().filter(|w| is_eligible(w) && w.can_move && w.blocked.is_none()) {
        let host = placement::screen_of(&w.frame, &screens);
        let Some(on) = displays.iter().find(|d| host.is_some_and(|h| h.id == d.screen.id)) else { continue };
        let entry = Entry::captured(&app_of(w, |i| known.contains(i)), on, &w.frame);
        if Some(w.window) == front {
            frontmost = Some(entry.id);
        }
        entries.push(entry);
    }
    (entries, frontmost)
}

/// Knows when a newer run has taken its place.
pub(crate) struct Run(Arc<AtomicU64>, u64);
impl Run {
    pub(crate) fn new(count: &Arc<AtomicU64>) -> Self {
        Self(count.clone(), count.fetch_add(1, Ordering::SeqCst) + 1)
    }
    pub(crate) fn is_over(&self) -> bool {
        self.0.load(Ordering::SeqCst) != self.1
    }
}

#[derive(Default)]
struct Outcome {
    placed: usize,
    skipped: Vec<(Uuid, Skip)>,
    never_appeared: Vec<String>,
    failed: usize,
    /// Why an app's windows were left alone.
    blocked: Option<String>,
}
struct Runner<'a> {
    platform: &'a dyn Platform,
    run: Run,
    /// What opens each app.
    targets: HashMap<String, String>,
    /// The window each entry got.
    claimed: HashMap<Uuid, isize>,
    done: Outcome,
}
impl Runner<'_> {
    /// Places what is there, opens what isn't, and places that too.
    fn run(mut self, layout: &WindowLayout, gap: f64) -> Outcome {
        let p = self.platform;
        let windows = p.open_windows();
        let named: HashSet<&String> = layout.entries.iter().map(|e| &e.app).collect();
        // An app with a window out of reach is left alone altogether, rather than opened a second time.
        let mut unavailable = HashSet::new();
        for w in windows.iter().filter(|w| w.blocked.is_some()) {
            for app in named.iter().filter(|a| w.is_of(a)) {
                unavailable.insert((*app).clone());
                self.done.blocked = w.blocked.clone();
            }
        }
        let found = |w: &OpenWindow| {
            let app = named.iter().find(|a| w.is_of(a))?;
            Some(Found { window: w.window, app: (*app).clone(), frame: w.frame, title: w.title.clone() })
        };
        let found: Vec<Found> = windows.iter().filter(|w| is_eligible(w) && w.can_move).filter_map(found).collect();
        let plan = Plan::new(layout, &p.displays(), &found, gap, &unavailable);
        self.done.skipped = plan.skipped.clone();
        let start = p.front_app().map(|f| f.identity);
        for s in &plan.steps {
            if let Source::Existing(window) = s.source {
                self.place(s, window);
            }
        }
        let pending = self.open(plan.opens());
        self.place_opened(pending.clone());
        // Last of all, so that no app this opened can come over the one the layout names.
        let window = plan.frontmost.and_then(|f| self.claimed.get(&f));
        if let Some(window) = window.filter(|_| !self.run.is_over() && !self.moved_on(start.as_ref(), &pending)) {
            let _ = p.focus_window(*window);
        }
        self.done
    }
    /// An app that was opened may take the front. Any other one there means the user has gone elsewhere.
    fn moved_on(&self, start: Option<&String>, opened: &[&Step]) -> bool {
        let Some(front) = self.platform.front_app() else { return false };
        start.is_some_and(|s| *s != front.identity) && !opened.iter().any(|s| s.app == front.identity)
    }
    fn place(&mut self, s: &Step, window: isize) {
        self.claimed.insert(s.entry, window);
        let Ok(Some(seen)) = self.platform.look_at_window(window) else { return };
        if !seen.can_move {
            return;
        }
        let whole = self.platform.screens().iter().any(|d| d.id == s.screen && d.visible.rounded() == s.frame);
        let to = Place { frame: s.frame, anchor: s.anchor.anchor(), canvas: Some(s.area), resizes: seen.can_resize, whole };
        match self.platform.place_window(window, &to) {
            Ok(_) => self.done.placed += 1,
            Err(e) => self.done.blocked = Some(e.0),
        }
    }
    fn open<'s>(&mut self, steps: impl Iterator<Item = &'s Step>) -> Vec<&'s Step> {
        let mut opened = vec![];
        for s in steps {
            if self.run.is_over() {
                break;
            }
            match self.open_one(s) {
                true => opened.push(s),
                false => self.done.failed += 1,
            }
        }
        opened
    }
    fn open_one(&self, s: &Step) -> bool {
        let p = self.platform;
        let Some(argument) = &s.argument else {
            return self.targets.get(&s.app).is_some_and(|target| p.open(target).is_ok());
        };
        // As a quicklink opens it, so a path, a site and a deeplink all behave the same.
        let Some(place) = Destination::detect(argument, &p.home_folder()) else { return false };
        if matches!(&place, Destination::Path(path) if !p.file_facts(path).exists) {
            return false;
        }
        p.is_installed(&s.app) && p.open_with(place.text(), Some(&s.app), false).is_ok()
    }
    fn place_opened(&mut self, mut pending: Vec<&Step>) {
        let end = Instant::now() + LAUNCH;
        while !pending.is_empty() && Instant::now() < end && !self.run.is_over() {
            std::thread::sleep(POLL);
            let windows = self.platform.open_windows();
            pending.retain(|s| {
                let free = |w: &&OpenWindow| {
                    w.is_of(&s.app) && is_eligible(w) && w.can_move && !self.claimed.values().any(|c| *c == w.window)
                };
                let Some(w) = windows.iter().find(free) else { return true };
                match &w.blocked {
                    Some(why) => {
                        self.done.skipped.push((s.entry, Skip::Unavailable));
                        self.done.blocked = Some(why.clone());
                    }
                    None => self.place(s, w.window),
                }
                false
            });
        }
        if !self.run.is_over() {
            self.done.never_appeared = pending.iter().map(|s| s.app.clone()).collect();
        }
    }
}
