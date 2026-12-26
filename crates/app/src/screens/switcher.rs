//! Every open window, the one used last on top.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, Row, Section};
use crate::Core;
use ajar_core::launcher::Icon;
use ajar_core::palette::Shortcut;
use ajar_core::tr;

pub struct Windows;

impl Screen for Windows {
    fn rows(&self, c: &Core) -> usize {
        c.switch_rows().len()
    }
    fn body(&self, c: &Core) -> Body {
        let rows: Vec<Row> = c
            .switch_rows()
            .into_iter()
            .map(|e| Row {
                id: format!("window:{}", e.window),
                icon: Some(c.icon_of_app(&e.app).unwrap_or_else(|| Icon::plain("macwindow"))),
                title: e.display_title().into(),
                trailing: Some(if e.is_minimized { tr!("%@ · Minimized", e.app_name) } else { e.app_name.clone() }),
                style: Some(if e.is_minimized { "minimized" } else { "window" }),
                ..Default::default()
            })
            .collect();
        let empty = match (c.switcher.is_read(), c.switcher.has_windows()) {
            (false, _) => tr!("Reading windows…"),
            (true, false) => tr!("No open windows"),
            (true, true) => tr!("No windows found"),
        };
        let sections = if rows.is_empty() { vec![] } else { vec![Section { rows, ..Default::default() }] };
        Body::List { sections, empty: empty.into() }
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Switch to Window"))
    }
    fn activate(&self, c: &mut Core, i: usize) {
        c.switch_to(i);
    }
    fn perform(&self, c: &mut Core, shortcut: Shortcut, i: usize) -> bool {
        match shortcut {
            Shortcut::MinimizeWindow => c.minimize_switched(i),
            Shortcut::HideApp => c.hide_switched(i),
            Shortcut::Quit => c.quit_switched(i),
            _ => return false,
        }
        i < self.rows(c)
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let rows = c.switch_rows();
        let e = rows.get(i)?;
        let item = |title: String, symbol: &str, act: fn(&mut Core, usize)| MenuItem::new(title, symbol, move |c| act(c, i));
        let mut items = vec![item(tr!("Switch to Window"), "macwindow", Core::switch_to).caps(&["↵"])];
        if !e.is_minimized {
            items.push(item(tr!("Minimize Window"), "minus.rectangle", Core::minimize_switched).key(Shortcut::MinimizeWindow));
        }
        items.push(item(tr!("Hide Application"), "eye.slash", Core::hide_switched).section().key(Shortcut::HideApp));
        items.push(item(tr!("Quit Application"), "power", Core::quit_switched).key(Shortcut::Quit));
        Some(Menu::new(e.display_title().to_owned(), items))
    }
}
