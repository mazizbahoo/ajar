//! MCP servers at work: which ones run, what a chat may call of them, and who is asked first.

pub mod connection;
pub mod oauth;
pub mod wire;

use crate::ai::Consent;
use crate::dialog::{Button, Dialog, Role, Tone};
use crate::{App, Core};
use ajar_core::ai::{Tool, ToolCall, ToolResult, ToolScope, ToolServer};
use ajar_core::mcp::{self, Secrets, Server, Transport, Trust, Verdict};
use ajar_core::settings::Key;
use ajar_core::{brand, tr};
use ajar_platform::commands::Stop;
use ajar_platform::Platform;
use connection::{Connection, Status};
use oauth::Sessions;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};
use uuid::Uuid;
use wire::Trouble;

/// Servers outlive one summon but not an afternoon.
const IDLE: Duration = Duration::from_secs(600);

#[derive(Default)]
pub struct Mcp {
    pub servers: Vec<Server>,
    live: HashMap<Uuid, Arc<Connection>>,
    sessions: Option<Arc<Sessions>>,
    /// The servers each chat was granted. By chat, since a dialog may outlast a switch to another one.
    granted: HashMap<Uuid, HashSet<Uuid>>,
    used: Option<Instant>,
    /// Somebody waits already to stop what nobody uses.
    is_timed: bool,
}

/// What the user said to a server's first call.
enum Answer {
    Always,
    ThisChat,
    No,
}

impl Mcp {
    /// Who is signed in, if anybody ever asked.
    pub(crate) fn sessions(&self) -> Option<&Arc<Sessions>> {
        self.sessions.as_ref()
    }
}

impl Core {
    pub fn mcp_is_active(&self) -> bool {
        self.defaults.bool(Key::AiEnabled) && self.defaults.bool(Key::McpEnabled)
    }
    pub(crate) fn mcp_server(&self, id: Uuid) -> Option<&Server> {
        self.mcp.servers.iter().find(|s| s.id == id)
    }
    /// What a chat's tools menu lists.
    pub(crate) fn mcp_servers(&self) -> Vec<&Server> {
        let active = self.mcp_is_active();
        self.mcp.servers.iter().filter(|s| active && s.is_enabled).collect()
    }
    pub(crate) fn mcp_slugs(&self) -> HashSet<String> {
        self.mcp_servers().into_iter().map(|s| s.slug.clone()).collect()
    }
    pub(crate) fn mcp_status(&self, id: Uuid) -> Status {
        self.mcp.live.get(&id).map(|c| c.status()).unwrap_or_default()
    }
    /// Drawn again whenever a server or a sign-in moves.
    fn mcp_changed(&self) -> oauth::Changed {
        let app = self.cx.app.clone();
        Arc::new(move || {
            if let Some(app) = app.upgrade() {
                app.with(|_| {});
            }
        })
    }
    pub(crate) fn mcp_sessions(&mut self) -> Arc<Sessions> {
        let (p, changed) = (self.cx.platform.clone(), self.mcp_changed());
        self.mcp.sessions.get_or_insert_with(|| Sessions::new(p, changed)).clone()
    }
    pub(crate) fn load_mcp(&mut self) {
        self.mcp.servers = mcp::read_servers(&self.defaults.get(Key::McpServers).to_string());
    }
    fn store_mcp(&mut self) {
        let all = serde_json::to_value(&self.mcp.servers).unwrap_or_else(|_| json!([]));
        self.defaults.set(Key::McpServers, all);
    }

    // ---- What runs

