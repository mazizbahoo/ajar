//! iCalendar and CalDAV: what the system's calendar store does for the original.
use ajar_core::calc::{Calendar, Timestamp, Zone};
use ajar_core::calendar::dav::{self, Failure, Reply, Request};
use ajar_core::calendar::ics::{self, occurrences, Occurrence, Source};
use ajar_core::calendar::{Provider, Response};

fn date(iso: &str) -> Timestamp {
    iso.parse().unwrap()
}
fn berlin() -> Calendar {
    Calendar { zone: Zone::get("Europe/Berlin").unwrap(), ..Calendar::default() }
}
fn source() -> Source {
    Source { id: "work".into(), name: "Work".into(), color: Some("#ff0000".into()), me: vec!["me@example.com".into()] }
}
fn wrapped(body: &str) -> String {
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n{}\r\nEND:VCALENDAR\r\n", body.trim().replace('\n', "\r\n"))
}
fn read(body: &str, from: &str, to: &str) -> Vec<Occurrence> {
    occurrences([wrapped(body).as_str()], &source(), (date(from), date(to)), &berlin())
}
/// The starts of a rule's occurrences, in Berlin, within ten years.
fn starts(start: &str, rule: &str, most: usize) -> Vec<String> {
    let body = format!("BEGIN:VEVENT\nUID:x\nDTSTART;TZID=Europe/Berlin:{start}\nDURATION:PT30M\nRRULE:{rule}\nEND:VEVENT");
    let all = read(&body, "1996-01-01T00:00:00Z", "2008-01-01T00:00:00Z");
    all.iter().take(most).map(|o| berlin().at(o.event.start).strftime("%Y%m%dT%H%M").to_string()).collect()
}
fn days(start: &str, rule: &str, most: usize) -> Vec<String> {
    starts(start, rule, most).into_iter().map(|s| s[..8].to_owned()).collect()
}

#[test]
fn an_event_is_read_with_its_link_and_who_comes() {
    let all = read(
        "BEGIN:VEVENT
UID:one
DTSTART:20260823T100000Z
DTEND:20260823T103000Z
SUMMARY:Tide\\, tables
LOCATION:Harbour office
DESCRIPTION:Join https://meet.google.com/abc-def
 g-hij\\nBring maps
ORGANIZER;CN=\"Ana: the boss\":mailto:ana@example.com
ATTENDEE;CN=Me;PARTSTAT=ACCEPTED:mailto:me@example.com
ATTENDEE;CN=\"Ana: the boss\";PARTSTAT=ACCEPTED:MAILTO:ana@example.com
ATTENDEE;PARTSTAT=TENTATIVE:mailto:ben@example.com
END:VEVENT",
        "2026-08-23T00:00:00Z",
        "2026-08-24T00:00:00Z",
    );
    let o = &all[0];
    assert_eq!(o.event.title, "Tide, tables");
    assert_eq!((o.event.start, o.event.end), (date("2026-08-23T10:00:00Z"), date("2026-08-23T10:30:00Z")));
    let link = o.event.link.as_ref().unwrap();
    assert_eq!((link.provider, link.url.as_str(), link.account.as_deref()), (Provider::GoogleMeet, "https://meet.google.com/abc-defg-hij", Some("me@example.com")));
    assert_eq!(o.details.location.as_deref(), Some("Harbour office"));
    assert_eq!(o.details.notes.as_deref(), Some("Join https://meet.google.com/abc-defg-hij\nBring maps"));
    let who: Vec<_> = o.details.attendees.iter().map(|a| (a.name.as_str(), a.response, a.is_organizer)).collect();
    assert_eq!(who, [("Ana: the boss", Response::Accepted, true), ("Me", Response::Accepted, false), ("ben@example.com", Response::Tentative, false)]);
    assert_eq!((o.event.calendar_name.as_str(), o.event.color.as_deref()), ("Work", Some("#ff0000")));
}

#[test]
fn cancelled_events_are_out_and_declined_ones_say_so() {
    let day = ("2026-08-23T00:00:00Z", "2026-08-24T00:00:00Z");
    let one = |more: &str| read(&format!("BEGIN:VEVENT\nUID:1\nDTSTART:20260823T100000Z\n{more}\nEND:VEVENT"), day.0, day.1);
    assert!(one("STATUS:CANCELLED").is_empty());
    assert!(one("ATTENDEE;PARTSTAT=DECLINED:mailto:ME@example.com")[0].event.is_declined);
    assert!(!one("ATTENDEE;PARTSTAT=DECLINED:mailto:you@example.com")[0].event.is_declined);
    assert_eq!(one("SUMMARY: ")[0].event.title, "(No Title)");
}

