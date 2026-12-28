//! The editors that open over a Settings page: a custom window size and a window layout. The draft is kept here; the
//! window draws it and says what was typed or chosen.

use crate::Core;
use ajar_core::custom_commands::raycast;
use ajar_core::launcher::entry::Icon;
use ajar_core::quicklinks::destination::Destination;
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_core::window_management::draft::{LayoutDraft, OFFSET, PERCENT};
use ajar_core::window_management::layouts::{self, Display, LiveDisplay, WindowLayout};
use ajar_core::window_management::sizes::{CustomWindowSize, Dimension, Offset, Position, Unit};
use ajar_platform::Choose;
use serde_json::{json, Value};

/// The symbols a layout can carry.
const SYMBOLS: [&str; 24] = [
    "rectangle.3.group", "square.grid.2x2", "rectangle.split.2x1", "rectangle.split.3x1", "rectangle.split.1x2", "sidebar.left",
    "macwindow", "display", "display.2", "laptopcomputer", "desktopcomputer", "briefcase", "hammer",
    "chevron.left.forwardslash.chevron.right", "paintbrush", "calendar", "video", "chart.bar", "terminal", "globe", "envelope",
    "message", "music.note", "book",
];

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Draft {
    Size(CustomWindowSize),
    Layout { draft: LayoutDraft, is_capture: bool },
}
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    /// Tells one opening from the next, so nothing typed in the last one stays.
    id: u64,
    pub(crate) draft: Draft,
    is_new: bool,
    displays: Vec<LiveDisplay>,
    error: Option<String>,
}
fn names(displays: &[LiveDisplay]) -> Vec<Display> {
    displays.iter().map(|d| d.display.clone()).collect()
}
/// A typed number, held to its range once it is finished. Until then one outside it changes nothing.
fn typed<T: PartialOrd + Copy>(n: Option<T>, least: T, most: T, is_finished: bool) -> Option<T> {
    let n = n?;
    match (n < least, n > most) {
        (false, false) => Some(n),
        (low, _) => is_finished.then_some(if low { least } else { most }),
    }
}

impl Core {
    pub fn edit_window_size(&mut self, size: Option<CustomWindowSize>) {
        let is_new = size.is_none();
        self.open_editor(is_new, move |_| Draft::Size(size.unwrap_or_else(|| CustomWindowSize::new(""))));
    }
    pub fn edit_window_layout(&mut self, layout: Option<WindowLayout>) {
        self.open_layout_editor(layout, false);
    }
    pub(crate) fn open_layout_editor(&mut self, layout: Option<WindowLayout>, is_capture: bool) {
        let is_new = layout.is_none();
        self.open_editor(is_new, move |displays| Draft::Layout { draft: LayoutDraft::new(layout, &names(displays)), is_capture });
    }
    fn open_editor(&mut self, is_new: bool, draft: impl FnOnce(&[LiveDisplay]) -> Draft + Send + 'static) {
        self.open_settings(Some("window-management"));
        self.background(|p| p.displays(), move |c, displays| {
            c.ids += 1;
            c.settings.editor = Some(Editor { id: c.ids, draft: draft(&displays), is_new, displays, error: None });
        });
    }
    /// The layout being edited, and whether it was taken from the desktop.
    pub fn edited_layout(&self) -> Option<(WindowLayout, bool)> {
        match &self.settings.editor.as_ref()?.draft {
            Draft::Layout { draft, is_capture } => Some((draft.finished(), *is_capture)),
            Draft::Size(_) => None,
        }
    }
    /// A display can be unplugged while its windows are being laid out.
    pub(super) fn look_for_displays(&mut self) {
        if self.settings.editor.is_some() {
            self.background(|p| p.displays(), |c, displays| {
                if let Some(e) = &mut c.settings.editor {
                    e.displays = displays;
                }
            });
        }
    }

