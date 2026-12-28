//! One server from its first hello to its tools and their calls.

use super::oauth::{Changed, Sessions};
use super::wire::{not_running, Trouble, Wire};
use ajar_core::mcp::{self, Secrets, Server, ServerTool};
use ajar_core::counted;
use ajar_core::tr;
use ajar_platform::commands::Stop;
use ajar_platform::Platform;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, Weak};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Stopped,
    SignInRequired,
    Connecting,
    Ready(usize),
    Failed(String),
}
impl Status {
    pub fn label(&self) -> String {
        match self {
            Self::Stopped => tr!("Stopped"),
            Self::SignInRequired => tr!("Sign-in required"),
            Self::Connecting => tr!("Connecting…"),
            Self::Ready(tools) => counted!(*tools, "%@ tool", "%@ tools"),
            Self::Failed(why) => why.clone(),
        }
    }
}
#[derive(Default)]
struct State {
    status: Status,
    tools: Vec<ServerTool>,
    wire: Option<Arc<Wire>>,
    /// Counts the starts and stops, for an answer to an older one to be left alone.
    turn: u64,
    /// One list at a time, or an older one could come last. What changes meanwhile is asked for after it.
    is_listing: bool,
    lists_again: bool,
    /// Ends what the current start still waits for.
    stop: Arc<Stop>,
}
pub struct Connection {
    pub server: Server,
    secrets: Secrets,
    version: String,
    p: Arc<dyn Platform>,
    sessions: Arc<Sessions>,
    changed: Changed,
    state: Mutex<State>,
    own: Weak<Self>,
}
impl Connection {
    pub fn new(p: Arc<dyn Platform>, sessions: Arc<Sessions>, server: Server, secrets: Secrets, version: &str, changed: Changed) -> Arc<Self> {
        Arc::new_cyclic(|own| Self { server, secrets, version: version.into(), p, sessions, changed, state: Mutex::default(), own: own.clone() })
    }
    pub fn status(&self) -> Status {
        self.state.lock().unwrap().status.clone()
    }
    pub fn tools(&self) -> Vec<ServerTool> {
        self.state.lock().unwrap().tools.clone()
    }
    /// Says hello and asks for its tools. A failed one may start again.
    pub fn start(&self) {
        let (turn, stop) = {
            let mut s = self.state.lock().unwrap();
            if matches!(s.status, Status::Connecting | Status::Ready(_)) {
                return;
            }
            (s.status, s.turn, s.stop) = (Status::Connecting, s.turn + 1, Arc::default());
            (s.is_listing, s.lists_again) = (true, false);
            (s.turn, s.stop.clone())
        };
        (self.changed)();
        if let Err(trouble) = self.greet(turn, &stop) {
            self.end(turn, trouble);
        }
    }
    fn greet(&self, turn: u64, stop: &Stop) -> Result<(), Trouble> {
        let (of, on) = (self.own.clone(), self.own.clone());
        let told = move |method: &str| {
            // A server adds and drops tools while it runs, and says so only this way.
            if let Some(c) = of.upgrade().filter(|_| method == "notifications/tools/list_changed") {
                std::thread::spawn(move || c.list_again(turn));
            }
        };
        let left = move |why: String| {
            if let Some(c) = on.upgrade() {
                c.end(turn, Trouble::Failed(why));
            }
        };
        let wire = Arc::new(Wire::open(&self.p, &self.sessions, &self.server, &self.secrets, Arc::new(told), left)?);
        {
            let mut s = self.state.lock().unwrap();
            if s.turn != turn {
                drop(s);
                wire.close();
                return Ok(());
            }
            s.wire = Some(wire.clone());
        }
        wire.request("initialize", Some(mcp::handshake(&self.version)), stop)?;
        wire.notify("notifications/initialized");
        self.keep_tools(turn, &wire.request("tools/list", None, stop)?);
        if self.is_out_of_date(turn) {
            let own = self.own.upgrade();
            std::thread::spawn(move || own.map(|c| c.list(turn, &wire)));
        }
        Ok(())
    }
    fn keep_tools(&self, turn: u64, listed: &Value) {
        {
            let mut s = self.state.lock().unwrap();
            if s.turn != turn {
                return;
            }
            s.tools = mcp::tools(listed, &self.server);
            s.status = Status::Ready(s.tools.len());
        }
        (self.changed)();
    }
    fn list_again(&self, turn: u64) {
        let wire = {
            let mut s = self.state.lock().unwrap();
            let Some(wire) = s.wire.clone().filter(|_| s.turn == turn) else { return };
            if s.is_listing {
                s.lists_again = true;
                return;
            }
            s.is_listing = true;
            wire
        };
        self.list(turn, &wire);
    }
    fn list(&self, turn: u64, wire: &Wire) {
        loop {
            match wire.request("tools/list", None, &Stop::default()) {
                Ok(listed) => self.keep_tools(turn, &listed),
                Err(Trouble::SignIn) => return self.end(turn, Trouble::SignIn),
                Err(_) => {}
            }
            if !self.is_out_of_date(turn) {
                return;
            }
        }
    }
    /// Whether the list changed while it was on its way. If not, the next one may be asked for.
    fn is_out_of_date(&self, turn: u64) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.turn != turn {
            return false;
        }
        s.is_listing = std::mem::take(&mut s.lists_again);
        s.is_listing
    }
    fn end(&self, turn: u64, trouble: Trouble) {
        {
            let mut s = self.state.lock().unwrap();
            if s.turn != turn {
                return;
            }
            s.close();
            s.status = match &trouble {
                Trouble::SignIn => Status::SignInRequired,
                // What it said as it went is the reason, not that it then was gone.
                Trouble::Failed(_) if matches!(s.status, Status::Failed(_)) => return,
                Trouble::Failed(why) => Status::Failed(why.clone()),
            };
        }
        if trouble == Trouble::SignIn {
            self.sessions.require_sign_in(&self.server);
        }
        (self.changed)();
    }
    /// The tool's words, and whether it is an error.
    pub fn call(&self, tool: &str, arguments: Value, stop: &Stop) -> Result<(String, bool), Trouble> {
        let (wire, turn) = {
            let s = self.state.lock().unwrap();
            let wire = s.wire.clone().filter(|_| matches!(s.status, Status::Ready(_))).ok_or_else(not_running)?;
            (wire, s.turn)
        };
        let answer = wire.request("tools/call", Some(json!({ "name": tool, "arguments": arguments })), stop);
        if answer == Err(Trouble::SignIn) {
            self.end(turn, Trouble::SignIn);
        }
        answer.map(|a| mcp::output(&a))
    }
    /// Called with the app's lock held, so it tells nobody.
    pub fn stop(&self) {
        let mut s = self.state.lock().unwrap();
        s.turn += 1;
        s.status = Status::Stopped;
        s.close();
    }
}
impl State {
    fn close(&mut self) {
        self.stop.set();
        self.tools.clear();
        if let Some(wire) = self.wire.take() {
            wire.close();
        }
    }
}
impl Drop for Connection {
    fn drop(&mut self) {
        self.state.lock().unwrap().close();
    }
}
