//! Every item of an app's menu bar as a flat list that can be searched.

use crate::launcher::fuzzy::{score, FuzzyQuery, SearchAlias, SearchRelevance};
use std::collections::HashSet;

pub const MAX_DEPTH: usize = 20;
/// Large enough for the whole bar of a browser.
pub const ITEM_LIMIT: usize = 4_000;
/// What one submenu can add by itself, so that a history can't take all the room.
pub const PER_SUBMENU_LIMIT: usize = 200;
pub const RESULT_LIMIT: usize = 200;
const ARROW: &str = " → ";

/// A menu as it was read, with all it has to say about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub title: String,
    pub is_enabled: bool,
    pub is_hidden: bool,
    pub is_separator: bool,
    pub can_press: bool,
    /// One the app fills only as it opens.
    pub has_submenu: bool,
    pub keycaps: Vec<String>,
    pub children: Vec<Node>,
}
impl Default for Node {
    fn default() -> Self {
        Self {
            title: String::new(),
            is_enabled: true,
            is_hidden: false,
            is_separator: false,
            can_press: true,
            has_submenu: false,
            keycaps: vec![],
            children: vec![],
        }
    }
}
/// The words of a Windows menu item: `Save &As…\tCtrl+Shift+S` is `Save As…` with its shortcut.
pub fn read_label(text: &str) -> (String, Vec<String>) {
    let (title, shortcut) = text.split_once('\t').unwrap_or((text, ""));
    // An underlined letter follows one &, and two are a real one.
    let mut plain = String::new();
    let mut letters = title.chars();
    while let Some(c) = letters.next() {
        plain.extend(if c == '&' { letters.next() } else { Some(c) });
    }
    (plain.trim().into(), keycaps(shortcut))
}
/// `Ctrl+Shift+S` as the caps a row draws, whatever language it is in.
pub fn keycaps(shortcut: &str) -> Vec<String> {
    let text = shortcut.trim();
    if text.is_empty() {
        return vec![];
    }
    // The last key may be the plus itself.
    let (chord, plus) = match text.strip_suffix('+') {
        Some(chord) => (chord.strip_suffix('+').unwrap_or(chord), true),
        None => (text, false),
    };
    let named = |key: &str| {
        let shown = match key.to_lowercase().as_str() {
            "control" | "ctrl" => "Ctrl",
            "alt" => "Alt",
            "shift" => "Shift",
            "enter" | "return" => "↵",
            "backspace" | "bksp" => "⌫",
            "escape" | "esc" => "Esc",
            "up" | "up arrow" => "↑",
            "down" | "down arrow" => "↓",
            "left" | "left arrow" => "←",
            "right" | "right arrow" => "→",
            _ if key.chars().count() == 1 => return key.to_uppercase(),
            _ => key,
        };
        shown.to_owned()
    };
    let keys = chord.split('+').map(str::trim).filter(|k| !k.is_empty());
    keys.map(named).chain(plus.then(|| "+".into())).collect()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub parents: Vec<String>,
    pub keycaps: Vec<String>,
}
impl Item {
    pub fn new(title: &str, parents: &[String], keycaps: Vec<String>) -> Self {
        let id = parents.iter().map(String::as_str).chain([title]).collect::<Vec<_>>().join("\u{1F}");
        Self { id, title: title.into(), parents: parents.into(), keycaps }
    }
    pub fn display_path(&self) -> String {
        self.parents.iter().map(String::as_str).chain([&*self.title]).collect::<Vec<_>>().join(ARROW)
    }
    /// The menu on the bar that it is under.
    pub fn menu(&self) -> &str {
        self.parents.first().map_or("", |m| m)
    }
    pub fn menu_path(&self) -> String {
        self.parents.join(ARROW)
    }
    /// What the heading of its menu has not said yet.
    pub fn submenu_path(&self) -> String {
        self.parents.get(1..).unwrap_or_default().join(ARROW)
    }
    pub fn is_eligible(n: &Node) -> bool {
        n.is_enabled && !n.is_hidden && !n.is_separator && n.can_press && !n.title.trim().is_empty()
    }
    /// The path belongs to all rows under it, so it only matches as written.
    pub fn aliases(&self) -> [SearchAlias; 2] {
        [SearchAlias::name(&self.title), SearchAlias::owner(&self.display_path())]
    }
}

/// The first is the window's own menu, which is the same under every app.
pub fn without_window_menu(roots: &[Node]) -> &[Node] {
    roots.get(1..).unwrap_or_default()
}
/// All that can be pressed, in the order the menus show it. Cut short when `is_over` says so.
pub fn collect(roots: &[Node], is_over: impl FnMut() -> bool) -> Vec<Item> {
    let mut walk = Walk { items: vec![], seen: HashSet::new(), is_over };
    walk.visit(roots, &mut vec![], 0);
    walk.items
}
struct Walk<F> {
    items: Vec<Item>,
    seen: HashSet<String>,
    is_over: F,
}
impl<F: FnMut() -> bool> Walk<F> {
    fn visit(&mut self, nodes: &[Node], trail: &mut Vec<String>, depth: usize) {
        if depth >= MAX_DEPTH {
            return;
        }
        let mut leaves = 0;
        for n in nodes {
            if (self.is_over)() || self.items.len() >= ITEM_LIMIT {
                return;
            }
            if n.children.is_empty() {
                // The bar itself is no submenu.
                if (depth == 0 || leaves < PER_SUBMENU_LIMIT) && !n.has_submenu && Item::is_eligible(n) {
                    let item = Item::new(&n.title, trail, n.keycaps.clone());
                    if self.seen.insert(item.id.clone()) {
                        self.items.push(item);
                        leaves += 1;
                    }
                }
                continue;
            }
            let is_named = !n.title.trim().is_empty();
            if is_named {
                trail.push(n.title.clone());
            }
            self.visit(&n.children, trail, depth + 1);
            if is_named {
                trail.pop();
            }
        }
    }
}

/// Places in `items`, the best match first.
pub fn rank(items: &[Item], query: &str) -> Vec<usize> {
    let whole = FuzzyQuery::new(query);
    if whole.is_empty() {
        return vec![];
    }
    let terms: Vec<FuzzyQuery> = query.split_whitespace().map(FuzzyQuery::new).collect();
    let mut found: Vec<_> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let quality = SearchRelevance::quality(&whole, &item.aliases());
            let by_terms: i64 = terms.iter().filter_map(|t| score(t, &item.title)).sum();
            (quality.is_some() || by_terms > 0).then(|| (quality, by_terms, item.display_path().to_lowercase(), i))
        })
        .collect();
    // One without a quality comes after all that have one.
    found.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then_with(|| (&a.2, a.3).cmp(&(&b.2, b.3))));
    found.into_iter().take(RESULT_LIMIT).map(|f| f.3).collect()
}

/// What Search Menu Bar Items was opened on.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Target {
    Searchable(String),
    Excluded(String),
    Ourselves,
    /// It has no menu bar.
    Menuless(String),
    #[default]
    Nothing,
}
impl Target {
    pub fn classify(app: Option<&str>, is_self: bool, has_menu_bar: bool, is_excluded: bool) -> Self {
        match app.map(str::to_owned) {
            None => Self::Nothing,
            Some(_) if is_self => Self::Ourselves,
            Some(name) if is_excluded => Self::Excluded(name),
            Some(name) if !has_menu_bar => Self::Menuless(name),
            Some(name) => Self::Searchable(name),
        }
    }
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Searchable(n) | Self::Excluded(n) | Self::Menuless(n) => Some(n),
            _ => None,
        }
    }
}
