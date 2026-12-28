//! The row of widgets over root search: what its cards show, and what keeps them fresh for as long as they are seen.

use crate::menu::{Menu, MenuItem};
use crate::notes::NotesSource;
use crate::{calculator, Core};
use ajar_core::ai::chat::Conversation;
use ajar_core::calc::{date, Zone};
use ajar_core::calendar::Event;
use ajar_core::launcher::{CommandId, Icon, IconTint};
use ajar_core::notes::{Repository, Summary};
use ajar_core::palette::{PaletteMode, Presentation};
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::text::file_size;
use ajar_core::tr;
use ajar_core::volume::percentage;
use ajar_core::widgets::*;
use ajar_platform::{Fetch, Platform};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const FORECAST: &str = "widget-forecast.json";
const NOTES_EVERY: f64 = 30.0;
const WEATHER_RETRY: f64 = 300.0;

/// Something watched for as long as `of` stays the same. What comes of an earlier watch is no news.
struct Watch<T> {
    of: Option<T>,
    run: u64,
}
impl<T> Default for Watch<T> {
    fn default() -> Self {
        Self { of: None, run: 0 }
    }
}
impl<T: PartialEq> Watch<T> {
    /// The number of the watch to start, when there is one to start.
    fn turn(&mut self, to: Option<T>) -> Option<u64> {
        if self.of == to {
            return None;
        }
        self.of = to;
        self.run += 1;
        self.of.is_some().then_some(self.run)
    }
}

/// A cover. Two are the same only when they are one.
#[derive(Clone)]
pub struct Art(u64, Arc<Vec<u8>>);
impl Art {
    fn new(bytes: Vec<u8>) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(1);
        Self(MADE.fetch_add(1, Ordering::Relaxed), Arc::new(bytes))
    }
}
impl PartialEq for Art {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

/// What a menu was opened on. It closes when that is no longer there.
#[derive(Clone, PartialEq)]
struct MenuSource {
    kind: Widget,
    layout: Layout,
    setup: Option<SettingsTab>,
    folder: Option<PathBuf>,
    place: Option<Place>,
    player: Option<Player>,
}

#[derive(Default)]
pub struct Widgets {
    /// The palette's window has scrolled the row out of sight.
    out_of_sight: bool,
    /// The cards the user has before them.
    seen: BTreeSet<Widget>,
    nav: Option<Navigation>,
    slots: HashSet<Widget>,
    pages: BTreeMap<Widget, usize>,
    history: History,
    last: Option<Counters>,
    graphs: Watch<BTreeSet<Widget>>,
    notes: Watch<NotesSource>,
    /// What was listed, or that it couldn't be, and for which source.
    listed: Option<(NotesSource, Option<Vec<Summary>>)>,
    notes_due: f64,
    listing: bool,
    forecast: Option<Forecast>,
    weather_failed: bool,
    weather_place: Option<Place>,
    weather_retry: Option<f64>,
    fetching: bool,
    playback: Snapshot<Art>,
    player: Watch<()>,
    commanding: bool,
    ticking: bool,
    menu: Option<(MenuSource, Menu)>,
    told: Value,
    /// Finds the city for the weather, on the settings page.
    pub(crate) city: CitySearch,
    pub(crate) changing_city: bool,
    /// The layout before the last edit, and what that edit made of it.
    pub(crate) undo: Option<(Layout, Layout)>,
}
impl Widgets {
    pub fn art(&self, id: &str) -> Option<Vec<u8>> {
        self.playback.artwork.as_ref().filter(|a| a.0.to_string() == id).map(|a| a.1.to_vec())
    }
}

fn list_notes(p: &dyn Platform, folder: &Path) -> Option<Vec<Summary>> {
    if !folder.exists() {
        return Some(vec![]);
    }
    Repository::new(folder, |path| p.recycle(&path.to_string_lossy()).map_err(|e| e.0)).list().ok()
}
/// The weather service wants to know the program that calls. It hears nothing of who uses it.
pub(crate) fn agent(version: &str) -> String {
    format!("{}/{version}", ajar_core::brand::NAME)
}
fn fetch_forecast(p: &dyn Platform, place: &Place, previous: Option<Forecast>, agent: String, file: &Path) -> Option<Forecast> {
    let request = request(place, previous.as_ref())?;
    let timeout = Duration::from_secs(15);
    let reply = p.fetch(&Fetch { url: request.url, agent, if_modified_since: request.if_modified_since, timeout }).ok()?;
    let now = p.now();
    let source = match reply.status {
        304 => previous.filter(|f| f.place == *place)?,
        200..=203 => {
            Forecast { place: place.clone(), hours: hours(&reply.body)?, fetched: now, next_request: now, last_modified: None }
        }
        _ => return None,
    };
    let made = source.refreshed(now, reply.expires.as_deref().and_then(http_date), reply.last_modified);
    if made.remaining(now).is_empty() {
        return None;
    }
    if let Ok(text) = serde_json::to_string(&made) {
        let _ = std::fs::write(file, text);
    }
    Some(made)
}
fn read_player(p: &dyn Platform) -> Playback {
    let now = p.now();
    p.media_session().and_then(|s| s.track(now)).map_or(Playback::Idle, Playback::Track)
}
/// Where people measure the air in Fahrenheit.
const FAHRENHEIT: [&str; 7] = ["US", "BS", "BZ", "KY", "PR", "PW", "LR"];

impl Core {
    // ---- What stands there

