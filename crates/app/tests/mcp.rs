//! Servers as they are reached, signed in to and run, each played by a stand-in. The original's MCPStdioTests,
//! MCPOAuthTests+Network and CallbackListenerTests.

use ajar_app::mcp::connection::{Connection, Status};
use ajar_app::mcp::oauth::*;
use ajar_app::mcp::wire::{Authorize, Http, Trouble};
use ajar_core::mcp::oauth::{self as rules, Credentials, Discovery, Failure, Grant, Registration, Token, REDIRECT};
use ajar_core::mcp::{output, Secrets, Server, Transport};
use ajar_platform::commands::Stop;
use ajar_platform::fake::Fake;
use ajar_platform::web::Ask;
use ajar_platform::Platform;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn stub(name: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/stubs").join(name).to_string_lossy().into_owned()
}
fn until(what: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !what() {
        assert!(Instant::now() < end, "waited too long");
        std::thread::sleep(Duration::from_millis(5));
    }
}
fn nobody() -> Changed {
    Arc::new(|| {})
}
fn fake() -> Arc<Fake> {
    let fake = Fake::default();
    *fake.home.lock().unwrap() = std::env::temp_dir().to_string_lossy().into_owned();
    Arc::new(fake)
}

// ---- A program

fn program(mode: &str) -> Arc<Connection> {
    command("node", &[&stub("mcp.cjs")], &[("MODE", mode), ("API_KEY", "s3cret")])
}
fn command(name: &str, arguments: &[&str], environment: &[(&str, &str)]) -> Arc<Connection> {
    let p = fake();
    let own = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let transport = Transport::Stdio { command: name.into(), arguments: own(arguments), environment_keys: vec![] };
    let mut server = Server::new("Files", transport);
    server.slug = "files".into();
    let secrets = Secrets { environment: environment.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Secrets::default() };
    Connection::new(p.clone(), Sessions::new(p, nobody()), server, secrets, "1", nobody())
}
fn call(c: &Connection, tool: &str, arguments: Value) -> Result<(String, bool), Trouble> {
    c.call(tool, arguments, &Stop::default())
}
#[test]
fn a_program_says_what_it_can_do_and_does_it() {
    let c = program("");
    c.start();
    assert_eq!((c.status(), c.status().label().as_str()), (Status::Ready(2), "2 tools"));
    assert_eq!(c.tools()[0].tool.name, "files__read_file");
    assert_eq!(call(&c, "read_file", json!({ "path": "a b" })), Ok((r#"[{"path":"a b"},"s3cret"]"#.into(), false)));
    assert_eq!(call(&c, "write_file", json!({})), Ok(("read only".into(), true)));
    assert_eq!(call(&c, "fail", json!({})), Err(Trouble::Failed("no such tool".into())));
    c.stop();
    assert_eq!((c.status(), c.tools().len()), (Status::Stopped, 0));
    assert_eq!(call(&c, "read_file", json!({})), Err(Trouble::Failed("The server is not running.".into())));
    // It may start again.
    c.start();
    assert_eq!(c.status(), Status::Ready(2));
}
#[test]
fn what_it_printed_as_it_went_is_the_reason() {
    for (mode, why) in [("refuses", "the server refused to start"), ("quits", "The server exited with status 5.")] {
        let c = program(mode);
        c.start();
        assert_eq!(c.status(), Status::Failed(why.into()));
    }
    let c = program("dies");
    c.start();
    assert_eq!(call(&c, "read_file", json!({})), Err(Trouble::Failed("The server exited with status 4.".into())));
    until(|| c.status() == Status::Failed("The server exited with status 4.".into()));
}
#[test]
fn what_it_asks_of_us_is_declined_and_new_tools_are_found() {
    let c = program("asks");
    c.start();
    until(|| c.tools().iter().any(|t| t.tool.title == "late"));
    assert_eq!(c.status(), Status::Ready(3));
}
#[test]
fn a_call_that_hangs_ends_when_it_is_stopped() {
    let c = program("hangs");
    c.start();
    let stop = Arc::new(Stop::default());
    let of = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        of.set();
    });
    let start = Instant::now();
    assert!(c.call("read_file", json!({}), &stop).is_err() && start.elapsed() < Duration::from_secs(5));
}
#[test]
fn a_command_that_is_not_there_is_named() {
    let c = command("no-such-tool-here", &[], &[]);
    c.start();
    assert_eq!(c.status(), Status::Failed("`no-such-tool-here` was not found on this PC.".into()));
}

// ---- A sign-in

struct OAuth {
    base: String,
    p: Arc<Fake>,
    child: Child,
}
impl Drop for OAuth {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl OAuth {
    fn new() -> Self {
        let mut child = Command::new("node").arg(stub("mcp-oauth.cjs")).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut base = String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut base).unwrap();
        Self { base: base.trim().into(), p: fake(), child }
    }
    fn at(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
    fn sessions(&self) -> Arc<Sessions> {
        Sessions::new(self.p.clone(), nobody())
    }
    fn get(&self, path: &str) -> Value {
        serde_json::from_slice(&send(&*self.p, &Ask::new("GET", &self.at(path)), &Stop::default()).unwrap().1).unwrap()
    }
    fn count(&self, name: &str) -> u64 {
        self.get("/counts")[name].as_u64().unwrap()
    }
    fn registration(&self) -> Registration {
        Registration {
            resource: self.at("/mcp"),
            issuer: self.base.clone(),
            client_id: "fixture-client".into(),
            client_secret: None,
            token_endpoint: self.at("/token"),
            auth_method: "none".into(),
            redirect_uri: REDIRECT.into(),
        }
    }
    fn discovery(&self, methods: Option<Value>) -> Discovery {
        let mut m = json!({
            "issuer": self.base, "authorization_endpoint": self.at("/authorize"), "token_endpoint": self.at("/token"),
            "registration_endpoint": self.at("/register"), "code_challenge_methods_supported": ["S256"],
        });
        if let Some(methods) = methods {
            m["token_endpoint_auth_methods_supported"] = methods;
        }
        let metadata = rules::parse_server(m.to_string().as_bytes(), &self.base).unwrap();
        Discovery { resource: self.at("/mcp"), metadata, scope: None }
    }
    fn server(&self) -> Server {
        let mut server = Server::new("Fixture", Transport::Http { url: self.at("/mcp"), header_name: String::new() });
        server.oauth = Some(true);
        server
    }
    fn signed_in(&self, access: &str, refresh: Option<&str>, expires: f64) -> Server {
        let server = self.server();
        self.keep(&server, access, refresh, expires);
        server
    }
    fn keep(&self, server: &Server, access: &str, refresh: Option<&str>, expires: f64) {
        let token = Token { access_token: access.into(), refresh_token: refresh.map(Into::into), expires_at: Some(expires), scope: None };
        let own = Credentials { registration: Some(self.registration()), token: Some(token), ..Credentials::default() };
        save_secrets(&*self.p, server.id, &Secrets { oauth: Some(own), ..Secrets::default() }).unwrap();
    }
    fn stored(&self, server: &Server) -> Option<Token> {
        secrets(&*self.p, server.id).oauth.unwrap().token
    }
    fn http(&self, path: &str, authorize: impl Fn(Option<&str>) -> Result<String, Failure> + Send + Sync + 'static) -> Http {
        Http::new(self.p.clone(), &self.at(path), "", "", Some(Box::new(authorize) as Authorize), Arc::new(|_: &str| {})).ok().unwrap()
    }
}
fn greet(http: &Http) -> Result<Value, Trouble> {
    http.request("tools/call", Some(json!({ "name": "greet", "arguments": {} })), &Stop::default())
}
#[test]
fn the_refusal_leads_to_where_one_signs_in() {
    let o = OAuth::new();
    let found = discover(&*o.p, &o.at("/mcp"), &Stop::default()).unwrap();
    assert_eq!(found.scope.as_deref(), Some("read"));
    assert_eq!(registration(&*o.p, &found, &Credentials::default(), &Stop::default()).unwrap(), o.registration());
    let grant = Grant::Code { code: "fixture-code", verifier: "v" };
    assert_eq!(token(&*o.p, &o.registration(), grant, &Stop::default()).unwrap().access_token, "fixture-access");
}
#[test]
fn a_supplied_client_is_sent_the_way_its_registration_says() {
    let o = OAuth::new();
    let (open, secret) = (Credentials::supplied("supplied+client", ""), Credentials::supplied("supplied+client", "s3cr:t/="));
    let all = [(None, open), (Some(json!(["client_secret_post", "client_secret_basic"])), secret.clone()), (Some(json!(["none", "client_secret_post"])), secret)];
    for (methods, credentials) in all {
        let registration = registration(&*o.p, &o.discovery(methods), &credentials, &Stop::default()).unwrap();
        token(&*o.p, &registration, Grant::Code { code: "fixture-code", verifier: "v" }, &Stop::default()).unwrap();
    }
    let counts = o.get("/counts");
    assert_eq!(counts["clientAuth"], json!(["none", "basic supplied%2Bclient:s3cr%3At%2F%3D", "post s3cr:t/="]));
    assert_eq!(counts["registrations"], 0);
}
#[test]
fn two_that_need_a_new_token_share_one() {
    let o = OAuth::new();
    let (server, sessions) = (o.signed_in("expired", Some("good"), 0.0), o.sessions());
    let both: Vec<_> = (0..2).map(|_| (sessions.clone(), server.clone())).map(|(s, server)| std::thread::spawn(move || s.access_token(&server, None))).collect();
    for one in both {
        assert_eq!(one.join().unwrap().as_deref(), Ok("fixture-access"));
    }
    assert_eq!(o.stored(&server).unwrap().refresh_token.as_deref(), Some("rotated-refresh"));
    assert_eq!((o.count("refreshes"), sessions.status(server.id)), (1, Some(rules::Status::SignedIn)));
}
#[test]
fn a_signed_in_server_offers_its_tools() {
    let o = OAuth::new();
    let server = o.signed_in("expired", Some("good"), 0.0);
    let c = Connection::new(o.p.clone(), o.sessions(), server.clone(), secrets(&*o.p, server.id), "1", nobody());
    c.start();
    assert_eq!(c.status(), Status::Ready(1));
    assert_eq!(call(&c, "greet", json!({})), Ok(("Hello from OAuth".into(), false)));
}
#[test]
fn a_refused_token_is_renewed_once() {
    let o = OAuth::new();
    let asked = Arc::new(AtomicUsize::new(0));
    let of = asked.clone();
    let http = o.http("/mcp", move |rejected| {
        of.fetch_add(1, Ordering::SeqCst);
        Ok(if rejected.is_none() { "expired" } else { "fixture-access" }.into())
    });
    assert_eq!(output(&greet(&http).unwrap()).0, "Hello from OAuth");
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    let of = asked.clone();
    let http = o.http("/always-401", move |_| {
        of.fetch_add(1, Ordering::SeqCst);
        Ok("expired".into())
    });
    assert_eq!(greet(&http), Err(Trouble::SignIn));
    assert_eq!(asked.load(Ordering::SeqCst), 4);
}
#[test]
fn a_redirect_is_followed_only_on_the_same_server() {
    let o = OAuth::new();
    let fine = |_: Option<&str>| Ok("fixture-access".to_string());
    assert_eq!(output(&greet(&o.http("/mcp-moved", fine)).unwrap()).0, "Hello from OAuth");
    assert_eq!(greet(&o.http("/mcp-away", fine)), Err(Trouble::Failed("The server answered HTTP 307.".into())));
    let ask = Ask::new("GET", &o.at("/redirect")).header("Authorization", "Bearer fixture-access");
    assert_eq!(send(&*o.p, &ask, &Stop::default()).unwrap().0.status, 307);
    assert_eq!(o.count("redirects"), 0);
}
#[test]
fn a_stream_is_left_once_it_has_answered() {
    let o = OAuth::new();
    let heard = Arc::new(Mutex::new(vec![]));
    let of = heard.clone();
    let told = Arc::new(move |method: &str| of.lock().unwrap().push(method.to_owned()));
    let http = Http::new(o.p.clone(), &o.at("/stream"), " X-Api-Key ", "k1", None, told).ok().unwrap();
    let start = Instant::now();
    let answers: Vec<Value> = (0..2).map(|_| http.request("tools/list", None, &Stop::default()).unwrap()).collect();
    assert_eq!(answers[0], json!({ "session": null, "key": "k1", "version": "2025-06-18" }));
    assert_eq!(answers[1]["session"], "s-1");
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(heard.lock().unwrap()[0], "notifications/tools/list_changed");
    assert!(Http::new(o.p.clone(), "http://example.com/mcp", "", "", None, Arc::new(|_: &str| {})).is_err(), "only this PC is reached in plain HTTP");
}
#[test]
fn nobody_is_signed_out_by_a_server_that_is_away() {
    let o = OAuth::new();
    for refresh in ["unavailable", "dropped"] {
        let (server, sessions) = (o.signed_in("expired", Some(refresh), 0.0), o.sessions());
        assert_eq!(sessions.access_token(&server, None), Err(Failure::Network));
        assert_eq!(rules::Status::stored(&o.at("/mcp"), secrets(&*o.p, server.id).oauth.as_ref(), o.p.now()), rules::Status::SignedIn);
        o.keep(&server, "expired", Some("good"), 0.0);
        assert_eq!(sessions.access_token(&server, None).as_deref(), Ok("fixture-access"));
    }
}
#[test]
fn only_signing_out_throws_a_renewal_away() {
    let o = OAuth::new();
    for signs_out in [false, true] {
        let (server, sessions) = (o.signed_in("expired", Some("held"), 0.0), o.sessions());
        let before = o.count("held");
        let (s, of) = (sessions.clone(), server.clone());
        let renewal = std::thread::spawn(move || s.access_token(&of, None));
        until(|| o.count("held") > before);
        if signs_out { sessions.sign_out(server.id).unwrap() } else { sessions.cancel_sign_in(server.id) }
        o.get("/release");
        let answer = renewal.join().unwrap();
        let kept = o.stored(&server);
        if signs_out {
            assert!(answer.is_err() && kept.is_none());
        } else {
            assert_eq!((answer.as_deref(), kept.unwrap().refresh_token.as_deref()), (Ok("fixture-access"), Some("rotated-refresh")));
        }
    }
}
#[test]
fn a_lent_token_outlasts_the_turn_where_it_can() {
    let o = OAuth::new();
    for (refresh, lent) in [(Some("good"), "fixture-access"), (None, "five-minutes"), (Some("unavailable"), "five-minutes")] {
        let (server, sessions) = (o.signed_in("five-minutes", refresh, o.p.now() + 300.0), o.sessions());
        assert_eq!(sessions.access_token(&server, None).as_deref(), Ok("five-minutes"));
        assert_eq!(sessions.lent_token(&server).as_deref(), Ok(lent));
    }
}
#[test]
fn another_address_never_gets_the_token() {
    let o = OAuth::new();
    let (server, sessions) = (o.signed_in("expired", Some("good"), 0.0), o.sessions());
    let mut moved = server.clone();
    moved.transport = Transport::Http { url: o.at("/other"), header_name: String::new() };
    let c = Connection::new(o.p.clone(), sessions.clone(), moved, secrets(&*o.p, server.id), "1", nobody());
    c.start();
    assert_eq!(c.status(), Status::SignInRequired);
    // The saved one is as signed in as before.
    assert_eq!(sessions.access_token(&server, None).as_deref(), Ok("fixture-access"));
    sessions.sign_out(server.id).unwrap();
    assert_eq!((sessions.status(server.id), o.stored(&server)), (Some(rules::Status::SignedOut), None));
    assert_eq!(sessions.access_token(&server, None), Err(Failure::SignInRequired));
}

// ---- Back from the browser. There is one port, so one at a time.

static PORT: Mutex<()> = Mutex::new(());
fn knock(request: &str) -> String {
    let mut to = TcpStream::connect(("127.0.0.1", rules::PORT)).unwrap();
    to.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    let _ = to.read_to_string(&mut answer);
    answer
}
fn listening(wait: Duration, stop: &Arc<Stop>) -> std::thread::JoinHandle<Result<String, Failure>> {
    let (listener, stop) = (Listener::open().unwrap(), stop.clone());
    std::thread::spawn(move || listener.code("state", "https://auth.test", false, wait, &stop))
}
const LONG: Duration = Duration::from_secs(20);
#[test]
fn only_our_own_answer_uses_the_listener_up() {
    let _one = PORT.lock().unwrap_or_else(|e| e.into_inner());
    let waiting = listening(LONG, &Arc::default());
    // One that says nothing keeps nobody waiting.
    let _silent = TcpStream::connect(("127.0.0.1", rules::PORT)).unwrap();
    for bad in ["GET /callback?code=x&state=wrong HTTP/1.1\r\n\r\n", "POST /callback?code=x&state=state HTTP/1.1\r\n\r\n", "GET /favicon.ico HTTP/1.1\r\n\r\n"] {
        let answer = knock(bad);
        assert!(answer.starts_with("HTTP/1.1 400") && answer.contains("Invalid sign-in response."), "{answer}");
    }
    let answer = knock("GET /callback?code=hello&state=state HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(answer.starts_with("HTTP/1.1 200") && answer.contains("Return to Ajar. You can close this tab.") && answer.contains("default-src 'none'"), "{answer}");
    assert_eq!(waiting.join().unwrap().as_deref(), Ok("hello"));
    // The port is free at once.
    let waiting = listening(LONG, &Arc::default());
    knock("GET /callback?error=access_denied&state=state HTTP/1.1\r\n\r\n");
    assert_eq!(waiting.join().unwrap(), Err(Failure::Denied));
}
#[test]
fn the_wait_ends_by_the_clock_and_by_the_user() {
    let _one = PORT.lock().unwrap_or_else(|e| e.into_inner());
    let stop = Arc::new(Stop::default());
    assert_eq!(listening(Duration::from_millis(80), &stop).join().unwrap(), Err(Failure::TimedOut));
    let waiting = listening(LONG, &stop);
    assert_eq!(Listener::open().err(), Some(Failure::ListenerUnavailable), "the port is taken");
    stop.set();
    assert_eq!(waiting.join().unwrap(), Err(Failure::Cancelled));
}
#[test]
fn one_signs_in_through_the_browser() {
    let _one = PORT.lock().unwrap_or_else(|e| e.into_inner());
    let o = OAuth::new();
    let (server, sessions) = (o.server(), o.sessions());
    let (s, of) = (sessions.clone(), server.clone());
    let signing = std::thread::spawn(move || s.sign_in(&of, &Credentials::default()));
    let opened = || o.p.calls.lock().unwrap().iter().find(|c| c.contains("/authorize?")).cloned();
    until(|| opened().is_some());
    assert_eq!(sessions.status(server.id), Some(rules::Status::SigningIn));
    assert_eq!(sessions.sign_in(&o.server(), &Credentials::default()), Err(Failure::SignInInProgress));
    let page = opened().unwrap();
    let state = page.split("state=").nth(1).unwrap().split(['&', ' ', '"']).next().unwrap().to_owned();
    let issuer = rules::escape(&o.base);
    knock(&format!("GET /callback?code=fixture-code&state={state}&iss={issuer} HTTP/1.1\r\n\r\n"));
    assert_eq!(signing.join().unwrap(), Ok(()));
    assert_eq!((sessions.status(server.id), o.stored(&server).unwrap().access_token.as_str()), (Some(rules::Status::SignedIn), "fixture-access"));

    // Turning away from it closes the port, too.
    let other = o.server();
    let (s, of) = (sessions.clone(), other.clone());
    o.p.calls.lock().unwrap().clear();
    let signing = std::thread::spawn(move || s.sign_in(&of, &Credentials::default()));
    until(|| opened().is_some());
    sessions.stop();
    assert_eq!(signing.join().unwrap(), Err(Failure::Cancelled));
    assert_eq!(sessions.status(other.id), Some(rules::Status::SignedOut));
    assert!(Listener::open().is_ok());
}
