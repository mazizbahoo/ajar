//! The menu bar of the app in front, menu by menu, or what was searched for in it.

use super::Screen;
use crate::view::{Body, Row, Section};
use crate::Core;
use ajar_core::menu_search::{Item, Target};
use ajar_core::tr;

pub struct Menus;

fn section(title: String, rows: Vec<Row>) -> Section {
    Section { title: Some(tr!("%@ (%@ items)", title, rows.len().to_string())), rows, ..Default::default() }
}

impl Screen for Menus {
    fn rows(&self, c: &Core) -> usize {
        c.menus.count()
    }
    fn body(&self, c: &Core) -> Body {
        let m = &c.menus;
        let row = |item: &Item| Row {
            id: item.id.clone(),
            icon: m.icon.clone(),
            title: item.title.clone(),
            subtitle: Some(if m.is_searching() { item.menu_path() } else { item.submenu_path() }).filter(|p| !p.is_empty()),
            caps: item.keycaps.clone(),
            style: Some("menu"),
            ..Default::default()
        };
        let mut sections: Vec<Section> = vec![];
        if m.is_searching() && m.count() > 0 {
            sections.push(section(tr!("Results"), m.rows().map(row).collect()));
        } else {
            // One menu's items come one after the other, so the order of the rows stays as it is.
            let all: Vec<&Item> = m.rows().collect();
            for menu in all.chunk_by(|a, b| a.menu() == b.menu()) {
                let title = if menu[0].menu().is_empty() { m.target.name().unwrap_or_default() } else { menu[0].menu() };
                sections.push(section(title.into(), menu.iter().map(|i| row(i)).collect()));
            }
        }
        let empty = match &m.target {
            _ if m.refused.is_some() => m.refused.clone().unwrap_or_default(),
            _ if m.is_reading => tr!("Reading menu…"),
            Target::Searchable(name) => tr!("No menu items found in %@", name),
            Target::Excluded(name) => tr!("Menu search is turned off for %@", name),
            Target::Ourselves => tr!("%@ has no menu to search", ajar_core::brand::NAME),
            Target::Menuless(name) => tr!("%@ has no menu bar to search", name),
            Target::Nothing => tr!("No application to search"),
        };
        Body::List { sections, empty: empty.into() }
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Activate Menu Item"))
    }
    fn has_actions(&self, _: &Core, _: usize) -> bool {
        false
    }
    fn query_changed(&self, c: &mut Core) {
        let query = c.palette.query().to_owned();
        c.menus.filter(&query);
    }
    fn activate(&self, c: &mut Core, i: usize) {
        c.press_menu_item(i);
    }
}
