//! Clipboard history: what an entry is, what Enter does with it, and the store that keeps it.

pub mod capture;
pub mod sequence;
pub mod store;

use crate::color::ColorValue;
use serde::{Deserialize, Serialize};

/// Longest text the history holds; a longer copy is skipped, since cutting it would lose the end.
pub const MAX_TEXT: usize = 32_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClipKind {
    Text,
    Image,
    File,
}
impl ClipKind {
    pub fn raw(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::File => "file",
        }
    }
    pub fn from_raw(raw: &str) -> Option<Self> {
        [Self::Text, Self::Image, Self::File]
            .into_iter()
            .find(|k| k.raw() == raw)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipItem {
    pub id: String,
    pub kind: ClipKind,
    /// The copied text, or a file entry's absolute path, which is what search reads.
    pub text: Option<String>,
    /// An image's place on disk; only files in the store's own folder are ours to delete.
    pub image_path: Option<String>,
    /// Unix seconds.
    pub created_at: f64,
    /// The app in front when it was copied, as `AppInfo::identity` spells it.
    pub source: Option<String>,
    /// Pins lead the list in the order they were pinned, and nothing prunes them.
    pub pinned_at: Option<f64>,
}

impl ClipItem {
    fn new(
        kind: ClipKind,
        text: Option<String>,
        image: Option<String>,
        now: f64,
        source: Option<&str>,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            kind,
            text,
            image_path: image,
            created_at: now,
            source: source.map(str::to_owned),
            pinned_at: None,
        }
    }
    pub fn text(text: &str, now: f64, source: Option<&str>) -> Self {
        Self::new(ClipKind::Text, Some(text.into()), None, now, source)
    }
    pub fn image(path: &str, now: f64, source: Option<&str>) -> Self {
        Self::new(ClipKind::Image, None, Some(path.into()), now, source)
    }
    /// Referenced where it lies, never copied.
    pub fn file(path: &str, now: f64, source: Option<&str>) -> Self {
        Self::new(ClipKind::File, Some(path.into()), None, now, source)
    }

    pub fn is_pinned(&self) -> bool {
        self.pinned_at.is_some()
    }
    pub fn file_path(&self) -> Option<&str> {
        self.text.as_deref().filter(|_| self.kind == ClipKind::File)
    }
    /// Whatever stands on disk behind it.
    pub fn path(&self) -> Option<&str> {
        self.image_path.as_deref().or(self.file_path())
    }
    /// What Paste as Plain Text writes: the text, or a file's path in place of the file.
    pub fn plain_text(&self) -> Option<&str> {
        self.text
            .as_deref()
            .filter(|_| self.kind != ClipKind::Image)
    }
    pub fn color(&self) -> Option<ColorValue> {
        self.text
            .as_deref()
            .filter(|_| self.kind == ClipKind::Text)
            .and_then(ColorValue::parse)
    }
    pub fn text_form(&self) -> Option<TextForm> {
        self.text
            .as_deref()
            .filter(|_| self.kind == ClipKind::Text)
            .map(TextForm::of)
    }
    /// Whether Copy Text applies: a captured image, or an image file.
    pub fn offers_text_extraction(&self) -> bool {
        match self.kind {
            ClipKind::Image => self.image_path.is_some(),
            ClipKind::File => self
                .file_path()
                .is_some_and(|p| FileKind::of(p, false) == FileKind::Image),
            ClipKind::Text => false,
        }
    }
    pub fn offers_quick_look(&self) -> bool {
        self.path().is_some_and(|p| can_preview(p, false))
    }
    pub fn matches(&self, query: &str) -> bool {
        self.text.as_deref().is_some_and(|t| contains(t, query))
    }
}

pub(crate) fn contains(text: &str, query: &str) -> bool {
    text.to_lowercase().contains(&query.to_lowercase())
}

