//! My Schedule, one meeting's page, and the form of a new event.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, Row, Section};
use crate::Core;
use ajar_core::calendar::{self, Draft, Event, Response};
use ajar_core::launcher::entry::Icon;
use ajar_core::palette::Shortcut;
use ajar_core::tr;
use serde_json::{json, Value};

pub const START_MENU: &str = "event-start";
pub const DURATION_MENU: &str = "event-duration";

pub struct Schedule;
impl Schedule {
    fn meetings<'a>(&self, c: &'a Core) -> Vec<&'a Event> {
        let query = c.palette.query().trim().to_lowercase();
        let mut all = c.agenda();
        all.retain(|e| query.is_empty() || [&e.title, &e.calendar_name].iter().any(|t| t.to_lowercase().contains(&query)));
        all
    }
    fn meeting(&self, c: &Core, i: usize) -> Option<Event> {
        self.meetings(c).get(i).copied().cloned()
    }
}
impl Screen for Schedule {
    fn rows(&self, c: &Core) -> usize {
        self.meetings(c).len()
    }
    fn body(&self, c: &Core) -> Body {
        let row = |e: &&Event| Row {
            id: e.id.clone(),
            icon: Some(Icon::plain(e.symbol())),
            title: e.title.clone(),
            style: Some("meeting"),
            meeting: Some(c.meeting_view(e)),
            ..Default::default()
        };
        let own = &c.calc.calendar;
        let days = calendar::by_day(&self.meetings(c), crate::calculator::instant(c.now()), own);
        let sections = days.iter().map(|(day, events)| Section { title: Some(day.title(own)), rows: events.iter().map(row).collect(), ..Default::default() });
        // Nothing to read is another thing than a free afternoon.
        let empty = if !c.calendar_is_on() {
            tr!("Calendar is off. Turn it on in Settings.")
        } else if !c.has_calendar_accounts() {
            tr!("No calendar is added yet. Add one in Settings.")
        } else if !c.palette.query().trim().is_empty() {
            tr!("No matching meetings")
        } else if let Some(why) = c.calendar_trouble() {
            why
        } else {
            c.calendar_span().nothing_scheduled()
        };
        Body::List { sections: sections.collect(), empty: empty.into() }
    }
    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        Some(self.meeting(c, i).map_or_else(|| tr!("Open in Calendar"), |e| Core::meeting_verb(&e)))
    }
    fn has_actions(&self, c: &Core, i: usize) -> bool {
        i < self.rows(c)
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        self.meeting(c, i).map(|e| Core::meeting_menu(&e, true))
    }
    fn activate(&self, c: &mut Core, i: usize) {
        if let Some(e) = self.meeting(c, i) {
            c.join(&e, false);
        }
    }
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        self.meeting(c, i).is_some_and(|e| c.meeting_secondary(&e))
    }
    fn perform(&self, c: &mut Core, s: Shortcut, i: usize) -> bool {
        self.meeting(c, i).is_some_and(|e| c.meeting_shortcut(s, &e, true))
    }
}

pub struct Meeting;
impl Meeting {
    fn shown(&self, c: &Core) -> Option<Event> {
        c.meeting_details().map(|(e, _)| e.clone())
    }
}
impl Screen for Meeting {
    fn rows(&self, _: &Core) -> usize {
        0
    }
    fn body(&self, c: &Core) -> Body {
        let Some((e, details)) = c.meeting_details() else {
            return Body::List { sections: vec![], empty: tr!("This meeting is no longer available").into() };
        };
        let own = &c.calc.calendar;
        let words = [calendar::day_label(e.start, own), e.range(own), e.calendar_name.clone()];
        let words: Vec<String> = words.into_iter().filter(|w| !w.is_empty()).collect();
        let who = |a: &calendar::Attendee| {
            let (symbol, tone, says) = match a.response {
                Response::Accepted => ("checkmark.circle.fill", "success", tr!("Accepted")),
                Response::Tentative => ("questionmark.circle.fill", "warning", tr!("Maybe")),
                Response::Declined => ("xmark.circle.fill", "danger", tr!("Declined")),
                Response::Pending => ("circle.dashed", "none", tr!("No response")),
            };
            json!({ "name": a.name, "symbol": symbol, "tone": tone, "says": says, "role": a.is_organizer.then(|| tr!("Organizer")) })
        };
        let data = json!({
            "id": e.id, "symbol": e.symbol(), "title": e.title, "color": e.color, "says": words.join(" · "),
            "location": details.location, "notes": details.notes,
            "attendees": details.attendees.iter().map(who).collect::<Vec<Value>>(),
            "words": { "attendees": tr!("Attendees"), "notes": tr!("Description") },
        });
        Body::Page { page: "meeting".into(), data }
    }
    fn primary(&self, c: &Core, _: usize) -> Option<String> {
        self.shown(c).map(|e| Core::meeting_verb(&e))
    }
    fn hides_field(&self, _: &Core) -> bool {
        true
    }
    fn acts_without_rows(&self, _: &Core) -> bool {
        true
    }
    fn actions(&self, c: &Core, _: usize) -> Option<Menu> {
        self.shown(c).map(|e| Core::meeting_menu(&e, false))
    }
    fn activate(&self, c: &mut Core, _: usize) {
        if let Some(e) = self.shown(c) {
            c.join(&e, false);
        }
    }
    fn secondary(&self, c: &mut Core, _: usize) -> bool {
        self.shown(c).is_some_and(|e| c.meeting_secondary(&e))
    }
    fn perform(&self, c: &mut Core, s: Shortcut, _: usize) -> bool {
        self.shown(c).is_some_and(|e| c.meeting_shortcut(s, &e, false))
    }
}

