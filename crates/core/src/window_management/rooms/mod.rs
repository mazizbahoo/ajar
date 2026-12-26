// Adapted from Rooms (MIT) by Sara Gordić: https://github.com/saragordic/rooms/blob/main/LICENSE
//! A project one walks into: its windows, in order, and how they are laid out.

pub mod layout;
pub mod plan;

use super::Rect;
use crate::settings::Defaults;
use layout::{Cell, RoomLayout, Size};
use plan::Minimums;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use uuid::Uuid;

pub const ENTRY_PREFIX: &str = "window-room:";
pub const SYMBOL: &str = "door.left.hand.open";
const KEY: &str = "windowRooms";
const MINIMUMS: &str = "roomMinimumWindowSizes";

/// One window of a room, and what finds it again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomWindow {
    #[serde(rename = "bundleID")]
    pub app: String,
    #[serde(default)]
    pub app_name: String,
    /// Finds it once its number is gone, after its app was started again.
    #[serde(default)]
    pub title: String,
    /// Good only for as long as the window is open.
    #[serde(rename = "windowID", default, skip_serializing_if = "Option::is_none")]
    pub window: Option<isize>,
    /// Where it is in As Arranged, in parts of the display.
    #[serde(rename = "unitFrame", default = "whole")]
    pub unit: Rect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<Cell>,
}
const WHOLE: Rect = Rect::new(0.0, 0.0, 1.0, 1.0);
fn whole() -> Rect {
    WHOLE
}
impl RoomWindow {
    pub fn new(app: &str) -> Self {
        Self { app: app.into(), app_name: app.into(), title: String::new(), window: None, unit: WHOLE, cell: None }
    }
    /// To four places, which reads well and still comes to the same pixel.
    pub fn unit_of(frame: &Rect, visible: &Rect) -> Rect {
        if visible.is_empty() {
            return WHOLE;
        }
        let part = |v: f64| (v * 10_000.0).round() / 10_000.0;
        Rect::new(
            part((frame.x - visible.x) / visible.width),
            part((frame.y - visible.y) / visible.height),
            part(frame.width / visible.width),
            part(frame.height / visible.height),
        )
    }
    pub fn frame(&self, visible: &Rect) -> Rect {
        let (u, v) = (&self.unit, visible);
        Rect::new(v.x + u.x * v.width, v.y + u.y * v.height, u.width * v.width, u.height * v.height).rounded()
    }
    /// Dropped without an app. A frame or a cell that can't be is set back rather than trusted.
    fn cleaned(&self) -> Option<Self> {
        let app = self.app.trim();
        let (u, name) = (&self.unit, if self.app_name.is_empty() { app } else { &self.app_name });
        let is_sound = [u.x, u.y, u.width, u.height].iter().all(|v| v.is_finite()) && !u.is_empty();
        (!app.is_empty()).then(|| Self {
            app: app.into(),
            app_name: name.into(),
            unit: if is_sound { *u } else { WHOLE },
            cell: self.cell.filter(Cell::is_valid),
            ..self.clone()
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Room {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub name: String,
    /// The first is the main window: it gets the largest spot and is in front in the end.
    #[serde(default)]
    pub windows: Vec<RoomWindow>,
    #[serde(default, deserialize_with = "known")]
    pub layout: RoomLayout,
    /// One chosen on a display, by its lowercased id. `layout` is for all others.
    #[serde(default, deserialize_with = "known_ones")]
    pub layouts_by_display: BTreeMap<String, RoomLayout>,
    /// Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_entered_at: Option<f64>,
}
/// One from a later version becomes Auto, rather than cost the room.
fn known<'de, D: Deserializer<'de>>(d: D) -> Result<RoomLayout, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
}
fn known_ones<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<String, RoomLayout>, D::Error> {
    let all = BTreeMap::<String, Value>::deserialize(d).unwrap_or_default();
    Ok(all.into_iter().filter_map(|(k, v)| Some((k, serde_json::from_value(v).ok()?))).collect())
}
impl Room {
    pub fn new(name: &str, windows: Vec<RoomWindow>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            windows,
            layout: RoomLayout::Auto,
            layouts_by_display: BTreeMap::new(),
            last_entered_at: None,
        }
    }
    pub fn layout_on(&self, display: Option<&str>) -> RoomLayout {
        display.and_then(|d| self.layouts_by_display.get(&d.to_lowercase())).copied().unwrap_or(self.layout)
    }
    /// This room as it was written elsewhere, with what entering `learned` has taught us here.
    pub fn keeping_runtime(mut self, learned: &Room) -> Self {
        self.last_entered_at = learned.last_entered_at;
        // A number goes back only to a window of the same app, so an edit can't mix them up.
        for (w, was) in self.windows.iter_mut().zip(&learned.windows).filter(|(w, was)| w.app == was.app) {
            w.window = was.window;
        }
        self
    }
    pub fn summary(&self) -> String {
        counted!(self.windows.len(), "%@ window", "%@ windows")
    }
    pub fn entry_id(&self) -> String {
        format!("{ENTRY_PREFIX}{}", self.id)
    }
    pub fn id_of(entry_id: &str) -> Option<Uuid> {
        entry_id.strip_prefix(ENTRY_PREFIX).and_then(|id| Uuid::parse_str(id).ok())
    }
    fn by_name(&self, other: &Room) -> Ordering {
        self.name.to_lowercase().cmp(&other.name.to_lowercase()).then(self.id.cmp(&other.id))
    }
    /// The last one entered first, so the room one has just left is a row away.
    pub fn by_entry(&self, other: &Room) -> Ordering {
        let at = |r: &Room| r.last_entered_at.unwrap_or(f64::NEG_INFINITY);
        at(other).total_cmp(&at(self)).then_with(|| self.by_name(other))
    }
    /// The room to go back to from `current`.
    pub fn previous(current: Option<Uuid>, rooms: &[Room]) -> Option<&Room> {
        let entered = rooms.iter().filter(|r| Some(r.id) != current && r.last_entered_at.is_some());
        entered.min_by(|a, b| a.by_entry(b))
    }
    fn cleaned(&self) -> Self {
        Self { name: self.name.trim().into(), windows: self.windows.iter().filter_map(RoomWindow::cleaned).collect(), ..self.clone() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomError { EmptyName, DuplicateName, NoWindows, InvalidCharacter }
impl RoomError {
    pub fn message(self) -> String {
        match self {
            Self::EmptyName => tr!("Enter a name for the room."),
            Self::DuplicateName => tr!("A room with this name already exists."),
            Self::NoWindows => tr!("Choose at least one window for the room."),
            Self::InvalidCharacter => tr!("Names cannot contain null characters."),
        }
    }
}

/// Kept by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RoomStore {
    all: Vec<Room>,
}
impl RoomStore {
    pub fn load(d: &mut Defaults) -> Self {
        // One by one, so a bad record never costs the library.
        let one = |v: &Value| serde_json::from_value(v.clone()).ok();
        let stored: Vec<Room> = d.raw(KEY).and_then(Value::as_array).map(|all| all.iter().filter_map(one).collect()).unwrap_or_default();
        let store = Self { all: sanitized(&stored) };
        if store.all != stored {
            store.persist(d);
        }
        store
    }
    pub fn all(&self) -> &[Room] {
        &self.all
    }
    pub fn get(&self, id: Uuid) -> Option<&Room> {
        self.all.iter().find(|r| r.id == id)
    }
    pub fn named(&self, name: &str) -> Option<&Room> {
        self.all.iter().find(|r| r.name.to_lowercase() == name.trim().to_lowercase())
    }
    /// The windows other rooms hold, so that a room lacking one takes a free one first.
    pub fn claimed(&self, except: Option<Uuid>) -> HashSet<isize> {
        self.all.iter().filter(|r| Some(r.id) != except).flat_map(|r| &r.windows).filter_map(|w| w.window).collect()
    }
    pub fn add(&mut self, d: &mut Defaults, draft: &Room) -> Result<Room, RoomError> {
        let value = validated(draft, &self.all)?;
        let others = self.all.iter().filter(|r| r.id != value.id).cloned();
        self.commit(d, others.chain([value.clone()]).collect());
        Ok(value)
    }
    /// One that has been deleted meanwhile stays so.
    pub fn update(&mut self, d: &mut Defaults, draft: &Room) -> Result<(), RoomError> {
        if self.get(draft.id).is_some() {
            self.add(d, draft)?;
        }
        Ok(())
    }
    pub fn remove(&mut self, d: &mut Defaults, id: Uuid) -> Option<Room> {
        let gone = self.get(id).cloned()?;
        self.commit(d, self.all.iter().filter(|r| r.id != id).cloned().collect());
        Some(gone)
    }
    /// The whole library at once, as a backup brings it. Says how many are left.
    pub fn replace(&mut self, d: &mut Defaults, all: &[Room]) -> usize {
        self.commit(d, sanitized(all));
        self.all.len()
    }
    pub fn set_layout(&mut self, d: &mut Defaults, id: Uuid, display: &str, kind: RoomLayout) {
        self.modify(d, id, |r| {
            r.layouts_by_display.insert(display.to_lowercase(), kind);
        });
    }
    pub fn mark_entered(&mut self, d: &mut Defaults, id: Uuid, at: f64) {
        self.modify(d, id, |r| r.last_entered_at = Some(at));
    }
    fn modify(&mut self, d: &mut Defaults, id: Uuid, change: impl Fn(&mut Room)) {
        let mut all = self.all.clone();
        all.iter_mut().filter(|r| r.id == id).for_each(change);
        self.commit(d, all);
    }
    fn commit(&mut self, d: &mut Defaults, mut all: Vec<Room>) {
        all.sort_by(Room::by_name);
        if all != self.all {
            self.all = all;
            self.persist(d);
        }
    }
    fn persist(&self, d: &mut Defaults) {
        d.set_raw(KEY, json!(self.all));
    }
}
fn validated(draft: &Room, existing: &[Room]) -> Result<Room, RoomError> {
    let value = draft.cleaned();
    let name = value.name.to_lowercase();
    if name.is_empty() {
        return Err(RoomError::EmptyName);
    }
    if name.contains('\0') {
        return Err(RoomError::InvalidCharacter);
    }
    if value.windows.is_empty() {
        return Err(RoomError::NoWindows);
    }
    if existing.iter().any(|r| r.id != value.id && r.name.to_lowercase() == name) {
        return Err(RoomError::DuplicateName);
    }
    Ok(value)
}
fn sanitized(all: &[Room]) -> Vec<Room> {
    let mut out: Vec<Room> = vec![];
    for r in all {
        if let Some(r) = validated(r, &out).ok().filter(|r| !out.iter().any(|o| o.id == r.id)) {
            out.push(r);
        }
    }
    out.sort_by(Room::by_name);
    out
}

/// The least size each app has insisted on, in points, learned by trying.
pub fn minimums(d: &Defaults) -> Minimums {
    d.raw(MINIMUMS).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}
/// True when this is more than was known. Only then is it worth laying the room out again.
pub fn learn_minimum(d: &mut Defaults, app: &str, size: Size) -> bool {
    let mut all = minimums(d);
    let is_more = raise_minimum(&mut all, app, size);
    if is_more {
        d.set_raw(MINIMUMS, json!(all));
    }
    is_more
}
/// The same on a copy, for a room that is being laid out right now.
pub fn raise_minimum(all: &mut Minimums, app: &str, size: Size) -> bool {
    let known = all.get(app).copied().unwrap_or_default();
    let raised = (known.0.max(size.0), known.1.max(size.1));
    let is_more = size.0.is_finite() && size.1.is_finite() && raised != known;
    if is_more {
        all.insert(app.into(), raised);
    }
    is_more
}

/// A window that was put away for a room.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Parked {
    #[serde(rename = "windowID")]
    pub window: isize,
    #[serde(rename = "bundleID")]
    pub app: String,
    pub title: String,
}
/// Which windows we have put away, on disk before each goes, so that none is left behind.
#[derive(Debug)]
pub struct Ledger {
    file: PathBuf,
    all: BTreeMap<isize, Parked>,
}
impl Ledger {
    /// One that can't be read is moved aside, for nothing else knows about its windows.
    pub fn open(file: PathBuf) -> Self {
        let mut all = BTreeMap::new();
        if let Ok(text) = std::fs::read(&file) {
            match serde_json::from_slice::<Vec<Parked>>(&text) {
                Ok(list) => all = list.into_iter().map(|p| (p.window, p)).collect(),
                Err(_) => {
                    let name = file.file_stem().unwrap_or_default().to_string_lossy();
                    let _ = std::fs::rename(&file, file.with_file_name(format!("{name}.unreadable-{}.json", Uuid::new_v4())));
                }
            }
        }
        Self { file, all }
    }
    pub fn all(&self) -> impl Iterator<Item = &Parked> {
        self.all.values()
    }
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
    /// False when it is not on disk. Then the window has to stay where it is.
    pub fn record(&mut self, parked: Parked) -> bool {
        self.all.entry(parked.window).or_insert(parked);
        self.save()
    }
    pub fn keep(&mut self, only: impl Fn(&Parked) -> bool) {
        let before = self.all.len();
        self.all.retain(|_, p| only(p));
        if self.all.len() != before {
            self.save();
        }
    }
    fn save(&self) -> bool {
        let list: Vec<&Parked> = self.all.values().collect();
        let new = self.file.with_extension("new");
        std::fs::write(&new, json!(list).to_string()).and_then(|()| std::fs::rename(&new, &self.file)).is_ok()
    }
}