/// The last part of a path, whichever way its separators lean.
pub fn file_name(path: &str) -> &str {
    let path = path.trim_end_matches(['\\', '/']);
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}
fn extension(path: &str) -> String {
    file_name(path)
        .rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map_or(String::new(), |(_, e)| e.to_lowercase())
}

// ---- What text is

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextForm {
    Plain,
    Color,
    Link,
    Email,
}

/// A link or an address is one short word, so anything longer is prose.
const DETECTION_LIMIT: usize = 2048;
/// A link without a scheme needs an ending people really copy, or every `report.pdf` reads as one.
const COMMON_DOMAINS: &[&str] = &[
    "com", "org", "net", "edu", "gov", "io", "co", "ai", "app", "dev", "me", "info", "biz", "xyz",
    "tv", "ly", "gg", "to", "uk", "us", "eu", "de", "fr", "es", "it", "nl", "se", "no", "fi", "dk",
    "ch", "at", "be", "ie", "cz", "ru", "ua", "tr", "cn", "jp", "kr", "hk", "sg", "au", "nz", "ca",
    "mx", "br", "ar", "za",
];

impl TextForm {
    /// Worked out each time and never stored, so a better guess is a code change and not a migration.
    pub fn of(text: &str) -> Self {
        if text.len() > DETECTION_LIMIT {
            return Self::Plain;
        }
        let token = text.trim();
        if token.is_empty() {
            return Self::Plain;
        }
        // Before the reject on spaces: `rgb(255, 87, 51)` is one value written with them.
        if ColorValue::parse(token).is_some() {
            return Self::Color;
        }
        if token.contains(char::is_whitespace) {
            return Self::Plain;
        }
        if token
            .get(..7)
            .is_some_and(|p| p.eq_ignore_ascii_case("mailto:"))
        {
            return Self::Email;
        }
        if let Some((scheme, _)) = token.split_once("://") {
            let fits = |c: char| c.is_ascii_alphabetic() || "+-.".contains(c);
            if !scheme.is_empty() && scheme.chars().all(fits) {
                return Self::Link;
            }
        }
        if is_address(token) {
            return Self::Email;
        }
        if is_bare_domain(token) {
            return Self::Link;
        }
        Self::Plain
    }
}

fn is_address(token: &str) -> bool {
    let parts: Vec<&str> = token.split('@').collect();
    matches!(parts[..], [local, domain] if !local.is_empty() && top_level(domain).is_some())
}
fn is_bare_domain(token: &str) -> bool {
    let host = token.split(['/', '?', '#', ':']).next().unwrap_or("");
    if host
        .get(..4)
        .is_some_and(|p| p.eq_ignore_ascii_case("www."))
    {
        return true;
    }
    // Hosts are written in lower case, which is what keeps `Setup.app` out of the links.
    !host.contains(char::is_uppercase)
        && top_level(host).is_some_and(|t| COMMON_DOMAINS.contains(&t))
}
fn top_level(host: &str) -> Option<&str> {
    let labels: Vec<&str> = host.split('.').collect();
    let label =
        |l: &&str| !l.is_empty() && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let last = labels.last()?;
    let ok = labels.len() >= 2
        && labels.iter().all(label)
        && last.len() >= 2
        && last.chars().all(|c| c.is_ascii_alphabetic());
    ok.then_some(last)
}