#[test]
fn whole_days_are_the_computers_own_days() {
    let all = read("BEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:20260823\nDTEND;VALUE=DATE:20260825\nEND:VEVENT", "2026-08-24T10:00:00Z", "2026-08-25T00:00:00Z");
    assert!(all[0].event.is_all_day);
    assert_eq!((all[0].event.start, all[0].event.end), (date("2026-08-22T22:00:00Z"), date("2026-08-24T22:00:00Z")));
}

#[test]
fn a_series_keeps_its_clock_through_daylight_saving() {
    let body = "BEGIN:VEVENT\nUID:s\nDTSTART;TZID=Europe/Berlin:20200106T090000\nDTEND;TZID=Europe/Berlin:20200106T093000\nRRULE:FREQ=WEEKLY;BYDAY=MO\nEND:VEVENT";
    let all = read(body, "2026-10-19T00:00:00Z", "2026-10-27T00:00:00Z");
    assert_eq!(all.iter().map(|o| o.event.start).collect::<Vec<_>>(), [date("2026-10-19T07:00:00Z"), date("2026-10-26T08:00:00Z")]);
    assert_ne!(all[0].event.id, all[1].event.id);
}

#[test]
fn a_changed_a_moved_and_a_left_out_occurrence() {
    let body = "BEGIN:VEVENT
UID:s
DTSTART;TZID=Europe/Berlin:20260817T090000
DTEND;TZID=Europe/Berlin:20260817T093000
SUMMARY:Standup
RRULE:FREQ=DAILY
EXDATE;TZID=Europe/Berlin:20260819T090000
END:VEVENT
BEGIN:VEVENT
UID:s
RECURRENCE-ID;TZID=Europe/Berlin:20260818T090000
DTSTART;TZID=Europe/Berlin:20260818T110000
DTEND;TZID=Europe/Berlin:20260818T120000
SUMMARY:Late standup
END:VEVENT
BEGIN:VEVENT
UID:s
RECURRENCE-ID;TZID=Europe/Berlin:20260820T090000
DTSTART;TZID=Europe/Berlin:20260820T090000
STATUS:CANCELLED
END:VEVENT";
    let all = read(body, "2026-08-17T00:00:00Z", "2026-08-22T00:00:00Z");
    let told: Vec<_> = all.iter().map(|o| (o.event.title.as_str(), o.event.start.to_string())).collect();
    assert_eq!(told, [
        ("Standup", "2026-08-17T07:00:00Z".to_owned()), ("Late standup", "2026-08-18T09:00:00Z".into()), ("Standup", "2026-08-21T07:00:00Z".into()),
    ]);
}

/// Exchange explains its zones by rule and names them as Windows does.
#[test]
fn a_zone_the_calendar_explains_itself() {
    let zone = "BEGIN:VTIMEZONE
TZID:W. Europe Standard Time
BEGIN:STANDARD
DTSTART:16010101T030000
TZOFFSETFROM:+0200
TZOFFSETTO:+0100
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=10
END:STANDARD
BEGIN:DAYLIGHT
DTSTART:16010101T020000
TZOFFSETFROM:+0100
TZOFFSETTO:+0200
RRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=-1SU;BYMONTH=3
END:DAYLIGHT
END:VTIMEZONE";
    let at = |day: &str| {
        let body = format!("{zone}\nBEGIN:VEVENT\nUID:1\nDTSTART;TZID=W. Europe Standard Time:{day}T120000\nEND:VEVENT");
        read(&body, "2026-01-01T00:00:00Z", "2027-01-01T00:00:00Z")[0].event.start
    };
    assert_eq!(at("20260823"), date("2026-08-23T10:00:00Z"));
    assert_eq!(at("20261223"), date("2026-12-23T11:00:00Z"));
    let fixed = "BEGIN:VTIMEZONE\nTZID:India\nBEGIN:STANDARD\nDTSTART:16010101T000000\nTZOFFSETTO:+0530\nEND:STANDARD\nEND:VTIMEZONE
BEGIN:VEVENT\nUID:1\nDTSTART;TZID=India:20260823T120000\nEND:VEVENT";
    assert_eq!(read(fixed, "2026-01-01T00:00:00Z", "2027-01-01T00:00:00Z")[0].event.start, date("2026-08-23T06:30:00Z"));
    let path = "BEGIN:VEVENT\nUID:1\nDTSTART;TZID=/example.org/20260101_1/Asia/Tokyo:20260823T120000\nEND:VEVENT";
    assert_eq!(read(path, "2026-01-01T00:00:00Z", "2027-01-01T00:00:00Z")[0].event.start, date("2026-08-23T03:00:00Z"));
}

