//! Clipboard history: the entries on the left, the highlighted one on the right.

use super::Screen;
use crate::calculator::{date_bucket, instant};
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, HeaderButton, Row as RowView, Section};
use crate::Core;
use ajar_core::clipboard::*;
use ajar_core::color::ColorFormat;
use ajar_core::launcher::Icon;
use ajar_core::palette::Shortcut;
use ajar_core::text::file_size;
use ajar_core::{settings::Key, tr};
use serde_json::{json, Value};
use std::sync::Arc;

const FILTER: &str = "clipboardFilter";

fn item(c: &Core, i: usize) -> Option<Arc<ClipItem>> {
    c.clip_rows().get(i).cloned()
}
/// What the picture endpoint finds an entry's picture by. Never a path: the interface can't ask for any other file.
pub fn picture_key(item: &ClipItem) -> String {
    format!("clip:{}", item.id)
}
fn file_title(item: &ClipItem) -> String {
    item.file_path().map_or_else(|| tr!("File"), |p| file_name(p).to_owned())
}

fn row(item: &ClipItem, slot: Option<char>) -> RowView {
    let (icon, title) = match item.kind {
        ClipKind::Text => {
            // Cut before trimming: a copy may be long, and this runs for every row.
            let start: String = item.text.as_deref().unwrap_or_default().chars().take(200).collect();
            let icon = match item.color() {
                Some(color) => Icon::Color { css: ColorFormat::Rgba.write(&color) },
                None => Icon::plain("doc.text"),
            };
            (icon, start.trim().replace(['\n', '\r'], " "))
        }
        ClipKind::Image => (Icon::Picture { key: picture_key(item), symbol: "photo".into() }, tr!("Image")),
        ClipKind::File => {
            let kind = FileKind::of(item.file_path().unwrap_or_default(), false);
            (Icon::Picture { key: picture_key(item), symbol: kind.symbol().into() }, file_title(item))
        }
    };
    RowView { id: item.id.clone(), icon: Some(icon), title, slot, style: Some("clip"), ..Default::default() }
}

/// The path with the user's own folder written `~`.
fn short_path(path: &str) -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    match path.get(..home.len()) {
        Some(start) if !home.is_empty() && start.eq_ignore_ascii_case(&home) => {
            format!("~{}", &path[home.len()..])
        }
        _ => path.into(),
    }
}

/// Whichever text a menu's title is made of, on one line.
fn header(item: &ClipItem) -> String {
    match item.kind {
        ClipKind::Text => {
            let words: Vec<&str> = item.text.as_deref().unwrap_or_default().split_whitespace().collect();
            words.join(" ").chars().take(40).collect()
        }
        ClipKind::Image => tr!("Image"),
        ClipKind::File => file_title(item),
    }
}

pub struct Clipboard;

