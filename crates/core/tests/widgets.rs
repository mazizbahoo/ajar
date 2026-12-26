//! The original's WidgetTests, with its inputs and results.

use ajar_core::widgets::{Widget::*, *};
use serde_json::{json, Value};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

fn spans(l: &Layout) -> Vec<usize> {
    l.slots().iter().map(|s| s.span).collect()
}
fn kinds(l: &Layout) -> Vec<Widget> {
    l.visible().iter().map(|s| s.kind.clone()).collect()
}
fn row(widgets: &[Widget]) -> Layout {
    let mut l = Layout::default();
    widgets.iter().for_each(|w| l.add(w.clone(), None));
    l
}

#[test]
fn only_idle_playback_uses_the_leading_play_symbol() {
    assert_eq!(Status::idle().icon, StatusIcon::Play);
    assert_eq!(Status::loading("Weather".into(), None).icon, StatusIcon::None);
    assert_eq!(Status::loading("AI Usage".into(), Some("Checking usage…".into())).icon, StatusIcon::None);
    let rest = [
        Status::choose_city(),
        Status::calendar_off(),
        Status::notes_off(),
        Status::ai_off(),
        Status::no_events(),
        Status::no_notes(),
        Status::no_chats(),
        Status::no_usage(),
        Status::retry("Weather unavailable".into()),
    ];
    assert!(rest.iter().all(|s| s.icon == StatusIcon::Corner));
}
#[test]
fn hidden_items_show_counts_without_reporting_an_empty_list() {
    for (kind, none) in [(Notes, "No notes yet"), (ChatSessions, "No chats yet")] {
        assert_eq!(Status::recent(&kind, 0, true).unwrap().title, none);
        let hidden = Status::recent(&kind, 2, true).unwrap();
        assert_eq!((hidden.title, hidden.detail.as_str()), (kind.title(), "2"));
        assert_eq!(Status::recent(&kind, 2, false), None);
    }
}
#[test]
fn a_fresh_up_arrow_requires_an_empty_search_and_no_compact_shortcut() {
    let enters = Navigation::can_enter;
    assert!(enters("", true, true, false, false));
    assert!(!enters(" ", true, true, false, false));
    assert!(!enters("music", true, true, false, false));
    assert!(!enters("", false, true, false, false));
    assert!(!enters("", true, false, false, false));
    assert!(!enters("", true, true, true, false));
    assert!(!enters("", true, true, false, true));
    assert_eq!([(true, 3), (true, 1), (false, 3)].map(|(w, n)| Navigation::landing(w, n)), [1, 0, 0]);
}
#[test]
fn layout_survives_relaunch() {
    let mut l = row(&[Notes, Weather]);
    l.resize(&Weather, 8);
    l.hide_titles = true;
    l.zones = vec!["Asia/Dhaka".into()];
    assert_eq!(Layout::from_stored(&l.to_stored()).unwrap(), l);
    assert_eq!(Layout::from_settings(&l.to_settings()).unwrap(), l);
    assert_eq!(Layout::from_stored(&json!({})), None);
    let place = Place::new("Tokyo", 35.676, 139.65, "Asia/Tokyo");
    assert_eq!(Place::from_value(&json!(place)), Some(place));
}
#[test]
fn all_eleven_ordered_widths_round_trip() {
    let mut l = Layout::default();
    assert!(l.visible().is_empty());
    assert_eq!(Widget::BUILT_IN.len(), 11);
    let mut shapes = BTreeSet::new();
    for kind in &Widget::BUILT_IN[..4] {
        l.add(kind.clone(), None);
        shapes.insert(spans(&l));
        for slot in l.slots() {
            for width in l.sizes() {
                let mut changed = l.clone();
                changed.resize(&slot.kind, *width);
                assert!(changed.is_valid());
                assert_eq!(Layout::from_settings(&changed.to_settings()).as_ref(), Some(&changed));
                assert_eq!(Layout::from_stored(&changed.to_stored()).as_ref(), Some(&changed));
                shapes.insert(spans(&changed));
            }
        }
    }
    assert_eq!(shapes.len(), 11);
}
#[test]
fn adding_removing_moving_and_replacing_preserve_a_valid_layout() {
    let mut l = row(&[Agenda, Network, Notes]);
    l.resize(&Agenda, 6);
    l.swap_to(&Agenda, 1);
    assert_eq!(spans(&l), [3, 6, 3]);
    l.hidden = true;
    assert!(l.visible().is_empty());
    l.add(Memory, Some(&Agenda));
    assert_eq!((kinds(&l), spans(&l)), (vec![Network, Memory, Notes], vec![3, 6, 3]));
    assert_eq!((l.size(&Memory, 1), l.size(&Memory, -1)), (None, Some(4)));
    l.add(Weather, None);
    l.add(Cpu, None);
    l.add(Notes, Some(&Network));
    assert_eq!(kinds(&l), [Network, Memory, Notes, Weather]);
    l.remove(&Notes);
    assert_eq!(spans(&l), [4, 4, 4]);
    assert_eq!(l.adjacent(&Network, -1), Some(&Network));
    assert_eq!(l.adjacent(&Network, 1), Some(&Memory));
    assert_eq!(l.adjacent(&Weather, 1), Some(&Weather));
}
#[test]
fn extension_slots_use_stable_command_ids_and_keep_built_in_spellings() {
    let widget = Extension("sample".into(), "show-builds".into());
    let mut l = row(&[WorldClocks, widget.clone()]);
    l.swap_to(&widget, 0);
    l.resize(&widget, 4);
    let stored = l.to_stored();
    let names: Vec<_> = stored["slots"].as_array().unwrap().iter().map(|s| s["kind"].as_str().unwrap()).collect();
    assert_eq!(names, ["extension-command:sample/show-builds", "worldClocks"]);
    assert_eq!(Layout::from_stored(&stored).as_ref(), Some(&l));
    assert_eq!(Layout::from_settings(&l.to_settings()).as_ref(), Some(&l));
    let without = |l: &Layout| l.available(|w| !matches!(w, Extension(..)));
    assert_eq!(l.available(|_| true), l);
    assert_eq!(without(&l).visible(), [Slot { kind: WorldClocks, span: 12 }]);
    assert_eq!(spans(&l), [4, 8]);
    assert_eq!(Widget::from_raw("extension-command:sample/"), None);
    assert_eq!(Widget::from_raw("extension-command:../bad"), None);
    l.remove(&WorldClocks);
    assert!(without(&l).visible().is_empty());
}
#[test]
fn reject_corrupt_widths_duplicate_cards_and_unknown_zones() {
    let decode = |name: &str, span: f64, zones: Value| {
        let cards = json!([{ "id": "notes", "span": 6.0 }, { "id": name, "span": span }]);
        Layout::from_settings(&json!({ "cards": cards, "hidden": false, "hideTitles": true, "zones": zones }))
    };
    let dhaka = || json!(["Asia/Dhaka"]);
    assert!(decode("cpu", 6.0, dhaka()).unwrap().hide_titles);
    for (name, span) in [("notes", 6.0), ("unknown", 6.0), ("agenda", 3.0), ("agenda", 6.1), ("agenda", f64::MAX)] {
        assert_eq!(decode(name, span, dhaka()), None);
    }
    for zones in [json!([]), json!(["Asia/Dhaka", "Asia/Dhaka"]), json!(["not-a-zone"])] {
        assert_eq!(decode("agenda", 6.0, zones), None);
    }
}
#[test]
fn a_meeting_due_on_reopen_only_takes_selection_after_a_reset() {
    let slots = row(&[Notes]).slots().to_vec();
    for (reset, at) in [(true, 1), (false, 2)] {
        let hidden = Navigation { slots: slots.clone(), meeting: None, popped_to_root: reset };
        let shown = Navigation { slots: slots.clone(), meeting: Some("due".into()), popped_to_root: false };
        assert_eq!(shown.selection(&hidden, 1, 3), at);
    }
}
#[test]
fn join_window_and_widget_changes_preserve_the_selected_favorite() {
    let nav = |widgets: &[Widget], meeting: Option<&str>| Navigation {
        slots: row(widgets).slots().to_vec(),
        meeting: meeting.map(String::from),
        popped_to_root: false,
    };
    let empty = nav(&[], None);
    let (plain, meeting) = (nav(&[Notes, Agenda], None), nav(&[Notes, Agenda], Some("today")));
    assert_eq!(plain.selection(&empty, 0, 4), 1);
    assert_eq!(meeting.selection(&plain, 1, 5), 2);
    assert_eq!(plain.selection(&meeting, 2, 4), 1);
    assert_eq!(plain.selection(&meeting, 1, 4), 1);
    assert_eq!(meeting.selection(&plain, 0, 5), 0);
    assert_eq!(empty.selection(&meeting, 4, 3), 2);
    assert_eq!(empty.selection(&plain, 0, 0), 0);
    assert_eq!(nav(&[Notes], None).card(&plain, Some(&Agenda)), Some(Notes));
    assert_eq!(meeting.card(&plain, Some(&Agenda)), Some(Agenda));
}

