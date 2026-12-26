//! File search: which folders are listed, the index of what is in them, and the search through it.
//!
//! Paths are kept with `/` throughout, on Windows too (`C:/Users/me`); `native` turns one back.

pub mod crawl;
pub mod index;
pub mod policy;
pub mod query;
pub mod session;
pub mod snapshot;

pub use index::FileIndex;
pub use policy::{IgnoreList, Policy, Request};
pub use query::Prepared;

use crate::clipboard::FileKind;

// ---- Paths

fn drive_length(path: &str) -> usize {
    let b = path.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        2
    } else {
        0
    }
}
/// Whether this is a path as Windows has them, so it is shown with `\`.
pub fn is_windows(path: &str) -> bool {
    drive_length(path) > 0 || path.starts_with("//")
}
/// The spelling the system and a person expect.
pub fn native(path: &str) -> String {
    if is_windows(path) {
        path.replace('/', "\\")
    } else {
        path.into()
    }
}
pub fn join(parent: &str, name: &str) -> String {
    let slash = if parent.ends_with('/') { "" } else { "/" };
    format!("{parent}{slash}{name}")
}
pub fn parent(path: &str) -> &str {
    match path.rfind('/') {
        None => path,
        // The root of a drive keeps its slash.
        Some(i) if i == drive_length(path) => &path[..i + 1],
        Some(i) => &path[..i],
    }
}
pub fn name_of(path: &str) -> &str {
    path.rsplit('/').find(|p| !p.is_empty()).unwrap_or(path)
}
/// Whether `path` is `root` or somewhere under it.
pub fn contains(root: &str, path: &str) -> bool {
    path.strip_prefix(root).is_some_and(|rest| rest.is_empty() || root.ends_with('/') || rest.starts_with('/'))
}
/// One spelling per folder: forward slashes, no `.` or `..`, no slash at the end.
pub fn standardize(path: &str) -> String {
    let path = path.replace('\\', "/");
    let lead = if path.starts_with("//") { 2 } else { drive_length(&path) };
    let mut parts: Vec<&str> = vec![];
    for part in path[lead..].split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            p => parts.push(p),
        }
    }
    let slash = if lead == 2 && path.starts_with("//") { "" } else { "/" };
    format!("{}{slash}{}", &path[..lead], parts.join("/"))
}

// ---- Scopes

/// Stored with a tilde, so a backup fits another account.
pub const DEFAULT_SCOPES: [&str; 1] = ["~"];

