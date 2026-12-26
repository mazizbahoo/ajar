//! The launcher's row of widgets: what stands in it, how wide, and how the highlight moves through it.

pub mod city;
mod forecast;
mod metrics;
mod player;
mod status;

pub use city::CitySearch;
pub use forecast::{hours, http_date, request, Forecast, Hour, Place, Request};
pub use metrics::{Counters, Cpu, CpuTicks, History, Link, Memory, Metrics, Rates, SECONDS};
pub use player::{refresh, Command, Playback, Player, Session, Snapshot, Track};
pub use status::{Status, StatusIcon};

use crate::calc::Zone;
use crate::launcher::tint::IconTint;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Widget {
    Weather,
    FlightTracker,
    Agenda,
    WorldClocks,
    Notes,
    AiUsage,
    ChatSessions,
    NowPlaying,
    Network,
    Memory,
    Cpu,
    /// A list an extension's command supplies, by the extension and the command.
    Extension(String, String),
}
use Widget::*;

impl Widget {
    pub const BUILT_IN: [Widget; 11] =
        [Weather, FlightTracker, Agenda, WorldClocks, Notes, AiUsage, ChatSessions, NowPlaying, Network, Memory, Cpu];

    pub fn from_raw(raw: &str) -> Option<Self> {
        if let Some(found) = Self::BUILT_IN.iter().find(|w| w.raw() == raw) {
            return Some(found.clone());
        }
        let (extension, command) = raw.strip_prefix("extension-command:")?.split_once('/')?;
        let is_name = |name: &str| {
            name.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
        };
        (is_name(extension) && is_name(command)).then(|| Extension(extension.into(), command.into()))
    }
    pub fn raw(&self) -> String {
        match self {
            Weather => "weather",
            FlightTracker => "flightTracker",
            Agenda => "agenda",
            WorldClocks => "worldClocks",
            Notes => "notes",
            AiUsage => "aiUsage",
            ChatSessions => "chatSessions",
            NowPlaying => "nowPlaying",
            Network => "network",
            Memory => "memory",
            Cpu => "cpu",
            Extension(extension, command) => return format!("extension-command:{extension}/{command}"),
        }
        .into()
    }
    pub fn is_graph(&self) -> bool {
        matches!(self, Network | Memory | Cpu)
    }
    pub fn title(&self) -> String {
        match self {
            Weather => tr!("Weather"),
            FlightTracker => tr!("Flight Tracker"),
            Agenda => tr!("Agenda"),
            WorldClocks => tr!("World Clocks"),
            Notes => tr!("Notes"),
            AiUsage => tr!("AI Usage"),
            ChatSessions => tr!("AI Chat Sessions"),
            NowPlaying => tr!("Now Playing"),
            Network => tr!("Network"),
            Memory => tr!("Memory Usage"),
            Cpu => tr!("CPU Usage"),
            Extension(extension, command) => format!("{extension}/{command}"),
        }
    }
    pub fn symbol(&self) -> &'static str {
        match self {
            Weather => "cloud.sun.fill",
            FlightTracker => "airplane",
            Agenda => "calendar",
            WorldClocks => "globe",
            Notes => "text.page.fill",
            AiUsage => "gauge.with.dots.needle.67percent",
            ChatSessions => "bubble.left.and.bubble.right.fill",
            NowPlaying => "music.note",
            Network => "arrow.up.arrow.down",
            Memory => "memorychip",
            Cpu => "cpu",
            Extension(..) => "list.bullet",
        }
    }
    pub fn tint(&self) -> IconTint {
        match self {
            Weather | WorldClocks => IconTint::Cyan,
            Agenda => IconTint::Red,
            Notes => IconTint::Yellow,
            AiUsage | ChatSessions | Extension(..) => IconTint::Indigo,
            NowPlaying => IconTint::Pink,
            FlightTracker | Network => IconTint::Blue,
            Memory => IconTint::Purple,
            Cpu => IconTint::Mint,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub kind: Widget,
    /// How many of the row's twelve tracks it takes.
    pub span: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    slots: Vec<Slot>,
    pub hidden: bool,
    pub hide_titles: bool,
    pub zones: Vec<String>,
}
impl Default for Layout {
    fn default() -> Self {
        let zones = ["Europe/London", "Asia/Tokyo", "America/New_York"].map(String::from).into();
        Self { slots: vec![], hidden: false, hide_titles: false, zones }
    }
}
impl Layout {
    pub const LIMIT: usize = 4;
    pub const ZONE_LIMIT: usize = 12;

    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }
    pub fn visible(&self) -> &[Slot] {
        if self.hidden {
            &[]
        } else {
            &self.slots
        }
    }
    pub fn has(&self, kind: &Widget) -> bool {
        self.index(kind).is_some()
    }
    /// Without the cards nothing answers for now. They keep their place in what is saved.
    pub fn available(&self, is_there: impl Fn(&Widget) -> bool) -> Self {
        let mut layout = self.clone();
        for slot in self.slots.iter().filter(|s| !is_there(&s.kind)) {
            layout.remove(&slot.kind);
        }
        layout
    }
    pub fn is_valid(&self) -> bool {
        let unique = |n: usize, same: &dyn Fn(usize, usize) -> bool| (0..n).all(|i| (0..i).all(|j| !same(i, j)));
        let (slots, zones) = (&self.slots, &self.zones);
        slots.len() <= Self::LIMIT
            && unique(slots.len(), &|i, j| slots[i].kind == slots[j].kind)
            && slots.iter().all(|s| [3, 4, 6, 8, 9, 12].contains(&s.span))
            && (slots.is_empty() || slots.iter().map(|s| s.span).sum::<usize>() == 12)
            && (1..=Self::ZONE_LIMIT).contains(&zones.len())
            && unique(zones.len(), &|i, j| zones[i] == zones[j])
            && zones.iter().all(|z| Zone::get(z).is_some())
    }
    pub fn index(&self, kind: &Widget) -> Option<usize> {
        self.slots.iter().position(|s| s.kind == *kind)
    }
    pub fn add(&mut self, kind: Widget, replacing: Option<&Widget>) {
        if self.has(&kind) {
            return;
        }
        if let Some(previous) = replacing {
            let Some(i) = self.index(previous) else { return };
            self.slots[i].kind = kind;
        } else {
            if self.slots.len() >= Self::LIMIT {
                return;
            }
            self.slots.push(Slot { kind, span: 12 });
            self.equalize();
        }
        self.hidden = false;
    }
    pub fn remove(&mut self, kind: &Widget) {
        let Some(i) = self.index(kind) else { return };
        self.slots.remove(i);
        self.equalize();
        if self.slots.is_empty() {
            self.hidden = false;
        }
    }
    fn equalize(&mut self) {
        let count = self.slots.len();
        self.slots.iter_mut().for_each(|s| s.span = 12 / count);
    }
    pub fn swap_to(&mut self, kind: &Widget, destination: usize) {
        if let Some(i) = self.index(kind).filter(|_| destination < self.slots.len()) {
            let slot = self.slots.remove(i);
            self.slots.insert(destination, slot);
        }
    }
    /// The widths a card can have beside the others there are.
    pub fn sizes(&self) -> &'static [usize] {
        match self.slots.len() {
            2 => &[3, 4, 6, 8, 9],
            3 => &[3, 4, 6],
            _ => &[],
        }
    }
    pub fn size(&self, kind: &Widget, step: isize) -> Option<usize> {
        let span = self.slots[self.index(kind)?].span;
        let current = self.sizes().iter().position(|s| *s == span)?;
        self.sizes().get(current.checked_add_signed(step)?).copied()
    }
    pub fn resize(&mut self, kind: &Widget, span: usize) {
        let Some(i) = self.index(kind).filter(|i| self.sizes().contains(&span) && self.slots[*i].span != span) else { return };
        if self.slots.len() == 2 {
            self.slots[i].span = span;
            self.slots[1 - i].span = 12 - span;
        } else if span == 4 {
            self.equalize();
        } else {
            let wide = if span == 6 { i } else { (i + 1) % 3 };
            self.slots.iter_mut().enumerate().for_each(|(j, s)| s.span = if j == wide { 6 } else { 3 });
        }
    }
    pub fn adjacent(&self, kind: &Widget, delta: isize) -> Option<&Widget> {
        let last = self.slots.len().checked_sub(1)?;
        let at = self.index(kind).map_or(0, |i| i.saturating_add_signed(delta).min(last));
        Some(&self.slots[at].kind)
    }

    /// As the preferences keep it.
    pub fn to_stored(&self) -> Value {
        json!({ "slots": self.cards("kind"), "hidden": self.hidden, "hideTitles": self.hide_titles, "zones": self.zones })
    }
    pub fn from_stored(value: &Value) -> Option<Self> {
        Self::read(value, "slots", "kind")
    }
    /// As settings.json spells it.
    pub fn to_settings(&self) -> Value {
        json!({ "cards": self.cards("id"), "hidden": self.hidden, "hideTitles": self.hide_titles, "zones": self.zones })
    }
    pub fn from_settings(value: &Value) -> Option<Self> {
        Self::read(value, "cards", "id")
    }
    fn cards(&self, name: &str) -> Vec<Value> {
        self.slots.iter().map(|s| json!({ name: s.kind.raw(), "span": s.span })).collect()
    }
    fn read(value: &Value, cards: &str, name: &str) -> Option<Self> {
        let slot = |card: &Value| {
            let span = card["span"].as_f64().filter(|s| s.fract() == 0.0 && (1.0..=12.0).contains(s))?;
            Some(Slot { kind: Widget::from_raw(card[name].as_str()?)?, span: span as usize })
        };
        let layout = Self {
            slots: value[cards].as_array()?.iter().map(slot).collect::<Option<_>>()?,
            hidden: value["hidden"].as_bool()?,
            hide_titles: value["hideTitles"].as_bool()?,
            zones: value["zones"].as_array()?.iter().map(|z| z.as_str().map(String::from)).collect::<Option<_>>()?,
        };
        layout.is_valid().then_some(layout)
    }
}

