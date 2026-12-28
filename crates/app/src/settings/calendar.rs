//! The Calendar page, and the panel that adds an account over it.

use super::{Act, Line, Page};
use crate::calendar::{check_account, Account, Source};
use crate::Core;
use ajar_core::calendar::Span;
use ajar_core::launcher::entry::Icon;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::tr;
use ajar_platform::Choose;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Panels {
    /// The browsers of this PC, by what identifies each.
    pub browsers: Vec<(String, String)>,
    pub draft: Option<Draft>,
}
/// An account that is being added.
pub(super) struct Draft {
    id: u64,
    now: Account,
    secret: String,
    error: Option<String>,
    is_busy: bool,
}
impl Draft {
    fn is_incomplete(&self) -> bool {
        let is_blank = |t: &str| t.trim().is_empty();
        match self.now.source {
            Source::Dav => is_blank(&self.now.address) || is_blank(&self.now.user) || self.secret.is_empty(),
            _ => is_blank(&self.now.address),
        }
    }
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

impl Core {
    fn add_calendar(&mut self, source: Source) {
        self.ids += 1;
        let now = Account { id: uuid::Uuid::new_v4().to_string(), source, name: String::new(), address: String::new(), user: String::new() };
        self.settings.calendar.draft = Some(Draft { id: self.ids, now, secret: String::new(), error: None, is_busy: false });
    }
    fn add_calendar_file(&mut self) {
        let choose = Choose { save_as: None, kind: tr!("Calendar"), extension: "ics", folder: None, at: None };
        self.background(
            move |p| p.choose_file(&choose),
            |c, path| {
                let Some(path) = path else { return };
                c.add_calendar(Source::File);
                c.change_calendar(|d| d.now.address = path);
                c.save_calendar();
            },
        );
    }
    fn change_calendar(&mut self, change: impl FnOnce(&mut Draft)) {
        if let Some(d) = self.settings.calendar.draft.as_mut().filter(|d| !d.is_busy) {
            change(d);
            d.error = None;
        }
    }
    /// Asks the server first, so a typing error shows here and not as an empty schedule.
    fn save_calendar(&mut self) {
        let Some(d) = self.settings.calendar.draft.as_mut().filter(|d| !d.is_busy && !d.is_incomplete()) else { return };
        (d.is_busy, d.error) = (true, None);
        let (id, mut account) = (d.id, d.now.clone());
        let secret = if account.source == Source::Link { account.address.trim().to_owned() } else { d.secret.clone() };
        self.background(
            move |p| {
                account = check_account(p, account, &secret)?;
                if account.source != Source::File {
                    let kept = p.set_secret(&Account::secret_of(&account.id), Some(&secret));
                    kept.map_err(|_| tr!("The credentials could not be saved to Credential Manager."))?;
                }
                Ok(account)
            },
            move |c, done: Result<Account, String>| {
                let is_same = c.settings.calendar.draft.as_ref().is_some_and(|d| d.id == id);
                match done {
                    Ok(account) if is_same => {
                        c.settings.calendar.draft = None;
                        c.keep_calendar_account(account);
                    }
                    // Given up meanwhile, so nothing of it stays.
                    Ok(account) => c.act(move |p| p.set_secret(&Account::secret_of(&account.id), None)),
                    Err(why) => {
                        if let Some(d) = c.settings.calendar.draft.as_mut().filter(|_| is_same) {
                            (d.is_busy, d.error) = (false, Some(why));
                        }
                    }
                }
            },
        );
    }
    pub(super) fn edit_calendar_panel(&mut self, what: &str) -> Option<Value> {
        self.settings.calendar.draft.as_ref()?;
        match what {
            "save" => self.save_calendar(),
            "cancel" => self.settings.calendar.draft = None,
            _ => return None,
        }
        Some(Value::Null)
    }
    pub(super) fn calendar_panel(&self) -> (Value, HashMap<String, Act>) {
        let Some(d) = &self.settings.calendar.draft else { return (Value::Null, HashMap::new()) };
        let (title, subtitle) = match d.now.source {
            Source::Dav => (
                tr!("Add CalDAV Account"),
                tr!("For iCloud, Fastmail, Nextcloud and other CalDAV servers. iCloud and Fastmail need a password made for this app in your account there."),
            ),
            Source::Link => (
                tr!("Subscribe to a Calendar"),
                tr!("Paste the address of an iCal calendar. Google Calendar and Outlook give each calendar a secret one in its settings. It is read only."),
            ),
            Source::File => (tr!("Add Calendar File"), d.now.title()),
        };
        let (page, acts) = self.lines_of(SettingsTab::Calendar, |p| p.calendar_account(d));
        let view = json!({
            "kind": "panel", "id": d.id, "title": title, "subtitle": subtitle, "groups": page["groups"], "saves": true, "enters": true,
            "off": d.is_busy || d.is_incomplete(), "error": d.error,
            "words": { "cancel": tr!("Cancel"), "save": if d.is_busy { tr!("Checking…") } else { tr!("Add") } },
        });
        (view, acts)
    }
}

impl Page<'_> {
    fn calendar_account(&mut self, d: &Draft) {
        self.untitled("account");
        if d.now.source == Source::Dav {
            self.line(Line::item("address", tr!("Server")).typed(&d.now.address, "https://caldav.icloud.com", &tr!("Server"), json!({}), |c, v| {
                c.change_calendar(|d| d.now.address = text(v).into());
            }))
            .line(Line::item("user", tr!("User Name")).typed(&d.now.user, "name@example.com", &tr!("User Name"), json!({}), |c, v| {
                c.change_calendar(|d| d.now.user = text(v).into());
            }))
            .line(Line::item("password", tr!("Password")).typed(&d.secret, tr!("App password"), &tr!("Password"), json!({ "secret": true }), |c, v| {
                c.change_calendar(|d| d.secret = text(v).into());
            }));
        } else if d.now.source == Source::Link {
            self.line(Line::item("address", tr!("Address")).typed(&d.now.address, "https://", &tr!("Address"), json!({}), |c, v| {
                c.change_calendar(|d| d.now.address = text(v).into());
            }));
        }
        self.line(Line::item("name", tr!("Name")).typed(&d.now.name, tr!("Optional label"), &tr!("Name"), json!({}), |c, v| {
            c.change_calendar(|d| d.now.name = text(v).into());
        }));
    }

