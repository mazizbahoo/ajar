//! Pop-over menus: their rows, their search and how a row runs.

use crate::Core;
use ajar_core::launcher::{fuzzy, Icon};
use ajar_core::palette::{windows_keys, Shortcut};
use serde::Serialize;
use std::sync::Arc;

pub type Action = Arc<dyn Fn(&mut Core) + Send + Sync>;

#[derive(Clone)]
pub struct MenuItem {
    pub title: String,
    pub symbol: String,
    /// Drawn in the glyph's place where there is one: the app a paste goes to.
    pub icon: Option<Icon>,
    /// What the row would yield, written beside its title.
    pub detail: Option<String>,
    pub caps: Vec<String>,
    pub starts_section: bool,
    pub section_title: Option<String>,
    pub destructive: bool,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub submenu: Option<Arc<Menu>>,
    pub action: Action,
}

impl MenuItem {
    pub fn new(title: impl Into<String>, symbol: &str, action: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        Self {
            title: title.into(),
            symbol: symbol.into(),
            icon: None,
            detail: None,
            caps: vec![],
            starts_section: false,
            section_title: None,
            destructive: false,
            enabled: true,
            checked: None,
            submenu: None,
            action: Arc::new(action),
        }
    }
    pub fn key(mut self, s: Shortcut) -> Self {
        self.caps = windows_keys::caps(s);
        self
    }
    pub fn caps(mut self, caps: &[&str]) -> Self {
        self.caps = caps.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn icon(mut self, icon: Option<Icon>) -> Self {
        self.icon = icon;
        self
    }
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
    pub fn section(mut self) -> Self {
        self.starts_section = true;
        self
    }
    pub fn titled_section(mut self, title: &str) -> Self {
        self.starts_section = true;
        self.section_title = Some(title.into());
        self
    }
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }
    pub fn submenu(mut self, menu: Menu) -> Self {
        self.submenu = Some(Arc::new(menu));
        self
    }
}

#[derive(Clone, Default)]
pub struct Menu {
    pub header: Option<String>,
    pub items: Vec<MenuItem>,
}

impl Menu {
    pub fn new(header: impl Into<String>, items: Vec<MenuItem>) -> Self {
        Self { header: Some(header.into()), items }
    }
    /// The rows a query keeps, with the section each one belongs to, and the best match's place.
    pub fn matching(&self, query: &str) -> (Menu, Option<usize>) {
        let query = query.trim();
        if query.is_empty() {
            return (self.clone(), None);
        }
        let needle = fuzzy::FuzzyQuery::new(query);
        let (mut items, mut best) = (vec![], None::<(usize, i64)>);
        let (mut section, mut title) = (0, None);
        let mut last = None;
        for item in &self.items {
            if item.starts_section {
                section += 1;
                title = item.section_title.clone();
            }
            let Some(score) = fuzzy::score(&needle, &item.title) else {
                continue;
            };
            let mut item = item.clone();
            item.starts_section = last != Some(section);
            item.section_title = title.clone().filter(|_| item.starts_section);
            last = Some(section);
            if best.is_none_or(|b| score > b.1) {
                best = Some((items.len(), score));
            }
            items.push(item);
        }
        (Menu { header: self.header.clone(), items }, best.map(|b| b.0))
    }
    pub fn at(&self, path: &[usize]) -> Option<Menu> {
        let mut menu = self.clone();
        for i in path {
            let item = menu.items.get(*i)?.clone();
            menu = (**item.submenu.as_ref().filter(|_| item.enabled)?).clone();
        }
        Some(menu)
    }
    pub fn first_selectable(&self) -> usize {
        self.items.iter().position(|i| i.enabled).unwrap_or(0)
    }
}

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    title: String,
    symbol: String,
    icon: Option<Icon>,
    detail: Option<String>,
    caps: Vec<String>,
    starts_section: bool,
    section_title: Option<String>,
    destructive: bool,
    enabled: bool,
    checked: Option<bool>,
    submenu: bool,
}
impl From<&MenuItem> for ItemView {
    fn from(i: &MenuItem) -> Self {
        Self {
            title: i.title.clone(),
            symbol: i.symbol.clone(),
            icon: i.icon.clone(),
            detail: i.detail.clone(),
            caps: i.caps.clone(),
            starts_section: i.starts_section,
            section_title: i.section_title.clone(),
            destructive: i.destructive,
            enabled: i.enabled,
            checked: i.checked,
            submenu: i.submenu.is_some(),
        }
    }
}
