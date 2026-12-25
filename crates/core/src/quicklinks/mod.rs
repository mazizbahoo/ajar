//! Links worth keeping: a website, a search, a file, a folder or another app's own address.

pub mod archive;
pub mod destination;
pub mod editor;
pub mod raycast;
pub mod store;

use crate::text::name_compare;
use destination::Destination;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use uuid::Uuid;

/// Drawn when there is no icon and the link doesn't tell what it is.
pub const SYMBOL: &str = "link";
pub const ENTRY_PREFIX: &str = "quicklink:";

/// The names in a file are the original's, so an export goes either way.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quicklink {
    #[serde(default = "Uuid::new_v4", serialize_with = "capital")]
    pub id: Uuid,
    pub name: String,
    /// As written, placeholders and all.
    pub link: String,
    /// The app it opens with, as `AppInfo::identity` spells it. None leaves it to Windows.
    #[serde(rename = "openWithBundleID", default, skip_serializing_if = "Option::is_none")]
    pub open_with: Option<String>,
    /// None takes the glyph the link itself suggests.
    #[serde(rename = "iconSymbol", default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Off keeps it and everything attached to it, but nothing offers or opens it.
    #[serde(rename = "isEnabled", default = "yes")]
    pub is_enabled: bool,
    #[serde(rename = "showsInRootSearch", default = "yes")]
    pub in_root_search: bool,
    /// When it was pinned, which orders the pins. Unix seconds.
    #[serde(rename = "pinnedAt", default, with = "archive::moment", skip_serializing_if = "Option::is_none")]
    pub pinned_at: Option<f64>,
    #[serde(rename = "createdAt", default, with = "archive::moment")]
    pub created_at: Option<f64>,
}
fn yes() -> bool {
    true
}
pub(crate) fn capital<S: serde::Serializer>(id: &Uuid, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&capital_id(id))
}
pub fn capital_id(id: &Uuid) -> String {
    id.to_string().to_uppercase()
}

impl Quicklink {
    pub fn new(name: &str, link: &str) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            link: link.into(),
            open_with: None,
            icon: None,
            is_enabled: true,
            in_root_search: true,
            pinned_at: None,
            created_at: None,
        }
    }
    pub fn is_pinned(&self) -> bool {
        self.pinned_at.is_some()
    }
    pub fn symbol(&self) -> &str {
        match &self.icon {
            Some(icon) => icon,
            None => Destination::detect(&self.link, "").map_or(SYMBOL, |d| d.symbol()),
        }
    }
    pub fn entry_id(&self) -> String {
        format!("{ENTRY_PREFIX}{}", self.id)
    }
    pub fn id_of(entry: &str) -> Option<Uuid> {
        Uuid::parse_str(entry.strip_prefix(ENTRY_PREFIX)?).ok()
    }
    /// The one order they are shown in: pins as they were pinned, then the rest by name.
    pub fn compare(&self, other: &Self) -> Ordering {
        match (self.pinned_at, other.pinned_at) {
            (Some(a), Some(b)) => a.total_cmp(&b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => name_compare(&self.name, &other.name),
        }
        .then_with(|| self.id.cmp(&other.id))
    }
    /// Something real on the disk to show, which a template has not before it is filled in.
    pub fn plain_path(&self, home: &str) -> Option<String> {
        match Destination::detect(&self.link, home) {
            Some(Destination::Path(path)) if !destination::contains_placeholder(&self.link) => Some(path),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuicklinkError {
    EmptyName,
    EmptyLink,
    DuplicateName,
    UnresolvableLink,
    InvalidCharacter,
    StorageUnavailable,
}
impl std::fmt::Display for QuicklinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::EmptyName => tr!("Enter a name for the quicklink."),
            Self::EmptyLink => tr!("Enter a link to open."),
            Self::DuplicateName => tr!("A quicklink with this name already exists."),
            Self::UnresolvableLink => tr!("This doesn't look like a URL, file path, or deeplink."),
            Self::InvalidCharacter => tr!("Names and links cannot contain null characters."),
            Self::StorageUnavailable => tr!("The quicklinks database could not be opened, so changes can't be saved."),
        })
    }
}