/// The examples of RFC 5545, 3.8.5.3.
#[test]
fn rules_name_the_days_the_standard_says() {
    assert_eq!(starts("19970902T090000", "FREQ=DAILY;COUNT=10", 99).len(), 10);
    assert_eq!(starts("19970902T090000", "FREQ=DAILY;UNTIL=19971224T000000Z", 999).len(), 113);
    assert_eq!(days("19970902T090000", "FREQ=DAILY;INTERVAL=10;COUNT=5", 9), ["19970902", "19970912", "19970922", "19971002", "19971012"]);
    assert_eq!(days("19970902T090000", "FREQ=WEEKLY;INTERVAL=2;WKST=SU", 4), ["19970902", "19970916", "19970930", "19971014"]);
    assert_eq!(days("19970902T090000", "FREQ=WEEKLY;INTERVAL=2;COUNT=8;WKST=SU;BYDAY=TU,TH", 9), ["19970902", "19970904", "19970916", "19970918", "19970930", "19971002", "19971014", "19971016"]);
    assert_eq!(days("19970805T090000", "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO", 9), ["19970805", "19970810", "19970819", "19970824"]);
    assert_eq!(days("19970805T090000", "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU", 9), ["19970805", "19970817", "19970819", "19970831"]);
    assert_eq!(days("19970905T090000", "FREQ=MONTHLY;COUNT=4;BYDAY=1FR", 9), ["19970905", "19971003", "19971107", "19971205"]);
    assert_eq!(days("19970907T090000", "FREQ=MONTHLY;INTERVAL=2;COUNT=6;BYDAY=1SU,-1SU", 9), ["19970907", "19970928", "19971102", "19971130", "19980104", "19980125"]);
    assert_eq!(days("19970922T090000", "FREQ=MONTHLY;COUNT=3;BYDAY=-2MO", 9), ["19970922", "19971020", "19971117"]);
    assert_eq!(days("19970928T090000", "FREQ=MONTHLY;BYMONTHDAY=-3", 3), ["19970928", "19971029", "19971128"]);
    assert_eq!(days("19970930T090000", "FREQ=MONTHLY;COUNT=5;BYMONTHDAY=1,-1", 9), ["19970930", "19971001", "19971031", "19971101", "19971130"]);
    assert_eq!(days("19970610T090000", "FREQ=YEARLY;COUNT=4;BYMONTH=6,7", 9), ["19970610", "19970710", "19980610", "19980710"]);
    assert_eq!(days("19970101T090000", "FREQ=YEARLY;INTERVAL=3;COUNT=4;BYYEARDAY=1,100,200", 9), ["19970101", "19970410", "19970719", "20000101"]);
    assert_eq!(days("19970519T090000", "FREQ=YEARLY;BYDAY=20MO", 3), ["19970519", "19980518", "19990517"]);
    assert_eq!(days("19970512T090000", "FREQ=YEARLY;BYWEEKNO=20;BYDAY=MO", 3), ["19970512", "19980511", "19990517"]);
    assert_eq!(days("19970313T090000", "FREQ=YEARLY;BYMONTH=3;BYDAY=TH", 4), ["19970313", "19970320", "19970327", "19980305"]);
    assert_eq!(days("19980213T090000", "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13", 4), ["19980213", "19980313", "19981113", "19990813"]);
    assert_eq!(days("19961105T090000", "FREQ=YEARLY;INTERVAL=4;BYMONTH=11;BYDAY=TU;BYMONTHDAY=2,3,4,5,6,7,8", 3), ["19961105", "20001107", "20041102"]);
    assert_eq!(days("19970904T090000", "FREQ=MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3", 9), ["19970904", "19971007", "19971106"]);
    assert_eq!(days("19970929T090000", "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2", 4), ["19970929", "19971030", "19971127", "19971230"]);
    assert_eq!(days("20070115T090000", "FREQ=MONTHLY;BYMONTHDAY=15,30;COUNT=5", 9), ["20070115", "20070130", "20070215", "20070315", "20070330"]);
    assert_eq!(starts("19970902T090000", "FREQ=DAILY;BYHOUR=9,10;BYMINUTE=0,30;COUNT=3", 9), ["19970902T0900", "19970902T0930", "19970902T1000"]);
    assert_eq!(days("20040229T090000", "FREQ=YEARLY", 9), ["20040229"], "a leap day waits for the next one");
}

