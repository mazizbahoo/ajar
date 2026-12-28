//! `CalendarTests` of the original, with the same moments. Its tests of EventKit's store are in the app's tests.
use ajar_core::calc::{Calendar, Timestamp, Zone};
use ajar_core::calendar::*;
use std::collections::HashSet;

const EPOCH: i64 = 978_307_200;

fn at(minutes: i64) -> Timestamp {
    after(minutes, 0)
}
fn after(minutes: i64, seconds: i64) -> Timestamp {
    Timestamp::from_second(EPOCH + minutes * 60 + seconds).unwrap()
}
fn date(iso: &str) -> Timestamp {
    iso.parse().unwrap()
}
fn plus(t: Timestamp, seconds: i64) -> Timestamp {
    Timestamp::from_second(t.as_second() + seconds).unwrap()
}
fn calendar() -> Calendar {
    Calendar { zone: Zone::utc(), ..Calendar::default() }
}
fn detect(fields: &[&str]) -> Option<Link> {
    Link::detect(&fields.iter().map(|f| Some(*f)).collect::<Vec<_>>(), None)
}
fn starting(id: &str, start: Timestamp, minutes: i64) -> Event {
    Event {
        id: id.into(),
        title: id.into(),
        start,
        end: plus(start, minutes * 60),
        is_all_day: false,
        is_declined: false,
        calendar_id: "cal".into(),
        calendar_name: "Work".into(),
        color: None,
        link: detect(&["https://example.com/x"]),
    }
}
fn event(id: &str, start: i64, minutes: i64) -> Event {
    starting(id, at(start), minutes)
}
fn linkless(id: &str, start: i64) -> Event {
    Event { link: None, ..event(id, start, 30) }
}
fn ids(all: &[&Event]) -> Vec<String> {
    all.iter().map(|e| e.id.clone()).collect()
}
fn id(e: Option<&Event>) -> Option<&str> {
    e.map(|e| e.id.as_str())
}
const FIVE: Window = Window { lead_minutes: 5 };

#[test]
fn a_link_is_attributed_to_its_provider() {
    use Provider::*;
    for (text, provider) in [
        ("https://us02web.zoom.us/j/8901234567", Zoom),
        ("https://zoom.us/w/123?pwd=xy", Zoom),
        ("https://acme.zoomgov.com/j/55", Zoom),
        ("https://meet.google.com/abc-defg-hij", GoogleMeet),
        ("https://teams.microsoft.com/l/meetup-join/19%3ameeting_Zm8", Teams),
        ("https://teams.live.com/meet/9312", Teams),
        ("https://acme.webex.com/acme/j.php?MTID=m1", Webex),
        ("https://meet.jit.si/DailyStandup", Jitsi),
        ("https://8x8.vc/room", Jitsi),
        ("https://whereby.com/acme", Whereby),
        ("https://chime.aws/1234567890", Chime),
        ("https://global.gotomeeting.com/join/123456789", GotoMeeting),
        ("https://app.goto.com/meeting/xy", GotoMeeting),
        ("https://bluejeans.com/123456", BlueJeans),
        ("https://join.skype.com/abcdef", Skype),
        ("https://telemost.yandex.ru/j/12345678901234", Telemost),
        ("https://telemost.360.yandex.ru/j/12345678901234", Telemost),
        ("https://example.com/rooms/standup", Generic),
    ] {
        assert_eq!(detect(&[text]).map(|l| l.provider), Some(provider), "{text}");
    }
    assert_eq!(detect(&["HTTPS://WHEREBY.COM/Acme"]).unwrap().provider, Whereby);
}

#[test]
fn prose_an_address_or_a_providers_other_pages_are_no_join_link() {
    for text in [
        "no links here at all", "mailto:someone@example.com", "https://zoom.us/download", "https://meet.google.com/tel/123",
        "https://teams.microsoft.com/downloads", "https://telemost.yandex.com/support",
    ] {
        assert_eq!(detect(&[text]), None, "{text}");
    }
    assert_eq!(detect(&["Join: https://zoom.us/download or https://zoom.us/j/42"]).unwrap().provider, Provider::Zoom);
}

