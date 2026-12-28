//! The page of the widgets: the row as it stands, what each card needs to know, and the ones there are to add.

use super::{Line, Page};
use crate::ai::usage::Shown;
use crate::widgets::{graph, placeholder};
use crate::Core;
use ajar_core::ai::plan_usage::{self, Provider};
use ajar_core::calc::{date, Zone};
use ajar_core::launcher::entry::Icon;
use ajar_core::launcher::IconTint;
use ajar_core::settings::{Key, SettingsTab};
use ajar_core::settings_search::Target;
use ajar_core::tr;
use ajar_core::widgets::{city, *};
use ajar_platform::Fetch;
use serde_json::{json, Value};
use std::time::Duration;

/// How long typing has to rest before the city is looked for.
const REST: Duration = Duration::from_millis(250);

impl Line {
    fn icon_button(self, symbol: &str, label: String, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        self.control(json!({ "k": "button", "symbol": symbol, "label": label }), move |c, _| act(c))
    }
}

impl Page<'_> {
    pub(super) fn widgets(&mut self) {
        let c = self.c;
        let layout = c.widget_layout();
        self.untitled("Widgets").footer(format!(
            "{}\n{}",
            tr!("Choose up to four widgets."),
            tr!("With search empty, press ↑ for widgets or ↓ for results.")
        ));
        let mut head = Line::item("launcher", tr!("Launcher")).with("strong", true);
        if c.widgets.undo.as_ref().is_some_and(|u| u.1 == layout) {
            head = head.button(tr!("Undo"), |c| {
                if let Some((before, _)) = c.widgets.undo.take() {
                    c.set_widgets(&before);
                }
            });
        }
        if !layout.slots().is_empty() {
            let show = json!({ "k": "toggle", "on": !layout.hidden, "label": tr!("Show Widgets") });
            head = head.text(tr!("Show Widgets")).control(show, |c, v| {
                let on = v == true;
                c.edit_widgets(|l| l.hidden = !on);
            });
        }
        self.line(head);
        let compact = c.defaults.bool(Key::CompactMode);
        let mut mode = Line::new("Show Widgets in Compact Mode").switch(c, Key::ShowWidgetsInCompactMode).off(!compact);
        if compact {
            mode = mode.sub(tr!("When search is empty, widgets replace the shortcut buttons."));
        } else {
            let hint = json!({ "k": "hint", "text": tr!("Choose Compact in General → Window mode to enable this option.") });
            mode = mode.with("faint", true).control(hint, |c, _| {
                let entry = ajar_core::settings_search::entries().find(|e| matches!(e.target, Target::Row(_)) && e.title == "Window mode");
                c.reveal_settings(Some(SettingsTab::General), entry);
            });
        }
        self.line(mode);
        if !layout.slots().is_empty() {
            let few = layout.slots().len() <= 2;
            let cards: Vec<Value> = layout
                .slots()
                .iter()
                .map(|s| json!({ "span": s.span, "content": sample(c, &s.kind, !few && s.span < 6) }))
                .collect();
            self.line(Line::item("strip", "").with("kind", "strip").with("cards", cards).with("faint", layout.hidden));
        }
        for (i, slot) in layout.slots().iter().enumerate() {
            let kind = slot.kind.clone();
            let mut line = Line::item(&kind.raw(), kind.title()).icon(Icon::tile(kind.symbol(), kind.tint()));
            if !layout.sizes().is_empty() {
                let options = layout.sizes().iter().map(|w| json!({ "value": w, "title": c.width_label(*w) })).collect();
                let of = kind.clone();
                line = line.pick(slot.span.into(), options, move |c, v| {
                    let Some(span) = v.as_u64() else { return };
                    c.edit_widgets(|l| l.resize(&of, span as usize));
                });
            }
            let to = |at: Option<usize>| {
                let kind = kind.clone();
                move |c: &mut Core| c.edit_widgets(|l| l.swap_to(&kind, at.unwrap_or(0)))
            };
            let gone = kind.clone();
            self.line(
                line.icon_button("chevron.left", tr!("Move Left"), to(i.checked_sub(1)))
                    .off(i == 0)
                    .icon_button("chevron.right", tr!("Move Right"), to(Some(i + 1)))
                    .off(i + 1 == layout.slots().len())
                    .icon_button("minus.circle", tr!("Remove Widget"), move |c| c.edit_widgets(|l| l.remove(&gone))),
            );
        }
        if layout.has(&Widget::Weather) || c.weather_place().is_some() {
            self.weather();
        }
        if layout.has(&Widget::WorldClocks) {
            self.clocks(&layout);
        }
        if layout.has(&Widget::Notes) || layout.has(&Widget::ChatSessions) {
            self.untitled("Titles").line(Line::item("titles", tr!("Hide note and chat titles")).toggle(layout.hide_titles, |c, on| {
                c.edit_widgets(|l| l.hide_titles = on);
            }));
        }
        self.gallery(&layout);
    }
    fn weather(&mut self) {
        let c = self.c;
        self.group("Weather");
        if let Some(place) = c.weather_place().filter(|_| !c.widgets.changing_city) {
            self.line(
                Line::item("place", place.city)
                    .with("strong", true)
                    .icon(Icon::symbol("checkmark.circle.fill"))
                    .with("tone", "accent")
                    .button(tr!("Change City"), |c| {
                        c.widgets.city = CitySearch::default();
                        c.widgets.changing_city = true;
                    })
                    .icon_button("minus.circle", tr!("Remove"), |c| c.set_setting(Key::WeatherPlace, Value::Null)),
            );
            return;
        }
        let search = &c.widgets.city;
        let matches: Vec<Value> = search.matches().iter().map(|(p, region)| json!([p.city, region])).collect();
        let view = json!({
            "query": search.query(), "busy": search.is_busy(), "matches": matches, "highlight": search.highlight,
            "failed": search.failed().then(|| tr!("Couldn’t find a city. Try a city and country.")),
            "prompt": tr!("Search cities"), "clear": tr!("Clear"), "cancel": c.widgets.changing_city.then(|| tr!("Cancel")),
        });
        self.line(Line::item("city", "").with("kind", "city").with("city", view).control(json!({ "k": "city" }), Core::city_act));
    }
    fn clocks(&mut self, layout: &Layout) {
        self.group("World Clocks");
        for (i, id) in layout.zones.iter().enumerate() {
            let Some(zone) = Zone::get(id) else { continue };
            let swap = |to: usize| move |c: &mut Core| c.edit_zones(|z| if i.max(to) < z.len() { z.swap(i, to) });
            let gone = id.clone();
            self.line(
                Line::item(id, zone.label())
                    .with("beside", id.as_str())
                    .icon_button("chevron.up", tr!("Move Up"), swap(i.saturating_sub(1)))
                    .off(i == 0)
                    .icon_button("chevron.down", tr!("Move Down"), swap(i + 1))
                    .off(i + 1 == layout.zones.len())
                    .icon_button("minus.circle", tr!("Remove"), move |c| c.edit_zones(|z| {
                        if z.len() > 1 {
                            z.retain(|z| *z != gone);
                        }
                    }))
                    .off(layout.zones.len() == 1),
            );
        }
        if layout.zones.len() < Layout::ZONE_LIMIT {
            let free = date::known_zones().into_iter().filter(|z| !layout.zones.contains(&z.id));
            let options: Vec<Value> =
                free.map(|z| json!({ "value": z.id, "title": z.label(), "section": z.id.split('/').next() })).collect();
            let add = json!({ "k": "pick", "title": tr!("Add Clock"), "symbol": "plus", "prompt": tr!("Search"), "options": options });
            self.line(Line::bar("add").control(add, |c, v| {
                let Some(id) = v.as_str().filter(|z| Zone::get(z).is_some()).map(str::to_owned) else { return };
                c.edit_zones(|z| if z.len() < Layout::ZONE_LIMIT && !z.contains(&id) { z.push(id) });
            }));
        }
    }
    fn gallery(&mut self, layout: &Layout) {
        let c = self.c;
        let mut line = Line::item("gallery", "").with("kind", "gallery");
        let mut cards = vec![];
        for kind in c.widget_gallery() {
            let added = layout.has(&kind);
            cards.push(json!({ "title": kind.title(), "added": added, "purpose": purpose(&kind), "content": sample(c, &kind, false) }));
            let of = kind.clone();
            line = if added {
                line.button(tr!("Remove"), move |c| c.edit_widgets(|l| l.remove(&of)))
            } else if layout.slots().len() < Layout::LIMIT {
                line.button(tr!("Add"), move |c| c.edit_widgets(|l| l.add(of.clone(), None)))
            } else {
                let options: Vec<Value> =
                    layout.slots().iter().map(|s| json!({ "value": s.kind.raw(), "title": s.kind.title() })).collect();
                line.control(json!({ "k": "pick", "title": tr!("Replace"), "options": options }), move |c, v| {
                    if let Some(old) = v.as_str().and_then(Widget::from_raw) {
                        c.edit_widgets(|l| l.add(of.clone(), Some(&old)));
                    }
                })
            };
        }
        self.group("Widget Gallery").line(line.with("cards", cards));
    }
}

