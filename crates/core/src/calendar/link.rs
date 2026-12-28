//! The link that joins a meeting, wherever its invite carries it.

use url::Url;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Link {
    pub provider: Provider,
    /// The link as written.
    pub url: String,
    /// The account whose calendar carried this link, for a provider that preselects it.
    pub account: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    Zoom,
    GoogleMeet,
    Teams,
    Webex,
    Jitsi,
    Whereby,
    Chime,
    GotoMeeting,
    BlueJeans,
    Skype,
    Telemost,
    /// Any other web link the event carries: it can be joined, just not named.
    Generic,
}

/// Matched whole or as a subdomain. No two overlap.
const HOSTS: [(Provider, &[&str]); 11] = [
    (Provider::Zoom, &["zoom.us", "zoom.com", "zoomgov.com"]),
    (Provider::GoogleMeet, &["meet.google.com"]),
    (Provider::Teams, &["teams.microsoft.com", "teams.microsoft.us", "teams.live.com"]),
    (Provider::Webex, &["webex.com", "webex.com.cn"]),
    (Provider::Jitsi, &["meet.jit.si", "8x8.vc"]),
    (Provider::Whereby, &["whereby.com"]),
    (Provider::Chime, &["chime.aws"]),
    (Provider::GotoMeeting, &["gotomeeting.com", "gotomeet.me", "app.goto.com"]),
    (Provider::BlueJeans, &["bluejeans.com"]),
    (Provider::Skype, &["join.skype.com"]),
    (Provider::Telemost, &["telemost.yandex.ru", "telemost.yandex.com", "telemost.360.yandex.ru"]),
];

impl Provider {
    fn of(host: &str) -> Option<Self> {
        let is_at = |s: &&str| host == *s || host.strip_suffix(*s).is_some_and(|rest| rest.ends_with('.'));
        HOSTS.iter().find(|(_, hosts)| hosts.iter().any(|s| is_at(s))).map(|(p, _)| *p)
    }
    pub fn title(self) -> String {
        match self {
            Self::Zoom => "Zoom",
            Self::GoogleMeet => "Google Meet",
            Self::Teams => "Microsoft Teams",
            Self::Webex => "Webex",
            Self::Jitsi => "Jitsi",
            Self::Whereby => "Whereby",
            Self::Chime => "Amazon Chime",
            Self::GotoMeeting => "GoTo Meeting",
            Self::BlueJeans => "BlueJeans",
            Self::Skype => "Skype",
            Self::Telemost => "Yandex Telemost",
            Self::Generic => return tr!("Meeting Link"),
        }
        .into()
    }
    /// No brand artwork ships, so the glyph says only what kind of thing this is.
    pub fn symbol(self) -> &'static str {
        if self == Self::Generic { "link" } else { "video.fill" }
    }
    /// Whether the path is a meeting rather than a download page or a number to dial.
    fn admits(self, path: &str) -> bool {
        let parts: Vec<String> = path.split('/').filter(|s| !s.is_empty()).map(str::to_lowercase).collect();
        let has = |any: &[&str]| parts.iter().any(|p| any.contains(&p.as_str()));
        match self {
            Self::Zoom => has(&["j", "w", "s", "my"]),
            Self::GoogleMeet => parts.len() == 1 && parts[0] != "tel",
            Self::Teams => has(&["meetup-join", "meet"]),
            Self::Telemost => parts.len() > 1 && parts[0] == "j",
            _ => !parts.is_empty(),
        }
    }
}

impl Link {
    /// Fields by precedence. A named provider anywhere beats a bare link found earlier.
    pub fn detect(fields: &[Option<&str>], account: Option<&str>) -> Option<Self> {
        let mut bare = None;
        for text in fields.iter().flatten() {
            for url in web_urls(text) {
                let Some(provider) = classify(&url) else { continue };
                let link = Self { provider, url, account: account.map(str::to_owned) };
                if provider != Provider::Generic {
                    return Some(link);
                }
                bare = bare.or(Some(link));
            }
        }
        bare
    }
    /// The program's own address, where one can be formed without guessing.
    pub fn app_url(&self) -> Option<String> {
        let url = Url::parse(&self.url).ok()?;
        match self.provider {
            Provider::Zoom => {
                let mut parts = url.path_segments()?.filter(|s| !s.is_empty());
                parts.find(|s| ["j", "w", "s"].contains(&s.to_lowercase().as_str()))?;
                let mut to = format!("zoommtg://zoom.us/join?confno={}", parts.next()?);
                if let Some(password) = raw_query(&url, "pwd") {
                    to += &format!("&pwd={password}");
                }
                Some(to)
            }
            Provider::Teams if url.host_str()?.ends_with("teams.microsoft.com") => {
                let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
                Some(format!("msteams:{}{query}", url.path()))
            }
            _ => None,
        }
    }
    /// The link as written, naming the account where the provider takes one.
    pub fn web_url(&self) -> String {
        let named = || {
            let account = self.account.as_ref().filter(|_| self.provider == Provider::GoogleMeet)?;
            let url = Url::parse(&self.url).ok()?;
            // A link that names its own account was written deliberately, and outranks the calendar's.
            if raw_query(&url, "authuser").is_some() {
                return None;
            }
            let (address, fragment) = self.url.split_once('#').map_or((self.url.as_str(), None), |(a, f)| (a, Some(f)));
            let mark = if url.query().is_some() { '&' } else { '?' };
            let fragment = fragment.map(|f| format!("#{f}")).unwrap_or_default();
            Some(format!("{address}{mark}authuser={}{fragment}", escaped(account)))
        };
        named().unwrap_or_else(|| self.url.clone())
    }
}

fn raw_query<'a>(url: &'a Url, name: &str) -> Option<&'a str> {
    url.query()?.split('&').find_map(|pair| pair.split_once('=').filter(|(n, _)| *n == name).map(|(_, v)| v))
}
/// Meet's own links keep `@` readable. A `+` can't stay, for a server may read it as a space.
fn escaped(address: &str) -> String {
    let keeps = |b: u8| b.is_ascii_alphanumeric() || b"-._~@!$'()*,;:/?".contains(&b);
    address.bytes().map(|b| if keeps(b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// The address in a `mailto:`, decoded once.
pub fn mail_address(participant: &str) -> Option<String> {
    let raw = participant.get(..7).filter(|s| s.eq_ignore_ascii_case("mailto:")).map(|_| &participant[7..])?;
    let bytes = raw.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < bytes.len() {
        let code = raw.get(i + 1..i + 3).filter(|_| bytes[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok().filter(|a| a.contains('@'))
}

/// A known host whose path is no meeting is refused, never taken for a bare link.
fn classify(url: &str) -> Option<Provider> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?.to_lowercase();
    let Some(provider) = Provider::of(&host) else { return Some(Provider::Generic) };
    provider.admits(url.path()).then_some(provider)
}

fn web_urls(text: &str) -> Vec<String> {
    let ends = |c: char| c.is_whitespace() || "\"'<>«»".contains(c);
    let lower = text.to_ascii_lowercase();
    let (mut found, mut at) = (vec![], 0);
    while let Some(start) = lower[at..].find("http").map(|i| at + i) {
        let end = text[start..].find(ends).map_or(text.len(), |i| start + i);
        let one = text[start..end].trim_end_matches(['.', ',', ';', ':', ')', ']', '}', '!', '?']);
        let is_web = ["http://", "https://"].iter().any(|s| lower[start..].starts_with(s));
        if is_web && Url::parse(one).is_ok_and(|u| u.has_host()) {
            found.push(one.to_owned());
        }
        at = end.max(start + 4);
    }
    found
}