fn links(time: f64, all: &[(u32, u64, u64)]) -> Counters {
    let links =
        all.iter().map(|(id, received, sent)| (*id, Link { received: *received, sent: *sent })).collect::<BTreeMap<_, _>>();
    Counters { time, links: Some(links), ..Default::default() }
}
#[test]
fn rates_use_elapsed_time_and_ignore_interface_changes() {
    let first = links(0.0, &[(1, 50, 1), (2, 500, 200)]);
    let last = links(2.0, &[(1, 750, 251), (2, 1, 0), (3, 9000, 5000)]);
    assert_eq!(Metrics::new(&last, Some(&first)).rates, Some(Rates { down: 350.0, up: 125.0 }));
    assert_eq!(Metrics::new(&first, None).rates, None);
    assert_eq!(Metrics::new(&first, Some(&last)).rates, None);
    assert_eq!(Metrics::new(&links(1.0, &[(4, 1000, 1)]), Some(&first)).rates, None);
    let wake = Counters { time: 90.0, ..last };
    assert_eq!(Metrics::new(&wake, Some(&first)).rates, None);
}
#[test]
fn cpu_handles_tick_wrap() {
    // Windows counts nice time as user time already.
    let first = CpuTicks { user: u32::MAX - 1, system: 12, idle: 15 };
    let last = CpuTicks { user: 1, system: 14, idle: 20 };
    assert_eq!(first.usage(&first), None);
    let usage = last.usage(&first).unwrap();
    assert_eq!((usage.user, usage.system, usage.total()), (0.3, 0.2, 0.5));
}
#[test]
fn bounded_history_drops_expired_samples() {
    let mut history = History::default();
    let memory = Some(ajar_core::widgets::Memory { used: 24, total: 32 });
    for second in 0..=90 {
        history.append(Metrics::new(&Counters { time: second as f64, memory, ..Default::default() }, None));
    }
    assert_eq!(history.points.len(), 61);
    assert_eq!(history.points[0].memory.unwrap().fraction(), 0.75);
    history.append(Metrics::new(&Counters { time: 160.0, ..Default::default() }, None));
    assert_eq!(history.points.len(), 1);
    assert!(history.points[0].starts_segment);
    history.retain(&BTreeSet::from([Notes]));
    assert!(history.points.is_empty());
}