#[test]
fn a_named_provider_beats_a_bare_link_and_the_earliest_bare_one_wins() {
    assert_eq!(detect(&["https://example.com/first", "https://meet.google.com/abc-defg-hij"]).unwrap().provider, Provider::GoogleMeet);
    let link = Link::detect(&[None, Some("https://example.com/room"), Some("https://other.test/x")], None).unwrap();
    assert_eq!(link.url, "https://example.com/room");
    assert_eq!(Link::detect(&[None, None], None), None);
    let link = Link::detect(&[Some("https://calendar.yandex.ru/event?event_id=1"), None, Some("Join https://telemost.yandex.ru/j/12345678901234")], None);
    assert_eq!(link.unwrap().provider, Provider::Telemost);
}

#[test]
fn punctuation_quotes_and_line_breaks_end_the_url() {
    for text in [
        "Dial in (https://whereby.com/acme).",
        "<a href=\"https://whereby.com/acme\">join</a>",
        "line one\nhttps://whereby.com/acme\nline three",
        "line one\r\nhttps://whereby.com/acme\r\nline three",
    ] {
        assert_eq!(detect(&[text]).unwrap().url, "https://whereby.com/acme");
    }
}

#[test]
fn a_provider_with_an_app_scheme_opens_in_its_app() {
    for (text, app) in [
        ("https://us02web.zoom.us/j/8901234567", Some("zoommtg://zoom.us/join?confno=8901234567")),
        ("https://us02web.zoom.us/j/89?pwd=SeCrEt", Some("zoommtg://zoom.us/join?confno=89&pwd=SeCrEt")),
        ("https://teams.microsoft.com/l/meetup-join/19%3ameeting_Zm8?x=1", Some("msteams:/l/meetup-join/19%3ameeting_Zm8?x=1")),
        ("https://meet.google.com/abc-defg-hij", None),
        ("https://example.com/room", None),
    ] {
        assert_eq!(detect(&[text]).unwrap().app_url().as_deref(), app);
    }
}

#[test]
fn a_meet_link_opens_as_the_calendars_account() {
    for (text, account, web) in [
        ("https://meet.google.com/abc-defg-hij", Some("user@domain.com"), "https://meet.google.com/abc-defg-hij?authuser=user@domain.com"),
        ("https://meet.google.com/abc?hs=1", Some("user@domain.com"), "https://meet.google.com/abc?hs=1&authuser=user@domain.com"),
        ("https://meet.google.com/abc?authuser=1", Some("user@domain.com"), "https://meet.google.com/abc?authuser=1"),
        ("https://meet.google.com/abc", Some("a+b@domain.com"), "https://meet.google.com/abc?authuser=a%2Bb@domain.com"),
        ("https://us02web.zoom.us/j/89", Some("user@domain.com"), "https://us02web.zoom.us/j/89"),
        ("https://meet.google.com/abc-defg-hij", None, "https://meet.google.com/abc-defg-hij"),
    ] {
        let link = Link::detect(&[Some(text)], account).unwrap();
        assert_eq!(link.web_url(), web);
        assert_eq!(link.url, text, "the link as written is what is copied");
    }
    for (url, address) in [("mailto:user%40domain.com", Some("user@domain.com")), ("mailto:a+b@domain.com", Some("a+b@domain.com")), ("urn:uuid:1F2A", None)] {
        assert_eq!(mail_address(url).as_deref(), address);
    }
}

#[test]
fn the_agenda_is_timed_accepted_and_in_start_order() {
    let events = [
        event("late", 60, 30), event("early", 0, 30), Event { is_all_day: true, ..event("allday", 30, 30) },
        Event { is_declined: true, ..event("declined", 30, 30) },
    ];
    assert_eq!(ids(&agenda(&events, at(0))), ["early", "late"]);
    let over = [event("over", 0, 30)];
    assert!(agenda(&over, at(30)).is_empty());
    assert_eq!(ids(&agenda(&over, at(29))), ["over"]);
}

