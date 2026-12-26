//! OAuth for a server reached by `url` with `oauth = true` (decision 0084 §3).
//!
//! # The tokens are the host's
//!
//! A token is runtime state the host keeps (decision 0003): never in config,
//! never in a connector. The transport asks [`McpAuth`] for one per request and
//! tells it when the server refused one; the host renews or says a login is
//! needed. With no token, a call fails with [`McpError::Login`], whose message
//! says to run `orrery mcp login <name>`.
//!
//! # The protocol steps live here
//!
//! The MCP authorization spec, which is OAuth 2.1 with PKCE:
//! [`discover`] (protected-resource metadata, RFC 9728, then
//! authorization-server metadata, RFC 8414), [`register_client`] (dynamic
//! registration, RFC 7591), [`authorize_url`], and [`token_request`] with
//! [`code_exchange_body`] or [`refresh_body`]. Every request goes through the
//! broker's `net`. The login command composes them with `orrery-oauth`'s
//! loopback callback.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::Value;

use crate::error::McpError;
use crate::http::NetAccess;

pub use orrery_oauth::Pkce;

/// Where the host keeps a server's OAuth tokens.
#[async_trait]
pub trait McpAuth: Send + Sync {
    /// The access token held for `server` at `url`, renewed first if it is due.
    /// `None` when nobody has signed in there: a token issued for another
    /// address is never the answer, whatever the server is called.
    async fn access_token(&self, server: &str, url: &str) -> Option<String>;

    /// The server refused the token it was sent (HTTP 401; `challenge` is its
    /// `WWW-Authenticate`). A renewed token to retry with once, or `None` when
    /// only a fresh login will do.
    async fn refused(&self, server: &str, url: &str, challenge: Option<&str>) -> Option<String> {
        let _ = (server, url, challenge);
        None
    }
}

/// `url` as addresses are compared: parsed as the HTTP client parses it, with
/// no default port, fragment or last slash. The path and the query stay,
/// since two paths of one host can have two owners. `None` when it is no URL
/// with a host.
#[must_use]
pub fn address_of(url: &str) -> Option<String> {
    let mut parsed = url::Url::parse(url).ok()?;
    parsed.host_str().filter(|h| !h.is_empty())?;
    parsed.set_fragment(None);
    if let Some(path) = parsed.path().strip_suffix('/').map(str::to_owned) {
        parsed.set_path(&path);
    }
    Some(parsed.into())
}

/// The credential-store grant the OAuth token of `server` at `url` is kept
/// under. The address is hashed: it can hold a `=` or a key in its query.
#[must_use]
pub fn token_grant(server: &str, url: &str) -> Option<String> {
    let address = address_of(url)?;
    Some(format!(
        "mcp.{server}-{}",
        blake3::hash(address.as_bytes()).to_hex()
    ))
}

/// What an authorization server says about itself (RFC 8414).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AuthServer {
    /// Its issuer.
    #[serde(default)]
    pub issuer: String,
    /// Where a person signs in.
    pub authorization_endpoint: String,
    /// Where a code becomes a token.
    pub token_endpoint: String,
    /// Where a client registers itself, when it offers that.
    #[serde(default)]
    pub registration_endpoint: Option<String>,
    /// The scopes it knows.
    #[serde(default)]
    pub scopes_supported: Vec<String>,
    /// The PKCE methods it accepts. Empty means it did not say.
    #[serde(default)]
    pub code_challenge_methods_supported: Vec<String>,
}

/// `scheme://authority` of a URL.
fn origin(url: &str) -> &str {
    let after = url.find("://").map_or(0, |i| i + 3);
    let end = url[after..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| after + i);
    &url[..end]
}

/// The path of a URL without a trailing slash, `""` for the root.
fn path(url: &str) -> &str {
    let rest = &url[origin(url).len()..];
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    rest.trim_end_matches('/')
}