    pub(super) fn calendar(&mut self) {
        let c = self.c;
        let on = c.calendar_is_on();
        let says = match c.calendar_span() {
            Span::Today => tr!("Reads today's events for join links. Asks only the calendars you add."),
            Span::TodayAndTomorrow => tr!("Reads today's and tomorrow's events for join links. Asks only the calendars you add."),
            Span::NextSevenDays => tr!("Reads the next 7 days' events for join links. Asks only the calendars you add."),
        };
        let shows = c.defaults.bool(Key::CalendarShowInLauncher);
        let nexts = [(1, "1"), (3, "3"), (5, "5")].map(|(n, text)| (n.into(), tr!("%@ next", text)));
        let tab = self.tab;
        self.untitled(tab.title())
            .line(Line::new("Join meetings from Ajar").lead(tab).sub(says).toggle(on, Core::switch_calendar))
            .line(Line::new("Show in launcher").dim(!on).switch(c, Key::CalendarShowInLauncher))
            .line(
                Line::new("Upcoming meetings in launcher")
                    .dim(!(on && shows))
                    .choice(c, Key::CalendarLauncherLimit, nexts.into_iter().chain([(0.into(), tr!("All"))]).collect()),
            );
        self.calendar_accounts(on);
        self.calendars(on);
        self.calendar_joining(on);
        self.calendar_tray(on);
        self.feature_commands("Commands", on, &[]);
    }
    fn calendar_joining(&mut self, on: bool) {
        let c = self.c;
        let joins = c.defaults.bool(Key::AutoJoinMeetings);
        let leads = [1, 2, 5, 10, 15].map(|n: i64| (n.into(), tr!("%@ minutes", n.to_string())));
        let mut browsers = vec![json!({ "value": null, "title": tr!("Default Browser") })];
        browsers.extend(c.settings.calendar.browsers.iter().map(|(id, name)| json!({ "value": id, "title": name })));
        // One that was removed reads as the default, which joining falls back to.
        let chosen = c.defaults.get(Key::MeetingBrowser).clone();
        let chosen = if browsers.iter().any(|b| b["value"] == chosen) { chosen } else { Value::Null };
        self.group("Joining")
            .enabled(on)
            .line(Line::new("Show the meeting card").sub(tr!("Before and after a meeting starts.")).choice(c, Key::JoinWindowMinutes, leads.into()))
            .line(Line::new("Auto Join Meetings").sub(tr!("As they start.")).switch(c, Key::AutoJoinMeetings))
            .line(Line::new("Only join known meeting services").dim(!joins).switch(c, Key::AutoJoinNamedProvidersOnly).small(String::new()))
            .line(Line::new("Confirm before joining").dim(!joins).switch(c, Key::AutoJoinConfirms).small(String::new()))
            .line(Line::new("Camera Preview").sub(tr!("Before joining a meeting.")).switch(c, Key::CameraPreview))
            .line(
                Line::new("Open Meeting Links In")
                    .sub(tr!("When no meeting app handles the link."))
                    .pick(chosen, browsers, |c, v| c.set_setting(Key::MeetingBrowser, v.clone())),
            );
    }
    fn calendar_tray(&mut self, on: bool) {
        let c = self.c;
        let has_icon = c.defaults.int(Key::CalendarMenuBarDisplay) != 0;
        let displays = vec![(0.into(), tr!("Disabled")), (1.into(), tr!("Meeting Icon")), (2.into(), tr!("Meeting Title"))];
        let spans = Span::ALL.map(|s| ((s as i64).into(), s.title())).to_vec();
        let leads = [2, 5, 10, 30].map(|n: i64| (n.into(), tr!("%@ minutes before", n.to_string())));
        let hides = [5, 10, 30].map(|n: i64| (n.into(), tr!("After %@ minutes", n.to_string())));
        let hides = [((-1).into(), tr!("Keep visible — show time left")), (0.into(), tr!("Automatically"))].into_iter().chain(hides);
        let sub = if c.defaults.int(Key::CalendarMenuBarDisplay) == 2 {
            tr!("Windows has no room for words there, so the title shows when you point at the icon.")
        } else {
            tr!("Separate from the %@ icon.", ajar_core::brand::NAME)
        };
        self.group("System Tray")
            .enabled(on)
            .line(Line::new("Calendar in System Tray").sub(sub).choice(c, Key::CalendarMenuBarDisplay, displays))
            .line(Line::new("Days to Show").sub(tr!("In the menu, My Schedule and launcher search.")).choice(c, Key::CalendarSpan, spans))
            .line(
                Line::new("Show Upcoming Events")
                    .sub(tr!("When the next event appears."))
                    .dim(!has_icon)
                    .choice(c, Key::MenuBarEvents, [(0.into(), tr!("Today"))].into_iter().chain(leads).collect()),
            )
            .line(Line::new("Only show events with meetings").dim(!has_icon).switch(c, Key::MenuBarLinkedEventsOnly).small(String::new()))
            .line(Line::new("Hide when there are no upcoming events").dim(!has_icon).switch(c, Key::CalendarMenuBarHidesWhenEmpty).small(String::new()))
            .line(Line::new("Hide Current Event").sub(tr!("Once it has started.")).dim(!has_icon).choice(c, Key::HideCurrentEvent, hides.collect()));
    }
    fn calendar_accounts(&mut self, on: bool) {
        let c = self.c;
        self.group("Accounts").enabled(on).footer(tr!("Passwords and secret addresses are kept in Credential Manager."));
        for a in Account::all(&c.defaults) {
            let (kind, symbol) = match a.source {
                Source::Dav => ("CalDAV".into(), "person.circle.fill"),
                Source::Link => (tr!("Subscription"), "link"),
                Source::File => (tr!("Calendar File"), "calendar"),
            };
            let title = a.title();
            let gone = a.id.clone();
            let mut line = Line::item(&a.id, title.clone()).icon(Icon::plain(symbol));
            line = match c.calendar_error(&a.id) {
                Some(why) => line.sub(why).with("tone", "warning"),
                None => line.sub(kind),
            };
            if c.calendars_are_being_read() {
                line = line.busy();
            }
            self.line(line.remove(tr!("Remove %@", title), move |c| c.remove_calendar_account(&gone)));
        }
        self.line(
            Line::bar("add account")
                .button(tr!("Add CalDAV Account…"), |c| c.add_calendar(Source::Dav))
                .button(tr!("Subscribe to a Calendar…"), |c| c.add_calendar(Source::Link))
                .button(tr!("Add Calendar File…"), Core::add_calendar_file),
        );
        let writable: Vec<Value> =
            c.calendar.calendars.iter().filter(|l| l.can_write).map(|l| json!({ "value": l.id, "title": l.name })).collect();
        if let Some(now) = c.calendar_for_new_events() {
            self.line(Line::new("New events go to").pick(now.id.clone().into(), writable, |c, v| c.set_calendar_for_new_events(text(v))));
        }
    }
    fn calendars(&mut self, on: bool) {
        let c = self.c;
        let (filter, hidden) = (c.settings.filter.trim().to_lowercase(), c.hidden_calendars());
        self.group("Calendars").enabled(on);
        self.filter_line(tr!("Search calendars…"));
        let has = |t: &str| t.to_lowercase().contains(&filter);
        let found: Vec<_> = c.calendar.calendars.iter().filter(|l| filter.is_empty() || has(&l.name) || has(&l.account_name)).collect();
        if found.is_empty() {
            let says = if !filter.is_empty() {
                tr!("No matches for “%@”.", c.settings.filter)
            } else if on {
                tr!("No calendars on this PC.")
            } else {
                tr!("Nothing to show yet.")
            };
            self.line(Line::note(says).with("middle", true));
        }
        for l in found {
            let id = l.id.clone();
            let line = Line::item(&l.id, l.name.clone()).sub(l.account_name.clone());
            let label = tr!("Include %@ in meetings", l.name);
            self.line(line.check(!hidden.contains(&l.id), label, String::new(), move |c, on| c.show_calendar(&id, on)));
        }
    }
}