pub fn expand(scope: &str, home: &str) -> String {
    match scope.strip_prefix('~') {
        Some(rest) => standardize(&format!("{home}/{rest}")),
        None => standardize(scope),
    }
}
pub fn abbreviate(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some("") => "~".into(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.into(),
    }
}
/// Absolute, or under the home folder. Anything else would mean another place each time.
pub fn is_folder_path(path: &str) -> bool {
    let b = path.as_bytes();
    let on_drive = b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\');
    on_drive || ["~/", "~\\", "\\\\", "/"].iter().any(|start| path.starts_with(start))
}
/// Keeps a folder inside another as the person listed it; only `roots` folds it away.
pub fn normalize_scopes(scopes: &[String], home: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    scopes.iter().map(|s| expand(s, home)).filter(|p| seen.insert(p.clone())).map(|p| abbreviate(&p, home)).collect()
}
pub fn roots(scopes: &[String], home: &str) -> Vec<String> {
    let mut paths: Vec<String> = vec![];
    for path in scopes.iter().map(|s| expand(s, home)) {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    paths.iter().filter(|p| !paths.iter().any(|o| o != *p && contains(o, p))).cloned().collect()
}

// ---- One hit

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileResult {
    pub path: String,
    pub name: String,
    /// Where it sits, with the home folder as `~`.
    pub parent_path: String,
    /// The enclosing folder's own name, which tells two folders of one name apart.
    pub parent_name: String,
    pub is_directory: bool,
}
impl FileResult {
    pub fn new(path: &str, is_directory: bool, home: &str) -> Self {
        let up = parent(path);
        let is_root = |p: &str| p.ends_with('/');
        Self {
            path: path.into(),
            name: if is_root(path) { native(path) } else { name_of(path).into() },
            parent_path: abbreviate(up, home),
            parent_name: if is_root(up) { String::new() } else { name_of(up).into() },
            is_directory,
        }
    }
    pub fn native(&self) -> String {
        native(&self.path)
    }
    pub fn shown_parent(&self) -> String {
        if is_windows(&self.path) {
            self.parent_path.replace('/', "\\")
        } else {
            self.parent_path.clone()
        }
    }

    /// A `file:///` address, which ends in a slash for a folder.
    pub fn favorite_key(&self) -> String {
        let mut out = String::from("file://");
        if !self.path.starts_with('/') {
            out.push('/');
        }
        for b in self.path.bytes() {
            match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => out.push(b as char),
                b'/' | b':' | b'-' | b'_' | b'.' | b'~' | b'!' | b'$' | b'&' | b'\'' | b'(' | b')' | b'*' | b'+' | b',' | b'='
                | b'@' => out.push(b as char),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        if self.is_directory && !out.ends_with('/') {
            out.push('/');
        }
        out
    }
    pub fn from_favorite_key(key: &str, home: &str) -> Option<Self> {
        let rest = key.strip_prefix("file://").filter(|r| r.starts_with('/') && !r.contains(['?', '#']))?;
        let path = without_drive_slash(&percent_decode(rest)?);
        let is_directory = path.ends_with('/');
        let whole = path.len() == 1 || path.len() == drive_length(&path) + 1;
        let path = if whole { path.as_str() } else { path.trim_end_matches('/') };
        Some(Self::new(path, is_directory, home))
    }
}

pub(crate) fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
/// `/C:/Users` in an address is `C:/Users` on disk.
pub(crate) fn without_drive_slash(path: &str) -> String {
    match path.strip_prefix('/') {
        Some(rest) if drive_length(rest) > 0 => rest.into(),
        _ => path.into(),
    }
}

// ---- Kinds

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Folders,
    Documents,
    Images,
    Audio,
    Video,
    Archives,
}
const ARCHIVES: &[&str] = &[
    "zip", "zipx", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz", "tbz2", "xz", "txz", "zst", "lz", "lzma", "z", "cab", "iso",
    "img", "vhd", "vhdx", "dmg", "jar", "war", "xar", "cpio", "arj", "lzh", "wim",
];
const DOCUMENTS: &[&str] = &[
    "pdf", "doc", "docx", "docm", "dot", "dotx", "dotm", "rtf", "odt", "ott", "xls", "xlsx", "xlsm", "xlsb", "xlt", "xltx",
    "xltm", "ods", "ots", "ppt", "pptx", "pptm", "pot", "potx", "potm", "pps", "ppsx", "ppsm", "odp", "otp", "pages",
    "numbers", "key", "epub", "xps", "oxps", "one", "vsd", "vsdx", "pub", "wpd", "eml", "ics", "vcf",
];
impl Filter {
    pub const ALL: [Self; 7] =
        [Self::All, Self::Folders, Self::Documents, Self::Images, Self::Audio, Self::Video, Self::Archives];
    pub fn raw(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Folders => "folders",
            Self::Documents => "documents",
            Self::Images => "images",
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Archives => "archives",
        }
    }
    pub fn from_raw(raw: &str) -> Self {
        Self::ALL.into_iter().find(|f| f.raw() == raw).unwrap_or_default()
    }
    pub fn title(self) -> String {
        match self {
            Self::All => tr!("All Types"),
            Self::Folders => tr!("Folders"),
            Self::Documents => tr!("Documents"),
            Self::Images => tr!("Images"),
            Self::Audio => tr!("Audio"),
            Self::Video => tr!("Videos"),
            Self::Archives => tr!("Archives"),
        }
    }
    pub fn symbol(self) -> &'static str {
        match self {
            Self::All => "list.bullet",
            Self::Folders => "folder",
            Self::Documents => "doc.text",
            Self::Images => "photo",
            Self::Audio => "waveform",
            Self::Video => "film",
            Self::Archives => "archivebox",
        }
    }
    /// What an empty list says, so a filter that hides every match explains itself.
    pub fn empty_message(self) -> String {
        match self {
            Self::All => tr!("No files found"),
            Self::Folders => tr!("No folders found"),
            Self::Documents => tr!("No documents found"),
            Self::Images => tr!("No images found"),
            Self::Audio => tr!("No audio found"),
            Self::Video => tr!("No videos found"),
            Self::Archives => tr!("No archives found"),
        }
    }
    /// The name alone decides: asking the disk about every row would cost more than the search.
    pub fn accepts(self, name: &str, is_directory: bool) -> bool {
        match self {
            Self::All => true,
            Self::Folders => is_directory,
            _ if is_directory => false,
            _ => {
                let Some(e) = extension(name) else { return false };
                match self {
                    Self::Images => FileKind::of(name, false) == FileKind::Image,
                    Self::Audio => FileKind::of(name, false) == FileKind::Audio,
                    Self::Video => FileKind::of(name, false) == FileKind::Movie,
                    Self::Archives => ARCHIVES.contains(&e.as_str()),
                    _ => DOCUMENTS.contains(&e.as_str()) || is_text_extension(&e),
                }
            }
        }
    }
}
fn extension(name: &str) -> Option<String> {
    let (stem, e) = name.rsplit_once('.')?;
    (!stem.is_empty() && !e.is_empty()).then(|| e.to_lowercase())
}
const MORE_TEXT: &[&str] = &[
    "swift", "ts", "mts", "cts", "m", "mm", "scss", "sass", "less", "vue", "svelte", "dart", "scala", "clj", "ex", "exs",
    "erl", "hs", "ml", "fs", "fsx", "vb", "gradle", "groovy", "cmake", "make", "mk", "proto", "graphql", "gql", "asm", "s",
    "tf", "zsh", "fish", "psd1", "csproj", "sln", "props", "targets", "xaml", "svg", "rst", "adoc", "org", "env", "lock",
    "gitignore", "gitattributes", "editorconfig", "jsonc", "json5", "ndjson", "plist", "nfo", "ass", "sub", "lrc", "bib",
    "xhtml", "shtml", "cc", "cxx", "hh", "hxx", "zig", "nim", "jl", "kts", "properties", "inf", "url",
];
fn is_text_extension(e: &str) -> bool {
    e != "pdf" && (crate::clipboard::READS.contains(&e) || MORE_TEXT.contains(&e))
}