    fn has_widget(&self, kind: &Widget) -> bool {
        match kind {
            // Its flights come from a server of the original's own.
            Widget::FlightTracker => false,
            Widget::Agenda => self.has_page(SettingsTab::Calendar),
            Widget::AiUsage | Widget::ChatSessions => self.has_page(SettingsTab::Ai),
            Widget::Extension(..) => false,
            _ => true,
        }
    }
    /// The widgets this PC can have.
    pub(crate) fn widget_gallery(&self) -> Vec<Widget> {
        Widget::BUILT_IN.into_iter().filter(|w| self.has_widget(w)).collect()
    }
    /// As it is kept, with the cards that nothing answers for now.
    fn stored_widgets(&self) -> Layout {
        Layout::from_stored(self.defaults.get(Key::WidgetLayout)).unwrap_or_default()
    }
    pub(crate) fn widget_layout(&self) -> Layout {
        self.stored_widgets().available(|w| self.has_widget(w))
    }
    pub(crate) fn set_widgets(&mut self, layout: &Layout) {
        self.set_setting(Key::WidgetLayout, layout.to_stored());
    }
    fn change_widgets(&mut self, change: impl FnOnce(&mut Layout)) {
        let mut layout = self.stored_widgets();
        change(&mut layout);
        self.set_widgets(&layout);
    }
    /// The cards over an empty root search.
    pub(crate) fn widget_slots(&self) -> Vec<Slot> {
        let shows = self.palette.mode() == PaletteMode::Launcher && self.palette.query().is_empty();
        if shows { self.widget_layout().visible().to_vec() } else { vec![] }
    }
    pub(crate) fn compact_shows_widgets(&self) -> bool {
        self.defaults.bool(Key::ShowWidgetsInCompactMode) && !self.widget_layout().visible().is_empty()
    }
    /// The card that is lit while the highlight is on the row.
    pub(crate) fn selected_widget(&self) -> Option<Widget> {
        let presentation = self.presentation();
        if presentation == Presentation::CompactBar || self.palette.selection != 0 {
            return None;
        }
        let slots = self.widget_slots();
        let chosen = self.palette.selected_widget.as_ref().filter(|w| slots.iter().any(|s| s.kind == **w));
        // Compact search has none lit until its row is entered.
        let first = slots.first().filter(|_| presentation == Presentation::Expanded).map(|s| &s.kind);
        chosen.or(first).cloned()
    }
    pub(crate) fn weather_place(&self) -> Option<Place> {
        Place::from_value(self.defaults.get(Key::WeatherPlace))
    }
    /// What has to be turned on or chosen before a card can show anything.
    fn widget_setup(&self, kind: &Widget) -> Option<(SettingsTab, Status)> {
        match kind {
            Widget::Agenda if !self.defaults.bool(Key::CalendarEnabled) => Some((SettingsTab::Calendar, Status::calendar_off())),
            Widget::Notes if !self.defaults.bool(Key::NotesEnabled) => Some((SettingsTab::Notes, Status::notes_off())),
            Widget::AiUsage | Widget::ChatSessions if !self.defaults.bool(Key::AiEnabled) => {
                Some((SettingsTab::Ai, Status::ai_off()))
            }
            Widget::Weather if self.weather_place().is_none() => Some((SettingsTab::Widgets, Status::choose_city())),
            _ => None,
        }
    }

    // ---- Keeping them fresh