/// `resource_metadata="..."` out of a `WWW-Authenticate` header.
#[must_use]
pub fn resource_metadata_from_challenge(challenge: &str) -> Option<String> {
    let at = challenge.find("resource_metadata=")? + "resource_metadata=".len();
    let rest = &challenge[at..];
    let value = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => rest.split([',', ' ']).next()?,
    };
    (!value.is_empty()).then(|| value.to_owned())
}

/// Where a server's protected-resource metadata is (RFC 9728 §3.1).
#[must_use]
pub fn protected_resource_url(server_url: &str) -> String {
    format!(
        "{}/.well-known/oauth-protected-resource{}",
        origin(server_url),
        path(server_url)
    )
}

/// Where an issuer's metadata may be, in the order the MCP spec tries them.
#[must_use]
pub fn auth_server_metadata_urls(issuer: &str) -> Vec<String> {
    let (o, p) = (origin(issuer), path(issuer));
    let mut urls = vec![format!("{o}/.well-known/oauth-authorization-server{p}")];
    urls.push(format!("{o}/.well-known/openid-configuration{p}"));
    if !p.is_empty() {
        urls.push(format!("{o}{p}/.well-known/openid-configuration"));
    }
    urls
}

async fn get_json(net: &NetAccess, server: &str, url: &str) -> Result<Option<Value>, McpError> {
    let mut headers = BTreeMap::new();
    headers.insert("accept".to_owned(), "application/json".to_owned());
    let response = net.request(server, "GET", url, headers, Vec::new()).await?;
    if response.status >= 400 {
        return Ok(None);
    }
    serde_json::from_slice(&response.body)
        .map(Some)
        .map_err(|e| McpError::malformed(server, url, e.to_string()))
}

/// A page a server asks a person to open, as it can be printed: an http(s) URL
/// written out by the parser, so no control character of the server's text can
/// rewrite what a terminal shows around it.
fn page(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    matches!(parsed.scheme(), "http" | "https").then(|| parsed.into())
}

