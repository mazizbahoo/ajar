//! The small server on this PC through which OpenCode reaches our tools, for as long as one turn lasts.

use super::Toolbox;
use ajar_core::ai::{bounded, servers, Event, Installed, ToolCall, MAX_TURN_RESULT_BYTES};
use ajar_core::tr;
use ajar_platform::commands::Stop;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

const MOST_HEAD: usize = 8192;
const MOST_BODY: usize = 1_048_576;
const MOST_AT_ONCE: usize = 16;

pub struct Bridge {
    /// What OpenCode is told of it.
    pub configuration: String,
    address: std::net::SocketAddr,
    over: Arc<Stop>,
}
struct Shared {
    toolbox: Toolbox,
    bearer: String,
    over: Arc<Stop>,
    /// Calls so far and the bytes they answered. Held during a call: one goes at a time.
    spent: Mutex<(usize, usize)>,
    event: Box<dyn Fn(Event) + Send + Sync>,
    fail: Box<dyn Fn(String) + Send + Sync>,
    open: AtomicUsize,
}

impl Bridge {
    pub fn start(
        toolbox: Toolbox,
        over: Arc<Stop>,
        event: impl Fn(Event) + Send + Sync + 'static,
        fail: impl Fn(String) + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let address = listener.local_addr()?;
        let random = || format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let (bearer, name) = (random(), format!("ajar_{}", Uuid::new_v4().simple()));
        let url = format!("http://{address}/mcp");
        let configuration = servers::open_code_configuration(&name, &url, &bearer, toolbox.tools.len());
        let (event, fail) = (Box::new(event), Box::new(fail));
        let shared = Shared { toolbox, bearer, over: over.clone(), spent: Mutex::default(), event, fail, open: AtomicUsize::new(0) };
        let shared = Arc::new(shared);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if shared.over.is_set() {
                    break;
                }
                if shared.open.fetch_add(1, Ordering::SeqCst) >= MOST_AT_ONCE {
                    shared.open.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let shared = shared.clone();
                std::thread::spawn(move || {
                    serve(&shared, stream);
                    shared.open.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        Ok(Self { configuration, address, over })
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.over.set();
        // Wakes the listener, which then sees that it is over.
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_secs(1));
    }
}

fn serve(shared: &Shared, mut stream: TcpStream) {
    let answer = match read(&mut stream, &shared.bearer) {
        Ok(body) => match respond(shared, &body) {
            Some(answer) => answer,
            None => return drop(stream.shutdown(Shutdown::Both)),
        },
        Err(status) => (status, None),
    };
    let (status, body) = (answer.0, answer.1.map_or(String::new(), |v| v.to_string()));
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body.as_bytes()));
    let _ = stream.shutdown(Shutdown::Write);
}

/// One request and its body, or the status that refuses it. Any page in a browser can reach this port, so whatever
/// lacks the word only OpenCode was told, or comes from a page, gets nothing.
fn read(stream: &mut TcpStream, bearer: &str) -> Result<Vec<u8>, &'static str> {
    const BAD: &str = "400 Bad Request";
    let end = Instant::now() + Duration::from_secs(5);
    let (mut bytes, mut part) = (vec![], [0; 8192]);
    let mut more = |bytes: &mut Vec<u8>| {
        let left = end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or("408 Request Timeout")?;
        stream.set_read_timeout(Some(left)).map_err(|_| BAD)?;
        match stream.read(&mut part) {
            Ok(n @ 1..) => Ok(bytes.extend(&part[..n])),
            _ => Err(BAD),
        }
    };
    let start = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if bytes.len() > MOST_HEAD {
            return Err("431 Request Header Fields Too Large");
        }
        more(&mut bytes)?;
    };
    let head = std::str::from_utf8(&bytes[..start]).map_err(|_| BAD)?;
    let mut lines = head.split("\r\n");
    if lines.next() != Some("POST /mcp HTTP/1.1") {
        return Err("405 Method Not Allowed");
    }
    let mut headers = std::collections::HashMap::new();
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(BAD)?;
        if headers.insert(name.to_ascii_lowercase(), value.trim().to_owned()).is_some() {
            return Err(BAD);
        }
    }
    if headers.get("authorization") != Some(&format!("Bearer {bearer}")) || headers.contains_key("origin") {
        return Err("403 Forbidden");
    }
    let length = headers.get("content-length").and_then(|v| v.parse::<usize>().ok()).filter(|n| (1..=MOST_BODY).contains(n));
    let length = length.filter(|_| !headers.contains_key("transfer-encoding")).ok_or("413 Content Too Large")?;
    let start = start + 4;
    while bytes.len() < start + length {
        more(&mut bytes)?;
    }
    Ok(bytes[start..start + length].to_vec())
}

type Answer = (&'static str, Option<Value>);
fn respond(shared: &Shared, body: &[u8]) -> Option<Answer> {
    let bad = Some(("400 Bad Request", None));
    let Ok(body) = serde_json::from_slice::<Value>(body) else { return bad };
    if body["jsonrpc"] != "2.0" || !body["method"].is_string() {
        return bad;
    }
    let mut is_over = false;
    let answer = servers::bridge(&body, &shared.toolbox.tools, &mut |index, arguments| match call(shared, index, arguments) {
        Some(result) => result,
        None => {
            is_over = true;
            Default::default()
        }
    });
    if is_over {
        return None;
    }
    Some(if answer.is_some() { ("200 OK", answer) } else { ("202 Accepted", None) })
}

/// None once the turn is over.
fn call(shared: &Shared, index: usize, arguments: &Value) -> Option<(String, bool)> {
    let mut spent = shared.spent.lock().unwrap_or_else(|e| e.into_inner());
    if shared.over.is_set() {
        return None;
    }
    let refusal = match shared.toolbox.most {
        Some(most) if spent.0 >= most => Some(tr!("Stopped after %@ rounds of tool calls.", most.to_string())),
        _ if spent.1 >= MAX_TURN_RESULT_BYTES => Some(tr!("%@ returned an oversized response.", Installed::OpenCode.title())),
        _ => None,
    };
    if let Some(message) = refusal {
        shared.over.set();
        (shared.fail)(message);
        return None;
    }
    spent.0 += 1;
    let tool = &shared.toolbox.tools[index];
    let id = Uuid::new_v4().to_string();
    (shared.event)(Event::Call { id: id.clone(), origin: tool.origin.clone(), title: tool.title.clone() });
    let asked = ToolCall { id: id.clone(), name: tool.name.clone(), arguments: arguments.to_string(), thought_signature: None };
    let result = (shared.toolbox.invoke)(&asked, &shared.over);
    if shared.over.is_set() {
        return None;
    }
    (shared.event)(Event::Result { id, is_error: result.is_error });
    let result = bounded(result, &mut spent.1);
    Some((result.content, result.is_error))
}