fn city(name: &str) -> (Place, String) {
    (Place::new(name, 1.0, 2.0, "Asia/Dhaka"), "Region".into())
}
#[test]
fn changing_the_city_query_discards_late_results_and_pending_return() {
    let mut s = CitySearch::default();
    assert_eq!(s.set_query("   "), None);
    assert!(!s.is_busy());
    let (first, asked) = s.set_query(" Dhaka ").unwrap();
    s.submit();
    let (second, _) = s.set_query("London").unwrap();
    assert_eq!(asked, "Dhaka");
    assert_eq!(s.found(first, Some(vec![city("a"), city("b")])), None);
    assert!(s.is_busy() && s.matches().is_empty());
    assert_eq!(s.found(second, Some(vec![city("a"), city("b")])), None);
    assert!(!s.is_busy());
    assert_eq!(s.matches().len(), 2);
    assert!(s.step(-1));
    assert_eq!(s.highlight, 0);
    assert!(s.step(1) && s.step(1));
    assert_eq!(s.highlight, 1);
    assert_eq!(s.submit().0, Some(city("b").0));
    s.set_query("");
    assert!(!s.is_busy() && !s.step(1));
}
#[test]
fn city_search_can_retry_and_submit_before_suggestions_arrive() {
    let mut s = CitySearch::default();
    let (id, _) = s.set_query("Dhaka").unwrap();
    s.found(id, None);
    assert!(s.failed());
    let (none, again) = s.submit();
    assert!(none.is_none() && !s.failed());
    assert_eq!(s.found(again.unwrap().0, Some(vec![city("a"), city("b")])), Some(city("a").0));
    assert!(s.matches().is_empty());
    let (id, _) = s.set_query("City").unwrap();
    s.found(id, Some(vec![]));
    assert!(s.failed() && !s.is_busy());
}

