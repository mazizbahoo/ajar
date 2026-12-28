//! What of a plan is used: the icon in the notification area, what it opens, its alerts and its card.

mod common;
use ajar_app::flyout::Kind;
use ajar_core::settings::Key;
use common::Rig;
use serde_json::{json, Value};
use std::path::PathBuf;

const NOW: f64 = 1_795_500_000.0;
const HOUR: f64 = 3600.0;

struct Plan {
    r: Rig,
    dir: tempfile::TempDir,
}
impl std::ops::Deref for Plan {
    type Target = Rig;
    fn deref(&self) -> &Rig {
        &self.r
    }
}
fn claude(five: f64, week: f64) -> Value {
    // In two hours, and in two days.
    let (soon, later) = ("2026-11-24T08:00:00+00:00", "2026-11-26T06:00:00+00:00");
    json!({ "five_hour": { "utilization": five, "resets_at": soon }, "seven_day": { "utilization": week, "resets_at": later } })
}
fn codex(used: f64, resets: usize) -> Value {
    let primary = json!({ "usedPercent": used, "windowDurationMins": 300, "resetsAt": NOW + HOUR });
    let credit = json!({ "id": "credit-1", "status": "available", "resetType": "codexRateLimits" });
    json!({
        "rateLimits": { "primary": primary, "planType": "plus" },
        "rateLimitResetCredits": { "availableCount": resets, "credits": [credit] },
    })
}
impl Plan {
    /// Signed in to these, and with AI on.
    fn new(who: &[&str], limits: Value) -> Self {
        let p = Self { r: Rig::new(), dir: tempfile::tempdir().unwrap() };
        *p.fake.clock.lock().unwrap() = Some(NOW);
        p.limits(limits);
        let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/stubs/plan.cjs");
        let mut overrides = json!({});
        for name in ["claude", "codex"] {
            let path = p.dir.path().join(if cfg!(windows) { format!("{name}.cmd") } else { name.into() });
            if who.contains(&name) {
                let of = [("AS", name.to_string()), ("LIMITS", p.file("limits")), ("STUB_LOG", p.file("log"))];
                let body = if cfg!(windows) {
                    let set: String = of.iter().map(|(k, v)| format!("@set \"{k}={v}\"\r\n")).collect();
                    format!("{set}@node \"{}\" %*\r\n", script.display())
                } else {
                    let set: String = of.iter().map(|(k, v)| format!("export {k}='{v}'\n")).collect();
                    format!("#!/bin/sh\n{set}exec node '{}' \"$@\"\n", script.display())
                };
                std::fs::write(&path, body).unwrap();
                #[cfg(unix)]
                std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            }
            overrides[name] = json!({ "commandPath": path.to_string_lossy(), "environmentNames": [] });
        }
        *p.fake.home.lock().unwrap() = p.dir.path().to_string_lossy().into_owned();
        p.set(Key::AiInstalledOverrides, overrides);
        p.set(Key::AiInstalledProviders, json!(["claude", "codex"]));
        p.set(Key::AiEnabled, true.into());
        p
    }
    fn file(&self, name: &str) -> String {
        self.dir.path().join(name).to_string_lossy().into()
    }
    fn limits(&self, limits: Value) {
        // Whole at once, for one that is asked may be reading it.
        std::fs::write(self.file("next"), limits.to_string()).unwrap();
        std::fs::rename(self.file("next"), self.file("limits")).unwrap();
    }
    fn log(&self) -> Vec<Value> {
        let all = std::fs::read_to_string(self.file("log")).unwrap_or_default();
        all.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }
    fn set(&self, key: Key, value: Value) {
        self.app.with(|c| c.set_setting(key, value));
    }
    fn last(&self, start: &str) -> Option<String> {
        self.shell.0.lock().unwrap().iter().rev().find_map(|e| e.strip_prefix(start).map(Into::into))
    }
    fn icon(&self) -> String {
        self.last("usage tray ").unwrap_or_default()
    }
    fn see(&self, icon: &str) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while self.icon() != icon {
            assert!(std::time::Instant::now() < end, "{:?}, not {icon}", self.icon());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    fn toggle(&self) {
        self.app.with(|c| c.toggle_flyout(Kind::Usage));
    }
    fn rows(&self) -> Vec<Value> {
        let all: Value = self.last("flyout ").map_or(Value::Null, |e| serde_json::from_str(&e).unwrap());
        all["rows"].as_array().cloned().unwrap_or_default()
    }
    fn items(&self) -> Vec<String> {
        self.rows().iter().filter_map(|r| r["title"].as_str().map(Into::into)).collect()
    }
    fn cards(&self) -> Vec<Value> {
        self.rows().iter().filter(|r| r["k"] == "card").map(|r| r["card"].clone()).collect()
    }
    fn choose(&self, title: &str) {
        fn find(rows: &[Value], title: &str) -> Option<Value> {
            rows.iter()
                .find_map(|r| if r["title"] == title { Some(r["id"].clone()) } else { find(r["items"].as_array()?, title) })
        }
        let id = find(&self.rows(), title).unwrap_or_else(|| panic!("no {title} in {:?}", self.items()));
        self.app.handle("flyout", "flyout.choose", json!({ "id": id })).unwrap();
    }
    fn card(&self) -> Value {
        let all: Value = self.last("widgets ").map_or(Value::Null, |e| serde_json::from_str(&e).unwrap());
        all["cards"][0]["content"].clone()
    }
    fn show_card(&self) {
        let slots = json!([{ "kind": "aiUsage", "span": 12 }]);
        let zones = ["Europe/London", "Asia/Tokyo", "America/New_York", "Asia/Dhaka"];
        self.set(Key::CompactMode, false.into());
        self.set(Key::WidgetLayout, json!({ "slots": slots, "hidden": false, "hideTitles": false, "zones": zones }));
    }
}

#[test]
fn the_icon_follows_the_fullest_limit_and_goes_with_its_setting() {
    let p = Plan::new(&["claude", "codex"], json!({ "claude": claude(20.0, 55.0), "codex": codex(96.0, 0) }));
    assert_eq!((p.icon(), p.log()), (String::new(), vec![]), "nothing is read unasked");
    p.set(Key::AiUsageMenuBar, true.into());
    p.see("ChatGPT 5-hour: 96% used 0.96 Critical");
    p.set(Key::AiUsageMenuBar, false.into());
    assert_eq!(p.icon(), "none");
    p.set(Key::AiUsageMenuBar, true.into());
    p.see("ChatGPT 5-hour: 96% used 0.96 Critical");
    p.set(Key::AiEnabled, false.into());
    assert_eq!(p.icon(), "none");
}
#[test]
fn its_panel_tells_each_plan_and_what_to_follow() {
    let p = Plan::new(&["claude", "codex"], json!({ "claude": claude(80.0, 20.0), "codex": codex(10.0, 0) }));
    p.set(Key::AiUsageMenuBar, true.into());
    p.see("Claude 5-hour: 80% used 0.80 High");
    p.toggle();
    p.until_within(20, |_| p.last("flyout ").is_some());
    p.until_within(20, |_| p.cards().iter().filter(|c| c["says"].is_null()).count() == 2);
    let cards = p.cards();
    assert_eq!(
        cards.iter().map(|c| (c["title"].as_str().unwrap(), c["plan"].as_str().unwrap())).collect::<Vec<_>>(),
        [("Claude", "Max"), ("ChatGPT", "Plus")]
    );
    let five = &cards[0]["windows"][0];
    assert_eq!((&five["title"], &five["used"], &five["level"]), (&json!("5-hour"), &json!("80% used"), &json!("high")));
    assert!(five["reset"].as_str().unwrap().starts_with("2h · "), "{five}");
    assert_eq!(five["pace"], 0.6);
    assert_eq!(five["warning"], "At this pace, runs out in 45m");
    assert_eq!(p.items(), ["Show in System Tray", "Refresh", "AI Settings…"]);

    p.choose("Weekly");
    assert_eq!(p.icon(), "Claude Weekly: 20% used 0.20 Normal");
    assert_eq!(p.last("flyout "), Some("null".into()), "a choice closes it");
    // The click on the icon that closes it doesn't open it again.
    p.toggle();
    assert!(p.rows().is_empty());
    *p.fake.clock.lock().unwrap() = Some(NOW + 1.0);
    p.toggle();
    let pinned = p.rows().iter().find(|r| r["title"] == "Show in System Tray").unwrap()["items"].as_array().unwrap().clone();
    let on: Vec<_> = pinned.iter().filter(|i| i["on"] == true).map(|i| i["title"].clone()).collect();
    assert_eq!(on, ["Weekly"]);
    p.choose("AI Settings…");
    assert!(
        p.last("open settings").is_some() || p.shell.0.lock().unwrap().iter().any(|e| e.contains("settings")),
        "{:?}",
        p.events()
    );
}
#[test]
fn a_reading_is_asked_for_again_only_after_a_while() {
    let p = Plan::new(&["claude"], json!({ "claude": claude(20.0, 5.0) }));
    p.set(Key::AiUsageMenuBar, true.into());
    p.see("Claude 5-hour: 20% used 0.20 Normal");
    assert_eq!(p.log().len(), 1);
    p.limits(json!({ "claude": claude(30.0, 5.0) }));
    p.toggle();
    p.choose("Refresh");
    assert_eq!(p.items(), ["Show in System Tray", "Refresh", "AI Settings…"], "it stays open");
    *p.fake.clock.lock().unwrap() = Some(NOW + 31.0);
    p.choose("Refresh");
    p.see("Claude 5-hour: 30% used 0.30 Normal");
    assert_eq!(p.log().len(), 2);
}
#[test]
fn an_alert_tells_once_that_a_limit_nears() {
    let p = Plan::new(&["claude"], json!({ "claude": claude(20.0, 5.0) }));
    p.set(Key::AiUsageMenuBar, true.into());
    p.see("Claude 5-hour: 20% used 0.20 Normal");
    assert_eq!(p.last("hud "), None);
    let read = |used: f64, after: f64, is: &str| {
        *p.fake.clock.lock().unwrap() = Some(NOW + after);
        p.limits(json!({ "claude": claude(used, 5.0) }));
        p.app.with(|c| c.toggle_flyout(Kind::Usage));
        p.app.with(|c| c.toggle_flyout(Kind::Usage));
        p.see(is);
    };
    read(81.0, 100.0, "Claude 5-hour: 81% used 0.81 High");
    let said = p.last("hud ").expect("an alert");
    assert!(said.contains("neutral") && said.contains("Claude"), "{said}");
    p.events();
    read(82.0, 200.0, "Claude 5-hour: 82% used 0.82 High");
    assert_eq!(p.last("hud "), None, "the same level is no news");
    p.set(Key::AiUsageAlerts, false.into());
    read(95.0, 300.0, "Claude 5-hour: 95% used 0.95 Critical");
    assert_eq!(p.last("hud "), None);
}
#[test]
fn a_free_reset_is_used_only_after_a_yes_and_while_it_is_still_there() {
    let limits = |resets| json!({ "codex": codex(97.0, resets), "outcome": "reset" });
    let p = Plan::new(&["codex"], limits(2));
    p.set(Key::AiUsageMenuBar, true.into());
    p.see("ChatGPT 5-hour: 97% used 0.97 Critical");
    let ask = || {
        p.toggle();
        assert_eq!(p.rows().iter().find(|r| r["title"] == "Reset ChatGPT Limits…").unwrap()["sub"], "2 free resets available");
        p.choose("Reset ChatGPT Limits…");
        let dialog: Value = serde_json::from_str(&p.last("dialog ").expect("a question")).unwrap();
        assert_eq!(dialog["title"], "Reset ChatGPT limits?");
        dialog["id"].clone()
    };
    let used = || p.log().iter().filter(|l| !l["consume"].is_null()).count();
    let id = ask();
    assert_eq!(used(), 0);
    // It was spent elsewhere meanwhile.
    p.limits(limits(0));
    p.app.handle("dialog", "dialog.choose", json!({ "id": id, "i": 0 })).unwrap();
    p.until_within(20, |_| p.last("hud ").is_some_and(|h| h.contains("No resets available")));
    assert_eq!(used(), 0);
}
#[test]
fn a_reset_names_its_credit_and_reads_the_limits_again() {
    let p = Plan::new(&["codex"], json!({ "codex": codex(97.0, 1), "outcome": "reset" }));
    p.set(Key::AiUsageMenuBar, true.into());
    p.see("ChatGPT 5-hour: 97% used 0.97 Critical");
    p.toggle();
    p.choose("Reset ChatGPT Limits…");
    let dialog: Value = serde_json::from_str(&p.last("dialog ").unwrap()).unwrap();
    p.app.handle("dialog", "dialog.choose", json!({ "id": dialog["id"], "i": 0 })).unwrap();
    p.until_within(20, |_| p.last("hud ").is_some_and(|h| h.contains("ChatGPT limits reset")));
    let consumed = p.log().into_iter().find(|l| !l["consume"].is_null()).unwrap();
    assert_eq!(consumed["consume"]["creditId"], "credit-1");
    assert!(uuid::Uuid::parse_str(consumed["consume"]["idempotencyKey"].as_str().unwrap()).is_ok());
}
#[test]
fn without_a_plan_the_panel_offers_to_turn_one_on() {
    let p = Plan::new(&[], json!({}));
    p.set(Key::AiUsageMenuBar, true.into());
    p.see("AI Usage 0.00 Normal");
    p.toggle();
    p.until_within(20, |_| p.items().first().is_some_and(|t| t == "Turn On Claude or Codex…"));
    // An API key has no plan either.
    let p = Plan::new(&["codex"], json!({ "account": "apiKey", "codex": codex(1.0, 0) }));
    p.set(Key::AiUsageMenuBar, true.into());
    p.toggle();
    p.until_within(20, |_| p.items().first().is_some_and(|t| t == "Turn On Claude or Codex…"));
}
#[test]
fn the_card_reads_only_while_it_is_seen() {
    let p = Plan::new(&["claude"], json!({ "claude": claude(20.0, 5.0) }));
    p.show_card();
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(p.log(), Vec::<Value>::new());
    p.app.toggle_palette();
    p.until_within(20, |_| p.card()["k"] == "usage");
    let rows = p.card()["rows"].clone();
    assert_eq!((&rows[0]["percent"], &rows[0]["title"], &rows[1]["percent"]), (&json!("20%"), &json!("5-hour"), &json!("5%")));
    assert!(rows[0]["help"].as_str().unwrap().starts_with("Claude · 5-hour · 20% used · Resets "), "{rows}");
    assert_eq!(p.last("usage tray "), None);
}
#[test]
fn the_card_says_why_it_is_empty() {
    let p = Plan::new(&["claude"], json!({ "claude": null }));
    p.show_card();
    p.app.toggle_palette();
    p.until_within(20, |_| p.card()["title"] == "Couldn't read usage");
    let p = Plan::new(&[], json!({}));
    p.show_card();
    p.app.toggle_palette();
    p.until_within(20, |_| p.card()["title"].as_str().is_some_and(|t| t != "Checking usage…" && !t.is_empty()));
    p.key("ArrowUp");
    assert_eq!(p.view()["primary"]["title"], "AI");
}
