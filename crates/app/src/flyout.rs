//! The panel an icon in the notification area opens: a menu whose first rows can show more than words.
//! Its window is there only while it is open.

use crate::Core;
use serde_json::{json, Value};

/// Which icon it hangs from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Usage,
    Calendar,
}
type Act = Box<dyn Fn(&mut Core) + Send + Sync>;

/// One line of it.
pub enum Row {
    /// Drawn by the page as it is.
    Card(Value),
    Heading(String),
    Separator,
    Item(Item),
}
pub struct Item {
    title: String,
    sub: Option<String>,
    is_on: bool,
    items: Vec<Row>,
    act: Option<Act>,
    stays: bool,
    symbol: Option<&'static str>,
    /// Paints the symbol. Empty is a calendar without a colour.
    color: Option<String>,
    /// Also chosen by this key.
    key: Option<&'static str>,
}
impl Item {
    pub fn new(title: impl Into<String>, act: impl Fn(&mut Core) + Send + Sync + 'static) -> Self {
        Self { act: Some(Box::new(act)), ..Self::says(title) }
    }
    /// Only tells something.
    pub fn says(title: impl Into<String>) -> Self {
        Self { title: title.into(), sub: None, is_on: false, items: vec![], act: None, stays: false, symbol: None, color: None, key: None }
    }
    pub fn more(title: impl Into<String>, items: Vec<Row>) -> Self {
        Self { items, ..Self::says(title) }
    }
    pub fn sub(mut self, sub: String) -> Self {
        self.sub = Some(sub);
        self
    }
    pub fn icon(mut self, symbol: &'static str, color: Option<String>) -> Self {
        (self.symbol, self.color) = (Some(symbol), color);
        self
    }
    pub fn key(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }
    pub fn on(mut self, on: bool) -> Self {
        self.is_on = on;
        self
    }
    /// The panel stays, for what it does shows in it.
    pub fn stays(mut self) -> Self {
        self.stays = true;
        self
    }
}

#[derive(Default)]
pub struct Flyout {
    open: Option<Kind>,
    told: Value,
    closed_at: f64,
}

/// Finds an item by its places, as `2.0`.
fn find<'a>(rows: &'a [Row], path: &str) -> Option<&'a Item> {
    let (first, rest) = path.split_once('.').map_or((path, None), |(f, r)| (f, Some(r)));
    let Row::Item(item) = rows.get(first.parse::<usize>().ok()?)? else { return None };
    rest.map_or(Some(item), |rest| find(&item.items, rest))
}
fn view(rows: &[Row], at: &str) -> Vec<Value> {
    let one = |(i, row): (usize, &Row)| match row {
        Row::Card(card) => json!({ "k": "card", "card": card }),
        Row::Heading(title) => json!({ "k": "heading", "title": title }),
        Row::Separator => json!({ "k": "line" }),
        Row::Item(item) => {
            let id = format!("{at}{i}");
            let items = view(&item.items, &format!("{id}."));
            let is_enabled = item.act.is_some() || !items.is_empty();
            json!({ "k": "item", "id": id, "title": item.title, "sub": item.sub, "on": item.is_on, "enabled": is_enabled, "items": items,
                    "symbol": item.symbol, "color": item.color, "key": item.key })
        }
    };
    rows.iter().enumerate().map(one).collect()
}

impl Core {
    /// A click on the icon opens it, or closes what an earlier one opened.
    pub fn toggle_flyout(&mut self, kind: Kind) {
        // The click that landed on the icon has just taken the focus from it.
        let just_closed = (0.0..0.4).contains(&(self.now() - self.flyout.closed_at));
        if self.flyout.open.is_some() || just_closed {
            return self.close_flyout();
        }
        self.flyout.open = Some(kind);
        match kind {
            Kind::Usage => self.refresh_usage(false),
            Kind::Calendar => {}
        }
    }
    pub(crate) fn close_flyout(&mut self) {
        if self.flyout.open.take().is_some() {
            self.flyout.closed_at = self.now();
            self.flyout.told = Value::Null;
            self.cx.host.emit("flyout", "flyout", Value::Null);
        }
    }
    pub(crate) fn flyout_is(&self, kind: Kind) -> bool {
        self.flyout.open == Some(kind)
    }
    fn flyout_rows(&self) -> Vec<Row> {
        match self.flyout.open {
            Some(Kind::Usage) => self.usage_rows(),
            Some(Kind::Calendar) => self.calendar_rows(),
            None => vec![],
        }
    }
    pub(crate) fn sync_flyout(&mut self) {
        if self.flyout.open.is_none() {
            return;
        }
        let rows = json!({ "rows": view(&self.flyout_rows(), "") });
        if self.flyout.told != rows {
            self.cx.host.emit("flyout", "flyout", rows.clone());
            self.flyout.told = rows;
        }
    }
    pub(crate) fn flyout_intent(&mut self, command: &str, args: &Value) -> Option<Value> {
        match command {
            "close" => self.close_flyout(),
            "choose" => {
                let rows = self.flyout_rows();
                let item = find(&rows, args["id"].as_str()?)?;
                let act = item.act.as_ref()?;
                if !item.stays {
                    self.close_flyout();
                }
                act(self);
            }
            _ => return None,
        }
        Some(Value::Null)
    }
}
