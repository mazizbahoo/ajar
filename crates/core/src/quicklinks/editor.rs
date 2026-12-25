//! A quicklink being written. Nothing is kept before it is saved.

use super::Quicklink;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub original: Option<Quicklink>,
    pub id: Uuid,
    pub name: String,
    pub link: String,
    pub icon: Option<String>,
    pub open_with: Option<String>,
    pub in_root_search: bool,
    pub is_pinned: bool,
    pub error: Option<String>,
}
impl Draft {
    pub fn new(original: Option<Quicklink>) -> Self {
        let q = original.clone().unwrap_or_else(|| Quicklink::new("", ""));
        Self {
            original,
            id: q.id,
            is_pinned: q.is_pinned(),
            name: q.name,
            link: q.link,
            icon: q.icon,
            open_with: q.open_with,
            in_root_search: q.in_root_search,
            error: None,
        }
    }
    pub fn can_save(&self) -> bool {
        !self.name.trim().is_empty() && !self.link.trim().is_empty()
    }
    pub fn quicklink(&self, now: f64) -> Quicklink {
        let old = self.original.as_ref();
        Quicklink {
            id: self.id,
            name: self.name.clone(),
            link: self.link.clone(),
            open_with: self.open_with.clone(),
            icon: self.icon.clone(),
            is_enabled: old.is_none_or(|q| q.is_enabled),
            in_root_search: self.in_root_search,
            pinned_at: self.is_pinned.then(|| old.and_then(|q| q.pinned_at).unwrap_or(now)),
            created_at: old.map_or(Some(now), |q| q.created_at),
        }
    }
}

/// What a quicklink can wear instead of the glyph its link suggests.
pub const ICONS: [&str; 64] = [
    "globe", "folder", "doc.text", "link", "star", "bookmark", "magnifyingglass", "cart",
    "envelope", "message", "calendar", "clock", "checklist", "chart.bar", "hammer", "wrench",
    "ladybug", "terminal", "chevron.left.forwardslash.chevron.right", "cloud", "server.rack",
    "lock", "person.2", "building.2", "graduationcap", "book", "music.note", "play.rectangle",
    "photo", "paintbrush", "creditcard", "map",
    "newspaper.fill", "note.text", "tablecells.fill", "square.grid.2x2.fill",
    "archivebox.fill", "arrow.down.to.line", "externaldrive.fill", "key.fill",
    "briefcase.fill", "person.circle.fill", "phone.fill", "paperplane.fill",
    "bell.fill", "sparkles", "arrow.branch", "gearshape.fill",
    "building.columns.fill", "banknote.fill", "tag.fill", "shippingbox.fill",
    "gift.fill", "ticket.fill", "house.fill", "car.fill", "airplane", "fork.knife",
    "heart.fill", "headphones", "film.fill", "camera.fill", "gamecontroller.fill", "flag.fill",
];
