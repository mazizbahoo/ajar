//! Which of the many shapes one copy comes in becomes the entry.

use super::MAX_TEXT;

/// A select-all in Explorer must not insert ten thousand rows.
pub const MAX_FILES: usize = 32;
/// A page's fragment past this is not worth converting.
const MAX_HTML: usize = 256 * 1024;

/// One copy, read lazily: a sheet of cells also offers a picture nobody asked for.
pub trait Copied {
    fn files(&self) -> Vec<String>;
    fn text(&self) -> Option<String>;
    /// Encoded or raw, as `Captured::Image` hands it on.
    fn image(&self) -> Option<ImageData>;
    fn has_image(&self) -> bool;
    fn rtf(&self) -> Option<Vec<u8>>;
    fn html(&self) -> Option<String>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum ImageData {
    Png(Vec<u8>),
    /// A device-independent bitmap, header first.
    Dib(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Captured {
    /// Last copied first, so the first one ends up leading the history.
    Files(Vec<String>),
    Text(String),
    Image(ImageData),
}

/// The entry a copy makes. `durable` says whether a file is there and somewhere it will stay.
pub fn read(copy: &dyn Copied, durable: &dyn Fn(&str) -> bool) -> Option<Captured> {
    // Before the text: Explorer and others put the file's name or path beside the file.
    let files = durable_files(copy.files(), durable);
    if !files.is_empty() {
        return Some(Captured::Files(files));
    }
    if let Some(text) = copy.text().filter(|t| !t.trim().is_empty()) {
        return keep(text);
    }
    if let Some(image) = copy.image() {
        return Some(Captured::Image(image));
    }
    let text = match copy.rtf() {
        Some(rtf) => rtf_text(&rtf),
        None => html_text(copy.html().filter(|h| h.len() <= MAX_HTML)?.as_str()),
    };
    keep(text)
}
fn keep(text: String) -> Option<Captured> {
    (!text.trim().is_empty() && text.chars().count() <= MAX_TEXT).then_some(Captured::Text(text))
}
/// Rejected files don't use up the limit, and looking stops once it is reached.
pub fn durable_files(files: Vec<String>, durable: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut kept: Vec<String> = files.into_iter().filter(|f| durable(f)).take(MAX_FILES).collect();
    kept.reverse();
    kept
}
/// Whether `path` lies in one of `roots`, which end in a separator and may be cleaned at any time.
pub fn is_volatile(path: &str, roots: &[String]) -> bool {
    let path = path.replace('/', "\\").to_lowercase();
    roots.iter().any(|r| path.starts_with(&r.replace('/', "\\").to_lowercase()))
}

/// Folders a copied file won't stay in. Beside a picture, the copying app's own data folder is one too:
/// a chat app stages its photo there, and the picture is the better entry.
pub fn volatile_roots(temporary: &[String], packages: Option<&str>, source: Option<&str>, has_image: bool) -> Vec<String> {
    let mut roots = temporary.to_vec();
    if let (true, Some(packages), Some((family, _))) = (has_image, packages, source.and_then(|s| s.split_once('!'))) {
        roots.push(format!("{}\\{family}\\", packages.trim_end_matches('\\')));
    }
    roots
}

/// The words of an HTML fragment. Only ever shown as plain text.
pub fn html_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let (mut out, mut at) = (String::new(), 0);
    // Windows' own header stands before the fragment.
    if let Some(start) = lower.find("<!--startfragment-->") {
        at = start + "<!--startfragment-->".len();
    } else if lower.starts_with("version:") {
        at = lower.find('<').unwrap_or(0);
    }
    let end = lower.find("<!--endfragment-->").unwrap_or(html.len()).max(at);
    let mut pre = 0;
    while at < end {
        let rest = &html[at..end];
        if rest.starts_with("<!--") {
            at += rest.find("-->").map_or(rest.len(), |i| i + 3);
        } else if rest.starts_with('<') {
            let close = rest.find('>').map_or(rest.len(), |i| i + 1);
            let tag = lower[at + 1..at + close].trim_end_matches('>').trim_end_matches('/');
            let name: &str = tag.split(char::is_whitespace).next().unwrap_or("");
            at += close;
            match name {
                "script" | "style" | "head" | "title" | "template" => {
                    let shut = format!("</{name}");
                    let gone = lower[at..end].find(&shut).map_or(end, |i| at + i);
                    at = lower[gone..end].find('>').map_or(end, |i| gone + i + 1);
                }
                "pre" => pre += 1,
                "/pre" => pre -= 1,
                "br" => out.push('\n'),
                "td" | "th" if !out.is_empty() && !out.ends_with(['\n', '\t']) => out.push('\t'),
                "p" | "/p" | "div" | "/div" | "li" | "/li" | "ul" | "/ul" | "ol" | "/ol" | "tr" | "/tr" | "table" | "/table"
                | "h1" | "/h1" | "h2" | "/h2" | "h3" | "/h3" | "h4" | "/h4" | "h5" | "/h5" | "h6" | "/h6" | "blockquote"
                | "/blockquote" | "section" | "/section" | "article" | "/article" | "hr" => {
                    while out.ends_with(' ') {
                        out.pop();
                    }
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                }
                _ => {}
            }
        } else {
            let stop = rest.find('<').unwrap_or(rest.len());
            let words = unescape(&rest[..stop]);
            for c in words.chars() {
                match c {
                    '\u{a0}' => out.push(' '),
                    c if pre <= 0 && c.is_whitespace() => {
                        if !out.is_empty() && !out.ends_with([' ', '\n', '\t']) {
                            out.push(' ');
                        }
                    }
                    c => out.push(c),
                }
            }
            at += stop;
        }
    }
    out.trim_start().to_owned()
}
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let found = rest.find(';').filter(|e| *e <= 10).and_then(|e| {
            let name = &rest[1..e];
            let c = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => '\u{a0}',
                "ndash" => '–',
                "mdash" => '—',
                "hellip" => '…',
                "lsquo" => '‘',
                "rsquo" => '’',
                "ldquo" => '“',
                "rdquo" => '”',
                "copy" => '©',
                "euro" => '€',
                _ => {
                    let digits = name.strip_prefix('#')?;
                    let code = match digits.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => digits.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, e + 1))
        });
        let (c, used) = found.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[used..];
    }
    out + rest
}