    /// Off means off: no connection, no program, and nothing offered to a model.
    pub(crate) fn apply_mcp(&mut self) {
        if self.mcp_is_active() {
            self.warm_mcp();
        } else {
            if let Some(sessions) = &self.mcp.sessions {
                sessions.stop();
            }
            self.stop_mcp();
        }
        self.drop_withdrawn_servers(None);
    }
    fn stop_mcp(&mut self) {
        self.mcp.live.drain().for_each(|(_, c)| c.stop());
    }
    /// Codex keeps what it was started with, so a server taken away is taken from it.
    fn drop_withdrawn_servers(&mut self, besides: Option<Uuid>) {
        let offered = self.mcp_servers().into_iter().filter(|s| s.trust != Trust::Never && Some(s.id) != besides);
        let offered = offered.map(|s| s.slug.clone()).collect();
        self.ai.codex(&self.cx).drop_withdrawn(&offered);
    }
    /// On the way into a chat, so the first message doesn't wait for every hello. Tries the failed ones again.
    pub(crate) fn warm_mcp(&mut self) {
        if !self.mcp_is_active() {
            return;
        }
        // Codex and Claude start a copy of every local server themselves.
        let on_commands = self.every_chat_runs_its_own_tools();
        let wanted: Vec<Server> = self.mcp_servers().into_iter().filter(|s| s.trust != Trust::Never && s.runs_here(on_commands)).cloned().collect();
        self.mcp.live.retain(|_, c| {
            let is_wanted = wanted.contains(&c.server);
            if !is_wanted {
                c.stop();
            }
            is_wanted
        });
        let (p, sessions, changed) = (self.cx.platform.clone(), self.mcp_sessions(), self.mcp_changed());
        for server in wanted {
            let connection = self.mcp.live.entry(server.id).or_insert_with(|| {
                let secrets = oauth::secrets(&*p, server.id);
                Connection::new(p.clone(), sessions.clone(), server, secrets, &self.version, changed.clone())
            });
            if !matches!(connection.status(), Status::Connecting | Status::Ready(_)) {
                let connection = connection.clone();
                std::thread::spawn(move || connection.start());
            }
        }
        self.touch_mcp();
    }
    fn touch_mcp(&mut self) {
        self.mcp.used = Some(Instant::now());
        if !self.mcp.is_timed && !self.mcp.live.is_empty() {
            self.mcp.is_timed = true;
            self.later(IDLE, Self::rest_mcp);
        }
    }
    fn rest_mcp(&mut self) {
        let left = IDLE.saturating_sub(self.mcp.used.map(|u| u.elapsed()).unwrap_or(IDLE));
        if left.is_zero() || self.mcp.live.is_empty() {
            self.mcp.is_timed = false;
            self.stop_mcp();
        } else {
            self.later(left, Self::rest_mcp);
        }
    }
    fn disconnect_mcp(&mut self, id: Uuid) {
        if let Some(connection) = self.mcp.live.remove(&id) {
            connection.stop();
        }
    }

    // ---- What a turn may reach

