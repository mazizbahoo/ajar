//! The calendar in the app: accounts, what is read when, joining, the schedule, the tray and a new event.

mod common;
use ajar_app::flyout::Kind;
use ajar_core::calc::Timestamp;
use ajar_core::launcher::CommandId;
use ajar_core::settings::Key;
use ajar_platform::fake::Answer;
use common::Rig;
use serde_json::{json, Value};

/// 24 November 2026, 06:00 UTC: early enough that the day is the same one all over Europe.
const NOW: f64 = 1_795_500_000.0;
const FEED: &str = "https://calendar.example.com/secret/basic.ics";

struct Cal(Rig);
impl std::ops::Deref for Cal {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.0
    }
}
fn stamp(minutes: f64) -> String {
    let at = Timestamp::from_second((NOW + minutes * 60.0) as i64).unwrap();
    at.strftime("%Y%m%dT%H%M%SZ").to_string()
}
/// An event that starts so many minutes from the start of the test.
fn event(uid: &str, title: &str, start: f64, length: f64, more: &str) -> String {
    format!(
        "BEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{title}\r\nDTSTART:{}\r\nDTEND:{}\r\n{more}END:VEVENT\r\n",
        stamp(start),
        stamp(start + length)
    )
}
fn feed(events: &[String]) -> String {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:Team\r\nX-APPLE-CALENDAR-COLOR:#FF2968FF\r\n{}END:VCALENDAR\r\n", events.concat())
}
fn standup(start: f64) -> String {
    event("standup", "Standup", start, 30.0, "LOCATION:https://meet.google.com/abc-defg-hij\r\n")
}
fn lunch(start: f64) -> String {
    event("lunch", "Lunch", start, 60.0, "LOCATION:Canteen\r\n")
}

impl Cal {
    fn new(events: &[String]) -> Self {
        let r = Rig::new();
        *r.fake.clock.lock().unwrap() = Some(NOW);
        let c = Self(r);
        c.serve(events);
        c.fake.secrets.lock().unwrap().insert("calendar:a".into(), FEED.into());
        c.app.with(|c| {
            let account = json!([{ "id": "a", "source": "link", "name": "", "address": "calendar.example.com", "user": "" }]);
            c.defaults.set_raw("calendarAccounts", account);
            c.set_setting(Key::CompactMode, false.into());
            c.set_setting(Key::CalendarEnabled, true.into());
        });
        c.asked(1);
        c.settle();
        c
    }
    fn serve(&self, events: &[String]) {
        self.fake.answers.lock().unwrap().insert(FEED.into(), vec![Answer::new(200, &[&feed(events)])]);
    }
    fn count(&self) -> usize {
        self.fake.asked.lock().unwrap().len()
    }
    #[track_caller]
    fn asked(&self, n: usize) {
        self.until(|r| r.fake.asked.lock().unwrap().len() >= n);
    }
    /// What was asked for has been answered and taken in.
    fn settle(&self) {
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
    fn at(&self, minutes: f64) {
        *self.fake.clock.lock().unwrap() = Some(NOW + minutes * 60.0);
        self.app.with(|c| c.calendar_minute());
        self.settle();
    }
    fn set(&self, key: Key, value: impl Into<Value>) {
        self.app.with(|c| c.set_setting(key, value.into()));
    }
    fn run(&self, command: CommandId) {
        self.app.with(|c| c.run_command(command));
    }
    fn body(&self) -> Value {
        self.shell.2.lock().unwrap().clone()
    }
    fn sections(&self) -> Vec<(String, Vec<String>)> {
        let text = |v: &Value| v["title"].as_str().unwrap_or_default().to_owned();
        let one = |s: &Value| (text(s), s["rows"].as_array().unwrap().iter().map(text).collect());
        self.body()["sections"].as_array().unwrap().iter().map(one).collect()
    }
    fn last(&self, event: &str) -> Value {
        let prefix = format!("{event} ");
        let all = self.shell.0.lock().unwrap();
        let found = all.iter().rev().find_map(|e| e.strip_prefix(&prefix).map(str::to_owned));
        found.map_or(Value::Null, |p| serde_json::from_str(&p).unwrap_or(Value::String(p)))
    }
    fn choose(&self, i: usize) {
        let id = self.last("dialog")["id"].clone();
        self.app.handle("dialog", "dialog.choose", json!({ "id": id, "i": i })).unwrap();
    }
    fn did(&self, what: &str) -> bool {
        self.fake.calls.lock().unwrap().iter().any(|c| c == what)
    }
    #[track_caller]
    fn does(&self, what: &str) {
        self.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c == what));
    }
    fn tell(&self, intent: &str, args: Value) -> Value {
        self.app.handle("settings", &format!("settings.{intent}"), args).unwrap()
    }
    fn lines(&self) -> Vec<Value> {
        let panel = self.last("editor");
        let of = if panel.is_null() { self.last("page") } else { panel };
        of["groups"].as_array().unwrap().iter().flat_map(|g| g["lines"].as_array().unwrap().clone()).collect()
    }
    fn line(&self, title: &str) -> Option<Value> {
        self.lines().into_iter().find(|l| l["title"] == title)
    }
    /// Uses the first control anywhere with this title, label or kind.
    #[track_caller]
    fn uses(&self, line: Option<&str>, what: &str, value: Value) {
        let lines = self.lines();
        let mut of = lines.iter().filter(|l| line.is_none_or(|t| l["title"] == t));
        let control = of.find_map(|l| {
            l["controls"].as_array()?.iter().find(|c| ["title", "label", "k"].iter().any(|k| c[*k] == what)).cloned()
        });
        let control = control.unwrap_or_else(|| panic!("no {what} in {lines:?}"));
        self.tell("act", json!({ "id": control["id"], "value": value }));
    }
}