#[test]
fn the_card_shows_from_five_minutes_out_to_five_minutes_in() {
    let meeting = [event("standup", 60, 30)];
    for (offset, carded) in [(-300, true), (-301, false), (299, true), (300, false)] {
        assert_eq!(FIVE.carded(&meeting, after(60, offset)).is_some(), carded, "{offset}");
    }
    let brief = [event("brief", 60, 3)];
    assert!(FIVE.carded(&brief, after(60, 179)).is_some());
    assert!(FIVE.carded(&brief, after(60, 180)).is_none());
    let without = [linkless("linkless", 60)];
    assert_eq!(FIVE.carded(&without, at(60)), None);
    assert_eq!(ids(&agenda(&without, at(60))), ["linkless"]);
}

#[test]
fn the_chord_joins_wider_than_the_card() {
    let (running, next) = (event("running", 0, 60), event("next", 120, 30));
    let now = after(0, 1800);
    let one = |e: &Event, now| FIVE.joinable(std::slice::from_ref(e), now).map(|e| e.id.clone());
    assert_eq!(FIVE.carded(std::slice::from_ref(&running), now), None, "half an hour in, the card is gone");
    assert_eq!(one(&running, now).as_deref(), Some("running"));
    assert_eq!(one(&next, now).as_deref(), Some("next"));
    assert_eq!(id(FIVE.joinable(&[running, next], after(120, -120))), Some("next"));
    assert_eq!(FIVE.joinable(&[], now), None);
    assert_eq!(one(&event("past", -120, 30), now), None);
}

#[test]
fn a_row_pill_counts_down_through_the_day_then_names_the_date() {
    let start = date("2026-09-23T17:00:00Z");
    let meeting = starting("review", start, 30);
    for (offset, pill) in [
        (-3600, Some(("in 60 min", true))), (-3 * 3600, Some(("in 3 hr", false))), (-18 * 3600, Some(("Wed, Sep 23", false))),
        (29 * 60, Some(("Now", true))), (30 * 60, None), (-40 * 60, Some(("in 40 min", true))), (0, Some(("Now", true))),
    ] {
        let wanted = pill.map(|(text, is_imminent)| Pill { text: text.into(), is_imminent });
        assert_eq!(row_pill(&meeting, plus(start, offset), &calendar()), wanted, "{offset}");
    }
    let late = date("2026-09-23T23:30:00Z");
    assert_eq!(row_pill(&starting("late", plus(late, 2400), 30), late, &calendar()).unwrap().text, "in 40 min");
}

#[test]
fn a_countdown_rounds_up_to_the_minute_and_stays_now_once_started() {
    for (offset, text) in [(-240, "in 4 min"), (-60, "in 1 min"), (-1, "in 1 min"), (0, "Now"), (299, "Now"), (301, "Now"), (-619 * 60, "in 10 hr")] {
        assert_eq!(countdown(at(60), after(60, offset)), text);
    }
    let meeting = event("standup", 60, 30);
    assert_eq!(tray_countdown(&meeting, after(60, 299)), "Now");
    assert_eq!(tray_countdown(&meeting, after(60, 301)), "24 min left");
}

const AUTOMATIC: Summary = Summary { lead_minutes: Some(5), hide_after_minutes: Some(0), linked_only: false };
fn shown(s: Summary, events: &[Event], now: Timestamp) -> Option<String> {
    s.event(events, now, &HashSet::new(), &calendar()).map(|e| e.id.clone())
}

#[test]
fn the_tray_shows_an_event_from_its_lead_until_it_hides() {
    let meeting = [event("standup", 60, 30)];
    for (offset, is_up) in [(-300, true), (-301, false), (-1, true), (0, false)] {
        assert_eq!(shown(AUTOMATIC, &meeting, after(60, offset)).is_some(), is_up, "{offset}");
    }
    assert!(shown(Summary { hide_after_minutes: None, ..AUTOMATIC }, &meeting, at(60)).is_some());
    let lingering = Summary { hide_after_minutes: Some(5), ..AUTOMATIC };
    assert!(shown(lingering, &meeting, after(60, 299)).is_some());
    assert!(shown(lingering, &meeting, after(60, 300)).is_none());
    assert!(shown(lingering, &[event("brief", 60, 3)], after(60, 180)).is_none());
    assert!(shown(AUTOMATIC, &[Event { is_all_day: true, ..event("allday", 60, 30) }], after(60, -120)).is_none());
}