#[test]
fn nonsense_is_left_out_and_ends() {
    for body in [
        "BEGIN:VEVENT\nUID:1\nDTSTART:20261399T990000Z\nEND:VEVENT", "BEGIN:VEVENT\nUID:1\nEND:VEVENT", "BEGIN:VEVENT", "END:VEVENT\nEND:VEVENT", "é;x=\":\nDTSTART:é",
        "BEGIN:VEVENT\nUID:1\nDTSTART:20260101T000000Z\nRRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30\nEND:VEVENT",
        "BEGIN:VEVENT\nUID:1\nDTSTART:20260101T000000Z\nRRULE:FREQ=DAILY;INTERVAL=99999999999\nDURATION:P99999999999D\nEND:VEVENT",
    ] {
        assert!(read(body, "2026-08-23T00:00:00Z", "2026-08-24T00:00:00Z").is_empty(), "{body}");
    }
    assert!(!ics::is_calendar("<!doctype html>") && ics::is_calendar("\u{feff}BEGIN:VCALENDAR\r\n"));
    assert_eq!(ics::color(&wrapped("X-APPLE-CALENDAR-COLOR:#FF2968FF"), "a"), "#ff2968");
    assert_eq!(ics::color(&wrapped("X:1"), "a"), ics::color(&wrapped("COLOR:tomato"), "a"));
    assert_eq!(ics::name(&wrapped("X-WR-CALNAME:Team\\, all")).as_deref(), Some("Team, all"));
}

#[test]
fn what_is_written_reads_the_same() {
    let title = "Réunion 🎉; plans, and \\ more, in a title long enough that it has to go on in the next line";
    let text = ics::write("u1", title, (date("2026-08-23T10:00:00Z"), date("2026-08-23T10:45:00Z")), date("2026-08-23T09:00:00Z"));
    assert!(text.lines().all(|l| l.len() <= 75) && text.ends_with("END:VCALENDAR\r\n"));
    let all = occurrences([text.as_str()], &source(), (date("2026-08-23T00:00:00Z"), date("2026-08-24T00:00:00Z")), &berlin());
    assert_eq!((all[0].event.title.as_str(), all[0].event.end), (title, date("2026-08-23T10:45:00Z")));
}

// ---- CalDAV

/// Answers as a server such as Fastmail or iCloud does: the account on one host, its calendars on another.
fn server(asked: &mut Vec<Request>) -> impl FnMut(Request) -> Result<Reply, String> + '_ {
    |r: Request| {
        asked.push(r.clone());
        let many = |inner: &str| {
            Reply { status: 207, location: None, body: format!("<?xml version=\"1.0\"?><multistatus xmlns=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\" xmlns:x=\"http://apple.com/ns/ical/\">{inner}</multistatus>") }
        };
        let one = |href: &str, props: &str| format!("<response><href>{href}</href><propstat><prop>{props}</prop><status>HTTP/1.1 200 OK</status></propstat><propstat><prop><displayname>wrong</displayname></prop><status>HTTP/1.1 404 Not Found</status></propstat></response>");
        Ok(match (r.method, r.url.as_str()) {
            ("PROPFIND", "https://dav.example.com/") => Reply { status: 404, ..Default::default() },
            ("PROPFIND", "https://dav.example.com/.well-known/caldav") => Reply { status: 301, location: Some("/dav/".into()), ..Default::default() },
            ("PROPFIND", "https://dav.example.com/dav/") => many(&one("/dav/", "<current-user-principal><href>/me/</href></current-user-principal>")),
            ("PROPFIND", "https://dav.example.com/me/") => many(&one("/me/", "<C:calendar-home-set><href>https://p7.example.com/cal/</href></C:calendar-home-set><C:calendar-user-address-set><href>mailto:me@example.com</href><href>/me/</href></C:calendar-user-address-set>")),
            ("PROPFIND", "https://p7.example.com/cal/") => many(&[
                one("/cal/", "<resourcetype><collection/></resourcetype>"),
                one("/cal/work/", "<resourcetype><collection/><C:calendar/></resourcetype><displayname>Work &amp; more</displayname><x:calendar-color>#FF2968FF</x:calendar-color><C:supported-calendar-component-set><C:comp name=\"VEVENT\"/></C:supported-calendar-component-set>"),
                one("/cal/tasks/", "<resourcetype><C:calendar/></resourcetype><displayname>Tasks</displayname><C:supported-calendar-component-set><C:comp name=\"VTODO\"/></C:supported-calendar-component-set>"),
                one("/cal/holidays/", "<resourcetype><C:calendar/></resourcetype><current-user-privilege-set><privilege><read/></privilege></current-user-privilege-set>"),
            ].concat()),
            ("REPORT", "https://p7.example.com/cal/work/") => many(&one("/cal/work/1.ics", "<C:calendar-data>BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nSUMMARY:A &lt;b&gt;\nEND:VEVENT\nEND:VCALENDAR</C:calendar-data>")),
            ("PUT", _) => Reply { status: 201, ..Default::default() },
            _ => Reply { status: 401, ..Default::default() },
        })
    }
}