#[test]
fn turning_it_on_asks_first_and_off_forgets_everything() {
    let c = Cal::new(&[standup(20.0)]);
    c.set(Key::CalendarEnabled, false);
    c.app.toggle_palette();
    assert!(!c.titles().iter().any(|t| t == "Standup" || t == "My Schedule"));
    c.app.toggle_palette();
    let n = c.count();
    c.tell("ready", Value::Null);
    c.tell("select", json!({ "tab": "calendar" }));
    c.uses(Some("Join meetings from Ajar"), "toggle", true.into());
    assert_eq!(c.last("dialog")["title"], "Enable calendar?");
    c.settle();
    assert_eq!(c.count(), n, "nothing is read before the answer");
    c.choose(0);
    c.asked(n + 1);
    c.until(|r| r.app.with(|c| c.defaults.bool(Key::CalendarEnabled)));
}
#[test]
fn a_read_that_ends_after_it_was_turned_off_changes_nothing() {
    let c = Cal::new(&[standup(20.0)]);
    c.set(Key::CalendarSpan, 7);
    c.set(Key::CalendarEnabled, false);
    c.settle();
    c.app.toggle_palette();
    c.at(11.0);
    let n = c.count();
    c.at(30.0);
    assert_eq!(c.count(), n);
    assert!(!c.titles().contains(&"Standup".to_owned()));
}
#[test]
fn it_reads_the_days_the_setting_says() {
    let c = Cal::new(&[standup(60.0), event("t", "Tomorrow", 1440.0, 30.0, ""), event("w", "Next Week", 5.0 * 1440.0, 30.0, "")]);
    let shown = |c: &Cal| c.sections().into_iter().flat_map(|s| s.1).collect::<Vec<_>>();
    c.run(CommandId::MySchedule);
    assert_eq!(shown(&c), ["Standup", "Tomorrow"]);
    c.set(Key::CalendarSpan, 1);
    c.until(|_| shown(&c) == ["Standup"]);
    c.set(Key::CalendarSpan, 7);
    c.until(|_| shown(&c) == ["Standup", "Tomorrow", "Next Week"]);
}
#[test]
fn it_is_read_again_when_it_is_old_or_the_day_is_over() {
    let c = Cal::new(&[standup(60.0)]);
    let n = c.count();
    c.at(9.0);
    assert_eq!(c.count(), n);
    c.at(10.0);
    assert_eq!(c.count(), n + 1);
    // Opening the palette reads again, but not at once after a read.
    c.app.toggle_palette();
    c.settle();
    assert_eq!(c.count(), n + 1);
    c.app.toggle_palette();
    *c.fake.clock.lock().unwrap() = Some(NOW + 12.0 * 60.0);
    c.app.toggle_palette();
    c.asked(n + 2);
}
#[test]
fn an_unchanged_calendar_isnt_sent_twice_and_a_lost_one_stays() {
    let c = Cal::new(&[standup(30.0)]);
    let mut marked = Answer::new(200, &[&feed(&[standup(30.0)])]);
    marked.headers = vec![("ETag".into(), "\"1\"".into())];
    c.fake.answers.lock().unwrap().insert(FEED.into(), vec![marked, Answer::new(304, &[]), Answer::new(500, &[])]);
    c.at(10.0);
    c.at(20.0);
    let asked = c.fake.asked.lock().unwrap().last().unwrap().clone();
    assert!(asked.headers.contains(&("If-None-Match".into(), "\"1\"".into())), "{:?}", asked.headers);
    c.at(31.0);
    c.run(CommandId::MySchedule);
    assert_eq!(c.sections()[0].1, ["Standup"]);
}
#[test]
fn a_moved_calendar_is_followed_only_where_it_is_safe() {
    let c = Cal::new(&[]);
    let moved = |to: &str| Answer { status: 302, headers: vec![("Location".into(), to.into())], ..Answer::default() };
    let other = "https://cdn.example.net/team.ics";
    c.fake.answers.lock().unwrap().insert(FEED.into(), vec![moved(other)]);
    c.fake.answers.lock().unwrap().insert(other.into(), vec![Answer::new(200, &[&feed(&[standup(30.0)])])]);
    c.run(CommandId::MySchedule);
    c.at(10.0);
    assert_eq!(c.sections()[0].1, ["Standup"]);
    c.fake.answers.lock().unwrap().insert(FEED.into(), vec![moved("http://cdn.example.net/team.ics")]);
    c.at(20.0);
    assert!(c.fake.asked.lock().unwrap().iter().all(|a| a.url.starts_with("https://")));
}