#[test]
fn the_next_event_takes_the_space_of_one_that_hides_or_is_dismissed() {
    let events = [event("standup", 60, 30), event("next", 62, 30)];
    assert_eq!(shown(AUTOMATIC, &events, at(60)).as_deref(), Some("next"));
    for (dismissed, up) in [(vec![], Some("standup")), (vec!["standup"], Some("next")), (vec!["next"], Some("standup")), (vec!["standup", "next"], None)] {
        let dismissed: HashSet<String> = dismissed.into_iter().map(str::to_owned).collect();
        assert_eq!(id(AUTOMATIC.event(&events, after(60, -60), &dismissed, &calendar())), up);
    }
    let (without, with) = (linkless("linkless", 60), event("linked", 61, 30));
    let linked_only = Summary { hide_after_minutes: None, linked_only: true, ..AUTOMATIC };
    let both = [without.clone(), with];
    assert_eq!(shown(AUTOMATIC, &both, after(60, -120)).as_deref(), Some("linkless"));
    assert_eq!(shown(linked_only, &both, after(60, -120)).as_deref(), Some("linked"));
    assert_eq!(shown(linked_only, &[without], after(60, -120)), None);
}

#[test]
fn today_keeps_tomorrows_event_only_thirty_minutes_out() {
    let today = Summary { lead_minutes: None, hide_after_minutes: None, linked_only: false };
    assert!(shown(today, &[starting("later", date("2026-08-23T15:00:00Z"), 30)], date("2026-08-23T10:00:00Z")).is_some());
    let midnight = [starting("midnight", date("2026-08-24T00:00:00Z"), 30)];
    for (now, kept) in [("2026-08-23T23:30:00Z", true), ("2026-08-23T23:29:00Z", false)] {
        assert_eq!(shown(today, &midnight, date(now)).is_some(), kept);
        assert_eq!(has_upcoming(&midnight, date(now), &calendar()), kept);
    }
}

#[test]
fn a_long_title_is_capped_and_says_so() {
    assert_eq!(Summary::title("Standup"), "Standup");
    let capped = Summary::title(&"a".repeat(29));
    assert!(capped.chars().count() == 24 && capped.ends_with('…'));
    assert_eq!(Summary::title(&"b".repeat(24)), "b".repeat(24));
}

#[test]
fn auto_join_fires_once_from_the_start_until_the_grace_ends() {
    let none = HashSet::new();
    let meeting = [event("standup", 60, 30)];
    for (offset, joined, fires) in [(-60, false, false), (0, false, true), (0, true, false), (299, false, true), (300, false, false)] {
        let joined: HashSet<String> = joined.then(|| "standup".to_owned()).into_iter().collect();
        assert_eq!(auto_join(&meeting, after(60, offset), FIVE, at(0), false, &joined).is_some(), fires, "{offset}");
    }
    assert_eq!(auto_join(&[linkless("linkless", 60)], at(60), FIVE, at(0), false, &none), None);
    let running = event("running", 60, 60);
    assert_eq!(auto_join(std::slice::from_ref(&running), at(61), FIVE, at(61), false, &none), None);
    assert_eq!(id(auto_join(&[running, event("later", 90, 30)], at(90), FIVE, at(61), false, &none)), Some("later"));
    let placeholder = [event("placeholder", 60, 30)];
    let call = Event { link: detect(&["https://zoom.us/j/8901234567"]), ..event("call", 60, 30) };
    assert_eq!(id(auto_join(&placeholder, at(60), FIVE, at(0), false, &none)), Some("placeholder"));
    assert_eq!(auto_join(&placeholder, at(60), FIVE, at(0), true, &none), None);
    assert_eq!(id(auto_join(&[event("earlier", 58, 30), call], at(60), FIVE, at(0), true, &none)), Some("call"));
}

