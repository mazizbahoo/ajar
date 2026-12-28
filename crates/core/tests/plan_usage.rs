//! Plan limits, with the original's cases.

use ajar_core::ai::plan_usage::*;
use ajar_core::calc::date::Calendar;
use serde_json::{json, Value};

const NOW: f64 = 1_795_500_000.0;

fn reply(payload: Value) -> String {
    reply_to(payload, "ajar-usage")
}
fn reply_to(payload: Value, id: &str) -> String {
    format!(
        "{}\n",
        json!({"type": "control_response", "response": {"subtype": "success", "request_id": id, "response": payload}})
    )
}
fn read(output: &str) -> PlanUsage {
    match claude(output) {
        Reading::Usage(usage) => usage,
        other => panic!("{other:?}"),
    }
}
fn titles(usage: &PlanUsage) -> Vec<&str> {
    usage.windows.iter().map(|w| w.title.as_str()).collect()
}
fn of(used: f64, id: &str) -> Window {
    Window::new(id, id, used, Some(WEEK), None)
}
fn window(used: f64) -> Window {
    of(used, "w")
}
fn resetting(used: f64, after: f64) -> Window {
    Window { resets_at: Some(NOW + after), ..window(used) }
}
fn usage(windows: &[Window]) -> PlanUsage {
    PlanUsage { plan: None, windows: windows.to_vec(), reset_credit: None }
}