#[test]
fn weather_only_uses_hourly_forecasts_for_the_chosen_place() {
    let data = br#"{"properties":{"timeseries":[
        {"time":"2026-12-16T12:00:00Z","data":{"instant":{"details":{"air_temperature":11.5}},
         "next_1_hours":{"summary":{"symbol_code":"clearsky_night"}}}},
        {"time":"2026-12-16T13:00:00Z","data":{"instant":{"details":{"air_temperature":12.5}}}}]}}"#;
    let hours = hours(data).unwrap();
    assert_eq!(hours.len(), 1);
    assert_eq!((hours[0].symbol(), hours[0].celsius), ("moon.stars.fill", 11.5));
    let place = Place::new("London", 51.50745, -0.12767, "Europe/London");
    assert_eq!(place.latitude, 51.507);
    let other = Place::new("Paris", 48.857, 2.352, "Europe/Paris");
    let now = hours[0].date;
    let f = Forecast { place: place.clone(), hours, fetched: now, next_request: now, last_modified: Some("stamp".into()) };
    assert_eq!(f.remaining(now).len(), 1);
    assert!(f.remaining(now + 3600.0).is_empty());
    let refreshed = f.refreshed(now + 51.0, None, None);
    assert!(refreshed.remaining(now).is_empty());
    assert_eq!(refreshed.remaining(now + 51.0), &f.hours[..]);
    assert_eq!(f.refreshed(now, None, None).next_request, now + 10800.0);
    assert_eq!(f.refreshed(now, Some(now + 14400.0), None).next_request, now + 14400.0);
    assert!(f.refreshed(now - 21600.0, None, None).remaining(now).is_empty());
    assert_eq!(request(&Place::new("Paris", 291.0, 2.352, "Europe/Paris"), None), None);
    let r = request(&place, Some(&f)).unwrap();
    assert_eq!(r.if_modified_since.as_deref(), Some("stamp"));
    assert_eq!(r.url, "https://api.met.no/weatherapi/locationforecast/2.0/compact?lat=51.507&lon=-0.128");
    assert_eq!(request(&other, Some(&f)).unwrap().if_modified_since, None);
    assert_eq!(http_date("Wed, 16 Dec 2026 12:00:00 GMT"), Some(now));
}

