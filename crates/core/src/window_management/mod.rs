//! Where windows go. All of it is arithmetic: no window is touched and no display is asked here.

pub mod draft;
pub mod layouts;
pub mod memory;
pub mod placement;
pub mod presets;
pub mod rooms;
pub mod sizes;

/// In the desktop's own coordinates: the origin is the main display's top left corner, and y grows downwards.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(from = "[[f64; 2]; 2]", into = "[[f64; 2]; 2]")]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
impl From<[[f64; 2]; 2]> for Rect {
    fn from([[x, y], [width, height]]: [[f64; 2]; 2]) -> Self {
        Self { x, y, width, height }
    }
}
/// Written the way the original writes one, so that its files read the same.
impl From<Rect> for [[f64; 2]; 2] {
    fn from(r: Rect) -> Self {
        [[r.x, r.y], [r.width, r.height]]
    }
}
impl Rect {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
    pub fn mid_x(&self) -> f64 {
        self.x + self.width / 2.0
    }
    pub fn mid_y(&self) -> f64 {
        self.y + self.height / 2.0
    }
    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
    /// The part both cover, with no width or height when they are apart.
    pub fn overlap(&self, other: &Rect) -> Rect {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        Rect::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }
    pub fn area(&self) -> f64 {
        self.width * self.height
    }
    pub fn contains(&self, other: &Rect) -> bool {
        self.x <= other.x && self.y <= other.y && self.right() >= other.right() && self.bottom() >= other.bottom()
    }
    pub fn contains_point(&self, x: f64, y: f64) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }
    pub fn inset(&self, by: f64) -> Rect {
        Rect::new(self.x + by, self.y + by, self.width - 2.0 * by, self.height - 2.0 * by)
    }
    /// Rounds the four edges, so two tiles that share one round it alike.
    pub fn rounded(&self) -> Rect {
        let (x, y) = (self.x.round(), self.y.round());
        Rect::new(x, y, (self.right().round() - x).max(0.0), (self.bottom().round() - y).max(0.0))
    }
    /// Moved into the box but never resized; one that is too large keeps its top left corner in sight.
    pub fn clamped(&self, into: &Rect) -> Rect {
        let x = self.x.max(into.x).min(into.x.max(into.right() - self.width));
        let y = self.y.max(into.y).min(into.y.max(into.bottom() - self.height));
        Rect { x, y, ..*self }
    }
}

/// What pressing the same half again does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowCycle {
    #[default]
    Off,
    Sizes,
    /// One slot on along the strip of halves that all displays make up.
    Displays,
}
impl WindowCycle {
    pub const ALL: [Self; 3] = [Self::Off, Self::Sizes, Self::Displays];
    pub fn raw(self) -> &'static str {
        ["off", "sizes", "displays"][self as usize]
    }
    pub fn from_raw(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.raw() == raw)
    }
    pub fn title(self) -> String {
        match self {
            Self::Off => crate::tr!("None"),
            Self::Sizes => crate::tr!("Cycle ½, ⅓ and ⅔"),
            Self::Displays => crate::tr!("Cycle displays"),
        }
    }
    pub fn detail(self) -> String {
        match self {
            Self::Off => crate::tr!("Repeating a half keeps the same frame."),
            Self::Sizes => crate::tr!("Repeating a half steps through ⅓ and ⅔."),
            Self::Displays => crate::tr!("Repeating a half moves it across your displays."),
        }
    }
}