    pub(crate) fn sync_widgets(&mut self) {
        let layout = self.widget_layout();
        self.watch_widget_layout(&layout);
        self.follow_widgets(&layout);
        let source = self.widgets.menu.as_ref().map(|m| m.0.clone());
        if source.is_some_and(|s| s != self.menu_source(&s.kind) || self.selected_widget().as_ref() != Some(&s.kind)) {
            self.close_menus();
        }
        if !self.palette.is_visible() {
            self.widgets.out_of_sight = false;
        }
        let seen = self.palette.is_visible() && !self.widgets.out_of_sight && self.presentation() != Presentation::CompactBar;
        let kinds: BTreeSet<Widget> = if seen { self.widget_slots().into_iter().map(|s| s.kind).collect() } else { BTreeSet::new() };

        let graphs: BTreeSet<Widget> = kinds.iter().filter(|w| w.is_graph()).cloned().collect();
        if let Some(run) = self.widgets.graphs.turn(Some(graphs.clone()).filter(|g| !g.is_empty())) {
            self.widgets.last = None;
            self.sample(graphs, run);
        }

        let notes = (kinds.contains(&Widget::Notes) && self.defaults.bool(Key::NotesEnabled)).then(|| self.notes_source());
        let has_notes = notes.is_some();
        if self.widgets.notes.turn(notes).is_some() {
            self.widgets.notes_due = 0.0;
        } else if !has_notes {
            self.widgets.listed = None;
        }
        self.widgets.seen.clone_from(&kinds);
        if has_notes && self.now() >= self.widgets.notes_due {
            self.list_notes_for_widget();
        }

        let place = kinds.contains(&Widget::Weather).then(|| self.weather_place()).flatten();
        if let Some(place) = place {
            self.refresh_weather(place);
        }

        if let Some(run) = self.widgets.player.turn(kinds.contains(&Widget::NowPlaying).then_some(())) {
            self.watch_player(run, None);
        } else if !kinds.contains(&Widget::NowPlaying) {
            self.widgets.playback.suspend(layout.visible().iter().any(|s| s.kind == Widget::NowPlaying));
        }

        let moves = |w: &Widget| matches!(w, Widget::Weather | Widget::Agenda | Widget::WorldClocks | Widget::Notes);
        if kinds.iter().any(moves) && !self.widgets.ticking {
            self.widgets.ticking = true;
            let now = self.now();
            let mut wait = 60.0 - now.rem_euclid(60.0) + 0.02;
            if has_notes {
                wait = wait.min(NOTES_EVERY);
            }
            self.later(Duration::from_secs_f64(wait), |c| c.widgets.ticking = false);
        }
        self.sync_usage();
        self.publish_widgets(&layout);
    }
    fn watch_widget_layout(&mut self, layout: &Layout) {
        let now: HashSet<Widget> = layout.slots().iter().map(|s| s.kind.clone()).collect();
        if self.widgets.slots == now {
            return;
        }
        self.widgets.pages.retain(|w, _| now.contains(w));
        self.widgets.history.retain(&now.iter().cloned().collect());
        self.widgets.slots = now;
    }
    /// Keeps the highlight on what it is on when the row, or a card of it, comes or goes.
    fn follow_widgets(&mut self, layout: &Layout) {
        let shows = self.palette.mode() == PaletteMode::Launcher && self.palette.query().is_empty();
        let nav = shows.then(|| Navigation {
            slots: layout.visible().to_vec(),
            meeting: self.carded_meeting().map(|e| e.id.clone()),
            popped_to_root: self.palette.is_popped_to_root(),
        });
        let old = std::mem::replace(&mut self.widgets.nav, nav.clone());
        let (Some(old), Some(new)) = (old, nav) else { return };
        if new == old || new.popped_to_root || old.slots.is_empty() && new.slots.is_empty() {
            return;
        }
        self.close_menus();
        let before = self.palette.selection;
        self.palette.selection = new.selection(&old, before, self.screen().rows(self));
        if !old.popped_to_root && (before == 0 && !self.collapsed() || self.palette.selected_widget.is_some()) {
            self.palette.selected_widget = new.card(&old, self.palette.selected_widget.as_ref());
        }
        self.palette.tokens.follow += 1;
    }
    /// One reading, and the next one a second later.
    fn sample(&mut self, kinds: BTreeSet<Widget>, run: u64) {
        self.background(
            move |p| (p.counters(&kinds), kinds),
            move |c, (now, kinds)| {
                let w = &mut c.widgets;
                if w.graphs.run != run {
                    return;
                }
                let wait = if w.last.is_none() { 350 } else { 1000 };
                w.history.append(Metrics::new(&now, w.last.as_ref()));
                w.last = Some(now);
                c.later(Duration::from_millis(wait), move |c| {
                    if c.widgets.graphs.run == run {
                        c.sample(kinds, run);
                    }
                });
            },
        );
    }
    fn list_notes_for_widget(&mut self) {
        let Some(source) = self.widgets.notes.of.clone().filter(|_| !self.widgets.listing) else { return };
        self.widgets.listing = true;
        self.widgets.notes_due = self.now() + NOTES_EVERY;
        let folder = source.folder.clone();
        self.background(
            move |p| list_notes(p, &folder),
            move |c, all| {
                c.widgets.listing = false;
                if c.widgets.notes.of.as_ref() == Some(&source) {
                    c.widgets.listed = Some((source, all));
                } else {
                    c.widgets.notes_due = 0.0;
                }
            },
        );
    }
    fn refresh_weather(&mut self, place: Place) {
        let now = self.now();
        let w = &self.widgets;
        let is_new = w.weather_place.as_ref() != Some(&place);
        let due = w.weather_retry.or(w.forecast.as_ref().map(|f| f.next_request)).is_none_or(|at| at <= now);
        if w.fetching || !(is_new || due) {
            return;
        }
        let file = self.data.join(FORECAST);
        self.widgets.fetching = true;
        if is_new {
            let wanted = place.clone();
            let read = move |_: &dyn Platform| {
                let text = std::fs::read_to_string(file).ok()?;
                serde_json::from_str::<Forecast>(&text).ok().filter(|f| f.place == wanted)
            };
            return self.background(read, move |c, forecast| {
                let w = &mut c.widgets;
                (w.fetching, w.weather_failed, w.weather_retry) = (false, false, None);
                (w.weather_place, w.forecast) = (Some(place), forecast);
            });
        }
        let (previous, agent, wanted) = (self.widgets.forecast.clone(), agent(self.version()), place.clone());
        self.background(
            move |p| fetch_forecast(p, &wanted, previous, agent, &file),
            move |c, made| {
                c.widgets.fetching = false;
                if c.weather_place().as_ref() != Some(&place) {
                    return;
                }
                c.widgets.weather_failed = made.is_none();
                c.widgets.weather_retry = made.is_none().then(|| c.now() + WEATHER_RETRY);
                if made.is_some() {
                    c.widgets.forecast = made;
                }
            },
        );
    }
    /// `after` a button was pressed, it waits for the player to say so.
    fn watch_player(&mut self, run: u64, after: Option<Track>) {
        let shown = self.widgets.playback.clone();
        self.background(
            move |p| {
                let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
                let now = refresh(after.as_ref(), || read_player(p), wait);
                shown.updating(now, |_| p.media_artwork().map(Art::new))
            },
            move |c, shown| {
                if c.widgets.player.run != run {
                    return;
                }
                c.widgets.playback = shown;
                c.later(Duration::from_secs(3), move |c| {
                    if c.widgets.player.run == run {
                        c.watch_player(run, None);
                    }
                });
            },
        );
    }

    // ---- What they are made of