#[test]
fn a_draft_needs_a_title_and_runs_from_its_offset() {
    let mut draft = Draft::default();
    assert!(!draft.is_valid());
    draft.title = " \n ".into();
    assert!(!draft.is_valid());
    draft.title = "  Réunion 🎉  ".into();
    assert!(draft.is_valid());
    assert_eq!((draft.start(at(0)), draft.end(at(0))), (at(0), at(30)));
    draft.start_offset = 15;
    draft.duration = 45;
    assert_eq!((draft.start(at(10)), draft.end(at(10))), (at(25), at(70)));
    assert_eq!([Draft::offset_label(0), Draft::offset_label(15), Draft::duration_label(45), Draft::duration_label(60)], ["Now", "15 min", "45 min", "1 hr"]);
}

#[test]
fn notes_read_as_trimmed_plain_text() {
    for (notes, text) in [
        ("  Agenda\n\nBring numbers  ", Some("Agenda\n\nBring numbers")),
        (" \n ", None),
        ("Join <https://teams.microsoft.com/l/meetup-join/1> now", Some("Join <https://teams.microsoft.com/l/meetup-join/1> now")),
        ("a < b and c > d", Some("a < b and c > d")),
        ("<b>Agenda</b><br>Q&amp;A<br/><br><br>Wrap&nbsp;up", Some("Agenda\nQ&A\n\nWrap up")),
        ("<ul><li>One</li><li>Two</li></ul>", Some("• One\n• Two")),
        ("<p>See <a href=\"https://example.com\">https://example.com</a></p>", Some("See https://example.com")),
        ("&amp;lt;b&amp;gt; <br>", Some("&lt;b&gt;")),
    ] {
        assert_eq!(plain_notes(notes).as_deref(), text);
    }
    let one = |name: &str, response, is_organizer| Attendee { name: name.into(), response, is_organizer };
    let (ana, ben, cy) = (one("Ana", Response::Accepted, true), one("Ben", Response::Pending, false), one("Cy", Response::Declined, false));
    let details = Details::new(Some("  \n"), None, vec![ben.clone(), ana.clone(), cy.clone()]);
    assert_eq!(details, Details { location: None, notes: None, attendees: vec![ana, ben, cy] });
}

#[test]
fn days_are_counted_from_midnight_and_named() {
    let now = date("2026-08-23T22:00:00Z");
    let day = |hours: i64| Day::of(plus(now, hours * 3600), now, &calendar());
    assert_eq!([day(1).offset, day(2).offset, day(48).offset], [0, 1, 2]);
    assert_eq!(day(48).start, date("2026-08-25T00:00:00Z"));
    assert_eq!(day(-24), day(1));
    assert_eq!([1, 2, 48].map(|h| day(h).title(&calendar())), ["Today, Aug 23", "Tomorrow, Aug 24", "Tuesday, Aug 25"]);
    let events = [event("standup", 600, 30), event("review", 840, 30), event("kickoff", 1980, 30), event("offsite", 4860, 30)];
    let all: Vec<&Event> = events.iter().collect();
    let days = by_day(&all, at(540), &calendar());
    assert_eq!(days.iter().map(|d| d.0.offset).collect::<Vec<_>>(), [0, 1, 3]);
    assert_eq!(days.iter().map(|d| d.1.len()).collect::<Vec<_>>(), [2, 1, 1]);
    assert!(by_day(&[], at(540), &calendar()).is_empty());
}

#[test]
fn a_span_runs_whole_days_from_todays_midnight() {
    let now = date("2026-08-23T22:00:00Z");
    for (span, end, empty) in [
        (Span::Today, "2026-08-24T00:00:00Z", "Nothing scheduled today"),
        (Span::TodayAndTomorrow, "2026-08-25T00:00:00Z", "Nothing scheduled today or tomorrow"),
        (Span::NextSevenDays, "2026-08-30T00:00:00Z", "Nothing scheduled in the next 7 days"),
    ] {
        assert_eq!(span.interval(now, &calendar()), (date("2026-08-23T00:00:00Z"), date(end)));
        assert_eq!(span.nothing_scheduled(), empty);
    }
}
