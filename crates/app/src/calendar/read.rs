//! What the accounts are, and asking them. Everything here runs off the lock, and nothing of it is ever logged:
//! the address of a published calendar is as good as a password.

use ajar_core::ai::connection::{check_address, is_loopback};
use ajar_core::calc::{Calendar, Timestamp};
use ajar_core::calendar::dav::{self, Failure, Found, Reply, Request};
use ajar_core::calendar::ics::{self, Occurrence};
use ajar_core::settings::Defaults;
use ajar_core::tr;
use ajar_platform::web::Ask;
use ajar_platform::{commands::Stop, NetError, Platform};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

/// All of these belong to this computer: they are in no backup and are not synced.
const ACCOUNTS: &str = "calendarAccounts";
/// What is left out, not what is in, so a calendar that is added later is on.
pub const HIDDEN: &str = "hiddenMeetingCalendars";
pub const DEFAULT: &str = "newEventCalendar";
const MOST: usize = 20 << 20;
const MOST_HOPS: usize = 5;
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// A CalDAV server, with a name and a password.
    Dav,
    /// A calendar published at an address, which is secret itself.
    Link,
    File,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub source: Source,
    #[serde(default)]
    pub name: String,
    /// The server's address or the file's path. Only the host of a published calendar.
    pub address: String,
    #[serde(default)]
    pub user: String,
}
impl Account {
    pub fn all(defaults: &Defaults) -> Vec<Self> {
        defaults.raw(ACCOUNTS).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
    }
    pub fn save(defaults: &mut Defaults, all: &[Self]) {
        defaults.set_raw(ACCOUNTS, serde_json::to_value(all).unwrap_or_default());
    }
    /// Where Windows keeps its password, or its whole address.
    pub fn secret_of(id: &str) -> String {
        format!("calendar:{id}")
    }
    pub fn title(&self) -> String {
        let file = || self.address.rsplit(['\\', '/']).next().unwrap_or_default().to_owned();
        match self.source {
            _ if !self.name.trim().is_empty() => self.name.trim().into(),
            Source::Dav if !self.user.is_empty() => self.user.clone(),
            Source::File => file(),
            _ => host(&self.address),
        }
    }
}
pub fn host(address: &str) -> String {
    url::Url::parse(address).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_else(|| address.into())
}
/// `webcal:` says only what is behind the address. Anything but a server on this PC needs TLS.
pub fn checked(address: &str) -> Result<String, String> {
    let address = address.trim();
    let plain = match address.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("webcal") || scheme.eq_ignore_ascii_case("webcals") => {
            format!("https://{rest}")
        }
        Some(_) => address.to_owned(),
        None => format!("https://{address}"),
    };
    // The slash at the end that the check takes away can matter to a server.
    check_address(&plain).map(|_| plain).map_err(|e| e.to_string())
}

/// A calendar as the settings list it.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub id: String,
    pub account: String,
    pub name: String,
    pub account_name: String,
    pub can_write: bool,
}

/// What the accounts answered last. One that can't be reached keeps it.
#[derive(Default)]
pub struct Shelf(BTreeMap<String, Held>);
#[derive(Default, Clone)]
struct Held {
    name: String,
    found: Vec<Found>,
    texts: BTreeMap<String, Arc<Vec<String>>>,
    /// What the server marked the text with, so it needn't be sent twice.
    marks: Vec<(String, String)>,
    error: Option<String>,
}
impl Shelf {
    pub fn error(&self, account: &str) -> Option<&str> {
        self.0.get(account)?.error.as_deref()
    }
    pub fn listed(&self) -> Vec<Listed> {
        let one = |(id, h): (&String, &Held)| {
            let (id, name) = (id.clone(), h.name.clone());
            h.found
                .iter()
                .map(move |f| Listed {
                    id: f.source.id.clone(),
                    account: id.clone(),
                    name: f.source.name.clone(),
                    account_name: name.clone(),
                    can_write: f.can_write,
                })
                .collect::<Vec<_>>()
        };
        let mut all: Vec<Listed> = self.0.iter().flat_map(one).collect();
        all.sort_by_key(|c| c.name.to_lowercase());
        all
    }
}