#[test]
fn an_accounts_calendars_are_found_from_a_servers_name() {
    let mut asked = vec![];
    let all = dav::discover("https://dav.example.com/", "ann", &mut server(&mut asked)).unwrap();
    let told: Vec<_> = all.iter().map(|f| (f.source.name.as_str(), f.source.color.as_deref(), f.can_write)).collect();
    // One that names no colour gets one that stays with its address.
    assert_eq!(told, [("Work & more", Some("#ff2968"), true), ("holidays", Some("#ff9500"), false)]);
    assert_eq!(all[0].source.id, "https://p7.example.com/cal/work/");
    assert_eq!(all[0].source.me, ["me@example.com"]);
    let days = (date("2026-08-23T00:00:00Z"), date("2026-08-24T00:00:00Z"));
    let texts = dav::read("https://dav.example.com/", &all[0].source.id, days, &mut server(&mut asked)).unwrap();
    assert!(texts[0].contains("SUMMARY:A <b>"));
    assert!(asked.last().unwrap().body.contains("start=\"20260823T000000Z\" end=\"20260824T000000Z\""));
    dav::add("https://dav.example.com/", &all[0].source.id, "u1", "BEGIN".into(), &mut server(&mut asked)).unwrap();
    assert_eq!(asked.last().unwrap().url, "https://p7.example.com/cal/work/u1.ics");
}

#[test]
fn a_password_never_leaves_its_site_and_refusals_are_told() {
    let to = |location: &str| {
        let location = location.to_owned();
        let mut asked = vec![];
        let found = dav::discover("https://dav.example.com/x", "ann", &mut |r| {
            asked.push(r.url);
            Ok(Reply { status: 302, location: Some(location.clone()), body: String::new() })
        });
        assert_eq!(found, Err(Failure::NoCalendars));
        asked
    };
    assert!(to("https://evil.test/").iter().all(|u| u.starts_with("https://dav.example.com/")));
    assert!(to("http://dav.example.com/").iter().all(|u| u.starts_with("https://dav.example.com/")));
    assert_eq!(dav::discover("https://dav.example.com/x", "ann", &mut |_| Ok(Reply { status: 401, ..Default::default() })), Err(Failure::Refused));
    assert_eq!(dav::discover("https://dav.example.com/x", "ann", &mut |_| Err("offline".into())), Err(Failure::Network("offline".into())));
    let html = |_| Ok(Reply { status: 200, body: "<html></html>".into(), location: None });
    assert_eq!(dav::discover("https://dav.example.com/x", "ann", &mut { html }), Err(Failure::NoCalendars));
    let may = |a: &str, b: &str| dav::may_follow(&a.parse().unwrap(), &b.parse().unwrap());
    assert!(may("https://caldav.icloud.com", "https://p42-caldav.icloud.com:443/"));
    assert!(!may("https://a.co.uk", "https://b.co.uk"));
    assert!(may("http://localhost:5232", "http://localhost:5232/me") && !may("http://10.0.0.1", "http://10.0.0.2"));
}
#[test]
fn a_broken_time_in_a_zone_of_its_own_spoils_only_that_zone() {
    let zone = |clock: &str| {
        let part = |name: &str, month: u8, to: &str| {
            format!("BEGIN:{name}\nDTSTART:20200101T{clock}\nRRULE:FREQ=YEARLY;BYMONTH={month};BYDAY=-1SU\nTZOFFSETFROM:+0100\nTZOFFSETTO:{to}\nEND:{name}\n")
        };
        format!("BEGIN:VTIMEZONE\nTZID:Harbour\n{}{}END:VTIMEZONE\nBEGIN:VEVENT\nUID:z\nDTSTART;TZID=Harbour:20260823T100000\nSUMMARY:x\nEND:VEVENT", part("STANDARD", 10, "+0100"), part("DAYLIGHT", 3, "+0200"))
    };
    for clock in ["020000", "0é0", "0é00", ""] {
        assert_eq!(read(&zone(clock), "2026-08-23T00:00:00Z", "2026-08-24T00:00:00Z").len(), 1, "{clock}");
    }
}