/// The words of an RTF document.
pub fn rtf_text(rtf: &[u8]) -> String {
    const HIDDEN: &[&str] = &["fonttbl", "colortbl", "stylesheet", "info", "pict", "object", "header", "footer", "themedata", "listtable"];
    let mut out = String::new();
    // One state per open group: whether it is hidden, and how many bytes stand in for a \u character.
    let mut stack = vec![(false, 1usize)];
    let (mut i, mut skip) = (0, 0);
    let mut high: Option<u16> = None;
    while i < rtf.len() {
        let (hidden, uc) = *stack.last().unwrap_or(&(false, 1));
        match rtf[i] {
            b'{' => {
                stack.push((hidden, uc));
                i += 1;
            }
            b'}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                skip = 0;
                i += 1;
            }
            b'\\' if i + 1 < rtf.len() => {
                let c = rtf[i + 1];
                if c == b'\'' {
                    let hex = rtf.get(i + 2..i + 4).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                    i += 4;
                    if skip > 0 {
                        skip -= 1;
                    } else if let (Some(b), false) = (hex, hidden) {
                        out.push(cp1252(b));
                    }
                } else if c.is_ascii_alphabetic() {
                    let start = i + 1;
                    let mut e = start;
                    while e < rtf.len() && rtf[e].is_ascii_alphabetic() {
                        e += 1;
                    }
                    let word = String::from_utf8_lossy(&rtf[start..e]).into_owned();
                    let n = e;
                    while e < rtf.len() && (rtf[e].is_ascii_digit() || e == n && rtf[e] == b'-') {
                        e += 1;
                    }
                    let value: Option<i32> = std::str::from_utf8(&rtf[n..e]).ok().and_then(|v| v.parse().ok());
                    if rtf.get(e) == Some(&b' ') {
                        e += 1;
                    }
                    i = e;
                    match word.as_str() {
                        w if HIDDEN.contains(&w) => stack.last_mut().unwrap().0 = true,
                        "uc" => stack.last_mut().unwrap().1 = value.unwrap_or(1).max(0) as usize,
                        _ if hidden => {}
                        "par" | "line" | "row" | "sect" | "page" => out.push('\n'),
                        "tab" | "cell" => out.push('\t'),
                        "emdash" => out.push('—'),
                        "endash" => out.push('–'),
                        "lquote" => out.push('‘'),
                        "rquote" => out.push('’'),
                        "ldblquote" => out.push('“'),
                        "rdblquote" => out.push('”'),
                        "bullet" => out.push('•'),
                        "u" => {
                            let unit = value.unwrap_or(0) as i16 as u16;
                            match (high.take(), unit) {
                                (_, u) if (0xd800..0xdc00).contains(&u) => high = Some(u),
                                (Some(h), u) => out.extend(char::decode_utf16([h, u]).flatten()),
                                (None, u) => out.extend(char::from_u32(u.into())),
                            }
                            skip = uc;
                        }
                        _ => {}
                    }
                } else {
                    i += 2;
                    match c {
                        b'*' => stack.last_mut().unwrap().0 = true,
                        _ if hidden => {}
                        b'~' => out.push(' '),
                        b'\\' | b'{' | b'}' => out.push(c as char),
                        b'\n' | b'\r' => out.push('\n'),
                        _ => {}
                    }
                }
            }
            b'\r' | b'\n' => i += 1,
            c => {
                i += 1;
                if skip > 0 {
                    skip -= 1;
                } else if !hidden {
                    out.push(cp1252(c));
                }
            }
        }
    }
    out.trim_start().to_owned()
}
fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”',
        '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9f => HIGH[b as usize - 0x80],
        _ => b as char,
    }
}
