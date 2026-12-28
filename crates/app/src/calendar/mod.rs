//! Meetings: reading the calendars the user added, joining, joining by itself, and what stands in the tray.
//! There is no system calendar to ask as the original does, so the accounts are the user's own: CalDAV servers,
//! calendars published at an address, and files.

pub mod icon;
mod read;

use crate::dialog::{Button, Dialog, Role, Tone};
use crate::flyout::{self, Item};
use crate::menu::{Menu, MenuItem};
use crate::view::Meeting;
use crate::{calculator, Core};
use ajar_core::brand;
use ajar_core::calc::Timestamp;
use ajar_core::calendar::{self, Details, Draft, Event, Span, Summary, Window};
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::{AppEntry, CommandId, Kind};
use ajar_core::palette::{PaletteMode, Shortcut};
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::tr;
use icon::TrayIcon;
pub use read::{check as check_account, Account, Listed, Source};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

/// Covers the day rolling over and a computer that slept.
const STALE: f64 = 10.0 * 60.0;
/// Opening the palette asks again, but not each time: these are other people's servers.
const FRESH: f64 = 60.0;

/// The form of Create Event. Kept while the palette is hidden.
#[derive(Default)]
pub struct Editor {
    pub id: u64,
    pub draft: Draft,
    /// The title the form opened with; it keeps what is typed itself.
    pub first: String,
    pub is_saving: bool,
}

#[derive(Default)]
pub struct Meetings {
    pub(crate) events: Vec<Event>,
    details: HashMap<String, Details>,
    pub(crate) calendars: Vec<Listed>,
    shelf: read::Shelf,
    /// Moves with every change of what is shown.
    pub(crate) revision: u64,
    read_at: Option<f64>,
    is_reading: bool,
    /// Something changed during a read.
    again: bool,
    /// What a read started for; one that ends for an older one is dropped.
    run: u64,
    is_ticking: bool,
    was_visible: bool,
    /// When joining by itself was switched on. A meeting already under way then is never joined.
    armed_at: Option<f64>,
    joined: HashSet<String>,
    dismissed: HashSet<String>,
    /// The meeting whose page is open.
    pub(crate) shown: Option<String>,
    pub(crate) editor: Option<Editor>,
    tray: Option<TrayIcon>,
}

pub(crate) const COMMANDS: [CommandId; 5] = [
    CommandId::JoinNextMeeting,
    CommandId::CopyMeetingLink,
    CommandId::MySchedule,
    CommandId::OpenInCalendar,
    CommandId::CreateEvent,
];

impl Core {
    pub(crate) fn calendar_is_on(&self) -> bool {
        self.defaults.bool(Key::CalendarEnabled)
    }
    fn instant(&self) -> Timestamp {
        calculator::instant(self.now())
    }
    pub(crate) fn calendar_span(&self) -> Span {
        Span::of(self.defaults.int(Key::CalendarSpan))
    }
    /// The window every surface reads, so the card, the shortcut and the schedule can't disagree.
    fn join_window(&self) -> Window {
        Window { lead_minutes: self.defaults.int(Key::JoinWindowMinutes) }
    }
    pub(crate) fn agenda(&self) -> Vec<&Event> {
        if self.calendar_is_on() {
            calendar::agenda(&self.calendar.events, self.instant())
        } else {
            vec![]
        }
    }
    /// The meeting the join card shows.
    pub(crate) fn carded_meeting(&self) -> Option<&Event> {
        self.join_window().carded(&self.calendar.events, self.instant()).filter(|_| self.calendar_is_on())
    }
    pub(crate) fn meeting(&self, id: &str) -> Option<&Event> {
        self.calendar.events.iter().find(|e| e.id == id)
    }
    pub(crate) fn meeting_of_entry(&self, entry: &str) -> Option<&Event> {
        Event::id_of_entry(entry).and_then(|id| self.meeting(id))
    }
    pub(crate) fn meeting_details(&self) -> Option<(&Event, &Details)> {
        let e = self.meeting(self.calendar.shown.as_deref()?)?;
        Some((e, self.calendar.details.get(&e.id)?))
    }