    pub(super) fn editor_view(&self) -> Value {
        let Some(e) = &self.settings.editor else { return self.panel().0 };
        let mut view = match &e.draft {
            Draft::Size(size) => size_view(size, e.is_new),
            Draft::Layout { draft, is_capture } => self.layout_view(e, draft, *is_capture),
        };
        view["id"] = e.id.into();
        view["error"] = json!(e.error);
        view["words"] = json!({
            "cancel": tr!("Cancel"), "save": tr!("Save"), "name": tr!("Name"), "size": tr!("Size"), "offset": tr!("Offset"),
            "position": tr!("Position"), "width": tr!("Width"), "height": tr!("Height"), "w": tr!("W"), "h": tr!("H"),
            "x": tr!("Horizontal offset"), "y": tr!("Vertical offset"),
        });
        view
    }
    /// An app's name and icon by what identifies it, though it may be gone.
    fn presented(&self, app: &str) -> (String, Icon) {
        self.app_named(app).unwrap_or_else(|| (super::features::short_name(app), Icon::plain("app.dashed")))
    }
    fn layout_view(&self, e: &Editor, draft: &LayoutDraft, is_capture: bool) -> Value {
        let layout = &draft.layout;
        let tabs = draft.tabs(&names(&e.displays));
        let live = e.displays.iter().find(|d| Some(&*d.display.uuid) == draft.selected_display());
        let caption = match (live, tabs.iter().find(|t| Some(&*t.uuid) == draft.selected_display())) {
            (_, None) => tr!("No display selected"),
            (None, Some(tab)) => tr!("%@ · not connected", tab.name),
            (Some(d), Some(tab)) => {
                let points = |n: f64| (n / d.screen.scale) as i64;
                format!("{} · {} × {}", tab.name, points(d.screen.frame.width), points(d.screen.frame.height))
            }
        };
        let gap = if layout.uses_preferred_gap { self.defaults.int(Key::WindowGap) as f64 } else { 0.0 };
        let selected = draft.selected().map(|s| s.id);
        let canvas = live.map(|d| {
            let room = &d.screen.visible;
            let windows = draft.on(&d.display.uuid).filter_map(|entry| {
                let f = layouts::resolve(entry, &d.screen, gap)?;
                Some(json!({
                    "id": entry.id, "icon": self.presented(&entry.app).1, "selected": Some(entry.id) == selected,
                    "x": (f.x - room.x) / room.width, "y": (f.y - room.y) / room.height, "w": f.width / room.width, "h": f.height / room.height,
                }))
            });
            let windows: Vec<Value> = windows.collect();
            let label = tr!("Preview of %@, %@ windows", d.display.name, windows.len().to_string());
            json!({ "ratio": room.width / room.height, "windows": windows, "label": label })
        });
        let entries = tabs.iter().flat_map(|t| {
            draft.on(&t.uuid).map(|entry| {
                let (title, icon) = self.presented(&entry.app);
                json!({ "value": entry.id, "title": title, "icon": icon, "section": t.name })
            })
        });
        let entry = draft.selected().map(|s| {
            let (name, icon) = self.presented(&s.app);
            let argument = s.argument.as_deref();
            let shown = argument.and_then(|a| Destination::detect(a, &self.cx.platform.home_folder()));
            json!({
                "id": s.id, "name": name, "icon": icon, "front": draft.is_front(), "position": s.anchor, "argument": argument,
                "shown": shown.map(|d| json!({ "symbol": d.symbol(), "text": d.text() })),
                "width": LayoutDraft::percent(s.width).to_string(), "height": LayoutDraft::percent(s.height).to_string(),
                "x": s.offset.x.round().to_string(), "y": s.offset.y.round().to_string(),
            })
        });
        let title = match (is_capture, e.is_new) {
            (true, _) => tr!("Capture Window Layout"),
            (_, true) => tr!("New Window Layout"),
            _ => tr!("Edit Window Layout"),
        };
        let links: Vec<Value> = self.all_quicklinks().iter().map(|q| json!({ "title": q.name, "link": q.link })).collect();
        let (display, can_save) = (draft.selected_display(), draft.can_save());
        json!({
            "kind": "layout", "title": title, "name": layout.name, "symbol": layout.symbol(), "ownSymbol": layout.icon_symbol,
            "symbols": SYMBOLS, "gap": layout.uses_preferred_gap, "tabs": tabs, "display": display, "caption": caption,
            "canvas": canvas, "entries": entries.collect::<Vec<_>>(), "entry": entry, "links": links, "canSave": can_save,
            "positions": positions(),
            "more": {
                "prompt": tr!("Office"), "icon": tr!("Choose an icon"), "automatic": tr!("Automatic"), "gap": tr!("Use preferred gap"),
                "gapDetail": tr!("Inset every window by the gap set above, as the tiling commands do."), "layout": tr!("Layout"),
                "add": tr!("Add an app to this layout"), "search": tr!("Search apps…"), "none": tr!("No app yet"), "editing": tr!("Entry being edited"),
                "remove": tr!("Remove This Entry"), "argument": tr!("Argument"), "noArgument": tr!("None"), "file": tr!("Choose File…"),
                "folder": tr!("Choose Folder…"), "url": tr!("Enter URL…"), "links": tr!("Quicklinks"), "front": tr!("Bring to front"),
                "frontDetail": tr!("Focus this window once the layout finishes. Only one window per layout."),
                "display": tr!("Display"), "away": tr!("This display isn't connected."), "awayLabel": tr!("Preview, display not connected"),
            },
        })
    }