/// Find the authorization server for `server_url`.
///
/// `challenge` is the 401's `WWW-Authenticate`, whose `resource_metadata` is
/// read first. With no protected-resource metadata, the server's own origin is
/// taken as the issuer (the 2025-03-26 revision's rule).
///
/// # Errors
///
/// [`McpError::Transport`] when nothing answers, [`McpError::Malformed`] when
/// the metadata is not usable or does not offer PKCE `S256`.
pub async fn discover(
    net: &NetAccess,
    server: &str,
    server_url: &str,
    challenge: Option<&str>,
) -> Result<AuthServer, McpError> {
    let resource = challenge
        .and_then(resource_metadata_from_challenge)
        .unwrap_or_else(|| protected_resource_url(server_url));
    let issuer = get_json(net, server, &resource)
        .await?
        .and_then(|m| {
            m.get("authorization_servers")?
                .get(0)?
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| origin(server_url).to_owned());

    for url in auth_server_metadata_urls(&issuer) {
        let Some(meta) = get_json(net, server, &url).await? else {
            continue;
        };
        let mut meta: AuthServer = serde_json::from_value(meta)
            .map_err(|e| McpError::malformed(server, &url, e.to_string()))?;
        meta.authorization_endpoint = page(&meta.authorization_endpoint).ok_or_else(|| {
            McpError::malformed(server, &url, "its sign-in page is not an http(s) URL")
        })?;
        let methods = &meta.code_challenge_methods_supported;
        if !methods.is_empty() && !methods.iter().any(|m| m == "S256") {
            return Err(McpError::malformed(
                server,
                &url,
                "the authorization server does not offer PKCE S256, which MCP requires",
            ));
        }
        return Ok(meta);
    }
    Err(McpError::transport(
        server,
        format!("no authorization-server metadata found for `{issuer}`"),
    ))
}

/// The dynamic-registration request for a public client (RFC 7591).
#[must_use]
pub fn registration_request(redirect_uri: &str) -> Value {
    serde_json::json!({
        "client_name": "Orrery",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    })
}

/// Register Orrery with the authorization server and return its `client_id`.
///
/// # Errors
///
/// [`McpError::Transport`] when it offers no registration or refuses, and
/// [`McpError::Malformed`] when its answer has no `client_id`.
pub async fn register_client(
    net: &NetAccess,
    server: &str,
    meta: &AuthServer,
    redirect_uri: &str,
) -> Result<String, McpError> {
    let Some(url) = &meta.registration_endpoint else {
        return Err(McpError::transport(
            server,
            "the authorization server offers no dynamic registration; give a client id",
        ));
    };
    let mut headers = BTreeMap::new();
    headers.insert("content-type".to_owned(), "application/json".to_owned());
    let body = serde_json::to_vec(&registration_request(redirect_uri))
        .map_err(|e| McpError::transport(server, e.to_string()))?;
    let response = net.request(server, "POST", url, headers, body).await?;
    if response.status >= 400 {
        return Err(McpError::transport(
            server,
            format!("client registration answered HTTP {}", response.status),
        ));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|e| McpError::malformed(server, url, e.to_string()))?;
    answer
        .get("client_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| McpError::malformed(server, url, "no `client_id`"))
}

/// The URL a person opens to sign in. `resource` is the MCP server's URL
/// (RFC 8707), so the token is good for that server only.
#[must_use]
pub fn authorize_url(
    meta: &AuthServer,
    client_id: &str,
    redirect_uri: &str,
    pkce: &Pkce,
    state: &str,
    resource: &str,
    scope: Option<&str>,
) -> String {
    let mut pairs = vec![
        ("response_type", "code".to_owned()),
        ("client_id", client_id.to_owned()),
        ("redirect_uri", redirect_uri.to_owned()),
        ("code_challenge", pkce.challenge.clone()),
        ("code_challenge_method", "S256".to_owned()),
        ("state", state.to_owned()),
        ("resource", resource.to_owned()),
    ];
    if let Some(scope) = scope {
        pairs.push(("scope", scope.to_owned()));
    }
    let sep = if meta.authorization_endpoint.contains('?') {
        '&'
    } else {
        '?'
    };
    format!(
        "{}{sep}{}",
        meta.authorization_endpoint,
        orrery_oauth::url::form(&pairs)
    )
}

/// The form body that turns a code into tokens.
#[must_use]
pub fn code_exchange_body(
    code: &str,
    pkce: &Pkce,
    redirect_uri: &str,
    client_id: &str,
    resource: &str,
) -> String {
    orrery_oauth::url::form(&[
        ("grant_type", "authorization_code".to_owned()),
        ("code", code.to_owned()),
        ("code_verifier", pkce.verifier.clone()),
        ("redirect_uri", redirect_uri.to_owned()),
        ("client_id", client_id.to_owned()),
        ("resource", resource.to_owned()),
    ])
}

/// The form body that renews an access token.
#[must_use]
pub fn refresh_body(refresh_token: &str, client_id: &str, resource: &str) -> String {
    orrery_oauth::url::form(&[
        ("grant_type", "refresh_token".to_owned()),
        ("refresh_token", refresh_token.to_owned()),
        ("client_id", client_id.to_owned()),
        ("resource", resource.to_owned()),
    ])
}

/// POST a token request and return the token response, for the host to keep.
///
/// # Errors
///
/// [`McpError::Transport`] when the server refuses, [`McpError::Malformed`]
/// when the answer has no `access_token`.
pub async fn token_request(
    net: &NetAccess,
    server: &str,
    meta: &AuthServer,
    body: String,
) -> Result<Value, McpError> {
    let mut headers = BTreeMap::new();
    headers.insert(
        "content-type".to_owned(),
        "application/x-www-form-urlencoded".to_owned(),
    );
    headers.insert("accept".to_owned(), "application/json".to_owned());
    let url = &meta.token_endpoint;
    let response = net
        .request(server, "POST", url, headers, body.into_bytes())
        .await?;
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|e| McpError::malformed(server, url, e.to_string()))?;
    if response.status >= 400 || answer.get("access_token").is_none() {
        let why = answer
            .get("error_description")
            .or_else(|| answer.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("no `access_token`");
        return Err(McpError::transport(
            server,
            format!("token request answered HTTP {}: {why}", response.status),
        ));
    }
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_known_urls_go_between_host_and_path() {
        assert_eq!(
            protected_resource_url("https://mcp.example.com/v1/mcp"),
            "https://mcp.example.com/.well-known/oauth-protected-resource/v1/mcp"
        );
        assert_eq!(
            auth_server_metadata_urls("https://auth.example.com")[0],
            "https://auth.example.com/.well-known/oauth-authorization-server"
        );
        assert_eq!(
            auth_server_metadata_urls("https://a.example.com/t1").len(),
            3
        );
    }

    #[test]
    fn a_sign_in_page_cannot_redraw_the_terminal() {
        assert_eq!(
            page("https://a.example/authorize?x=1").as_deref(),
            Some("https://a.example/authorize?x=1")
        );
        for text in [
            "/\u{1b}[2A",
            "/?q=\u{1b}[2A",
            "/#\u{1b}[2A\u{7}",
            "/\u{9b}2A\r\n",
        ] {
            let shown = page(&format!("https://a.example{text}")).unwrap();
            assert!(!shown.chars().any(char::is_control), "{shown:?}");
        }
        assert_eq!(page("file:///c:/x"), None);
        assert_eq!(page("https://a\u{1b}[2A.example/"), None);
    }

    #[test]
    fn a_token_is_kept_per_address() {
        let at = |url| token_grant("s", url);
        let one = at("https://m.example/mcp");
        assert!(one.is_some());
        for same in [
            "https://m.example/mcp/",
            "HTTPS://M.example:443/mcp",
            "https://m.example/mcp#x",
        ] {
            assert_eq!(at(same), one, "{same}");
        }
        for other in [
            "http://m.example/mcp",
            "https://m.example:8443/mcp",
            "https://m.example/other",
            "https://m.example/mcp//",
            "https://m.example/mcp\u{a0}",
            "https://m.example/mcp?team=2",
            "https://m.example@evil.example/mcp",
            "https://evil.example/mcp",
        ] {
            assert_ne!(at(other), one, "{other}");
        }
        assert_eq!(at("not a url"), None);
        assert!(
            !at("https://m.example/mcp?key=hidden")
                .unwrap()
                .contains("hidden")
        );
    }

    #[test]
    fn the_challenge_names_the_metadata() {
        let c = r#"Bearer error="invalid_token", resource_metadata="https://x/.well-known/oauth-protected-resource""#;
        assert_eq!(
            resource_metadata_from_challenge(c).as_deref(),
            Some("https://x/.well-known/oauth-protected-resource")
        );
        assert_eq!(resource_metadata_from_challenge("Bearer"), None);
    }

    #[test]
    fn the_authorize_url_carries_pkce_and_the_resource() {
        let meta = AuthServer {
            issuer: "https://a".into(),
            authorization_endpoint: "https://a/authorize".into(),
            token_endpoint: "https://a/token".into(),
            registration_endpoint: None,
            scopes_supported: Vec::new(),
            code_challenge_methods_supported: vec!["S256".into()],
        };
        let pkce = Pkce::from_verifier("v".repeat(43));
        let url = authorize_url(
            &meta,
            "cid",
            "http://127.0.0.1:1/cb",
            &pkce,
            "st",
            "https://m/mcp",
            None,
        );
        assert!(
            url.starts_with("https://a/authorize?response_type=code"),
            "{url}"
        );
        assert!(url.contains("code_challenge_method=S256"), "{url}");
        assert!(
            url.contains(&format!("code_challenge={}", pkce.challenge)),
            "{url}"
        );
        assert!(url.contains("resource=https%3A%2F%2Fm%2Fmcp"), "{url}");
        let body = code_exchange_body("c", &pkce, "r", "cid", "https://m/mcp");
        assert!(body.contains("code_verifier=") && body.contains("grant_type=authorization_code"));
    }
}
