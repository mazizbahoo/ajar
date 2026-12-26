//! The emoji picker at work: its catalog in memory, what each use records, and pins.

use crate::Core;
use ajar_core::emoji::*;
use ajar_core::palette::PaletteMode;
use ajar_core::settings::Key;
use ajar_core::tr;

pub struct Emoji {
    /// Held only while the feature is on.
    pub index: Option<Index>,
    pub frequent: Frequent,
    pub pinned: Pinned,
}
impl Emoji {
    pub fn new(frequent: &str, pinned: &str) -> Self {
        Self { index: None, frequent: Frequent::from_json(frequent), pinned: Pinned::from_json(pinned) }
    }
}

impl Core {
    pub(crate) fn apply_emoji_enabled(&mut self) {
        if !self.defaults.bool(Key::EmojiEnabled) {
            self.palette.remove_screen(PaletteMode::Emoji);
            self.emoji.index = None;
        } else if self.emoji.index.is_none() {
            self.background(
                |p| Index::new(catalog(&p.region().languages)),
                |c, index| c.emoji.index = c.defaults.bool(Key::EmojiEnabled).then_some(index),
            );
        }
    }
    pub fn emoji_filter(&self) -> Filter {
        Filter::from_raw(self.palette.filter())
    }
    fn usual_columns(&self) -> usize {
        (self.defaults.int(Key::EmojiGridColumns) as usize).clamp(*COLUMNS.start(), *COLUMNS.end())
    }
    pub fn emoji_columns(&self) -> usize {
        self.palette.columns.unwrap_or(self.usual_columns())
    }
    pub fn emoji_tone(&self) -> Tone {
        Tone::from_raw(self.defaults.str(Key::EmojiSkinTone))
    }
    fn browses_emoji(&self) -> bool {
        self.palette.query().trim().is_empty()
    }

    // ---- What the grid shows, as places in the catalog

    fn known(&self, glyphs: impl Iterator<Item = impl AsRef<str>>) -> Vec<usize> {
        let index = self.emoji.index.as_ref();
        index.map_or(vec![], |index| glyphs.filter_map(|g| index.position(g.as_ref())).collect())
    }
    /// A stored glyph the catalog lacks must not shift any position.
    pub fn emoji_pins(&self) -> Vec<usize> {
        self.known(self.emoji.pinned.glyphs.iter())
    }
    /// The latest two rows.
    fn emoji_used(&self) -> Vec<usize> {
        let mut used = self.known(self.emoji.frequent.records.iter().map(|r| &r.glyph));
        used.truncate(self.emoji_columns() * 2);
        used
    }
    pub fn emoji_sections(&self) -> Vec<(String, Vec<usize>)> {
        let Some(index) = &self.emoji.index else { return vec![] };
        let filter = self.emoji_filter();
        let mut out = vec![];
        let mut add = |title: String, entries: Vec<usize>| {
            if !entries.is_empty() {
                out.push((title, entries));
            }
        };
        if !self.browses_emoji() {
            let mut found = index.search(self.palette.query(), &self.emoji.frequent, 320);
            match filter {
                Filter::All => {}
                Filter::Pinned => {
                    let pins = self.emoji_pins();
                    found.retain(|i| pins.contains(i));
                }
                Filter::FrequentlyUsed => {
                    let used = self.emoji_used();
                    found.retain(|i| used.contains(i));
                }
                Filter::Category(c) => found.retain(|i| index.entries[*i].category == c),
            }
            add(tr!("Results"), found);
            return out;
        }
        if matches!(filter, Filter::All | Filter::Pinned) {
            add(Filter::Pinned.title(), self.emoji_pins());
        }
        if matches!(filter, Filter::All | Filter::FrequentlyUsed) {
            add(Filter::FrequentlyUsed.title(), self.emoji_used());
        }
        for (category, entries) in index.sections() {
            if filter == Filter::All || filter == Filter::Category(category) {
                add(category.title(), entries.to_vec());
            }
        }
        out
    }

    // ---- Using one