    fn widget_notes(&self) -> &[Summary] {
        let Some(source) = &self.widgets.notes.of else { return &[] };
        match &self.widgets.listed {
            Some((of, all)) if of == source => all.as_deref().unwrap_or_default(),
            _ => source.all.as_deref().unwrap_or_default(),
        }
    }
    fn widget_notes_loading(&self) -> bool {
        self.widgets.notes.of.as_ref().is_some_and(|s| s.all.is_none() && self.widgets.listed.as_ref().is_none_or(|l| l.0 != *s))
    }
    fn widget_notes_failed(&self) -> bool {
        let listed = self.widgets.listed.as_ref();
        listed.is_some_and(|l| l.1.is_none() && Some(&l.0) == self.widgets.notes.of.as_ref())
    }
    fn hours_left(&self) -> &[Hour] {
        let place = self.weather_place();
        let forecast = self.widgets.forecast.as_ref().filter(|f| Some(&f.place) == place.as_ref());
        forecast.map_or(&[], |f| f.remaining(self.now()))
    }
    fn widget_span(&self, kind: &Widget) -> usize {
        self.widget_layout().slots().iter().find(|s| s.kind == *kind).map_or(3, |s| s.span)
    }
    /// How many of its things a card shows at once.
    fn widget_capacity(&self, kind: &Widget) -> usize {
        let span = self.widget_span(kind);
        let columns = (span / 3).max(1);
        match kind {
            Widget::Weather => if span <= 4 { 1 } else { (span - 2).min(9) },
            Widget::Agenda => if span == 3 { 1 } else { columns * 2 },
            Widget::AiUsage if self.usage_shown().len() > 4 => columns * 2,
            Widget::AiUsage => (span / 2).min(4),
            Widget::Notes | Widget::ChatSessions => columns * 2,
            Widget::WorldClocks | Widget::Extension(..) => columns * 3,
            _ => 1,
        }
    }
    fn widget_pages(&self, kind: &Widget) -> usize {
        if self.widget_setup(kind).is_some() {
            return 1;
        }
        let layout = self.widget_layout();
        let count = match kind {
            Widget::Weather => self.hours_left().len(),
            Widget::WorldClocks => layout.zones.len(),
            Widget::Notes if !layout.hide_titles => self.widget_notes().len(),
            Widget::ChatSessions if !layout.hide_titles => self.ai.history.conversations.len(),
            Widget::AiUsage => self.usage_shown().len(),
            Widget::Agenda => self.widget_agenda().len(),
            _ => return 1,
        };
        count.div_ceil(self.widget_capacity(kind)).clamp(1, 4)
    }
    /// Without the meeting the card shows, which stands right below.
    fn widget_agenda(&self) -> Vec<&Event> {
        let carded = self.carded_meeting().map(|e| &e.id);
        self.agenda().into_iter().filter(|e| Some(&e.id) != carded).collect()
    }
    fn widget_page(&self, kind: &Widget) -> usize {
        self.widgets.pages.get(kind).copied().unwrap_or(0).min(self.widget_pages(kind) - 1)
    }
    pub(crate) fn turn_widget(&mut self, kind: &Widget, delta: isize) {
        let count = self.widget_pages(kind);
        if count > 1 {
            let page = (self.widget_page(kind) + count).saturating_add_signed(delta) % count;
            self.widgets.pages.insert(kind.clone(), page);
        }
    }
    fn on_page<'a, T>(&self, items: &'a [T], kind: &Widget) -> &'a [T] {
        let size = self.widget_capacity(kind);
        let start = (self.widget_page(kind) * size).min(items.len());
        &items[start..(start + size).min(items.len())]
    }

    // ---- What they do

    fn show_widget_settings(&mut self, tab: SettingsTab) {
        self.hide_palette(false);
        self.open_settings(Some(tab.slug()));
    }
    /// Leaves the palette for something outside the app.
    fn leave_for(&mut self, target: String) {
        self.hide_palette(false);
        self.act(move |p| p.open(&target));
    }
    fn copy_time(&mut self, zone: &Zone) {
        let text = self.calc.calendar.within(zone).clock(calculator::instant(self.now()), false);
        self.hide_palette(true);
        self.background(
            move |p| p.copy_text(&text),
            |c, done| match done {
                Ok(()) => c.hud("success", &tr!("Copied to Clipboard")),
                Err(_) => c.report(&tr!("Couldn’t copy to clipboard.")),
            },
        );
    }
    fn first_zone(&self) -> Option<Zone> {
        let layout = self.widget_layout();
        self.on_page(&layout.zones, &Widget::WorldClocks).first().and_then(|z| Zone::get(z))
    }
    fn show_widget_chat(&mut self, id: &str) {
        let id = Uuid::parse_str(id).ok().filter(|id| self.ai.history.get(*id).is_some());
        if let Some(id) = id.filter(|_| self.defaults.bool(Key::AiEnabled)) {
            self.open_in_chat_window(id);
        }
    }
    /// Whether the user has this card before them now.
    pub(crate) fn sees_widget(&self, kind: &Widget) -> bool {
        self.widgets.seen.contains(kind)
    }
    fn show_widget_note(&mut self, id: &str, folder: &Path) {
        let is_there = folder == self.notes_folder() && self.widget_notes().iter().any(|n| n.id == id);
        if self.defaults.bool(Key::NotesEnabled) && is_there {
            self.hide_palette(false);
            self.open_note(id);
        }
    }
    fn control_player(&mut self, shown: &Playback, command: Command) {
        if self.widgets.commanding {
            return;
        }
        match shown {
            Playback::Loading => {}
            // Windows' own player goes by this address, whatever version of it is there.
            Playback::Idle => self.leave_for("mswindowsmusic:".into()),
            Playback::Track(track) if !track.commands.contains(&command) => {
                if command == Command::Toggle {
                    self.leave_for(format!("shell:AppsFolder\\{}", track.player.id));
                }
            }
            Playback::Track(track) => {
                self.widgets.commanding = true;
                let (track, before) = (track.clone(), track.clone());
                self.background(
                    move |p| p.control_media(&track, command),
                    move |c, done| {
                        c.widgets.commanding = false;
                        if let Err(e) = done {
                            c.report(&e.0);
                        }
                        if c.widgets.player.of.is_some() {
                            c.widgets.player.run += 1;
                            c.watch_player(c.widgets.player.run, Some(before));
                        }
                    },
                );
            }
        }
    }
    pub(crate) fn widget_title(&self, kind: &Widget) -> String {
        if let Some((tab, status)) = self.widget_setup(kind) {
            return if tab == SettingsTab::Widgets { status.detail } else { ajar_core::l10n::tr(tab.title()) };
        }
        match kind {
            Widget::Weather if self.widgets.weather_failed => tr!("Retry"),
            Widget::Weather if self.widget_capacity(kind) == 1 => tr!("Next Hour"),
            Widget::Weather => tr!("Next Page"),
            Widget::WorldClocks => match self.first_zone() {
                Some(zone) => format!("{} · {}", tr!("Copy Time"), zone.label()),
                None => tr!("Copy Time"),
            },
            Widget::Notes if self.widget_notes_failed() => tr!("Retry"),
            Widget::Notes => ajar_core::l10n::name(CommandId::SearchNotes.name()),
            Widget::ChatSessions => tr!("Chat History"),
            Widget::AiUsage if self.usage_providers().is_empty() => ajar_core::l10n::tr(SettingsTab::Ai.title()),
            Widget::AiUsage => tr!("Refresh"),
            Widget::NowPlaying => match &self.widgets.playback.state {
                Playback::Loading => tr!("Loading…"),
                Playback::Idle => tr!("Open Media Player"),
                Playback::Track(track) => toggle_title(track),
            },
            Widget::Agenda if self.widget_capacity(kind) == 1 && !self.widget_agenda().is_empty() => tr!("Show Details"),
            Widget::Agenda => ajar_core::l10n::name(CommandId::MySchedule.name()),
            Widget::Cpu | Widget::Memory | Widget::Network => tr!("Open Task Manager"),
            _ => kind.title(),
        }
    }
    pub(crate) fn activate_widget(&mut self, kind: &Widget) {
        if !self.widget_slots().iter().any(|s| s.kind == *kind) {
            return;
        }
        if let Some((tab, _)) = self.widget_setup(kind) {
            return self.show_widget_settings(tab);
        }
        match kind {
            Widget::Weather if self.widgets.weather_failed => self.widgets.weather_retry = Some(0.0),
            Widget::Weather => self.turn_widget(kind, 1),
            Widget::WorldClocks => {
                if let Some(zone) = self.first_zone() {
                    self.copy_time(&zone);
                }
            }
            Widget::Notes if self.widget_notes_failed() => self.widgets.notes_due = 0.0,
            Widget::Notes => self.run_command(CommandId::SearchNotes),
            Widget::AiUsage if self.usage_providers().is_empty() => self.show_widget_settings(SettingsTab::Ai),
            Widget::AiUsage => self.refresh_usage(false),
            Widget::ChatSessions => self.show_chat_history(),
            Widget::NowPlaying => {
                let shown = self.widgets.playback.state.clone();
                self.control_player(&shown, Command::Toggle);
            }
            Widget::Agenda => {
                let agenda = self.widget_agenda();
                let one = self.on_page(&agenda, kind).first().filter(|_| self.widget_capacity(kind) == 1);
                match one.map(|e| e.id.clone()) {
                    Some(id) => self.show_meeting(&id),
                    None => self.navigate(PaletteMode::Schedule),
                }
            }
            Widget::Cpu | Widget::Memory | Widget::Network => self.leave_for("taskmgr.exe".into()),
            _ => {}
        }
    }
    /// Ctrl + and −, while a card is lit. False when there is nothing to size.
    pub(crate) fn resize_widget(&mut self, step: isize) -> bool {
        let (layout, stored) = (self.widget_layout(), self.stored_widgets());
        let Some(kind) = self.selected_widget() else { return false };
        if layout.sizes().is_empty() || layout.slots().len() != stored.slots().len() {
            return false;
        }
        if let Some(size) = layout.size(&kind, step) {
            self.change_widgets(|l| l.resize(&kind, size));
        }
        true
    }

    // ---- Menu

    fn menu_source(&self, kind: &Widget) -> MenuSource {
        MenuSource {
            kind: kind.clone(),
            layout: self.widget_layout(),
            setup: self.widget_setup(kind).map(|s| s.0),
            folder: (*kind == Widget::Notes).then(|| self.notes_folder()),
            place: (*kind == Widget::Weather).then(|| self.weather_place()).flatten(),
            player: self.widgets.playback.state.track().filter(|_| *kind == Widget::NowPlaying).map(|t| t.player.clone()),
        }
    }
    /// Kept as it was opened, so that nothing moves under the pointer.
    pub(crate) fn hold_widget_menu(&mut self) {
        self.widgets.menu = self.selected_widget().map(|kind| (self.menu_source(&kind), self.make_widget_menu(&kind)));
    }
    pub(crate) fn drop_widget_menu(&mut self) {
        self.widgets.menu = None;
    }
    pub(crate) fn widget_menu(&self) -> Option<Menu> {
        if let Some((_, menu)) = &self.widgets.menu {
            return Some(menu.clone());
        }
        self.selected_widget().map(|kind| self.make_widget_menu(&kind))
    }
    fn make_widget_menu(&self, kind: &Widget) -> Menu {
        let source = self.menu_source(kind);
        let layout = source.layout.clone();
        let item = |title: String, symbol: &str, act: Box<dyn Fn(&mut Core) + Send + Sync>| {
            let source = source.clone();
            MenuItem::new(title, symbol, move |c| {
                if c.menu_source(&source.kind) == source {
                    act(c);
                }
            })
        };
        let of = || kind.clone();
        let shown = self.widgets.playback.state.clone();
        let mut items = vec![{
            let (kind, shown) = (of(), shown.clone());
            let act = move |c: &mut Core| if kind == Widget::NowPlaying && c.widget_setup(&kind).is_none() {
                c.control_player(&shown, Command::Toggle);
            } else {
                c.activate_widget(&kind);
            };
            item(self.widget_title(&source.kind), source.kind.symbol(), Box::new(act)).caps(&["↵"])
        }];
        if source.setup.is_none() {
            match kind {
                Widget::WorldClocks => {
                    for zone in layout.zones.iter().filter_map(|z| Zone::get(z)) {
                        items.push(item(zone.label(), "doc.on.doc", Box::new(move |c| c.copy_time(&zone))));
                    }
                }
                Widget::Notes => {
                    let create = CommandId::CreateNote;
                    items.push(item(ajar_core::l10n::name(create.name()), "square.and.pencil", Box::new(move |c| c.run_command(create))));
                    if !layout.hide_titles {
                        for note in self.on_page(self.widget_notes(), kind) {
                            let (id, folder) = (note.id.clone(), self.notes_folder());
                            let open = move |c: &mut Core| c.show_widget_note(&id, &folder);
                            items.push(item(note.display_title(), "text.page", Box::new(open)));
                        }
                    }
                }
                Widget::ChatSessions if !layout.hide_titles => {
                    for chat in self.on_page(&self.ai.history.conversations, kind) {
                        let id = chat.id.to_string();
                        items.push(item(chat.display_title().to_owned(), "bubble.left", Box::new(move |c| c.show_widget_chat(&id))));
                    }
                }
                Widget::Agenda if self.widget_capacity(kind) > 1 => {
                    for e in self.on_page(&self.widget_agenda(), kind) {
                        let id = e.id.clone();
                        items.push(item(e.title.clone(), "calendar", Box::new(move |c| c.show_meeting(&id))));
                    }
                }
                Widget::AiUsage => {
                    items.push(item(ajar_core::l10n::tr(SettingsTab::Ai.title()), "gearshape", Box::new(Core::show_usage_settings)));
                }
                Widget::NowPlaying => {
                    let commands = shown.track().map(|t| t.commands.clone()).unwrap_or_default();
                    let both = [
                        (Command::Previous, tr!("Previous Track"), "backward.fill"),
                        (Command::Next, tr!("Next Track"), "forward.fill"),
                    ];
                    for (command, title, symbol) in both.into_iter().filter(|b| commands.contains(&b.0)) {
                        let shown = shown.clone();
                        items.push(item(title, symbol, Box::new(move |c| c.control_player(&shown, command))));
                    }
                }
                _ => {}
            }
            if self.widget_pages(kind) > 1 {
                let turn = |delta| {
                    let kind = of();
                    Box::new(move |c: &mut Core| c.turn_widget(&kind, delta))
                };
                items.push(item(tr!("Previous Page"), "chevron.up", turn(-1)).caps(&["Ctrl", "Shift", "↑"]));
                items.push(item(tr!("Next Page"), "chevron.down", turn(1)).caps(&["Ctrl", "Shift", "↓"]));
            }
        }
        let manage = CommandId::ManageWidgets;
        let settings = Box::new(|c: &mut Core| c.show_widget_settings(SettingsTab::Widgets));
        items.push(item(ajar_core::l10n::name(manage.name()), manage.symbol(), settings).section());
        let (slots, stored) = (layout.slots(), self.stored_widgets());
        if let Some(index) = layout.index(kind) {
            let to = |neighbour: Option<&Slot>| {
                let (kind, at) = (of(), stored.index(&neighbour?.kind)?);
                Some(Box::new(move |c: &mut Core| c.change_widgets(|l| l.swap_to(&kind, at))))
            };
            if let Some(go) = to(index.checked_sub(1).map(|i| &slots[i])) {
                items.push(item(tr!("Move Left"), "arrow.left", go));
            }
            if let Some(go) = to(slots.get(index + 1)) {
                items.push(item(tr!("Move Right"), "arrow.right", go));
            }
            let sizes = if slots.len() == stored.slots().len() { layout.sizes() } else { &[] };
            for width in sizes.iter().copied().filter(|w| *w != slots[index].span) {
                let kind = of();
                let size = Box::new(move |c: &mut Core| c.change_widgets(|l| l.resize(&kind, width)));
                let row = item(self.width_label(width), "arrow.left.and.right", size);
                items.push(if Some(width) == layout.size(&source.kind, 1) {
                    row.caps(&["Ctrl", "+"])
                } else if Some(width) == layout.size(&source.kind, -1) {
                    row.caps(&["Ctrl", "−"])
                } else {
                    row
                });
            }
        }
        let gone = of();
        items.push(item(tr!("Remove Widget"), "minus.circle", Box::new(move |c| c.change_widgets(|l| l.remove(&gone)))));
        Menu::new(kind.title(), items)
    }
    pub(crate) fn width_label(&self, span: usize) -> String {
        percentage(span as f64 / 12.0, self.calc.region.percent)
    }

    // ---- What the window draws

    /// From a card: what was pressed on it.
    pub(crate) fn widget_intent(&mut self, args: &Value) -> Option<()> {
        let kind = Widget::from_raw(args["kind"].as_str()?)?;
        if !self.widget_slots().iter().any(|s| s.kind == kind) {
            return None;
        }
        let text = args["value"].as_str();
        match args["act"].as_str()? {
            "activate" => self.activate_widget(&kind),
            "page" => self.turn_widget(&kind, args["value"].as_i64()?.signum() as isize),
            "zone" => self.copy_time(&Zone::get(text?)?),
            "note" => self.show_widget_note(text?, &self.notes_folder()),
            "chat" => self.show_widget_chat(text?),
            "meeting" => self.show_meeting(text?),
            "player" => {
                let shown = self.widgets.playback.state.clone();
                let command = match text? {
                    "previous" => Command::Previous,
                    "next" => Command::Next,
                    _ => Command::Toggle,
                };
                self.control_player(&shown, command);
            }
            "actions" => {
                self.palette.selection = 0;
                self.palette.selected_widget = Some(kind);
                self.open_actions();
            }
            _ => return None,
        }
        Some(())
    }
    pub(crate) fn widgets_seen(&mut self, seen: bool) {
        self.widgets.out_of_sight = !seen;
    }
    /// A new webview has nothing yet.
    pub(crate) fn forget_widgets_told(&mut self) {
        self.widgets.told = Value::Null;
    }
    fn publish_widgets(&mut self, layout: &Layout) {
        if !self.palette.is_visible() || self.widget_slots().is_empty() {
            return;
        }
        let cards: Vec<Value> = layout.visible().iter().map(|s| self.widget_card(s, layout)).collect();
        let view = json!({ "cards": cards });
        if self.widgets.told != view {
            self.cx.host.emit("palette", "widgets", view.clone());
            self.widgets.told = view;
        }
    }
    fn widget_card(&self, slot: &Slot, layout: &Layout) -> Value {
        let kind = &slot.kind;
        json!({
            "kind": kind.raw(), "span": slot.span, "title": kind.title(), "primary": self.widget_title(kind),
            "pages": self.widget_pages(kind), "page": self.widget_page(kind), "words": [tr!("Previous Page"), tr!("Next Page")],
            "content": self.widget_content(slot, layout),
        })
    }
    fn widget_content(&self, slot: &Slot, layout: &Layout) -> Value {
        let (kind, span) = (&slot.kind, slot.span);
        if let Some((_, status)) = self.widget_setup(kind) {
            return placeholder(kind, status);
        }
        match kind {
            Widget::Weather => self.weather_card(),
            Widget::WorldClocks => self.clock_card(layout),
            Widget::Notes => {
                let items = self.widget_notes();
                let status = if self.widget_notes_loading() {
                    Some(Status::loading(kind.title(), None))
                } else if self.widget_notes_failed() {
                    Some(Status::new(kind.title(), tr!("Retry")))
                } else {
                    Status::recent(kind, items.len(), layout.hide_titles)
                };
                if let Some(status) = status {
                    return placeholder(kind, status);
                }
                let row = |n: &Summary| {
                    let at = n.modified_at.duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
                    json!({ "id": n.id, "title": n.display_title(), "at": at })
                };
                let rows: Vec<Value> = self.on_page(items, kind).iter().map(row).collect();
                let dated = matches!(span, 4 | 8);
                json!({ "k": "recent", "act": "note", "symbol": kind.symbol(), "rows": rows, "dated": dated })
            }
            Widget::ChatSessions => {
                let items = &self.ai.history.conversations;
                if let Some(status) = Status::recent(kind, items.len(), layout.hide_titles) {
                    return placeholder(kind, status);
                }
                let replying = self.ai.chats.answering();
                let row = |c: &Conversation| {
                    let symbol = replying.contains(&c.id).then(|| ["ellipsis.bubble.fill".to_owned(), tr!("Replying")]);
                    json!({ "id": c.id, "title": c.display_title(), "at": c.updated_at, "says": symbol })
                };
                let rows: Vec<Value> = self.on_page(items, kind).iter().map(row).collect();
                json!({ "k": "recent", "act": "chat", "symbol": kind.symbol(), "rows": rows, "dated": matches!(span, 4 | 8) })
            }
            Widget::AiUsage => {
                let all = self.usage_shown();
                if all.is_empty() {
                    return placeholder(kind, if self.is_reading_usage() {
                        Status::loading(kind.title(), Some(tr!("Checking usage…")))
                    } else if self.usage_providers().is_empty() {
                        Status::no_usage()
                    } else {
                        Status::retry(tr!("Couldn't read usage"))
                    });
                }
                let rows: Vec<Value> = self.on_page(&all, kind).iter().map(|s| self.usage_view(s)).collect();
                json!({ "k": "usage", "rows": rows, "listed": all.len() > 4 })
            }
            Widget::NowPlaying => self.player_card(span),
            Widget::Network | Widget::Memory | Widget::Cpu => graph(kind, &self.widgets.history.points, span, self.calc.region.percent),
            Widget::Agenda => {
                let agenda = self.widget_agenda();
                if agenda.is_empty() {
                    let is_carded = self.carded_meeting().is_some();
                    return placeholder(kind, if is_carded { Status::new(kind.title(), tr!("No other meetings")) } else { Status::no_events() });
                }
                let row = |e: &&Event| {
                    let view = self.meeting_view(e);
                    let at = self.calc.calendar.clock(e.start, false);
                    json!({ "id": e.id, "title": e.title, "color": view.color, "at": at, "pill": view.pill, "soon": view.is_imminent })
                };
                let rows: Vec<Value> = self.on_page(&agenda, kind).iter().map(row).collect();
                json!({ "k": "agenda", "rows": rows, "narrow": self.widget_capacity(kind) == 1 })
            }
            _ => placeholder(kind, Status::no_usage()),
        }
    }
    fn temperature(&self, celsius: f64) -> String {
        if FAHRENHEIT.contains(&self.calc.region.country.as_str()) {
            format!("{}°F", (celsius * 1.8 + 32.0).round() as i64)
        } else {
            format!("{}°C", celsius.round() as i64)
        }
    }
    fn weather_card(&self) -> Value {
        let (kind, now) = (&Widget::Weather, self.now());
        let hours = self.on_page(self.hours_left(), kind);
        let zone = self.weather_place().and_then(|p| Zone::get(&p.zone));
        let (Some(f), Some(zone), Some(first)) = (&self.widgets.forecast, zone, hours.first()) else {
            return placeholder(kind, if self.widgets.weather_failed {
                Status::retry(tr!("Weather unavailable"))
            } else {
                Status::loading(kind.title(), None)
            });
        };
        let calendar = self.calc.calendar.within(&zone);
        let view = |h: &Hour| {
            let time = calendar.clock(calculator::instant(h.date), false);
            json!({ "time": time, "symbol": h.symbol(), "temperature": self.temperature(h.celsius) })
        };
        let mut lead = view(first);
        if first.date <= now {
            lead["time"] = Value::Null;
        }
        let (at, own) = (calculator::instant(f.fetched), &self.calc.calendar);
        json!({
            "k": "weather", "city": f.place.city, "failed": self.widgets.weather_failed, "first": lead,
            "sunny": first.condition.starts_with("clearsky_day"), "hours": hours[1..].iter().map(view).collect::<Vec<_>>(),
            "help": tr!("Updated %@", tr!("%@ at %@", own.text(at, &own.style.medium), own.clock(at, false))),
        })
    }
    fn clock_card(&self, layout: &Layout) -> Value {
        let (at, own) = (calculator::instant(self.now()), &self.calc.calendar);
        let here = Zone::get(&self.calc.region.zone).unwrap_or_else(Zone::utc);
        let rows: Vec<Value> = self
            .on_page(&layout.zones, &Widget::WorldClocks)
            .iter()
            .filter_map(|z| Zone::get(z))
            .map(|zone| {
                let there = own.within(&zone);
                let note = date::day_note(at, &here, &zone, own);
                let (name, time) = (zone.label(), there.clock(at, false));
                let help: Vec<&str> = [name.as_str(), &time, note.trim()].into_iter().filter(|t| !t.is_empty()).collect();
                let day = (!note.is_empty()).then(|| there.text(at, "EEE"));
                json!({ "id": zone.id, "help": help.join(" · "), "name": name, "time": time, "day": day })
            })
            .collect();
        json!({ "k": "clocks", "rows": rows })
    }
    fn player_card(&self, span: usize) -> Value {
        let kind = &Widget::NowPlaying;
        let track = match &self.widgets.playback.state {
            Playback::Loading => return placeholder(kind, Status::loading(kind.title(), None)),
            Playback::Idle => return placeholder(kind, Status::idle()),
            Playback::Track(track) => track,
        };
        let can = |c| track.commands.contains(&c);
        let icon = self.index.entries().iter().find(|e| e.target.eq_ignore_ascii_case(&format!("shell:AppsFolder\\{}", track.player.id)));
        let icon = icon.map_or_else(|| Icon::tile(kind.symbol(), IconTint::Pink), |e| e.icon.clone());
        json!({
            "k": "player", "title": track.title, "artist": track.artist, "playing": track.playing,
            "toggle": can(Command::Toggle), "previous": can(Command::Previous), "next": can(Command::Next),
            "words": { "toggle": toggle_title(track), "previous": tr!("Previous Track"), "next": tr!("Next Track") },
            "duration": track.duration, "position": track.position, "observed": track.observed, "rate": track.rate,
            "art": self.widgets.playback.artwork.as_ref().map(|a| format!("widget-art:{}", a.0)), "icon": icon,
            "span": span,
        })
    }
}

