//! The quicklinks browser and the editor behind it.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::strip::Strip;
use crate::view::{Body, Row, Section};
use crate::{Core, PLACEHOLDERS};
use ajar_core::launcher::{Icon, Kind};
use ajar_core::palette::Shortcut;
use ajar_core::quicklinks::destination::{contains_placeholder, Destination};
use ajar_core::quicklinks::editor::ICONS;
use ajar_core::quicklinks::{Quicklink, SYMBOL};
use ajar_core::tr;
use serde_json::{json, Value};
use uuid::Uuid;

pub struct Browser;

fn quicklink(c: &Core, i: usize) -> Option<Quicklink> {
    c.quicklink_rows().into_iter().nth(i)
}
fn open(c: &mut Core, q: &Quicklink, forced: bool) {
    let values = c.typed_arguments(&q.entry_id());
    c.open_quicklink(q.id, forced, values);
}

impl Screen for Browser {
    fn rows(&self, c: &Core) -> usize {
        c.quicklink_rows().len()
    }
    /// Opened to ask for one row's arguments, it opens on that row.
    fn landing(&self, c: &Core) -> usize {
        let pending = c.palette.pending_argument_entry.as_ref();
        let at = pending.and_then(|p| c.quicklink_rows().iter().position(|q| &q.entry_id() == p));
        at.unwrap_or(0)
    }
    fn body(&self, c: &Core) -> Body {
        let mut sections: Vec<Section> = vec![];
        for q in c.quicklink_rows() {
            let title = if q.is_pinned() { tr!("Pinned") } else { tr!("Quicklinks") };
            let row = Row {
                id: q.entry_id(),
                icon: Some(Icon::plain(q.symbol())),
                caps: c.hotkeys.get(&q.entry_id()).cloned().unwrap_or_default(),
                badge: (!q.in_root_search).then_some("eye.slash"),
                title: q.name,
                subtitle: Some(q.link),
                style: Some("quicklink"),
                ..Default::default()
            };
            match sections.last_mut() {
                Some(section) if section.title.as_ref() == Some(&title) => section.rows.push(row),
                _ => sections.push(Section { title: Some(title), rows: vec![row], ..Default::default() }),
            }
        }
        let empty = if c.has_quicklinks() { tr!("No matching quicklinks") } else { tr!("No quicklinks yet") };
        Body::List { sections, empty: empty.into() }
    }
    fn detail(&self, c: &Core, i: usize) -> Option<Value> {
        let q = quicklink(c, i)?;
        let mut info = vec![(tr!("Name"), q.name.clone()), (tr!("Link"), q.link.clone())];
        info.extend(q.open_with.as_ref().map(|a| (tr!("Open With"), c.app_named(a).map_or(a.clone(), |a| a.0))));
        info.extend(c.hotkeys.get(&q.entry_id()).map(|caps| (tr!("Shortcut"), caps.join(" "))));
        info.push((tr!("Created"), c.stamp(q.created_at.unwrap_or_default(), false)));
        let info: Vec<Value> = info.into_iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        let stage = json!({ "t": "symbol", "symbol": q.symbol() });
        Some(json!({ "kind": "quicklink", "id": q.id, "stage": stage, "title": tr!("Information"), "info": info }))
    }
    fn strip(&self, c: &Core, i: usize) -> Option<Strip> {
        // The row is highlighted right below, so it needs no glyph.
        quicklink(c, i).and_then(|q| Strip::of_template(q.entry_id(), &q.link, None, false))
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Open Quicklink"))
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, i: usize) {
        if let Some(q) = quicklink(c, i) {
            open(c, &q, false);
        }
    }
    /// Past the app it opens with; without one there is nothing to pass by.
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        let q = quicklink(c, i).filter(|q| q.open_with.is_some());
        q.map(|q| open(c, &q, true)).is_some()
    }
    fn perform(&self, c: &mut Core, shortcut: Shortcut, i: usize) -> bool {
        if shortcut == Shortcut::NewItem {
            c.edit_quicklink(None);
            return true;
        }
        let Some(q) = quicklink(c, i) else { return false };
        match shortcut {
            Shortcut::Edit => c.edit_quicklink(Some(q)),
            Shortcut::Duplicate => c.duplicate_quicklink(q.id),
            Shortcut::CopyPath => c.copy_quicklink(q.id),
            Shortcut::Pin => c.toggle_quicklink_pin(q.id),
            Shortcut::ShowInFinder => return c.reveal_quicklink(q.id),
            Shortcut::Delete => c.delete_quicklink(q.id, false),
            _ => return false,
        }
        true
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let q = quicklink(c, i)?;
        let item = |title: String, symbol: &str, act: fn(&mut Core, &Quicklink)| {
            let q = q.clone();
            MenuItem::new(title, symbol, move |c| act(c, &q))
        };
        let mut items = vec![item(tr!("Open Quicklink"), q.symbol(), |c, q| open(c, q, false)).caps(&["↵"])];
        if q.open_with.is_some() {
            let past = item(tr!("Open With Default App"), "arrow.up.forward.app", |c, q| open(c, q, true));
            items.push(past.caps(&["Ctrl", "↵"]));
        }
        let (pin, pin_symbol) =
            if q.is_pinned() { (tr!("Unpin Quicklink"), "pin.slash") } else { (tr!("Pin Quicklink"), "pin") };
        items.extend([
            item(tr!("Copy Link"), "doc.on.clipboard", |c, q| c.copy_quicklink(q.id)).key(Shortcut::CopyPath),
            item(tr!("Edit Quicklink"), "pencil", |c, q| c.edit_quicklink(Some(q.clone()))).section().key(Shortcut::Edit),
            item(tr!("Create Quicklink"), "plus", |c, _| c.edit_quicklink(None)).key(Shortcut::NewItem),
            item(tr!("Duplicate Quicklink"), "plus.square.on.square", |c, q| c.duplicate_quicklink(q.id))
                .key(Shortcut::Duplicate),
            item(pin, pin_symbol, |c, q| c.toggle_quicklink_pin(q.id)).section().key(Shortcut::Pin),
        ]);
        if q.plain_path(&c.cx.platform.home_folder()).is_some() {
            let show = item(tr!("Show in Explorer"), "folder", |c, q| {
                c.reveal_quicklink(q.id);
            });
            items.push(show.section().key(Shortcut::ShowInFinder));
        }
        let delete = item(tr!("Delete Quicklink"), "trash", |c, q| c.delete_quicklink(q.id, false));
        items.push(delete.section().key(Shortcut::Delete).destructive());
        Some(Menu::new(q.name.clone(), items))
    }
}

