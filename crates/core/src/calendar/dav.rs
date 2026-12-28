//! CalDAV (RFC 4791): finding an account's calendars, reading their events and adding one. Requests go out through
//! `ask`, so nothing here opens a connection itself.

use super::ics::Source;
use super::mail_address;
use crate::calc::Timestamp;
use roxmltree::{Document, Node};
use url::Url;

const DAV: &str = "DAV:";
const CAL: &str = "urn:ietf:params:xml:ns:caldav";
const APPLE: &str = "http://apple.com/ns/ical/";
const MOST_HOPS: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: &'static str,
    pub url: String,
    pub depth: Option<u8>,
    pub kind: &'static str,
    pub body: String,
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// The name or the password.
    Refused,
    /// It answers, but holds no calendars.
    NoCalendars,
    Status(u16),
    /// What the network said.
    Network(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub source: Source,
    pub can_write: bool,
}
type Ask<'a> = &'a mut dyn FnMut(Request) -> Result<Reply, String>;

/// Whether a password given for one address may go to another: the same site, and never in the clear.
pub fn may_follow(from: &Url, to: &Url) -> bool {
    let site = |u: &Url| {
        let host = u.host_str().unwrap_or_default().to_lowercase();
        let is_number = u.host().is_some_and(|h| !matches!(h, url::Host::Domain(_)));
        let labels: Vec<&str> = host.split('.').collect();
        // `example.co.uk` and the like: two short labels at the end are one ending.
        let is_long = labels.len() > 2 && labels[labels.len() - 1].len() == 2 && labels[labels.len() - 2].len() <= 3;
        if is_number || labels.len() < 2 { host.clone() } else { labels[labels.len().saturating_sub(if is_long { 3 } else { 2 })..].join(".") }
    };
    site(from) == site(to) && (to.scheme() == "https" || (from.scheme() == to.scheme() && from.host() == to.host()))
}

fn send(ask: Ask, home: &Url, request: Request) -> Result<(Url, Reply), Failure> {
    let mut at = Url::parse(&request.url).map_err(|_| Failure::NoCalendars)?;
    for _ in 0..MOST_HOPS {
        if !may_follow(home, &at) {
            return Err(Failure::NoCalendars);
        }
        let reply = ask(Request { url: at.to_string(), ..request.clone() }).map_err(Failure::Network)?;
        match reply.status {
            301 | 302 | 303 | 307 | 308 => at = reply.location.as_deref().and_then(|l| at.join(l).ok()).ok_or(Failure::Status(reply.status))?,
            401 => return Err(Failure::Refused),
            200..=299 => return Ok((at, reply)),
            status => return Err(Failure::Status(status)),
        }
    }
    Err(Failure::NoCalendars)
}

fn props(names: &[&str]) -> String {
    let all: String = names.iter().map(|n| format!("<{n}/>")).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <d:propfind xmlns:d=\"{DAV}\" xmlns:c=\"{CAL}\" xmlns:a=\"{APPLE}\"><d:prop>{all}</d:prop></d:propfind>"
    )
}
fn find(ask: Ask, home: &Url, url: &str, depth: u8, names: &[&str]) -> Result<(Url, Vec<Answer>), Failure> {
    let request = Request { method: "PROPFIND", url: url.into(), depth: Some(depth), kind: "application/xml; charset=utf-8", body: props(names) };
    let (at, reply) = send(ask, home, request)?;
    let answers = answers(&reply.body, &at).ok_or(Failure::NoCalendars)?;
    Ok((at, answers))
}