fn toggle_title(track: &Track) -> String {
    match (track.commands.contains(&Command::Toggle), track.playing) {
        (false, _) => tr!("Open"),
        (true, true) => tr!("Pause"),
        (true, false) => tr!("Play"),
    }
}
pub(crate) fn placeholder(kind: &Widget, status: Status) -> Value {
    let icon = match status.icon {
        StatusIcon::Corner => json!(Icon::tile(kind.symbol(), kind.tint())),
        StatusIcon::Play => json!("play"),
        StatusIcon::None => Value::Null,
    };
    json!({ "k": "status", "title": status.title, "detail": status.detail, "icon": icon })
}
/// A line over the last minute, each stretch without a gap on its own. Both ways run from 0 to 1.
pub(crate) fn graph(kind: &Widget, points: &[Metrics], span: usize, percent: u8) -> Value {
    let (last, wide) = (points.last(), span > 4);
    let end = last.map_or(0.0, |p| p.time);
    let line = |color: &str, scale: f64, value: &dyn Fn(&Metrics) -> Option<f64>| {
        let mut runs: Vec<Vec<[f64; 2]>> = vec![];
        let mut goes_on = false;
        for p in points {
            goes_on &= !p.starts_segment;
            let Some(v) = value(p) else {
                goes_on = false;
                continue;
            };
            if !goes_on {
                runs.push(vec![]);
            }
            let short = |n: f64| (n * 1000.0).round() / 1000.0;
            runs.last_mut().unwrap().push([short(1.0 - (end - p.time) / SECONDS), short((v * scale).clamp(0.0, 1.0))]);
            goes_on = true;
        }
        json!({ "color": color, "runs": runs })
    };
    let share = |v: f64| percentage(v, percent);
    let dash = || json!([[ "—", "" ]]);
    match kind {
        Widget::Network => {
            let rates = last.and_then(|p| p.rates);
            let peak = points.iter().filter_map(|p| p.rates).fold(1.0f64, |m, r| m.max(r.down).max(r.up));
            let text = |v: Option<f64>| v.map_or("—".into(), |v| format!("{}/s", file_size(v as u64)));
            json!({
                "k": "graph", "of": "network", "wide": wide,
                "down": [tr!("Download"), text(rates.map(|r| r.down))], "up": [tr!("Upload"), text(rates.map(|r| r.up))],
                "lines": [line("blue", 1.0 / peak, &|p| p.rates.map(|r| r.down)), line("orange", 1.0 / peak, &|p| p.rates.map(|r| r.up))],
            })
        }
        Widget::Cpu => {
            let texts = last.and_then(|p| p.cpu).map_or_else(dash, |cpu| {
                let mut all = vec![];
                if wide {
                    all.push([tr!("User %@", share(cpu.user)), "dim".into()]);
                    all.push([tr!("System %@", share(cpu.system)), "dim".into()]);
                }
                all.push([share(cpu.total()), "strong".into()]);
                json!(all)
            });
            json!({ "k": "graph", "of": "cpu", "symbol": kind.symbol(), "label": tr!("CPU"), "texts": texts,
                    "lines": [line("mint", 1.0, &|p| p.cpu.map(|c| c.total()))] })
        }
        _ => {
            let texts = last.and_then(|p| p.memory).map_or_else(dash, |m| {
                if wide {
                    json!([[share(m.fraction()), "dim"], [format!("{} / {}", file_size(m.used), file_size(m.total)), ""]])
                } else {
                    json!([[file_size(m.used), "strong"]])
                }
            });
            json!({ "k": "graph", "of": "memory", "symbol": kind.symbol(), "label": tr!("Memory"), "texts": texts,
                    "lines": [line("purple", 1.0, &|p| p.memory.map(|m| m.fraction()))] })
        }
    }
}
