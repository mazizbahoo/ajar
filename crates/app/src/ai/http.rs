//! One reply from a provider over HTTP, handed on as it comes.

use super::Out;
use ajar_core::ai::stream::Decoder;
use ajar_core::ai::{body, failure, HttpRoute, ProviderKind, Request, Shape, Trouble};
use ajar_core::{brand, tr};
use ajar_platform::commands::Stop;
use ajar_platform::web::Ask;
use ajar_platform::{NetError, Platform};
use std::time::{Duration, Instant};

/// A refusal's body comes with its head; nobody waits longer than this for the rest of one.
const BODY_WAIT: Duration = Duration::from_secs(5);

pub fn stream(p: &dyn Platform, route: &HttpRoute, key: &str, version: &str, request: &Request, stop: &Stop, out: &mut Out) -> Result<(), Trouble> {
    let secrets: Vec<String> = std::iter::once(key.to_owned()).chain(route.headers.values().cloned()).collect();
    let mut decoder = Decoder::new(route.shape(), secrets.clone());
    let (mut refusal, mut trouble, mut since) = (vec![], None, Instant::now());
    let heard = p.ask(&ask(route, key, version, request), stop, &mut |head, bytes| {
        if head.status != 200 {
            if bytes.is_empty() {
                since = Instant::now();
            }
            refusal.extend(bytes);
            return refusal.len() < failure::BODY_LIMIT && since.elapsed() < BODY_WAIT;
        }
        match decoder.feed(bytes) {
            Ok(events) => events.into_iter().for_each(&mut *out),
            Err(t) => trouble = Some(t),
        }
        trouble.is_none() && !decoder.is_terminal
    });
    if let Some(trouble) = trouble {
        return Err(trouble);
    }
    let head = match heard {
        Ok(head) => head,
        // Whoever stopped it knows, and nothing is said about it.
        Err(_) if stop.is_set() => return Ok(()),
        Err(e) => return Err(Trouble::Failed(network(e))),
    };
    if head.status != 200 {
        let message = failure::description(head.status, &refusal, head.get("Retry-After"), &secrets);
        return Err(Trouble::Failed(message));
    }
    if !decoder.is_terminal {
        decoder.finish()?.into_iter().for_each(&mut *out);
    }
    if !decoder.is_terminal {
        return Err(Trouble::Failed(tr!("The connection closed before the response completed.")));
    }
    Ok(())
}

fn ask(route: &HttpRoute, key: &str, version: &str, request: &Request) -> Ask {
    let mut ask = Ask::new("POST", &route.endpoint()).header("Content-Type", "application/json").header("Accept", "text/event-stream");
    match route.shape() {
        Shape::Chat | Shape::Responses => {
            if !key.is_empty() {
                ask = ask.header("Authorization", &format!("Bearer {key}"));
            }
            match route.provider {
                ProviderKind::Gemini => ask = ask.header("x-goog-api-client", &format!("ajar-oai/{version}")),
                ProviderKind::OpenRouter => ask = ask.header("X-OpenRouter-Title", brand::NAME),
                _ => {}
            }
        }
        Shape::Anthropic => {
            if !key.is_empty() {
                ask = ask.header("x-api-key", key);
            }
            ask = ask.header("anthropic-version", "2023-06-01");
        }
    }
    for (name, value) in &route.headers {
        ask = ask.header(name, value);
    }
    ask.body(body::make(request, route).to_string())
}

pub fn network(e: NetError) -> String {
    match e {
        NetError::Lost => tr!("The network connection was lost."),
        NetError::Offline => tr!("No internet connection."),
        NetError::TimedOut => tr!("The provider took too long to respond."),
        NetError::Unreachable => tr!("The provider could not be reached."),
        NetError::Failed | NetError::Status(_) => tr!("The network request failed."),
    }
}