#[test]
fn a_meeting_about_to_start_leads_root_search() {
    let c = Cal::new(&[standup(4.0), lunch(120.0)]);
    c.app.toggle_palette();
    let all = c.sections();
    assert_eq!(all[0], ("Meeting".to_owned(), vec![String::new()]));
    assert_eq!(all[1], ("Meetings".to_owned(), vec!["Standup".to_owned(), "Lunch".to_owned()]));
    let card = c.body()["sections"][0]["rows"][0]["card"].clone();
    assert_eq!((card["title"].as_str(), card["countdown"].as_str()), (Some("Standup"), Some("in 4 min")));
    assert!(card["subtitle"].as_str().unwrap().ends_with("· Google Meet"));
    assert_eq!(c.view()["primary"]["title"], "Join Meeting");
    let row = &c.body()["sections"][1]["rows"][0]["meeting"];
    assert_eq!((row["pill"].as_str(), row["is_imminent"].as_bool()), (Some("in 4 min"), Some(true)));
    c.key("ctrl+Enter");
    c.until(|r| r.fake.board.lock().unwrap().copy.text.as_deref() == Some("https://meet.google.com/abc-defg-hij"));
    // A word typed leaves no card, and the meeting is found by it.
    c.app.toggle_palette();
    c.send("palette.query", json!({ "text": "stand" }));
    assert_eq!(c.sections()[0].1[0], "Standup");
    c.key("Enter");
    c.does("open https://meet.google.com/abc-defg-hij");
}
#[test]
fn how_many_the_launcher_lists_is_a_setting() {
    let c = Cal::new(&[lunch(60.0), standup(90.0)]);
    let listed = |c: &Cal| c.sections().into_iter().find(|s| s.0 == "Meetings").map(|s| s.1);
    c.app.toggle_palette();
    assert_eq!(listed(&c).unwrap().len(), 2);
    c.set(Key::CalendarLauncherLimit, 1);
    assert_eq!(listed(&c), Some(vec!["Lunch".into()]));
    c.set(Key::CalendarShowInLauncher, false);
    assert_eq!(listed(&c), None);
}

