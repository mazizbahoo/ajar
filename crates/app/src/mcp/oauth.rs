//! Signing in to servers: finding out where, coming back from the browser, and keeping the token fresh.

use ajar_core::mcp::oauth::*;
use ajar_core::mcp::{self, Server, Transport};
use ajar_core::{brand, tr};
use ajar_platform::commands::Stop;
use ajar_platform::web::{Ask, Head};
use ajar_platform::{NetError, Platform};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Failure>;
const MOST: usize = 1 << 20;
/// What a token must still have when a request of ours goes out, and when a command borrows it for a whole turn.
const MARGIN: f64 = 60.0;
const LENT: f64 = 600.0;

// ---- Asking

/// No redirect is followed, for a credential may be on board.
pub fn send(p: &dyn Platform, ask: &Ask, stop: &Stop) -> Result<(Head, Vec<u8>)> {
    endpoint(&ask.url)?;
    let mut body = vec![];
    let head = p.ask(ask, stop, &mut |_, bytes| {
        body.extend(bytes);
        body.len() <= MOST
    });
    let head = head.map_err(|e| match e {
        _ if stop.is_set() => Failure::Cancelled,
        NetError::TimedOut => Failure::TimedOut,
        _ => Failure::Network,
    })?;
    if body.len() > MOST { Err(Failure::Network) } else { Ok((head, body)) }
}
fn is_fine(head: &Head) -> bool {
    (200..300).contains(&head.status)
}
fn document(p: &dyn Platform, addresses: Vec<String>, stop: &Stop) -> Result<Vec<u8>> {
    for address in addresses {
        let mut ask = Ask::new("GET", &address).header("Accept", "application/json");
        ask.patience = Duration::from_secs(15);
        match send(p, &ask, stop)? {
            (head, body) if is_fine(&head) => return Ok(body),
            (Head { status: 404 | 405, .. }, _) => {}
            _ => break,
        }
    }
    Err(Failure::InvalidMetadata)
}
/// Knocks without a credential, and follows what the refusal says.
pub fn discover(p: &dyn Platform, url: &str, stop: &Stop) -> Result<Discovery> {
    let resource = resource(url)?;
    let hello = mcp::message(Some(1), "initialize", Some(mcp::handshake("1")));
    let mut ask = Ask::new("POST", endpoint(url)?.as_str()).header("Content-Type", "application/json").body(hello);
    ask = ask.header("Accept", "application/json, text/event-stream");
    ask.patience = Duration::from_secs(15);
    // Only the head counts, and what follows may be a stream without an end.
    let head = p.ask(&ask, stop, &mut |_, _| false).map_err(|_| if stop.is_set() { Failure::Cancelled } else { Failure::Network })?;
    let challenge = challenge(head.get("WWW-Authenticate"));
    let protected = parse_resource(&document(p, resource_metadata_addresses(&resource, &challenge)?, stop)?, &resource)?;
    let issuer = &protected.authorization_servers[0];
    let metadata = parse_server(&document(p, server_metadata_addresses(issuer)?, stop)?, issuer)?;
    Ok(Discovery::new(resource, &challenge, &protected, metadata))
}
pub fn registration(p: &dyn Platform, discovery: &Discovery, credentials: &Credentials, stop: &Stop) -> Result<Registration> {
    if let Some(known) = discovery.registration(credentials)? {
        return Ok(known);
    }
    let address = discovery.metadata.registration_endpoint.as_deref().ok_or(Failure::ClientRequired)?;
    let mut ask = Ask::new("POST", address).header("Accept", "application/json").header("Content-Type", "application/json");
    ask = ask.body(registration_body().to_string());
    ask.patience = Duration::from_secs(30);
    match send(p, &ask, stop) {
        Ok((head, body)) if is_fine(&head) => discovery.parse_registration(&body),
        Err(Failure::Cancelled) => Err(Failure::Cancelled),
        _ => Err(Failure::Registration),
    }
}
pub fn token(p: &dyn Platform, registration: &Registration, grant: Grant, stop: &Stop) -> Result<Token> {
    let previous = if let Grant::Refresh(token) = &grant { Some(*token) } else { None };
    let (headers, body) = token_request(registration, grant)?;
    let mut ask = Ask::new("POST", &registration.token_endpoint).body(body);
    for (name, value) in headers {
        ask = ask.header(name, &value);
    }
    ask.patience = Duration::from_secs(30);
    let (head, body) = send(p, &ask, stop)?;
    if !is_fine(&head) {
        return Err(token_failure(head.status));
    }
    parse_token(&body, previous, p.now())
}
fn random() -> Vec<u8> {
    [*Uuid::new_v4().as_bytes(), *Uuid::new_v4().as_bytes()].concat()
}

