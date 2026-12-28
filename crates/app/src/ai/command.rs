//! The installed commands at work: what they can do, asked once, and one reply from one of them.

use super::bridge::Bridge;
use super::{Consent, Out, Toolbox};
use ajar_core::ai::installed::{self, Account, Command, Launch, Model, Phase, Status, TurnFiles};
use ajar_core::ai::installed_stream::decode;
use ajar_core::ai::{attachments, plan_usage, servers, Event, Image, Installed, Request, Role, ToolServer, Trouble};
use ajar_core::{brand, tr};
use ajar_platform::commands::Stop;
use ajar_platform::process::{Heard, Start, Talk};
use ajar_platform::Platform;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// An organisation's own policy, which makes Claude refuse to be told of any server.
pub fn has_managed_policy() -> bool {
    std::env::var_os("ProgramFiles").is_some_and(|f| Path::new(&f).join("ClaudeCode/managed-mcp.json").exists())
}

/// The command to run, or what to tell the user in its place.
pub fn locate(p: &dyn Platform, kind: Installed, launch: &Launch) -> Result<PathBuf, Phase> {
    match launch.command(&p.home_folder(), |path| Path::new(path).is_file()) {
        Command::At(path) => Ok(path.into()),
        Command::Missing(path) => Err(Phase::Failed(installed::missing_command(&path))),
        Command::Automatic => p.tool(kind.command(), &kind.folders()).ok_or(Phase::NotInstalled),
    }
}
fn start(program: &Path, words: Vec<String>, folder: &Path, variables: Vec<(String, String)>) -> Start {
    let mut variables = variables;
    variables.push(("NO_COLOR".into(), "1".into()));
    Start { program: program.into(), words, folder: folder.into(), variables, without: vec![] }
}
fn users(launch: &Launch, kind: Installed) -> Vec<(String, String)> {
    launch.variables(kind).into_iter().collect()
}

/// Runs a command that ends by itself. Answers its status, unless time ran out or `until` had enough, and its output.
pub fn asked(start: &Start, input: Option<String>, wait: Duration, until: &dyn Fn(&str) -> bool) -> (Option<i32>, String) {
    let (told, heard) = channel();
    let Ok(mut talk) = Talk::open(start, move |what, _| drop(told.send(what))) else { return (None, String::new()) };
    let ends_itself = input.is_none();
    if let Some(line) = input {
        talk.say(line);
    }
    // One we wait for with `until` may stop answering once its input ends.
    if ends_itself || !until("") {
        talk.finish();
    }
    let (began, mut output) = (Instant::now(), String::new());
    while let Some(left) = wait.checked_sub(began.elapsed()) {
        match heard.recv_timeout(left) {
            Ok(Heard::Line(line)) => {
                output += &line;
                output.push('\n');
                if !line.is_empty() && until(&line) {
                    return (None, output);
                }
            }
            Ok(Heard::Ended { status, .. }) => return (status, output),
            Ok(Heard::TooLong) | Err(_) => break,
        }
    }
    (None, output)
}
const NEVER: &dyn Fn(&str) -> bool = &|_| false;