#[test]
fn joining_prefers_the_app_then_the_chosen_browser() {
    let zoom = |start| event("z", "Call", start, 30.0, "LOCATION:https://zoom.us/j/123456789?pwd=abc\r\n");
    let c = Cal::new(&[zoom(2.0)]);
    c.set(Key::MeetingBrowser, "c:\\firefox\\firefox.exe");
    c.run(CommandId::JoinNextMeeting);
    c.does("open https://zoom.us/j/123456789?pwd=abc with c:\\firefox\\firefox.exe");
    c.fake.schemes.lock().unwrap().insert("zoommtg".into());
    c.run(CommandId::JoinNextMeeting);
    c.until(|r| r.fake.calls.lock().unwrap().iter().any(|c| c.starts_with("open zoommtg:")));
    // One that was removed is passed over.
    c.fake.schemes.lock().unwrap().clear();
    c.set(Key::MeetingBrowser, "c:\\gone.exe");
    c.run(CommandId::JoinNextMeeting);
    c.does("open https://zoom.us/j/123456789?pwd=abc");
}
#[test]
fn with_nothing_to_join_it_says_so() {
    let c = Cal::new(&[lunch(5.0)]);
    c.run(CommandId::JoinNextMeeting);
    assert_eq!(c.last("hud")["message"], "Nothing to join right now");
    c.run(CommandId::OpenInCalendar);
    c.until(|_| c.last("hud")["message"] == "No calendar app is on this PC.");
    *c.fake.calendar_app.lock().unwrap() = Some(("C:\\Office\\OUTLOOK.EXE".into(), "Outlook".into()));
    c.fake.schemes.lock().unwrap().insert("outlookcal".into());
    c.run(CommandId::OpenInCalendar);
    c.does("open outlookcal:");
}
#[test]
fn auto_join_asks_once_and_never_joins_what_was_under_way() {
    let c = Cal::new(&[standup(-3.0), event("n", "Review", 5.0, 30.0, "LOCATION:https://meet.google.com/xyz-xyzw-xyz\r\n")]);
    c.set(Key::AutoJoinMeetings, true);
    c.at(1.0);
    assert!(c.last("dialog").is_null(), "it had begun before the switch went on");
    c.at(5.0);
    assert_eq!(c.last("dialog")["title"], "Join Review?");
    c.choose(1);
    c.at(6.0);
    c.settle();
    assert!(!c.did("open https://meet.google.com/xyz-xyzw-xyz"));
    let c = Cal::new(&[event("n", "Review", 5.0, 30.0, "LOCATION:https://meet.google.com/xyz-xyzw-xyz\r\n")]);
    c.set(Key::AutoJoinConfirms, false);
    c.set(Key::AutoJoinMeetings, true);
    c.at(5.0);
    c.does("open https://meet.google.com/xyz-xyzw-xyz");
}

#[test]
fn the_schedule_is_filtered_and_opens_a_page() {
    let guests = "ORGANIZER;CN=Ann:mailto:ann@example.com\r\nATTENDEE;CN=Ann;PARTSTAT=ACCEPTED:mailto:ann@example.com\r\nATTENDEE;CN=Bo;PARTSTAT=TENTATIVE:mailto:bo@example.com\r\nDESCRIPTION:Bring maps\r\nLOCATION:Room 4\r\n";
    let c = Cal::new(&[event("p", "Planning", 30.0, 30.0, guests), lunch(120.0)]);
    c.run(CommandId::MySchedule);
    c.send("palette.query", json!({ "text": "team" }));
    assert_eq!(c.titles(), ["Planning", "Lunch"], "by the calendar's name");
    c.send("palette.query", json!({ "text": "plan" }));
    assert_eq!((c.titles(), c.view()["primary"]["title"].as_str()), (vec!["Planning".into()], Some("Open in Calendar")));
    c.key("ctrl+i");
    let page = c.body()["data"].clone();
    assert_eq!(
        (page["title"].as_str(), page["location"].as_str(), page["notes"].as_str()),
        (Some("Planning"), Some("Room 4"), Some("Bring maps"))
    );
    assert_eq!(
        (page["attendees"][0]["role"].as_str(), page["attendees"][1]["says"].as_str()),
        (Some("Organizer"), Some("Maybe"))
    );
    // It follows its meeting, until that is gone.
    c.serve(&[event("p", "Planning", 30.0, 30.0, "LOCATION:Room 5\r\n")]);
    c.at(10.0);
    assert_eq!(c.body()["data"]["location"], "Room 5");
    c.serve(&[]);
    c.at(20.0);
    assert_eq!(c.body()["empty"], "This meeting is no longer available");
    c.key("Escape");
    assert_eq!(c.view()["mode"], "schedule");
}

