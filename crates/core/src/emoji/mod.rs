//! The emoji and symbol catalog, what is pinned and used often, and the search through it all.

mod search;
mod stores;

pub use search::Index;
pub use stores::{Frequent, FrequentEmoji, Pinned};

use std::collections::HashMap;

const CATALOG: &str = include_str!("../../data/emoji/catalog.txt");
const PACKS: [(&str, &str); 8] = [
    ("de", include_str!("../../data/emoji/de.txt")),
    ("es", include_str!("../../data/emoji/es.txt")),
    ("fr", include_str!("../../data/emoji/fr.txt")),
    ("ja", include_str!("../../data/emoji/ja.txt")),
    ("ko", include_str!("../../data/emoji/ko.txt")),
    ("pt", include_str!("../../data/emoji/pt.txt")),
    ("ru", include_str!("../../data/emoji/ru.txt")),
    ("zh-Hans", include_str!("../../data/emoji/zh-Hans.txt")),
];

/// The sections in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    SmileysAndPeople,
    AnimalsAndNature,
    FoodAndDrink,
    Activity,
    TravelAndPlaces,
    Objects,
    Symbols,
    Flags,
    Arrows,
    Currency,
    Math,
    ShapesAndPunctuation,
    Cjk,
    KeysAndTechnical,
}
use Category::*;
impl Category {
    pub const ALL: [Self; 14] = [
        SmileysAndPeople,
        AnimalsAndNature,
        FoodAndDrink,
        Activity,
        TravelAndPlaces,
        Objects,
        Symbols,
        Flags,
        Arrows,
        Currency,
        Math,
        ShapesAndPunctuation,
        Cjk,
        KeysAndTechnical,
    ];
    /// The catalog's short name for it.
    pub fn raw(self) -> &'static str {
        ["sp", "an", "fd", "ac", "tp", "ob", "sy", "fl", "xa", "xc", "xm", "xs", "xj", "xk"][self as usize]
    }
    pub fn from_raw(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.raw() == raw)
    }
    pub fn title(self) -> String {
        match self {
            SmileysAndPeople => tr!("Smileys & People"),
            AnimalsAndNature => tr!("Animals & Nature"),
            FoodAndDrink => tr!("Food & Drink"),
            Activity => tr!("Activity"),
            TravelAndPlaces => tr!("Travel & Places"),
            Objects => tr!("Objects"),
            Symbols => tr!("Symbols"),
            Flags => tr!("Flags"),
            Arrows => tr!("Arrows"),
            Currency => tr!("Currency"),
            Math => tr!("Math"),
            ShapesAndPunctuation => tr!("Shapes & Punctuation"),
            Cjk => tr!("CJK Symbols"),
            KeysAndTechnical => tr!("Keys & Technical"),
        }
    }
    pub fn symbol(self) -> &'static str {
        match self {
            SmileysAndPeople => "face.smiling",
            AnimalsAndNature => "pawprint",
            FoodAndDrink => "pizza.slice",
            Activity => "gamecontroller",
            TravelAndPlaces => "paperplane",
            Objects => "lightbulb",
            Symbols => "number.sign",
            Flags => "flag",
            Arrows => "arrow.up.right",
            Currency => "dollarsign",
            Math => "squareroot",
            ShapesAndPunctuation => "triangle",
            Cjk => "globe",
            KeysAndTechnical => "command",
        }
    }
    /// The word the actions menu has for one of its characters.
    pub fn is_symbols(self) -> bool {
        matches!(self, Symbols | Arrows | Currency | Math | ShapesAndPunctuation | Cjk | KeysAndTechnical)
    }
}

