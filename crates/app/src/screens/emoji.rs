//! The emoji and symbol picker: a grid in sections, whose ↑ and ↓ move by the row that is seen.

use super::Screen;
use crate::menu::{Menu, MenuItem};
use crate::view::{Body, HeaderButton, Row, Section};
use crate::Core;
use ajar_core::emoji::{horizontal_move, Entry, Filter, Zoom};
use ajar_core::grid::Grid;
use ajar_core::launcher::Icon;
use ajar_core::palette::Shortcut;
use ajar_core::tr;

const FILTER: &str = "emojiFilter";

fn entry(c: &Core, i: usize) -> Option<Entry> {
    let at = *c.emoji_sections().iter().flat_map(|s| &s.1).nth(i)?;
    Some(c.emoji.index.as_ref()?.entries[at].clone())
}

pub struct EmojiGrid;

impl Screen for EmojiGrid {
    fn rows(&self, c: &Core) -> usize {
        c.emoji_sections().iter().map(|s| s.1.len()).sum()
    }
    fn body(&self, c: &Core) -> Body {
        let tone = c.emoji_tone();
        let Some(index) = &c.emoji.index else {
            return Body::Grid { sections: vec![], empty: tr!("Loading emoji…"), columns: c.emoji_columns() };
        };
        let cell = |i: &usize| {
            let e = &index.entries[*i];
            Row { id: e.name.clone(), title: e.display(tone), ..Default::default() }
        };
        let format = c.number_format();
        let section = |(title, entries): (String, Vec<usize>)| Section {
            title: Some(title),
            subtitle: Some(format.localized(&ajar_core::calc::format::grouped(&entries.len().to_string()))),
            rows: entries.iter().map(cell).collect(),
            ..Default::default()
        };
        Body::Grid {
            sections: c.emoji_sections().into_iter().map(section).collect(),
            empty: tr!("No emoji found"),
            columns: c.emoji_columns(),
        }
    }
    fn primary(&self, c: &Core, _: usize) -> Option<String> {
        Some(c.target_name().map_or_else(|| tr!("Paste"), |t| tr!("Paste to %@", t)))
    }
    fn click_selects(&self, _: &Core, _: usize) -> bool {
        true
    }
    fn activate(&self, c: &mut Core, i: usize) {
        if let Some(e) = entry(c, i) {
            c.paste_emoji(&e);
        }
    }
    fn secondary(&self, c: &mut Core, i: usize) -> bool {
        entry(c, i).map(|e| c.copy_emoji(&e)).is_some()
    }
    fn paste_keeping_open(&self, c: &mut Core, i: usize) -> bool {
        entry(c, i).map(|e| c.paste_emoji_keeping_open(&e)).is_some()
    }
    fn perform(&self, c: &mut Core, s: Shortcut, i: usize) -> bool {
        s == Shortcut::Pin && entry(c, i).map(|e| c.toggle_emoji_pin(&e.glyph)).is_some()
    }
    fn reorder(&self, c: &mut Core, delta: isize, i: usize) -> Option<bool> {
        Some(entry(c, i).is_some_and(|e| c.move_emoji_pin(&e.glyph, delta)))
    }
    fn step(&self, c: &Core, delta: isize, horizontal: bool, from: usize) -> Option<usize> {
        let counts: Vec<usize> = c.emoji_sections().iter().map(|s| s.1.len()).collect();
        if horizontal {
            return horizontal_move(from, delta, counts.iter().sum());
        }
        let grid = Grid::new(counts, c.emoji_columns());
        Some(if delta > 0 { grid.down(from) } else { grid.up(from) })
    }
    fn actions(&self, c: &Core, i: usize) -> Option<Menu> {
        let e = entry(c, i)?;
        let pins = c.emoji_pins();
        let pin = pins.iter().position(|p| c.emoji.index.as_ref().is_some_and(|i| i.entries[*p].glyph == e.glyph));
        let icon = c.target_icon();
        let run = |title: String, symbol: &str, act: fn(&mut Core, &Entry)| {
            let e = e.clone();
            MenuItem::new(title, symbol, move |c| act(c, &e))
        };
        let pin_title = match (pin.is_some(), e.category.is_symbols()) {
            (false, false) => tr!("Pin Emoji"),
            (false, true) => tr!("Pin Symbol"),
            (true, false) => tr!("Unpin Emoji"),
            (true, true) => tr!("Unpin Symbol"),
        };
        let mut items = vec![
            run(self.primary(c, i)?, "doc.on.clipboard", Core::paste_emoji).icon(icon.clone()).caps(&["↵"]),
            run(tr!("Copy to Clipboard"), "doc.on.doc", Core::copy_emoji).caps(&["Ctrl", "↵"]),
            run(tr!("Paste and Keep Window Open"), "macwindow", Core::paste_emoji_keeping_open).icon(icon).caps(&["Alt", "↵"]),
            run(pin_title, if pin.is_some() { "pin.slash" } else { "pin" }, |c, e| c.toggle_emoji_pin(&e.glyph))
                .section()
                .key(Shortcut::Pin),
        ];
        if let Some(at) = pin {
            let up = run(tr!("Move Up in Pinned"), "arrow.up", |c, e| {
                c.move_emoji_pin(&e.glyph, -1);
            });
            let down = run(tr!("Move Down in Pinned"), "arrow.down", |c, e| {
                c.move_emoji_pin(&e.glyph, 1);
            });
            items.push(up.caps(&["Ctrl", "Alt", "↑"]).enabled(at > 0));
            items.push(down.caps(&["Ctrl", "Alt", "↓"]).enabled(at + 1 < pins.len()));
        }
        let zoom = |title: String, symbol: &str, key: &str, zoom: Zoom| {
            MenuItem::new(title, symbol, move |c| c.zoom_emoji(zoom)).caps(&["Ctrl", key]).enabled(c.emoji_can_zoom(zoom))
        };
        items.push(zoom(tr!("Actual Size"), "magnifyingglass", "0", Zoom::ActualSize).section());
        items.push(zoom(tr!("Zoom In"), "plus.magnifyingglass", "+", Zoom::In));
        items.push(zoom(tr!("Zoom Out"), "minus.magnifyingglass", "-", Zoom::Out));
        Some(Menu::new(e.title(), items))
    }
    fn header_buttons(&self, c: &Core) -> Vec<HeaderButton> {
        let filter = c.emoji_filter();
        vec![HeaderButton {
            id: FILTER,
            title: filter.title(),
            icon: Some(Icon::symbol(filter.symbol())),
            help: tr!("Filter by category  Ctrl P"),
            open: c.header_is_open(FILTER),
        }]
    }
    fn header_menu(&self, c: &Core, _: &str) -> Option<(Menu, usize)> {
        let all = Filter::all();
        let light = all.iter().position(|f| *f == c.emoji_filter()).unwrap_or(0);
        let item = |(i, f): (usize, Filter)| {
            let item = MenuItem::new(f.title(), f.symbol(), move |c| c.palette.set_filter(f.raw()));
            if i == 1 { item.section() } else { item }
        };
        Some((Menu { header: None, items: all.into_iter().enumerate().map(item).collect() }, light))
    }
}