#[test]
fn the_tray_shows_the_next_one_and_its_panel_joins_and_dismisses() {
    let c = Cal::new(&[standup(20.0), lunch(120.0)]);
    assert!(c.last("calendar tray").is_null());
    c.set(Key::CalendarMenuBarDisplay, 1);
    assert_eq!(c.last("calendar tray"), "video.fill None Ajar: Standup");
    c.set(Key::CalendarMenuBarDisplay, 2);
    assert_eq!(c.last("calendar tray"), "video.fill Some(\"#ff2968\") Ajar: Standup • in 20 min");
    c.app.with(|c| c.toggle_flyout(Kind::Calendar));
    let rows = c.last("flyout")["rows"].as_array().unwrap().clone();
    let titles: Vec<&str> = rows.iter().filter_map(|r| r["title"].as_str()).collect();
    assert_eq!(titles[..3], ["Join Standup", "Open in Calendar", "Dismiss Event"]);
    assert_eq!(titles[titles.len() - 2..], ["My Schedule", "Calendar Settings…"]);
    let dismiss = rows.iter().find(|r| r["title"] == "Dismiss Event").unwrap()["id"].clone();
    c.app.handle("flyout", "flyout.choose", json!({ "id": dismiss })).unwrap();
    assert_eq!(c.last("calendar tray"), "calendar None Ajar: no current meeting", "lunch has no link");
    c.set(Key::CalendarMenuBarHidesWhenEmpty, true);
    assert_eq!(c.last("calendar tray"), "none");
    c.set(Key::MenuBarLinkedEventsOnly, false);
    assert_eq!(c.last("calendar tray"), "calendar Some(\"#ff2968\") Ajar: Lunch • in 2 hr");
}

#[test]
fn the_agenda_card_leaves_out_the_meeting_right_below() {
    let c = Cal::new(&[standup(3.0), lunch(120.0)]);
    let slots = json!([{ "kind": "agenda", "span": 6 }, { "kind": "notes", "span": 6 }]);
    c.set(
        Key::WidgetLayout,
        json!({ "slots": slots, "hidden": false, "hideTitles": false, "zones": ["Europe/London", "Asia/Tokyo"] }),
    );
    c.app.toggle_palette();
    let told = c.shell.0.lock().unwrap().iter().filter(|e| e.contains("\"agenda\"")).last().cloned().unwrap_or_default();
    assert!(told.contains("Lunch") && !told.contains("Standup"), "{told}");
}

// ---- A new event

const DAV: &str = "https://dav.example.com/";
fn dav(c: &Cal, puts: u16) {
    let many = |inner: &str| {
        format!(
            "<?xml version=\"1.0\"?><multistatus xmlns=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\">{inner}</multistatus>"
        )
    };
    let one = |href: &str, prop: &str| {
        format!(
            "<response><href>{href}</href><propstat><prop>{prop}</prop><status>HTTP/1.1 200 OK</status></propstat></response>"
        )
    };
    let set = |url: &str, status, body: &str| {
        c.fake.answers.lock().unwrap().insert(url.into(), vec![Answer::new(status, &[body])]);
    };
    set(DAV, 207, &many(&one("/", "<current-user-principal><href>/me/</href></current-user-principal>")));
    set("https://dav.example.com/me/", 207, &many(&one("/me/", "<C:calendar-home-set><href>/cal/</href></C:calendar-home-set>")));
    let work = "<displayname>Work</displayname><resourcetype><collection/><C:calendar/></resourcetype><current-user-privilege-set><privilege><write/></privilege></current-user-privilege-set>";
    set("https://dav.example.com/cal/", 207, &many(&one("/cal/work/", work)));
    set("https://dav.example.com/cal/work/", 207, &many(""));
    // Where a new event goes has a name nobody can know beforehand.
    *c.fake.any_answer.lock().unwrap() = Some(Answer::new(puts, &[""]));
}
fn add_dav(c: &Cal, puts: u16) {
    dav(c, puts);
    c.tell("ready", Value::Null);
    c.tell("select", json!({ "tab": "calendar" }));
    c.uses(None, "Add CalDAV Account…", Value::Null);
    assert_eq!(c.last("editor")["off"], true, "nothing is filled in yet");
    c.uses(Some("Server"), "field", "dav.example.com".into());
    c.uses(Some("User Name"), "field", "ann".into());
    c.uses(Some("Password"), "field", "s3cret".into());
    c.tell("edit", json!({ "what": "save" }));
    c.until(|_| c.last("editor").is_null() || !c.last("editor")["error"].is_null());
    assert_eq!(c.last("editor")["error"], Value::Null);
    c.until(|_| c.line("Work").is_some());
}