    // ---- The switch

    /// Turning it on is also consent, so it asks first.
    pub(crate) fn switch_calendar(&mut self, on: bool) {
        if !on || self.calendar_is_on() {
            return self.set_setting(Key::CalendarEnabled, on.into());
        }
        let name = brand::NAME;
        let message = match self.calendar_span() {
            Span::Today => tr!("%@ reads today's events to find join links. It asks only the calendars you add.", name),
            Span::TodayAndTomorrow => {
                tr!("%@ reads today's and tomorrow's events to find join links. It asks only the calendars you add.", name)
            }
            Span::NextSevenDays => {
                tr!("%@ reads the next 7 days' events to find join links. It asks only the calendars you add.", name)
            }
        };
        let dialog = Dialog::confirm(tr!("Enable calendar?"), tr!("Continue"), Role::Standard)
            .message(message)
            .symbol("calendar", Tone::Neutral);
        self.confirm(dialog, |c| c.set_setting(Key::CalendarEnabled, true.into()));
    }
    pub(crate) fn calendar_setting_changed(&mut self, key: Key) {
        match key {
            Key::CalendarEnabled if self.calendar_is_on() => self.reload_calendars(),
            Key::CalendarEnabled => {
                self.cancel_event();
                if matches!(self.palette.mode(), PaletteMode::Schedule | PaletteMode::MeetingDetails) {
                    self.palette.prepare(PaletteMode::Launcher);
                }
                let old = std::mem::take(&mut self.calendar);
                self.calendar = Meetings {
                    run: old.run + 1,
                    revision: old.revision + 1,
                    is_ticking: old.is_ticking,
                    tray: old.tray,
                    ..Meetings::default()
                };
            }
            Key::CalendarSpan => self.reload_calendars(),
            _ => {}
        }
    }

    // ---- When

    /// Follows whatever was changed: what is read, what the launcher lists, and the tray.
    pub(crate) fn sync_calendar(&mut self) {
        let is_visible = self.palette.is_visible();
        let has_opened = !std::mem::replace(&mut self.calendar.was_visible, is_visible) && is_visible;
        let is_on = self.calendar_is_on();
        let joins = is_on && self.defaults.bool(Key::AutoJoinMeetings);
        self.calendar.armed_at = joins.then(|| self.calendar.armed_at.unwrap_or(self.now()));
        if is_on {
            let age = self.calendar.read_at.map_or(f64::INFINITY, |at| self.now() - at);
            if has_opened && age >= FRESH {
                self.reload_calendars();
            }
            let is_watched = is_visible || joins || self.defaults.int(Key::CalendarMenuBarDisplay) != 0;
            if is_watched && !std::mem::replace(&mut self.calendar.is_ticking, true) {
                let wait = 60.0 - self.now().rem_euclid(60.0) + 0.02;
                self.later(Duration::from_secs_f64(wait), |c| {
                    c.calendar.is_ticking = false;
                    c.calendar_minute();
                });
            }
        }
        self.publish_meetings();
        self.show_calendar_icon();
    }
    /// A new minute: a meeting may have begun, and what was read may be old.
    pub fn calendar_minute(&mut self) {
        if !self.calendar_is_on() {
            return;
        }
        let now = self.now();
        let is_old = self.calendar.read_at.is_none_or(|at| {
            let day = |at: f64| self.calc.calendar.date(calculator::instant(at));
            now - at >= STALE || day(at) != day(now)
        });
        if is_old {
            self.reload_calendars();
        }
        self.auto_join();
    }
    pub(crate) fn reload_calendars(&mut self) {
        if !self.calendar_is_on() {
            return;
        }
        if std::mem::replace(&mut self.calendar.is_reading, true) {
            self.calendar.again = true;
            return;
        }
        self.calendar.again = false;
        self.calendar.read_at = Some(self.now());
        let run = self.calendar.run;
        let (accounts, hidden) = (Account::all(&self.defaults), self.hidden_calendars());
        let (shelf, own, now) = (std::mem::take(&mut self.calendar.shelf), self.calc.calendar.clone(), self.instant());
        let days = self.calendar_span().interval(now, &own);
        self.background(
            move |p| read::read(p, &accounts, shelf, &hidden, days, &own),
            move |c, (shelf, found)| {
                if c.calendar.run != run {
                    return;
                }
                c.calendar.is_reading = false;
                c.calendar.calendars = shelf.listed();
                c.calendar.shelf = shelf;
                let (events, details): (Vec<Event>, HashMap<String, Details>) =
                    found.into_iter().map(|o| (o.event.clone(), (o.event.id, o.details))).unzip();
                (c.calendar.events, c.calendar.details) = (events, details);
                let live: HashSet<&str> = c.calendar.events.iter().map(|e| e.id.as_str()).collect();
                c.calendar.dismissed.retain(|id| live.contains(id.as_str()));
                c.calendar.revision += 1;
                if c.calendar.again {
                    c.reload_calendars();
                }
            },
        );
    }