/// One resource's properties, those the server has.
#[derive(Debug, Default, Clone)]
struct Answer {
    url: String,
    is_calendar: bool,
    /// None where the server doesn't say, which then takes anything.
    kinds: Option<Vec<String>>,
    can_write: Option<bool>,
    name: Option<String>,
    color: Option<String>,
    principal: Option<String>,
    home: Option<String>,
    addresses: Vec<String>,
    data: Option<String>,
}
fn answers(body: &str, at: &Url) -> Option<Vec<Answer>> {
    let xml = Document::parse(body).ok()?;
    let is = |n: &Node, space: &str, name: &str| n.has_tag_name((space, name));
    let text = |n: &Node| n.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect::<String>().trim().to_owned();
    let to = |n: &Node| {
        let href = n.descendants().find(|h| is(h, DAV, "href"))?;
        Some(at.join(&text(&href)).ok()?.to_string())
    };
    let root = xml.root_element();
    if !is(&root, DAV, "multistatus") {
        return None;
    }
    let answer = |response: Node| {
        let href = response.children().find(|n| is(n, DAV, "href"))?;
        let mut a = Answer { url: at.join(&text(&href)).ok()?.to_string(), ..Default::default() };
        for stat in response.children().filter(|n| is(n, DAV, "propstat")) {
            let status = stat.children().find(|n| is(n, DAV, "status")).map(|s| text(&s)).unwrap_or_default();
            if !status.split(' ').nth(1).is_none_or(|s| s.starts_with('2')) {
                continue;
            }
            for p in stat.children().filter(|n| is(n, DAV, "prop")).flat_map(|p| p.children()).filter(Node::is_element) {
                match (p.tag_name().namespace().unwrap_or_default(), p.tag_name().name()) {
                    (DAV, "resourcetype") => a.is_calendar = p.children().any(|n| is(&n, CAL, "calendar")),
                    (DAV, "displayname") => a.name = Some(text(&p)).filter(|n| !n.is_empty()),
                    (DAV, "current-user-principal") => a.principal = to(&p),
                    (DAV, "current-user-privilege-set") => {
                        let grants = |n: Node| [("write"), ("write-content"), ("bind"), ("all")].iter().any(|w| is(&n, DAV, w));
                        a.can_write = Some(p.descendants().any(grants));
                    }
                    (CAL, "calendar-home-set") => a.home = to(&p),
                    (CAL, "calendar-user-address-set") => {
                        a.addresses = p.descendants().filter(|n| is(n, DAV, "href")).filter_map(|h| mail_address(&text(&h))).collect();
                    }
                    (CAL, "supported-calendar-component-set") => {
                        a.kinds = Some(p.children().filter_map(|n| n.attribute("name")).map(str::to_uppercase).collect());
                    }
                    (CAL, "calendar-data") => a.data = Some(p.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect()),
                    (APPLE, "calendar-color") => a.color = color(&text(&p)),
                    _ => {}
                }
            }
        }
        Some(a)
    };
    Some(root.children().filter(|n| is(n, DAV, "response")).filter_map(answer).collect())
}
/// `#RRGGBBAA` and `#RRGGBB`, without the first's transparency.
pub fn color(text: &str) -> Option<String> {
    let hex = text.trim().strip_prefix('#')?;
    (hex.len() >= 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{}", hex[..6].to_lowercase()))
}

const ABOUT: [&str; 6] =
    ["d:resourcetype", "d:displayname", "d:current-user-privilege-set", "a:calendar-color", "c:supported-calendar-component-set", "d:current-user-principal"];

/// The calendars behind an address: a calendar's own, an account's, or only a server's name.
pub fn discover(address: &str, user: &str, ask: Ask) -> Result<Vec<Found>, Failure> {
    let home = Url::parse(address).map_err(|_| Failure::NoCalendars)?;
    let own = || user.contains('@').then(|| user.to_owned()).into_iter().collect::<Vec<_>>();
    let found = |a: &Answer, me: &[String]| {
        let takes = a.kinds.as_ref().is_none_or(|k| k.iter().any(|k| k == "VEVENT"));
        let last = || a.url.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_owned();
        (a.is_calendar && takes).then(|| Found {
            source: Source { id: a.url.clone(), name: a.name.clone().unwrap_or_else(last), color: Some(a.color.clone().unwrap_or_else(|| super::ics::any_color(&a.url))), me: me.to_vec() },
            can_write: a.can_write.unwrap_or(true),
        })
    };
    // Servers tell of the account at the address itself, at their well-known one, or at their root.
    let places = [address.to_owned(), home.join("/.well-known/caldav").map(String::from).unwrap_or_default(), home.join("/").map(String::from).unwrap_or_default()];
    let (mut principal, mut why) = (None, Failure::NoCalendars);
    for place in places {
        match find(ask, &home, &place, 0, &ABOUT) {
            Ok((_, all)) => {
                if let Some(one) = all.iter().find_map(|a| found(a, &own())) {
                    return Ok(vec![one]);
                }
                principal = all.into_iter().find_map(|a| a.principal);
                if principal.is_some() {
                    break;
                }
            }
            Err(e @ (Failure::Refused | Failure::Network(_))) => return Err(e),
            // Some servers say it this way.
            Err(Failure::Status(403)) => why = Failure::Refused,
            Err(e) => why = e,
        }
    }
    let principal = principal.ok_or(why)?;
    let (_, all) = find(ask, &home, &principal, 0, &["c:calendar-home-set", "c:calendar-user-address-set"])?;
    let mut me: Vec<String> = all.iter().flat_map(|a| a.addresses.clone()).collect();
    for one in own() {
        if !me.contains(&one) {
            me.push(one);
        }
    }
    let shelf = all.into_iter().find_map(|a| a.home).ok_or(Failure::NoCalendars)?;
    let (_, all) = find(ask, &home, &shelf, 1, &ABOUT)?;
    let calendars: Vec<Found> = all.iter().filter_map(|a| found(a, &me)).collect();
    if calendars.is_empty() { Err(Failure::NoCalendars) } else { Ok(calendars) }
}

/// The texts of the events between two moments, series whole.
pub fn read(home: &str, calendar: &str, (from, to): (Timestamp, Timestamp), ask: Ask) -> Result<Vec<String>, Failure> {
    let home = Url::parse(home).map_err(|_| Failure::NoCalendars)?;
    let utc = |t: Timestamp| t.strftime("%Y%m%dT%H%M%SZ").to_string();
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\
         <c:calendar-query xmlns:d=\"{DAV}\" xmlns:c=\"{CAL}\"><d:prop><c:calendar-data/></d:prop>\
         <c:filter><c:comp-filter name=\"VCALENDAR\"><c:comp-filter name=\"VEVENT\">\
         <c:time-range start=\"{}\" end=\"{}\"/></c:comp-filter></c:comp-filter></c:filter></c:calendar-query>",
        utc(from),
        utc(to)
    );
    let request = Request { method: "REPORT", url: calendar.into(), depth: Some(1), kind: "application/xml; charset=utf-8", body };
    let (at, reply) = send(ask, &home, request)?;
    Ok(answers(&reply.body, &at).ok_or(Failure::NoCalendars)?.into_iter().filter_map(|a| a.data).collect())
}

pub fn add(home: &str, calendar: &str, uid: &str, text: String, ask: Ask) -> Result<(), Failure> {
    let home = Url::parse(home).map_err(|_| Failure::NoCalendars)?;
    let url = format!("{}/{uid}.ics", calendar.trim_end_matches('/'));
    send(ask, &home, Request { method: "PUT", url, depth: None, kind: "text/calendar; charset=utf-8", body: text }).map(|_| ())
}

/// The header a name and a password go along in.
pub fn authorization(user: &str, password: &str) -> String {
    use base64::Engine;
    format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}")))
}
