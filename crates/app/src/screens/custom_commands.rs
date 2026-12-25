//! The custom commands browser and the editor behind it.

use super::Screen;
use crate::custom_commands::command_strip;
use crate::menu::{Menu, MenuItem};
use crate::strip::Strip;
use crate::view::{Body, Row, Section};
use crate::Core;
use ajar_core::custom_commands::editor::{Draft, ICONS};
use ajar_core::custom_commands::{Argument, CustomCommand, MAX_ARGUMENTS, SYMBOL};
use ajar_core::launcher::Icon;
use ajar_core::palette::Shortcut;
use ajar_core::tr;
use serde_json::{json, Value};

pub struct Browser;

fn command(c: &Core, i: usize) -> Option<CustomCommand> {
    c.custom_command_rows().into_iter().nth(i)
}
fn run(c: &mut Core, command: &CustomCommand) {
    let values = c.typed_arguments(&command.entry_id());
    c.run_custom_command(command.id, values);
}
/// What a command's menu starts with wherever it is listed.
pub(super) fn leading_items(command: &CustomCommand, run: impl Fn(&mut Core) + Send + Sync + 'static) -> Vec<MenuItem> {
    let edited = command.clone();
    vec![
        MenuItem::new(tr!("Run Command"), command.symbol(), run).caps(&["↵"]),
        MenuItem::new(tr!("Edit Custom Command"), "pencil", move |c| c.edit_custom_command(Some(edited.clone())))
            .key(Shortcut::Edit),
    ]
}

impl Screen for Browser {
    fn rows(&self, c: &Core) -> usize {
        c.custom_command_rows().len()
    }
    /// Opened to ask for one row's arguments, it opens on that row.
    fn landing(&self, c: &Core) -> usize {
        let pending = c.palette.pending_argument_entry.as_ref();
        let at = pending.and_then(|p| c.custom_command_rows().iter().position(|x| &x.entry_id() == p));
        at.unwrap_or(0)
    }
    fn body(&self, c: &Core) -> Body {
        let row = |x: CustomCommand| Row {
            id: x.entry_id(),
            icon: Some(Icon::plain(x.symbol())),
            caps: c.hotkeys.get(&x.entry_id()).cloned().unwrap_or_default(),
            badge: (!x.in_root_search).then_some("eye.slash"),
            title: x.name,
            style: Some("command"),
            ..Default::default()
        };
        let rows: Vec<Row> = c.custom_command_rows().into_iter().map(row).collect();
        let some = c.commands.store.enabled().next().is_some();
        let empty = if some { tr!("No matching commands") } else { tr!("No custom commands yet") };
        let sections = if rows.is_empty() { vec![] } else { vec![Section { rows, ..Default::default() }] };
        Body::List { sections, empty: empty.into() }
    }
    fn detail(&self, c: &Core, i: usize) -> Option<Value> {
        let x = command(c, i)?;
        let output = if x.shows_output { tr!("Show output") } else { tr!("Silent") };
        let mut info = vec![(tr!("Run In"), x.folder.clone().unwrap_or_else(|| tr!("Home folder"))), (tr!("Output"), output)];
        if !x.arguments.is_empty() {
            let one = |(i, a): (usize, &Argument)| {
                let name = format!("{} · {}", Argument::field_id(i), a.name);
                if a.is_optional { tr!("%@ (optional)", name) } else { name }
            };
            let all: Vec<String> = x.arguments.iter().enumerate().map(one).collect();
            info.push((tr!("Arguments"), all.join(", ")));
        }
        if x.requires_confirmation {
            info.push((tr!("Confirmation"), tr!("Required before running")));
        }
        info.extend(c.hotkeys.get(&x.entry_id()).map(|caps| (tr!("Shortcut"), caps.join(" "))));
        let info: Vec<Value> = info.into_iter().map(|(label, value)| json!({ "label": label, "value": value })).collect();
        let stage = json!({ "t": "text", "text": x.command });
        Some(json!({ "kind": "command", "id": x.id, "stage": stage, "title": tr!("Information"), "info": info }))
    }
    fn strip(&self, c: &Core, i: usize) -> Option<Strip> {
        let x = command(c, i)?;
        command_strip(&x, Icon::plain(x.symbol()), false)
    }
    fn primary(&self, c: &Core, _: usize) -> Option<String> {
        Some(if self.rows(c) == 0 { tr!("Create Custom Command") } else { tr!("Run Command") })
    }
    fn acts_without_rows(&self, _: &Core) -> bool {
        true
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, i: usize) {
        match command(c, i) {
            Some(x) => run(c, &x),
            None if self.rows(c) == 0 => c.edit_custom_command(None),
            None => {}
        }
    }
    fn perform(&self, c: &mut Core, shortcut: Shortcut, i: usize) -> bool {
        if shortcut == Shortcut::NewItem {
            c.edit_custom_command(None);
            return true;
        }
        let Some(x) = command(c, i) else { return false };
        match shortcut {
            Shortcut::Edit => c.edit_custom_command(Some(x)),
            Shortcut::Delete => c.delete_custom_command(x.id),
            _ => return false,
        }
        true
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let selected = command(c, i);
        let mut items = vec![];
        if let Some(x) = selected.clone() {
            let ran = x.clone();
            items = leading_items(&x, move |c| run(c, &ran));
        }
        items.push(
            MenuItem::new(tr!("Create Custom Command"), "plus", |c| c.edit_custom_command(None)).key(Shortcut::NewItem),
        );
        if let Some(id) = selected.as_ref().map(|x| x.id) {
            let delete = MenuItem::new(tr!("Delete Custom Command"), "trash", move |c| c.delete_custom_command(id));
            items.push(delete.section().key(Shortcut::Delete).destructive());
        }
        Some(Menu { header: selected.map(|x| x.name), items })
    }
}

