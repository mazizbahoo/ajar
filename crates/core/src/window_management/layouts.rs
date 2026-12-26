//! Saved arrangements: these apps, this large, there, on these displays.

use super::placement::{canvas, gap_on, Align, Screen};
use super::sizes::Position;
use super::Rect;
use crate::settings::Defaults;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

pub const ENTRY_PREFIX: &str = "window-layout:";
pub const SYMBOL: &str = "rectangle.3.group";
const KEY: &str = "windowLayouts";
/// Wider than any display, so a real nudge is never cut and an absurd one is.
pub const OFFSET_LIMIT: f64 = 10_000.0;

/// A display, known by something that outlives a restart and being plugged in again.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Display {
    pub uuid: String,
    /// As it was called then, so one that is away can still be named.
    #[serde(default = "unnamed")]
    pub name: String,
}
fn unnamed() -> String {
    tr!("Display")
}
/// One that is connected, and where it stands now.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveDisplay {
    pub display: Display,
    pub screen: Screen,
}

/// In points.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Nudge {
    pub x: f64,
    pub y: f64,
}

/// One app on one display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    /// As `AppInfo::identity` spells it.
    #[serde(rename = "bundleID")]
    pub app: String,
    /// A file, folder, address or deeplink it opens. None merely starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argument: Option<String>,
    pub display: Display,
    #[serde(rename = "widthFraction", default = "whole")]
    pub width: f64,
    #[serde(rename = "heightFraction", default = "whole")]
    pub height: f64,
    #[serde(default = "middle")]
    pub anchor: Position,
    #[serde(default)]
    pub offset: Nudge,
}
fn whole() -> f64 {
    1.0
}
fn middle() -> Position {
    Position::Center
}
impl Entry {
    pub fn new(app: &str, display: Display) -> Self {
        Self {
            id: Uuid::new_v4(),
            app: app.into(),
            argument: None,
            display,
            width: 1.0,
            height: 1.0,
            anchor: Position::Center,
            offset: Nudge::default(),
        }
    }
    /// As a window stands now. Without the gap, so a later change of it moves no captured window.
    pub fn captured(app: &str, on: &LiveDisplay, frame: &Rect) -> Self {
        let c = describe(frame, &on.screen, 0.0);
        Self { width: c.width, height: c.height, anchor: c.anchor, offset: c.offset, ..Self::new(app, on.display.clone()) }
    }
    /// Brought into range rather than refused: a bad import loses a nudge, never the layout.
    fn cleaned(&self) -> Option<Self> {
        let limit = |v: f64| if v.is_finite() { v.clamp(-OFFSET_LIMIT, OFFSET_LIMIT) } else { 0.0 };
        let argument = self.argument.as_deref().map(str::trim).filter(|a| !a.is_empty() && !a.contains('\0'));
        let e = Self {
            id: self.id,
            app: self.app.trim().into(),
            argument: argument.map(str::to_owned),
            display: Display { uuid: self.display.uuid.trim().into(), name: self.display.name.clone() },
            width: fraction(self.width),
            height: fraction(self.height),
            anchor: self.anchor,
            offset: Nudge { x: limit(self.offset.x), y: limit(self.offset.y) },
        };
        (!e.app.is_empty() && !e.display.uuid.is_empty()).then_some(e)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowLayout {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_symbol: Option<String>,
    /// Keeps the gap set for window commands.
    #[serde(default = "yes")]
    pub uses_preferred_gap: bool,
    #[serde(default)]
    pub entries: Vec<Entry>,
    /// Whose window is in front at the end. An id and not a mark on the entry, so there is only one.
    #[serde(rename = "frontmostEntryID", default, skip_serializing_if = "Option::is_none")]
    pub frontmost: Option<Uuid>,
}
fn yes() -> bool {
    true
}
impl WindowLayout {
    pub fn new(name: &str, entries: Vec<Entry>) -> Self {
        Self { id: Uuid::new_v4(), name: name.into(), icon_symbol: None, uses_preferred_gap: true, entries, frontmost: None }
    }
    pub fn symbol(&self) -> &str {
        self.icon_symbol.as_deref().unwrap_or(SYMBOL)
    }
    pub fn entry_id(&self) -> String {
        format!("{ENTRY_PREFIX}{}", self.id)
    }
    pub fn id_of(entry_id: &str) -> Option<Uuid> {
        entry_id.strip_prefix(ENTRY_PREFIX).and_then(|id| Uuid::parse_str(id).ok())
    }
    pub fn summary(&self) -> String {
        let windows = counted!(self.entries.len(), "%@ window", "%@ windows");
        match self.entries.iter().map(|e| &e.display.uuid).collect::<HashSet<_>>().len() {
            0 | 1 => windows,
            n => format!("{windows} · {}", counted!(n, "%@ display", "%@ displays")),
        }
    }
    fn cleaned(&self) -> Self {
        let entries: Vec<Entry> = self.entries.iter().filter_map(Entry::cleaned).collect();
        Self {
            id: self.id,
            name: self.name.trim().into(),
            icon_symbol: self.icon_symbol.as_deref().map(|s| s.trim().to_owned()),
            uses_preferred_gap: self.uses_preferred_gap,
            frontmost: self.frontmost.filter(|f| entries.iter().any(|e| e.id == *f)),
            entries,
        }
    }
}

// ---- From an entry to a frame and back

fn fraction(v: f64) -> f64 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 1.0 }
}
/// What an entry's fractions are parts of.
pub fn area(screen: &Screen, gap: f64) -> Rect {
    canvas(&screen.visible, gap_on(gap, screen))
}
/// None when the display has no room at all.
pub fn resolve(e: &Entry, screen: &Screen, gap: f64) -> Option<Rect> {
    let area = area(screen, gap);
    if area.is_empty() {
        return None;
    }
    let length = |part: f64, room: f64| (room * fraction(part)).max(1.0).min(room);
    let mut frame = e.anchor.anchor().place(length(e.width, area.width), length(e.height, area.height), &area);
    // Before it is held on the display: the nudge is what was meant, the edge only a safeguard.
    let nudge = |v: f64| if v.is_finite() { v * screen.scale } else { 0.0 };
    frame.x += nudge(e.offset.x);
    frame.y += nudge(e.offset.y);
    Some(frame.clamped(&area).rounded())
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Description {
    pub width: f64,
    pub height: f64,
    pub anchor: Position,
    pub offset: Nudge,
}
/// The way back: resolving what this says of a whole-pixel frame gives that frame again.
pub fn describe(frame: &Rect, screen: &Screen, gap: f64) -> Description {
    let area = area(screen, gap);
    if area.is_empty() {
        return Description { width: 1.0, height: 1.0, anchor: Position::Center, offset: Nudge::default() };
    }
    let (w, h) = (frame.width.min(area.width), frame.height.min(area.height));
    let anchor = Position::of(super::placement::Anchor::new(
        nearest_edge(frame.x, area.x, area.width - w),
        nearest_edge(frame.y, area.y, area.height - h),
    ));
    let at = anchor.anchor().place(w, h, &area);
    // Kept exact: rounding half a pixel here would shift a centred window by a whole one.
    let offset = Nudge { x: (frame.x - at.x) / screen.scale, y: (frame.y - at.y) / screen.scale };
    Description { width: w / area.width, height: h / area.height, anchor, offset }
}
/// The middle first, so a tie leaves the window centred.
fn nearest_edge(at: f64, start: f64, free: f64) -> Align {
    let mut best = (Align::Center, start + free / 2.0);
    for other in [(Align::Min, start), (Align::Max, start + free)] {
        if (at - other.1).abs() < (at - best.1).abs() {
            best = other;
        }
    }
    best.0
}

// ---- What running one will do

/// A window that is there already.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub window: isize,
    pub app: String,
    pub frame: Rect,
    /// Only makes the order certain.
    pub title: String,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Skip {
    DisplayAway(String),
    NoRoom,
    /// An earlier entry has this app and argument already: there is no window left to give.
    Duplicate,
    /// Its windows can't be read or moved.
    Unavailable,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    Existing(isize),
    /// Opened, and then the window that appears.
    Launch,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub entry: Uuid,
    pub app: String,
    pub argument: Option<String>,
    pub source: Source,
    pub frame: Rect,
    pub screen: i64,
    pub anchor: Position,
    /// What a window that refuses to shrink is held in.
    pub area: Rect,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
    /// In the layout's order, so two windows of one app always land the same way.
    pub steps: Vec<Step>,
    pub skipped: Vec<(Uuid, Skip)>,
    /// Only when it is among the steps.
    pub frontmost: Option<Uuid>,
}
impl Plan {
    /// Everything is decided here, before the first window is touched.
    pub fn new(layout: &WindowLayout, displays: &[LiveDisplay], windows: &[Found], gap: f64, unavailable: &HashSet<String>) -> Self {
        let gap = if layout.uses_preferred_gap { gap } else { 0.0 };
        let mut free: Vec<&Found> = windows.iter().collect();
        // As one reads, so the order they were found in changes nothing.
        free.sort_by(|a, b| {
            let place = a.frame.y.total_cmp(&b.frame.y).then(a.frame.x.total_cmp(&b.frame.x));
            place.then_with(|| a.title.cmp(&b.title)).then(a.window.cmp(&b.window))
        });
        let mut opened = HashSet::new();
        let mut plan = Self::default();
        for e in &layout.entries {
            match step(e, displays, &mut free, &mut opened, gap, unavailable) {
                Ok(step) => plan.steps.push(step),
                Err(skip) => plan.skipped.push((e.id, skip)),
            }
        }
        plan.frontmost = layout.frontmost.filter(|f| plan.steps.iter().any(|s| s.entry == *f));
        plan
    }
    pub fn opens(&self) -> impl Iterator<Item = &Step> {
        self.steps.iter().filter(|s| s.source == Source::Launch)
    }
}
fn step(
    e: &Entry, displays: &[LiveDisplay], free: &mut Vec<&Found>, opened: &mut HashSet<(String, Option<String>)>, gap: f64,
    unavailable: &HashSet<String>,
) -> Result<Step, Skip> {
    if unavailable.contains(&e.app) {
        return Err(Skip::Unavailable);
    }
    let live = displays.iter().find(|d| d.display.uuid.eq_ignore_ascii_case(&e.display.uuid));
    let screen = &live.ok_or_else(|| Skip::DisplayAway(e.display.name.clone()))?.screen;
    let frame = resolve(e, screen, gap).ok_or(Skip::NoRoom)?;
    let source = match nearest(&frame, e, free) {
        // The nearest one, so a desktop that is right already stays as it is.
        Some(i) => Source::Existing(free.remove(i).window),
        None if opened.insert((e.app.clone(), e.argument.clone())) => Source::Launch,
        None => return Err(Skip::Duplicate),
    };
    Ok(Step {
        entry: e.id,
        app: e.app.clone(),
        argument: e.argument.clone(),
        source,
        frame,
        screen: screen.id,
        anchor: e.anchor,
        area: area(screen, gap),
    })
}
/// An entry with an argument always opens: that is how one gets a second window out of most apps.
fn nearest(frame: &Rect, e: &Entry, free: &[&Found]) -> Option<usize> {
    if e.argument.is_some() {
        return None;
    }
    let far = |f: &Rect| (f.mid_x() - frame.mid_x()).abs() + (f.mid_y() - frame.mid_y()).abs();
    let mine = free.iter().enumerate().filter(|(_, w)| w.app == e.app);
    mine.min_by(|a, b| far(&a.1.frame).total_cmp(&far(&b.1.frame))).map(|(i, _)| i)
}
/// The second half of what is said after a run.
pub fn skipped_summary(skipped: &[(Uuid, Skip)]) -> Option<String> {
    if skipped.is_empty() {
        return None;
    }
    let away: Vec<&String> =
        skipped.iter().filter_map(|s| if let Skip::DisplayAway(name) = &s.1 { Some(name) } else { None }).collect();
    let displays = away.iter().collect::<HashSet<_>>().len();
    Some(if displays == skipped.len() {
        counted!(displays, "%@ display not connected", "%@ displays not connected")
    } else {
        counted!(skipped.len(), "%@ entry skipped", "%@ entries skipped")
    })
}

// ---- The library

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError { EmptyName, DuplicateName, NoEntries, InvalidCharacter }
impl LayoutError {
    pub fn message(self) -> String {
        match self {
            Self::EmptyName => tr!("Enter a name for the layout."),
            Self::DuplicateName => tr!("A window layout with this name already exists."),
            Self::NoEntries => tr!("Add at least one app to the layout."),
            Self::InvalidCharacter => tr!("Names cannot contain null characters."),
        }
    }
}

/// Kept by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutStore {
    all: Vec<WindowLayout>,
}
impl LayoutStore {
    pub fn load(d: &mut Defaults) -> Self {
        let stored: Vec<WindowLayout> = d.raw(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let store = Self { all: sanitized(&stored) };
        if store.all != stored {
            store.persist(d);
        }
        store
    }
    pub fn all(&self) -> &[WindowLayout] {
        &self.all
    }
    pub fn get(&self, id: Uuid) -> Option<&WindowLayout> {
        self.all.iter().find(|l| l.id == id)
    }
    pub fn add(&mut self, d: &mut Defaults, draft: &WindowLayout) -> Result<WindowLayout, LayoutError> {
        let value = validated(draft, &self.all)?;
        let others = self.all.iter().filter(|l| l.id != value.id).cloned();
        self.commit(d, others.chain([value.clone()]).collect());
        Ok(value)
    }
    /// One that has been deleted meanwhile stays so.
    pub fn update(&mut self, d: &mut Defaults, draft: &WindowLayout) -> Result<(), LayoutError> {
        if self.get(draft.id).is_some() {
            self.add(d, draft)?;
        }
        Ok(())
    }
    /// New ids throughout, so the copy never has the original's shortcut.
    pub fn duplicate(&mut self, d: &mut Defaults, id: Uuid) -> Result<Option<WindowLayout>, LayoutError> {
        let Some(original) = self.get(id).cloned() else { return Ok(None) };
        let ids: BTreeMap<Uuid, Uuid> = original.entries.iter().map(|e| (e.id, Uuid::new_v4())).collect();
        let copy = WindowLayout {
            id: Uuid::new_v4(),
            name: self.free_name(&tr!("%@ Copy", original.name)),
            entries: original.entries.iter().map(|e| Entry { id: ids[&e.id], ..e.clone() }).collect(),
            frontmost: original.frontmost.and_then(|f| ids.get(&f).copied()),
            ..original
        };
        self.add(d, &copy).map(Some)
    }
    /// The name itself, or with a number behind it when it is taken.
    pub fn free_name(&self, base: &str) -> String {
        let taken = |name: &str| self.all.iter().any(|l| l.name.to_lowercase() == name.to_lowercase());
        let numbered = (2..).map(|n| format!("{base} {n}"));
        std::iter::once(base.to_owned()).chain(numbered).find(|n| !taken(n)).unwrap()
    }
    pub fn remove(&mut self, d: &mut Defaults, id: Uuid) -> Option<WindowLayout> {
        let gone = self.get(id).cloned()?;
        self.commit(d, self.all.iter().filter(|l| l.id != id).cloned().collect());
        Some(gone)
    }
    /// The whole library at once, as a backup brings it. Says how many are left.
    pub fn replace(&mut self, d: &mut Defaults, all: &[WindowLayout]) -> usize {
        self.commit(d, sanitized(all));
        self.all.len()
    }
    fn commit(&mut self, d: &mut Defaults, mut all: Vec<WindowLayout>) {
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
fn sort(all: &mut [WindowLayout]) {
    all.sort_by_cached_key(|l| (l.name.to_lowercase(), l.id));
}
fn validated(draft: &WindowLayout, existing: &[WindowLayout]) -> Result<WindowLayout, LayoutError> {
    let value = draft.cleaned();
    let name = value.name.to_lowercase();
    if name.is_empty() {
        return Err(LayoutError::EmptyName);
    }
    if name.contains('\0') {
        return Err(LayoutError::InvalidCharacter);
    }
    if value.entries.is_empty() {
        return Err(LayoutError::NoEntries);
    }
    if existing.iter().any(|l| l.id != value.id && l.name.to_lowercase() == name) {
        return Err(LayoutError::DuplicateName);
    }
    Ok(value)
}
fn sanitized(all: &[WindowLayout]) -> Vec<WindowLayout> {
    let mut out: Vec<WindowLayout> = vec![];
    for l in all {
        if let Some(l) = validated(l, &out).ok().filter(|l| !out.iter().any(|o| o.id == l.id)) {
            out.push(l);
        }
    }
    sort(&mut out);
    out
}