impl Core {
    fn edit_widgets(&mut self, change: impl FnOnce(&mut Layout)) {
        let before = self.widget_layout();
        let mut after = before.clone();
        change(&mut after);
        if after != before {
            self.set_widgets(&after);
            self.widgets.undo = Some((before, after));
        }
    }
    /// The clocks aren't part of what Undo brings back.
    fn edit_zones(&mut self, change: impl FnOnce(&mut Vec<String>)) {
        let mut layout = self.widget_layout();
        change(&mut layout.zones);
        self.set_widgets(&layout);
    }
    fn city_act(&mut self, v: &Value) {
        let search = &mut self.widgets.city;
        let index = v["index"].as_u64().unwrap_or(0) as usize;
        let place = match v["act"].as_str().unwrap_or_default() {
            "query" => {
                let request = search.set_query(v["text"].as_str().unwrap_or_default());
                return self.find_city(request, REST);
            }
            "submit" => {
                let (place, request) = search.submit();
                self.find_city(request, Duration::ZERO);
                place
            }
            "step" => {
                search.step(v["by"].as_i64().unwrap_or(0) as isize);
                None
            }
            "light" => {
                search.highlight = index.min(search.matches().len().saturating_sub(1));
                None
            }
            "choose" => search.choose(index),
            _ => return self.end_city_search(),
        };
        self.take_city(place);
    }
    fn take_city(&mut self, place: Option<Place>) {
        if let Some(place) = place {
            self.set_setting(Key::WeatherPlace, json!(place));
            self.end_city_search();
        }
    }
    pub(super) fn end_city_search(&mut self) {
        self.widgets.city = CitySearch::default();
        self.widgets.changing_city = false;
    }
    fn find_city(&mut self, request: Option<(u64, String)>, rest: Duration) {
        let Some((number, text)) = request else { return };
        let (url, agent) = (city::address(&text, &self.look().language), crate::widgets::agent(self.version()));
        self.later(rest, move |c| {
            // Typing went on.
            if !c.widgets.city.awaits(number) {
                return;
            }
            c.background(
                move |p| {
                    let reply = p.fetch(&Fetch { url, agent, if_modified_since: None, timeout: Duration::from_secs(10) }).ok()?;
                    (reply.status == 200).then(|| city::parse(&reply.body)).flatten()
                },
                move |c, found| {
                    let place = c.widgets.city.found(number, found);
                    c.take_city(place);
                },
            );
        });
    }
}