pub struct Editor;
impl Screen for Editor {
    fn rows(&self, _: &Core) -> usize {
        0
    }
    fn body(&self, c: &Core) -> Body {
        let Some(e) = &c.calendar.editor else { return Body::List { sections: vec![], empty: "".into() } };
        let choice = |id: &str, title: String, value: String| json!({ "id": id, "kind": "choice", "title": title, "value": value, "icon": null, "open": c.header_is_open(id) });
        // Which one it will be is worth knowing where there are several.
        let note = match c.calendar_for_new_events() {
            Some(to) => tr!("The event will be added to %@.", to.name),
            None => tr!("The event will be added to your default calendar."),
        };
        let fields = json!([
            { "id": "title", "kind": "text", "title": tr!("Title"), "placeholder": tr!("Event title"), "label": tr!("Event title"), "hint": "", "value": e.first },
            choice(START_MENU, tr!("Start"), Draft::offset_label(e.draft.start_offset)),
            choice(DURATION_MENU, tr!("Duration"), Draft::duration_label(e.draft.duration)),
            { "id": "note", "kind": "note", "title": "", "text": note },
        ]);
        let data = json!({ "id": format!("event-{}", e.id), "layout": "rows", "columns": [fields], "insert": null, "error": null, "disabled": e.is_saving });
        Body::Page { page: "form".into(), data }
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Create Event"))
    }
    fn primary_enabled(&self, c: &Core, _: usize) -> bool {
        c.calendar.editor.as_ref().is_some_and(|e| e.draft.is_valid() && !e.is_saving)
    }
    fn has_actions(&self, _: &Core, _: usize) -> bool {
        false
    }
    fn hides_field(&self, _: &Core) -> bool {
        true
    }
    fn acts_without_rows(&self, _: &Core) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, _: usize) {
        c.save_event();
    }
    fn leave(&self, c: &mut Core) -> bool {
        c.cancel_event();
        true
    }
    fn header_menu(&self, c: &Core, id: &str) -> Option<(Menu, usize)> {
        let draft = &c.calendar.editor.as_ref()?.draft;
        let (now, all, label): (i64, &[i64], fn(i64) -> String) = match id {
            START_MENU => (draft.start_offset, &Draft::START_OFFSETS, Draft::offset_label),
            DURATION_MENU => (draft.duration, &Draft::DURATIONS, Draft::duration_label),
            _ => return None,
        };
        let is_start = id == START_MENU;
        let item = |n: i64| {
            MenuItem::new(label(n), "", move |c| {
                if let Some(e) = &mut c.calendar.editor {
                    *(if is_start { &mut e.draft.start_offset } else { &mut e.draft.duration }) = n;
                }
            })
            .checked(n == now)
        };
        let items = all.iter().map(|n| item(*n)).collect();
        Some((Menu { header: None, items }, all.iter().position(|n| *n == now).unwrap_or(0)))
    }
    fn form(&self, c: &mut Core, field: &str, value: &Value) {
        if let Some(e) = c.calendar.editor.as_mut().filter(|_| field == "title") {
            e.draft.title = value.as_str().unwrap_or_default().into();
        }
    }
}
