//! What a link points at, told by its shape alone: nothing on the disk or in the registry is asked.

/// Each holds the address itself, or the path with `~` already filled in.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Destination {
    Web(String),
    /// A shared folder or a file server.
    Network(String),
    /// Any other scheme, such as `mailto:`.
    Deeplink(String),
    Path(String),
}

const NETWORK: [&str; 6] = ["smb", "afp", "nfs", "ftp", "sftp", "ftps"];

impl Destination {
    pub fn symbol(&self) -> &'static str {
        match self {
            Self::Web(_) => "globe",
            Self::Network(_) => "externaldrive.connected.to.line.below",
            Self::Deeplink(_) => "arrow.up.forward.app",
            Self::Path(_) => "folder",
        }
    }
    pub fn text(&self) -> &str {
        match self {
            Self::Web(t) | Self::Network(t) | Self::Deeplink(t) | Self::Path(t) => t,
        }
    }

    pub fn detect(link: &str, home: &str) -> Option<Self> {
        let link = link.trim();
        if link.is_empty() {
            return None;
        }
        if let Some(path) = absolute_path(link, home) {
            return Some(Self::Path(path));
        }
        if let Some(scheme) = scheme_of(link) {
            if scheme == "file" {
                return file_path(link).map(Self::Path);
            }
            let url = address(link)?;
            return Some(match scheme.as_str() {
                "http" | "https" => Self::Web(url),
                s if NETWORK.contains(&s) => Self::Network(url),
                _ => Self::Deeplink(url),
            });
        }
        // How people write a website down.
        looks_like_host(link).then(|| address(&format!("https://{link}"))).flatten().map(Self::Web)
    }
}

/// Whether what fills the placeholders is percent-encoded, which must be known before they are filled.
pub fn uses_url_encoding(link: &str, home: &str) -> bool {
    absolute_path(link.trim(), home).is_none()
}
pub fn contains_placeholder(link: &str) -> bool {
    link.find('{').is_some_and(|i| link[i..].contains('}'))
}

fn starts_with_drive(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\')
}
fn absolute_path(value: &str, home: &str) -> Option<String> {
    if value.starts_with('/') || value.starts_with("\\\\") || starts_with_drive(value) {
        return Some(value.into());
    }
    let rest = value.strip_prefix('~')?;
    (rest.is_empty() || rest.starts_with(['/', '\\'])).then(|| format!("{}{rest}", home.trim_end_matches(['/', '\\'])))
}
/// `file:///C:/a%20b` and `file://server/share` as the paths they name.
fn file_path(link: &str) -> Option<String> {
    let rest = &link[5..];
    let path = percent_decoded(rest.strip_prefix("//").unwrap_or(rest).split(['?', '#']).next()?);
    let path = path.strip_prefix("localhost").filter(|p| p.starts_with('/')).unwrap_or(&path).to_owned();
    match path.strip_prefix('/') {
        Some(rest) if starts_with_drive(rest) => Some(rest.into()),
        Some(_) => Some(path),
        None if path.is_empty() || starts_with_drive(&path) => (!path.is_empty()).then_some(path),
        None => Some(format!("\\\\{}", path.replace('/', "\\"))),
    }
}
fn percent_decoded(text: &str) -> String {
    let b = text.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).filter(|h| b[i] == b'%' && h.iter().all(u8::is_ascii_hexdigit));
        let byte = hex.and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(byte.unwrap_or(b[i]));
        i += if byte.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn scheme_of(value: &str) -> Option<String> {
    let (scheme, rest) = value.split_once(':')?;
    let mut chars = scheme.chars();
    let named = chars.next()?.is_alphabetic() && chars.all(|c| c.is_alphanumeric() || c == '+' || c == '-');
    // Not a drive letter, nor a host with its port: both are commoner than what they would hide.
    let meant = scheme.chars().count() > 1 && !rest.is_empty() && !rest.chars().all(char::is_numeric);
    (named && meant).then(|| scheme.to_lowercase())
}
/// Escapes what may not stand in an address and leaves every `%xx` alone. A host holds no space.
fn address(value: &str) -> Option<String> {
    let host = value.split_once("://").map_or("", |(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(""));
    if host.contains(|c: char| c.is_whitespace() || "<>\"\\^`{|}".contains(c)) {
        return None;
    }
    let host_end = value.find("://").map_or(0, |i| i + 3 + host.len());
    let mut out = value[..host_end].to_owned();
    let rest = &value[host_end..];
    for (i, c) in rest.char_indices() {
        let escaped = c == '%' && rest.as_bytes().get(i + 1..i + 3).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit));
        if escaped || c.is_ascii_graphic() && !"<>\"\\^`{|}%".contains(c) {
            out.push(c);
        } else {
            c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| out.push_str(&format!("%{b:02X}")));
        }
    }
    Some(out)
}
fn looks_like_host(value: &str) -> bool {
    if value.contains(char::is_whitespace) {
        return false;
    }
    let mut host = value.split(['/', '?', '#']).next().unwrap_or("");
    if let Some((name, port)) = host.split_once(':') {
        if port.is_empty() || !port.chars().all(char::is_numeric) {
            return false;
        }
        host = name;
    }
    let labels: Vec<&str> = host.split('.').collect();
    // A last part of letters only keeps version numbers and decimals out.
    let tld = labels[labels.len() - 1];
    labels.len() >= 2 && labels.iter().all(|l| !l.is_empty()) && tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic)
}
