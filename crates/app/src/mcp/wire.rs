//! The two ways to a server: requests over HTTP, or lines to a program of its own.

use super::oauth::Sessions;
use ajar_core::ai::check_address;
use ajar_core::ai::stream::SseParser;
use ajar_core::mcp::oauth::{redirected, Failure};
use ajar_core::mcp::{self, Message, Server};
use ajar_core::{brand, tr};
use ajar_platform::commands::Stop;
use ajar_platform::process::{Heard, Start, Talk, Voice};
use ajar_platform::web::{Ask, Head};
use ajar_platform::{NetError, Platform};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// More than any tool has to say.
const MOST: usize = 8 << 20;

#[derive(Clone, Debug, PartialEq)]
pub enum Trouble {
    SignIn,
    Failed(String),
}
impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::SignIn => Failure::SignInRequired.fmt(f),
            Self::Failed(why) => f.write_str(why),
        }
    }
}
impl From<Failure> for Trouble {
    fn from(f: Failure) -> Self {
        if f == Failure::SignInRequired { Self::SignIn } else { Self::Failed(f.to_string()) }
    }
}
fn failed<T>(why: String) -> Result<T, Trouble> {
    Err(Trouble::Failed(why))
}
pub fn not_running() -> Trouble {
    Trouble::Failed(tr!("The server is not running."))
}
fn patience(method: &str) -> Duration {
    Duration::from_secs(if method == "tools/call" { 60 } else { 15 })
}
/// Hears what a server says unasked.
pub type Told = Arc<dyn Fn(&str) + Send + Sync>;

// ---- HTTP

/// Gives the token to go out with. It is told which one was refused.
pub type Authorize = Box<dyn Fn(Option<&str>) -> Result<String, Failure> + Send + Sync>;
pub struct Http {
    p: Arc<dyn Platform>,
    url: String,
    header: String,
    value: String,
    authorize: Option<Authorize>,
    session: Mutex<Option<String>>,
    next: AtomicI64,
    told: Told,
}
impl Http {
    pub fn new(p: Arc<dyn Platform>, url: &str, header: &str, value: &str, authorize: Option<Authorize>, told: Told) -> Result<Self, Trouble> {
        let url = check_address(url).map_err(|e| Trouble::Failed(e.to_string()))?;
        Ok(Self { p, url, header: header.trim().into(), value: value.into(), authorize, session: Mutex::default(), next: AtomicI64::new(1), told })
    }
    pub fn request(&self, method: &str, params: Option<Value>, stop: &Stop) -> Result<Value, Trouble> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (head, answer) = self.post(mcp::message(Some(id), method, params), patience(method), stop)?;
        self.check(&head)?;
        match answer {
            Some(Message::Response { result, .. }) => Ok(result),
            Some(Message::Failure { message, .. }) => failed(message),
            _ => failed(tr!("The server sent a response %@ could not read.", brand::NAME)),
        }
    }
    pub fn notify(&self, method: &str) {
        let _ = self.post(mcp::message(None, method, None), patience(method), &Stop::default());
    }
    fn check(&self, head: &Head) -> Result<(), Trouble> {
        match head.status {
            200..300 => Ok(()),
            401 | 403 => failed(tr!("The server rejected %@'s credentials.", brand::NAME)),
            // Its own to end; the next request opens another.
            404 if self.session.lock().unwrap().take().is_some() => failed(tr!("The server ended the session.")),
            status => failed(tr!("The server answered HTTP %@.", status.to_string())),
        }
    }
    fn post(&self, body: String, patience: Duration, stop: &Stop) -> Result<(Head, Option<Message>), Trouble> {
        let mut ask = Ask::new("POST", &self.url).header("Content-Type", "application/json").body(body);
        ask = ask.header("Accept", "application/json, text/event-stream").header("MCP-Protocol-Version", mcp::VERSION);
        ask.patience = patience;
        if let Some(session) = &*self.session.lock().unwrap() {
            ask = ask.header("Mcp-Session-Id", session);
        }
        let Some(authorize) = &self.authorize else {
            if !self.header.is_empty() && !self.value.is_empty() {
                ask = ask.header(&self.header, &self.value);
            }
            return self.send(ask, stop);
        };
        let token = authorize(None)?;
        ask = ask.header("Authorization", &format!("Bearer {token}"));
        let first = self.send(ask.clone(), stop)?;
        if first.0.status != 401 {
            return Ok(first);
        }
        let token = authorize(Some(&token))?;
        let second = self.send(ask.header("Authorization", &format!("Bearer {token}")), stop)?;
        if second.0.status == 401 { Err(Trouble::SignIn) } else { Ok(second) }
    }
    /// Follows it to another place on the same server, as Python's move `/mcp` to `/mcp/`, and nowhere else.
    fn send(&self, mut ask: Ask, stop: &Stop) -> Result<(Head, Option<Message>), Trouble> {
        for _ in 0..5 {
            let (head, answer) = self.once(&ask, stop)?;
            let next = head.get("Location").filter(|_| matches!(head.status, 307 | 308)).and_then(|to| redirected(&ask.url, to));
            let Some(next) = next else { return Ok((head, answer)) };
            ask.url = next;
        }
        failed(tr!("The request to the server failed."))
    }
    fn once(&self, ask: &Ask, stop: &Stop) -> Result<(Head, Option<Message>), Trouble> {
        let (mut events, mut body, mut answer, mut size) = (SseParser::default(), vec![], None, 0);
        let mut hear = |text: &str| match mcp::parse(text) {
            m @ (Message::Response { .. } | Message::Failure { .. }) => answer = Some(m),
            Message::Notification { method, .. } => (self.told)(&method),
            _ => {}
        };
        let is_stream = |head: &Head| head.get("Content-Type").is_some_and(|t| t.to_lowercase().starts_with("text/event-stream"));
        let mut has_answer = false;
        let head = self.p.ask(ask, stop, &mut |head, bytes| {
            // A refusal says all in its status.
            if !(200..300).contains(&head.status) {
                return false;
            }
            size += bytes.len();
            if !is_stream(head) {
                body.extend(bytes);
                return size <= MOST;
            }
            for text in events.feed(bytes) {
                has_answer |= matches!(mcp::parse(&text), Message::Response { .. } | Message::Failure { .. });
                hear(&text);
            }
            // The stream may stay open for more, which nobody waits for.
            !has_answer && size <= MOST
        });
        let head = head.map_err(|e| {
            Trouble::Failed(match e {
                NetError::Offline => tr!("No internet connection."),
                NetError::TimedOut => tr!("The server took too long to respond."),
                NetError::Unreachable => tr!("The server could not be reached."),
                _ => tr!("The request to the server failed."),
            })
        })?;
        if is_stream(&head) {
            if !has_answer {
                events.finish().iter().for_each(|text| hear(text));
            }
        } else if size <= MOST {
            hear(&String::from_utf8_lossy(&body));
        }
        if let Some(session) = head.get("Mcp-Session-Id").filter(|_| (200..300).contains(&head.status)) {
            *self.session.lock().unwrap() = Some(session.into());
        }
        Ok((head, answer))
    }
}

