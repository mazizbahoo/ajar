//! Search Menu Bar Items: whatever stands on the menus of the app in front, by name.

use crate::dialog::{Dialog, Tone};
use crate::Core;
use ajar_core::launcher::Icon;
use ajar_core::menu_search::{collect, rank, without_window_menu, Item, Target};
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::tr;
use ajar_platform::FrontApp;

const SYMBOL: &str = "menubar.rectangle";

/// Read anew each time the list opens and gone as soon as it closes.
#[derive(Default)]
pub struct MenuSearch {
    is_open: bool,
    /// Counts the times it was opened, so that no earlier answer is taken for this one's.
    opened: u64,
    /// The app that was in front then. Nothing is ever pressed in another one.
    app: Option<FrontApp>,
    pub icon: Option<Icon>,
    pub target: Target,
    pub is_reading: bool,
    /// Why its menus can't be read.
    pub refused: Option<String>,
    items: Vec<Item>,
    /// Places in `items`, for the text they were found for.
    found: Option<(String, Vec<usize>)>,
}
impl MenuSearch {
    pub fn is_searching(&self) -> bool {
        self.found.is_some()
    }
    pub fn count(&self) -> usize {
        self.found.as_ref().map_or(self.items.len(), |f| f.1.len())
    }
    pub fn get(&self, i: usize) -> Option<&Item> {
        self.items.get(self.found.as_ref().map_or(Some(i), |f| f.1.get(i).copied())?)
    }
    pub fn rows(&self) -> impl Iterator<Item = &Item> {
        (0..self.count()).filter_map(|i| self.get(i))
    }
    pub(crate) fn filter(&mut self, query: &str) {
        let query = query.trim();
        self.found = (!query.is_empty()).then(|| (query.to_owned(), rank(&self.items, query)));
    }
}

impl Core {
    pub fn search_menus(&mut self) {
        if self.defaults.bool(Key::NavigationEnabled) {
            self.toggle_palette(Some(PaletteMode::MenuSearch));
        }
    }
    pub(crate) fn sync_menus(&mut self) {
        let is_open = self.palette.is_visible() && self.palette.mode() == PaletteMode::MenuSearch;
        if is_open == self.menus.is_open {
            return;
        }
        let opened = self.menus.opened + 1;
        self.menus = MenuSearch { is_open, opened, ..Default::default() };
        if !is_open {
            return;
        }
        let app = self.paste_target();
        let excluded = self.defaults.list(Key::MenuSearchDisabledApps);
        let name = self.target_name();
        let is_excluded = app.as_ref().is_some_and(|a| excluded.contains(&a.identity));
        self.menus.icon = app.as_ref().and_then(|a| self.icon_of_app(&a.identity));
        self.menus.target = Target::classify(name.as_deref(), false, true, is_excluded);
        self.menus.app = app.clone();
        // The menus of an app that is left out are not even read.
        let (Some(app), Target::Searchable(name)) = (app, self.menus.target.clone()) else { return };
        self.menus.is_reading = true;
        let shows_window_menu = self.defaults.bool(Key::MenuSearchShowsAppleMenu);
        self.background(
            move |p| {
                let roots = p.menus(app.window)?;
                let has_menu_bar = !without_window_menu(&roots).is_empty();
                let shown = if shows_window_menu { &roots } else { without_window_menu(&roots) };
                Ok((has_menu_bar || shows_window_menu, collect(shown, || false)))
            },
            move |c, read: Result<_, ajar_platform::Error>| {
                if c.menus.opened != opened {
                    return;
                }
                c.menus.is_reading = false;
                match read {
                    Ok((has_menu_bar, items)) => {
                        c.menus.target = Target::classify(Some(&name), false, has_menu_bar, false);
                        c.menus.items = items;
                        let query = c.palette.query().to_owned();
                        c.menus.filter(&query);
                    }
                    Err(e) => c.menus.refused = Some(e.0),
                }
            },
        );
    }
    /// Found again by its path first, for the menu may have changed since it was read.
    pub fn press_menu_item(&mut self, i: usize) {
        let (Some(item), Some(app)) = (self.menus.get(i).cloned(), self.menus.app.clone()) else { return };
        let name = self.menus.target.name().unwrap_or_default().to_owned();
        // The app the item belongs to comes to the front itself.
        self.hide_palette(false);
        self.background(
            move |p| {
                let is_there = p.open_windows().iter().any(|w| w.window == app.window);
                (is_there.then(|| p.press_menu_item(app.window, &item)), item)
            },
            move |c, (done, item)| {
                let (title, message) = match done {
                    Some(Ok(true)) => return,
                    None => (tr!("Couldn't Activate Menu Item"), tr!("%@ is no longer running.", name)),
                    Some(Ok(false)) => (
                        tr!("Couldn't Activate “%@”", item.title),
                        tr!("Its menu changed before the press landed. Search again and retry."),
                    ),
                    Some(Err(e)) => (tr!("Couldn't Activate “%@”", item.title), e.0),
                };
                c.ask(Dialog::notice(title, message, SYMBOL, Tone::Danger), |_, _, _| {});
            },
        );
    }
}