fn purpose(kind: &Widget) -> String {
    match kind {
        Widget::Weather => tr!("Hourly forecast for a city you choose."),
        Widget::FlightTracker => tr!("Track a flight’s status, gate and arrival time."),
        Widget::Agenda => tr!("See upcoming meetings and open their details."),
        Widget::WorldClocks => tr!("Compare cities and copy the local time."),
        Widget::Notes => tr!("Open recently edited notes."),
        Widget::AiUsage => tr!("Check plan limits and reset times."),
        Widget::ChatSessions => tr!("Resume a conversation or see who’s replying."),
        Widget::NowPlaying => tr!("See and control what’s playing on your PC."),
        Widget::Network => tr!("Track download and upload speeds."),
        Widget::Memory => tr!("See how much physical memory is in use."),
        Widget::Cpu => tr!("Follow CPU activity across all cores."),
        Widget::Extension(extension, _) => extension.clone(),
    }
}
/// What a card looks like, with made-up things on it.
fn sample(c: &Core, kind: &Widget, small: bool) -> Value {
    let icon = Icon::tile(kind.symbol(), kind.tint());
    let example = |title: String, detail: String| json!({ "k": "example", "icon": icon, "title": title, "detail": detail });
    if small {
        return json!({ "k": "mini", "icon": icon, "title": kind.title() });
    }
    match kind {
        Widget::Cpu | Widget::Memory | Widget::Network => graph(kind, &made_up(), 3, c.calc.region.percent),
        Widget::WorldClocks => {
            let rows = [("London", "09:00"), ("Tokyo", "18:00"), ("New York", "04:00")]
                .map(|(name, time)| json!({ "id": name, "name": name, "time": time, "day": null, "help": name }));
            json!({ "k": "clocks", "rows": rows })
        }
        Widget::AiUsage => {
            let of = Shown { provider: Provider::Claude, window: plan_usage::sample(), status: None };
            json!({ "k": "usage", "listed": false, "rows": [c.usage_view(&of)] })
        }
        Widget::Weather => json!({
            "k": "weather", "city": "Dhaka", "failed": false, "sunny": true, "hours": [], "help": "",
            "first": { "time": null, "symbol": kind.symbol(), "temperature": "24 °C" },
        }),
        Widget::Agenda => example("15:20".into(), tr!("Design review")),
        Widget::Notes => example(tr!("Weekend plans"), tr!("Reading list")),
        Widget::ChatSessions => example(tr!("Design review"), tr!("Replying")),
        Widget::Extension(..) => example(tr!("Design review"), tr!("Reading list")),
        Widget::NowPlaying => json!({
            "k": "player", "title": "Nocturne", "artist": "Frédéric Chopin", "playing": true, "toggle": true, "previous": true,
            "next": true, "words": { "toggle": tr!("Pause"), "previous": "", "next": "" }, "duration": 100, "position": 28,
            "observed": 0, "rate": 0, "art": null, "icon": Icon::tile(kind.symbol(), IconTint::Pink), "span": 3,
        }),
        _ => placeholder(kind, Status::no_usage()),
    }
}
/// A minute of a computer that is at work, by the original's own curves.
fn made_up() -> Vec<Metrics> {
    let (mut history, mut last): (Vec<Metrics>, Option<Counters>) = (vec![], None);
    let (mut busy, mut down, mut up) = (0u32, 0u64, 0u64);
    for second in 0..=SECONDS as u32 {
        let t = f64::from(second);
        let pulse = (t / 7.0).sin().powi(8);
        busy += (20.0 + 12.0 * t.sin() + 58.0 * pulse) as u32;
        down += (350_000.0 + 320_000.0 * (2.0 * t).sin() + 3_000_000.0 * pulse) as u64;
        up += (170_000.0 + 130_000.0 * (3.0 * t).cos() + 2_000_000.0 * (t / 5.0).cos().powi(8)) as u64;
        let total = 16u64 << 30;
        let used = (total as f64 * (0.47 + t / 290.0 + 0.04 * (t / 2.0).cos())) as u64;
        let now = Counters {
            time: t,
            cpu: Some(CpuTicks { user: busy, system: 0, idle: (second + 1) * 100 - busy }),
            memory: Some(Memory { used, total }),
            links: Some([(1, Link { received: down, sent: up })].into()),
        };
        history.push(Metrics::new(&now, last.as_ref()));
        last = Some(now);
    }
    history
}