    // ---- The user's calendars

    pub(crate) fn hidden_calendars(&self) -> HashSet<String> {
        self.defaults.raw_list(read::HIDDEN).into_iter().collect()
    }
    pub(crate) fn show_calendar(&mut self, id: &str, on: bool) {
        let mut hidden = self.hidden_calendars();
        if on {
            hidden.remove(id)
        } else {
            hidden.insert(id.to_owned())
        };
        let mut hidden: Vec<String> = hidden.into_iter().collect();
        hidden.sort();
        self.defaults.set_raw(read::HIDDEN, hidden.into());
        // What is hidden goes at once, whatever its server is doing.
        self.calendar.events.retain(|e| on || e.calendar_id != id);
        self.calendar.revision += 1;
        self.reload_calendars();
    }
    pub(crate) fn calendar_error(&self, account: &str) -> Option<&str> {
        self.calendar.shelf.error(account)
    }
    /// Why there is nothing, if no account at all could be read.
    pub(crate) fn calendar_trouble(&self) -> Option<String> {
        if !self.calendar.calendars.is_empty() {
            return None;
        }
        Account::all(&self.defaults).iter().find_map(|a| self.calendar_error(&a.id)).map(str::to_owned)
    }
    pub(crate) fn has_calendar_accounts(&self) -> bool {
        !Account::all(&self.defaults).is_empty()
    }
    pub(crate) fn calendars_are_being_read(&self) -> bool {
        self.calendar.is_reading
    }
    pub(crate) fn keep_calendar_account(&mut self, account: Account) {
        let mut all = Account::all(&self.defaults);
        all.push(account);
        Account::save(&mut self.defaults, &all);
        self.reload_calendars();
    }
    pub(crate) fn remove_calendar_account(&mut self, id: &str) {
        let mut all = Account::all(&self.defaults);
        all.retain(|a| a.id != id);
        Account::save(&mut self.defaults, &all);
        let name = Account::secret_of(id);
        self.act(move |p| p.set_secret(&name, None));
        self.calendar.calendars.retain(|c| c.account != id);
        self.reload_calendars();
    }

    // ---- The launcher's rows

