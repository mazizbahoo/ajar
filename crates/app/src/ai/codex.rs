//! Codex' own server: one process that stays up for a while, talked to line by line, and the turns that run on it.

use super::command::{asked, locate};
use super::{Consent, Out};
use ajar_core::ai::installed::{self, Account, Launch, Phase, Status};
use ajar_core::ai::servers::{self, Elicitation};
use ajar_core::ai::{row_label, row_title, Event, Installed, Message, Request, Role, ToolServer, Trouble};
use ajar_core::{brand, tr};
use ajar_platform::commands::Stop;
use ajar_platform::process::{Heard, Start, Talk};
use ajar_platform::Platform;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Long enough to span a conversation: starting again takes a second, staying up some memory.
const IDLE: Duration = Duration::from_secs(600);
const PATIENCE: Duration = Duration::from_secs(15);

/// For this one process and never written to the user's own configuration.
const OFF: [&str; 14] = [
    "check_for_update_on_startup",
    "features.apps",
    "features.plugins",
    "features.remote_plugin",
    "features.plugin_sharing",
    "features.shell_tool",
    "features.unified_exec",
    "features.browser_use",
    "features.in_app_browser",
    "features.computer_use",
    "features.image_generation",
    "features.multi_agent",
    "features.hooks",
    "memories.use_memories",
];
fn flags() -> Vec<String> {
    let all = OFF.iter().chain(&["features.workspace_dependencies"]);
    all.flat_map(|key| ["-c".to_string(), format!("{key}=false")]).collect()
}

const SAFETY: &str = "You are providing text generation inside %@. Never execute commands, read local files, inspect the environment, or modify files.";
const SAFETY_WITH_TOOLS: &str = "You are providing text generation inside %@. You may use the MCP tools supplied with this request for anything they offer. Never execute commands, read local files, inspect the environment, or modify files except through them.";
const WEB_SEARCH: &str = "You may use web search when the answer depends on current or external information. For a follow-up, use the sources already in this conversation and search again when more detail or verification is needed. Find the source yourself rather than asking the user for a link you can search for. Cite a source as a markdown link whose text is the publication's name, never \"Read more\" or a URL.";

/// What a turn has to know of one chat to go on in the same thread.
#[derive(Clone)]
struct Conversation {
    thread: String,
    model: String,
    instructions: String,
    web_search: bool,
    /// Role and text of all that was said in it.
    messages: Vec<(Role, String)>,
}
enum Said {
    Note(String, Value),
    /// The answer to `turn/start`.
    Started(Result<Value, String>),
    Gone(String),
}
/// A turn as those who hand things on know it.
struct Route {
    conversation: Option<Uuid>,
    thread: Option<String>,
    said: Sender<Said>,
    servers: Vec<ToolServer>,
    consent: Option<Consent>,
    /// The tool each server's question is about: the item that names it always starts first.
    started: HashMap<String, String>,
    over: Arc<Stop>,
}
type Reply = Box<dyn FnOnce(Result<Value, String>) + Send>;

#[derive(Default)]
struct State {
    talk: Option<Talk>,
    /// Tells one process from the next.
    launch: u64,
    servers: Vec<ToolServer>,
    ids: i64,
    waiting: HashMap<i64, Reply>,
    turns: BTreeMap<u64, Route>,
    turn_ids: u64,
    conversations: HashMap<Uuid, Conversation>,
    /// Threads that were stopped before their turn had an id; the first word of it is answered with a stop.
    armed: HashSet<String>,
    status: Status,
    /// Moves with every use, for only the last one's time to run out.
    used: u64,
}

type OnAccount = Arc<dyn Fn() + Send + Sync>;

/// Shared by every chat.
#[derive(Clone)]
pub struct Codex {
    state: Arc<Mutex<State>>,
    /// Held while one starts it, so nobody starts another.
    starting: Arc<Mutex<()>>,
    folder: PathBuf,
    own_program: String,
    version: String,
    account_changed: OnAccount,
}

/// One reply to be had.
pub struct Turn<'a> {
    pub model: &'a str,
    pub effort: Option<&'a str>,
    pub launch: &'a Launch,
    pub servers: Vec<ToolServer>,
    /// The most calls, where None is no limit.
    pub rounds: Option<usize>,
    pub consent: Option<Consent>,
}