fn icon_menu(chosen: Option<&str>) -> (Menu, usize) {
    let set = |icon: Option<&'static str>| {
        move |c: &mut Core| {
            if let Some(e) = &mut c.commands.editor {
                e.draft.value.icon = icon.map(str::to_owned);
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

pub struct Editor;

impl Screen for Editor {
    fn rows(&self, _: &Core) -> usize {
        0
    }
    fn body(&self, c: &Core) -> Body {
        let Some(editor) = &c.commands.editor else {
            return Body::List { sections: vec![], empty: "".into() };
        };
        let (first, now) = (&editor.first, &editor.draft);
        let check = |id: &str, title: String, hint: String, value: bool| json!({ "id": id, "kind": "check", "title": title, "hint": hint, "value": value });
        let name = json!({
            "id": "name", "kind": "text", "title": tr!("Name & Icon"), "placeholder": tr!("Command name"),
            "label": tr!("Command name"), "hint": "", "value": first.value.name,
            "icon": { "id": super::quicklinks::ICON_MENU, "symbol": now.value.symbol(), "label": tr!("Command icon"),
                      "help": tr!("Choose an icon"), "open": c.header_is_open(super::quicklinks::ICON_MENU) },
        });
        let command = json!({
            "id": "command", "kind": "area", "title": tr!("Command"), "label": tr!("Shell command"), "value": first.value.command,
            "code": true, "note": tr!("Example: %@", "shutdown /l"),
        });
        let folder = json!({
            "id": "folder", "kind": "text", "title": tr!("Run In"), "placeholder": tr!("Home folder"), "label": tr!("Run In"),
            "hint": "", "value": first.value.folder, "button": { "id": "choose", "title": tr!("Choose…") },
            "note": tr!("The folder the command starts in. Leave empty for your home folder."),
        });
        // Each starts from what it was when the form did; a new one is empty.
        let rows = now.arguments.iter().map(|a| {
            let was = first.arguments.iter().find(|f| f.id == a.id);
            json!({ "id": Draft::name_field(a.id), "value": was.map_or("", |a| &a.name),
                    "optional": was.is_some_and(|a| a.is_optional) })
        });
        let arguments = json!({
            "id": "arguments", "kind": "arguments", "title": tr!("Arguments"), "rows": rows.collect::<Vec<_>>(),
            "full": now.arguments.len() >= MAX_ARGUMENTS,
            "words": { "name": tr!("Argument name"), "optional": tr!("Optional"), "remove": tr!("Remove argument"),
                       "add": tr!("Add Argument") },
            "note": if now.arguments.is_empty() {
                tr!("Add up to three, filled in beside the search field before the command runs.")
            } else {
                tr!("Passed to the command in order as $1, $2 …")
            },
        });
        let v = &first.value;
        let options = json!({ "id": "options", "kind": "group", "title": "", "fields": [
            check("root", tr!("Show in root search"), tr!("List this command alongside apps and other commands."), v.in_root_search),
            check("profile", tr!("Load shell environment"),
                  tr!("Loads your PowerShell profile for aliases, functions and PATH. Slower to start."), v.loads_profile),
            check("confirm", tr!("Needs confirmation"), tr!("Ask before running this command."), v.requires_confirmation),
            check("told", tr!("Show confirmation"), tr!("Confirm on screen after the command succeeds."), v.shows_confirmation),
            check("output", tr!("Show output"), tr!("Open a window with everything the command prints."), v.shows_output),
        ]});
        let picked = editor.picked.as_ref().map(|(text, n)| json!({ "field": "folder", "text": text, "n": n, "whole": true }));
        let data = json!({
            "id": format!("command-{}", editor.id), "layout": "rows",
            "columns": [[name, command, folder, arguments, options]],
            "insert": picked, "focus": { "field": now.focused, "n": editor.focus }, "error": now.error, "disabled": false,
        });
        Body::Page { page: "form".into(), data }
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Save Command"))
    }
    fn primary_enabled(&self, c: &Core, _: usize) -> bool {
        c.commands.editor.as_ref().is_some_and(|e| e.draft.can_save())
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
        c.save_custom_command();
    }
    fn leave(&self, c: &mut Core) -> bool {
        c.cancel_custom_command();
        true
    }
    fn header_menu(&self, c: &Core, id: &str) -> Option<(Menu, usize)> {
        let draft = &c.commands.editor.as_ref()?.draft;
        (id == super::quicklinks::ICON_MENU).then(|| icon_menu(draft.value.icon.as_deref()))
    }
    fn form(&self, c: &mut Core, field: &str, value: &Value) {
        if field == "choose" {
            return c.choose_command_folder();
        }
        let Some(e) = &mut c.commands.editor else { return };
        let (text, on) = (value.as_str().unwrap_or_default().to_owned(), value == true);
        let v = &mut e.draft.value;
        match field {
            "name" => v.name = text,
            "command" => v.command = text,
            "folder" => v.folder = Some(text).filter(|t| !t.is_empty()),
            "root" => v.in_root_search = on,
            "profile" => v.loads_profile = on,
            "confirm" => v.requires_confirmation = on,
            "told" => v.shows_confirmation = on,
            "output" => v.shows_output = on,
            "add" => {
                e.draft.add_argument();
                e.focus += 1;
            }
            _ => {
                let mut parts = field.splitn(3, '-').skip(1);
                let id = parts.next().and_then(|id| id.parse::<u64>().ok());
                let Some(a) = e.draft.arguments.iter_mut().find(|a| Some(a.id) == id) else { return };
                match parts.next() {
                    None => a.name = text,
                    Some("optional") => a.is_optional = on,
                    Some(_) => {
                        let id = a.id;
                        e.draft.focused = field.into();
                        e.draft.remove_argument(id);
                        e.focus += 1;
                    }
                }
            }
        }
    }
}