#[test]
fn a_caldav_account_is_checked_kept_and_removed() {
    let c = Cal::new(&[]);
    add_dav(&c, 201);
    let kept = c.app.with(|c| c.defaults.raw("calendarAccounts").unwrap().to_string());
    assert!(!kept.contains("s3cret") && kept.contains("dav.example.com"), "{kept}");
    let sent = c.fake.asked.lock().unwrap().iter().find(|a| a.method == "PROPFIND").cloned().unwrap();
    assert!(sent.headers.iter().any(|h| h == &("Authorization".to_owned(), "Basic YW5uOnMzY3JldA==".to_owned())));
    c.uses(Some("ann"), "Remove ann", Value::Null);
    c.until(|_| c.line("Work").is_none() && c.line("ann").is_none());
    c.until(|r| !r.fake.secrets.lock().unwrap().values().any(|v| v == "s3cret"));
}
#[test]
fn a_wrong_password_is_told_in_the_panel_and_nothing_is_kept() {
    let c = Cal::new(&[]);
    dav(&c, 201);
    c.fake.answers.lock().unwrap().insert(DAV.into(), vec![Answer::new(401, &[""])]);
    c.tell("ready", Value::Null);
    c.tell("select", json!({ "tab": "calendar" }));
    c.uses(None, "Add CalDAV Account…", Value::Null);
    for (line, text) in [("Server", DAV), ("User Name", "ann"), ("Password", "wrong")] {
        c.uses(Some(line), "field", text.into());
    }
    c.tell("edit", json!({ "what": "save" }));
    c.until(|_| c.last("editor")["error"] == "The server refused the user name or password.");
    assert!(!c.fake.secrets.lock().unwrap().values().any(|v| v == "wrong"));
}
#[test]
fn a_calendar_the_server_keeps_back_does_not_cost_the_others() {
    let c = Cal::new(&[]);
    dav(&c, 201);
    let one = |name: &str| format!("<response><href>/cal/{name}/</href><propstat><prop><displayname>{name}</displayname><resourcetype><collection/><C:calendar/></resourcetype></prop><status>HTTP/1.1 200 OK</status></propstat></response>");
    let many = |inner: &str| format!("<?xml version=\"1.0\"?><multistatus xmlns=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\">{inner}</multistatus>");
    let text = feed(&[lunch(60.0)]);
    let event = format!("<response><href>/x.ics</href><propstat><prop><C:calendar-data><![CDATA[{text}]]></C:calendar-data></prop><status>HTTP/1.1 200 OK</status></propstat></response>");
    let set = |url: &str, status, body: String| drop(c.fake.answers.lock().unwrap().insert(url.into(), vec![Answer::new(status, &[&body])]));
    set("https://dav.example.com/cal/", 207, many(&(one("Closed") + &one("Open"))));
    set("https://dav.example.com/cal/Closed/", 403, String::new());
    set("https://dav.example.com/cal/Open/", 207, many(&event));
    c.tell("ready", Value::Null);
    c.tell("select", json!({ "tab": "calendar" }));
    c.uses(None, "Add CalDAV Account…", Value::Null);
    for (line, text) in [("Server", DAV), ("User Name", "ann"), ("Password", "s3cret")] {
        c.uses(Some(line), "field", text.into());
    }
    c.tell("edit", json!({ "what": "save" }));
    c.until(|_| c.line("Open").is_some());
    c.app.with(|c| c.run_command(CommandId::MySchedule));
    c.until(|_| c.body().to_string().contains("Lunch"));
    assert!(c.lines().iter().any(|l| l.to_string().contains("The server answered with error 403.")), "{:?}", c.lines());
}
#[test]
fn a_secret_address_is_kept_as_one() {
    let c = Cal::new(&[]);
    let secret = "https://cal.example.org/private-123/basic.ics";
    c.fake.answers.lock().unwrap().insert(secret.into(), vec![Answer::new(200, &[&feed(&[lunch(60.0)])])]);
    c.tell("ready", Value::Null);
    c.tell("select", json!({ "tab": "calendar" }));
    c.uses(None, "Subscribe to a Calendar…", Value::Null);
    c.uses(Some("Address"), "field", "webcal://cal.example.org/private-123/basic.ics".into());
    c.uses(Some("Name"), "field", "Club".into());
    c.tell("edit", json!({ "what": "save" }));
    c.until(|_| c.line("Club").is_some());
    let kept = c.app.with(|c| c.defaults.raw("calendarAccounts").unwrap().to_string());
    assert!(!kept.contains("private-123"), "{kept}");
}
#[test]
fn a_calendar_can_be_left_out() {
    let c = Cal::new(&[lunch(60.0)]);
    c.tell("ready", Value::Null);
    c.tell("select", json!({ "tab": "calendar" }));
    c.uses(None, "Include Team in meetings", false.into());
    c.settle();
    c.run(CommandId::MySchedule);
    assert_eq!(c.body()["empty"], "Nothing scheduled today or tomorrow");
    c.uses(None, "Include Team in meetings", true.into());
    c.until(|_| c.sections().len() == 1);
}

