//! One edit of a window layout, from when its editor opens until it closes.

use super::layouts::{Display, Entry, WindowLayout};
use super::sizes::Position;
use std::ops::RangeInclusive;
use uuid::Uuid;

/// What the editor lets one enter. A layout itself takes any part of a display.
pub const PERCENT: RangeInclusive<i64> = 5..=100;
pub const OFFSET: RangeInclusive<i64> = -4000..=4000;

fn held(n: i64, to: RangeInclusive<i64>) -> f64 {
    n.clamp(*to.start(), *to.end()) as f64
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutDraft {
    /// As it would be saved now, though it may still lack a name.
    pub layout: WindowLayout,
    entry: Option<Uuid>,
    display: Option<String>,
}
impl LayoutDraft {
    pub fn new(layout: Option<WindowLayout>, displays: &[Display]) -> Self {
        let layout = layout.unwrap_or_else(|| WindowLayout::new("", vec![]));
        let first = layout.entries.first();
        let display = first.map(|e| &e.display).or(displays.first()).map(|d| d.uuid.clone());
        Self { entry: first.map(|e| e.id), display, layout }
    }
    pub fn can_save(&self) -> bool {
        !self.layout.name.trim().is_empty() && !self.layout.entries.is_empty()
    }
    pub fn finished(&self) -> WindowLayout {
        WindowLayout { name: self.layout.name.trim().into(), ..self.layout.clone() }
    }
    pub fn selected(&self) -> Option<&Entry> {
        self.layout.entries.iter().find(|e| Some(e.id) == self.entry)
    }
    pub fn selected_display(&self) -> Option<&str> {
        self.display.as_deref()
    }
    pub fn on<'a>(&'a self, display: &'a str) -> impl Iterator<Item = &'a Entry> {
        self.layout.entries.iter().filter(move |e| e.display.uuid == display)
    }
    /// The displays there are, and those an entry names though they are away.
    pub fn tabs(&self, connected: &[Display]) -> Vec<Display> {
        let mut tabs = connected.to_vec();
        for e in &self.layout.entries {
            if !tabs.iter().any(|t| t.uuid == e.display.uuid) {
                tabs.push(e.display.clone());
            }
        }
        tabs
    }

    /// The display and the entry are one selection seen two ways, so they never disagree.
    pub fn select(&mut self, entry: Uuid) {
        if let Some(e) = self.layout.entries.iter().find(|e| e.id == entry) {
            (self.entry, self.display) = (Some(entry), Some(e.display.uuid.clone()));
        }
    }
    pub fn select_display(&mut self, uuid: &str) {
        self.display = Some(uuid.into());
        if self.selected().is_none_or(|e| e.display.uuid != uuid) {
            let first = self.on(uuid).next().map(|e| e.id);
            self.entry = first;
        }
    }

    pub fn add(&mut self, app: &str, on: Display) {
        let entry = Entry::new(app, on);
        let id = entry.id;
        self.layout.entries.push(entry);
        self.select(id);
    }
    pub fn remove_selected(&mut self) {
        let Some(id) = self.entry else { return };
        self.layout.entries.retain(|e| e.id != id);
        self.layout.frontmost.take_if(|f| *f == id);
        let same = self.display.as_deref().and_then(|d| self.on(d).next());
        self.entry = same.or(self.layout.entries.first()).map(|e| e.id);
    }
    pub fn is_front(&self) -> bool {
        self.entry.is_some() && self.layout.frontmost == self.entry
    }
    /// Marking another moves the mark, so a layout never names two.
    pub fn set_front(&mut self, on: bool) {
        if on {
            self.layout.frontmost = self.entry.or(self.layout.frontmost);
        } else if self.is_front() {
            self.layout.frontmost = None;
        }
    }
    pub fn set_argument(&mut self, argument: Option<&str>) {
        self.change(|e| e.argument = argument.filter(|a| !a.is_empty()).map(String::from));
    }
    pub fn set_anchor(&mut self, anchor: Position) {
        self.change(|e| e.anchor = anchor);
    }
    pub fn set_width(&mut self, percent: i64) {
        self.change(|e| e.width = held(percent, PERCENT) / 100.0);
    }
    pub fn set_height(&mut self, percent: i64) {
        self.change(|e| e.height = held(percent, PERCENT) / 100.0);
    }
    pub fn set_x(&mut self, points: i64) {
        self.change(|e| e.offset.x = held(points, OFFSET));
    }
    pub fn set_y(&mut self, points: i64) {
        self.change(|e| e.offset.y = held(points, OFFSET));
    }
    fn change(&mut self, how: impl FnOnce(&mut Entry)) {
        if let Some(e) = self.layout.entries.iter_mut().find(|e| Some(e.id) == self.entry) {
            how(e);
        }
    }
    pub fn percent(part: f64) -> i64 {
        if part.is_finite() { held((part * 100.0).round() as i64, PERCENT) as i64 } else { 100 }
    }
}
