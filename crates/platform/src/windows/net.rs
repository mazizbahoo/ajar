//! Requests to the internet, over Windows' own TLS and its certificates.

use crate::NetError;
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
fn why(e: ureq::Error) -> NetError {
    match e {
        ureq::Error::StatusCode(code) => NetError::Status(code),
        ureq::Error::Timeout(_) => NetError::TimedOut,
        // With no connection, a name can't even be looked up.
        ureq::Error::HostNotFound => NetError::Offline,
        _ => NetError::Failed,
    }
}
