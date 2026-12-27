//! The screen of a running extension command: its rows, what Enter and Ctrl K offer, and the page the interface draws.

use super::Screen;
use crate::extensions::session::Session;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, HeaderButton};
use crate::Core;
use ajar_core::extensions::screen::{Action, Panel, ScreenKind};
use ajar_core::launcher::Icon;
use ajar_core::palette::{PaletteMode, Shortcut};
use ajar_core::tr;
use serde_json::{json, Value};

/// The dropdown in the search bar, and the menu of a form's field.
const FILTER: &str = "ext-filter";
pub const FIELD_MENU: &str = "ext-field";

pub struct Command;

fn picture(v: &Value) -> Option<Icon> {
    v.is_object().then(|| Icon::Drawn { picture: v.clone() })
}
fn first(s: &Session, i: usize) -> Option<&Action> {
    s.panel(i)?.actions().next()
}
fn run(node: u64) -> impl Fn(&mut Core) + Send + Sync {
    move |c| c.run_extension_action(node)
}
fn items(panel: &Panel, is_form: bool, is_top: bool) -> Vec<MenuItem> {
    let mut all: Vec<MenuItem> = vec![];
    let mut n = 0;
    for (title, actions) in &panel.sections {
        for (at, a) in actions.iter().enumerate() {
            let node = a.key;
            // The first two have Enter's keys, whatever else they have.
            let caps: Vec<String> = match (n, &a.keys) {
                _ if a.submenu.is_some() => vec![],
                (0, _) if is_top && is_form => vec!["Ctrl".into(), "↵".into()],
                (0, _) if is_top => vec!["↵".into()],
                (1, _) if is_top && !is_form => vec!["Ctrl".into(), "↵".into()],
                (_, Some(keys)) => keys.caps(),
                _ => vec![],
            };
            n += 1;
            let mut item = match a.hears_opening {
                true => MenuItem::new(&*a.title, "", move |c| {
                    if let Some(s) = c.front() {
                        s.event(node, "onOpen", json!([]));
                    }
                }),
                false => MenuItem::new(&*a.title, "", run(node)),
            };
            item = item.icon(picture(&a.icon));
            item.caps = caps;
            item.destructive = a.is_destructive;
            if at == 0 {
                item.starts_section = !all.is_empty();
                item.section_title = title.clone();
            }
            if let Some(menu) = &a.submenu {
                let mut inside = items(menu, false, false);
                if inside.is_empty() {
                    let word = if a.is_loading { tr!("Loading…") } else { tr!("No Results") };
                    inside.push(MenuItem::new(word, "", |_| {}).enabled(false));
                }
                item = item.submenu(Menu::new(&*a.title, inside));
            }
            all.push(item);
        }
    }
    all
}
/// What can be chosen in a dropdown, with the row that is chosen.
fn choices<'a>(sections: &'a Value, now: &Value, choose: impl Fn(&'a Value) -> MenuItem) -> (Vec<MenuItem>, usize) {
    let (mut all, mut light) = (vec![], 0);
    for section in sections.as_array().into_iter().flatten() {
        for (at, o) in section["items"].as_array().into_iter().flatten().enumerate() {
            let is_now = o["value"] == *now;
            if is_now {
                light = all.len();
            }
            let mut item = choose(o).icon(picture(&o["icon"])).checked(is_now);
            if at == 0 {
                item.starts_section = !all.is_empty();
                item.section_title = section["title"].as_str().filter(|t| !t.is_empty()).map(str::to_owned);
            }
            all.push(item);
        }
    }
    (all, light)
}
fn word(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

impl Screen for Command {
    fn rows(&self, c: &Core) -> usize {
        c.shown_extension().map_or(0, Session::rows)
    }
    fn body(&self, c: &Core) -> Body {
        let mut data = c.shown_extension().map_or_else(|| json!({ "kind": "blank", "loading": false, "screen": 0 }), |s| s.body.clone());
        data["words"] = json!({
            "loading": tr!("Loading…"), "none": tr!("No Results"), "failed": tr!("This command failed"),
            "information": tr!("Information"), "choose": tr!("Choose…"), "chooseFile": tr!("Choose File…"), "chooseFolder": tr!("Choose Folder…"),
            "remove": tr!("Remove"), "clear": tr!("Clear"), "copy": tr!("Copy"),
        });
        Body::Page { page: "extension".into(), data }
    }
    fn detail(&self, c: &Core, i: usize) -> Option<Value> {
        let s = c.shown_extension()?;
        let shows = s.screen.kind == ScreenKind::List && s.screen.told["showsDetail"] == true;
        let item = s.item(i).filter(|_| shows)?;
        Some(json!({ "kind": "extension", "id": item.key, "detail": item.detail }))
    }
    fn hides_field(&self, c: &Core) -> bool {
        c.shown_extension().is_some_and(|s| s.screen.kind == ScreenKind::Form)
    }
    fn acts_without_rows(&self, c: &Core) -> bool {
        c.shown_extension().is_some_and(|s| s.failure.is_some() || s.rows() == 0 && s.panel(0).is_some())
    }
    fn placeholder(&self, c: &Core) -> String {
        let told = c.shown_extension().and_then(|s| {
            let words = word(&s.screen.told["search"]["placeholder"]);
            // Where nothing is searched the bar says where one is.
            let title = || s.screen.title.clone().unwrap_or_else(|| s.title.clone());
            Some(words).filter(|w| !w.is_empty()).or_else(|| (s.failure.is_some() || s.has_drawn && !s.screen.has_search()).then(title))
        });
        told.unwrap_or_else(|| PaletteMode::ExtensionCommand.placeholder())
    }
    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        let s = c.shown_extension()?;
        if s.failure.is_some() {
            return Some(tr!("Run Again"));
        }
        first(s, i).map(|a| a.title.clone())
    }
    fn primary_destructive(&self, c: &Core, i: usize) -> bool {
        c.shown_extension().and_then(|s| first(s, i)).is_some_and(|a| a.is_destructive)
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let s = c.shown_extension()?;
        if let Some((message, stack)) = &s.failure {
            let (text, id) = (format!("{message}\n{stack}"), s.command.extension.clone());
            return Some(Menu {
                header: None,
                items: vec![
                    MenuItem::new(tr!("Run Again"), "arrow.clockwise", |c| Command.activate(c, 0)).caps(&["↵"]),
                    MenuItem::new(tr!("Copy Error"), "doc.on.doc", move |c| c.copy(text.trim())),
                    MenuItem::new(tr!("Configure Extension"), "slider.horizontal.3", move |c| c.configure_extension(&id)).section(),
                ],
            });
        }
        let panel = s.panel(i)?;
        let items = items(panel, s.screen.kind == ScreenKind::Form, true);
        (!items.is_empty()).then(|| Menu { header: panel.title.clone(), items })
    }
    fn activate(&self, c: &mut Core, i: usize) {
        let Some(s) = c.shown_extension() else { return };
        if s.failure.is_some() {
            let command = s.command.clone();
            return c.run_extension(&command, Default::default());
        }
        match first(s, i).map(|a| (a.key, a.submenu.is_some())) {
            Some((_, true)) => c.open_menu(crate::OpenMenu::Actions, 0),
            Some((node, _)) => c.run_extension_action(node),
            None => {}
        }
    }
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        let node = c.shown_extension().and_then(|s| s.panel(i)?.actions().nth(1)).filter(|a| a.submenu.is_none()).map(|a| a.key);
        if let Some(node) = node {
            c.run_extension_action(node);
        }
        node.is_some()
    }
    fn perform(&self, c: &mut Core, shortcut: Shortcut, i: usize) -> bool {
        let Some(item) = c.shown_extension().and_then(|s| s.item(i)).filter(|_| shortcut == Shortcut::QuickLook) else { return false };
        let Some(path) = item.quick_look.clone() else { return false };
        c.toggle_quick_look(&path, None);
        true
    }
    fn step(&self, c: &Core, delta: isize, horizontal: bool, from: usize) -> Option<usize> {
        c.shown_extension()?.step(delta, horizontal, from)
    }
    fn tab(&self, c: &mut Core, _: bool, _: usize) -> bool {
        // Never on to the app's other screens: this one is somebody else's.
        c.shown_extension().is_some()
    }
    fn query_changed(&self, c: &mut Core) {
        c.extension_query_changed();
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn leave(&self, c: &mut Core) -> bool {
        c.extension_goes_back()
    }
    fn form(&self, c: &mut Core, field: &str, value: &Value) {
        let Some(node) = value["node"].as_u64() else { return };
        let of = |c: &Core| {
            let fields = c.shown_extension()?.screen.told["fields"].as_array()?;
            fields.iter().find(|f| f["key"].as_u64() == Some(node)).cloned()
        };
        match field {
            "change" => c.change_extension_field(node, &value["value"], value["seq"].as_u64()),
            "focus" | "blur" => {
                if let Some(s) = c.shown_extension() {
                    s.event(node, if field == "focus" { "onFocus" } else { "onBlur" }, json!([]));
                }
            }
            "menu" => {
                if let Some(s) = c.extensions.front.as_mut() {
                    s.open_field = Some(node);
                }
                c.open_header(FIELD_MENU);
            }
            "choose" => {
                if let Some(field) = of(c) {
                    c.choose_for_extension(node, &field, value["folder"] == true);
                }
            }
            // Only the addresses it shows, and only by a click.
            "open" => {
                let url = word(&value["url"]);
                let is_web = ["https://", "http://", "mailto:"].iter().any(|s| url.starts_with(s));
                if is_web && c.shown_extension().is_some_and(|s| s.screen.leads_to(&url)) {
                    c.hide_palette(false);
                    c.act(move |p| p.open(&url));
                }
            }
            _ => {}
        }
    }
    fn header_buttons(&self, c: &Core) -> Vec<HeaderButton> {
        let Some(s) = c.shown_extension() else { return vec![] };
        let dropdown = &s.screen.told["search"]["dropdown"];
        let all = s.screen.choices();
        let Some(now) = all.iter().find(|o| dropdown["value"] == *o.value).or(all.first()) else { return vec![] };
        let tip = word(&dropdown["tip"]);
        vec![HeaderButton {
            id: FILTER,
            title: now.title.clone(),
            icon: picture(&now.icon).unwrap_or_else(|| Icon::plain("line.3.horizontal.decrease")),
            help: format!("{}  Ctrl P", if tip.is_empty() { tr!("Filter") } else { tip }),
            open: c.header_is_open(FILTER),
        }]
    }
    fn header_menu(&self, c: &Core, id: &str) -> Option<(Menu, usize)> {
        let s = c.shown_extension()?;
        if id == FILTER {
            let dropdown = &s.screen.told["search"]["dropdown"];
            let node = dropdown["key"].as_u64()?;
            let (items, light) = choices(&dropdown["sections"], &dropdown["value"], |o| {
                let value = o["value"].clone();
                MenuItem::new(word(&o["title"]), "", move |c| c.change_extension_field(node, &value, None))
            });
            let tip = Some(word(&dropdown["tip"])).filter(|t| !t.is_empty());
            return Some((Menu { header: tip, items }, light));
        }
        let node = s.open_field.filter(|_| id == FIELD_MENU)?;
        let field = s.screen.told["fields"].as_array()?.iter().find(|f| f["key"].as_u64() == Some(node))?.clone();
        let title = Some(word(&field["title"])).filter(|t| !t.is_empty());
        let (items, light) = if field["kind"] == "tags" {
            let now: Vec<Value> = field["value"].as_array().cloned().unwrap_or_default();
            let mut all = choices(&field["options"], &Value::Null, |o| {
                let mut next = now.clone();
                let had = next.iter().position(|v| *v == o["value"]);
                match had {
                    Some(at) => drop(next.remove(at)),
                    None => next.push(o["value"].clone()),
                }
                MenuItem::new(word(&o["title"]), "", move |c| c.change_extension_field(node, &json!(next), None))
            });
            let options = field["options"].as_array().into_iter().flatten().flat_map(|s| s["items"].as_array().into_iter().flatten());
            for (item, o) in all.0.iter_mut().zip(options) {
                item.checked = Some(now.contains(&o["value"]));
            }
            all
        } else {
            choices(&field["options"], &field["value"], |o| {
                let value = o["value"].clone();
                MenuItem::new(word(&o["title"]), "", move |c| c.change_extension_field(node, &value, None))
            })
        };
        Some((Menu { header: title, items }, light))
    }
}

impl Core {
    /// Whether what is on show, or stands in the notification area, names this picture or address.
    pub(crate) fn draws_in_extension(&self, source: &str) -> bool {
        self.shown_extension().is_some_and(|s| s.screen.draws(source))
    }
    fn choose_for_extension(&mut self, node: u64, field: &Value, folder: bool) {
        let how = match folder {
            true => ajar_platform::Choose::folder(String::new(), String::new()),
            false => ajar_platform::Choose::any(),
        };
        let now = field["value"].as_array().cloned().unwrap_or_default();
        let several = field["several"] == true;
        self.lend_focus();
        self.background(
            move |p| p.choose_file(&how),
            move |c, chosen| {
                c.take_focus_back();
                if let Some(path) = chosen.map(Value::from) {
                    let mut all = if several { now } else { vec![] };
                    if !all.contains(&path) {
                        all.push(path);
                    }
                    c.change_extension_field(node, &all.into(), None);
                }
            },
        );
    }
}
