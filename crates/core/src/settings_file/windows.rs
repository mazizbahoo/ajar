//! Window management's lists as the file spells them, each record with its shortcut and alias.

use super::{derived_id, int, text_or_null};
use crate::launcher::WindowCommand;
use crate::window_management::layouts::{Display, Entry, Nudge, WindowLayout};
use crate::window_management::rooms::layout::{Cell, RoomLayout};
use crate::window_management::rooms::{Room, RoomWindow};
use crate::window_management::sizes::{CustomWindowSize, Dimension, Offset, Position, Unit};
use crate::window_management::Rect;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Each command's text, none for `null`. One of the wrong type isn't in it and keeps its own.
pub type CommandTexts = (BTreeMap<WindowCommand, Option<String>>, Vec<String>);

#[derive(Debug, Clone, PartialEq)]
pub struct Decoded<T> {
    pub records: Vec<T>,
    /// By record, none for `null`. One that is missing or of the wrong type isn't in it and keeps its value.
    pub shortcuts: BTreeMap<Uuid, Option<String>>,
    pub aliases: BTreeMap<Uuid, Option<String>>,
    pub problems: Vec<String>,
}
impl<T> Default for Decoded<T> {
    fn default() -> Self {
        Self { records: vec![], shortcuts: BTreeMap::new(), aliases: BTreeMap::new(), problems: vec![] }
    }
}

// ---- Commands

/// All of them, so the file itself says what can be bound.
pub fn command_shortcuts_json(texts: &BTreeMap<WindowCommand, String>) -> Value {
    let one = |c: &WindowCommand| (c.raw().to_owned(), text_or_null(texts.get(c).map(String::as_str)));
    Value::Object(WindowCommand::ALL.iter().map(one).collect::<Map<_, _>>())
}
/// One the list leaves out is unbound, the same as `null`.
pub fn command_shortcuts(value: &Value) -> Option<CommandTexts> {
    command_texts(value, |name| tr!("“%@” needs a shortcut in quotes, or null", name))
}
/// Only those that have one.
pub fn command_aliases_json(texts: &BTreeMap<WindowCommand, String>) -> Value {
    let one = |c: &WindowCommand| Some((c.raw().to_owned(), texts.get(c)?.as_str().into()));
    Value::Object(WindowCommand::ALL.iter().filter_map(one).collect::<Map<_, _>>())
}
pub fn command_aliases(value: &Value) -> Option<CommandTexts> {
    command_texts(value, |name| tr!("“%@” needs an alias in quotes, or null", name))
}
fn command_texts(value: &Value, wrong: impl Fn(&str) -> String) -> Option<CommandTexts> {
    let mut texts: BTreeMap<WindowCommand, Option<String>> = WindowCommand::ALL.iter().map(|c| (*c, None)).collect();
    let mut problems = vec![];
    for (name, value) in value.as_object()? {
        let Some(command) = WindowCommand::from_raw(name) else {
            problems.push(tr!("no command is called “%@”", name));
            continue;
        };
        match value {
            Value::Null => {}
            Value::String(text) => drop(texts.insert(command, Some(text.clone()))),
            _ => {
                texts.remove(&command);
                problems.push(wrong(name));
            }
        }
    }
    Some((texts, problems))
}

// ---- Sizes