fn network(e: NetError) -> String {
    match e {
        NetError::Offline => tr!("No internet connection."),
        NetError::Lost => tr!("The network connection was lost."),
        NetError::TimedOut => tr!("The server took too long to answer."),
        NetError::Unreachable => tr!("The server could not be reached."),
        NetError::Failed | NetError::Status(_) => tr!("The network request failed."),
    }
}
fn told(why: Failure) -> String {
    match why {
        Failure::Refused => tr!("The server refused the user name or password."),
        Failure::NoCalendars => tr!("No calendars were found at this address."),
        Failure::Status(code) => tr!("The server answered with error %@.", code.to_string()),
        Failure::Network(why) => why,
    }
}
fn ask(p: &dyn Platform, ask: &Ask) -> Result<(ajar_platform::web::Head, String), String> {
    let (mut body, mut is_whole) = (vec![], true);
    let head = p.ask(ask, &Stop::default(), &mut |_, piece| {
        body.extend_from_slice(piece);
        is_whole = body.len() <= MOST;
        is_whole
    });
    let head = head.map_err(network)?;
    if !is_whole {
        return Err(tr!("This calendar is too large."));
    }
    Ok((head, String::from_utf8_lossy(&body).into_owned()))
}
/// The asker of a CalDAV account. None without its password.
fn asker<'a>(
    p: &'a dyn Platform,
    a: &Account,
    password: Option<&str>,
) -> Option<impl FnMut(Request) -> Result<Reply, String> + 'a> {
    let kept = || p.secret(&Account::secret_of(&a.id));
    let key = dav::authorization(&a.user, &password.map(str::to_owned).or_else(kept)?);
    Some(move |r: Request| {
        let mut question = Ask::new(r.method, &r.url).header("Authorization", &key).header("Content-Type", r.kind);
        if let Some(depth) = r.depth {
            question = question.header("Depth", &depth.to_string());
        }
        question = question.body(r.body);
        question.patience = PATIENCE;
        let (head, body) = ask(p, &question)?;
        Ok(Reply { status: head.status, location: head.get("location").map(str::to_owned), body })
    })
}
fn no_password() -> String {
    tr!("The saved password could not be read from Credential Manager.")
}

/// A published calendar, or nothing if it is as it was. Follows a move, but never out of TLS.
fn fetch(p: &dyn Platform, address: &str, marks: &[(String, String)]) -> Result<Option<(String, Vec<(String, String)>)>, String> {
    let mut at = checked(address)?;
    for _ in 0..MOST_HOPS {
        let mut question =
            marks.iter().fold(Ask::new("GET", &at).header("Accept", "text/calendar"), |q, (name, value)| q.header(name, value));
        question.patience = PATIENCE;
        let (head, body) = ask(p, &question)?;
        match head.status {
            200 if ics::is_calendar(&body) => {
                let mark = |sent: &str, back: &str| head.get(sent).map(|v| (back.to_owned(), v.to_owned()));
                let marks = [mark("etag", "If-None-Match"), mark("last-modified", "If-Modified-Since")];
                return Ok(Some((body, marks.into_iter().flatten().collect())));
            }
            200 => return Err(tr!("There is no calendar at this address.")),
            304 => return Ok(None),
            301 | 302 | 303 | 307 | 308 => {
                let to = url::Url::parse(&at).ok().and_then(|u| u.join(head.get("location")?).ok()).map(String::from);
                let is_safe = |to: &String| to.starts_with("https://") || is_loopback(&at) && is_loopback(to);
                at = to.filter(is_safe).ok_or_else(|| tr!("There is no calendar at this address."))?;
            }
            401 | 403 | 404 | 410 => return Err(tr!("There is no calendar at this address.")),
            code => return Err(told(Failure::Status(code))),
        }
    }
    Err(tr!("There is no calendar at this address."))
}
/// The one calendar of an account that has only one.
fn only(a: &Account, text: &str) -> Vec<Found> {
    let name = Some(a.name.trim().to_owned()).filter(|n| !n.is_empty()).or_else(|| ics::name(text)).unwrap_or_else(|| a.title());
    let me = Some(a.user.clone()).filter(|u| u.contains('@')).into_iter().collect();
    vec![Found { source: ics::Source { id: a.id.clone(), name, color: Some(ics::color(text, &a.id)), me }, can_write: false }]
}