    /// All that is on, or the one server `@slug` named, but never what the chat's menu switched off.
    pub(crate) fn mcp_tools(&self, slug: Option<&str>, scope: &ToolScope) -> Vec<Tool> {
        if !self.mcp_is_active() {
            return vec![];
        }
        let may = |s: &str| scope.allows(s) && slug.is_none_or(|only| only == s);
        // In the user's own order, and only what is trusted now.
        let own = self.mcp.servers.iter().filter(|s| s.trust != Trust::Never && may(&s.slug));
        own.filter_map(|s| self.mcp.live.get(&s.id)).flat_map(|c| c.tools()).map(|t| t.tool).collect()
    }
    /// The same for a command that starts the servers itself. To be asked off the lock: a token may have to be fetched.
    pub(crate) fn mcp_tool_servers(&mut self, slug: Option<&str>, scope: &ToolScope) -> impl FnOnce(&dyn Platform) -> Vec<ToolServer> + Send + 'static {
        let may = |s: &Server| s.trust != Trust::Never && scope.allows(&s.slug) && slug.is_none_or(|only| only == s.slug);
        let servers: Vec<Server> = self.mcp_servers().into_iter().filter(|s| may(s)).cloned().collect();
        let sessions = self.mcp_sessions();
        move |p| {
            let servers = servers.iter().filter_map(|server| {
                let bearer = server.oauth.unwrap_or_default().then(|| sessions.lent_token(server).ok()).flatten();
                server.tool_server(&oauth::secrets(p, server.id), bearer.as_deref())
            });
            servers.collect()
        }
    }

    // ---- What the settings do

    /// A sign-in that is stored already goes on for the same client at the same address.
    fn resolved_secrets(&self, supplied: Secrets, server: &Server) -> Secrets {
        let stored = oauth::secrets(&*self.cx.platform, server.id).oauth;
        let (Some(input), Some(stored), Transport::Http { url, .. }) = (&supplied.oauth, stored, &server.transport) else {
            return supplied;
        };
        let resource = stored.registration.as_ref().map(|r| r.resource.clone());
        let is_same = stored.client_id == input.client_id && stored.client_secret == input.client_secret;
        if !is_same || resource != mcp::oauth::resource(url).ok() {
            return supplied;
        }
        Secrets { oauth: Some(stored), ..supplied }
    }
    pub(crate) fn save_mcp(&mut self, server: Server, secrets: Secrets) -> Result<(), String> {
        let p = self.cx.platform.clone();
        let stored = oauth::secrets(&*p, server.id);
        let secrets = self.resolved_secrets(secrets, &server);
        oauth::save_secrets(&*p, server.id, &secrets)?;
        if secrets.oauth != stored.oauth {
            self.mcp_sessions().invalidate(server.id);
        }
        self.disconnect_mcp(server.id);
        mcp::save_server(&mut self.mcp.servers, server);
        self.store_mcp();
        self.apply_mcp();
        Ok(())
    }
    pub(crate) fn remove_mcp(&mut self, id: Uuid) -> Result<(), String> {
        self.cx.platform.set_secret(&oauth::secret_name(id), None).map_err(|e| e.0)?;
        self.mcp_sessions().invalidate(id);
        self.disconnect_mcp(id);
        self.mcp.servers.retain(|s| s.id != id);
        self.store_mcp();
        self.apply_mcp();
        Ok(())
    }
    /// The editor was closed on a server that was never saved.
    pub(crate) fn discard_unsaved_mcp(&mut self, id: Uuid) {
        if self.mcp_server(id).is_none() {
            self.mcp_sessions().invalidate(id);
            self.act(move |p| p.set_secret(&oauth::secret_name(id), None));
        }
    }
    /// One that came from another PC brings no trust and no secrets: it keeps this PC's or a twin's. Whoever can
    /// write to the folder could name any command or address, so what leads elsewhere stays off until it is allowed here.
    pub fn apply_synced_mcp(&mut self, mut server: Server) {
        if let Some(own) = self.mcp_server(server.id).filter(|own| own.transport == server.transport) {
            server.trust = own.trust;
        } else if let Some(twin) = self.mcp.servers.iter().find(|s| s.is_twin(&server)).cloned() {
            server.trust = twin.trust;
            let p = &*self.cx.platform;
            let _ = oauth::save_secrets(p, server.id, &oauth::secrets(p, twin.id));
        } else {
            // Nor may what was entered for the old address go to the new one.
            if self.cx.platform.set_secret(&oauth::secret_name(server.id), None).is_err() {
                return;
            }
            self.mcp_sessions().invalidate(server.id);
            server.trust = Trust::Never;
        }
        self.disconnect_mcp(server.id);
        mcp::save_server(&mut self.mcp.servers, server);
        self.store_mcp();
        self.apply_mcp();
    }
    pub(crate) fn sign_in_mcp(&mut self, server: Server, secrets: Secrets, then: impl FnOnce(&mut Core, Result<(), String>) + Send + 'static) {
        let credentials = self.resolved_secrets(secrets, &server).oauth.unwrap_or_default();
        let is_saved = self.mcp_server(server.id).is_some_and(|s| s.oauth == Some(true) && s.transport == server.transport);
        if is_saved {
            self.disconnect_mcp(server.id);
        }
        let sessions = self.mcp_sessions();
        self.background(
            move |_| sessions.sign_in(&server, &credentials).map_err(|e| e.to_string()),
            move |c, done| {
                if is_saved {
                    c.apply_mcp();
                }
                then(c, done);
            },
        );
    }
    pub(crate) fn sign_out_mcp(&mut self, id: Uuid) -> Result<(), String> {
        self.mcp_sessions().sign_out(id)?;
        self.disconnect_mcp(id);
        self.drop_withdrawn_servers(Some(id));
        Ok(())
    }
    pub(crate) fn test_mcp(&mut self, server: Server, secrets: Secrets, then: impl FnOnce(&mut Core, Status) + Send + 'static) {
        let secrets = self.resolved_secrets(secrets, &server);
        if server.oauth == Some(true) && secrets.oauth.as_ref().is_none_or(|o| o.token.is_none()) {
            return then(self, Status::SignInRequired);
        }
        let connection = Connection::new(self.cx.platform.clone(), self.mcp_sessions(), server, secrets, &self.version, Arc::new(|| {}));
        self.background(
            move |_| {
                connection.start();
                let status = connection.status();
                connection.stop();
                status
            },
            then,
        );
    }

    // ---- Consent

    fn verdict(&self, chat: Uuid, slug: &str) -> Option<(Server, Verdict)> {
        let server = self.mcp_servers().into_iter().find(|s| s.slug == slug)?.clone();
        let is_granted = self.mcp.granted.get(&chat).is_some_and(|all| all.contains(&server.id));
        let verdict = server.trust.decide(is_granted);
        Some((server, verdict))
    }
    /// Closing it refuses this one call: only the settings can turn a server away for good.
    fn ask_to_run(&mut self, server: &Server, tool: &str, answer: Sender<Answer>) -> u64 {
        let buttons = vec![
            Button::new(tr!("Always Allow"), Role::Standard),
            Button::new(tr!("Allow This Chat"), Role::Standard),
            Button::new(tr!("Don't Allow"), Role::Cancel),
        ];
        let message = tr!(
            "The model wants to call “%@”. %@ did not write this server and cannot vouch for what it does.",
            tool,
            brand::NAME
        );
        let mut dialog = Dialog::new(tr!("Let %@ run its tools?", server.title()), buttons)
            .message(message)
            .symbol("wrench.and.screwdriver", Tone::Neutral);
        dialog.default_index = 1;
        self.ask(dialog, move |_, i, _| {
            let _ = answer.send([Answer::Always, Answer::ThisChat, Answer::No].into_iter().nth(i).unwrap_or(Answer::No));
        });
        self.dialog_id
    }
}