// ---- The type filter

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClipFilter {
    #[default]
    All,
    Text,
    Image,
    File,
    Color,
    Link,
    Email,
}
impl ClipFilter {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Text,
        Self::Image,
        Self::File,
        Self::Color,
        Self::Link,
        Self::Email,
    ];

    /// What the palette holds it as; empty means all.
    pub fn raw(self) -> &'static str {
        match self {
            Self::All => "",
            Self::Text => "text",
            Self::Image => "image",
            Self::File => "file",
            Self::Color => "color",
            Self::Link => "link",
            Self::Email => "email",
        }
    }
    pub fn from_raw(raw: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|f| f.raw() == raw)
            .unwrap_or_default()
    }

    pub fn title(self) -> String {
        match self {
            Self::All => tr!("All Types"),
            Self::Text => tr!("Text Only"),
            Self::Image => tr!("Images Only"),
            Self::File => tr!("Files Only"),
            Self::Color => tr!("Colors Only"),
            Self::Link => tr!("Links Only"),
            Self::Email => tr!("Emails Only"),
        }
    }
    pub fn symbol(self) -> &'static str {
        match self {
            Self::All => "list.bullet",
            Self::Text => "textformat",
            Self::Image => "photo",
            Self::File => "doc",
            Self::Color => "eyedropper",
            Self::Link => "link",
            Self::Email => "at",
        }
    }
    /// Names the filter, so one that hides everything doesn't read as an empty history.
    pub fn empty_message(self) -> String {
        match self {
            Self::All => tr!("Clipboard history is empty"),
            Self::Text => tr!("No text in clipboard history"),
            Self::Image => tr!("No images in clipboard history"),
            Self::File => tr!("No files in clipboard history"),
            Self::Color => tr!("No colors in clipboard history"),
            Self::Link => tr!("No links in clipboard history"),
            Self::Email => tr!("No email addresses in clipboard history"),
        }
    }
    /// The kinds shut each other out: a copied address is a link, not a narrower kind of text.
    pub fn matches(self, item: &ClipItem) -> bool {
        match self {
            Self::All => true,
            Self::Image => item.kind == ClipKind::Image,
            Self::File => item.kind == ClipKind::File,
            Self::Text => item.text_form() == Some(TextForm::Plain),
            Self::Color => item.text_form() == Some(TextForm::Color),
            Self::Link => item.text_form() == Some(TextForm::Link),
            Self::Email => item.text_form() == Some(TextForm::Email),
        }
    }
}

// ---- What a file is

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Image,
    Movie,
    Audio,
    Pdf,
    Folder,
    Other,
}
const IMAGES: &[&str] = &[
    "png", "jpg", "jpeg", "jpe", "jfif", "gif", "bmp", "dib", "tif", "tiff", "webp", "heic",
    "heif", "avif", "ico", "svg", "jxl", "jxr", "wdp", "psd", "dng", "cr2", "cr3", "nef", "arw",
    "raf", "orf", "rw2",
];
const MOVIES: &[&str] = &[
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "wmv", "mpg", "mpeg", "3gp", "3g2", "ogv", "flv",
    "m2ts", "mts",
];
const AUDIO: &[&str] = &[
    "mp3", "m4a", "aac", "wav", "flac", "ogg", "oga", "opus", "wma", "aif", "aiff", "mid", "midi",
];
/// What a browser engine plays or shows on its own.
const PLAYS: &[&str] = &[
    "mp4", "m4v", "mov", "webm", "ogv", "mp3", "m4a", "aac", "wav", "flac", "ogg", "oga", "opus",
];
pub(crate) const READS: &[&str] = &[
    "pdf", "txt", "text", "md", "markdown", "log", "csv", "tsv", "json", "xml", "yaml", "yml",
    "toml", "ini", "cfg", "conf", "html", "htm", "css", "js", "mjs", "jsx", "tsx", "py", "rb",
    "rs", "go", "java", "kt", "c", "h", "cpp", "hpp", "cs", "swift", "php", "pl", "lua", "sql",
    "sh", "bash", "ps1", "psm1", "bat", "cmd", "reg", "vbs", "r", "tex", "srt", "vtt", "diff",
    "patch",
];
impl FileKind {
    /// From the name alone, so a file that has gone still has a kind.
    pub fn of(path: &str, is_directory: bool) -> Self {
        let e = extension(path);
        let e = e.as_str();
        match () {
            _ if is_directory => Self::Folder,
            _ if IMAGES.contains(&e) => Self::Image,
            _ if MOVIES.contains(&e) => Self::Movie,
            _ if AUDIO.contains(&e) => Self::Audio,
            _ if e == "pdf" => Self::Pdf,
            _ => Self::Other,
        }
    }
    pub fn raw(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Movie => "movie",
            Self::Audio => "audio",
            Self::Pdf => "pdf",
            Self::Folder => "folder",
            Self::Other => "other",
        }
    }
    pub fn title(self) -> String {
        match self {
            Self::Image => tr!("Image"),
            Self::Movie => tr!("Movie"),
            Self::Audio => tr!("Audio"),
            Self::Pdf => "PDF".into(),
            Self::Folder => tr!("Folder"),
            Self::Other => tr!("File"),
        }
    }
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Image => "photo",
            Self::Movie => "film",
            Self::Audio => "waveform",
            Self::Pdf => "doc.richtext",
            Self::Folder => "folder",
            Self::Other => "doc",
        }
    }
}
/// Whether the preview window has something to show for this file.
pub fn can_preview(path: &str, is_directory: bool) -> bool {
    let e = extension(path);
    let e = e.as_str();
    !is_directory
        && [IMAGES, MOVIES, AUDIO, READS]
            .iter()
            .any(|l| l.contains(&e))
}
pub fn can_play(path: &str) -> bool {
    PLAYS.contains(&extension(path).as_str())
}

