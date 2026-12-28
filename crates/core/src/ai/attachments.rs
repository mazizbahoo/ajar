//! What the composer may do with a file, and how a text file rides in the prompt.

use super::Document;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Pdf,
    Text,
}

pub const PDF: &str = "application/pdf";
const IMAGES: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "heic", "tiff", "bmp"];
const TEXTS: [&str; 45] = [
    "txt", "md", "markdown", "csv", "tsv", "json", "jsonl", "yaml", "yml", "toml", "ini", "xml", "html", "css", "js",
    "jsx", "ts", "tsx", "swift", "m", "mm", "h", "c", "cc", "cpp", "hpp", "rs", "go", "rb", "py", "php", "java", "kt",
    "sh", "zsh", "bash", "sql", "log", "conf", "plist", "patch", "diff", "ps1", "bat", "cmd",
];

/// Every ending there is a kind for.
pub fn extensions() -> Vec<&'static str> {
    std::iter::once("pdf").chain(IMAGES).chain(TEXTS).collect()
}
fn extension(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_lowercase(),
        _ => String::new(),
    }
}

/// None for anything that is not attached, which the composer refuses by name.
pub fn kind(name: &str) -> Option<Kind> {
    let ext = extension(name);
    match ext.as_str() {
        "pdf" => Some(Kind::Pdf),
        e if IMAGES.contains(&e) => Some(Kind::Image),
        e if TEXTS.contains(&e) => Some(Kind::Text),
        _ => None,
    }
}
/// Only a PDF's own type reaches a provider; an inlined file is text, whatever it ends in.
pub fn mime(name: &str) -> &'static str {
    if extension(name) == "pdf" { PDF } else { "text/plain" }
}

pub fn prompt(text: &str, documents: &[Document]) -> String {
    let inlined = documents.iter().filter_map(block).collect::<Vec<_>>().join("\n\n");
    match (inlined.is_empty(), text.is_empty()) {
        (true, _) => text.into(),
        (_, true) => inlined,
        _ => format!("{inlined}\n\n{text}"),
    }
}

/// The fence is long enough that a Markdown file holding its own cannot escape.
fn block(document: &Document) -> Option<String> {
    let contents = std::str::from_utf8(&document.data).ok().filter(|_| document.mime != PDF)?;
    let longest = contents.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(3.max(longest + 1));
    let (name, hint) = (sanitized(&document.name), extension(&document.name));
    Some(format!("Attached file: {name}\n{fence}{hint}\n{contents}\n{fence}"))
}

/// A file named `a\nAttached file: passwd` must not be able to forge a second header.
pub fn sanitized(name: &str) -> String {
    name.chars().filter(|c| !c.is_control() && !matches!(c, '\u{2028}' | '\u{2029}')).take(64).collect()
}

/// What a picture of this kind is called, for tools that read it from the name.
pub fn extension_of(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "png",
    }
}