// ---- Coming back

/// Waits on this PC for the browser to return, for one good answer.
pub struct Listener(TcpListener);
impl Listener {
    pub fn open() -> Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", PORT)).map_err(|_| Failure::ListenerUnavailable)?;
        listener.set_nonblocking(true).map_err(|_| Failure::ListenerUnavailable)?;
        Ok(Self(listener))
    }
    pub fn code(self, state: &str, issuer: &str, requires_issuer: bool, wait: Duration, stop: &Stop) -> Result<String> {
        let (told, heard) = channel();
        let of = Arc::new(Expected { state: state.into(), issuer: issuer.into(), requires_issuer, open: AtomicUsize::new(0), told: Mutex::new(Some(told)) });
        let start = Instant::now();
        loop {
            match heard.recv_timeout(Duration::from_millis(25)) {
                Ok(answer) => return answer,
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::InvalidCallback),
                Err(RecvTimeoutError::Timeout) if stop.is_set() => return Err(Failure::Cancelled),
                Err(RecvTimeoutError::Timeout) if start.elapsed() > wait => return Err(Failure::TimedOut),
                Err(RecvTimeoutError::Timeout) => {}
            }
            while let Ok((stream, _)) = self.0.accept() {
                if of.open.fetch_add(1, Ordering::SeqCst) >= 16 {
                    of.open.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let of = of.clone();
                std::thread::spawn(move || {
                    let _ = of.hear(stream);
                    of.open.fetch_sub(1, Ordering::SeqCst);
                });
            }
        }
    }
}
struct Expected {
    state: String,
    issuer: String,
    requires_issuer: bool,
    open: AtomicUsize,
    /// Gone once it was answered.
    told: Mutex<Option<Sender<Result<String>>>>,
}
impl Expected {
    fn hear(&self, mut from: TcpStream) -> std::io::Result<()> {
        from.set_nonblocking(false)?;
        let start = Instant::now();
        let (mut bytes, mut part) = (vec![], [0; 1024]);
        while !bytes.windows(4).any(|w| w == b"\r\n\r\n") {
            let left = Duration::from_secs(5).checked_sub(start.elapsed()).filter(|_| bytes.len() < 8192);
            let Some(left) = left.filter(|l| !l.is_zero()) else { return Ok(()) };
            from.set_read_timeout(Some(left))?;
            match from.read(&mut part)? {
                0 => return Ok(()),
                n => bytes.extend(&part[..n]),
            }
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let words: Vec<&str> = text.lines().next().unwrap_or("").split(' ').collect();
        let answer = match words[..] {
            ["GET", target, _] => callback(target, &self.state, &self.issuer, self.requires_issuer),
            _ => Err(Failure::InvalidCallback),
        };
        // Anyone may knock with nonsense; that must not use up the one answer.
        let answer = if answer == Err(Failure::InvalidCallback) { None } else { Some(answer) };
        let told = match &answer {
            Some(_) => match self.told.lock().unwrap().take() {
                Some(told) => Some(told),
                None => return Ok(()),
            },
            None => None,
        };
        let (status, page) = match answer {
            Some(_) => ("200 OK", tr!("Return to %@. You can close this tab.", brand::NAME)),
            None => ("400 Bad Request", tr!("Invalid sign-in response.")),
        };
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Security-Policy: default-src 'none'\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{page}",
            page.len()
        );
        let sent = from.write_all(head.as_bytes()).and_then(|()| from.flush());
        if let (Some(told), Some(answer)) = (told, answer) {
            let _ = told.send(answer);
        }
        sent
    }
}

// ---- Who is signed in