/// The account as it is kept, if it answers with a calendar. `secret` is its password, or its whole address.
pub fn check(p: &dyn Platform, mut a: Account, secret: &str) -> Result<Account, String> {
    a.user = a.user.trim().into();
    match a.source {
        Source::Dav => {
            a.address = checked(&a.address)?;
            let mut ask = asker(p, &a, Some(secret)).ok_or_else(no_password)?;
            dav::discover(&a.address, &a.user, &mut ask).map(drop).map_err(told)?;
        }
        Source::Link => {
            fetch(p, secret, &[])?;
            a.address = host(&checked(secret)?);
        }
        Source::File => drop(file(&a.address)?),
    }
    Ok(a)
}
fn file(path: &str) -> Result<String, String> {
    let gone = |_| tr!("This file can't be read.");
    if std::fs::metadata(path).map_err(gone)?.len() > MOST as u64 {
        return Err(tr!("This calendar is too large."));
    }
    let text = String::from_utf8_lossy(&std::fs::read(path).map_err(gone)?).into_owned();
    if ics::is_calendar(&text) {
        Ok(text)
    } else {
        Err(tr!("This file is not a calendar."))
    }
}

fn refresh(
    p: &dyn Platform,
    a: &Account,
    held: &mut Held,
    hidden: &HashSet<String>,
    days: (Timestamp, Timestamp),
) -> Result<(), String> {
    match a.source {
        Source::Dav => {
            let mut ask = asker(p, a, None).ok_or_else(no_password)?;
            // Looked for once a start, and again after something went wrong.
            if held.found.is_empty() || held.error.is_some() {
                held.found = dav::discover(&a.address, &a.user, &mut ask).map_err(told)?;
            }
            held.texts.retain(|id, _| held.found.iter().any(|f| f.source.id == *id));
            let mut first = None;
            for f in held.found.iter().filter(|f| !hidden.contains(&f.source.id)) {
                match dav::read(&a.address, &f.source.id, days, &mut ask) {
                    Ok(texts) => drop(held.texts.insert(f.source.id.clone(), Arc::new(texts))),
                    // One the server won't give out must not cost the others.
                    Err(why @ Failure::Status(_)) => drop(first.get_or_insert(why)),
                    Err(why) => return Err(told(why)),
                }
            }
            if let Some(why) = first {
                return Err(told(why));
            }
        }
        Source::Link => {
            let address = p.secret(&Account::secret_of(&a.id)).ok_or_else(no_password)?;
            if let Some((text, marks)) = fetch(p, &address, &held.marks)? {
                held.found = only(a, &text);
                held.marks = marks;
                held.texts = [(a.id.clone(), Arc::new(vec![text]))].into();
            }
        }
        Source::File => {
            let text = file(&a.address)?;
            held.found = only(a, &text);
            held.texts = [(a.id.clone(), Arc::new(vec![text]))].into();
        }
    }
    Ok(())
}

/// Asks every account, and gives all that happens in these days, in the order it does.
pub fn read(
    p: &dyn Platform,
    accounts: &[Account],
    mut shelf: Shelf,
    hidden: &HashSet<String>,
    days: (Timestamp, Timestamp),
    own: &Calendar,
) -> (Shelf, Vec<Occurrence>) {
    shelf.0.retain(|id, _| accounts.iter().any(|a| a.id == *id));
    // At the same time, for one slow server must not hold up the rest.
    let asked: Vec<(String, Held)> = std::thread::scope(|s| {
        let one = |a: &Account| {
            let (a, mut held) = (a.clone(), shelf.0.remove(&a.id).unwrap_or_default());
            s.spawn(move || {
                held.name = a.title();
                held.error = refresh(p, &a, &mut held, hidden, days).err();
                (a.id, held)
            })
        };
        let all: Vec<_> = accounts.iter().map(one).collect();
        all.into_iter().filter_map(|t| t.join().ok()).collect()
    });
    shelf.0.extend(asked);
    let mut out = vec![];
    for held in shelf.0.values() {
        for f in held.found.iter().filter(|f| !hidden.contains(&f.source.id)) {
            if let Some(texts) = held.texts.get(&f.source.id) {
                out.extend(ics::occurrences(texts.iter().map(String::as_str), &f.source, days, own));
            }
        }
    }
    out.sort_by(|a, b| (a.event.start, a.event.end, &a.event.id).cmp(&(b.event.start, b.event.end, &b.event.id)));
    (shelf, out)
}

pub fn add(p: &dyn Platform, a: &Account, calendar: &str, uid: &str, text: String) -> Result<(), String> {
    let mut ask = asker(p, a, None).ok_or_else(no_password)?;
    dav::add(&a.address, calendar, uid, text, &mut ask).map_err(told)
}
