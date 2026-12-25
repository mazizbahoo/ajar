//! The snippets browser and the editor behind it.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, Row, Section};
use crate::{Core, PLACEHOLDERS};
use ajar_core::launcher::Icon;
use ajar_core::palette::Shortcut;
use ajar_core::settings::Key;
use ajar_core::snippets::{DefaultAction, Stored};
use ajar_core::tr;
use serde_json::{json, Value};

pub struct Browser;

fn record(c: &Core, i: usize) -> Option<Stored> {
    c.snippet_rows().into_iter().nth(i)
}
fn usual(c: &Core) -> DefaultAction {
    DefaultAction::from_raw(c.defaults.str(Key::SnippetDefaultAction))
}
fn show_in_explorer(c: &mut Core, s: &Stored) {
    c.reveal(s.id());
}

impl Screen for Browser {
    fn rows(&self, c: &Core) -> usize {
        c.snippet_rows().len()
    }
    fn body(&self, c: &Core) -> Body {
        let mut sections: Vec<Section> = vec![];
        for s in c.snippet_rows() {
            let title = if s.snippet.is_pinned { tr!("Pinned") } else { tr!("Snippets") };
            let row = Row {
                id: s.entry_id(),
                icon: Some(Icon::plain("curlybraces")),
                caps: c.hotkeys.get(&s.entry_id()).cloned().unwrap_or_default(),
                title: s.snippet.name,
                trailing: s.snippet.keyword.filter(|k| !k.is_empty()),
                style: Some("snippet"),
                ..Default::default()
            };
            match sections.last_mut() {
                Some(section) if section.title.as_ref() == Some(&title) => section.rows.push(row),
                _ => sections.push(Section { title: Some(title), rows: vec![row], ..Default::default() }),
            }
        }
        let empty = if !c.snippets.is_loaded {
            tr!("Loading snippets…")
        } else if c.snippets.library.snippets.iter().any(|s| s.snippet.is_enabled) {
            tr!("No matching snippets")
        } else {
            tr!("No snippets yet")
        };
        Body::List { sections, empty: empty.into() }
    }
    /// The template as written: filling it in would read the clipboard on every arrow key.
    fn detail(&self, c: &Core, i: usize) -> Option<Value> {
        let s = record(c, i)?;
        let mut info = vec![(tr!("Name"), s.snippet.name.clone())];
        info.extend(s.snippet.keyword.clone().filter(|k| !k.is_empty()).map(|k| (tr!("Keyword"), k)));
        info.extend(c.hotkeys.get(&s.entry_id()).map(|caps| (tr!("Shortcut"), caps.join(" "))));
        info.push((tr!("File"), s.file_name()));
        let count = s.snippet.text.chars().count().to_string();
        info.push((tr!("Characters"), c.number_format().localized(&ajar_core::calc::format::grouped(&count))));
        let info: Vec<Value> = info.into_iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        let stage = json!({ "t": "text", "text": s.snippet.text });
        Some(json!({ "kind": "snippet", "id": s.id(), "stage": stage, "title": tr!("Information"), "info": info }))
    }
    fn primary(&self, c: &Core, _: usize) -> Option<String> {
        Some(usual(c).menu_title())
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, i: usize) {
        if let Some(s) = record(c, i) {
            c.run_snippet(usual(c), s.id());
        }
    }
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        record(c, i).map(|s| c.run_snippet(usual(c).alternate(), s.id())).is_some()
    }
    fn perform(&self, c: &mut Core, shortcut: Shortcut, i: usize) -> bool {
        if shortcut == Shortcut::NewItem {
            c.edit_snippet(None);
            return true;
        }
        let Some(s) = record(c, i) else { return false };
        match shortcut {
            Shortcut::Edit => c.edit_snippet(Some(s)),
            Shortcut::Pin => c.toggle_snippet_pin(&s),
            Shortcut::ShowInFinder => show_in_explorer(c, &s),
            Shortcut::Delete => c.delete_snippet(&s),
            _ => return false,
        }
        true
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let s = record(c, i)?;
        let item = |title: String, symbol: &str, act: fn(&mut Core, &Stored)| {
            let s = s.clone();
            MenuItem::new(title, symbol, move |c| act(c, &s))
        };
        let run = |action: DefaultAction, caps: &[&str]| {
            let id = s.id().to_owned();
            MenuItem::new(action.menu_title(), action.symbol(), move |c| c.run_snippet(action, &id)).caps(caps)
        };
        let (pin, pin_symbol) =
            if s.snippet.is_pinned { (tr!("Unpin Snippet"), "pin.slash") } else { (tr!("Pin Snippet"), "pin") };
        let items = vec![
            run(usual(c), &["↵"]),
            run(usual(c).alternate(), &["Ctrl", "↵"]),
            item(tr!("Edit Snippet"), "pencil", |c, s| c.edit_snippet(Some(s.clone()))).section().key(Shortcut::Edit),
            item(tr!("Create Snippet"), "plus", |c, _| c.edit_snippet(None)).key(Shortcut::NewItem),
            item(pin, pin_symbol, Core::toggle_snippet_pin).key(Shortcut::Pin),
            item(tr!("Show in Explorer"), "folder", show_in_explorer).section().key(Shortcut::ShowInFinder),
            item(tr!("Delete Snippet"), "trash", Core::delete_snippet).section().key(Shortcut::Delete).destructive(),
        ];
        Some(Menu::new(s.snippet.name.clone(), items))
    }
}