    /// "Show in launcher" is only about these, so My Schedule can be found without them.
    fn publish_meetings(&mut self) {
        let shows = self.defaults.bool(Key::CalendarShowInLauncher);
        let most = Some(self.defaults.int(Key::CalendarLauncherLimit) as usize).filter(|n| *n > 0).unwrap_or(usize::MAX);
        let entries: Vec<AppEntry> = self.agenda().into_iter().take(if shows { most } else { 0 }).map(entry).collect();
        let is_same = {
            let key = |e: &AppEntry| (e.id.clone(), e.name.clone(), e.icon.clone(), e.keywords.clone());
            self.index.of(Kind::Meeting).map(key).eq(entries.iter().map(key))
        };
        if !is_same {
            self.index.set(Kind::Meeting, entries);
        }
    }
    /// What a row says of a meeting besides its title.
    pub(crate) fn meeting_view(&self, e: &Event) -> Meeting {
        let (now, own) = (self.instant(), &self.calc.calendar);
        let pill = calendar::row_pill(e, now, own);
        let ahead = |seconds: f64| calculator::instant(self.now() + seconds);
        Meeting {
            color: e.color.clone(),
            range: e.range(own),
            is_live: e.is_in_progress(now),
            is_imminent: pill.as_ref().is_some_and(|p| p.is_imminent),
            pill: pill.map(|p| p.text),
            room: [calendar::countdown(ahead(3600.0), now), calendar::day_label(ahead(86_400.0), own)],
        }
    }
    pub(crate) fn meeting_card(&self, e: &Event) -> serde_json::Value {
        let range = e.range(&self.calc.calendar);
        let sub = e.link.as_ref().map_or(range.clone(), |l| format!("{range} · {}", l.provider.title()));
        serde_json::json!({
            "kind": "meeting", "symbol": e.symbol(), "title": e.title, "color": e.color, "subtitle": sub,
            "countdown": calendar::countdown(e.start, self.instant()),
        })
    }
    pub(crate) fn meeting_verb(e: &Event) -> String {
        if e.link.is_some() {
            tr!("Join Meeting")
        } else {
            tr!("Open in Calendar")
        }
    }
    /// The actions of a meeting, the same wherever it stands.
    pub(crate) fn meeting_menu(e: &Event, offers_details: bool) -> Menu {
        let item = |title: String, symbol: &str, act: fn(&mut Core, &Event)| {
            let e = e.clone();
            MenuItem::new(title, symbol, move |c| act(c, &e))
        };
        let mut items = vec![];
        if e.link.is_some() {
            items.push(item(tr!("Join Meeting"), "video.fill", |c, e| c.join(e, false)).caps(&["↵"]));
            items.push(item(tr!("Copy Meeting Link"), "link", Core::copy_meeting_link).caps(&["Ctrl", "↵"]));
        }
        let open = item(tr!("Open in Calendar"), "calendar", |c, _| c.open_calendar_app()).section();
        items.push(if e.link.is_some() { open.key(Shortcut::OpenInApp) } else { open.caps(&["↵"]) });
        if offers_details {
            items.push(item(tr!("Show Details"), "info.circle", |c, e| c.show_meeting(&e.id)).key(Shortcut::ShowDetails));
        }
        Menu::new(e.title.clone(), items)
    }
    /// Ctrl ↵: false for a meeting without a link, which leaves the key alone.
    pub(crate) fn meeting_secondary(&mut self, e: &Event) -> bool {
        if e.link.is_some() {
            self.copy_meeting_link(e);
        }
        e.link.is_some()
    }
    pub(crate) fn meeting_shortcut(&mut self, s: Shortcut, e: &Event, offers_details: bool) -> bool {
        match s {
            Shortcut::OpenInApp => self.open_calendar_app(),
            Shortcut::ShowDetails if offers_details => self.show_meeting(&e.id),
            _ => return false,
        }
        true
    }

    // ---- The commands