impl Screen for Clipboard {
    fn rows(&self, c: &Core) -> usize {
        c.clip_rows().len()
    }
    fn body(&self, c: &Core) -> Body {
        let now = c.now();
        let mut sections: Vec<Section> = vec![];
        let mut pins = 0;
        for item in c.clip_rows().iter() {
            let title = if item.is_pinned() { tr!("Pinned") } else { date_bucket(&c.calc.calendar, item.created_at, now) };
            let slot = item.is_pinned().then(|| "1234567890".chars().nth(pins)).flatten();
            pins += item.is_pinned() as usize;
            let view = row(item, slot);
            match sections.last_mut() {
                Some(s) if s.title.as_ref() == Some(&title) => s.rows.push(view),
                _ => sections.push(Section { title: Some(title), rows: vec![view], ..Default::default() }),
            }
        }
        Body::List { sections, empty: c.clip_filter().empty_message() }
    }
    fn detail(&self, c: &Core, i: usize) -> Option<Value> {
        let item = item(c, i)?;
        let details = c.clip.details(&item.id);
        let mut info: Vec<Value> = vec![];
        let mut add = |label: String, value: String| info.push(json!({ "label": label, "value": value }));
        let stage = match item.kind {
            ClipKind::Text => {
                let text = item.text.as_deref().unwrap_or_default();
                match item.color() {
                    Some(color) => {
                        add(tr!("Type"), tr!("Color"));
                        json!({ "t": "color", "css": ColorFormat::Rgba.write(&color), "text": text })
                    }
                    None => {
                        add(tr!("Type"), tr!("Text"));
                        let f = c.number_format();
                        let count = |n: usize| f.localized(&ajar_core::calc::format::grouped(&n.to_string()));
                        add(tr!("Characters"), count(text.chars().count()));
                        add(tr!("Words"), count(text.split_whitespace().count()));
                        json!({ "t": "text", "text": text })
                    }
                }
            }
            ClipKind::Image => {
                add(tr!("Type"), tr!("Image"));
                if let Some((w, h)) = details.and_then(|d| d.dimensions) {
                    add(tr!("Dimensions"), format!("{w}×{h}"));
                }
                if let Some(size) = details.and_then(|d| d.facts.size) {
                    add(tr!("Size"), file_size(size));
                }
                json!({ "t": "picture", "key": picture_key(&item), "symbol": "photo" })
            }
            ClipKind::File => {
                let path = item.file_path().unwrap_or_default();
                let facts = details.map(|d| &d.facts);
                let kind = FileKind::of(path, facts.is_some_and(|f| f.is_directory));
                add(tr!("Type"), facts.and_then(|f| f.type_name.clone()).unwrap_or_else(|| kind.title()));
                add(tr!("Path"), short_path(path));
                if let Some(size) = facts.and_then(|f| f.size) {
                    add(tr!("Size"), file_size(size));
                }
                match facts {
                    Some(f) if !f.exists => {
                        json!({ "t": "missing", "text": tr!("File is no longer available") })
                    }
                    Some(_) if can_play(path) => {
                        json!({ "t": "media", "id": item.id, "key": picture_key(&item), "audio": kind == FileKind::Audio })
                    }
                    _ => {
                        json!({ "t": "picture", "key": picture_key(&item), "symbol": kind.symbol() })
                    }
                }
            }
        };
        let (at, now) = (instant(item.created_at), instant(c.now()));
        let calendar = &c.calc.calendar;
        let clock = calendar.clock(at, true);
        let (day, today) = (calendar.date(at), calendar.date(now));
        add(
            tr!("Copied"),
            if day == today {
                tr!("Today at %@", clock)
            } else if day.tomorrow().is_ok_and(|d| d == today) {
                tr!("Yesterday at %@", clock)
            } else {
                tr!("%@ at %@", calendar.text(at, "MMM d, yyyy"), clock)
            },
        );
        if let Some((name, icon)) = item.source.as_deref().and_then(|s| c.app_named(s)) {
            info.insert(0, json!({ "label": tr!("Source"), "value": name, "icon": icon }));
        }
        Some(json!({ "kind": "clip", "id": item.id, "stage": stage, "title": tr!("Information"), "info": info }))
    }
    fn landing(&self, c: &Core) -> usize {
        c.clip.store.landing(c.palette.query(), c.clip_filter())
    }
    fn primary(&self, c: &Core, i: usize) -> Option<String> {
        let usual = DefaultAction::from_raw(c.defaults.str(Key::ClipboardDefaultAction));
        let action = item(c, i).and_then(|item| usual.action(Chord::Enter, &item)).unwrap_or(usual);
        Some(action.title(c.target_name().as_deref()))
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, i: usize) {
        if let Some(item) = item(c, i) {
            c.activate_clip(&item, Chord::Enter);
        }
    }
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        item(c, i).is_some_and(|item| c.activate_clip(&item, Chord::Ctrl))
    }
    fn tertiary(&self, c: &mut Core, i: usize) -> bool {
        item(c, i).is_some_and(|item| c.activate_clip(&item, Chord::CtrlAlt))
    }
    fn paste_keeping_open(&self, c: &mut Core, i: usize) -> bool {
        let Some(item) = item(c, i) else { return false };
        c.paste_clip_keeping_open(&item);
        true
    }
    fn perform(&self, c: &mut Core, s: Shortcut, i: usize) -> bool {
        let item = item(c, i);
        let of = |wanted: fn(&ClipItem) -> bool| item.clone().filter(|i| wanted(i));
        match s {
            // The screen owns these chords whether or not a row is there.
            Shortcut::CommandDelete | Shortcut::Delete => {
                if let Some(item) = item {
                    c.delete_clip(&item);
                }
                return true;
            }
            Shortcut::DeleteAll => {
                c.delete_all_clips();
                return true;
            }
            Shortcut::FavoriteSlot(n) => c.clip.store.pinned(n, c.palette.query(), c.clip_filter()).map(|item| {
                c.activate_clip(&item, Chord::Enter);
            }),
            Shortcut::Pin => item.map(|i| c.toggle_clip_pin(&i)),
            Shortcut::CopyText => of(ClipItem::offers_text_extraction).map(|i| c.copy_clip_words(&i)),
            Shortcut::ShowInFinder => of(|i| i.kind != ClipKind::Text).map(|i| c.reveal_clip(&i)),
            Shortcut::Edit => of(|i| i.kind == ClipKind::Text).map(|i| c.edit_clip(&i)),
            _ => None,
        }
        .is_some()
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let item = item(c, i)?;
        let usual = DefaultAction::from_raw(c.defaults.str(Key::ClipboardDefaultAction));
        let (target, icon) = (c.target_name(), c.target_icon());
        let run = |title: String, symbol: &str, act: fn(&mut Core, &ClipItem)| {
            let item = item.clone();
            MenuItem::new(title, symbol, move |c| act(c, &item))
        };
        let mut items = vec![];
        for chord in Chord::ALL {
            let Some(action) = usual.action(chord, &item) else {
                continue;
            };
            let (symbol, icon) = match action {
                DefaultAction::Paste => ("doc.on.clipboard", icon.clone()),
                DefaultAction::Copy => ("doc.on.doc", None),
                DefaultAction::PastePlainText => ("doc.plaintext", icon.clone()),
            };
            let entry = item.clone();
            items.push(
                MenuItem::new(action.title(target.as_deref()), symbol, move |c| c.run_clip(action, &entry))
                    .icon(icon)
                    .caps(chord.caps()),
            );
        }
        items.push(
            run(tr!("Paste and Keep Window Open"), "macwindow", Core::paste_clip_keeping_open).icon(icon).caps(&["Alt", "↵"]),
        );
        let is_text = item.kind == ClipKind::Text;
        if is_text {
            items.push(run(tr!("Edit Entry"), "pencil", Core::edit_clip).section().key(Shortcut::Edit));
        }
        let (title, symbol) = if item.is_pinned() { (tr!("Unpin Entry"), "pin.slash") } else { (tr!("Pin Entry"), "pin") };
        let pin = run(title, symbol, Core::toggle_clip_pin).key(Shortcut::Pin);
        items.push(if is_text { pin } else { pin.section() });
        if item.offers_text_extraction() {
            items.push(run(tr!("Copy Text"), "doc.text.viewfinder", Core::copy_clip_words).key(Shortcut::CopyText));
        }
        if !is_text {
            items.push(run(tr!("Show in Explorer"), "folder", Core::reveal_clip).key(Shortcut::ShowInFinder));
        }
        if item.kind == ClipKind::File {
            items.push(run(tr!("Open"), "arrow.up.forward.app", Core::open_clip));
            items.push(run(tr!("Copy Path"), "doc.on.clipboard", Core::copy_clip_path));
        }
        items.push(run(tr!("Delete Entry"), "trash", Core::delete_clip).section().key(Shortcut::Delete).destructive());
        items.push(
            MenuItem::new(tr!("Delete All Entries"), "trash", Core::delete_all_clips).key(Shortcut::DeleteAll).destructive(),
        );
        Some(Menu::new(header(&item), items))
    }
    fn header_buttons(&self, c: &Core) -> Vec<HeaderButton> {
        let filter = c.clip_filter();
        vec![HeaderButton {
            id: FILTER,
            title: filter.title(),
            icon: Icon::symbol(filter.symbol()),
            help: tr!("Filter by type  Ctrl P"),
            open: c.header_is_open(FILTER),
        }]
    }
    fn header_menu(&self, c: &Core, _: &str) -> Option<(Menu, usize)> {
        let items = ClipFilter::ALL.into_iter().enumerate().map(|(i, filter)| {
            let item = MenuItem::new(filter.title(), filter.symbol(), move |c| c.palette.set_filter(filter.raw()));
            if i == 1 {
                item.section()
            } else {
                item
            }
        });
        let light = ClipFilter::ALL.iter().position(|f| *f == c.clip_filter()).unwrap_or(0);
        Some((Menu { header: None, items: items.collect() }, light))
    }
    fn drag(&self, c: &Core, i: usize) -> Option<crate::Drag> {
        let item = item(c, i)?;
        Some(match (item.path(), item.text.clone().unwrap_or_default()) {
            (Some(path), _) => crate::Drag::File(path.into()),
            (None, text) if item.text_form() == Some(TextForm::Link) => {
                let url = text.trim();
                let url = if url.contains("://") { url.into() } else { format!("https://{url}") };
                crate::Drag::Link { url, text }
            }
            (None, text) => crate::Drag::Text(text),
        })
    }
}
