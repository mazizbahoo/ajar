//! Window sizes of the user's own.

use super::placement::{canvas, gap_on, screen_of, Align, Anchor, Placement, Screen};
use super::Rect;
use crate::settings::Defaults;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use std::collections::HashSet;
use uuid::Uuid;

pub const ENTRY_PREFIX: &str = "window-size:";
pub const SYMBOL: &str = "macwindow.and.cursorarrow";
const KEY: &str = "customWindowSizes";

/// One of nine places in a box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Position { TopLeft, Top, TopRight, Left, Center, Right, BottomLeft, Bottom, BottomRight }
impl Position {
    pub const ALL: [Self; 9] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Left,
        Self::Center,
        Self::Right,
        Self::BottomLeft,
        Self::Bottom,
        Self::BottomRight,
    ];
    pub fn anchor(self) -> Anchor {
        const LINE: [Align; 3] = [Align::Min, Align::Center, Align::Max];
        Anchor::new(LINE[self as usize % 3], LINE[self as usize / 3])
    }
    pub fn of(anchor: Anchor) -> Self {
        Self::ALL[anchor.vertical as usize * 3 + anchor.horizontal as usize]
    }
    pub fn title(self) -> String {
        match self {
            Self::TopLeft => tr!("Top Left"),
            Self::Top => tr!("Top"),
            Self::TopRight => tr!("Top Right"),
            Self::Left => tr!("Left"),
            Self::Center => tr!("Center"),
            Self::Right => tr!("Right"),
            Self::BottomLeft => tr!("Bottom Left"),
            Self::Bottom => tr!("Bottom"),
            Self::BottomRight => tr!("Bottom Right"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit { Points, Percent }
impl Unit {
    fn most(self) -> f64 {
        if self == Self::Points { 16_000.0 } else { 100.0 }
    }
    pub fn suffix(self) -> &'static str {
        if self == Self::Points { "pt" } else { "%" }
    }
    /// What someone typed. Only percentages take decimals, with a point or a comma.
    pub fn parse(self, text: &str) -> Option<f64> {
        if self == Self::Points {
            return text.parse::<i64>().ok().map(|n| n as f64);
        }
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        let (whole, part) = digits.split_once(['.', ',']).unwrap_or((digits, ""));
        let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        let fits = !whole.is_empty() && plain(whole) && plain(part);
        text.replace(',', ".").parse().ok().filter(|_| fits)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Dimension {
    pub value: f64,
    pub unit: Unit,
}
impl Dimension {
    pub fn new(value: f64, unit: Unit) -> Self {
        let value = value.max(1.0).min(unit.most());
        Self { value: if unit == Unit::Points { value.round() } else { value }, unit }
    }
    pub fn label(self) -> String {
        if self.unit == Unit::Points { format!("{} pt", self.value) } else { format!("{}%", self.value) }
    }
    /// What it comes to in a box: at least a point and at most all of it.
    pub fn length(self, room: f64, scale: f64) -> f64 {
        let asked = if self.unit == Unit::Points { self.value * scale } else { room * self.value / 100.0 };
        room.min(asked.max(1.0))
    }
    /// `room` in points.
    pub fn converted(self, unit: Unit, room: f64) -> Self {
        if unit == self.unit || room <= 0.0 {
            return Self::new(self.value, unit);
        }
        Self::new(
            match unit {
                Unit::Points => self.value * room / 100.0,
                Unit::Percent => (self.value / room * 100.0 * 10_000.0).round() / 10_000.0,
            },
            unit,
        )
    }
}

/// In points, on top of the position; down is positive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Offset {
    pub x: i64,
    pub y: i64,
}
impl Offset {
    pub fn new(x: i64, y: i64) -> Self {
        Self { x: x.clamp(-4000, 4000), y: y.clamp(-4000, 4000) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomWindowSize {
    #[serde(serialize_with = "upper")]
    pub id: Uuid,
    pub name: String,
    pub width: Dimension,
    pub height: Dimension,
    pub anchor: Position,
    /// Absent from sizes kept before there were offsets.
    #[serde(default, deserialize_with = "or_none")]
    pub offset: Offset,
}
fn upper<S: serde::Serializer>(id: &Uuid, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(&id.to_string().to_uppercase())
}
fn or_none<'de, D: Deserializer<'de>>(d: D) -> Result<Offset, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}
impl CustomWindowSize {
    pub fn new(name: &str) -> Self {
        let most = Dimension::new(60.0, Unit::Percent);
        Self { id: Uuid::new_v4(), name: name.into(), width: most, height: most, anchor: Position::Center, offset: Offset::default() }
    }
    pub fn entry_id(&self) -> String {
        format!("{ENTRY_PREFIX}{}", self.id)
    }
    pub fn id_of(entry_id: &str) -> Option<Uuid> {
        entry_id.strip_prefix(ENTRY_PREFIX).and_then(|id| Uuid::parse_str(id).ok())
    }
    pub fn summary(&self) -> String {
        let base = format!("{} × {} · {}", self.width.label(), self.height.label(), self.anchor.title());
        if self.offset == Offset::default() {
            return base;
        }
        tr!("%@ · Offset %@, %@ pt", base, self.offset.x.to_string(), self.offset.y.to_string())
    }
    /// Trimmed and brought into range rather than refused, so an import keeps it.
    fn cleaned(&self) -> Self {
        Self {
            id: self.id,
            name: self.name.trim().into(),
            width: Dimension::new(self.width.value, self.width.unit),
            height: Dimension::new(self.height.value, self.height.unit),
            anchor: self.anchor,
            offset: Offset::new(self.offset.x, self.offset.y),
        }
    }
    /// None when the display has no room at all.
    pub fn frame(&self, screen: &Screen, gap: f64) -> Option<Rect> {
        let room = canvas(&screen.visible, gap_on(gap, screen));
        if room.is_empty() {
            return None;
        }
        let (width, height) = (self.width.length(room.width, screen.scale), self.height.length(room.height, screen.scale));
        let mut frame = self.anchor.anchor().place(width, height, &room);
        frame.x += self.offset.x as f64 * screen.scale;
        frame.y += self.offset.y as f64 * screen.scale;
        Some(frame.clamped(&room).rounded())
    }
    /// On the display the window is on already.
    pub fn placement(&self, window: &Rect, screens: &[Screen], gap: f64) -> Option<Placement> {
        let host = screen_of(window, screens)?;
        let frame = self.frame(host, gap)?;
        Some(Placement { frame, screen: host.id, anchor: self.anchor.anchor(), resizes: true, tile: None })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeError { EmptyName, DuplicateName, InvalidCharacter }
impl SizeError {
    pub fn message(self) -> String {
        match self {
            Self::EmptyName => tr!("Enter a name for the size."),
            Self::DuplicateName => tr!("A custom size with this name already exists."),
            Self::InvalidCharacter => tr!("Names cannot contain null characters."),
        }
    }
}

/// Kept by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SizeStore {
    all: Vec<CustomWindowSize>,
}
impl SizeStore {
    pub fn load(d: &mut Defaults) -> Self {
        let stored: Vec<CustomWindowSize> = d.raw(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let store = Self { all: sanitized(&stored) };
        if store.all != stored {
            store.persist(d);
        }
        store
    }
    pub fn all(&self) -> &[CustomWindowSize] {
        &self.all
    }
    pub fn get(&self, id: Uuid) -> Option<&CustomWindowSize> {
        self.all.iter().find(|s| s.id == id)
    }
    /// Adds it, or changes the one with its id.
    pub fn save(&mut self, d: &mut Defaults, draft: &CustomWindowSize) -> Result<CustomWindowSize, SizeError> {
        let value = validated(draft, &self.all)?;
        let others = self.all.iter().filter(|s| s.id != value.id).cloned();
        self.commit(d, others.chain([value.clone()]).collect());
        Ok(value)
    }
    pub fn remove(&mut self, d: &mut Defaults, id: Uuid) -> Option<CustomWindowSize> {
        let gone = self.get(id).cloned()?;
        self.commit(d, self.all.iter().filter(|s| s.id != id).cloned().collect());
        Some(gone)
    }
    /// The whole set at once, as a backup brings it. Says how many are left.
    pub fn replace(&mut self, d: &mut Defaults, all: &[CustomWindowSize]) -> usize {
        self.commit(d, sanitized(all));
        self.all.len()
    }
    fn commit(&mut self, d: &mut Defaults, mut all: Vec<CustomWindowSize>) {
        sort(&mut all);
        if all != self.all {
            self.all = all;
            self.persist(d);
        }
    }
    fn persist(&self, d: &mut Defaults) {
        d.set_raw(KEY, json!(self.all));
    }
}
fn sort(all: &mut [CustomWindowSize]) {
    all.sort_by_cached_key(|s| (s.name.to_lowercase(), s.id));
}
fn validated(draft: &CustomWindowSize, existing: &[CustomWindowSize]) -> Result<CustomWindowSize, SizeError> {
    let value = draft.cleaned();
    let name = value.name.to_lowercase();
    if name.is_empty() {
        return Err(SizeError::EmptyName);
    }
    if name.contains('\0') {
        return Err(SizeError::InvalidCharacter);
    }
    if existing.iter().any(|s| s.id != value.id && s.name.to_lowercase() == name) {
        return Err(SizeError::DuplicateName);
    }
    Ok(value)
}
fn sanitized(all: &[CustomWindowSize]) -> Vec<CustomWindowSize> {
    let mut ids = HashSet::new();
    let mut out: Vec<CustomWindowSize> = vec![];
    for s in all {
        if let Ok(s) = validated(s, &out) {
            if ids.insert(s.id) {
                out.push(s);
            }
        }
    }
    sort(&mut out);
    out
}