    /// Something was typed or chosen. Answers with how a number is written, once it is finished.
    pub(super) fn edit(&mut self, args: &Value) -> Option<Value> {
        let (what, value) = (args["what"].as_str()?, &args["value"]);
        if self.settings.editor.is_none() {
            return self.edit_extension_panel(what).or_else(|| self.edit_ai_panel(what)).or_else(|| self.edit_calendar_panel(what));
        }
        match what {
            "save" => {
                self.save_editor();
                return Some(Value::Null);
            }
            "cancel" => {
                self.settings.editor = None;
                return Some(Value::Null);
            }
            "file" | "folder" => {
                self.choose_argument(what == "folder");
                return Some(Value::Null);
            }
            _ => {}
        }
        let e = self.settings.editor.as_mut()?;
        let text = value.as_str().unwrap_or_default();
        let is_finished = args["finished"] == true;
        match &mut e.draft {
            Draft::Size(size) => edit_size(size, what, text, is_finished, &e.displays),
            Draft::Layout { draft, .. } => edit_layout(draft, what, value, is_finished, &names(&e.displays)),
        }
    }
    /// A file or a folder for the entry's app to open.
    fn choose_argument(&mut self, is_folder: bool) {
        let how = if is_folder { Choose::folder(String::new(), String::new()) } else { Choose::any() };
        let id = self.settings.editor.as_ref().map(|e| e.id);
        self.background(
            move |p| p.choose_file(&how).map(|path| raycast::short(&path, &p.home_folder())),
            move |c, path| {
                let editor = c.settings.editor.as_mut().filter(|e| Some(e.id) == id);
                if let (Some(path), Some(Draft::Layout { draft, .. })) = (path, editor.map(|e| &mut e.draft)) {
                    draft.set_argument(Some(&path));
                }
            },
        );
    }
    fn save_editor(&mut self) {
        let Some(e) = self.settings.editor.clone() else { return };
        let error = match &e.draft {
            Draft::Size(size) if size.name.trim().is_empty() => return,
            Draft::Size(size) => self.save_window_size(size).err().map(|e| e.message()),
            Draft::Layout { draft, .. } if !draft.can_save() => return,
            Draft::Layout { draft, .. } => {
                let layout = draft.finished();
                let saved = match self.windows.layouts.get(layout.id) {
                    Some(_) => self.update_window_layout(&layout),
                    None => self.add_window_layout(&layout).map(drop),
                };
                saved.err().map(|e| e.message())
            }
        };
        match (error, &mut self.settings.editor) {
            (Some(error), Some(e)) => e.error = Some(error),
            _ => self.settings.editor = None,
        }
    }
}

