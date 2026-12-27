//! Signing in to a server with OAuth 2.1: what is asked, what is believed, and where a credential may go.

use crate::ai::{base64, check_address};
use crate::brand;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use url::Url;

/// Always this one: a client is registered with it.
pub const PORT: u16 = 4962;
pub const REDIRECT: &str = "http://127.0.0.1:4962/callback";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The address itself is no good, and this is why.
    Address(String),
    InvalidMetadata,
    UnsupportedPkce,
    ClientRequired,
    IssuerChanged,
    InvalidCallback,
    Denied,
    InvalidToken,
    SignInRequired,
    Network,
    Registration,
    ListenerUnavailable,
    SignInInProgress,
    TimedOut,
    /// Whoever cancelled it knows.
    Cancelled,
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&match self {
            Self::Address(why) => why.clone(),
            Self::InvalidMetadata => tr!("The server's OAuth metadata is invalid."),
            Self::UnsupportedPkce => tr!("The authorization server must advertise PKCE S256 support."),
            Self::ClientRequired => tr!("Enter a registered client ID. This server cannot register %@ automatically.", brand::NAME),
            Self::IssuerChanged => tr!("The authorization server changed. Enter client credentials for the new server."),
            Self::InvalidCallback => tr!("The sign-in response could not be verified."),
            Self::Denied => tr!("Sign-in was declined."),
            Self::InvalidToken => tr!("The authorization server did not return a usable bearer token."),
            Self::SignInRequired => tr!("Sign-in required. Open this MCP server in Settings to sign in."),
            Self::Network => tr!("The OAuth request failed. Check the connection and try again."),
            Self::Registration => tr!("Client registration failed. Enter a registered client ID and try again."),
            Self::ListenerUnavailable => tr!("Sign-in could not open loopback port 4962. Close the app using it and retry."),
            Self::SignInInProgress => tr!("Another sign-in is still waiting. Finish it first."),
            Self::TimedOut => tr!("Sign-in timed out. Try again."),
            Self::Cancelled => String::new(),
        })
    }
}
type Result<T> = std::result::Result<T, Failure>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Credentials {
    pub client_id: String,
    pub client_secret: String,
    pub registration: Option<Registration>,
    pub token: Option<Token>,
}
impl Credentials {
    /// What is pasted often ends in a newline, and Google answers that with "client not found".
    pub fn supplied(client_id: &str, client_secret: &str) -> Self {
        Self { client_id: client_id.trim().into(), client_secret: client_secret.trim().into(), ..Self::default() }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Registration {
    pub resource: String,
    pub issuer: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub token_endpoint: String,
    pub auth_method: String,
    pub redirect_uri: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Token {
    pub access_token: String,
    pub refresh_token: Option<String>,
    /// Seconds since 1970.
    pub expires_at: Option<f64>,
    pub scope: Option<String>,
}
impl Token {
    pub fn needs_refresh(&self, now: f64, within: f64) -> bool {
        self.expires_at.is_some_and(|at| at - now <= within)
    }
}

/// Where a sign-in stands, for the server's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    SignedOut,
    SigningIn,
    SignedIn,
    Required,
    Failed(String),
}
impl Status {
    pub fn label(&self) -> String {
        match self {
            Self::SignedOut => tr!("Not signed in"),
            Self::SigningIn => tr!("Waiting for sign-in…"),
            Self::SignedIn => tr!("Signed in"),
            Self::Required => tr!("Sign-in required"),
            Self::Failed(why) => why.clone(),
        }
    }
    /// What the credentials alone tell about the server at this address.
    pub fn stored(address: &str, credentials: Option<&Credentials>, now: f64) -> Self {
        let own = credentials.and_then(|c| Some((c.registration.as_ref()?, c.token.as_ref()?)));
        match own {
            Some((registration, token)) if resource(address).is_ok_and(|r| r == registration.resource) => {
                if token.needs_refresh(now, 60.0) && token.refresh_token.is_none() { Self::Required } else { Self::SignedIn }
            }
            _ => Self::SignedOut,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct ResourceMetadata {
    pub resource: String,
    pub authorization_servers: Vec<String>,
    pub scopes_supported: Option<Vec<String>>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct ServerMetadata {
    pub issuer: String,
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    pub registration_endpoint: Option<String>,
    pub code_challenge_methods_supported: Option<Vec<String>>,
    pub token_endpoint_auth_methods_supported: Option<Vec<String>>,
    pub scopes_supported: Option<Vec<String>>,
    pub authorization_response_iss_parameter_supported: Option<bool>,
}

// ---- Addresses

pub fn endpoint(address: &str) -> Result<Url> {
    let address = check_address(address).map_err(|e| Failure::Address(e.to_string()))?;
    let url = Url::parse(&address).map_err(|_| Failure::InvalidMetadata)?;
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err(Failure::InvalidMetadata);
    }
    Ok(url)
}
/// The one spelling a token is bound to.
pub fn resource(address: &str) -> Result<String> {
    let url = endpoint(address)?;
    let text = url.to_string();
    Ok(if url.path() == "/" && url.query().is_none() { text.trim_end_matches('/').into() } else { text })
}
/// Credentials follow a redirect only here: scheme, host and port all the same.
pub fn same_origin(one: &Url, other: &Url) -> bool {
    one.scheme() == other.scheme() && one.host_str() == other.host_str() && one.port_or_known_default() == other.port_or_known_default()
}
/// Where a redirect leads, when a credential may go along.
pub fn redirected(from: &str, to: &str) -> Option<String> {
    let from = Url::parse(from).ok()?;
    from.join(to).ok().filter(|to| same_origin(&from, to)).map(Into::into)
}
pub fn resource_covers(resource: &str, address: &str) -> Result<bool> {
    let (parent, child) = (endpoint(resource)?, endpoint(address)?);
    let slashed = |url: &Url| format!("{}/", url.path().trim_end_matches('/'));
    let is_near = same_origin(&parent, &child) && (parent.query().is_none() || parent.query() == child.query());
    Ok(is_near && slashed(&child).starts_with(&slashed(&parent)))
}
fn with_path(url: &Url, path: &str) -> String {
    let mut url = url.clone();
    url.set_query(None);
    url.set_path(path);
    url.to_string()
}
pub fn resource_metadata_addresses(resource: &str, challenge: &BTreeMap<String, String>) -> Result<Vec<String>> {
    if let Some(location) = challenge.get("resource_metadata") {
        return Ok(vec![endpoint(location)?.to_string()]);
    }
    let url = endpoint(resource)?;
    let path = url.path().trim_end_matches('/');
    let root = "/.well-known/oauth-protected-resource";
    let mut all = vec![with_path(&url, &format!("{root}{path}"))];
    if !path.is_empty() {
        all.push(with_path(&url, root));
    }
    Ok(all)
}
pub fn server_metadata_addresses(issuer: &str) -> Result<Vec<String>> {
    let url = endpoint(issuer)?;
    if url.query().is_some() {
        return Err(Failure::InvalidMetadata);
    }
    let path = url.path().trim_end_matches('/');
    let known = |suffix: &str| with_path(&url, &format!("/.well-known/{suffix}{path}"));
    let mut all = vec![known("oauth-authorization-server"), known("openid-configuration")];
    if !path.is_empty() {
        all.push(with_path(&url, &format!("{path}/.well-known/openid-configuration")));
    }
    Ok(all)
}

// ---- What servers tell

/// The fields of the Bearer challenge in `WWW-Authenticate`. One that makes no sense is no challenge.
pub fn challenge(header: Option<&str>) -> BTreeMap<String, String> {
    read_challenge(header.unwrap_or("")).unwrap_or_default()
}
fn read_challenge(header: &str) -> Option<BTreeMap<String, String>> {
    if header.len() > 16_384 {
        return None;
    }
    let (mut segments, mut segment) = (vec![], String::new());
    let (mut is_quoted, mut is_escaped) = (false, false);
    for c in header.chars() {
        if is_escaped {
            is_escaped = false;
        } else if c == '\\' && is_quoted {
            is_escaped = true;
        } else if c == '"' {
            is_quoted = !is_quoted;
        } else if c == ',' && !is_quoted {
            segments.push(std::mem::take(&mut segment));
            continue;
        }
        segment.push(c);
    }
    if is_quoted || is_escaped {
        return None;
    }
    segments.push(segment);
    let (mut is_bearer, mut fields) = (false, BTreeMap::new());
    for segment in &segments {
        let mut text = segment.trim();
        if let Some((scheme, rest)) = text.split_once(char::is_whitespace) {
            if !scheme.contains('=') && !rest.starts_with('=') {
                if is_bearer {
                    return Some(fields);
                }
                is_bearer = scheme.eq_ignore_ascii_case("bearer");
                text = rest.trim();
            }
        }
        let Some((key, value)) = text.split_once('=').filter(|_| is_bearer) else { continue };
        let value = value.trim();
        let value = match value.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
            Some(quoted) => {
                let (mut plain, mut is_next) = (String::new(), false);
                for c in quoted.chars() {
                    if c == '\\' && !is_next {
                        is_next = true;
                    } else {
                        plain.push(c);
                        is_next = false;
                    }
                }
                plain
            }
            None => value.into(),
        };
        if fields.insert(key.trim().to_lowercase(), value).is_some() {
            return None;
        }
    }
    Some(fields)
}
pub fn parse_resource(data: &[u8], expected: &str) -> Result<ResourceMetadata> {
    let metadata: ResourceMetadata = serde_json::from_slice(data).map_err(|_| Failure::InvalidMetadata)?;
    if !resource_covers(&metadata.resource, expected)? || metadata.authorization_servers.is_empty() {
        return Err(Failure::InvalidMetadata);
    }
    for issuer in &metadata.authorization_servers {
        endpoint(issuer)?;
    }
    Ok(metadata)
}
pub fn parse_server(data: &[u8], issuer: &str) -> Result<ServerMetadata> {
    let metadata: ServerMetadata = serde_json::from_slice(data).map_err(|_| Failure::InvalidMetadata)?;
    // Google names itself with a slash at the end and publishes itself without.
    let bare = |s: &str| s.strip_suffix('/').unwrap_or(s).to_owned();
    if bare(&metadata.issuer) != bare(issuer) {
        return Err(Failure::InvalidMetadata);
    }
    if !metadata.code_challenge_methods_supported.iter().flatten().any(|m| m == "S256") {
        return Err(Failure::UnsupportedPkce);
    }
    let all = [Some(&metadata.authorization_endpoint), Some(&metadata.token_endpoint), metadata.registration_endpoint.as_ref()];
    for address in all.into_iter().flatten() {
        endpoint(address)?;
    }
    Ok(metadata)
}

/// All that was learned about where to sign in.
#[derive(Clone, Debug)]
pub struct Discovery {
    pub resource: String,
    pub metadata: ServerMetadata,
    pub scope: Option<String>,
}
impl Discovery {
    pub fn new(resource: String, challenge: &BTreeMap<String, String>, protected: &ResourceMetadata, metadata: ServerMetadata) -> Self {
        let mut scope = challenge.get("scope").cloned().or_else(|| protected.scopes_supported.as_ref().map(|s| s.join(" ")));
        if metadata.scopes_supported.iter().flatten().any(|s| s == "offline_access") {
            let own = scope.unwrap_or_default();
            let mut scopes: Vec<&str> = own.split(' ').filter(|s| !s.is_empty()).collect();
            if !scopes.contains(&"offline_access") {
                scopes.push("offline_access");
            }
            scope = Some(scopes.join(" "));
        }
        Self { resource, metadata, scope }
    }
    /// The registration to go on with, or None when the server has to be asked for one at its `registration_endpoint`.
    pub fn registration(&self, credentials: &Credentials) -> Result<Option<Registration>> {
        let metadata = &self.metadata;
        let secret = Some(credentials.client_secret.clone()).filter(|s| !s.is_empty());
        if let Some(stored) = &credentials.registration {
            let is_same = stored.resource == self.resource
                && stored.issuer == metadata.issuer
                && stored.token_endpoint == metadata.token_endpoint
                && stored.redirect_uri == REDIRECT;
            let is_own = stored.client_id == credentials.client_id && stored.client_secret == secret;
            if is_same && (credentials.client_id.is_empty() || is_own) {
                return Ok(Some(stored.clone()));
            }
        }
        if credentials.client_id.is_empty() {
            return if metadata.registration_endpoint.is_some() { Ok(None) } else { Err(Failure::ClientRequired) };
        }
        if credentials.registration.as_ref().is_some_and(|r| r.issuer != metadata.issuer) {
            return Err(Failure::IssuerChanged);
        }
        let basic = vec!["client_secret_basic".to_string()];
        let methods = metadata.token_endpoint_auth_methods_supported.as_ref().unwrap_or(&basic);
        let method = match secret {
            None => "none",
            Some(_) => {
                let known = ["client_secret_basic", "client_secret_post"].into_iter().find(|m| methods.iter().any(|o| o == m));
                known.ok_or(Failure::InvalidMetadata)?
            }
        };
        Ok(Some(self.registered(&credentials.client_id, secret, method)))
    }
    fn registered(&self, client_id: &str, client_secret: Option<String>, method: &str) -> Registration {
        Registration {
            resource: self.resource.clone(),
            issuer: self.metadata.issuer.clone(),
            client_id: client_id.into(),
            client_secret,
            token_endpoint: self.metadata.token_endpoint.clone(),
            auth_method: method.into(),
            redirect_uri: REDIRECT.into(),
        }
    }
    /// What the server answered to `registration_body`.
    pub fn parse_registration(&self, data: &[u8]) -> Result<Registration> {
        #[derive(Deserialize)]
        struct Registered {
            client_id: String,
            client_secret: Option<String>,
            token_endpoint_auth_method: Option<String>,
            redirect_uris: Option<Vec<String>>,
        }
        let r: Registered = serde_json::from_slice(data).map_err(|_| Failure::Registration)?;
        let is_ours = r.redirect_uris.is_none_or(|all| all.iter().any(|u| u == REDIRECT));
        if r.client_id.is_empty() || !is_ours || r.token_endpoint_auth_method.is_some_and(|m| m != "none") {
            return Err(Failure::Registration);
        }
        Ok(self.registered(&r.client_id, r.client_secret, "none"))
    }
    /// The page to open in the browser.
    pub fn authorize_address(&self, registration: &Registration, challenge: &str, state: &str) -> Result<String> {
        authorize_address(&self.metadata, registration, challenge, state, self.scope.as_deref())
    }
}
pub fn registration_body() -> Value {
    json!({
        "client_name": brand::NAME, "application_type": "native", "redirect_uris": [REDIRECT],
        "grant_types": ["authorization_code", "refresh_token"], "response_types": ["code"], "token_endpoint_auth_method": "none",
    })
}

pub fn authorize_address(metadata: &ServerMetadata, registration: &Registration, challenge: &str, state: &str, scope: Option<&str>) -> Result<String> {
    let mut url = endpoint(&metadata.authorization_endpoint)?;
    let mut fields = BTreeMap::from([
        ("response_type", "code"),
        ("client_id", &registration.client_id),
        ("redirect_uri", &registration.redirect_uri),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
        ("resource", &registration.resource),
    ]);
    fields.extend(scope.map(|s| ("scope", s)));
    // The address' own query stays as it is written, less what it has no say in.
    let is_ours = |name: &str| fields.contains_key(name) || name == "scope";
    let own = url.query().unwrap_or("").split('&').filter(|p| !p.is_empty() && !is_ours(&unescape(p.split('=').next().unwrap_or("")).unwrap_or_default()));
    let mut all: Vec<String> = own.map(Into::into).collect();
    all.extend(fields.iter().map(|(k, v)| format!("{}={}", escape(k), escape(v))));
    url.set_query(Some(&all.join("&")));
    Ok(url.into())
}

// ---- Codes and tokens

pub fn base64_url(bytes: &[u8]) -> String {
    base64(bytes).replace('+', "-").replace('/', "_").replace('=', "")
}
/// The secret, and what is told of it in the open.
pub fn pkce(entropy: &[u8]) -> (String, String) {
    let verifier = base64_url(entropy);
    let challenge = base64_url(&Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}
pub fn escape(value: &str) -> String {
    let mut all = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => all.push(b as char),
            _ => all += &format!("%{b:02X}"),
        }
    }
    all
}
fn unescape(value: &str) -> Option<String> {
    let (mut all, mut bytes) = (vec![], value.bytes());
    while let Some(b) = bytes.next() {
        all.push(match b {
            b'+' => b' ',
            b'%' => {
                let mut digit = || (bytes.next()? as char).to_digit(16);
                (digit()? * 16 + digit()?) as u8
            }
            b => b,
        });
    }
    String::from_utf8(all).ok()
}
pub fn form(fields: &BTreeMap<&str, &str>) -> String {
    fields.iter().map(|(k, v)| format!("{}={}", escape(k), escape(v))).collect::<Vec<_>>().join("&")
}
/// The code in what the browser came back with, if it is the answer to our own question.
pub fn callback(target: &str, state: &str, issuer: &str, requires_issuer: bool) -> Result<String> {
    let query = target.strip_prefix("/callback?").filter(|q| !q.contains('#')).ok_or(Failure::InvalidCallback)?;
    let mut fields = BTreeMap::new();
    for part in query.split('&').filter(|p| !p.is_empty()) {
        let pair = part.split_once('=').and_then(|(k, v)| Some((unescape(k)?, unescape(v)?)));
        let (key, value) = pair.ok_or(Failure::InvalidCallback)?;
        if fields.insert(key, value).is_some() {
            return Err(Failure::InvalidCallback);
        }
    }
    let is_from_there = fields.get("iss").map_or(!requires_issuer, |iss| iss == issuer);
    if fields.get("state").map(String::as_str) != Some(state) || !is_from_there {
        return Err(Failure::InvalidCallback);
    }
    if fields.contains_key("error") {
        return Err(Failure::Denied);
    }
    fields.remove("code").filter(|c| !c.is_empty()).ok_or(Failure::InvalidCallback)
}
pub enum Grant<'a> {
    Code { code: &'a str, verifier: &'a str },
    Refresh(&'a Token),
}
/// The headers and the body to ask the token endpoint with.
pub fn token_request(registration: &Registration, grant: Grant) -> Result<(Vec<(&'static str, String)>, String)> {
    let mut fields = BTreeMap::from([("client_id", registration.client_id.as_str()), ("resource", &registration.resource)]);
    match &grant {
        Grant::Code { code, verifier } => fields.extend([
            ("grant_type", "authorization_code"),
            ("code", code),
            ("code_verifier", verifier),
            ("redirect_uri", registration.redirect_uri.as_str()),
        ]),
        Grant::Refresh(token) => {
            let refresh = token.refresh_token.as_deref().filter(|t| !t.is_empty()).ok_or(Failure::SignInRequired)?;
            fields.extend([("grant_type", "refresh_token"), ("refresh_token", refresh)]);
        }
    }
    let mut headers = vec![("Content-Type", "application/x-www-form-urlencoded".to_string()), ("Accept", "application/json".into())];
    match (registration.auth_method.as_str(), &registration.client_secret) {
        ("client_secret_basic", Some(secret)) => {
            let pair = format!("{}:{}", escape(&registration.client_id), escape(secret));
            headers.push(("Authorization", format!("Basic {}", base64(pair.as_bytes()))));
        }
        ("client_secret_post", Some(secret)) => _ = fields.insert("client_secret", secret),
        _ => {}
    }
    Ok((headers, form(&fields)))
}
/// Only 400 and 401 reject the grant. Anything else is the server's own trouble.
pub fn token_failure(status: u16) -> Failure {
    if matches!(status, 400 | 401) { Failure::SignInRequired } else { Failure::Network }
}
pub fn parse_token(data: &[u8], previous: Option<&Token>, now: f64) -> Result<Token> {
    #[derive(Deserialize)]
    struct Answer {
        access_token: String,
        token_type: String,
        refresh_token: Option<String>,
        expires_in: Option<f64>,
        scope: Option<String>,
    }
    let a: Answer = serde_json::from_slice(data).map_err(|_| Failure::InvalidToken)?;
    let is_plain = !a.access_token.is_empty() && a.access_token.bytes().all(|b| b > 32 && b < 127);
    if !a.token_type.eq_ignore_ascii_case("bearer") || !is_plain || a.expires_in.is_some_and(|e| !e.is_finite() || e <= 0.0) {
        return Err(Failure::InvalidToken);
    }
    Ok(Token {
        access_token: a.access_token,
        refresh_token: a.refresh_token.or_else(|| previous?.refresh_token.clone()),
        expires_at: a.expires_in.map(|e| now + e),
        scope: a.scope.or_else(|| previous?.scope.clone()),
    })
}