/// How the highlighted file is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    /// A still picture of it, or its icon where Windows has none.
    Picture,
    Pdf,
    Media,
    Text,
}
/// As much of a file as is read to tell text from anything else, and as much as is shown.
pub const PREVIEW_BYTES: usize = 256 * 1024;
impl PreviewKind {
    /// None when only the bytes can tell: an unknown extension, or `.ts`, which is TypeScript or film.
    pub fn of(name: &str) -> Option<Self> {
        let e = extension(name)?;
        match FileKind::of(name, false) {
            _ if e == "ts" || e == "mts" => None,
            FileKind::Pdf => Some(Self::Pdf),
            FileKind::Movie | FileKind::Audio if crate::clipboard::can_play(name) => Some(Self::Media),
            FileKind::Movie | FileKind::Audio | FileKind::Image => Some(Self::Picture),
            _ if is_text_extension(&e) => Some(Self::Text),
            _ if DOCUMENTS.contains(&e.as_str()) || ARCHIVES.contains(&e.as_str()) => Some(Self::Picture),
            _ if PROGRAMS.contains(&e.as_str()) => Some(Self::Picture),
            _ => None,
        }
    }
    pub fn inspect(head: &[u8], is_whole: bool) -> Self {
        if is_text(head, is_whole) {
            Self::Text
        } else {
            Self::Picture
        }
    }
}
const PROGRAMS: &[&str] = &["exe", "dll", "msi", "msix", "appx", "lnk", "sys", "ttf", "otf", "woff", "woff2", "ttc"];
/// No zero byte and valid UTF-8, forgiving the one letter a partial read may have cut in half.
pub fn is_text(bytes: &[u8], is_whole: bool) -> bool {
    !bytes.contains(&0)
        && match std::str::from_utf8(bytes) {
            Ok(_) => true,
            Err(e) => !is_whole && e.error_len().is_none(),
        }
}
/// Quick Look opens on what it can draw, never on a mere icon.
pub fn quick_looks(name: &str, is_directory: bool) -> bool {
    !is_directory
        && extension(name).is_some_and(|e| {
            e != "ts"
                && e != "mts"
                && match FileKind::of(name, false) {
                    FileKind::Pdf | FileKind::Image => true,
                    FileKind::Movie | FileKind::Audio => crate::clipboard::can_play(name),
                    _ => is_text_extension(&e) || (DOCUMENTS.contains(&e.as_str()) && e != "one"),
                }
        })
}
