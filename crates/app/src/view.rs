//! What the core tells the interface to draw. The interface holds no state of its own beyond this.

use crate::menu::ItemView;
use crate::strip::StripView;
use ajar_core::launcher::Icon;
use ajar_core::palette::{PaletteMode, Presentation, Tokens};
use serde::Serialize;

#[derive(Serialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// The global shortcut's key caps.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub caps: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trailing: Option<String>,
    /// When it was, for the time at its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<f64>,
    /// The digit that launches it while Ctrl is held.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slot: Option<char>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub running: bool,
    /// Set for a row that is not a plain one, such as a calculator card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<serde_json::Value>,
    /// Names another arrangement of the same parts, which the style sheet knows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<&'static str>,
    /// A small dimmed glyph before the shortcut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<&'static str>,
    /// Its place among what was picked, from 1. Nothing picked is 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place: Option<usize>,
    /// Dimmed, right before the title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// A box in place of the icon.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub check: Option<Check>,
    /// Dimmed, after the subtitle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// It can be carried into another app.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub drags: bool,
    /// Set for a meeting: its calendar before the title, and its time at the end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meeting: Option<Meeting>,
}
#[derive(Serialize, Clone, PartialEq, Debug, Default)]
pub struct Meeting {
    pub color: Option<String>,
    pub range: String,
    pub is_live: bool,
    pub pill: Option<String>,
    pub is_imminent: bool,
    /// The longest texts a pill can have, whose room is always kept, so pills stand in one column.
    pub room: [String; 2],
}

#[derive(Serialize, Clone, PartialEq, Debug, Default)]
pub struct Check {
    pub on: bool,
    /// Why it can't be ticked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<String>,
}

/// What stands where rows would be: one line, or more where that explains itself better.
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(untagged)]
pub enum Empty {
    Line(String),
    Told { text: String, detail: String, symbol: &'static str },
}
impl Empty {
    pub fn told(text: String, detail: String, symbol: &'static str) -> Self {
        Self::Told { text, detail, symbol }
    }
}
impl From<String> for Empty {
    fn from(text: String) -> Self {
        Self::Line(text)
    }
}
impl From<&str> for Empty {
    fn from(text: &str) -> Self {
        Self::Line(text.into())
    }
}

#[derive(Serialize, Clone, PartialEq, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    /// The tooltip of the section's gear button, where it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configure: Option<String>,
    pub rows: Vec<Row>,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Body {
    List {
        sections: Vec<Section>,
        empty: Empty,
    },
    Grid {
        sections: Vec<Section>,
        empty: String,
        columns: usize,
    },
    /// A whole page drawn by the component `page` names, from `data`.
    Page {
        page: String,
        data: serde_json::Value,
    },
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Primary {
    pub title: String,
    pub caps: Vec<String>,
    pub enabled: bool,
    pub destructive: bool,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MenuView {
    /// `actions`, `app`, or the header control it hangs from.
    pub anchor: &'static str,
    pub header: Option<String>,
    pub items: Vec<ItemView>,
    pub selection: usize,
    pub placeholder: String,
    pub query: String,
    pub depth: usize,
    /// Moves on each presentation, so a long menu opens scrolled to its row.
    pub token: u64,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Pill {
    /// Names its colour.
    pub tone: &'static str,
    pub glyph: Glyph,
    pub title: String,
    pub detail: Option<String>,
    /// What its button says. Without one there is nothing to press but the cross.
    pub action: Option<String>,
    /// What the cross does, for those who can't see it.
    pub close: String,
}
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Glyph {
    Symbol(&'static str),
    /// A ring closed this far.
    Ring(f64),
    Spinner,
}
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct HeaderButton {
    pub id: &'static str,
    pub title: String,
    pub icon: Option<Icon>,
    pub help: String,
    pub open: bool,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BarCommand {
    pub id: String,
    pub title: String,
    pub symbol: String,
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PaletteView {
    pub rev: u64,
    pub mode: PaletteMode,
    pub symbol: &'static str,
    pub placeholder: String,
    pub query: String,
    pub tokens: Tokens,
    pub visible: bool,
    pub presentation: Presentation,
    pub selection: usize,
    pub rows: usize,
    pub can_go_back: bool,
    pub back_help: String,
    /// A single click only selects, and two activate.
    pub click_selects: bool,
    /// A question stands over the palette, which steps back.
    pub dimmed: bool,
    /// The search field is hidden because the screen's own fields own the keys.
    pub hides_field: bool,
    pub quick_ai_hint: bool,
    /// The fields the highlighted row wants filled.
    pub strip: Option<StripView>,
    pub header: Vec<HeaderButton>,
    pub primary: Option<Primary>,
    pub actions: bool,
    pub menu: Option<MenuView>,
    /// The card that is lit in the row of widgets.
    pub widget: Option<String>,
    pub bar: Vec<BarCommand>,
    pub bar_selection: Option<usize>,
    /// A newer version of this app, and how far it has come.
    pub update: Option<Pill>,
    pub draggable: bool,
    pub body_rev: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<Body>,
    /// What stands beside the list, null when nothing does. Sent only when it changed, like the body:
    /// moving the highlight must not send a long list again.
    pub detail_rev: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<serde_json::Value>,
}

/// What every window needs to look right.
#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    pub dark: bool,
    /// Whether the desktop shows through; false draws the solid background.
    pub translucent: bool,
    pub high_contrast: bool,
    /// The user's accent as a CSS colour, for the edge of the field that has the caret.
    pub accent: Option<String>,
    pub animations: bool,
    pub scale: f64,
    pub language: String,
}
