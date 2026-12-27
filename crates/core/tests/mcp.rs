//! The original's MCPTests and MCPOAuthTests.

use ajar_core::ai::ServerTransport;
use ajar_core::mcp::oauth::{self, *};
use ajar_core::mcp::{self, *};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

fn set(all: &[&str]) -> HashSet<String> {
    all.iter().map(|s| s.to_string()).collect()
}
fn http(url: &str, header: &str) -> Transport {
    Transport::Http { url: url.into(), header_name: header.into() }
}
fn stdio(command: &str, arguments: &[&str], keys: &[&str]) -> Transport {
    let own = |all: &[&str]| all.iter().map(|s| s.to_string()).collect();
    Transport::Stdio { command: command.into(), arguments: own(arguments), environment_keys: own(keys) }
}

#[test]
fn messages_name_the_protocol_and_omit_what_is_absent() {
    let v: Value = serde_json::from_str(&mcp::message(Some(7), "tools/list", None)).unwrap();
    assert_eq!(v, json!({"jsonrpc": "2.0", "id": 7, "method": "tools/list"}));
    let v: Value = serde_json::from_str(&mcp::message(None, "notifications/initialized", None)).unwrap();
    assert!(v.get("id").is_none());
}
#[test]
fn parsing_tells_replies_requests_and_notifications_apart() {
    let changed = "notifications/tools/list_changed";
    for (wire, expected) in [
        (r#"{"jsonrpc":"2.0","id":3,"result":{"ok":true}}"#, Message::Response { id: 3, result: json!({"ok": true}) }),
        (r#"{"jsonrpc":"2.0","id":3,"error":{"code":-1,"message":"nope"}}"#, Message::Failure { id: 3, message: "nope".into() }),
        (r#"{"jsonrpc":"2.0","method":"notifications/tools/list_changed"}"#, Message::Notification { method: changed.into(), params: json!({}) }),
        (r#"{"jsonrpc":"2.0","id":"a1","method":"sampling/createMessage"}"#, Message::Request { id: json!("a1"), method: "sampling/createMessage".into() }),
        ("not json", Message::Invalid),
        (r#"{"id":true,"result":1}"#, Message::Invalid),
    ] {
        assert_eq!(mcp::parse(wire), expected);
    }
}
#[test]
fn handles_come_from_the_name() {
    assert_eq!((slug("GitHub Issues").as_str(), slug("  ").as_str()), ("github-issues", "server"));
    assert!(slug("Files!! & Folders").chars().all(|c| c.is_lowercase() || c.is_numeric() || c == '-'));
    assert!(slug(&"a".repeat(60)).len() <= MAX_SLUG);
    assert_eq!(free_slug("github", &set(&["github"])), "github-2");
    assert_eq!(free_slug("github", &set(&["github", "github-2"])), "github-3");
}
#[test]
fn a_tool_is_named_by_handle_and_name() {
    let wire = wire_name("github", "search_issues");
    assert_eq!((wire.as_str(), split_wire_name(&wire)), ("github__search_issues", Some(("github", "search_issues"))));
    assert_eq!(split_wire_name("plain_name"), None);
    assert!(wire_name("github", "search issues/now").chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    let long = wire_name("github", &"x".repeat(200));
    assert!(long.len() <= MAX_WIRE_NAME);
    assert_eq!(split_wire_name(&long).unwrap().0, "github");
}
#[test]
fn a_listed_tool_without_a_name_is_dropped() {
    let mut server = Server::new("Files", stdio("x", &[], &[]));
    server.slug = "fs".into();
    let listed = json!({"tools": [
        {"name": "read_file", "description": "Reads", "inputSchema": {"type": "object"}}, {"description": "no name here"}, {"name": "write_file"}
    ]});
    let all = tools(&listed, &server);
    assert_eq!(all.len(), 2);
    let first = &all[0].tool;
    assert_eq!((first.name.as_str(), first.origin.as_str(), first.title.as_str()), ("fs__read_file", "Files", "read_file"));
    assert_eq!(all[1].tool.parameters["type"], "object");
}
#[test]
fn an_answer_becomes_text() {
    let text = |t: &str| json!({"type": "text", "text": t});
    assert_eq!(output(&json!({"content": [text("one"), text("two")]})), ("one\ntwo".into(), false));
    assert!(output(&json!({"isError": true, "content": [text("denied")]})).1);
    assert!(output(&json!({"content": [{"type": "image", "data": "…"}]})).0.contains("omitted"));
    assert!(output(&json!({"structuredContent": {"count": 2}})).0.contains("count"));
    assert!(!output(&json!({})).0.is_empty());
}
#[test]
fn trust_decides_from_standing_and_chat_grants() {
    let all = [(Trust::Never, true, Verdict::Refuse), (Trust::Always, false, Verdict::Allow), (Trust::Ask, false, Verdict::Ask), (Trust::Ask, true, Verdict::Allow)];
    for (trust, is_granted, verdict) in all {
        assert_eq!(trust.decide(is_granted), verdict);
    }
}
#[test]
fn addressing_takes_only_a_leading_known_handle() {
    for (text, slug, rest) in [
        ("@github list my issues", Some("github"), "list my issues"),
        ("@GitHub hello", Some("github"), "hello"),
        ("@nosuch hello", None, "@nosuch hello"),
        ("email me @github", None, "email me @github"),
        ("@", None, "@"),
        ("@files", Some("files"), ""),
    ] {
        let (found, left) = address(text, &set(&["github", "files"]));
        assert_eq!((found.as_deref(), left), (slug, rest));
    }
}
#[test]
fn servers_may_share_a_name_but_never_a_handle() {
    let mut all = vec![];
    save_server(&mut all, Server::new("GitHub", http("https://x/mcp", "Authorization")));
    save_server(&mut all, Server::new("GitHub", stdio("npx", &[], &[])));
    assert_eq!((all[0].slug.as_str(), all[1].slug.as_str()), ("github", "github-2"));
    let mut edited = all[0].clone();
    edited.trust = Trust::Always;
    save_server(&mut all, edited);
    let read = read_servers(&serde_json::to_string(&all).unwrap());
    assert_eq!(read, all);
    assert_eq!((read.len(), read[0].trust, read[0].slug.as_str()), (2, Trust::Always, "github"));
    // One that can't be read costs only itself.
    let mut damaged = serde_json::to_value(&all).unwrap();
    damaged[0]["transport"] = json!(3);
    assert_eq!(read_servers(&damaged.to_string()).len(), 1);
}
#[test]
fn a_command_is_handed_what_it_can_run() {
    let secrets = |header: &str| Secrets {
        header_value: header.into(),
        environment: BTreeMap::from([("API_KEY".into(), "s3cret".into()), ("OTHER".into(), "x".into())]),
        oauth: None,
    };
    let url = |url: &str, header: &str, value: &str| Some(ServerTransport::Url { url: url.into(), header: header.into(), value: value.into() });
    let given = |s: &Server, header: &str, bearer: Option<&str>| s.tool_server(&secrets(header), bearer).map(|t| t.transport);
    let mut linear = Server::new("Linear", http("https://mcp.linear.app/mcp", "X-Api-Key"));
    linear.oauth = Some(true);
    assert_eq!(given(&linear, "stale", Some("tok-9")), url("https://mcp.linear.app/mcp", "Authorization", "Bearer tok-9"));
    assert_eq!(given(&linear, "", None), None, "nobody is signed in");
    let open = Server::new("Open", http("https://open.example/mcp", "Authorization"));
    assert_eq!(given(&open, "", None), url("https://open.example/mcp", "Authorization", ""));
    let notes = Server::new("Notes", http("https://notes.example/mcp", " X-Api-Key "));
    assert_eq!(given(&notes, "k1", None), url("https://notes.example/mcp", "X-Api-Key", "k1"));
    let mut files = Server::new("Files", stdio("/bin/node", &["s.js"], &["API_KEY"]));
    files.slug = "files".into();
    let server = files.tool_server(&secrets(""), None).unwrap();
    assert_eq!((server.handle.as_str(), server.title.as_str()), ("files", "Files"));
    let environment = BTreeMap::from([("API_KEY".to_string(), "s3cret".to_string())]);
    assert_eq!(server.transport, ServerTransport::Command { path: "/bin/node".into(), arguments: vec!["s.js".into()], environment });
    assert_eq!(given(&Server::new("Empty", stdio("", &[], &[])), "", None), None);
}
#[test]
fn only_one_copy_of_a_local_server_runs() {
    let local = Server::new("Server", stdio("/bin/node", &[], &[]));
    let remote = Server::new("Server", http("https://mcp.linear.app/mcp", "Authorization"));
    assert_eq!((local.runs_here(false), local.runs_here(true), remote.runs_here(true)), (true, false, true));
}
#[test]
fn what_the_editor_holds_is_split() {
    assert_eq!(arguments(r#"-y  server "C:\My Files" 'a b'"#), ["-y", "server", r"C:\My Files", "a b"]);
    let all = environment("A=1\nno sign\n =2\r\n B =x=y");
    assert_eq!(all, BTreeMap::from([("A".into(), "1".into()), ("B".into(), "x=y".into())]));
}

// ---- Signing in

const METADATA: &str = r#"{"issuer":"https://auth.test","authorization_endpoint":"https://auth.test/authorize","token_endpoint":"https://auth.test/token","code_challenge_methods_supported":["S256"]}"#;
fn registration() -> Registration {
    Registration {
        resource: "https://example.com/mcp".into(),
        issuer: "https://auth.test".into(),
        client_id: "test+client".into(),
        client_secret: None,
        token_endpoint: "https://auth.test/token".into(),
        auth_method: "none".into(),
        redirect_uri: REDIRECT.into(),
    }
}
#[test]
fn pkce_matches_the_vector_of_rfc_7636() {
    use base64::prelude::{Engine, BASE64_STANDARD};
    let (verifier, challenge) = pkce(&BASE64_STANDARD.decode("dBjftJeZ4CVP+mB92K27uhbUJU1p1r/wW1gFWFOEjXk=").unwrap());
    assert_eq!(verifier, "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
    assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
}
#[test]
fn only_safe_addresses_are_used() {
    assert_eq!(resource("https://example.com/").unwrap(), "https://example.com");
    for bad in ["http://example.com/mcp", "file:///secret", "https://user:pass@example.com/mcp", "https://example.com/#x"] {
        assert!(endpoint(bad).is_err(), "{bad}");
    }
    let url = |s: &str| url::Url::parse(s).unwrap();
    let own = url("https://example.com/mcp");
    assert!(same_origin(&own, &url("HTTPS://Example.com:443/mcp/")));
    for other in ["https://example.com:8443/mcp", "https://evil.example.com/mcp", "http://example.com/mcp"] {
        assert!(!same_origin(&own, &url(other)));
    }
    for (resource, address, covers) in [
        ("https://example.com", "https://example.com/mcp", true),
        ("https://example.com/team", "https://example.com/teammate", false),
        ("https://example.com/team", "https://other.com/team", false),
    ] {
        assert_eq!(resource_covers(resource, address), Ok(covers));
    }
}
#[test]
fn a_challenge_is_read_whole_or_not_at_all() {
    let all = challenge(Some(r#"Basic realm="other", Bearer resource_metadata="https://example.com/meta?a=1,b=2", scope="read write""#));
    assert_eq!((all["resource_metadata"].as_str(), all["scope"].as_str()), ("https://example.com/meta?a=1,b=2", "read write"));
    for bad in [r#"Bearer scope="a", scope="b""#, r#"Bearer scope="unterminated"#] {
        assert!(challenge(Some(bad)).is_empty());
    }
}
#[test]
fn metadata_is_looked_up_at_every_known_place() {
    for resource in ["https://example.com/team/mcp", "https://example.com/team/mcp/"] {
        let all = resource_metadata_addresses(resource, &BTreeMap::new()).unwrap();
        assert_eq!(all, ["https://example.com/.well-known/oauth-protected-resource/team/mcp", "https://example.com/.well-known/oauth-protected-resource"]);
    }
    for issuer in ["https://example.com/tenant", "https://example.com/tenant/"] {
        assert_eq!(
            server_metadata_addresses(issuer).unwrap(),
            [
                "https://example.com/.well-known/oauth-authorization-server/tenant",
                "https://example.com/.well-known/openid-configuration/tenant",
                "https://example.com/tenant/.well-known/openid-configuration"
            ]
        );
    }
}
#[test]
fn metadata_must_be_about_the_right_server() {
    assert_eq!(parse_server(METADATA.as_bytes(), "https://auth.test/").unwrap().issuer, "https://auth.test");
    assert!(parse_server(METADATA.as_bytes(), "https://auth.test/tenant").is_err());
    assert_eq!(parse_server(METADATA.replace("S256", "plain").as_bytes(), "https://auth.test").unwrap_err(), Failure::UnsupportedPkce);
    let other = r#"{"resource":"https://other.test","authorization_servers":["https://auth.test"]}"#;
    assert!(parse_resource(other.as_bytes(), "https://example.com").is_err());
}
#[test]
fn the_page_to_sign_in_binds_the_resource() {
    let address = |metadata: &str, scope| {
        let metadata = parse_server(metadata.as_bytes(), "https://auth.test").unwrap();
        authorize_address(&metadata, &registration(), "challenge", "state", scope).unwrap()
    };
    let url = address(METADATA, Some("read write"));
    for part in ["resource=https%3A%2F%2Fexample.com%2Fmcp", "code_challenge_method=S256", "client_id=test%2Bclient", "scope=read%20write"] {
        assert!(url.contains(part), "{url}");
    }
    let tenant = METADATA.replace("auth.test/authorize", "auth.test/authorize?tenant=a%2Bb&client_id=spoofed");
    assert!(address(&tenant, None).contains("?tenant=a%2Bb&client_id=test%2Bclient&"));
    assert_eq!(form(&BTreeMap::from([("a+b", "&= +")])), "a%2Bb=%26%3D%20%2B");
}
#[test]
fn a_callback_answers_only_our_own_question() {
    let good = "/callback?code=hello%2Bworld&state=state&iss=https%3A%2F%2Fauth.test";
    let read = |target: &str| callback(target, "state", "https://auth.test", true);
    assert_eq!(read(good).unwrap(), "hello+world");
    for bad in [
        format!("{good}&state=state"),
        good.replace("state=state", "state=wrong"),
        good.replace("auth.test", "attacker.test"),
        "/callback?code=c&state=state".into(),
        "/other?code=c&state=state".into(),
        "/callback?code=%+1&state=state&iss=https%3A%2F%2Fauth.test".into(),
    ] {
        assert_eq!(read(&bad), Err(Failure::InvalidCallback), "{bad}");
    }
}
#[test]
fn tokens_are_refreshed_in_time_and_kept() {
    let read = |json: &str, previous: Option<&Token>| parse_token(json.as_bytes(), previous, 1000.0);
    let hour = read(r#"{"access_token":"a","token_type":"Bearer","refresh_token":"r","expires_in":3600}"#, None).unwrap();
    for (elapsed, within, due) in [(3539.0, 60.0, false), (3540.0, 60.0, true), (2999.0, 600.0, false), (3000.0, 600.0, true)] {
        assert_eq!(hour.needs_refresh(1000.0 + elapsed, within), due);
    }
    let rotated = read(r#"{"access_token":"b","token_type":"bearer","refresh_token":"r2"}"#, Some(&hour)).unwrap();
    assert_eq!(rotated.refresh_token.as_deref(), Some("r2"));
    let kept = read(r#"{"access_token":"b","token_type":"Bearer"}"#, Some(&hour)).unwrap();
    assert_eq!((kept.refresh_token.as_deref(), kept.expires_at), (Some("r"), None));
    for bad in [
        r#"{"access_token":"a","token_type":"MAC"}"#,
        r#"{"access_token":"a\r\nx","token_type":"Bearer"}"#,
        r#"{"access_token":"a","token_type":"Bearer","expires_in":-1}"#,
    ] {
        assert_eq!(read(bad, None), Err(Failure::InvalidToken));
    }
    for (status, failure) in [(400, Failure::SignInRequired), (401, Failure::SignInRequired), (403, Failure::Network), (429, Failure::Network), (500, Failure::Network), (503, Failure::Network)] {
        assert_eq!(token_failure(status), failure);
    }
}
#[test]
fn what_was_saved_before_signing_in_existed_still_reads() {
    let mut server = Server::new("Old", http("", "Authorization"));
    assert!(!serde_json::to_string(&server).unwrap().contains("oauth"));
    server.oauth = Some(true);
    let again: Server = serde_json::from_str(&serde_json::to_string(&server).unwrap()).unwrap();
    assert_eq!(again.oauth, Some(true));
    let secrets: Secrets = serde_json::from_str(r#"{"headerValue":"old","environment":{}}"#).unwrap();
    assert_eq!((secrets.header_value.as_str(), secrets.oauth), ("old", None));
}
#[test]
fn a_supplied_client_signs_in_the_way_the_server_takes() {
    let discovery = |methods: Option<&str>| {
        let field = methods.map_or(String::new(), |m| format!(r#","token_endpoint_auth_methods_supported":{m}"#));
        let metadata = METADATA.replace(r#"["S256"]"#, &format!(r#"["S256"]{field}"#));
        oauth::Discovery { resource: "https://example.com/mcp".into(), metadata: parse_server(metadata.as_bytes(), "https://auth.test").unwrap(), scope: None }
    };
    let pasted = Credentials::supplied(" supplied+client\n", "\ts3cr:t/= \n");
    assert_eq!((pasted.client_id.as_str(), pasted.client_secret.as_str()), ("supplied+client", "s3cr:t/="));
    let public = discovery(None).registration(&Credentials::supplied("supplied+client", "")).unwrap().unwrap();
    assert_eq!((public.auth_method.as_str(), public.client_secret), ("none", None));
    let both = Some(r#"["client_secret_post","client_secret_basic"]"#);
    for (methods, method) in [(both, "client_secret_basic"), (Some(r#"["none","client_secret_post"]"#), "client_secret_post"), (None, "client_secret_basic")] {
        let made = discovery(methods).registration(&pasted).unwrap().unwrap();
        assert_eq!((made.auth_method.as_str(), made.client_secret.as_deref()), (method, Some("s3cr:t/=")));
    }
    assert_eq!(discovery(Some(r#"["none"]"#)).registration(&pasted), Err(Failure::InvalidMetadata));
    assert_eq!(discovery(None).registration(&Credentials::default()), Err(Failure::ClientRequired));
    let stored = |issuer: &str| {
        let mut c = pasted.clone();
        let token_endpoint = format!("{issuer}/token");
        let (client_id, client_secret) = (c.client_id.clone(), Some(c.client_secret.clone()));
        c.registration = Some(Registration { issuer: issuer.into(), token_endpoint, client_id, client_secret, auth_method: "client_secret_post".into(), ..registration() });
        c
    };
    let own = stored("https://auth.test");
    assert_eq!(discovery(both).registration(&own).unwrap(), own.registration, "it is used again");
    let changed = Credentials { client_secret: "rotated".into(), ..own };
    let renewed = discovery(both).registration(&changed).unwrap().unwrap();
    assert_eq!((renewed.client_secret.as_deref(), renewed.auth_method.as_str()), (Some("rotated"), "client_secret_basic"));
    assert_eq!(discovery(both).registration(&stored("https://old.test")), Err(Failure::IssuerChanged));
}