    /// Changes what is counted or how much of it is shown, and keeps the highlight on its emoji.
    fn follow_used(&mut self, change: impl FnOnce(&mut Self)) {
        let glyphs = |c: &Self| -> Vec<String> {
            let index = c.emoji.index.as_ref();
            c.emoji_used().iter().filter_map(|i| Some(index?.entries[*i].glyph.clone())).collect()
        };
        let old = glyphs(self);
        change(self);
        let start = match self.emoji_filter() {
            Filter::All => Some(self.emoji_pins().len()),
            Filter::FrequentlyUsed => Some(0),
            _ => None,
        };
        if let Some(start) = start.filter(|_| self.browses_emoji()) {
            self.palette.selection = follow(self.palette.selection, start, &old, &glyphs(self));
            self.palette.tokens.follow += 1;
        }
    }
    /// Counts the use and gives the text to write. The history holds the plain glyph, whatever the tone.
    fn use_emoji(&mut self, entry: &Entry) -> String {
        let now = self.now();
        self.follow_used(|c| c.emoji.frequent.record(&entry.glyph, now));
        entry.display(self.emoji_tone())
    }
    pub fn paste_emoji(&mut self, entry: &Entry) {
        let text = self.use_emoji(entry);
        let target = self.paste_target();
        self.hide_palette(true);
        self.put_text(text, target);
    }
    pub fn copy_emoji(&mut self, entry: &Entry) {
        let text = self.use_emoji(entry);
        self.hide_palette(true);
        self.put_text(text, None);
    }
    pub fn paste_emoji_keeping_open(&mut self, entry: &Entry) {
        let text = self.use_emoji(entry);
        self.put_text_keeping_open(text);
    }

    // ---- Pins and size. Both move cells under the highlight.

    fn pin_position(&self, glyph: &str) -> Option<usize> {
        let at = self.emoji.index.as_ref()?.position(glyph)?;
        self.emoji_pins().iter().position(|p| *p == at)
    }
    /// Pinned comes first here, so a pin's place among the pins is also its place in the grid.
    fn pins_lead(&self) -> bool {
        self.browses_emoji() && matches!(self.emoji_filter(), Filter::All | Filter::Pinned)
    }
    pub fn toggle_emoji_pin(&mut self, glyph: &str) {
        let position = self.pin_position(glyph);
        self.emoji.pinned.toggle(glyph);
        let selection = self.palette.selection;
        self.palette.selection = if position == Some(selection) && self.pins_lead() {
            // The neighbour sliding into the slot takes the highlight, not the copy further down.
            selection.min(self.emoji_pins().len().saturating_sub(1))
        } else if self.browses_emoji() && self.emoji_filter() == Filter::All {
            if position.is_none() { selection + 1 } else { selection.saturating_sub(1) }
        } else {
            selection
        };
        self.palette.tokens.follow += 1;
    }
    pub fn move_emoji_pin(&mut self, glyph: &str, delta: isize) -> bool {
        let pins = self.emoji_pins();
        let Some(at) = self.pin_position(glyph) else { return false };
        let Some(to) = at.checked_add_signed(delta).filter(|t| *t < pins.len()) else { return false };
        let Some(other) = self.emoji.index.as_ref().map(|i| i.entries[pins[to]].glyph.clone()) else { return false };
        self.emoji.pinned.swap(glyph, &other);
        if self.pins_lead() && self.palette.selection == at {
            self.palette.selection = to;
        }
        self.palette.tokens.follow += 1;
        true
    }
    pub fn emoji_can_zoom(&self, zoom: Zoom) -> bool {
        zoomed(self.emoji_columns(), zoom, self.usual_columns()).is_some()
    }
    pub fn zoom_emoji(&mut self, zoom: Zoom) {
        let usual = self.usual_columns();
        if let Some(next) = zoomed(self.emoji_columns(), zoom, usual) {
            self.follow_used(|c| c.palette.columns = (next != usual).then_some(next));
            self.palette.tokens.follow += 1;
        }
    }
}