/// Where the row, a meeting to join and the results stand, to keep the highlight on what it is on when one comes or goes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Navigation {
    pub slots: Vec<Slot>,
    pub meeting: Option<String>,
    pub popped_to_root: bool,
}
impl Navigation {
    pub fn can_enter(query: &str, has_widgets: bool, bare: bool, repeated: bool, shortcut_selected: bool) -> bool {
        query.is_empty() && has_widgets && bare && !repeated && !shortcut_selected
    }
    pub fn landing(has_widgets: bool, count: usize) -> usize {
        usize::from(has_widgets && count > 1)
    }
    fn first_result(&self) -> usize {
        usize::from(!self.slots.is_empty())
    }
    fn first_entry(&self) -> usize {
        self.first_result() + usize::from(self.meeting.is_some())
    }
    pub fn selection(&self, previous: &Self, at: usize, count: usize) -> usize {
        if previous.popped_to_root {
            return Self::landing(!self.slots.is_empty(), count);
        }
        let Some(last) = count.checked_sub(1) else { return 0 };
        if at < previous.first_result() {
            0
        } else if at < previous.first_entry() {
            self.first_result().min(last)
        } else {
            (self.first_entry() + at - previous.first_entry()).min(last)
        }
    }
    pub fn card(&self, previous: &Self, selected: Option<&Widget>) -> Option<Widget> {
        let selected = selected.or(previous.slots.first().map(|s| &s.kind))?;
        let last = self.slots.len().checked_sub(1)?;
        if self.slots.iter().any(|s| s.kind == *selected) {
            return Some(selected.clone());
        }
        let old = previous.slots.iter().position(|s| s.kind == *selected).unwrap_or(0);
        Some(self.slots[old.min(last)].kind.clone())
    }
}