fn positions() -> Vec<Value> {
    Position::ALL.map(|p| json!({ "value": p, "title": p.title() })).to_vec()
}
fn position(value: &str) -> Option<Position> {
    serde_json::from_value(value.into()).ok()
}
fn size_view(s: &CustomWindowSize, is_new: bool) -> Value {
    let units = [Unit::Points, Unit::Percent].map(|u| json!({ "value": u, "title": u.suffix() }));
    let side = |d: Dimension| json!({ "text": d.value.to_string(), "unit": d.unit });
    json!({
        "kind": "size", "title": if is_new { tr!("New Custom Size") } else { tr!("Edit Custom Size") },
        "subtitle": tr!("Resizes the window you were last in, on the display it is already on."), "prompt": tr!("Wide Center"),
        "name": s.name, "width": side(s.width), "height": side(s.height), "x": s.offset.x.to_string(), "y": s.offset.y.to_string(),
        "position": s.anchor, "positions": positions(), "canSave": !s.name.trim().is_empty(),
        "units": units,
        "unit": tr!("%@ unit", tr!("Width")), "unitHeight": tr!("%@ unit", tr!("Height")),
    })
}
fn edit_size(size: &mut CustomWindowSize, what: &str, text: &str, is_finished: bool, displays: &[LiveDisplay]) -> Option<Value> {
    match what {
        "name" => size.name = text.into(),
        "position" => size.anchor = position(text)?,
        "width" | "height" => {
            let side = if what == "width" { &mut size.width } else { &mut size.height };
            let most = if side.unit == Unit::Points { 16_000.0 } else { 100.0 };
            if let Some(n) = typed(side.unit.parse(text.trim()), 1.0, most, is_finished) {
                *side = Dimension::new(n, side.unit);
            }
            return Some(side.value.to_string().into());
        }
        "widthUnit" | "heightUnit" => {
            let unit = serde_json::from_value(text.into()).ok()?;
            // What it comes to on the first display; a run measures the window's own.
            let room = displays.first().map(|d| (&d.screen.visible, d.screen.scale));
            let room = room.map_or((0.0, 0.0), |(v, scale)| (v.width / scale, v.height / scale));
            if what == "widthUnit" {
                size.width = size.width.converted(unit, room.0);
            } else {
                size.height = size.height.converted(unit, room.1);
            }
        }
        "x" | "y" => {
            if let Some(n) = typed(text.trim().parse().ok(), *OFFSET.start(), *OFFSET.end(), is_finished) {
                size.offset = if what == "x" { Offset::new(n, size.offset.y) } else { Offset::new(size.offset.x, n) };
            }
            return Some(if what == "x" { size.offset.x } else { size.offset.y }.to_string().into());
        }
        _ => return None,
    }
    Some(Value::Null)
}
fn edit_layout(d: &mut LayoutDraft, what: &str, value: &Value, is_finished: bool, connected: &[Display]) -> Option<Value> {
    let text = value.as_str().unwrap_or_default();
    match what {
        "name" => d.layout.name = text.into(),
        "symbol" => d.layout.icon_symbol = value.as_str().map(String::from),
        "gap" => d.layout.uses_preferred_gap = value.as_bool()?,
        "display" => d.select_display(text),
        "entry" => d.select(text.parse().ok()?),
        "add" => {
            let tabs = d.tabs(connected);
            let on = tabs.iter().find(|t| Some(&*t.uuid) == d.selected_display()).or(connected.first())?;
            d.add(text, on.clone());
        }
        "remove" => d.remove_selected(),
        "argument" => d.set_argument(value.as_str()),
        "front" => d.set_front(value.as_bool()?),
        "position" => d.set_anchor(position(text)?),
        "width" | "height" | "x" | "y" => {
            let range = if matches!(what, "width" | "height") { PERCENT } else { OFFSET };
            if let Some(n) = typed(text.trim().parse().ok(), *range.start(), *range.end(), is_finished) {
                match what {
                    "width" => d.set_width(n),
                    "height" => d.set_height(n),
                    "x" => d.set_x(n),
                    _ => d.set_y(n),
                }
            }
            let e = d.selected()?;
            let now = match what {
                "width" => LayoutDraft::percent(e.width),
                "height" => LayoutDraft::percent(e.height),
                "x" => e.offset.x.round() as i64,
                _ => e.offset.y.round() as i64,
            };
            return Some(now.to_string().into());
        }
        _ => return None,
    }
    Some(Value::Null)
}
