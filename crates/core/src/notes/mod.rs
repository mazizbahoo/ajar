//! Notes: a folder of Markdown files, one note each. The file's name is the note's title.

mod repository;
mod search;
mod title;

pub use repository::{Failure, Repository};
pub use search::{search, SearchQuery};
pub use title::{display_name, first_line, is_unnamed};

/// A listed note. Its id is its file's name, so renaming gives it another.
#[derive(Debug, Clone, PartialEq)]
pub struct Summary {
    pub id: String,
    pub title: String,
    /// Stands in for the title until the user gives one.
    pub first_line: Option<String>,
    pub modified_at: std::time::SystemTime,
}
impl Summary {
    pub fn display_title(&self) -> String {
        self.first_line.clone().unwrap_or_else(|| display_name(&self.title))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub id: String,
    pub source: String,
}

/// The row that takes the selection when one goes: the next, else the last.
pub fn nearest_after_removing(removed: &str, rows: &[String], fallback: Option<String>) -> Option<String> {
    let Some(at) = rows.iter().position(|r| r == removed) else { return fallback };
    rows.get(at + 1).or(at.checked_sub(1).and_then(|b| rows.get(b))).cloned().or(fallback)
}

/// The lowest and highest window, before the interface size.
pub const HEIGHTS: (f64, f64) = (180.0, 860.0);

/// Top edge and height for a window that wants `height`: the top stays until the bottom would leave the screen.
pub fn fitted(top: f64, height: f64, (lowest, highest): (f64, f64), screen_top: f64, screen_height: f64) -> (f64, f64) {
    let height = height.ceil().max(lowest).min(screen_height).min(highest);
    (top.max(screen_top).min(screen_top + screen_height - height), height)
}
/// Where a window's corner goes to stand in the top right one. One as large as the screen gives up the distance.
pub fn top_right(size: (f64, f64), screen: [f64; 4], inset: f64) -> (f64, f64) {
    let [x, y, width, height] = screen;
    let gap = |all: f64, own: f64| inset.min((all - own).max(0.0));
    (x + width - size.0 - gap(width, size.0), y + gap(height, size.1))
}