    pub(crate) fn run_calendar_command(&mut self, command: CommandId) {
        match command {
            CommandId::MySchedule => self.toggle_palette(Some(PaletteMode::Schedule)),
            CommandId::CreateEvent => self.create_event(),
            CommandId::OpenInCalendar => {
                let has_any = !self.agenda().is_empty();
                if has_any {
                    self.open_calendar_app()
                } else {
                    self.say(&self.calendar_span().nothing_scheduled())
                }
            }
            _ => {
                let next =
                    self.join_window().joinable(&self.calendar.events, self.instant()).filter(|_| self.calendar_is_on()).cloned();
                match next {
                    None => self.say(&tr!("Nothing to join right now")),
                    Some(e) if command == CommandId::CopyMeetingLink => self.copy_meeting_link(&e),
                    Some(e) => self.join(&e, false),
                }
            }
        }
    }
    /// A miss passes, so it needs no dialog to dismiss.
    fn say(&mut self, message: &str) {
        self.hide_palette(false);
        self.hud("neutral", message);
    }
    pub(crate) fn copy_meeting_link(&mut self, e: &Event) {
        let Some(link) = &e.link else { return self.say(&tr!("This meeting has no link")) };
        let url = link.url.clone();
        self.hide_palette(false);
        self.background(
            move |p| p.copy_text(&url),
            |c, done| match done {
                Ok(()) => c.hud("success", &tr!("Meeting link copied")),
                Err(_) => c.report(&tr!("Couldn’t copy to clipboard.")),
            },
        );
    }
    pub(crate) fn show_meeting(&mut self, id: &str) {
        if self.meeting(id).is_some() {
            self.calendar.shown = Some(id.into());
            self.navigate(PaletteMode::MeetingDetails);
        }
    }
    /// The app calendars open in. Windows' own only shows itself, so no single event can be asked for.
    pub(crate) fn open_calendar_app(&mut self) {
        self.hide_palette(false);
        self.background(
            |p| {
                let app = p.opener("event.ics").filter(|a| !a.0.is_empty());
                // Outlook opened by its program shows the mail; its own link shows the calendar.
                let is_outlook = app.as_ref().is_some_and(|a| a.1.to_lowercase().contains("outlook"));
                match app {
                    Some((program, _)) if !is_outlook => p.open(&program),
                    _ if p.handles_links("outlookcal") => p.open("outlookcal:"),
                    Some((program, _)) => p.open(&program),
                    None => Err(ajar_platform::Error(tr!("No calendar app is on this PC."))),
                }
            },
            |c, done| {
                if let Err(e) = done {
                    c.report(&e.0);
                }
            },
        );
    }

    // ---- Joining

    fn auto_join(&mut self) {
        let Some(armed_at) = self.calendar.armed_at.filter(|_| self.dialog.is_none()) else { return };
        let named_only = self.defaults.bool(Key::AutoJoinNamedProvidersOnly);
        let armed_at = calculator::instant(armed_at);
        let due = calendar::auto_join(
            &self.calendar.events,
            self.instant(),
            self.join_window(),
            armed_at,
            named_only,
            &self.calendar.joined,
        );
        let Some(e) = due.cloned() else { return };
        // Before it asks, so a no isn't asked again a minute later.
        self.calendar.joined.insert(e.id.clone());
        self.join(&e, true);
    }
    /// `is_uninvited` marks one that joins by itself, the only case that may have to ask.
    pub(crate) fn join(&mut self, e: &Event, is_uninvited: bool) {
        if e.link.is_none() {
            return self.open_calendar_app();
        }
        self.hide_palette(false);
        let e = e.clone();
        // The preview is itself a question, so it stands in for the other when both are on.
        if self.defaults.bool(Key::CameraPreview) {
            return self.preview_camera(e);
        }
        if !is_uninvited || !self.defaults.bool(Key::AutoJoinConfirms) {
            return self.open_meeting(e);
        }
        let buttons = vec![Button::new(tr!("Join"), Role::Standard), Button::new(tr!("Not Now"), Role::Cancel)];
        let dialog = Dialog::new(tr!("Join %@?", e.title), buttons)
            .message(calendar::countdown(e.start, self.instant()))
            .symbol(e.symbol(), Tone::Neutral);
        self.confirm(dialog, |c| c.open_meeting(e));
    }
    /// In the meeting's own app if it is there, else in the browser chosen for it, else in the default one.
    pub(crate) fn open_meeting(&mut self, e: Event) {
        let Some(link) = e.link else { return };
        let browser = self.defaults.opt_str(Key::MeetingBrowser).map(str::to_owned);
        let written = link.url.clone();
        self.background(
            move |p| {
                let app = link.app_url().filter(|url| url.split_once(':').is_some_and(|(scheme, _)| p.handles_links(scheme)));
                match (app, browser.filter(|b| p.is_installed(b) || p.browsers().iter().any(|x| x.0 == *b))) {
                    (Some(url), _) => p.open(&url),
                    (None, Some(browser)) => p.open_with(&link.web_url(), Some(&browser), false),
                    (None, None) => p.open(&link.web_url()),
                }
            },
            move |c, done| {
                if done.is_err() {
                    let message = tr!("Nothing on this PC would open %@.", written);
                    c.notice(tr!("Couldn't open the meeting link"), message, "video.slash", Tone::Danger);
                }
            },
        );
    }