#[test]
fn system_session_follows_the_current_player_and_its_capabilities() {
    let session = Session {
        app: "example.Player".into(),
        app_name: "Player".into(),
        title: "Movement 1".into(),
        artist: "Orchestra".into(),
        identifier: Some("item-1".into()),
        playing: true,
        rate: Some(1.5),
        duration: Some(300.0),
        position: Some(20.0),
        can_play: true,
        can_pause: true,
        can_toggle: true,
        ..Default::default()
    };
    let track = session.track(30.0).unwrap();
    assert_eq!((track.player.id.as_str(), track.identifier.as_deref()), ("example.Player", Some("item-1")));
    assert_eq!((track.title.as_str(), track.artist.as_str()), ("Movement 1", "Orchestra"));
    assert_eq!(track.commands, BTreeSet::from([Command::Toggle]));
    assert_eq!(track.elapsed(36.0), 29.0);
}
#[test]
fn live_and_paused_system_sessions_handle_partial_metadata() {
    let session = Session {
        app: "example.Radio".into(),
        app_name: "Radio App".into(),
        title: "Radio".into(),
        can_play: true,
        can_next: true,
        can_previous: true,
        ..Default::default()
    };
    let track = session.track(0.0).unwrap();
    assert_eq!(track.commands, BTreeSet::from([Command::Toggle, Command::Next, Command::Previous]));
    assert_eq!((track.artist.as_str(), track.elapsed(1e12)), ("Radio App", 0.0));
    assert_eq!(Session { title: "  ".into(), ..session }.track(0.0), None);
}
fn item(app: &str, identifier: &str, artwork: Option<&str>, playing: bool) -> Playback {
    let session = Session {
        app: app.into(),
        app_name: "Browser".into(),
        title: "Clip".into(),
        artist: "Artist".into(),
        playing,
        identifier: Some(identifier.into()),
        artwork_id: artwork.map(String::from),
        position: Some(10.0),
        duration: Some(45.0),
        can_toggle: true,
        ..Default::default()
    };
    Playback::Track(session.track(0.0).unwrap())
}
fn clip(artwork: Option<&str>, playing: bool) -> Playback {
    item("21", "clip", artwork, playing)
}
#[test]
fn transport_rechecks_the_player_and_recording_but_allows_progress() {
    let original = clip(None, true).track().unwrap().clone();
    let is = |change: &dyn Fn(&mut Track)| {
        let mut other = original.clone();
        change(&mut other);
        original.matches(&other)
    };
    assert!(is(&|t| t.position = 5.0));
    assert!(!is(&|t| t.player.id = "2".into()));
    assert!(!is(&|t| t.title = "B".into()));
    assert!(!is(&|t| t.playing = false));
    assert!(!is(&|t| t.identifier = Some("id".into())));
}
#[test]
fn playback_refresh_waits_for_the_player_to_acknowledge_the_toggle() {
    let (playing, paused) = (clip(None, true), clip(None, false));
    let reads = Cell::new(0);
    let read = |first: &Playback, then: &Playback| {
        reads.set(reads.get() + 1);
        if reads.get() == 1 {
            first.clone()
        } else {
            then.clone()
        }
    };
    assert_eq!(refresh(playing.track(), || read(&playing, &paused), |_| {}), paused);
    assert_eq!(reads.get(), 2);
    assert_eq!(refresh(paused.track(), || read(&paused, &playing), |_| {}), playing);
    assert_eq!(reads.get(), 3);
}