/// What the menu under a template offers, by section.
pub fn placeholder_groups() -> Vec<(String, Vec<&'static str>)> {
    vec![
        (tr!("Text"), vec!["{cursor}", "{clipboard}", "{selection}", "{uuid}"]),
        (tr!("Date & Time"), vec!["{date}", "{time}", "{datetime}", "{day}"]),
        (tr!("Arguments"), vec!["{argument name=\"Name\"}"]),
        (tr!("Snippets"), vec!["{snippet name=\"Name\"}"]),
    ]
}
/// Those rows, each handing its text to `pick`.
pub fn placeholder_menu(groups: Vec<(String, Vec<&'static str>)>, pick: fn(&mut Core, &str)) -> Menu {
    let mut items = vec![];
    for (title, tokens) in groups {
        for (i, token) in tokens.into_iter().enumerate() {
            let item = MenuItem::new(token, "", move |c| pick(c, token));
            items.push(if i == 0 { item.titled_section(&title) } else { item });
        }
    }
    Menu { header: None, items }
}

pub struct Editor;

impl Screen for Editor {
    fn rows(&self, _: &Core) -> usize {
        0
    }
    fn body(&self, c: &Core) -> Body {
        let Some(editor) = &c.snippets.editor else {
            return Body::List { sections: vec![], empty: "".into() };
        };
        let d = &editor.first;
        let field = |id: &str, title: String, placeholder: String, label: String, hint: String, value: &str| json!({ "id": id, "kind": "text", "title": title, "placeholder": placeholder, "label": label, "hint": hint, "value": value });
        let check = |id: &str, title: String, hint: String, value: bool| json!({ "id": id, "kind": "check", "title": title, "hint": hint, "value": value });
        let template = json!({
            "id": "template", "kind": "area", "title": tr!("Snippet"), "label": tr!("Snippet template"), "value": d.text,
            "note": tr!("Use placeholders for the clipboard, current date, arguments and more."),
            "menu": { "id": PLACEHOLDERS, "title": tr!("Insert Placeholder") }, "menuOpen": c.header_is_open(PLACEHOLDERS),
        });
        let name = tr!("Snippet name");
        let facts = vec![
            field("name", tr!("Name"), name.clone(), name, tr!("Required. Shown in the library and launcher."), &d.name),
            field(
                "keyword",
                tr!("Keyword"),
                tr!("Optional, for example !notes"),
                tr!("Snippet keyword"),
                tr!("Optional. Type this to expand the snippet."),
                &d.keyword,
            ),
            check("enabled", tr!("Enabled"), tr!("Disabled snippets cannot be expanded."), d.is_enabled),
            check(
                "confirmation",
                tr!("Show confirmation"),
                tr!("Confirm on screen after this snippet is inserted."),
                d.shows_confirmation,
            ),
        ];
        let insert = editor.insert.as_ref().map(|(text, n)| json!({ "field": "template", "text": text, "n": n }));
        let data = json!({
            "id": format!("snippet-{}", editor.id), "columns": [[template], facts], "insert": insert,
            "error": editor.draft.error, "disabled": editor.draft.is_saving,
        });
        Body::Page { page: "form".into(), data }
    }
    fn primary(&self, c: &Core, _: usize) -> Option<String> {
        let editor = c.snippets.editor.as_ref()?;
        Some(if editor.draft.is_saving { tr!("Saving…") } else { tr!("Save Snippet") })
    }
    fn primary_enabled(&self, c: &Core, _: usize) -> bool {
        c.snippets.editor.as_ref().is_some_and(|e| e.draft.can_save())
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
        c.save_snippet();
    }
    fn leave(&self, c: &mut Core) -> bool {
        c.cancel_snippet();
        true
    }
    fn header_menu(&self, _: &Core, id: &str) -> Option<(Menu, usize)> {
        let insert = |c: &mut Core, token: &str| {
            if let Some(e) = &mut c.snippets.editor {
                e.insert = Some((token.into(), e.insert.as_ref().map_or(1, |i| i.1 + 1)));
            }
        };
        (id == PLACEHOLDERS).then(|| (placeholder_menu(placeholder_groups(), insert), 0))
    }
    fn form(&self, c: &mut Core, field: &str, value: &Value) {
        let Some(e) = c.snippets.editor.as_mut().filter(|e| !e.draft.is_saving) else { return };
        let (text, on) = (value.as_str().unwrap_or_default().to_owned(), value == true);
        match field {
            "template" => e.draft.text = text,
            "name" => e.draft.name = text,
            "keyword" => e.draft.keyword = text,
            "enabled" => e.draft.is_enabled = on,
            "confirmation" => e.draft.shows_confirmation = on,
            _ => {}
        }
    }
}