    // ---- A new event

    fn create_event(&mut self) {
        if !self.calendar_is_on() {
            return self.say(&tr!("Turn Calendar on in Settings first"));
        }
        if self.palette.is_visible() && self.palette.mode() == PaletteMode::EventEditor {
            return self.hide_palette(true);
        }
        if self.calendar.editor.is_none() {
            self.ids += 1;
            self.calendar.editor = Some(Editor { id: self.ids, ..Editor::default() });
        }
        if let Some(e) = &mut self.calendar.editor {
            e.first.clone_from(&e.draft.title);
        }
        if self.palette.is_visible() {
            self.navigate(PaletteMode::EventEditor);
        } else {
            self.show_palette(PaletteMode::EventEditor, false, None);
        }
    }
    pub(crate) fn save_event(&mut self) {
        let Some(e) = self.calendar.editor.as_mut().filter(|e| e.draft.is_valid() && !e.is_saving) else { return };
        let (id, draft) = (e.id, e.draft.clone());
        let Some(to) = self.calendar_for_new_events().cloned() else {
            return self.event_failed(tr!("No calendar on this PC accepts new events."));
        };
        let Some(account) = Account::all(&self.defaults).into_iter().find(|a| a.id == to.account) else { return };
        if let Some(e) = &mut self.calendar.editor {
            e.is_saving = true;
        }
        let (now, uid) = (self.instant(), uuid::Uuid::new_v4().to_string());
        self.background(
            move |p| {
                let text = calendar::ics::write(&uid, draft.title.trim(), (draft.start(now), draft.end(now)), now);
                read::add(p, &account, &to.id, &uid, text)
            },
            move |c, done| {
                let is_same = c.calendar.editor.as_ref().is_some_and(|e| e.id == id);
                match done {
                    Ok(()) => {
                        if is_same {
                            c.cancel_event();
                        }
                        c.hud("success", &tr!("Event created"));
                        c.reload_calendars();
                    }
                    Err(why) => {
                        if let Some(e) = c.calendar.editor.as_mut().filter(|_| is_same) {
                            e.is_saving = false;
                        }
                        c.event_failed(why);
                    }
                }
            },
        );
    }
    fn event_failed(&mut self, why: String) {
        self.notice(tr!("Couldn't create the event"), why, "calendar.badge.exclamationmark", Tone::Danger);
    }
    pub(crate) fn cancel_event(&mut self) {
        if self.palette.mode() == PaletteMode::EventEditor && !self.palette.pop(true) {
            self.hide_palette(true);
            self.palette.prepare(PaletteMode::Launcher);
        }
        self.calendar.editor = None;
    }
    /// The one the user chose, else the first that takes any.
    pub(crate) fn calendar_for_new_events(&self) -> Option<&Listed> {
        let chosen = self.defaults.raw(read::DEFAULT).and_then(|v| v.as_str());
        let open = || self.calendar.calendars.iter().filter(|c| c.can_write);
        open().find(|c| Some(c.id.as_str()) == chosen).or_else(|| open().next())
    }
    pub(crate) fn set_calendar_for_new_events(&mut self, id: &str) {
        self.defaults.set_raw(read::DEFAULT, id.into());
    }

    // ---- The tray