// ---- A program

/// The program a server's command names, by its path or as it would be typed.
pub fn locate(p: &dyn Platform, command: &str) -> Option<PathBuf> {
    let command = command.trim();
    let own = match command.strip_prefix('~') {
        Some(rest) => Path::new(&p.home_folder()).join(rest.trim_start_matches(['/', '\\'])),
        None => command.into(),
    };
    if own.is_absolute() {
        return Some(own).filter(|f| f.is_file());
    }
    let lower = command.to_lowercase();
    let end = [".exe", ".cmd", ".bat"].iter().find(|e| lower.ends_with(**e)).map_or(0, |e| e.len());
    p.tool(&command[..command.len() - end], &[])
}
type Waiting = Arc<Mutex<HashMap<i64, Sender<Result<Value, Trouble>>>>>;
pub struct Program {
    talk: Mutex<Option<Talk>>,
    waiting: Waiting,
    next: AtomicI64,
}
impl Program {
    /// `left` hears why it went, after everyone who waited for an answer.
    pub fn start(p: &dyn Platform, command: &str, arguments: &[String], environment: &BTreeMap<String, String>, told: Told, left: impl Fn(String) + Send + 'static) -> Result<Self, Trouble> {
        let program = locate(p, command).ok_or_else(|| Trouble::Failed(tr!("`%@` was not found on this PC.", command)))?;
        let start = Start {
            program,
            words: arguments.to_vec(),
            folder: p.home_folder().into(),
            variables: environment.clone().into_iter().collect(),
            without: vec![],
        };
        let waiting = Waiting::default();
        let of = waiting.clone();
        let mut has_left = false;
        let talk = Talk::open(&start, move |heard, voice| {
            let why = match heard {
                Heard::Line(line) => return hear(&line, voice, &of, &told),
                Heard::TooLong => tr!("The server sent an unterminated oversized response and was disconnected."),
                Heard::Ended { status, said } if said.is_empty() => tr!("The server exited with status %@.", status.unwrap_or(-1).to_string()),
                Heard::Ended { said, .. } => tail(&said),
            };
            let waited = std::mem::take(&mut *of.lock().unwrap());
            waited.into_values().for_each(|w| drop(w.send(failed(why.clone()))));
            if !std::mem::replace(&mut has_left, true) {
                left(why);
            }
        });
        let talk = talk.map_err(|e| Trouble::Failed(e.to_string()))?;
        Ok(Self { talk: Mutex::new(Some(talk)), waiting, next: AtomicI64::new(1) })
    }
    fn say(&self, line: String) -> Result<(), Trouble> {
        self.talk.lock().unwrap().as_ref().map(|t| t.say(line)).ok_or_else(not_running)
    }
    pub fn request(&self, method: &str, params: Option<Value>, stop: &Stop) -> Result<Value, Trouble> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (told, heard) = channel();
        self.waiting.lock().unwrap().insert(id, told);
        let done = self.say(mcp::message(Some(id), method, params)).and_then(|()| {
            let start = Instant::now();
            loop {
                match heard.recv_timeout(Duration::from_millis(25)) {
                    Ok(answer) => return answer,
                    Err(RecvTimeoutError::Disconnected) => return Err(not_running()),
                    Err(RecvTimeoutError::Timeout) if stop.is_set() => return failed(String::new()),
                    Err(RecvTimeoutError::Timeout) if start.elapsed() > patience(method) => {
                        return failed(tr!("The server did not respond in time."));
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
        });
        self.waiting.lock().unwrap().remove(&id);
        done
    }
    pub fn notify(&self, method: &str) {
        let _ = self.say(mcp::message(None, method, None));
    }
    /// The end of its input tells it to go.
    pub fn close(&self) {
        *self.talk.lock().unwrap() = None;
        self.waiting.lock().unwrap().clear();
    }
}
fn hear(line: &str, voice: &Voice, waiting: &Waiting, told: &Told) {
    let answer = |id: i64, answer| {
        if let Some(who) = waiting.lock().unwrap().remove(&id) {
            let _ = who.send(answer);
        }
    };
    match mcp::parse(line) {
        Message::Response { id, result } => answer(id, Ok(result)),
        Message::Failure { id, message } => answer(id, failed(message)),
        Message::Notification { method, .. } => told(&method),
        Message::Request { id, .. } => voice.say(mcp::decline(&id)),
        Message::Invalid => {}
    }
}
/// The end of what it printed on its way out, which is the reason.
fn tail(said: &str) -> String {
    let from = said.len().saturating_sub(8192);
    let from = (from..said.len()).find(|i| said.is_char_boundary(*i)).unwrap_or(0);
    said[from..].trim().into()
}

/// Either one.
pub enum Wire {
    Http(Http),
    Program(Program),
}
impl Wire {
    pub fn open(p: &Arc<dyn Platform>, sessions: &Arc<Sessions>, server: &Server, secrets: &mcp::Secrets, told: Told, left: impl Fn(String) + Send + 'static) -> Result<Self, Trouble> {
        Ok(match &server.transport {
            mcp::Transport::Http { url, header_name } => {
                let authorize = (server.oauth == Some(true)).then(|| {
                    let (sessions, server) = (sessions.clone(), server.clone());
                    Box::new(move |rejected: Option<&str>| sessions.access_token(&server, rejected)) as Authorize
                });
                Self::Http(Http::new(p.clone(), url, header_name, &secrets.header_value, authorize, told)?)
            }
            mcp::Transport::Stdio { command, arguments, .. } => Self::Program(Program::start(&**p, command, arguments, &secrets.environment, told, left)?),
        })
    }
    pub fn request(&self, method: &str, params: Option<Value>, stop: &Stop) -> Result<Value, Trouble> {
        match self {
            Self::Http(h) => h.request(method, params, stop),
            Self::Program(p) => p.request(method, params, stop),
        }
    }
    pub fn notify(&self, method: &str) {
        match self {
            Self::Http(h) => h.notify(method),
            Self::Program(p) => p.notify(method),
        }
    }
    pub fn close(&self) {
        if let Self::Program(p) = self {
            p.close();
        }
    }
}