type Shot = Snapshot<&'static str>;
fn with_cover() -> Shot {
    Shot::default().updating(clip(Some("cover"), true), |_| Some("cover"))
}
#[test]
fn reopening_and_toggling_reuse_the_same_cover() {
    assert_eq!(Shot::default().state, Playback::Loading);
    let mut s = with_cover();
    s.suspend(true);
    assert_eq!((&s.state, s.artwork), (&clip(Some("cover"), true), Some("cover")));
    for playing in [true, false, true] {
        s = s.updating(clip(Some("cover"), playing), |_| panic!("the cover is there"));
        assert_eq!((&s.state, s.artwork), (&clip(Some("cover"), playing), Some("cover")));
    }
}
#[test]
fn hiding_or_removing_the_widget_releases_the_last_track_and_artwork() {
    let mut s = with_cover();
    s.suspend(false);
    assert_eq!(s, Shot::default());
}
#[test]
fn missing_or_delayed_replacement_keeps_the_cover_until_the_new_one_arrives() {
    let paused = with_cover().updating(clip(None, false), |_| None);
    assert_eq!((&paused.state, paused.artwork), (&clip(None, false), Some("cover")));
    let waiting = paused.updating(clip(Some("new"), true), |_| None);
    assert_eq!((&waiting.state, waiting.artwork), (&clip(Some("new"), true), Some("cover")));
    assert_eq!(waiting.updating(clip(Some("new"), true), |_| Some("new")).artwork, Some("new"));
}
#[test]
fn a_delayed_first_cover_gets_one_retry_for_the_same_identifier() {
    let is = |id| clip(id, true);
    let first = Shot::default().updating(is(Some("cover")), |_| None);
    assert_eq!(first.artwork, None);
    assert_eq!(first.updating(is(Some("cover")), |_| Some("cover")).artwork, Some("cover"));
    let missing = first.updating(is(Some("cover")), |_| None);
    let same = missing.updating(is(Some("cover")), |_| panic!("a missing cover is not asked for on every look"));
    let waiting = same.updating(is(Some("new")), |_| None);
    assert_eq!(waiting.updating(is(Some("new")), |_| Some("cover")).artwork, Some("cover"));
    let unavailable = first.updating(is(None), |_| None);
    unavailable.updating(is(None), |_| panic!("without an identifier there is nothing to retry"));
}
#[test]
fn artwork_never_crosses_recordings_players_or_an_idle_session() {
    for state in [item("21", "other", Some("cover"), true), item("22", "clip", Some("cover"), true), Playback::Idle] {
        let next = with_cover().updating(state.clone(), |_| None);
        assert_eq!((next.state, next.artwork), (state, None));
    }
}
#[test]
fn track_progress_freezes_when_paused_and_stops_at_duration() {
    let at = |playing, now| clip(None, playing).track().unwrap().elapsed(now);
    assert_eq!((at(false, 10.0), at(true, 10.0), at(true, 60.0)), (10.0, 20.0, 45.0));
}

#[test]
fn a_city_search_keeps_the_towns() {
    use ajar_core::widgets::city;
    let url = city::address("São Paulo & co", "pt-BR");
    assert!(url.contains("name=S%C3%A3o%20Paulo%20%26%20co&") && url.contains("language=pt&"), "{url}");
    let body = br#"{"results":[
        {"name":"London","feature_code":"PPLC","latitude":51.50853,"longitude":-0.12574,"timezone":"Europe/London","admin1":"England","country":"United Kingdom"},
        {"name":"London","feature_code":"AIRP","latitude":51.5,"longitude":0,"timezone":"Europe/London"},
        {"name":"Singapore","feature_code":"PPLC","latitude":1.28,"longitude":103.85,"timezone":"Asia/Singapore","country":"Singapore"},
        {"name":"Nowhere","feature_code":"PPL","latitude":1,"longitude":1,"timezone":"Mars/Base"}]}"#;
    let found = city::parse(body).unwrap();
    assert_eq!(found.iter().map(|m| (m.0.city.as_str(), m.1.as_str())).collect::<Vec<_>>(), [("London", "England, United Kingdom"), ("Singapore", "")]);
    assert_eq!(found[0].0.latitude, 51.509);
    assert_eq!(city::parse(b"{\"generationtime_ms\":0.4}"), Some(vec![]));
    assert_eq!(city::parse(b"oops"), None);
}
