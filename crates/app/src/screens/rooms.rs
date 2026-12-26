// Adapted from Rooms (MIT) by Sara Gordić: https://github.com/saragordic/rooms/blob/main/LICENSE
//! Switch Room, where rooms are entered, laid out and named, and the picker for what belongs in one.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, Row, Section};
use crate::window_rooms::{PickerRow, RoomRow};
use crate::Core;
use ajar_core::launcher::{CommandId, Icon};
use ajar_core::palette::Shortcut;
use ajar_core::tr;
use ajar_core::window_management::rooms::{Room, SYMBOL};
use uuid::Uuid;

const CHOOSE: &str = "macwindow.badge.plus";

fn list(rows: Vec<Row>, empty: String) -> Body {
    let sections = if rows.is_empty() { vec![] } else { vec![Section { rows, ..Default::default() }] };
    Body::List { sections, empty: empty.into() }
}

pub struct Browser;

fn room(c: &Core, i: usize) -> Option<Room> {
    match c.room_rows().into_iter().nth(i)? {
        RoomRow::Room(room) => Some(room),
        _ => None,
    }
}
fn subtitle(c: &Core, r: &Room) -> String {
    let mut apps: Vec<&str> = vec![];
    for w in r.windows.iter().filter(|w| !w.app_name.is_empty()) {
        if !apps.contains(&&*w.app_name) {
            apps.push(&w.app_name);
        }
    }
    let current = (c.rooms.current == Some(r.id)).then(|| tr!("Current"));
    let parts = [current, Some(r.summary()), Some(apps.join(", ")).filter(|a| !a.is_empty())];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

impl Screen for Browser {
    fn rows(&self, c: &Core) -> usize {
        c.room_rows().len()
    }
    fn body(&self, c: &Core) -> Body {
        let made = |id: String, title: String, symbol: &str| Row {
            id,
            icon: Some(Icon::plain(symbol)),
            title,
            subtitle: Some(tr!("Pick the open windows that belong in it")),
            style: Some("room"),
            ..Default::default()
        };
        let row = |row: &RoomRow| match row {
            RoomRow::Room(r) => Row {
                id: r.entry_id(),
                icon: Some(Icon::plain(SYMBOL)),
                title: r.name.clone(),
                subtitle: Some(subtitle(c, r)),
                trailing: Some(c.rooms.layout_of(r).title()),
                // Shown on the highlighted row only: there Tab changes the layout.
                caps: vec!["Tab".into()],
                style: Some("room"),
                ..Default::default()
            },
            RoomRow::Edit(r) => made(format!("edit:{}", r.entry_id()), tr!("Choose Windows for “%@”", r.name), CHOOSE),
            RoomRow::Create(name) => {
                made("create-room".into(), tr!("Create Room “%@”", name), CommandId::CreateRoom.symbol())
            }
        };
        list(c.room_rows().iter().map(row).collect(), tr!("Type a name to make your first room"))
    }
    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        Some(match c.room_rows().get(i) {
            Some(RoomRow::Edit(_)) => tr!("Choose Windows"),
            Some(RoomRow::Create(_)) => tr!("Create Room"),
            _ => tr!("Enter Room"),
        })
    }
    fn has_actions(&self, c: &Core, i: usize) -> bool {
        room(c, i).is_some()
    }
    fn activate(&self, c: &mut Core, i: usize) {
        match c.room_rows().into_iter().nth(i) {
            Some(RoomRow::Room(r)) => c.enter_room(r.id),
            Some(RoomRow::Edit(r)) => c.edit_room_windows(r.id),
            Some(RoomRow::Create(name)) => c.create_room(&name),
            None => {}
        }
    }
    /// The screen keeps the key: on a room it changes the layout, anywhere else it does nothing.
    fn tab(&self, c: &mut Core, backwards: bool, i: usize) -> bool {
        if let Some(r) = room(c, i) {
            c.cycle_room_layout(r.id, backwards);
        }
        true
    }
    fn perform(&self, c: &mut Core, shortcut: Shortcut, i: usize) -> bool {
        match shortcut {
            Shortcut::NewItem => {
                let name = c.palette.query().to_owned();
                c.create_room(&name);
                true
            }
            Shortcut::Delete => room(c, i).map(|r| c.delete_room(r.id)).is_some(),
            _ => false,
        }
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let r = room(c, i)?;
        let id = r.id;
        let item = |title: String, symbol: &str, act: fn(&mut Core, Uuid)| MenuItem::new(title, symbol, move |c| act(c, id));
        let items = vec![
            item(tr!("Enter Room"), SYMBOL, Core::enter_room).caps(&["↵"]),
            item(tr!("Next Layout"), "rectangle.3.group", |c, id| c.cycle_room_layout(id, false)).caps(&["Tab"]),
            item(tr!("Remember Arrangement"), "rectangle.dashed.badge.record", Core::remember_room).section(),
            item(tr!("Choose Windows…"), CHOOSE, Core::edit_room_windows),
            item(tr!("Delete Room"), "trash", Core::delete_room).section().key(Shortcut::Delete).destructive(),
        ];
        Some(Menu::new(r.name, items))
    }
}

pub struct Picker;

impl Screen for Picker {
    fn rows(&self, c: &Core) -> usize {
        c.picker_rows().len()
    }
    fn body(&self, c: &Core) -> Body {
        let row = |row: &PickerRow| {
            let place = c.rooms.picked.iter().position(|p| *p == row.pick()).map_or(0, |at| at + 1);
            let (id, app, title, trailing) = match row {
                PickerRow::Window(w) => {
                    let title = if w.title.trim().is_empty() { &w.app_name } else { &w.title };
                    let trailing = if w.is_minimized { tr!("%@ · Minimized", w.app_name) } else { w.app_name.clone() };
                    (format!("window:{}", w.window), &w.app, title, trailing)
                }
                PickerRow::App { app, name } => (format!("app:{app}"), app, name, tr!("App · Opens with the room")),
            };
            Row {
                id,
                icon: Some(c.icon_of_app(app).unwrap_or_else(|| Icon::plain("macwindow"))),
                title: title.clone(),
                trailing: Some(trailing),
                place: Some(place),
                style: Some("pick"),
                ..Default::default()
            }
        };
        let empty = match (c.rooms.is_read(), c.palette.query().is_empty()) {
            (false, _) => tr!("Reading windows…"),
            (true, true) => tr!("No open windows — type an app's name to add it"),
            (true, false) => tr!("No windows or apps found"),
        };
        list(c.picker_rows().iter().map(row).collect(), empty)
    }
    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        let is_in = c.picker_rows().get(i).is_some_and(|r| c.rooms.picked.contains(&r.pick()));
        let name = &c.rooms.picking_name;
        Some(if is_in { tr!("Remove from “%@”", name) } else { tr!("Add to “%@”", name) })
    }
    fn activate(&self, c: &mut Core, i: usize) {
        if let Some(row) = c.picker_rows().get(i) {
            c.toggle_pick(row.pick());
        }
    }
    fn secondary(&self, c: &mut Core, _: usize) -> bool {
        c.save_picked();
        true
    }
    /// It would leave for the launcher and drop everything picked so far.
    fn tab(&self, _: &mut Core, _: bool, _: usize) -> bool {
        true
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let items = vec![
            MenuItem::new(self.primary(c, i)?, "checkmark.circle", move |c| Picker.activate(c, i)).caps(&["↵"]),
            MenuItem::new(tr!("Save Room"), SYMBOL, Core::save_picked).caps(&["Ctrl", "↵"]),
        ];
        Some(Menu::new(c.rooms.picking_name.clone(), items))
    }
}