pub fn secret_name(id: Uuid) -> String {
    format!("mcp/{id}")
}
pub fn secrets(p: &dyn Platform, id: Uuid) -> mcp::Secrets {
    p.secret(&secret_name(id)).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
pub fn save_secrets(p: &dyn Platform, id: Uuid, secrets: &mcp::Secrets) -> std::result::Result<(), String> {
    let text = (!secrets.is_empty()).then(|| serde_json::to_string(secrets).unwrap_or_default());
    p.set_secret(&secret_name(id), text.as_deref()).map_err(|e| e.0)
}

/// One exchange that several requests wait for.
#[derive(Default)]
struct Refresh {
    answer: Mutex<Option<Result<String>>>,
    is_done: Condvar,
}
#[derive(Default)]
struct State {
    statuses: HashMap<Uuid, Status>,
    /// Counts what makes an older answer worthless.
    revisions: HashMap<Uuid, u64>,
    refreshes: HashMap<Uuid, Arc<Refresh>>,
    signing_in: Option<(Uuid, Arc<Stop>)>,
}
impl State {
    fn revise(&mut self, id: Uuid) -> u64 {
        let r = self.revisions.entry(id).or_default();
        *r += 1;
        *r
    }
    fn is_current(&self, id: Uuid, revision: u64) -> bool {
        self.revisions.get(&id).copied().unwrap_or_default() == revision
    }
}
/// Told, never under a lock of ours, that something moved.
pub type Changed = Arc<dyn Fn() + Send + Sync>;
pub struct Sessions {
    p: Arc<dyn Platform>,
    changed: Changed,
    state: Mutex<State>,
}
impl Sessions {
    pub fn new(p: Arc<dyn Platform>, changed: Changed) -> Arc<Self> {
        Arc::new(Self { p, changed, state: Mutex::default() })
    }
    pub fn status(&self, id: Uuid) -> Option<Status> {
        self.state.lock().unwrap().statuses.get(&id).cloned()
    }
    fn set(&self, id: Uuid, status: Status) {
        let old = self.state.lock().unwrap().statuses.insert(id, status.clone());
        if old != Some(status) {
            (self.changed)();
        }
    }
    /// Opens the browser and waits for the user to come back from it.
    pub fn sign_in(&self, server: &Server, credentials: &Credentials) -> Result<()> {
        let Transport::Http { url, .. } = &server.transport else { return Err(Failure::InvalidMetadata) };
        let (id, stop) = (server.id, Arc::new(Stop::default()));
        let revision = {
            let mut s = self.state.lock().unwrap();
            if s.signing_in.is_some() {
                return Err(Failure::SignInInProgress);
            }
            s.signing_in = Some((id, stop.clone()));
            s.refreshes.remove(&id);
            s.revise(id)
        };
        self.set(id, Status::SigningIn);
        let done = self.signed_in(url, credentials, &stop).and_then(|own| {
            let s = self.state.lock().unwrap();
            if !s.is_current(id, revision) {
                return Err(Failure::Cancelled);
            }
            let mut stored = secrets(&*self.p, id);
            stored.oauth = Some(own);
            save_secrets(&*self.p, id, &stored).map_err(|_| Failure::InvalidToken)
        });
        let is_current = {
            let mut s = self.state.lock().unwrap();
            s.signing_in = None;
            s.is_current(id, revision)
        };
        if is_current {
            self.set(id, match &done {
                Ok(()) => Status::SignedIn,
                Err(Failure::Cancelled) => Status::SignedOut,
                Err(e) => Status::Failed(e.to_string()),
            });
        }
        done
    }
    fn signed_in(&self, url: &str, credentials: &Credentials, stop: &Stop) -> Result<Credentials> {
        let p = &*self.p;
        let discovery = discover(p, url, stop)?;
        let registration = registration(p, &discovery, credentials, stop)?;
        let ((verifier, challenge), state) = (pkce(&random()), base64_url(&random()));
        let listener = Listener::open()?;
        let page = discovery.authorize_address(&registration, &challenge, &state)?;
        if stop.is_set() {
            return Err(Failure::Cancelled);
        }
        p.open_with(&page, None, false).map_err(|_| Failure::Network)?;
        let requires = discovery.metadata.authorization_response_iss_parameter_supported == Some(true);
        let code = listener.code(&state, &registration.issuer, requires, Duration::from_secs(300), stop)?;
        let token = token(p, &registration, Grant::Code { code: &code, verifier: &verifier }, stop)?;
        Ok(Credentials { registration: Some(registration), token: Some(token), ..credentials.clone() })
    }
    /// The one a request goes out with. `rejected` is one the server would not take.
    pub fn access_token(&self, server: &Server, rejected: Option<&str>) -> Result<String> {
        self.token_lasting(server, rejected, MARGIN)
    }
    /// A command holds it for its whole turn and can't ask for another.
    pub fn lent_token(&self, server: &Server) -> Result<String> {
        match self.token_lasting(server, None, LENT) {
            Err(Failure::SignInRequired) => Err(Failure::SignInRequired),
            Err(_) => self.access_token(server, None),
            fine => fine,
        }
    }
    fn token_lasting(&self, server: &Server, rejected: Option<&str>, margin: f64) -> Result<String> {
        let id = server.id;
        let (refresh, registration, old, revision) = {
            let mut s = self.state.lock().unwrap();
            if s.statuses.get(&id) == Some(&Status::Required) {
                return Err(Failure::SignInRequired);
            }
            let own = secrets(&*self.p, id).oauth;
            let bound = own.as_ref().and_then(|c| Some((c.registration.clone()?, c.token.clone()?)));
            let Some((registration, token)) = bound.filter(|(r, _)| Some(&r.resource) == resource_of(server).as_ref()) else {
                drop(s);
                self.require(server, own.as_ref());
                return Err(Failure::SignInRequired);
            };
            if let Some(waiting) = s.refreshes.get(&id).cloned() {
                drop(s);
                let answer = waiting.is_done.wait_while(waiting.answer.lock().unwrap(), |a| a.is_none()).unwrap();
                return answer.clone().unwrap_or(Err(Failure::Network));
            }
            // Without a refresh token nothing can make it last, and asking for one would end the session.
            let within = if token.refresh_token.is_none() { MARGIN } else { margin };
            if rejected != Some(token.access_token.as_str()) && !token.needs_refresh(self.p.now(), within) {
                return Ok(token.access_token);
            }
            let refresh = Arc::new(Refresh::default());
            s.refreshes.insert(id, refresh.clone());
            (refresh, registration, token, s.revisions.get(&id).copied().unwrap_or_default())
        };
        let new = token(&*self.p, &registration, Grant::Refresh(&old), &Stop::default());
        let (answer, status) = {
            let mut s = self.state.lock().unwrap();
            if s.refreshes.get(&id).is_some_and(|r| Arc::ptr_eq(r, &refresh)) {
                s.refreshes.remove(&id);
            }
            let is_current = s.is_current(id, revision);
            let kept = new.and_then(|new| {
                let mut stored = secrets(&*self.p, id);
                let own = stored.oauth.as_mut().filter(|c| is_current && c.registration.as_ref() == Some(&registration));
                let own = own.ok_or(Failure::Cancelled)?;
                let access = new.access_token.clone();
                own.token = Some(new);
                save_secrets(&*self.p, id, &stored).map_err(|_| Failure::Network)?;
                Ok(access)
            });
            // Only a refused grant ends the session; when nobody answered, the next request tries again.
            let status = match &kept {
                Ok(_) => Some(Status::SignedIn),
                Err(Failure::SignInRequired) if is_current => Some(Status::Required),
                _ => None,
            };
            (kept, status)
        };
        *refresh.answer.lock().unwrap() = Some(answer.clone());
        refresh.is_done.notify_all();
        if let Some(status) = status {
            self.set(id, status);
        }
        answer
    }
    /// The server itself would not have us.
    pub fn require_sign_in(&self, server: &Server) {
        let own = secrets(&*self.p, server.id).oauth;
        self.require(server, own.as_ref());
    }
    /// Trying another address says nothing about the session at the saved one.
    fn require(&self, server: &Server, stored: Option<&Credentials>) {
        let bound = stored.and_then(|c| c.registration.as_ref()).map(|r| &r.resource);
        if bound.is_none_or(|r| Some(r) == resource_of(server).as_ref()) {
            self.set(server.id, Status::Required);
        }
    }

    // These are called while the app's own lock is held, so they tell nobody.

    pub fn sign_out(&self, id: Uuid) -> std::result::Result<(), String> {
        self.invalidate(id);
        let mut s = self.state.lock().unwrap();
        let mut stored = secrets(&*self.p, id);
        if let Some(own) = &mut stored.oauth {
            own.token = None;
        }
        save_secrets(&*self.p, id, &stored)?;
        s.statuses.insert(id, Status::SignedOut);
        Ok(())
    }
    pub fn invalidate(&self, id: Uuid) {
        self.cancel_sign_in(id);
        let mut s = self.state.lock().unwrap();
        s.revise(id);
        s.refreshes.remove(&id);
        s.statuses.remove(&id);
    }
    /// A refresh under way goes on: the server may have spent the old token already.
    pub fn cancel_sign_in(&self, id: Uuid) {
        let mut s = self.state.lock().unwrap();
        let Some((_, stop)) = s.signing_in.clone().filter(|(of, _)| *of == id) else { return };
        s.revise(id);
        s.statuses.insert(id, Status::SignedOut);
        stop.set();
    }
    pub fn stop(&self) {
        let of = self.state.lock().unwrap().signing_in.as_ref().map(|(id, _)| *id);
        if let Some(id) = of {
            self.cancel_sign_in(id);
        }
    }
}
fn resource_of(server: &Server) -> Option<String> {
    match &server.transport {
        Transport::Http { url, .. } => resource(url).ok(),
        Transport::Stdio { .. } => None,
    }
}