/// What one of the four we start for each turn can do. Codex is asked by `Codex::check`.
pub fn probe(p: &dyn Platform, kind: Installed, launch: &Launch, folder: &Path) -> Status {
    let program = match locate(p, kind, launch) {
        Ok(program) => program,
        Err(phase) => return Status { phase, ..Status::default() },
    };
    let _ = std::fs::create_dir_all(folder);
    let run_with = |words: Vec<String>, input: Option<String>, wait: u64| {
        asked(&start(&program, words, folder, users(launch, kind)), input, Duration::from_secs(wait), NEVER)
    };
    let run = |words: &str| run_with(words.split(' ').map(Into::into).collect(), None, 15);
    let mut status = Status { executable: Some(program.to_string_lossy().into()), ..Status::default() };
    let (ended, said) = run("--version");
    if ended != Some(0) {
        status.phase = Phase::Failed(tr!("The installed command could not run."));
        return status;
    }
    status.version = installed::version(&said);
    let found: (Phase, Vec<Model>, Option<Account>) = match kind {
        Installed::Codex => (Phase::Idle, vec![], None),
        Installed::Claude => {
            let (ended, said) = run("auth status --json");
            if ended != Some(0) || !installed::is_signed_in(&said) {
                (Phase::SignInRequired, vec![], None)
            } else {
                // The user's own hooks run before it answers, however slow they are.
                let words = installed::claude_control_words(has_managed_policy());
                let (_, said) = run_with(words, Some(installed::claude_models_request()), 30);
                let models = installed::claude_models(&said);
                let none = || Phase::Failed(tr!("Claude listed no models. Update Claude Code, then Check Again."));
                (if models.is_empty() { none() } else { Phase::Ready }, models, installed::claude_account(&said))
            }
        }
        Installed::OpenCode => {
            let major = status.version.as_deref().and_then(|v| v.split('.').next()?.parse::<u32>().ok());
            if major.is_none_or(|m| m < 2) {
                let old = tr!("%@ needs OpenCode 2. Update OpenCode, then Check Again.", brand::NAME);
                (Phase::Failed(old), vec![], None)
            } else {
                match open_code_models(p, &start(&program, vec![], folder, users(launch, kind))) {
                    Some(models) if models.is_empty() => (Phase::SignInRequired, vec![], None),
                    Some(models) => (Phase::Ready, models, None),
                    None => {
                        let none = tr!("OpenCode could not list its models. Update OpenCode, then Check Again.");
                        (Phase::Failed(none), vec![], None)
                    }
                }
            }
        }
        Installed::Grok => {
            let (ended, said) = run("models");
            let models = installed::grok_models(&said);
            if ended == Some(0) && installed::grok_is_signed_in(&said) && !models.is_empty() {
                (Phase::Ready, models, None)
            } else {
                (Phase::SignInRequired, vec![], None)
            }
        }
        Installed::Cursor => {
            let (ended, said) = run("status --format json");
            if ended != Some(0) || !installed::is_signed_in(&said) {
                (Phase::SignInRequired, vec![], None)
            } else {
                let (ended, said) = run("--list-models");
                let models = installed::cursor_models(&said);
                let is_ready = ended == Some(0) && !models.is_empty();
                (if is_ready { Phase::Ready } else { Phase::Failed(tr!("Cursor returned no models.")) }, models, None)
            }
        }
    };
    (status.phase, status.models, status.account) = found;
    status
}

