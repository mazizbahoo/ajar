//! Requests whose answers are read as they come, such as a model's reply.

use crate::commands::Stop;
use crate::NetError;
use std::io::Read;
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::time::{Duration, Instant};
use ureq::{http, Agent};

#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// How long nothing at all may come.
    pub patience: Duration,
}
impl Ask {
    pub fn new(method: &str, url: &str) -> Self {
        Self { method: method.into(), url: url.into(), headers: vec![], body: vec![], patience: Duration::from_secs(90) }
    }
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        self.headers.push((name.into(), value.into()));
        self
    }
    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }
}
/// How an answer starts, whatever its status.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Head {
    pub status: u16,
    pub headers: Vec<(String, String)>,
}
impl Head {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

enum Part {
    Head(Head),
    Some(Vec<u8>),
    End(Result<(), NetError>),
}

/// Gives `heard` the head with nothing, then every piece, until it answers false. Redirects are not followed:
/// what goes along is often a key. Reading happens on a thread of its own, so `stop` never waits for the server.
pub fn ask(agent: &Agent, ask: &Ask, stop: &Stop, heard: &mut dyn FnMut(&Head, &[u8]) -> bool) -> Result<Head, NetError> {
    let mut request = http::Request::builder().method(ask.method.as_str()).uri(&ask.url);
    for (name, value) in &ask.headers {
        request = request.header(name, value);
    }
    let request = request.body(ask.body.clone()).map_err(|_| NetError::Failed)?;
    let (agent, patience) = (agent.clone(), ask.patience);
    let (told, parts) = sync_channel(16);
    std::thread::spawn(move || {
        let end = read(&agent, request, patience, &|part| told.send(part).is_ok());
        let _ = told.send(Part::End(end));
    });
    let mut head = Head::default();
    let mut last = Instant::now();
    loop {
        if stop.is_set() {
            return Err(NetError::Failed);
        }
        let is_wanted = match parts.recv_timeout(Duration::from_millis(50)) {
            Ok(Part::Head(h)) => {
                head = h;
                heard(&head, &[])
            }
            Ok(Part::Some(bytes)) => heard(&head, &bytes),
            Ok(Part::End(end)) => return end.map(|()| head),
            Err(RecvTimeoutError::Timeout) if last.elapsed() > patience => return Err(NetError::TimedOut),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Err(NetError::Failed),
        };
        if !is_wanted {
            return Ok(head);
        }
        last = Instant::now();
    }
}

fn read(agent: &Agent, request: http::Request<Vec<u8>>, patience: Duration, tell: &dyn Fn(Part) -> bool) -> Result<(), NetError> {
    let request = agent
        .configure_request(request)
        .http_status_as_error(false)
        // Calendar servers are asked with methods of their own.
        .allow_non_standard_methods(true)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_connect(Some(patience))
        .timeout_recv_response(Some(patience))
        // Nobody listens by then; it only keeps a silent connection from staying for good.
        .timeout_global(Some(Duration::from_secs(3600)))
        .build();
    let reply = agent.run(request).map_err(why)?;
    let headers = reply.headers().iter();
    let headers = headers.filter_map(|(n, v)| Some((n.as_str().to_owned(), v.to_str().ok()?.to_owned()))).collect();
    if !tell(Part::Head(Head { status: reply.status().as_u16(), headers })) {
        return Ok(());
    }
    let mut from = reply.into_body().into_reader();
    let mut part = vec![0; 16 * 1024];
    loop {
        match from.read(&mut part) {
            Ok(0) => return Ok(()),
            Ok(n) if tell(Part::Some(part[..n].to_vec())) => {}
            Ok(_) => return Ok(()),
            Err(_) => return Err(NetError::Lost),
        }
    }
}

pub fn why(e: ureq::Error) -> NetError {
    match e {
        ureq::Error::StatusCode(code) => NetError::Status(code),
        ureq::Error::Timeout(_) => NetError::TimedOut,
        // With no connection, a name can't even be looked up.
        ureq::Error::HostNotFound => NetError::Offline,
        ureq::Error::ConnectionFailed => NetError::Unreachable,
        ureq::Error::Io(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => NetError::Unreachable,
        _ => NetError::Failed,
    }
}

/// For servers on this PC, which speak plainly and are never behind a proxy.
pub fn local_agent() -> Agent {
    Agent::config_builder().proxy(None).user_agent("Mozilla/5.0").build().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::Arc;

    /// Answers one request with `pieces`, a moment apart, and gives back what was asked.
    fn server(pieces: &'static [&'static str], hold: Duration) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/v1", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut to, _) = listener.accept().unwrap();
            let mut asked = vec![0; 4096];
            let n = to.read(&mut asked).unwrap();
            for piece in pieces {
                let _ = to.write_all(piece.as_bytes());
                std::thread::sleep(Duration::from_millis(30));
            }
            std::thread::sleep(hold);
            String::from_utf8_lossy(&asked[..n]).into_owned()
        });
        (url, served)
    }
    const OK: &str = "HTTP/1.1 200 OK\r\nX-Kind: Test\r\nConnection: close\r\n\r\n";

    #[test]
    fn an_answer_is_heard_piece_by_piece() {
        let (url, served) = server(&[OK, "one\n", "two\n"], Duration::ZERO);
        let mut heard = vec![];
        let request = Ask::new("POST", &url).header("X-Api-Key", "k").body("{}");
        let head = ask(&local_agent(), &request, &Stop::default(), &mut |_, bytes| {
            heard.push(String::from_utf8_lossy(bytes).into_owned());
            true
        });
        assert_eq!(head.unwrap().get("x-kind"), Some("Test"));
        assert_eq!(heard, ["", "one\n", "two\n"]);
        let asked = served.join().unwrap().to_lowercase();
        assert!(asked.starts_with("post /v1 ") && asked.contains("x-api-key: k"), "{asked}");
    }
    #[test]
    fn a_refusal_and_a_redirect_are_answers_too() {
        let (url, _served) = server(&["HTTP/1.1 401 No\r\nContent-Length: 3\r\n\r\nbad"], Duration::ZERO);
        let mut body = vec![];
        let head = ask(&local_agent(), &Ask::new("GET", &url), &Stop::default(), &mut |_, bytes| {
            body.extend(bytes);
            true
        });
        assert_eq!((head.unwrap().status, &body[..]), (401, &b"bad"[..]));
        let (url, served) = server(&["HTTP/1.1 207 Multi\r\nContent-Length: 0\r\n\r\n"], Duration::ZERO);
        let report = Ask::new("REPORT", &url).body("<x/>");
        assert_eq!(ask(&local_agent(), &report, &Stop::default(), &mut |_, _| true).unwrap().status, 207);
        let asked = served.join().unwrap();
        assert!(asked.starts_with("REPORT /v1 "), "{asked}");
        let (url, _served) = server(&["HTTP/1.1 302 Go\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\n\r\n"], Duration::ZERO);
        assert_eq!(ask(&local_agent(), &Ask::new("GET", &url), &Stop::default(), &mut |_, _| true).unwrap().status, 302);
    }
    #[test]
    fn a_silent_server_holds_nobody_up() {
        let (url, _served) = server(&[OK], Duration::from_secs(20));
        let stop = Arc::new(Stop::default());
        let (later, started) = (stop.clone(), Instant::now());
        let stopped = ask(&local_agent(), &Ask::new("GET", &url), &stop, &mut |_, _| {
            later.set();
            true
        });
        assert_eq!(stopped, Err(NetError::Failed));
        let (url, _served) = server(&[OK], Duration::from_secs(20));
        let mut request = Ask::new("GET", &url);
        request.patience = Duration::from_millis(300);
        assert_eq!(ask(&local_agent(), &request, &Stop::default(), &mut |_, _| true), Err(NetError::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
    #[test]
    fn nobody_there_is_told_apart() {
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let nobody = ask(&local_agent(), &Ask::new("GET", &format!("http://{free}/")), &Stop::default(), &mut |_, _| true);
        assert_eq!(nobody, Err(NetError::Unreachable));
    }
}