pub fn size_json(s: &CustomWindowSize, shortcut: Option<&str>, alias: Option<&str>) -> Value {
    json!({
        "id": s.id, "name": s.name, "width": spelled(s.width), "height": spelled(s.height), "position": s.anchor,
        "offset": { "x": s.offset.x, "y": s.offset.y }, "shortcut": shortcut, "alias": alias,
    })
}
fn spelled(d: Dimension) -> String {
    format!("{}{}", d.value, d.unit.suffix())
}
/// `"60%"` or `"900pt"`. A number alone is points, which is what a person means by one.
fn dimension(value: &Value) -> Option<Dimension> {
    if let Some(points) = value.as_f64() {
        return Some(Dimension::new(points, Unit::Points));
    }
    let text = value.as_str()?.trim().to_lowercase();
    let unit = [Unit::Points, Unit::Percent].into_iter().find(|u| text.ends_with(u.suffix()))?;
    let number: f64 = text.strip_suffix(unit.suffix())?.trim().parse().ok()?;
    number.is_finite().then(|| Dimension::new(number, unit))
}
pub fn sizes(value: &Value) -> Option<Decoded<CustomWindowSize>> {
    let mut all = Decoded::default();
    for (i, item) in value.as_array()?.iter().enumerate() {
        let Some(name) = item["name"].as_str() else {
            all.problems.push(tr!("custom size %@ needs a “name”", (i + 1).to_string()));
            continue;
        };
        let (Some(width), Some(height)) = (dimension(&item["width"]), dimension(&item["height"])) else {
            all.problems.push(tr!("custom size “%@” needs a “width” and “height”, as \"60%\" or \"900pt\"", name));
            continue;
        };
        let label = tr!("custom size “%@”", name);
        let id = all.identity(item, "custom-size", name, &label);
        let (x, y) = all.point(item, &label);
        let anchor = all.position(item, &label);
        let offset = Offset { x: x.round() as i64, y: y.round() as i64 };
        all.records.push(CustomWindowSize { id, name: name.into(), width, height, anchor, offset });
        all.texts(item, id, &label);
    }
    Some(all)
}

// ---- Layouts

pub fn layout_json(l: &WindowLayout, shortcut: Option<&str>, alias: Option<&str>) -> Value {
    let app = |e: &Entry| {
        json!({
            "app": e.app, "open": e.argument, "display": { "id": e.display.uuid, "name": e.display.name },
            "width": e.width, "height": e.height, "position": e.anchor, "offset": { "x": e.offset.x, "y": e.offset.y },
            "frontmost": l.frontmost == Some(e.id),
        })
    };
    json!({
        "id": l.id, "name": l.name, "icon": l.icon_symbol, "usesGap": l.uses_preferred_gap, "shortcut": shortcut,
        "alias": alias, "apps": l.entries.iter().map(app).collect::<Vec<_>>(),
    })
}
pub fn layouts(value: &Value) -> Option<Decoded<WindowLayout>> {
    let mut all = Decoded::default();
    for (i, item) in value.as_array()?.iter().enumerate() {
        let Some(name) = item["name"].as_str() else {
            all.problems.push(tr!("layout %@ needs a “name”", (i + 1).to_string()));
            continue;
        };
        let label = tr!("layout “%@”", name);
        let id = all.identity(item, "layout", name, &label);
        let mut l = WindowLayout::new(name, vec![]);
        for (n, app) in item["apps"].as_array().into_iter().flatten().enumerate() {
            let (Some(identity), Some(display)) = (app["app"].as_str(), app["display"]["id"].as_str()) else {
                all.problems.push(tr!("%@: app %@ needs an “app” and a “display.id”", label, (n + 1).to_string()));
                continue;
            };
            let named = app["display"]["name"].as_str().map_or_else(|| tr!("Display"), str::to_owned);
            let (x, y) = all.point(app, &label);
            let e = Entry {
                // Not in the file, and made so that reading it twice gives the same layout.
                id: derived_id(&format!("{}:{}", id.to_string().to_uppercase(), l.entries.len())),
                argument: app["open"].as_str().map(str::to_owned),
                width: app["width"].as_f64().unwrap_or(1.0),
                height: app["height"].as_f64().unwrap_or(1.0),
                anchor: all.position(app, &label),
                offset: Nudge { x, y },
                ..Entry::new(identity, Display { uuid: display.into(), name: named })
            };
            if l.frontmost.is_none() && app["frontmost"] == true {
                l.frontmost = Some(e.id);
            }
            l.entries.push(e);
        }
        l.id = id;
        l.icon_symbol = item["icon"].as_str().map(str::to_owned);
        l.uses_preferred_gap = item["usesGap"].as_bool().unwrap_or(true);
        all.records.push(l);
        all.texts(item, id, &label);
    }
    Some(all)
}

// ---- Rooms