/// The menus that hang from the editor's own controls.
pub const ICON_MENU: &str = "icon";
pub const APP_MENU: &str = "application";

fn placeholder_menu() -> Menu {
    let item = |title: String, token: &'static str| {
        MenuItem::new(title, "", move |c| {
            if let Some(e) = &mut c.quicklinks.editor {
                e.insert = Some((token.into(), e.insert.as_ref().map_or(1, |i| i.1 + 1)));
            }
        })
    };
    let items = vec![
        item(tr!("Argument"), "{argument}"),
        item(tr!("Named Argument"), "{argument name=\"Query\"}"),
        item(tr!("Clipboard"), "{clipboard}").section(),
        item(tr!("Selected Text"), "{selection}"),
        item(tr!("Date"), "{date}").section(),
        item(tr!("Time"), "{time}"),
        item(tr!("Date & Time"), "{datetime}"),
        item(tr!("Custom Date Format"), "{date format=\"yyyy-MM-dd\"}"),
        item("UUID".into(), "{uuid}").section(),
    ];
    Menu { header: None, items }
}
fn icon_menu(chosen: Option<&str>) -> (Menu, usize) {
    let set = |icon: Option<&'static str>| {
        move |c: &mut Core| {
            if let Some(e) = &mut c.quicklinks.editor {
                e.draft.icon = icon.map(str::to_owned);
            }
        }
    };
    let mut items = vec![MenuItem::new(tr!("Automatic"), SYMBOL, set(None))];
    for (i, icon) in ICONS.into_iter().enumerate() {
        let item = MenuItem::new(icon, icon, set(Some(icon)));
        items.push(if i == 0 { item.section() } else { item });
    }
    let at = ICONS.iter().position(|i| Some(*i) == chosen).map_or(0, |i| i + 1);
    (Menu { header: None, items }, at)
}
fn app_menu(c: &Core, chosen: Option<&str>) -> (Menu, usize) {
    let set = |app: Option<String>| {
        move |c: &mut Core| {
            if let Some(e) = &mut c.quicklinks.editor {
                e.draft.open_with = app.clone();
            }
        }
    };
    let mut items = vec![MenuItem::new(tr!("Default app"), "", set(None))];
    let mut at = 0;
    for app in c.index.of(Kind::Application).filter(|a| a.bundle_id.is_some()) {
        let item = MenuItem::new(app.name.clone(), "app", set(app.bundle_id.clone())).icon(Some(app.icon.clone()));
        if app.bundle_id.as_deref() == chosen {
            at = items.len();
        }
        items.push(if items.len() == 1 { item.section() } else { item });
    }
    (Menu { header: None, items }, at)
}
/// What the link leads to so far.
fn preview(c: &Core, link: &str) -> Option<Value> {
    let link = link.trim();
    if link.is_empty() {
        return None;
    }
    if contains_placeholder(link) {
        return Some(json!({ "text": tr!("Resolved when you open it — placeholders are filled in first.") }));
    }
    Some(match Destination::detect(link, &c.cx.platform.home_folder()) {
        Some(d) => json!({ "text": d.text(), "symbol": d.symbol() }),
        None => json!({ "text": tr!("This doesn't look like a URL, file path, or deeplink."), "warns": true }),
    })
}