    fn tray_event(&self) -> Option<&Event> {
        let minutes = |key| self.defaults.int(key);
        let summary = Summary {
            lead_minutes: Some(minutes(Key::MenuBarEvents)).filter(|m| *m != 0),
            hide_after_minutes: Some(minutes(Key::HideCurrentEvent)).filter(|m| *m >= 0),
            linked_only: self.defaults.bool(Key::MenuBarLinkedEventsOnly),
        };
        summary.event(&self.calendar.events, self.instant(), &self.calendar.dismissed, &self.calc.calendar)
    }
    fn calendar_icon(&self) -> Option<TrayIcon> {
        let display = self.defaults.int(Key::CalendarMenuBarDisplay);
        if !self.calendar_is_on() || display == 0 {
            return None;
        }
        let e = self.tray_event();
        if e.is_none() && self.defaults.bool(Key::CalendarMenuBarHidesWhenEmpty) {
            return None;
        }
        let (now, has_title) = (self.instant(), display == 2);
        let says = match e {
            Some(e) if has_title => format!("{} • {}", Summary::title(&e.title), calendar::tray_countdown(e, now)),
            Some(e) => e.title.clone(),
            None if has_title && !calendar::has_upcoming(&self.calendar.events, now, &self.calc.calendar) => {
                tr!("No upcoming events")
            }
            None => tr!("no current meeting"),
        };
        Some(TrayIcon {
            symbol: e.map_or("calendar", Event::symbol),
            // The taskbar has no room for the title, which stands in the tip.
            dot: e.filter(|_| has_title).and_then(|e| e.color.clone()),
            tip: format!("{}: {says}", brand::NAME),
        })
    }
    fn show_calendar_icon(&mut self) {
        let icon = self.calendar_icon();
        if icon.is_none() && self.flyout_is(flyout::Kind::Calendar) {
            self.close_flyout();
        }
        if icon != self.calendar.tray {
            self.cx.host.show_calendar_tray(icon.clone());
            self.calendar.tray = icon;
        }
    }
    pub(crate) fn calendar_rows(&self) -> Vec<flyout::Row> {
        use flyout::Row;
        let mut rows = vec![];
        if let Some(e) = self.tray_event() {
            if e.link.is_some() {
                let one = e.clone();
                rows.push(Row::Item(Item::new(tr!("Join %@", e.title), move |c| c.join(&one, false)).icon(e.symbol(), None)));
            }
            rows.push(Row::Item(Item::new(tr!("Open in Calendar"), Core::open_calendar_app).icon("calendar", None)));
            let id = e.id.clone();
            // The one that was drawn, for another may have taken its place since.
            let dismiss = move |c: &mut Core| {
                c.calendar.dismissed.insert(id.clone());
            };
            rows.push(Row::Item(Item::new(tr!("Dismiss Event"), dismiss).icon("xmark.circle", None)));
            rows.push(Row::Separator);
        }
        let (now, own) = (self.instant(), &self.calc.calendar);
        for (day, events) in calendar::by_day(&self.agenda(), now, own) {
            rows.push(Row::Heading(day.title(own)));
            for e in events {
                let one = e.clone();
                let symbol = if e.is_in_progress(now) { "circle.fill" } else { "circle" };
                let item = Item::new(format!("{} {}", e.range(own), e.title), move |c| c.join(&one, false));
                rows.push(Row::Item(item.icon(symbol, Some(e.color.clone().unwrap_or_default()))));
            }
            rows.push(Row::Separator);
        }
        let schedule = Item::new(ajar_core::l10n::name(CommandId::MySchedule.name()), |c| c.run_command(CommandId::MySchedule));
        rows.push(Row::Item(schedule.icon("calendar.day.timeline.left", None).key("O")));
        let settings = Item::new(tr!("Calendar Settings…"), |c| c.open_settings(Some(SettingsTab::Calendar.slug())));
        rows.push(Row::Item(settings.icon("gearshape", None).key(",")));
        rows
    }
}

fn entry(e: &Event) -> AppEntry {
    let icon = Icon::tile(e.symbol(), SettingsTab::Calendar.tint());
    let mut entry = AppEntry::new(e.entry_id(), e.title.clone(), Kind::Meeting, icon);
    entry.keywords = vec![e.calendar_name.clone()];
    entry.build_search_profile();
    entry
}