impl Codex {
    /// `own_program` is what the servers with secrets are started through.
    pub fn new(folder: &Path, own_program: &str, version: &str, account_changed: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            state: Arc::default(),
            starting: Arc::default(),
            folder: folder.into(),
            own_program: own_program.into(),
            version: version.into(),
            account_changed: Arc::new(account_changed),
        }
    }
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn is_running(&self) -> bool {
        self.state().talk.is_some()
    }

    // ---- The process

    /// Starts it with these servers, unless it runs with them already.
    fn connect(&self, p: &dyn Platform, launch: &Launch, servers: Option<&[ToolServer]>, stop: &Stop) -> Result<(), String> {
        let _one = self.starting.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut state = self.state();
            state.used += 1;
            // A check has no servers of its own to ask for: whichever process is up will do.
            if state.talk.is_some() && servers.is_none_or(|s| s == state.servers) {
                return Ok(());
            }
        }
        let servers = servers.unwrap_or(&[]);
        let program = locate(p, Installed::Codex, launch).map_err(|phase| match phase {
            Phase::Failed(message) => tr!("Codex could not start: %@", message),
            _ => tr!("Install the Codex CLI to use your Codex account."),
        })?;
        self.state().status.executable = Some(program.to_string_lossy().into());
        let folder = &self.folder;
        std::fs::create_dir_all(folder).map_err(|_| tr!("Codex could not start: %@", tr!("Its private support folder could not be prepared.")))?;
        let mut own = Start {
            program,
            words: [flags(), vec!["mcp".into(), "list".into(), "--json".into()]].concat(),
            folder: folder.clone(),
            variables: launch.variables(Installed::Codex).into_iter().collect(),
            without: vec![],
        };
        // Without this the user's own servers would start inside the chat, so then Codex doesn't start either.
        let (ended, said) = asked(&own, None, PATIENCE, &|_| false);
        let foreign = servers::foreign_names(&said).filter(|_| ended == Some(0));
        let Some(foreign) = foreign else {
            return Err(tr!("Codex could not start: %@", tr!("%@ could not read which MCP servers your Codex configuration runs, so it could not keep them out of the chat. Run “codex mcp list” in a terminal to see why.", brand::NAME)));
        };
        if let Some(name) = servers::unreachable_name(&foreign) {
            return Err(tr!("Codex could not start: %@", tr!("Your Codex MCP server “%@” cannot be kept out of a chat, because a dot or an equals sign in its name cannot be addressed. Rename it in your Codex configuration.", name)));
        }
        if let Some(name) = servers::taken_name(servers, &foreign) {
            return Err(tr!("Codex could not start: %@", tr!("Your Codex configuration has its own MCP server named “%@”. Rename it to use this server with Codex.", name)));
        }
        if stop.is_set() {
            return Err(tr!("Codex stopped."));
        }
        // What it runs is settled when it starts, so the one that is up cannot be talked into it.
        self.end(&tr!("Codex restarted to change the tools another chat can use."));
        own.words = [flags(), servers::codex_words(servers, &foreign, &self.own_program), vec!["app-server".into()]].concat();
        own.variables.extend(servers::codex_environment(servers));
        let id = {
            let mut state = self.state();
            state.launch += 1;
            state.launch
        };
        let me = self.clone();
        let talk = Talk::open(&own, move |what, _| me.heard(id, what)).map_err(|e| tr!("Codex could not start: %@", e.to_string()))?;
        {
            let mut state = self.state();
            // It may have gone before we got here, and then nobody else would notice.
            if state.launch != id {
                let why = if let Phase::Failed(why) = &state.status.phase { why.clone() } else { tr!("Codex stopped.") };
                drop(state);
                drop(talk);
                return Err(why);
            }
            state.talk = Some(talk);
            state.servers = servers.to_vec();
        }
        let client = json!({"name": brand::SCHEME, "title": brand::NAME, "version": self.version});
        let hello = json!({"clientInfo": client, "capabilities": {"experimentalApi": false}});
        if let Err(e) = self.request("initialize", hello, stop) {
            self.end(&tr!("Codex stopped."));
            return Err(e);
        }
        self.say(json!({"method": "initialized", "params": {}}));
        Ok(())
    }
    /// Ends the process and all that runs on it. Its status stays, for it is about the account.
    fn end(&self, why: &str) {
        let (talk, waiting, turns) = {
            let mut state = self.state();
            state.conversations.clear();
            state.armed.clear();
            state.servers.clear();
            state.launch += 1;
            let on_it: Vec<u64> = state.turns.iter().filter(|(_, t)| t.thread.is_some()).map(|(id, _)| *id).collect();
            let turns: Vec<Route> = on_it.into_iter().filter_map(|id| state.turns.remove(&id)).collect();
            (state.talk.take(), std::mem::take(&mut state.waiting), turns)
        };
        waiting.into_values().for_each(|reply| reply(Err(why.into())));
        turns.iter().for_each(|t| _ = t.said.send(Said::Gone(why.into())));
        drop(talk);
    }
    /// Lets go of everything: the account, the process and its turns.
    pub fn stop(&self) {
        self.end(&tr!("Codex stopped."));
        self.state().status = Status::default();
    }
    /// Ends the process when it was started with a server that is no longer offered, unless a turn is on it.
    pub fn drop_withdrawn(&self, offered: &HashSet<String>) {
        let is_stale = {
            let state = self.state();
            state.turns.is_empty() && state.servers.iter().any(|s| !offered.contains(&s.handle))
        };
        if is_stale {
            self.end(&tr!("Codex stopped."));
        }
    }
    /// It goes once nobody used it for a while.
    fn rest(&self) {
        let used = {
            let mut state = self.state();
            state.used += 1;
            state.used
        };
        let me = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(IDLE);
            let is_idle = {
                let state = me.state();
                state.used == used && state.turns.is_empty()
            };
            if is_idle {
                me.end(&tr!("Codex stopped."));
            }
        });
    }

    fn say(&self, line: Value) {
        if let Some(talk) = &self.state().talk {
            talk.say(line.to_string());
        }
    }
    fn post(&self, method: &str, params: Value, reply: Reply) -> i64 {
        let mut state = self.state();
        state.ids += 1;
        let id = state.ids;
        match &state.talk {
            Some(talk) => {
                talk.say(json!({"id": id, "method": method, "params": params}).to_string());
                state.waiting.insert(id, reply);
            }
            None => {
                drop(state);
                reply(Err(tr!("Codex is not running.")));
            }
        }
        id
    }
    fn request(&self, method: &str, params: Value, stop: &Stop) -> Result<Value, String> {
        let (told, answer) = channel();
        let id = self.post(method, params, Box::new(move |a| _ = told.send(a)));
        let end = Instant::now() + PATIENCE;
        loop {
            match answer.recv_timeout(Duration::from_millis(50)) {
                Ok(answer) => return answer,
                Err(RecvTimeoutError::Disconnected) => return Err(tr!("Codex stopped.")),
                Err(RecvTimeoutError::Timeout) if stop.is_set() || Instant::now() > end => {
                    self.state().waiting.remove(&id);
                    return Err(tr!("Codex did not respond in time."));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn heard(&self, launch: u64, what: Heard) {
        if self.state().launch != launch {
            return;
        }
        let gone = match what {
            Heard::Line(line) => return self.line(&line),
            Heard::TooLong => tr!("Codex sent an unterminated oversized response and was disconnected."),
            Heard::Ended { said, .. } if !said.is_empty() => installed::without_colour(&said),
            Heard::Ended { status, .. } => tr!("Codex exited with status %@.", status.map_or("?".into(), |s| s.to_string())),
        };
        self.state().status = Status { phase: Phase::Failed(gone.clone()), ..Status::default() };
        self.end(&gone);
        (self.account_changed)();
    }
    fn line(&self, line: &str) {
        let Ok(message) = serde_json::from_str::<Value>(line) else { return };
        let id = message.get("id").filter(|id| id.is_i64() || id.is_string());
        let params = message["params"].clone();
        match (message["method"].as_str(), id) {
            (Some(method), Some(id)) => self.asked(id.clone(), method, params),
            (Some("account/updated"), None) => (self.account_changed)(),
            (Some(method), None) => self.noted(method, params),
            (None, Some(id)) => {
                let reply = id.as_i64().and_then(|id| self.state().waiting.remove(&id));
                let Some(reply) = reply else { return };
                reply(match message["error"]["message"].as_str() {
                    Some(why) => Err(why.into()),
                    None => Ok(message["result"].clone()),
                });
            }
            (None, None) => {}
        }
    }
    fn noted(&self, method: &str, params: Value) {
        let Some(thread) = params["threadId"].as_str() else { return };
        let mut state = self.state();
        if state.armed.contains(thread) {
            match method {
                "turn/started" => {
                    if let Some(turn) = params["turn"]["id"].as_str() {
                        state.armed.remove(thread);
                        drop(state);
                        self.interrupt(thread, turn);
                    }
                }
                "turn/completed" | "error" => drop(state.armed.remove(thread)),
                _ => {}
            }
            return;
        }
        let Some(route) = state.turns.values_mut().find(|t| t.thread.as_deref() == Some(thread)) else { return };
        let item = &params["item"];
        if method == "item/started" && item["type"] == "mcpToolCall" {
            let handle = item["server"].as_str().and_then(servers::codex_handle);
            if let (Some(handle), Some(tool)) = (handle, item["tool"].as_str()) {
                route.started.insert(handle.into(), tool.into());
            }
        }
        let _ = route.said.send(Said::Note(method.into(), params));
    }
    fn interrupt(&self, thread: &str, turn: &str) {
        self.post("turn/interrupt", json!({"threadId": thread, "turnId": turn}), Box::new(|_| {}));
    }
    /// It wants something of us. All but the question about one of our tools is declined.
    fn asked(&self, id: Value, method: &str, params: Value) {
        let decline = json!({"action": "decline"});
        let result = match method {
            "item/commandExecution/requestApproval" | "item/fileChange/requestApproval" => json!({"decision": "cancel"}),
            "item/permissions/requestApproval" => {
                json!({"permissions": {"fileSystem": {"entries": []}, "network": {"enabled": false}}})
            }
            "tool/requestUserInput" => json!({"answers": {}}),
            "mcpServer/elicitation/request" => match Elicitation::read(&params).and_then(|e| self.question(e)) {
                Some((consent, handle, tool, over)) => {
                    let me = self.clone();
                    std::thread::spawn(move || {
                        let is_allowed = consent(&handle, &tool, &over) && !over.is_set();
                        // Never with word to remember it: only Settings may change a standing answer.
                        let action = if is_allowed { "accept" } else { "decline" };
                        me.say(json!({"id": id, "result": {"action": action}}));
                    });
                    return;
                }
                None => decline,
            },
            _ => {
                let message = format!("{} does not expose Codex tools.", brand::NAME);
                return self.say(json!({"id": id, "error": {"code": -32601, "message": message}}));
            }
        };
        self.say(json!({"id": id, "result": result}));
    }
    /// Goes to the turn on its thread, so each chat is asked for its own calls.
    fn question(&self, asked: Elicitation) -> Option<(Consent, String, String, Arc<Stop>)> {
        let state = self.state();
        let route = state.turns.values().find(|t| t.thread.is_some() && t.thread == asked.thread)?;
        let handle = servers::codex_handle(&asked.server).filter(|_| !route.servers.is_empty())?;
        let tool = asked.named_tool.or_else(|| route.started.get(handle).cloned()).unwrap_or(asked.tool);
        Some((route.consent.clone()?, handle.into(), tool, route.over.clone()))
    }

    // ---- The account

    /// What Codex can do and for whom, asking whichever process is up.
    pub fn check(&self, p: &dyn Platform, launch: &Launch) -> Status {
        let stop = Stop::default();
        let failed = |message: String| {
            // Nobody has it is told apart from it being there and failing.
            let is_there = !matches!(locate(p, Installed::Codex, launch), Err(Phase::NotInstalled));
            if is_there { Phase::Failed(message) } else { Phase::NotInstalled }
        };
        let found = self.connect(p, launch, None, &stop).and_then(|()| self.account(&stop));
        let executable = self.state().status.executable.clone();
        let status = match found {
            Ok(status) => Status { executable, ..status },
            Err(message) => Status { phase: failed(message), executable, ..Status::default() },
        };
        self.state().status = status.clone();
        if status.phase == Phase::Ready {
            self.rest();
        } else {
            self.end(&tr!("Codex stopped."));
        }
        status
    }
    fn account(&self, stop: &Stop) -> Result<Status, String> {
        let answer = self.request("account/read", json!({"refreshToken": false}), stop)?;
        let account = &answer["account"];
        let text = |key: &str| account[key].as_str().map(str::to_owned);
        let account = if account.is_object() {
            Some(Account { email: text("email"), plan: text("planType").or_else(|| text("type")) })
        } else if answer["requiresOpenaiAuth"] == false {
            // It is signed in to some other provider.
            None
        } else {
            return Ok(Status { phase: Phase::SignInRequired, ..Status::default() });
        };
        let models = self.request("model/list", json!({"includeHidden": false, "limit": 100}), stop);
        let models = models.map(|m| installed::codex_models(&m)).unwrap_or_default();
        Ok(Status { phase: Phase::Ready, account, models, ..Status::default() })
    }
    /// How much of the plan is used, if the process is up.
    pub fn limits(&self) -> Option<Value> {
        if !self.is_running() {
            return None;
        }
        self.request("account/rateLimits/read", json!({}), &Stop::default()).ok()
    }
    /// Asks a process of its own, so what a chat uses is neither held up nor started again.
    pub fn apart<R>(&self, p: &dyn Platform, launch: &Launch, f: impl FnOnce(&dyn Fn(&str, Value) -> Result<Value, String>) -> Result<R, String>) -> Result<R, String> {
        let other = Self::new(&self.folder, &self.own_program, &self.version, || {});
        let stop = Stop::default();
        other.connect(p, launch, None, &stop)?;
        let result = f(&|method, params| other.request(method, params, &stop));
        other.stop();
        result
    }

    // ---- Turns

    pub fn forget(&self, conversation: Uuid) {
        self.state().conversations.remove(&conversation);
    }

    pub fn run(&self, p: &dyn Platform, turn: Turn, request: &Request, stop: &Stop, out: &mut Out) -> Result<(), Trouble> {
        let says = |m: &Message| m.role == Role::User && (!m.images.is_empty() || !m.text.trim().is_empty());
        let Some(last) = request.messages.iter().rposition(says) else {
            return Err(Trouble::Unavailable(tr!("There is no user message to send.")));
        };
        let quiet = |r: Result<(), Trouble>| if stop.is_set() { Ok(()) } else { r };
        let result = self.connect(p, turn.launch, Some(&turn.servers), stop).map_err(Trouble::Failed);
        if result.is_err() || stop.is_set() {
            return quiet(result);
        }
        if self.state().status.phase != Phase::Ready {
            let found = self.account(stop).map_err(Trouble::Failed);
            let status = match found {
                Ok(status) => status,
                Err(e) => return quiet(Err(e)),
            };
            let is_ready = status.phase == Phase::Ready;
            let executable = self.state().status.executable.clone();
            self.state().status = Status { executable, ..status };
            if !is_ready {
                self.end(&tr!("Codex stopped."));
                return Err(Trouble::Unavailable(tr!("Sign in with `codex login`, then check Codex again.")));
            }
        }
        let (said, heard) = channel();
        let over = Arc::new(Stop::default());
        let key = {
            let mut state = self.state();
            if request.conversation.is_some() && state.turns.values().any(|t| t.conversation == request.conversation) {
                return Err(Trouble::Unavailable(tr!("A reply is already running for this chat.")));
            }
            let models = &state.status.models;
            if !models.is_empty() && !models.iter().any(|m| m.id == turn.model) {
                return Err(Trouble::Unavailable(tr!("%@ is no longer available. Choose another model in Settings.", turn.model)));
            }
            state.turn_ids += 1;
            let key = state.turn_ids;
            let route = Route {
                conversation: request.conversation,
                thread: None,
                said: said.clone(),
                servers: turn.servers.clone(),
                consent: turn.consent.clone(),
                started: HashMap::new(),
                over: over.clone(),
            };
            state.turns.insert(key, route);
            key
        };
        let mut at = At::default();
        let result = self.go(key, &turn, request, last, said, &heard, stop, &mut at, out);
        over.set();
        let was_there = self.state().turns.remove(&key).is_some();
        if let (true, Some(thread), false) = (was_there, &at.thread, at.is_over) {
            match &at.turn {
                Some(turn) => self.interrupt(thread, turn),
                // It has no id yet. The thread remembers, or the turn would run on unseen.
                None if at.is_sent => _ = self.state().armed.insert(thread.clone()),
                None => {}
            }
        }
        if self.state().turns.is_empty() {
            self.rest();
        }
        quiet(result)
    }

    #[allow(clippy::too_many_arguments)]
    fn go(
        &self,
        key: u64,
        turn: &Turn,
        request: &Request,
        last: usize,
        said: Sender<Said>,
        heard: &std::sync::mpsc::Receiver<Said>,
        stop: &Stop,
        at: &mut At,
        out: &mut Out,
    ) -> Result<(), Trouble> {
        let failed = Trouble::Failed;
        let has_tools = !turn.servers.is_empty();
        let approval = if has_tools { "untrusted" } else { "never" };
        let mut kept = self.thread(turn, request, last, approval, stop).map_err(failed)?;
        let thread = kept.thread.clone();
        at.thread = Some(thread.clone());
        match self.state().turns.get_mut(&key) {
            Some(route) => route.thread = Some(thread.clone()),
            None => return Err(failed(tr!("The Codex connection was interrupted."))),
        }
        if stop.is_set() {
            return Ok(());
        }
        let message = &request.messages[last];
        kept.messages.push((Role::User, message.text.clone()));
        let mut input: Vec<Value> = message.images.iter().map(|i| json!({"type": "image", "url": i.data_url()})).collect();
        if !message.text.is_empty() {
            input.insert(0, json!({"type": "text", "text": message.text}));
        }
        let mut params = json!({
            "threadId": thread,
            "model": turn.model,
            "approvalPolicy": approval,
            "sandboxPolicy": {"type": "readOnly", "networkAccess": false},
            "input": input,
        });
        if let Some(effort) = turn.effort {
            params["effort"] = json!(effort);
        }
        at.is_sent = true;
        self.post("turn/start", params, Box::new(move |answer| _ = said.send(Said::Started(answer))));

        let (mut reply, mut part, mut calls) = (String::new(), None::<String>, 0);
        let most = if turn.consent.is_none() { Some(1) } else { turn.rounds };
        loop {
            if stop.is_set() {
                return Ok(());
            }
            let (method, params) = match heard.recv_timeout(Duration::from_millis(50)) {
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(failed(tr!("The Codex connection was interrupted."))),
                Ok(Said::Started(Ok(answer))) => {
                    at.turn = answer["turn"]["id"].as_str().map(str::to_owned).or(at.turn.take());
                    continue;
                }
                Ok(Said::Started(Err(why))) | Ok(Said::Gone(why)) => return Err(failed(why)),
                Ok(Said::Note(method, params)) => (method, params),
            };
            let (item, text) = (&params["item"], |v: &Value, k: &str| v[k].as_str().filter(|t| !t.is_empty()).map(str::to_owned));
            match (method.as_str(), item["type"].as_str().unwrap_or("")) {
                ("item/agentMessage/delta", _) => {
                    if let Some(delta) = text(&params, "delta") {
                        reply += &delta;
                        out(Event::Text(delta));
                    }
                }
                // The summary. What it thinks in full is off, and would say the same again.
                ("item/reasoning/summaryTextDelta", _) => {
                    if let Some(delta) = text(&params, "delta") {
                        let own = format!("{}:{}", params["itemId"].as_str().unwrap_or(""), params["summaryIndex"].as_i64().unwrap_or(0));
                        if part.as_ref().is_some_and(|p| *p != own) {
                            out(Event::Reasoning("\n\n".into()));
                        }
                        part = Some(own);
                        out(Event::Reasoning(delta));
                    }
                }
                ("item/started", "webSearch") => out(Event::Searching(text(item, "query"))),
                ("item/completed", "webSearch") => out(Event::Searched(text(item, "query"))),
                ("item/started", "reasoning") => out(Event::Thinking),
                ("item/started", "mcpToolCall") => {
                    let (Some(id), server) = (text(item, "id"), item["server"].as_str().unwrap_or("")) else { continue };
                    let origin = servers::codex_handle(server).map_or_else(|| row_label(server), |h| row_title(h, &turn.servers));
                    out(Event::Call { id, origin, title: row_label(item["tool"].as_str().unwrap_or("")) });
                    calls += 1;
                    // It names no rounds, so calls are counted, which is stricter.
                    if let Some(most) = most.filter(|most| calls > *most) {
                        return Err(failed(tr!("Stopped after %@ rounds of tool calls.", most.to_string())));
                    }
                }
                ("item/completed", "mcpToolCall") => {
                    if let Some(id) = text(item, "id") {
                        out(Event::Result { id, is_error: item["status"] != "completed" });
                    }
                }
                ("turn/started", _) => at.turn = text(&params["turn"], "id").or(at.turn.take()),
                ("turn/completed", _) => {
                    at.is_over = true;
                    return match params["turn"]["status"].as_str() {
                        Some("completed") => {
                            let has_files = request.messages.iter().any(|m| !m.images.is_empty() || !m.documents.is_empty());
                            if let Some(id) = request.conversation.filter(|_| !has_files) {
                                kept.messages.push((Role::Assistant, reply));
                                self.state().conversations.insert(id, kept);
                            }
                            out(Event::Finished);
                            Ok(())
                        }
                        Some("failed") => {
                            let why = text(&params["turn"]["error"], "message");
                            Err(failed(why.unwrap_or_else(|| tr!("%@ could not finish the response.", "Codex"))))
                        }
                        _ => Err(failed(tr!("The response was interrupted."))),
                    };
                }
                ("error", _) if params["willRetry"] != true => {
                    at.is_over = true;
                    return Err(failed(text(&params["error"], "message").unwrap_or_else(|| tr!("Codex returned an error."))));
                }
                _ => {}
            }
        }
    }

    /// The thread this chat had, when nothing changed under it, or a new one that is told what was said.
    fn thread(&self, turn: &Turn, request: &Request, last: usize, approval: &str, stop: &Stop) -> Result<Conversation, String> {
        let instructions = instructions(request, !turn.servers.is_empty());
        let before = &request.messages[..last];
        let messages: Vec<(Role, String)> =
            before.iter().filter(|m| m.role != Role::System).map(|m| (m.role, m.text.clone())).collect();
        let previous = request.conversation.and_then(|id| self.state().conversations.remove(&id));
        let is_same = |c: &Conversation| {
            c.model == turn.model && c.instructions == instructions && c.web_search == request.web_search && c.messages == messages
        };
        if let Some(previous) = previous.filter(is_same) {
            return Ok(previous);
        }
        let params = json!({
            "model": turn.model,
            "cwd": self.folder,
            "approvalPolicy": approval,
            "sandbox": "read-only",
            "ephemeral": true,
            "config": {"web_search": if request.web_search { "live" } else { "disabled" }},
            "developerInstructions": instructions,
        });
        let answer = self.request("thread/start", params, stop)?;
        let thread = answer["thread"]["id"].as_str().ok_or_else(|| tr!("Codex returned no generation thread."))?.to_owned();
        let items: Vec<Value> = before.iter().filter_map(history_item).collect();
        if !items.is_empty() {
            self.request("thread/inject_items", json!({"threadId": thread, "items": items}), stop)?;
        }
        Ok(Conversation { thread, model: turn.model.into(), instructions, web_search: request.web_search, messages })
    }
}

/// How far a turn got.
#[derive(Default)]
struct At {
    thread: Option<String>,
    turn: Option<String>,
    is_sent: bool,
    /// The server ended it, so there is nothing to stop.
    is_over: bool,
}

fn history_item(m: &Message) -> Option<Value> {
    if m.role == Role::System || (m.images.is_empty() && m.text.trim().is_empty()) {
        return None;
    }
    let (role, kind) = if m.role == Role::User { ("user", "input_text") } else { ("assistant", "output_text") };
    let mut content: Vec<Value> = vec![];
    if !m.text.is_empty() {
        content.push(json!({"type": kind, "text": m.text}));
    }
    content.extend(m.images.iter().map(|i| json!({"type": "input_image", "image_url": i.data_url()})));
    Some(json!({"type": "message", "role": role, "content": content}))
}

fn instructions(request: &Request, has_tools: bool) -> String {
    let own = request.messages.iter().filter(|m| m.role == Role::System).map(|m| m.text.as_str());
    let own = request.instructions.as_deref().into_iter().chain(own).map(str::trim).filter(|t| !t.is_empty());
    let mut allowed = vec![];
    if has_tools {
        allowed.push("the MCP tools supplied with this request");
    }
    if request.web_search {
        allowed.push("web search");
    }
    let tools = if allowed.is_empty() {
        format!("Never invoke tools or access external resources. Use only the request content supplied by {}.", brand::NAME)
    } else {
        format!("The only tools you may use are {}.", allowed.join(" and "))
    };
    let safety = if has_tools { SAFETY_WITH_TOOLS } else { SAFETY }.replace("%@", brand::NAME);
    let search = if request.web_search { WEB_SEARCH } else { "Do not use web search." };
    [safety.as_str(), &tools, search].into_iter().chain(own).collect::<Vec<_>>().join("\n\n")
}