pub struct Editor;

impl Screen for Editor {
    fn rows(&self, _: &Core) -> usize {
        0
    }
    fn body(&self, c: &Core) -> Body {
        let Some(editor) = &c.quicklinks.editor else {
            return Body::List { sections: vec![], empty: "".into() };
        };
        let (first, now) = (&editor.first, &editor.draft);
        let check = |id: &str, title: String, hint: String, value: bool| json!({ "id": id, "kind": "check", "title": title, "hint": hint, "value": value });
        let link = json!({
            "id": "link", "kind": "area", "title": tr!("Link"), "label": tr!("Quicklink link"), "value": first.link, "single": true,
            "menu": { "id": PLACEHOLDERS, "title": tr!("Insert Placeholder") }, "menuOpen": c.header_is_open(PLACEHOLDERS),
            "preview": preview(c, &now.link),
        });
        let detected = Destination::detect(&now.link, "").map_or(SYMBOL, |d| d.symbol());
        let name = json!({
            "id": "name", "kind": "text", "title": tr!("Name & Icon"), "placeholder": tr!("Search GitHub"),
            "label": tr!("Quicklink name"), "hint": "", "value": first.name,
            "icon": { "id": ICON_MENU, "symbol": now.icon.as_deref().unwrap_or(detected), "label": tr!("Quicklink icon"),
                      "help": tr!("Choose an icon"), "open": c.header_is_open(ICON_MENU) },
        });
        let app = now.open_with.as_ref();
        let known = app.and_then(|a| c.app_named(a));
        let app = json!({
            "id": APP_MENU, "kind": "choice", "title": tr!("Open With"),
            "value": match (&known, app) { (Some(a), _) => a.0.clone(), (None, Some(id)) => id.clone(), _ => tr!("Default app") },
            "icon": known.map(|a| a.1), "open": c.header_is_open(APP_MENU),
        });
        let options = json!({ "id": "options", "kind": "group", "title": "", "fields": [
            check("root", tr!("Show in root search"), tr!("List this quicklink alongside apps and commands."), first.in_root_search),
            check("pin", tr!("Pin to top"), tr!("Keep it above the other quicklinks."), first.is_pinned),
        ]});
        let insert = editor.insert.as_ref().map(|(text, n)| json!({ "field": "link", "text": text, "n": n }));
        let data = json!({
            "id": format!("quicklink-{}", editor.id), "layout": "rows", "columns": [[link, name, app, options]],
            "insert": insert, "error": now.error, "disabled": false,
        });
        Body::Page { page: "form".into(), data }
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Save Quicklink"))
    }
    fn primary_enabled(&self, c: &Core, _: usize) -> bool {
        c.quicklinks.editor.as_ref().is_some_and(|e| e.draft.can_save())
    }
    fn has_actions(&self, _: &Core, _: usize) -> bool {
        false
    }
    fn hides_field(&self, _: &Core) -> bool {
        true
    }
    fn acts_without_rows(&self, _: &Core) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, _: usize) {
        c.save_quicklink();
    }
    fn leave(&self, c: &mut Core) -> bool {
        c.cancel_quicklink();
        true
    }
    fn header_menu(&self, c: &Core, id: &str) -> Option<(Menu, usize)> {
        let draft = &c.quicklinks.editor.as_ref()?.draft;
        match id {
            PLACEHOLDERS => Some((placeholder_menu(), 0)),
            ICON_MENU => Some(icon_menu(draft.icon.as_deref())),
            APP_MENU => Some(app_menu(c, draft.open_with.as_deref())),
            _ => None,
        }
    }
    fn form(&self, c: &mut Core, field: &str, value: &Value) {
        let Some(e) = &mut c.quicklinks.editor else { return };
        let (text, on) = (value.as_str().unwrap_or_default().to_owned(), value == true);
        match field {
            "link" => e.draft.link = text,
            "name" => e.draft.name = text,
            "root" => e.draft.in_root_search = on,
            "pin" => e.draft.is_pinned = on,
            _ => {}
        }
    }
}

pub(super) fn of_entry(c: &Core, e: &ajar_core::launcher::AppEntry) -> Option<Uuid> {
    c.quicklink_of(e).map(|q| q.id)
}