#[test]
fn the_form_opens_blank_keeps_a_draft_and_makes_the_event() {
    let c = Cal::new(&[]);
    c.run(CommandId::CreateEvent);
    let fields = c.body()["data"]["columns"][0].clone();
    assert_eq!((fields[0]["id"].as_str(), fields[0]["value"].as_str()), (Some("title"), Some("")));
    assert_eq!((fields[1]["value"].as_str(), fields[2]["value"].as_str()), (Some("Now"), Some("30 min")));
    let enabled = |c: &Cal| c.view()["primary"]["enabled"].clone();
    c.send("palette.form", json!({ "field": "title", "value": "  \n " }));
    assert_eq!(enabled(&c), false);
    c.send("palette.form", json!({ "field": "title", "value": " Café 会議 " }));
    assert_eq!(enabled(&c), true);
    c.send("palette.header", json!({ "id": "event-start" }));
    c.key("ArrowDown");
    c.key("Enter");
    assert_eq!(c.body()["data"]["columns"][0][1]["value"], "15 min");
    c.app.toggle_palette();
    c.run(CommandId::CreateEvent);
    assert_eq!(c.body()["data"]["columns"][0][0]["value"], " Café 会議 ");
    // Only a calendar that takes events can have it.
    c.key("Enter");
    assert_eq!(c.last("dialog")["title"], "Couldn't create the event");
    c.choose(0);
    c.app.toggle_palette();
    add_dav(&c, 201);
    c.run(CommandId::CreateEvent);
    c.key("Enter");
    c.until(|_| c.last("hud")["message"] == "Event created");
    let put = c.fake.asked.lock().unwrap().iter().find(|a| a.method == "PUT").cloned().unwrap();
    let text = String::from_utf8(put.body).unwrap();
    assert!(put.url.starts_with("https://dav.example.com/cal/work/"), "{}", put.url);
    assert!(text.contains("SUMMARY:Café 会議\r\n") && text.contains(&format!("DTSTART:{}", stamp(15.0))), "{text}");
}
#[test]
fn a_refused_event_keeps_its_draft() {
    let c = Cal::new(&[]);
    add_dav(&c, 403);
    c.run(CommandId::CreateEvent);
    c.send("palette.form", json!({ "field": "title", "value": "Plan" }));
    c.key("Enter");
    c.until(|_| c.last("dialog")["title"] == "Couldn't create the event");
    assert_eq!(c.app.with(|c| c.palette.mode()), ajar_core::palette::PaletteMode::EventEditor);
}
