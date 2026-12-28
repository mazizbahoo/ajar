//! Requests to the internet, over Windows' own TLS and its certificates.

use crate::commands::Stop;
use crate::web::{self, why, Ask, Head};
use crate::{Fetch, NetError, Reply};
use std::sync::LazyLock;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;

static AGENT: LazyLock<Agent> = LazyLock::new(|| {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder().tls_config(tls).https_only(true).user_agent("Mozilla/5.0").build().into()
});

pub fn download(url: &str, timeout: Duration) -> Result<Vec<u8>, NetError> {
    let mut reply = AGENT.get(url).config().timeout_global(Some(timeout)).build().call().map_err(why)?;
    reply.body_mut().read_to_vec().map_err(why)
}
pub fn fetch(f: &Fetch) -> Result<Reply, NetError> {
    let mut call = AGENT.get(&f.url).config().timeout_global(Some(f.timeout)).build().header("User-Agent", &f.agent);
    if let Some(since) = &f.if_modified_since {
        call = call.header("If-Modified-Since", since);
    }
    let mut reply = call.call().map_err(why)?;
    let header = |name| reply.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let (expires, last_modified) = (header("Expires"), header("Last-Modified"));
    let body = reply.body_mut().read_to_vec().map_err(why)?;
    Ok(Reply { status: reply.status().as_u16(), body, expires, last_modified })
}
pub fn fetch_file(url: &str, most: u64, stop: &std::sync::atomic::AtomicBool) -> Result<Vec<u8>, NetError> {
    let mut all = vec![];
    receive(url, most, stop, &mut |part| {
        all.extend(part);
        true
    })?;
    Ok(all)
}
pub fn save_file(url: &str, to: &std::path::Path, most: u64, stop: &std::sync::atomic::AtomicBool, came: &mut dyn FnMut(u64)) -> Result<(), NetError> {
    let mut file = std::fs::File::create(to).map_err(|_| NetError::Failed)?;
    let mut there = 0;
    receive(url, most, stop, &mut |part| {
        there += part.len() as u64;
        came(there);
        std::io::Write::write_all(&mut file, part).is_ok()
    })
}
fn receive(url: &str, most: u64, stop: &std::sync::atomic::AtomicBool, take: &mut dyn FnMut(&[u8]) -> bool) -> Result<(), NetError> {
    let mut reply = AGENT.get(url).config().timeout_connect(Some(Duration::from_secs(20))).build().call().map_err(why)?;
    let mut from = reply.body_mut().with_config().limit(most).reader();
    let mut part = vec![0; 64 * 1024];
    loop {
        if stop.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(NetError::Failed);
        }
        match std::io::Read::read(&mut from, &mut part) {
            Ok(0) => return Ok(()),
            Ok(n) if take(&part[..n]) => {}
            _ => return Err(NetError::Failed),
        }
    }
}
pub fn ask(ask: &Ask, stop: &Stop, heard: &mut dyn FnMut(&Head, &[u8]) -> bool) -> Result<Head, NetError> {
    static LOCAL: LazyLock<Agent> = LazyLock::new(web::local_agent);
    // The other agent refuses plain HTTP by itself.
    let is_plain = ask.url.starts_with("http:") && ajar_core::ai::is_loopback(&ask.url);
    web::ask(if is_plain { &LOCAL } else { &AGENT }, ask, stop, heard)
}