/// Whether this chat may call the tool. Waits for the user, but not past the reply's end.
pub(crate) fn permit(app: &Weak<App>, chat: Uuid, slug: &str, tool: &str, stop: &Stop) -> bool {
    let Some(app) = app.upgrade() else { return false };
    let Some((server, verdict)) = app.with_state(|c| c.verdict(chat, slug)) else { return false };
    match verdict {
        Verdict::Allow => return true,
        Verdict::Refuse => return false,
        Verdict::Ask => {}
    }
    let (tell, told) = channel();
    let dialog = app.with(|c| c.ask_to_run(&server, tool, tell));
    let answer = loop {
        match told.recv_timeout(Duration::from_millis(50)) {
            Ok(answer) => break answer,
            Err(RecvTimeoutError::Disconnected) => break Answer::No,
            Err(RecvTimeoutError::Timeout) if stop.is_set() => {
                // Nobody is left to hear the answer.
                app.with(|c| (c.dialog_id == dialog).then(|| c.dismiss_dialog()));
                break Answer::No;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    };
    match answer {
        Answer::No => return false,
        Answer::ThisChat => app.with(|c| {
            c.mcp.granted.entry(chat).or_default().insert(server.id);
        }),
        Answer::Always => app.with(|c| {
            if let Some(own) = c.mcp.servers.iter_mut().find(|s| s.id == server.id) {
                own.trust = Trust::Always;
            }
            c.store_mcp();
        }),
    }
    true
}
/// The same as a command asks for it.
pub(crate) fn consent(app: Weak<App>, chat: Uuid) -> Consent {
    Arc::new(move |slug, tool, stop| permit(&app, chat, slug, tool, stop))
}
/// Runs one call of a model. Whatever goes wrong is something it can read.
pub(crate) fn invoke(app: &Weak<App>, chat: Uuid, call: &ToolCall, stop: &Stop) -> ToolResult {
    let failed = |message: &str| ToolResult::failure(&call.id, message);
    let found = app.upgrade().and_then(|app| {
        app.with_state(|c| {
            let c = c.mcp.live.values().find_map(|c| Some((c.clone(), c.tools().into_iter().find(|t| t.tool.name == call.name)?)));
            c.map(|(connection, tool)| (connection, tool.slug, tool.tool.title))
        })
    });
    let Some((connection, slug, tool)) = found else { return failed("That tool is no longer connected.") };
    if !permit(app, chat, &slug, &tool, stop) {
        return failed("The user declined this tool call.");
    }
    if let Some(app) = app.upgrade() {
        app.with(Core::touch_mcp);
    }
    let arguments = serde_json::from_str::<Value>(&call.arguments).unwrap_or_else(|_| json!({}));
    match connection.call(&tool, arguments, stop) {
        Ok((content, is_error)) => ToolResult { call_id: call.id.clone(), content, is_error },
        Err(Trouble::SignIn) => failed(&Status::SignInRequired.label()),
        Err(Trouble::Failed(why)) => failed(&why),
    }
}
