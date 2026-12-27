//! What a running command shows, as its host tells it, and what of it a search leaves.

use crate::launcher::fuzzy::{FuzzyQuery, SearchAlias, SearchRelevance};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenKind {
    #[default]
    Blank,
    List,
    Grid,
    Detail,
    Form,
    MenuBar,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub key: u64,
    pub title: String,
    /// As the host names a picture.
    pub icon: Value,
    pub is_destructive: bool,
    /// It hands over the form's values.
    pub submits: bool,
    pub keys: Option<Keys>,
    pub submenu: Option<Panel>,
    pub is_loading: bool,
    /// The extension wants to hear when its submenu opens.
    pub hears_opening: bool,
}
/// A chord as this PC's keyboard has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub key: String,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Panel {
    pub title: Option<String>,
    pub sections: Vec<(Option<String>, Vec<Action>)>,
}
impl Panel {
    /// In the order they are shown. The first one is Enter's, the second Ctrl Enter's.
    pub fn actions(&self) -> impl Iterator<Item = &Action> {
        self.sections.iter().flat_map(|(_, all)| all)
    }
    /// Also inside submenus.
    pub fn with_keys(&self, pressed: &Keys) -> Option<&Action> {
        self.actions().find_map(|a| match &a.submenu {
            _ if a.keys.as_ref() == Some(pressed) => Some(a),
            Some(menu) => menu.with_keys(pressed),
            None => None,
        })
    }
    pub fn read(v: &Value) -> Option<Self> {
        let sections = v["sections"].as_array()?.iter();
        Some(Self {
            title: text(&v["title"]),
            sections: sections.map(|s| (text(&s["title"]), array(&s["items"]).filter_map(Action::parse).collect())).collect(),
        })
    }
}
impl Action {
    fn parse(v: &Value) -> Option<Self> {
        Some(Self {
            key: v["key"].as_u64()?,
            title: text(&v["title"]).unwrap_or_default(),
            icon: v["icon"].clone(),
            is_destructive: v["destructive"] == true,
            submits: v["submits"] == true,
            keys: Keys::read(&v["shortcut"]),
            submenu: v["submenu"].is_array().then(|| Panel::read(&json!({ "sections": v["submenu"] }))).flatten(),
            is_loading: v["loading"] == true,
            hears_opening: v["opens"] == true,
        })
    }
}
impl Keys {
    pub fn read(v: &Value) -> Option<Self> {
        let has = |m: &str| array(&v["modifiers"]).any(|x| x == m);
        Some(Self { ctrl: has("ctrl"), alt: has("alt"), shift: has("shift"), win: has("win"), key: v["key"].as_str()?.to_lowercase() })
    }
    /// From what the browser calls a key.
    pub fn pressed(ctrl: bool, alt: bool, shift: bool, key: &str) -> Self {
        let key = match key {
            "ArrowUp" => "up".into(),
            "ArrowDown" => "down".into(),
            "ArrowLeft" => "left".into(),
            "ArrowRight" => "right".into(),
            " " => "space".into(),
            // With Shift the browser names what is typed; an extension names the key.
            ">" => ".".into(),
            "<" => ",".into(),
            "?" => "/".into(),
            "_" => "-".into(),
            "+" => "=".into(),
            "{" => "[".into(),
            "}" => "]".into(),
            k => k.to_lowercase(),
        };
        Self { ctrl, alt, shift, win: false, key }
    }
    pub fn caps(&self) -> Vec<String> {
        let named = match self.key.as_str() {
            "up" => "↑".into(),
            "down" => "↓".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            "enter" => "↵".into(),
            "space" => "Space".into(),
            "tab" => "Tab".into(),
            "backspace" => "Backspace".into(),
            "delete" => "Del".into(),
            k => k.to_uppercase(),
        };
        let mods = [(self.win, "Win"), (self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")];
        mods.iter().filter(|(on, _)| *on).map(|(_, m)| m.to_string()).chain([named]).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub key: u64,
    /// The extension's own name for it.
    pub id: String,
    pub title: String,
    pub quick_look: Option<String>,
    pub actions: Option<Panel>,
    /// Its picture, words and accessories, for the interface to draw.
    pub drawn: Value,
    /// Shown beside the list while it is highlighted.
    pub detail: Value,
    fields: Vec<SearchAlias>,
}
impl Item {
    fn parse(mut v: Value) -> Option<Self> {
        let key = v["key"].as_u64()?;
        let title = text(&v["title"]).unwrap_or_default();
        let mut fields = vec![SearchAlias::name(&title)];
        fields.extend(text(&v["subtitle"]).iter().map(|s| SearchAlias::owner(s)));
        fields.extend(array(&v["keywords"]).filter_map(Value::as_str).map(SearchAlias::owner));
        let actions = Panel::read(&v["actions"]);
        let all = v.as_object_mut()?;
        let detail = all.remove("detail").unwrap_or_default();
        all.remove("actions");
        all.remove("keywords");
        Some(Self { key, id: text(&v["id"]).unwrap_or_default(), title, quick_look: text(&v["quickLook"]), actions, detail, drawn: v, fields })
    }
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShownSection {
    pub title: Option<String>,
    pub subtitle: Option<String>,
    pub items: Vec<Arc<Item>>,
    /// Of a grid: how many columns, and how its cells look.
    pub shape: Value,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: String,
    pub title: String,
    pub icon: Value,
    pub section: Option<String>,
}

/// The screen on top of a command.
#[derive(Debug, Clone, Default)]
pub struct Screen {
    /// Its number: another one is another screen.
    pub id: u64,
    pub depth: usize,
    pub kind: ScreenKind,
    pub key: Option<u64>,
    pub title: Option<String>,
    pub is_loading: bool,
    pub actions: Option<Panel>,
    /// Everything it was told with, but its items.
    pub told: Value,
    items: HashMap<u64, Arc<Item>>,
    sections: Vec<ShownSection>,
}
impl Screen {
    /// The next message of the same command, which leaves out the items that stayed as they were.
    pub fn told(&mut self, mut v: Value) {
        let fresh = v.as_object_mut().and_then(|o| o.remove("items")).unwrap_or_default();
        let id = v["screen"].as_u64().unwrap_or_default();
        if id != self.id {
            self.items.clear();
        }
        let Value::Array(fresh) = fresh else { return self.settle(v, id) };
        self.items.extend(fresh.into_iter().filter_map(Item::parse).map(|i| (i.key, Arc::new(i))));
        self.settle(v, id);
    }
    fn settle(&mut self, v: Value, id: u64) {
        self.id = id;
        self.depth = v["depth"].as_u64().unwrap_or_default() as usize;
        self.kind = match v["kind"].as_str() {
            Some("list") => ScreenKind::List,
            Some("grid") => ScreenKind::Grid,
            Some("detail") => ScreenKind::Detail,
            Some("form") => ScreenKind::Form,
            Some("menu-bar") => ScreenKind::MenuBar,
            _ => ScreenKind::Blank,
        };
        self.key = v["key"].as_u64();
        self.title = text(&v["title"]);
        self.is_loading = v["loading"] == true;
        self.actions = Panel::read(&v["actions"]);
        self.sections = array(&v["sections"])
            .map(|s| ShownSection {
                title: text(&s["title"]),
                subtitle: text(&s["subtitle"]),
                items: array(&s["items"]).filter_map(|k| self.items.get(&k.as_u64()?).cloned()).collect(),
                shape: shape(s, &v["shape"]),
            })
            .collect();
        let named: HashSet<u64> = self.sections.iter().flat_map(|s| &s.items).map(|i| i.key).collect();
        self.items.retain(|k, _| named.contains(k));
        self.told = v;
    }
    pub fn has_search(&self) -> bool {
        matches!(self.kind, ScreenKind::List | ScreenKind::Grid)
    }
    /// Whether typing narrows the items here, and not in the extension.
    pub fn filters(&self) -> bool {
        self.told["search"]["filters"] == true
    }
    pub fn is_empty(&self) -> bool {
        self.sections.iter().all(|s| s.items.is_empty())
    }
    /// What the query leaves. Best match first within a section, and the section with the best one first,
    /// unless the extension wants its own order kept.
    pub fn shown(&self, query: &str) -> Vec<ShownSection> {
        let query = FuzzyQuery::new(query.trim());
        if query.is_empty() || !self.filters() {
            return self.sections.clone();
        }
        let mut all: Vec<(i64, ShownSection)> = vec![];
        for s in &self.sections {
            let mut found: Vec<_> = s.items.iter().filter_map(|i| Some((SearchRelevance::quality(&query, &i.fields)?, i))).collect();
            found.sort_by_key(|(q, _)| -q);
            if let Some((best, _)) = found.first() {
                all.push((*best, ShownSection { items: found.iter().map(|(_, i)| (*i).clone()).collect(), ..s.clone() }));
            }
        }
        if self.told["search"]["keepsOrder"] != true {
            all.sort_by_key(|(best, _)| -best);
        }
        all.into_iter().map(|(_, s)| s).collect()
    }
    /// Of the dropdown in the search bar.
    pub fn choices(&self) -> Vec<Choice> {
        let sections = array(&self.told["search"]["dropdown"]["sections"]);
        sections
            .flat_map(|s| {
                let section = text(&s["title"]);
                array(&s["items"]).filter_map(move |o| {
                    Some(Choice {
                        value: o["value"].as_str()?.into(),
                        title: text(&o["title"]).unwrap_or_default(),
                        icon: o["icon"].clone(),
                        section: section.clone(),
                    })
                })
            })
            .collect()
    }
    /// Every file and address it draws, which is all that is ever served to it.
    pub fn draws(&self, source: &str) -> bool {
        let of = |v| names(v, source, &["file", "url", "of"]);
        of(&self.told) || self.items.values().any(|i| of(&i.drawn) || of(&i.detail))
    }
    /// Every address it shows as a link, which is all that a click may open.
    pub fn leads_to(&self, url: &str) -> bool {
        let of = |v| names(v, url, &["target"]);
        of(&self.told) || self.items.values().any(|i| of(&i.detail))
    }
}
/// Its own, or else the grid's.
fn shape(section: &Value, all: &Value) -> Value {
    if !all.is_object() {
        return Value::Null;
    }
    let pick = |k: &str| [&section[k], &all[k]].into_iter().find(|v| !v.is_null()).cloned();
    let made: Map<_, _> = ["columns", "aspect", "fit", "inset"].iter().filter_map(|k| Some((k.to_string(), pick(k)?))).collect();
    Value::Object(made)
}
fn names(v: &Value, source: &str, keys: &[&str]) -> bool {
    match v {
        Value::Object(o) => o.iter().any(|(k, v)| match (k.as_str(), v) {
            // What stands in it is only found when it is drawn.
            ("markdown", Value::String(s)) => s.contains(source),
            (k, Value::String(s)) => keys.contains(&k) && s == source,
            (_, v) => names(v, source, keys),
        }),
        Value::Array(a) => a.iter().any(|v| names(v, source, keys)),
        _ => false,
    }
}
fn text(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}
fn array(v: &Value) -> std::slice::Iter<'_, Value> {
    v.as_array().map(Vec::as_slice).unwrap_or_default().iter()
}