// ---- What Enter does

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultAction {
    Paste,
    Copy,
    PastePlainText,
}
/// The Enter chords a default trades around; Alt+Enter always pastes, so it is not one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chord {
    Enter,
    Ctrl,
    CtrlAlt,
}
impl Chord {
    pub const ALL: [Self; 3] = [Self::Enter, Self::Ctrl, Self::CtrlAlt];
    pub fn caps(self) -> &'static [&'static str] {
        match self {
            Self::Enter => &["↵"],
            Self::Ctrl => &["Ctrl", "↵"],
            Self::CtrlAlt => &["Ctrl", "Alt", "↵"],
        }
    }
}
impl DefaultAction {
    pub const ALL: [Self; 3] = [Self::Paste, Self::Copy, Self::PastePlainText];
    pub fn raw(self) -> &'static str {
        match self {
            Self::Paste => "paste",
            Self::Copy => "copy",
            Self::PastePlainText => "pastePlainText",
        }
    }
    pub fn from_raw(raw: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|a| a.raw() == raw)
            .unwrap_or(Self::Paste)
    }
    pub fn title(self, target: Option<&str>) -> String {
        match (self, target) {
            (Self::Paste, None) => tr!("Paste"),
            (Self::Paste, Some(name)) => tr!("Paste to %@", name),
            (Self::Copy, _) => tr!("Copy to Clipboard"),
            (Self::PastePlainText, None) => tr!("Paste as Plain Text"),
            (Self::PastePlainText, Some(name)) => tr!("Paste as Plain Text to %@", name),
        }
    }
    /// What `chord` runs on `item` with this as the default; none when it has no text to paste.
    pub fn action(self, chord: Chord, item: &ClipItem) -> Option<Self> {
        let plain = item.plain_text().is_some();
        // An image has no text, so a plain-text default pastes it as it is.
        let resolved = if self == Self::PastePlainText && !plain {
            Self::Paste
        } else {
            self
        };
        let own = match resolved {
            Self::Paste => Chord::Enter,
            Self::Copy => Chord::Ctrl,
            Self::PastePlainText => Chord::CtrlAlt,
        };
        let action = match chord {
            Chord::Enter => resolved,
            c if c == own => Self::Paste,
            Chord::Ctrl => Self::Copy,
            Chord::CtrlAlt => Self::PastePlainText,
        };
        (action != Self::PastePlainText || plain).then_some(action)
    }
}

/// The oldest an entry may be, from the setting in days; -1 is forever.
pub fn max_age(days: i64) -> f64 {
    if days < 0 {
        f64::INFINITY
    } else {
        days as f64 * 86_400.0
    }
}