/// Without what being entered has taught it: when that was, and the numbers of its windows.
pub fn room_json(r: &Room, shortcut: Option<&str>, alias: Option<&str>) -> Value {
    let window = |w: &RoomWindow| {
        json!({
            "app": w.app, "appName": w.app_name, "title": w.title,
            "frame": { "x": w.unit.x, "y": w.unit.y, "width": w.unit.width, "height": w.unit.height },
            "cell": w.cell,
        })
    };
    json!({
        "id": r.id, "name": r.name, "layout": r.layout, "layoutsByDisplay": r.layouts_by_display, "shortcut": shortcut,
        "alias": alias, "windows": r.windows.iter().map(window).collect::<Vec<_>>(),
    })
}
fn frame(value: &Value) -> Option<Rect> {
    let side = |name: &str| value[name].as_f64();
    Some(Rect::new(side("x")?, side("y")?, side("width")?, side("height")?))
}
fn cell(value: &Value) -> Option<Cell> {
    let part = |name: &str| int(&value[name]);
    Some(Cell::new(part("column")?, part("columns")?, part("row")?, part("rows")?))
}
fn arrangement(value: &Value) -> Option<RoomLayout> {
    serde_json::from_value(value.clone()).ok()
}
pub fn rooms(value: &Value) -> Option<Decoded<Room>> {
    let mut all = Decoded::default();
    for (i, item) in value.as_array()?.iter().enumerate() {
        let Some(name) = item["name"].as_str() else {
            all.problems.push(tr!("room %@ needs a “name”", (i + 1).to_string()));
            continue;
        };
        let label = tr!("room “%@”", name);
        let id = all.identity(item, "room", name, &label);
        let mut r = Room::new(name, vec![]);
        r.id = id;
        for (n, w) in item["windows"].as_array().into_iter().flatten().enumerate() {
            let Some(app) = w["app"].as_str() else {
                all.problems.push(tr!("%@: window %@ needs an “app”", label, (n + 1).to_string()));
                continue;
            };
            r.windows.push(RoomWindow {
                app_name: w["appName"].as_str().unwrap_or(app).into(),
                title: w["title"].as_str().unwrap_or_default().into(),
                unit: frame(&w["frame"]).unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0)),
                cell: cell(&w["cell"]),
                ..RoomWindow::new(app)
            });
        }
        if let Some(spelled) = item["layout"].as_str() {
            match arrangement(&item["layout"]) {
                Some(kind) => r.layout = kind,
                None => all.problems.push(tr!("%@: no layout is called “%@”", label, spelled)),
            }
        }
        for (display, kind) in item["layoutsByDisplay"].as_object().into_iter().flatten() {
            if let Some(kind) = arrangement(kind) {
                r.layouts_by_display.insert(display.to_lowercase(), kind);
            }
        }
        all.records.push(r);
        all.texts(item, id, &label);
    }
    Some(all)
}

// ---- What the records have in common

impl<T> Decoded<T> {
    /// Its own id, or the one its name always gives when it was written without.
    fn identity(&mut self, item: &Value, kind: &str, name: &str, label: &str) -> Uuid {
        let derived = || derived_id(&format!("{kind}:{}", name.to_lowercase()));
        let Some(spelled) = item.get("id") else { return derived() };
        spelled.as_str().and_then(|s| Uuid::parse_str(s).ok()).unwrap_or_else(|| {
            self.problems.push(tr!("%@: “id” isn't a UUID, so one was derived from the name", label));
            derived()
        })
    }
    fn position(&mut self, item: &Value, label: &str) -> Position {
        let Some(spelled) = item["position"].as_str() else { return Position::Center };
        serde_json::from_value(item["position"].clone()).unwrap_or_else(|_| {
            self.problems.push(tr!("%@: no position is called “%@”", label, spelled));
            Position::Center
        })
    }
    fn point(&mut self, item: &Value, label: &str) -> (f64, f64) {
        let Some(offset) = item.get("offset") else { return (0.0, 0.0) };
        if let (Some(x), Some(y)) = (offset["x"].as_f64(), offset["y"].as_f64()) {
            return (x, y);
        }
        self.problems.push(tr!("%@: “offset” needs numbers for “x” and “y”", label));
        (0.0, 0.0)
    }
    fn texts(&mut self, item: &Value, id: Uuid, label: &str) {
        for (field, into) in [("shortcut", &mut self.shortcuts), ("alias", &mut self.aliases)] {
            match item.get(field) {
                None => {}
                Some(Value::Null) => drop(into.insert(id, None)),
                Some(Value::String(text)) => drop(into.insert(id, Some(text.clone()))),
                Some(_) => self.problems.push(tr!("%@: “%@” needs quotes, or null", label, field)),
            }
        }
    }
}