#[test]
fn claude_reads_plan_windows_and_fractional_reset_times() {
    let output = format!(
        "{}\n{}",
        json!({"type": "system", "subtype": "init"}),
        reply(json!({"subscription_type": "pro", "rate_limits_available": true, "rate_limits": {
            "five_hour": {"utilization": 45, "resets_at": "2026-11-24T23:00:00.179639+00:00"},
            "seven_day": {"utilization": 75.5, "resets_at": "2026-11-25T08:00:00+00:00"},
            "seven_day_oauth_apps": null, "seven_day_opus": null, "seven_day_sonnet": null}}))
    );
    let usage = read(&output);
    assert_eq!(usage.plan.as_deref(), Some("Pro"));
    assert_eq!(usage.windows.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), ["five_hour", "seven_day"]);
    assert_eq!(titles(&usage), ["5-hour", "Weekly"]);
    assert_eq!(usage.window("seven_day").unwrap().used, 75.5);
    let short = usage.window("five_hour").unwrap();
    assert!((short.resets_at.unwrap() - 1_795_561_200.0).abs() < 1.0);
    assert_eq!(short.duration, Some(FIVE_HOURS));
    assert_eq!(usage.reset_credit, None);
}
#[test]
fn claude_reports_unavailable_limits() {
    assert_eq!(claude(&reply(json!({"rate_limits_available": false, "rate_limits": null}))), Reading::Unavailable);
}
#[test]
fn claude_fails_without_usable_limits() {
    let error =
        json!({"type": "control_response", "response": {"subtype": "error", "request_id": "ajar-usage", "error": "nope"}});
    for output in [
        format!("{error}\n"),
        String::new(),
        reply_to(json!({"rate_limits_available": true}), "someone-else"),
        reply(json!({"rate_limits_available": true, "rate_limits": {}})),
    ] {
        assert_eq!(claude(&output), Reading::Failed, "{output}");
    }
}
#[test]
fn claude_prefers_scoped_model_limits_and_ignores_incomplete_ones() {
    let usage = read(&reply(json!({"rate_limits_available": true, "rate_limits": {
        "seven_day": {"utilization": 10},
        "model_scoped": [{"display_name": "Opus", "utilization": 30}, {"display_name": " ", "utilization": 5}, {"display_name": "Fable"}],
        "seven_day_opus": {"utilization": 99}, "seven_day_sonnet": {"utilization": 20}}})));
    assert_eq!(titles(&usage), ["Weekly", "Opus weekly", "Sonnet weekly"]);
    assert_eq!(usage.window("model:opus").unwrap().used, 30.0);
    assert_eq!(usage.plan, None);
}
#[test]
fn claude_is_asked_on_one_line_and_its_answer_is_known_by_the_same_name() {
    let asked = claude_request();
    assert!(asked.ends_with('\n') && asked.trim_end().lines().count() == 1);
    let id = serde_json::from_str::<Value>(&asked).unwrap()["request_id"].as_str().unwrap().to_owned();
    assert!(is_claude_answer(&reply_to(json!({}), &id)));
    assert!(!is_claude_answer(r#"{"type":"system"}"#));
}

#[test]
fn codex_reads_plan_windows_and_reset_credit() {
    let limit = json!({"limitId": "codex", "limitName": null, "planType": "plus",
        "primary": {"usedPercent": 66, "windowDurationMins": 300, "resetsAt": 1795558348},
        "secondary": {"usedPercent": 55, "windowDurationMins": 10080, "resetsAt": 1795814198}});
    let usage = codex(&json!({"rateLimits": limit, "rateLimitsByLimitId": {"codex": limit},
        "rateLimitResetCredits": {"availableCount": 2, "credits": [{"id": "credit-a", "status": "available", "resetType": "codexRateLimits"}]}}))
    .unwrap();
    assert_eq!(usage.plan.as_deref(), Some("Plus"));
    assert_eq!(titles(&usage), ["5-hour", "Weekly"]);
    assert_eq!(usage.windows.iter().map(|w| w.used).collect::<Vec<_>>(), [66.0, 55.0]);
    assert_eq!(usage.windows[1].resets_at, Some(1_795_814_198.0));
    assert_eq!(usage.windows[1].duration, Some(WEEK));
    assert_eq!(usage.reset_credit, Some(ResetCredit { id: "credit-a".into(), count: 2 }));
}
#[test]
fn codex_cannot_choose_a_credit_from_the_count_alone() {
    assert_eq!(available_credit(&json!({"rateLimitResetCredits": {"availableCount": 2, "credits": null}}), None), None);
}
#[test]
fn codex_chooses_only_an_available_credit_of_the_right_type() {
    let credit = |id: &str, status: &str, kind: &str| json!({"id": id, "status": status, "resetType": kind});
    let answer = json!({"rateLimitResetCredits": {"availableCount": 2, "credits": [
        credit("spent", "redeemed", "codexRateLimits"), credit("unknown", "available", "unknown"),
        credit("credit-a", "available", "codexRateLimits"), credit("credit-b", "available", "codexRateLimits")]}});
    for (wanted, expected) in [
        (None, Some("credit-a")),
        (Some("credit-b"), Some("credit-b")),
        (Some("spent"), None),
        (Some("unknown"), None),
        (Some("other-account"), None),
    ] {
        assert_eq!(available_credit(&answer, wanted).map(|c| c.id).as_deref(), expected, "{wanted:?}");
    }
}
#[test]
fn codex_names_general_and_specific_windows() {
    let several = json!({"rateLimitsByLimitId": {
        "spark": {"limitName": "Spark", "primary": {"usedPercent": 5, "windowDurationMins": 1440}},
        "codex": {"primary": {"usedPercent": 1, "windowDurationMins": 90}, "secondary": {"usedPercent": 2}}}});
    assert_eq!(titles(&codex(&several).unwrap()), ["90-minute", "Secondary window", "Spark · 1-day"]);
    assert_eq!(titles(&codex(&json!({"rateLimits": {"primary": {"usedPercent": 12}}})).unwrap()), ["Primary window"]);
}
#[test]
fn codex_without_windows_has_no_usage() {
    assert_eq!(codex(&json!({})), None);
}

#[test]
fn window_levels_start_at_their_thresholds() {
    for (used, level) in [(79.9, Level::Normal), (80.0, Level::High), (95.0, Level::Critical)] {
        assert_eq!(window(used).level(), level, "{used}");
    }
}
#[test]
fn a_window_stays_between_nothing_and_all() {
    assert_eq!(window(140.0).used, 100.0);
    assert_eq!(window(-3.0).fraction(), 0.0);
}
#[test]
fn exhaustion_projects_from_elapsed_time_and_pace() {
    let ahead = resetting(60.0, WEEK * 0.6);
    assert!((ahead.elapsed(NOW).unwrap() - 0.4).abs() < 0.000_1);
    assert!((ahead.exhaustion(NOW).unwrap() - NOW - WEEK * 0.4 * 40.0 / 60.0).abs() < 1.0);
}
#[test]
fn exhaustion_omits_windows_that_last_or_cannot_be_projected() {
    for (used, left) in [(20.0, 0.5), (5.0, 0.95), (100.0, 0.5)] {
        assert_eq!(resetting(used, WEEK * left).exhaustion(NOW), None, "{used}");
    }
}
#[test]
fn elapsed_time_needs_both_the_span_and_the_reset() {
    assert_eq!(Window { duration: None, ..resetting(50.0, 60.0) }.elapsed(NOW), None);
    assert_eq!(window(50.0).elapsed(NOW), None);
}

#[test]
fn a_pin_survives_being_kept() {
    let pinned = Pin::Window(Provider::ChatGpt, "codex/primary".into());
    assert_eq!(Pin::from_raw(pinned.raw().as_deref()), pinned);
    assert_eq!(Pin::Automatic.raw(), None);
    for raw in [None, Some("gemini:x")] {
        assert_eq!(Pin::from_raw(raw), Pin::Automatic);
    }
}
#[test]
fn a_pin_falls_back_to_the_first_fullest_window() {
    let all =
        All::from([(Provider::Claude, usage(&[of(40.0, "a"), of(70.0, "b")])), (Provider::ChatGpt, usage(&[of(70.0, "c")]))]);
    let on = |p, id: &str| Pin::Window(p, id.into());
    for (pin, id, effective) in [
        (Pin::Automatic, "b", Pin::Automatic),
        (on(Provider::Claude, "a"), "a", on(Provider::Claude, "a")),
        (on(Provider::ChatGpt, "missing"), "b", Pin::Automatic),
    ] {
        let (provider, window) = pin.target(&all).unwrap();
        assert_eq!((provider, window.id.as_str()), (Provider::Claude, id));
        assert_eq!(pin.effective(&all), effective);
    }
    assert_eq!(Pin::Automatic.target(&All::new()), None);
}

#[test]
fn alerts_require_a_threshold_crossing_or_a_large_reset() {
    for (before, now) in [(None, 97.0), (Some(81.0), 90.0), (Some(88.0), 60.0), (Some(40.0), 2.0)] {
        let old = before.map(|b| usage(&[window(b)]));
        assert_eq!(alert(Provider::Claude, old.as_ref(), &usage(&[window(now)])), None, "{before:?} {now}");
    }
    let (old, new) = (usage(&[of(70.0, "a")]), usage(&[of(90.0, "b")]));
    assert_eq!(alert(Provider::Claude, Some(&old), &new), None, "only the same window is compared");
}
#[test]
fn an_alert_names_the_window_and_the_most_severe_wins() {
    let high = alert(Provider::Claude, Some(&usage(&[window(70.0)])), &usage(&[window(81.0)])).unwrap();
    assert_eq!((high.kind, high.message.as_str()), (AlertKind::Reached(Level::High), "Claude w limit at 81%"));

    let (old, new) = (usage(&[of(70.0, "a"), of(90.0, "b")]), usage(&[of(85.0, "a"), of(96.0, "b")]));
    assert_eq!(alert(Provider::ChatGpt, Some(&old), &new).unwrap().kind, AlertKind::Reached(Level::Critical));

    let reset = alert(Provider::ChatGpt, Some(&usage(&[window(88.0)])), &usage(&[window(4.0)])).unwrap();
    assert_eq!((reset.kind, reset.message.as_str()), (AlertKind::Reset, "ChatGPT w limit reset"));
}

#[test]
fn overlapping_polls_and_turns_publish_only_the_newest_read() {
    let mut m = Monitor::default();
    let p = Provider::ChatGpt;
    let (stale, turn, refreshed) = (usage(&[window(97.0)]), usage(&[window(4.0)]), usage(&[window(12.0)]));
    let turn_started = m.begin();

    let first = m.read(p, false, NOW).unwrap();
    let after = m.begin();
    assert_eq!(m.apply(p, turn.clone(), after, NOW), Finished::Published { before: None });
    assert_eq!(m.finish(p, first, Reading::Usage(stale.clone()), NOW), Finished::Quiet);
    assert!(!m.entries[&p].is_refreshing);

    let second = m.read(p, true, NOW).unwrap();
    assert_eq!((m.read(p, true, NOW), m.read(p, true, NOW)), (None, None));
    let Finished::Again(third) = m.finish(p, second, Reading::Usage(stale.clone()), NOW) else { panic!() };
    assert_eq!(m.entries[&p].usage.as_ref(), Some(&turn));

    assert_eq!(m.finish(p, third, Reading::Usage(refreshed.clone()), NOW), Finished::Published { before: Some(turn) });
    assert_eq!(m.apply(p, stale, turn_started, NOW), Finished::Quiet);
    assert_eq!(m.entries[&p].usage, Some(refreshed));
}
#[test]
fn a_reading_waits_half_a_minute_unless_it_is_forced() {
    let mut m = Monitor::default();
    let p = Provider::Claude;
    let first = m.read(p, false, NOW).unwrap();
    m.finish(p, first, Reading::Failed, NOW);
    assert_eq!(m.read(p, false, NOW + 29.0), None);
    let second = m.read(p, false, NOW + 30.0).unwrap();
    // Forgotten meanwhile, so nobody waits for it.
    m.forget(p);
    assert_eq!(m.finish(p, second, Reading::Usage(usage(&[window(1.0)])), NOW), Finished::Quiet);
    assert!(m.entries.is_empty());
    assert!(m.read(p, true, NOW + 31.0).is_some());
}
#[test]
fn a_pause_keeps_what_is_known() {
    let mut m = Monitor::default();
    let begun = m.read(Provider::Claude, true, NOW).unwrap();
    m.finish(Provider::Claude, begun, Reading::Usage(usage(&[window(1.0)])), NOW);
    m.read(Provider::Claude, true, NOW);
    m.read(Provider::ChatGpt, true, NOW);
    m.pause();
    assert_eq!(m.entries.keys().collect::<Vec<_>>(), [&Provider::Claude]);
    assert!(!m.entries[&Provider::Claude].is_refreshing);
}

#[test]
fn a_note_explains_stale_or_failed_readings() {
    for (age, failed, note) in
        [(60.0, false, None), (960.0, false, Some(Note::Updated { ago: 960.0 })), (60.0, true, Some(Note::RefreshFailed))]
    {
        let entry = Entry { usage: Some(usage(&[window(10.0)])), updated_at: Some(NOW - age), is_refreshing: false, failed };
        assert_eq!(entry.note(NOW), note);
    }
    assert_eq!(Entry { failed: true, ..Entry::default() }.note(NOW), None);
}
#[test]
fn times_are_told_short() {
    for (seconds, expected) in [(3.0 * 86_400.0 + 3_700.0, "3d 1h"), (2.0 * 3_600.0 + 14.0 * 60.0, "2h 14m"), (20.0, "1m")] {
        assert_eq!(duration_text(seconds), expected);
    }
    assert_eq!(percent_text(45.4, 1), "45%");
    let calendar = Calendar::default();
    for (after, expected) in [(3_600.0, "7:00 AM"), (3.0 * 86_400.0, "Fri 6:00 AM"), (20.0 * 86_400.0, "Dec 14")] {
        assert_eq!(reset_text(NOW + after, NOW, &calendar), expected);
    }
}