/// Which section the picker shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Pinned,
    FrequentlyUsed,
    Category(Category),
}
impl Filter {
    pub fn all() -> Vec<Self> {
        [Self::All, Self::Pinned, Self::FrequentlyUsed].into_iter().chain(Category::ALL.map(Self::Category)).collect()
    }
    /// What the palette holds it as; empty means all.
    pub fn raw(self) -> &'static str {
        match self {
            Self::All => "",
            Self::Pinned => "pinned",
            Self::FrequentlyUsed => "frequent",
            Self::Category(c) => c.raw(),
        }
    }
    pub fn from_raw(raw: &str) -> Self {
        match raw {
            "pinned" => Self::Pinned,
            "frequent" => Self::FrequentlyUsed,
            _ => Category::from_raw(raw).map_or(Self::All, Self::Category),
        }
    }
    pub fn title(self) -> String {
        match self {
            Self::All => tr!("All Categories"),
            Self::Pinned => tr!("Pinned"),
            Self::FrequentlyUsed => tr!("Frequently Used"),
            Self::Category(c) => c.title(),
        }
    }
    pub fn symbol(self) -> &'static str {
        match self {
            Self::All => "square.grid.3x3.square",
            Self::Pinned => "pin",
            Self::FrequentlyUsed => "clock",
            Self::Category(c) => c.symbol(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zoom {
    ActualSize,
    In,
    Out,
}
pub const COLUMNS: std::ops::RangeInclusive<usize> = 6..=10;
/// The columns after `zoom`, or none when it would change nothing. Zooming in shows fewer, larger cells.
pub fn zoomed(columns: usize, zoom: Zoom, usual: usize) -> Option<usize> {
    let next = match zoom {
        Zoom::ActualSize => usual,
        Zoom::In => columns - 1,
        Zoom::Out => columns + 1,
    };
    (next != columns && COLUMNS.contains(&next)).then_some(next)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    None,
    Light,
    MediumLight,
    Medium,
    MediumDark,
    Dark,
}
impl Tone {
    pub const ALL: [Self; 6] = [Self::None, Self::Light, Self::MediumLight, Self::Medium, Self::MediumDark, Self::Dark];
    pub fn raw(self) -> &'static str {
        ["none", "light", "mediumLight", "medium", "mediumDark", "dark"][self as usize]
    }
    pub fn from_raw(raw: &str) -> Self {
        Self::ALL.into_iter().find(|t| t.raw() == raw).unwrap_or(Self::None)
    }
    pub fn title(self) -> String {
        match self {
            Self::None => tr!("Default"),
            Self::Light => tr!("Light"),
            Self::MediumLight => tr!("Medium Light"),
            Self::Medium => tr!("Medium"),
            Self::MediumDark => tr!("Medium Dark"),
            Self::Dark => tr!("Dark"),
        }
    }
    /// The tone goes last, and takes the place of the selector that asks for colour.
    pub fn apply(self, glyph: &str) -> String {
        match self {
            Self::None => glyph.into(),
            _ => glyph.chars().filter(|c| *c != '\u{fe0f}').chain(char::from_u32(0x1F3FA + self as u32)).collect(),
        }
    }
}

/// `glyph` is the form without a tone and names the entry everywhere it is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub glyph: String,
    pub name: String,
    pub category: Category,
    pub tones: bool,
    /// Search terms joined with commas.
    pub keywords: String,
}
impl Entry {
    pub fn display(&self, tone: Tone) -> String {
        if self.tones { tone.apply(&self.glyph) } else { self.glyph.clone() }
    }
    /// Each word with a capital, as a menu's title has it.
    pub fn title(&self) -> String {
        let mut start = true;
        let capital = |c: char| {
            let first = std::mem::replace(&mut start, !c.is_alphanumeric() && c != '\'' && c != '’');
            if first { c.to_uppercase().next().unwrap_or(c) } else { c }
        };
        self.name.chars().map(capital).collect()
    }
}

/// Reads `glyph|name|category|tone|keywords` lines and adds each pack's terms behind the English ones.
pub fn parse(raw: &str, packs: &[&str]) -> Vec<Entry> {
    let mut terms: HashMap<&str, Vec<&str>> = HashMap::new();
    for (glyph, words) in packs.iter().flat_map(|p| p.lines()).filter_map(|l| l.split_once('|')) {
        if !words.is_empty() {
            terms.entry(glyph).or_default().push(words);
        }
    }
    let entry = |line: &str| {
        let fields: Vec<&str> = line.splitn(5, '|').collect();
        let [glyph, name, category, tone, keywords] = fields[..] else { return None };
        let all = Some(keywords).filter(|k| !k.is_empty()).into_iter().chain(terms.get(glyph).into_iter().flatten().copied());
        Some(Entry {
            glyph: glyph.into(),
            name: name.into(),
            category: Category::from_raw(category)?,
            tones: tone == "1",
            keywords: all.collect::<Vec<_>>().join(","),
        })
    };
    raw.lines().filter_map(entry).collect()
}

/// The packs for the languages this person reads, in their order. English is the catalog itself.
pub fn keyword_languages(preferred: &[String]) -> Vec<&'static str> {
    let mut found = vec![];
    for tag in preferred {
        let parts: Vec<&str> = tag.split('-').collect();
        let pack = match parts[0] {
            // Traditional readers would get the other script.
            "zh" if parts.iter().any(|p| ["Hant", "TW", "HK", "MO"].contains(p)) => None,
            "zh" => Some("zh-Hans"),
            language => PACKS.iter().map(|p| p.0).find(|p| *p == language),
        };
        if let Some(pack) = pack.filter(|p| !found.contains(p)) {
            found.push(pack);
        }
    }
    found
}
pub fn catalog(languages: &[String]) -> Vec<Entry> {
    let packs: Vec<&str> = keyword_languages(languages).iter().filter_map(|l| pack(l)).collect();
    parse(CATALOG, &packs)
}
pub fn pack(language: &str) -> Option<&'static str> {
    PACKS.iter().find(|p| p.0 == language).map(|p| p.1)
}

// ---- Where the highlight goes when the cells under it move

/// With one cell or none, the text cursor keeps the sideways arrows.
pub fn horizontal_move(from: usize, by: isize, count: usize) -> Option<usize> {
    (count > 1).then(|| from.saturating_add_signed(by).min(count - 1))
}
/// Follows the highlighted glyph through a section that was rewritten, or keeps its place there.
pub fn follow(selection: usize, start: usize, old: &[String], new: &[String]) -> usize {
    let Some(offset) = selection.checked_sub(start) else { return selection };
    let Some(glyph) = old.get(offset) else { return selection + new.len() - old.len() };
    start + new.iter().position(|g| g == glyph).unwrap_or(offset.min(new.len().saturating_sub(1)))
}