/// Asks a server of its own, which goes once its input closes. It answers before its plugins are there, and the models
/// come from those.
fn open_code_models(p: &dyn Platform, own: &Start) -> Option<Vec<Model>> {
    use ajar_platform::web::Ask;
    let password = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let mut own = own.clone();
    own.words = "serve --stdio --port 0".split(' ').map(Into::into).collect();
    own.variables.push(("OPENCODE_PASSWORD".into(), password.clone()));
    let end = Instant::now() + Duration::from_secs(30);
    let (told, heard) = channel();
    let _talk = Talk::open(&own, move |what, _| drop(told.send(what))).ok()?;
    let url = loop {
        match heard.recv_timeout(end.checked_duration_since(Instant::now())?).ok()? {
            Heard::Line(line) => {
                let url = serde_json::from_str::<serde_json::Value>(&line).ok().and_then(|v| Some(v["url"].as_str()?.to_owned()));
                // The password goes there, so it has to be this PC.
                if let Some(url) = url.filter(|u| ajar_core::ai::is_loopback(u)) {
                    break url;
                }
            }
            _ => return None,
        }
    };
    let authorization = format!("Basic {}", ajar_core::ai::base64(format!("opencode:{password}").as_bytes()));
    let get = |path: &str| {
        let mut body = vec![];
        let mut ask = Ask::new("GET", &format!("{}{path}", url.trim_end_matches('/'))).header("Authorization", &authorization);
        ask.patience = end.checked_duration_since(Instant::now())?;
        let head = p.ask(&ask, &Stop::default(), &mut |_, bytes| {
            body.extend(bytes);
            body.len() < 32 * 1024 * 1024
        });
        (head.ok()?.status == 200).then(|| String::from_utf8_lossy(&body).into_owned())
    };
    loop {
        let plugins: serde_json::Value = serde_json::from_str(&get("/api/plugin")?).ok()?;
        if !plugins["data"].as_array()?.is_empty() {
            return Some(installed::open_code_models(&get("/api/model")?));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// How much of the plan is used. Claude answers without a turn, once the user's own hooks ran.
pub fn claude_usage(program: &Path, launch: &Launch, folder: &Path) -> plan_usage::Reading {
    let _ = std::fs::create_dir_all(folder);
    let own = start(program, installed::claude_control_words(has_managed_policy()), folder, users(launch, Installed::Claude));
    let answered = |line: &str| line.is_empty() || plan_usage::is_claude_answer(line);
    let (_, said) = asked(&own, Some(plan_usage::claude_request()), Duration::from_secs(30), &answered);
    plan_usage::claude(&said)
}

/// Claude names its own sessions, which costs one small question and no turn.
pub fn claude_title(program: &Path, launch: &Launch, folder: &Path, description: &str) -> Option<String> {
    let words = installed::claude_control_words(has_managed_policy());
    let own = start(program, words, folder, users(launch, Installed::Claude));
    let answered = |line: &str| line.is_empty() || line.contains(installed::TITLE_REQUEST);
    let (_, said) = asked(&own, Some(installed::claude_title_request(description)), Duration::from_secs(15), &answered);
    ajar_core::ai::chat::sanitize_title(&installed::claude_title(&said)?)
}

/// One reply to be had from a command.
pub struct Turn<'a> {
    pub kind: Installed,
    pub model: &'a str,
    pub effort: Option<&'a str>,
    pub launch: &'a Launch,
    /// Where it runs and where its private files are.
    pub folder: &'a Path,
    /// The servers Claude starts itself, and who allows a call.
    pub servers: Vec<ToolServer>,
    pub rounds: Option<usize>,
    pub consent: Option<Consent>,
    /// The tools OpenCode reaches through us.
    pub toolbox: Option<Toolbox>,
}

enum Said {
    Heard(Heard),
    Event(Event),
    Failed(String),
}

/// A turn's private files, gone with it.
#[derive(Default)]
struct Files(Vec<PathBuf>);
impl Files {
    /// Only the user's own account can read what is in our folder.
    fn write(&mut self, folder: &Path, name: String, bytes: &[u8]) -> std::io::Result<String> {
        use std::io::Write;
        let path = folder.join(name);
        self.0.push(path.clone());
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&path)?.write_all(bytes)?;
        Ok(path.to_string_lossy().into())
    }
}
impl Drop for Files {
    fn drop(&mut self) {
        self.0.iter().for_each(|f| _ = std::fs::remove_file(f));
    }
}
const PRIVATE: [&str; 3] = ["ajar-mcp-", "ajar-prompt-", "ajar-image-"];
/// Files a crash left behind.
pub fn remove_old_files(folder: &Path) {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten();
    for file in all.filter(|f| PRIVATE.iter().any(|start| f.file_name().to_string_lossy().starts_with(start))) {
        let _ = std::fs::remove_file(file.path());
    }
}

/// Sets itself when the turn is over, however it ends.
struct Over(Arc<Stop>);
impl Drop for Over {
    fn drop(&mut self) {
        self.0.set();
    }
}

pub fn run(p: &dyn Platform, turn: Turn, request: &Request, stop: &Stop, out: &mut Out) -> Result<(), Trouble> {
    let kind = turn.kind;
    let last = request.messages.iter().rfind(|m| m.role == Role::User);
    if !request.messages.iter().any(|m| m.role == Role::User && (!m.images.is_empty() || !m.text.trim().is_empty())) {
        return Err(Trouble::Unavailable(tr!("There is no user message to send.")));
    }
    let program = locate(p, kind, turn.launch).map_err(|phase| {
        Trouble::Unavailable(match phase {
            Phase::Failed(message) => message,
            _ => tr!("Install %@ before using this model.", kind.title()),
        })
    })?;
    let private = |what: String| move |_| Trouble::Unavailable(what);
    let folder = turn.folder;
    std::fs::create_dir_all(folder).map_err(private(tr!("%@ could not prepare its private AI workspace.", brand::NAME)))?;
    let is_managed = has_managed_policy();
    let armed = if kind == Installed::Claude && !is_managed { turn.servers } else { vec![] };
    let toolbox = turn.toolbox.filter(|t| kind == Installed::OpenCode && !t.tools.is_empty());
    let text = installed::prompt(request, !armed.is_empty() || toolbox.is_some());
    let images: &[Image] = last.map_or(&[], |m| &m.images);

    let (mut files, mut named) = (Files::default(), TurnFiles::default());
    let id = Uuid::new_v4().simple();
    if !armed.is_empty() {
        let made = files.write(folder, format!("ajar-mcp-{id}.json"), servers::claude_configuration(&armed).as_bytes());
        named.servers = Some(made.map_err(private(tr!("%@ could not write its private MCP configuration.", brand::NAME)))?);
    }
    if kind == Installed::Grok {
        let made = files.write(folder, format!("ajar-prompt-{id}.txt"), text.as_bytes());
        named.prompt = Some(made.map_err(private(tr!("%@ could not write its private AI prompt.", brand::NAME)))?);
    }
    if kind == Installed::OpenCode {
        for (i, image) in images.iter().enumerate() {
            // It tells the kind by the file's extension.
            let name = format!("ajar-image-{id}-{i}.{}", attachments::extension_of(&image.mime));
            let made = files.write(folder, name, &image.data);
            named.images.push(made.map_err(private(tr!("%@ could not write its private image attachments.", brand::NAME)))?);
        }
    }

    let (told, heard) = channel();
    let over = Over(Arc::new(Stop::default()));
    let mut variables = users(turn.launch, kind);
    variables.extend(kind.own_variables().into_iter().map(|(name, value)| (name.to_owned(), value)));
    // OpenCode believes this more than the folder it is really in.
    variables.push(("PWD".into(), folder.to_string_lossy().into()));
    let _bridge = match toolbox {
        Some(toolbox) => {
            let (events, failures) = (told.clone(), told.clone());
            let bridge = Bridge::start(
                toolbox,
                over.0.clone(),
                move |event| drop(events.send(Said::Event(event))),
                move |message| drop(failures.send(Said::Failed(message))),
            );
            let bridge = bridge.map_err(|e| Trouble::Failed(tr!("%@ could not start: %@", kind.title(), e.to_string())))?;
            variables.retain(|(name, _)| name != "OPENCODE_CONFIG_CONTENT");
            variables.push(("OPENCODE_CONFIG_CONTENT".into(), bridge.configuration.clone()));
            Some(bridge)
        }
        None => None,
    };
    let handles: Vec<String> = armed.iter().map(|s| s.handle.clone()).collect();
    // With nothing to call a turn is one request.
    let rounds = if armed.is_empty() { Some(1) } else { turn.rounds };
    let words = installed::words(kind, turn.model, turn.effort, &named, &handles, rounds, &folder.to_string_lossy(), is_managed);
    let start = start(&program, words, folder, variables);
    if stop.is_set() {
        return Ok(());
    }
    let hears = told.clone();
    let opened = Talk::open(&start, move |what, _| drop(hears.send(Said::Heard(what))));
    let mut talk = opened.map_err(|e| Trouble::Failed(tr!("%@ could not start: %@", kind.title(), e.to_string())))?;
    match kind {
        Installed::Grok => {}
        // As JSON, so a picture rides beside the text.
        Installed::Claude => talk.say(servers::user_message(&text, images)),
        _ => talk.say(text),
    }
    // Answers to a tool call go the same way, so only then it stays open.
    if armed.is_empty() {
        talk.finish();
    }

    let mut session = None;
    let result = loop {
        if stop.is_set() {
            break Ok(());
        }
        let line = match heard.recv_timeout(Duration::from_millis(50)) {
            Ok(Said::Heard(Heard::Line(line))) => line,
            Ok(Said::Heard(Heard::TooLong)) => {
                break Err(Trouble::Failed(tr!("%@ returned an oversized response.", kind.title())));
            }
            Ok(Said::Heard(Heard::Ended { status, said })) => {
                if status == Some(0) && kind.finishes_at_exit() {
                    out(Event::Finished);
                    break Ok(());
                }
                let said = installed::without_colour(&said).trim().to_owned();
                let bare = || tr!("%@ exited with status %@.", kind.title(), status.map_or("?".into(), |s| s.to_string()));
                break Err(Trouble::Failed(if said.is_empty() { bare() } else { said }));
            }
            Ok(Said::Event(event)) => {
                out(event);
                continue;
            }
            Ok(Said::Failed(message)) => break Err(Trouble::Failed(message)),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break Err(Trouble::Malformed),
        };
        let frame = decode(&line, kind, &armed);
        session = frame.session.or(session);
        if let Some(asked) = frame.asked {
            // The user may take a while, and the next question may come before that.
            let (voice, consent, over) = (talk.voice(), turn.consent.clone(), over.0.clone());
            std::thread::spawn(move || {
                let is_allowed = consent.is_some_and(|consent| consent(&asked.handle, &asked.tool, &over));
                if !over.is_set() {
                    voice.say(servers::answer(&asked, is_allowed, "The user declined this tool call."));
                }
            });
            continue;
        }
        if let Some(id) = frame.unknown_request {
            talk.say(servers::refuse(&id, &format!("{} does not answer this request.", brand::NAME)));
            continue;
        }
        frame.events.into_iter().for_each(&mut *out);
        if frame.hit_cap {
            break Err(Trouble::Failed(match rounds {
                Some(rounds) => tr!("Stopped after %@ rounds of tool calls.", rounds.to_string()),
                None => tr!("%@ could not finish the response.", kind.title()),
            }));
        }
        if let Some(message) = frame.error {
            break Err(Trouble::Failed(message));
        }
        if frame.is_complete {
            out(Event::Finished);
            break Ok(());
        }
    };
    drop(talk);
    if let Some(id) = session {
        forget_session(p, kind, &id, &start);
    }
    result
}

/// Takes the turn out of the tool's own history. It named the session itself, so that name is not trusted.
fn forget_session(p: &dyn Platform, kind: Installed, id: &str, own: &Start) {
    if id.is_empty() || id.starts_with('-') || !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
        return;
    }
    let words = match kind {
        Installed::Grok => vec!["sessions", "delete", id],
        Installed::OpenCode => vec!["session", "delete", id, "--standalone"],
        Installed::Cursor => {
            // It has no command for this; its chats are at `.cursor/chats/<workspace>/<id>`.
            let all = std::fs::read_dir(Path::new(&p.home_folder()).join(".cursor/chats"));
            all.into_iter().flatten().flatten().for_each(|w| _ = std::fs::remove_dir_all(w.path().join(id)));
            return;
        }
        Installed::Claude | Installed::Codex => return,
    };
    let own = Start { words: words.into_iter().map(Into::into).collect(), ..own.clone() };
    std::thread::spawn(move || asked(&own, None, Duration::from_secs(15), NEVER));
}
