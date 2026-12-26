//! Every file an app would leave behind, ticked unless it has to stay.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::uninstall::State;
use crate::view::{Body, Check, Row, Section};
use crate::Core;
use ajar_core::launcher::Icon;
use ajar_core::palette::Shortcut;
use ajar_core::text::file_size;
use ajar_core::tr;
use ajar_core::uninstall::Candidate;

pub struct Uninstall;

fn rows(c: &Core) -> Vec<&Candidate> {
    let query = c.palette.query().trim().to_lowercase();
    let is_wanted = |f: &&Candidate| f.name.to_lowercase().contains(&query) || f.location.to_lowercase().contains(&query);
    c.uninstall.plan().map(|p| p.candidates.iter().filter(is_wanted).collect()).unwrap_or_default()
}
fn path(c: &Core, i: usize) -> Option<String> {
    rows(c).get(i).map(|f| f.path.clone())
}

impl Screen for Uninstall {
    fn rows(&self, c: &Core) -> usize {
        rows(c).len()
    }
    fn body(&self, c: &Core) -> Body {
        let Some(plan) = c.uninstall.plan() else {
            // Nothing is said while it searches: that takes milliseconds, and words would only flash.
            let said = if let State::Failed(why) = &c.uninstall.state { why.clone() } else { String::new() };
            return Body::List { sections: vec![], empty: said.into() };
        };
        let row = |f: &&Candidate| Row {
            id: f.path.clone(),
            icon: Some(Icon::file(f.path.clone())),
            title: f.name.clone(),
            subtitle: Some(f.location.clone()),
            note: f.evidence.label(),
            trailing: f.size.map(|s| s.text()),
            check: Some(Check { on: plan.is_checked(&f.path), locked: f.protection.reason() }),
            style: Some("file-check"),
            ..Default::default()
        };
        let rows: Vec<Row> = rows(c).iter().map(row).collect();
        let empty = if c.palette.query().trim().is_empty() { tr!("Nothing left to remove") } else { tr!("No matching files") };
        let (of, all) = (plan.checked().len().to_string(), plan.removable().to_string());
        let title = tr!("%@ of %@ files selected · %@", of, all, file_size(plan.bytes()));
        let sections = if rows.is_empty() { vec![] } else { vec![Section { title: Some(title), rows, ..Default::default() }] };
        Body::List { sections, empty: empty.into() }
    }
    fn primary(&self, _: &Core, _: usize) -> Option<String> {
        Some(tr!("Uninstall Application"))
    }
    fn primary_destructive(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn double_click(&self, c: &mut Core, i: usize) {
        self.secondary(c, i);
    }
    /// Takes what is ticked, not the highlighted row.
    fn activate(&self, c: &mut Core, _: usize) {
        c.perform_uninstall();
    }
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        let Some(path) = rows(c).get(i).filter(|f| !f.is_locked()).map(|f| f.path.clone()) else { return false };
        c.toggle_uninstall(&path);
        true
    }
    fn perform(&self, c: &mut Core, shortcut: Shortcut, i: usize) -> bool {
        let Some(path) = path(c, i) else { return false };
        match shortcut {
            Shortcut::CopyName => c.copy_uninstall_path(&path),
            Shortcut::RevealItem => c.reveal_uninstall_item(&path),
            Shortcut::ItemInfo => c.show_uninstall_info(&path),
            _ => return false,
        }
        true
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let rows = rows(c);
        let f = *rows.get(i)?;
        let act = |s: Shortcut| {
            move |c: &mut Core| {
                Uninstall.perform(c, s, i);
            }
        };
        let mut items = vec![];
        if c.uninstall.can_confirm() {
            items.push(MenuItem::new(tr!("Uninstall Application"), "trash", Core::perform_uninstall).caps(&["↵"]).destructive());
        }
        if !f.is_locked() {
            let is_on = c.uninstall.plan().is_some_and(|p| p.is_checked(&f.path));
            let (title, symbol) = if is_on { (tr!("Unselect File"), "circle") } else { (tr!("Select File"), "checkmark.circle") };
            let toggle = move |c: &mut Core| {
                Uninstall.secondary(c, i);
            };
            items.push(MenuItem::new(title, symbol, toggle).section().caps(&["Ctrl", "↵"]));
        }
        items.push(MenuItem::new(tr!("Copy Path"), "doc.on.clipboard", act(Shortcut::CopyName)).section().key(Shortcut::CopyName));
        items.push(MenuItem::new(tr!("Show in Explorer"), "folder", act(Shortcut::RevealItem)).key(Shortcut::RevealItem));
        items.push(MenuItem::new(tr!("Show Properties"), "info.circle", act(Shortcut::ItemInfo)).key(Shortcut::ItemInfo));
        let header = c.uninstall.app.as_ref().map_or_else(|| f.name.clone(), |a| a.name.clone());
        Some(Menu::new(header, items))
    }
}
